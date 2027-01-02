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
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//     (RezObject 902–931, 944–975, DoPostRezWhenFromItem 1319–1330)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (RezObject 3269–3286, the fromTaskID zero path)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's rez worker for the frame's admitted `RezObject` requests
//! (Q73, P2.8e): one task drains the queue the way the pin's packet handler
//! runs each rez to completion, because the frame thread must not do I/O
//! (D39). Each job reads the item from the user inventory and then the
//! library (`InventoryAccessModule.cs` 908–914), fetches its asset
//! (950–975), hands the item, the asset and the packet's ray to the frame's
//! [`TerrainFrame::rez_from_inventory`], which runs the plan the rez oracle
//! records, starts the rezzed object's scripts (Q450b: the pin's
//! `CreateScriptInstances` at `InventoryAccessModule.cs` 1114 posts each
//! LSL item's `on_rez` through the load, and the worker starts the seeds
//! the frame's answer carries before it deletes), and deletes a consumed
//! no-copy item (`DoPostRezWhenFromItem`, 1319–1330) only after the seeds
//! are under way, the pin's order. C# runs each rez on the packet's own
//! handler thread and unqueued; the queue is Ferroan's bound
//! (`region.inventory-rez-jobs`), and a job the queue refuses or the worker
//! drops leaves the item in the folder.
//!
//! A lookup that fails is the pin's null: the inventory connector catches its
//! own request exceptions (`XInventoryServicesConnector.cs` 536–560) and
//! `SynchronousRestObjectRequester.MakeGetRequest` collapses an outage or an
//! invalid asset document into a null answer (`WebUtil.cs` 1578–1666), so a
//! transport failure falls through to the library and to the "could not find
//! asset" alert alike. Shutdown aborts the task, as it aborts the copy
//! worker: a rez in flight is abandoned the way the pin's handler thread dies
//! with the process.

#[cfg(test)]
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};

use ferroan_diag::{Kind, REGION_REZ_SCRIPT_SEEDS};
use ferroan_scene::inventory_rez::{RezAsset, RezFromInventory, RezItem, RezObjectRequest};
use ferroan_scene::{
    EngineLayout, RegionScriptItem, RegionScriptOutcome, RegionSink, TerrainFrame,
};
use uuid::Uuid;

use crate::inventory::{InvItem, InventoryClient};
use crate::library::{Library, LibraryItem};
use crate::region_scripts::StartChat;
use crate::remote_asset::AssetClient;

/// The LSL script seeds one rez may start (`region.rez-script-seeds`,
/// Q450b): the count one inventory answer's items carry
/// (`inventory.fetch-items`, `fetch_caps.rs`). The pin's door caps nothing
/// — the catalog constant's doc carries the citations — and the bound is on
/// the fan-out one rez packet drives on the region's single rez worker:
/// fetch and start run in the loop's one step per seed, so bounding the
/// seeds bounds both.
const MAX_REZ_SCRIPT_SEEDS: usize = 256;

/// The start parameter the estate owner's packet rez hands the rezzed object's
/// scripts (Q450b): the agent-inventory door passes 0 to
/// `CreateScriptInstances` (`InventoryAccessModule.cs` 1114), and a rez that
/// arrives as a packet has no LSL call to take a parameter from. A script's own
/// `llRezObject` carries one — `Scene.Inventory.cs` 3472 passes the call's —
/// and [`start_rez_scripts`] takes it as an argument so the script-rez worker
/// (Q450e) passes that one through the same door.
const REZ_START_PARAMETER: i32 = 0;

/// Spawn the one rez worker. The inbox comes from
/// [`TerrainFrame::inventory_rez_inbox`]; `propagate` and `bypass` are the
/// region's `Permissions.PropagatePermissions()` and
/// `Permissions.BypassPermissions()` answers, and `region_name` the scene
/// name the per-object refusal alert quotes.
///
/// The script facts (Q450b): `engines` is the region's engine layout, as the
/// region-start walk's is, and `chat` the started items' chat route, which
/// the rezzed object's `on_rez` says ride. The route is the region's, shared
/// with the region-start walk under the region's mutex; `None` — a region
/// without a frame, which has no rez queue either — starts the scripts with a
/// sink that drops their notes.
///
/// The stored `DisableScripts` answer is not among them (Q450e's review): the
/// pin tests the flag per script instance — `CreateScriptInstances` calls
/// `CreateScriptInstance` once per inventory script
/// (`SceneObjectPartInventory.cs` 383), and each call gates on
/// `RegionInfo.RegionSettings.DisableScripts` (494) — so the walk
/// [`start_rez_scripts`] runs reads the frame's live flag at each script's
/// admission, as the script-rez worker's walk does. An estate write that
/// moves the flag while the region runs governs the scripts and the rezzes
/// after it.
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: tokio::sync::mpsc::Receiver<RezObjectRequest>,
    inventory: InventoryClient,
    assets: AssetClient,
    library: Library,
    propagate: bool,
    bypass: bool,
    region_name: String,
    engines: EngineLayout,
    chat: Option<Arc<Mutex<StartChat>>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(
            frame,
            inbox,
            inventory,
            assets,
            library,
            propagate,
            bypass,
            region_name,
            engines,
            chat,
        )
        .await;
    })
}

#[allow(clippy::too_many_arguments)]
async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: tokio::sync::mpsc::Receiver<RezObjectRequest>,
    inventory: InventoryClient,
    assets: AssetClient,
    library: Library,
    propagate: bool,
    bypass: bool,
    region_name: String,
    engines: EngineLayout,
    chat: Option<Arc<Mutex<StartChat>>>,
) {
    while let Some(request) = inbox.recv().await {
        rez_job(
            request,
            &frame,
            &inventory,
            &assets,
            &library,
            propagate,
            bypass,
            &region_name,
            &engines,
            chat.as_ref(),
        )
        .await;
    }
}

/// One admitted `RezObject`, in the pin's order.
#[allow(clippy::too_many_arguments)]
async fn rez_job(
    request: RezObjectRequest,
    frame: &TerrainFrame,
    inventory: &InventoryClient,
    assets: &AssetClient,
    library: &Library,
    propagate: bool,
    bypass: bool,
    region_name: &str,
    engines: &EngineLayout,
    chat: Option<&Arc<Mutex<StartChat>>>,
) {
    let RezObjectRequest {
        agent,
        item_id,
        group,
        ray_start,
        ray_end,
        ray_target,
        ray_end_is_intersection,
        rez_selected,
        attachment,
    } = request;

    // `InventoryService.GetItem`, then `LibraryService.GetItem`
    // (908–914). Both null: the pin returns null and says nothing
    // (913–914), and the client's folder keeps the item.
    let mut item = match inventory.get_item(agent, item_id).await {
        Ok(item) => item,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the inventory service failed for item {item_id}: {error}; the pin's connector answers null and asks the library"
            );
            None
        }
    };
    if item.is_none() {
        item = library.item(item_id).map(InvItem::from_library);
    }
    let Some(item) = item else {
        tracing::debug!(
            "ferroan-region: no item {item_id} in the inventory or the library; nothing was rezzed"
        );
        return;
    };
    let Some(item) = rez_item(&item, agent) else {
        // `BuildItem` parses `SaleType` with `byte.Parse`
        // (XInventoryServicesConnector.cs 776 at Pin10): a value outside
        // the byte range empties the item, and an empty item has a zero
        // asset, so the pin rezzes nothing and says nothing.
        tracing::warn!(
            "ferroan-region: item {item_id} has a sale type outside the byte range; nothing was rezzed"
        );
        return;
    };
    // `assetID.IsZero()` (950): before the asset service is asked.
    if item.asset_id.is_nil() {
        return;
    }
    let asset = match assets.get_asset(item.asset_id).await {
        Ok(Some(data)) => RezAsset::Data(data),
        Ok(None) => RezAsset::Missing,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the asset service failed for asset {}: {error}; the pin's Get answers null and the rez says the asset is missing",
                item.asset_id
            );
            RezAsset::Missing
        }
    };
    let delete_id = item.id;
    let rez = RezFromInventory {
        item,
        asset,
        ray_start,
        ray_end,
        ray_target,
        ray_end_is_intersection,
        rez_selected,
        group,
        propagate,
        bypass,
        region_name: region_name.to_owned(),
        attachment,
    };
    let answer = match frame.rez_from_inventory(agent, rez) {
        Ok(pending) => match pending.wait().await {
            Ok(answer) => answer,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the frame stopped before the rez of item {delete_id} finished: {error}"
                );
                return;
            }
        },
        Err(error) => {
            tracing::warn!("ferroan-region: the rez of item {delete_id} was not queued: {error}");
            return;
        }
    };
    // The pin's order (`InventoryAccessModule.cs` 1114 before
    // `DoPostRezWhenFromItem`'s delete at 1319–1330): the rezzed object's
    // scripts start first — the door's `CreateScriptInstances` posts each
    // LSL item's `on_rez` through the load with the start parameter 0 — and
    // a consumed item is deleted only after its seeds are under way.
    if !answer.seeds.is_empty() {
        start_rez_scripts(
            frame,
            assets,
            engines,
            chat,
            REZ_START_PARAMETER,
            answer.seeds,
        )
        .await;
    }
    if !answer.consumed {
        return;
    }
    // `DoPostRezWhenFromItem` (1319–1330): the no-copy item is deleted for
    // its owner, the rezzer. The pin ignores the service's answer; a
    // refusal is logged and the item stays.
    match inventory
        .delete_items(agent, std::slice::from_ref(&delete_id))
        .await
    {
        Ok(true) => {}
        Ok(false) => tracing::warn!(
            "ferroan-region: the inventory service refused to delete the consumed item {delete_id}; it stays in the folder"
        ),
        Err(error) => tracing::warn!(
            "ferroan-region: deleting the consumed item {delete_id} failed: {error}; it stays in the folder"
        ),
    }
}

/// Start the rezzed object's scripts through the frame's rez door
/// ([`TerrainFrame::start_rez_script`], Q450b), one seed at a time in the
/// object's inventory order — the pin's `m_scripts` order
/// (`SceneObjectPartInventory.cs` 369-387). Each seed's asset is fetched
/// here, as the region-start walk fetches each loaded item's
/// (`region_scripts.rs`): a fetch failure skips the item with the walk's
/// own text, and an absent asset with the pin's `StoreScriptError` shape
/// ("asset ID {0} could not be found",
/// `SceneObjectPartInventory.cs` 536-544). The door posts the load the
/// rez posts: `state_entry`, then `on_rez` with the start parameter the door
/// passes — `start_parameter`, 0 from the agent-inventory rez
/// (`InventoryAccessModule.cs` 1114) and the call's own from a script rez
/// (`Scene.Inventory.cs` 3472, Q450e) — and no arrival changed
/// (`ArrivalChange`'s `NewRez` default, `PhloxExecutionScheduler.cs` 619-638).
/// An attachment's seeds come through the same door with the pin's 730
/// `StateSource.AttachedRez`, whose `ArrivalChange` is that same `default`
/// arm's 0 — and the seat has landed by the time they start, 725 before 730,
/// because the frame answers the rez before this walk runs. The parcel allows
/// the script until Phase 5 supplies parcel script rules, as the walk's answer
/// does.
///
/// Both doors walk it, and the log lines say `rez:` because both are a rez:
/// the estate owner's packet rez (Q73) and the script's `llRezObject` (Q450e).
/// The fan-out bound is per rez and shared, so one object's many items cannot
/// spend the other's.
///
/// The gate is the frame's live `RegionSettings.DisableScripts`, read at each
/// script's admission: the pin's `CreateScriptInstances` calls
/// `CreateScriptInstance` once per inventory script
/// (`SceneObjectPartInventory.cs` 383), and each call adds the scripted flag
/// and only then tests the flag (494) — ahead of that script's asset fetch
/// (536). So an estate write that lands while this walk runs, during a
/// preceding seed's fetch say, governs the seeds after it, and a re-enabled
/// region starts the next seed again. A skipped seed is counted and reported
/// in the walk's summary, and the consumed delete still follows, the rez
/// itself having happened. A frame that has stopped answers nothing, and the
/// walk ends where it stands: the scene that would have received the scripts
/// is gone with it, and guessing the flag instead of reading it is not a
/// default a shutdown should fold into.
pub(crate) async fn start_rez_scripts(
    frame: &TerrainFrame,
    assets: &AssetClient,
    engines: &EngineLayout,
    chat: Option<&Arc<Mutex<StartChat>>>,
    start_parameter: i32,
    seeds: Vec<RegionScriptItem>,
) {
    // One rez's object can carry many LSL items and the pin's door starts
    // every one (`CreateScriptInstances`, `InventoryAccessModule.cs` 1114 for
    // the packet rez and `Scene.Inventory.cs` 3472 for a script's) with no cap.
    // The bound is on the fan-out one rez drives: the seeds start in the
    // object's inventory order, and the ones past the bound stay unstarted and
    // are reported under the limit id — the shape `iar.load-items` uses, the
    // seeds before the refusal point starting. The rez itself and the consumed
    // item's delete are not the bound's to refuse. Both doors share the bound
    // and each walk reports its own count against it, so a script-rez walk
    // past the cap does not silence the packet rez's readout.
    let seeds = if seeds.len() > MAX_REZ_SCRIPT_SEEDS {
        ferroan_diag::refuse(
            REGION_REZ_SCRIPT_SEEDS,
            Kind::Hard,
            MAX_REZ_SCRIPT_SEEDS as u64,
            seeds.len() as u64,
            "rez-seeds",
        );
        seeds.into_iter().take(MAX_REZ_SCRIPT_SEEDS).collect()
    } else {
        seeds
    };
    // The count and the parameter at the one point both doors' walks share
    // (Q450e): the parameter is what `on_rez` reads and what a viewer-side
    // report cannot show, so the line an operator has when a rezzed object's
    // script says the wrong number is the one that names what was handed over.
    tracing::debug!(
        "ferroan-region: rez: starting {} script item(s) with start parameter {start_parameter}",
        seeds.len()
    );
    let mut started = 0usize;
    let mut paused = 0usize;
    let mut stopped = 0usize;
    let mut missing = 0usize;
    let mut failed = 0usize;
    let mut refused = 0usize;
    let mut yengine_only = 0usize;
    let mut disabled = 0usize;
    for seed in seeds {
        // The pin's gate, read per script instead of per object: each
        // `CreateScriptInstance` tests `RegionInfo.RegionSettings.DisableScripts`
        // (`SceneObjectPartInventory.cs` 494) before that script's fetch
        // (536), so the frame's live model is asked at this seed's admission
        // and not once for the object. The frame thread owns the model (D39),
        // so the read is a request like the walk's others.
        let live = match frame.region_info_state() {
            Ok(pending) => pending.wait().await.ok(),
            Err(_) => None,
        };
        let Some((model, _)) = live else {
            tracing::warn!(
                "ferroan-region: the frame did not answer the scripts-disabled read mid-walk; it has stopped, so the rezzed object's remaining scripts do not start"
            );
            break;
        };
        if model.settings.disable_scripts {
            disabled += 1;
            tracing::info!(
                "ferroan-region: rez: scripts disabled by region settings; item {} not started",
                seed.item_id,
            );
            continue;
        }
        let fetched = assets.get_asset(seed.asset_id).await;
        let outcome = match fetched {
            // The service failed: a transport failure, an oversized reply
            // or a malformed document, kept apart from the absent asset so
            // the operator can tell why the scripts did not start, as the
            // walk's records are (`remote_asset.rs` distinguishes the two).
            Err(_) => RegionScriptOutcome::FetchFailed,
            // The service answered that the asset is absent, empty or nil:
            // the pin's `StoreScriptError` skip.
            Ok(None) => RegionScriptOutcome::MissingAsset,
            Ok(Some(data)) => {
                // The chat route is the region's, shared with the
                // region-start walk; the lock is held only to build the
                // sink, never across an await. A region without a route
                // (which has no rez queue either) starts the scripts with
                // a sink that drops their notes.
                let sink: RegionSink = match chat {
                    Some(chat) => chat
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .sink(seed.part_id, seed.item_id),
                    None => Box::new(|_| {}),
                };
                match frame.start_rez_script(
                    seed,
                    &data,
                    true,
                    sink,
                    engines.clone(),
                    start_parameter,
                ) {
                    Ok(pending) => pending
                        .wait()
                        .await
                        .unwrap_or_else(|error| RegionScriptOutcome::Refused(error.to_string())),
                    Err(error) => RegionScriptOutcome::Refused(error.to_string()),
                }
            }
        };
        match &outcome {
            RegionScriptOutcome::Started {
                ran_state_entry,
                ran_on_rez,
                says,
                says_truncated,
                finished,
                ..
            } => {
                started += 1;
                tracing::debug!(
                    "ferroan-region: rez: item {} state_entry={ran_state_entry} on_rez={ran_on_rez} says={}{}{}",
                    seed.item_id,
                    says.len(),
                    if *says_truncated { " (truncated)" } else { "" },
                    if *finished {
                        String::new()
                    } else {
                        " (parked; engine holds the drive)".to_owned()
                    },
                );
            }
            // The rez drive starts the rezzed object's scripts fresh and
            // never sends the restore (Q802), so this cannot fire; the
            // arm keeps the match exhaustive and the warn witnesses the
            // day it does.
            RegionScriptOutcome::Restored { .. } => {
                tracing::warn!(
                    "ferroan-region: rez: item {} answered a restore outcome, which the rez drive cannot produce",
                    seed.item_id,
                );
            }
            RegionScriptOutcome::Paused {
                queued_state_entry,
                queued_changed,
                queued_on_rez,
            } => {
                paused += 1;
                tracing::info!(
                    "ferroan-region: rez: item {} paused by the parcel, events queued (state_entry={queued_state_entry} changed={queued_changed} on_rez={queued_on_rez})",
                    seed.item_id,
                );
            }
            RegionScriptOutcome::Stopped => {
                stopped += 1;
            }
            RegionScriptOutcome::MissingAsset => {
                missing += 1;
                tracing::warn!(
                    "ferroan-region: rez: asset ID {} could not be found for item {}",
                    seed.asset_id,
                    seed.item_id,
                );
            }
            RegionScriptOutcome::FetchFailed => {
                failed += 1;
                tracing::warn!(
                    "ferroan-region: rez: asset service failed for asset ID {} item {}",
                    seed.asset_id,
                    seed.item_id,
                );
            }
            RegionScriptOutcome::Refused(reason) => {
                refused += 1;
                tracing::warn!(
                    "ferroan-region: rez: item {} refused: {reason}",
                    seed.item_id,
                );
            }
            // The script thread already reported it once under
            // `script.yengine-only`; the summary only counts it.
            RegionScriptOutcome::YEngineOnly(_) => {
                yengine_only += 1;
            }
        }
    }
    tracing::info!(
        "ferroan-region: rez: {} started, {} paused, {} stopped, {} missing assets, {} fetch failures, {} refused, {} only YEngine can compile, {} disabled by region settings",
        started,
        paused,
        stopped,
        missing,
        failed,
        refused,
        yengine_only,
        disabled,
    );
}

/// The item as the rez reads it, with the owner overwritten as
/// `item.Owner = remoteClient.AgentId` (924) does before anything reads it.
/// `None` is a sale type the pin's `byte.Parse` would refuse.
fn rez_item(item: &InvItem, agent: Uuid) -> Option<RezItem> {
    Some(RezItem {
        id: item.id,
        asset_id: item.asset_id,
        folder: item.folder,
        owner: agent,
        name: item.name.clone(),
        description: item.description.clone(),
        current_permissions: item.current_permissions,
        base_permissions: item.base_permissions,
        next_permissions: item.next_permissions,
        everyone_permissions: item.everyone_permissions,
        group_permissions: item.group_permissions,
        flags: item.flags,
        sale_type: u8::try_from(item.sale_type).ok()?,
        sale_price: item.sale_price,
    })
}

impl InvItem {
    /// A library item as an inventory item. `LibraryService.GetItem` reads
    /// the Nini tree, which carries no `CreatorData`; the pin's default is
    /// the empty string (`InventoryItemBase`).
    ///
    /// Q912's copy reads it through the same conversion: `Scene.CopyInventoryItem`
    /// (`Scene.Inventory.cs` 1599-1601) takes a library item before it takes the
    /// inventory service's, and the copy's `creatorData` argument (1626, 1639) is
    /// the empty string a Nini row never carried. `ExperienceID` is not in the
    /// tree either, so it stays at the zero `UUID.TryParse` leaves.
    pub(crate) fn from_library(item: &LibraryItem) -> InvItem {
        InvItem {
            id: item.id,
            asset_id: item.asset_id,
            folder: item.folder,
            name: item.name.clone(),
            description: item.description.clone(),
            asset_type: item.asset_type,
            inv_type: item.inv_type,
            current_permissions: item.current_permissions,
            next_permissions: item.next_permissions,
            everyone_permissions: item.everyone_permissions,
            base_permissions: item.base_permissions,
            group_permissions: item.group_permissions,
            flags: item.flags,
            creator_id: item.creator_id.clone(),
            creator_data: String::new(),
            owner: item.owner,
            group_id: item.group_id,
            group_owned: item.group_owned,
            sale_price: item.sale_price,
            sale_type: item.sale_type,
            creation_date: item.creation_date,
            experience_id: Uuid::nil(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Duration;

    use ferroan_client::{ChatAudience, ChatListener};
    use ferroan_config::Config;
    use ferroan_scene::parcels::test_parcel_cover;
    use ferroan_scene::terse::{ViewerFeed, ViewerUpdate};
    use ferroan_scene::{
        ASSET_TYPE_OBJECT, AvatarLook, BackupPolicy, DefaultParcel, DeleteRights, ObjectGroup,
        ObjectStoreKind, PhysicsScaleLimits, Presence, QueuedBackup, ViewerLink, blank_part,
        open_objects, to_original_xml,
    };
    use ferroan_testkit::TempDir;
    use ferroan_types::{PERM_ALL_AND_EXPORT, PERM_MOVE, PERM_TRANSFER};

    use crate::region_scripts::start_loaded_scripts;

    const AGENT: Uuid = Uuid::from_u128(1);
    const ITEM_ID: Uuid = Uuid::from_u128(0x51);
    const ASSET_ID: Uuid = Uuid::from_u128(0x52);
    const FOLDER_ID: Uuid = Uuid::from_u128(0x53);
    const FULL_PERMS: u32 = 0x9e000;
    /// `PermissionMask.Move | Modify | Transfer | Export`: no copy.
    const NO_COPY_PERMS: u32 = 0x96000;
    /// `InventoryItemFlags.ObjectHasMultipleItems`, bit 21 (`0x200000`): a
    /// coalesced inventory bundle. Held here rather than read from
    /// `ferroan_scene::take::ITEM_FLAG_HAS_MULTIPLE_ITEMS`, so the mock answers
    /// the pin's bit and a change to that constant turns this test red instead
    /// of moving with it; `<Flags>` carries it as the decimal the connector
    /// writes.
    const MULTIPLE_ITEMS: u32 = 0x200_000;

    #[test]
    fn a_library_item_carries_every_field_the_rez_reads() {
        let library = LibraryItem {
            id: Uuid::from_u128(1),
            asset_id: Uuid::from_u128(2),
            folder: Uuid::from_u128(3),
            name: "box".into(),
            description: "desc".into(),
            asset_type: 8,
            inv_type: 6,
            current_permissions: 0x8e00f,
            next_permissions: 0x80000,
            everyone_permissions: 0,
            base_permissions: 0x8e00f,
            group_permissions: 0,
            flags: 0x1000,
            creator_id: "creator".into(),
            owner: Uuid::from_u128(4),
            group_id: Uuid::nil(),
            group_owned: false,
            sale_price: 75,
            sale_type: 2,
            creation_date: 1_700_000_000,
        };
        let item = InvItem::from_library(&library);
        let rez = rez_item(&item, Uuid::from_u128(9)).expect("a byte sale type");
        assert_eq!(rez.owner, Uuid::from_u128(9));
        assert_eq!(rez.sale_type, 2);
        assert_eq!(rez.sale_price, 75);
        assert_eq!(rez.flags, 0x1000);
        assert_eq!(rez.asset_id, Uuid::from_u128(2));
        // A sale type the pin's byte.Parse refuses empties the item there.
        let mut wide = item.clone();
        wide.sale_type = 256;
        assert!(rez_item(&wide, Uuid::from_u128(9)).is_none());
        wide.sale_type = -1;
        assert!(rez_item(&wide, Uuid::from_u128(9)).is_none());
    }

    /// What the mock inventory service answers a `GETITEM`.
    #[derive(Clone, Copy, PartialEq)]
    enum ItemMode {
        /// The copyable item document.
        Copyable,
        /// The same item without the copy permission.
        NoCopy,
        /// The copyable item with `ObjectHasMultipleItems` (bit 21) set: a
        /// coalesced inventory bundle, which `InventoryAccessModule.cs`
        /// 917–922 refuses as an attachment.
        Coalesced,
        /// The service has no such item: an empty `ServerResponse`.
        Missing,
        /// The item's asset id is zero.
        ZeroAsset,
        /// The item's sale type is outside the byte range.
        BadSale,
        /// The service fails with a 500.
        Fails,
    }

    /// The configured script asset's answer: `(id, LSL bytes)` for the id the
    /// service holds (Q450b), as [`MockRez::script`].
    type ScriptAnswer = Arc<Mutex<Option<(Uuid, Vec<u8>)>>>;

    #[derive(Clone)]
    struct MockRez {
        mode: Arc<Mutex<ItemMode>>,
        asset_missing: Arc<Mutex<bool>>,
        /// `Some(id)` when the handler must answer `id` with a success
        /// status and a malformed document — the client maps every
        /// non-success status to absence (`remote_asset.rs` 81-82), so the
        /// malformed document is the failure the fetch's `Err` arm sees
        /// (Q450b's re-review).
        invalid_asset: Arc<Mutex<Option<Uuid>>>,
        /// Every request path and body, in order.
        recorded: Arc<Mutex<Vec<(String, String)>>>,
        /// The object asset's data override for `ASSET_ID` (Q450b's
        /// scripted object); `None` serves `asset_data()`.
        object: Arc<Mutex<Option<Vec<u8>>>>,
        /// The configured script asset (id, LSL bytes) the service answers
        /// for its id (Q450b's seed fetch); an id it does not hold is an
        /// asset the service lacks.
        script: ScriptAnswer,
    }

    impl MockRez {
        fn record(&self, path: &str, body: &str) {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push((path.to_owned(), body.to_owned()));
        }

        /// The recorded request bodies holding `fragment`, in order.
        fn bodies(&self, fragment: &str) -> Vec<String> {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .filter(|(_, body)| body.contains(fragment))
                .map(|(_, body)| body.clone())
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
    }

    /// The stored asset's XML, terminated with the NUL `Utils.StringToBytes`
    /// adds, as a region the C# took stores it.
    fn asset_data() -> Vec<u8> {
        let mut part = blank_part();
        part.uuid = Uuid::from_u128(0x61);
        part.name = "Stored Name".into();
        part.owner_id = AGENT;
        part.owner_mask = PERM_ALL_AND_EXPORT;
        part.base_mask = PERM_ALL_AND_EXPORT;
        part.next_owner_mask = PERM_MOVE | PERM_TRANSFER;
        part.shape.pcode = 9;
        part.shape.scale = [0.5; 3];
        let group = ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        };
        let mut data = to_original_xml(&group).into_bytes();
        data.push(0);
        data
    }

    /// `EncodeItem` inside `BuildXmlResponse` (`XInventoryInConnector.cs`
    /// 736–772, `ServerUtils.cs` 417–460): the `item type="List"` element
    /// with every field the connector's `BuildItem` reads.
    fn item_reply(mode: ItemMode) -> String {
        let (current, sale_type, asset, flags) = match mode {
            ItemMode::NoCopy => (NO_COPY_PERMS, 0, ASSET_ID, 0),
            ItemMode::ZeroAsset => (FULL_PERMS, 0, Uuid::nil(), 0),
            ItemMode::BadSale => (FULL_PERMS, 300, ASSET_ID, 0),
            ItemMode::Coalesced => (FULL_PERMS, 0, ASSET_ID, MULTIPLE_ITEMS),
            _ => (FULL_PERMS, 0, ASSET_ID, 0),
        };
        format!(
            r#"<?xml version="1.0"?><ServerResponse><item type="List"><AssetID>{asset}</AssetID><AssetType>8</AssetType><BasePermissions>{FULL_PERMS}</BasePermissions><CreationDate>1700000000</CreationDate><ExperienceID>00000000-0000-0000-0000-000000000000</ExperienceID><CreatorId>00000000-0000-0000-0000-000000000003</CreatorId><CreatorData></CreatorData><CurrentPermissions>{current}</CurrentPermissions><Description>inventory box</Description><EveryOnePermissions>0</EveryOnePermissions><Flags>{flags}</Flags><Folder>{FOLDER_ID}</Folder><GroupID>00000000-0000-0000-0000-000000000000</GroupID><GroupOwned>False</GroupOwned><GroupPermissions>0</GroupPermissions><ID>{ITEM_ID}</ID><InvType>6</InvType><Name>Inv Box</Name><NextPermissions>557056</NextPermissions><Owner>{AGENT}</Owner><SalePrice>0</SalePrice><SaleType>{sale_type}</SaleType></item></ServerResponse>"#
        )
    }

    /// `BuildXmlResponse` of an empty dictionary: the handler's answer when
    /// the service has no such item.
    fn missing_reply() -> String {
        "<?xml version=\"1.0\"?><ServerResponse />".to_owned()
    }

    fn result_reply(success: bool) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
            if success { "True" } else { "False" }
        )
    }

    async fn mock_services(mode: ItemMode) -> (String, Arc<MockRez>) {
        let services = Arc::new(MockRez {
            mode: Arc::new(Mutex::new(mode)),
            asset_missing: Arc::new(Mutex::new(false)),
            invalid_asset: Arc::new(Mutex::new(None)),
            recorded: Arc::new(Mutex::new(Vec::new())),
            object: Arc::new(Mutex::new(None)),
            script: Arc::new(Mutex::new(None)),
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());

        let assets = {
            let services = Arc::clone(&services);
            axum::routing::get(
                move |axum::extract::Path(path): axum::extract::Path<String>| {
                    let services = Arc::clone(&services);
                    async move {
                        services.record(&format!("/assets/{path}"), "");
                        if *services
                            .asset_missing
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                        {
                            return (axum::http::StatusCode::NOT_FOUND, Vec::new());
                        }
                        // The id the test names gets a success status and a
                        // document `decode_asset` refuses on its shape — the
                        // fetch's service failure (Q450b's re-review).
                        let invalid = *services
                            .invalid_asset
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        if let Some(invalid) = invalid
                            && path == invalid.to_string()
                        {
                            return (axum::http::StatusCode::OK, b"<NotAnAsset/>".to_vec());
                        }
                        // The object's own asset — its override when one is
                        // configured — and the configured script asset for
                        // its id (Q450b's seed fetch); any other id is an
                        // asset the service lacks.
                        let served = if path == ASSET_ID.to_string() {
                            let data = services
                                .object
                                .lock()
                                .unwrap_or_else(|poison| poison.into_inner())
                                .clone();
                            Some((
                                ASSET_ID,
                                "box".to_owned(),
                                ASSET_TYPE_OBJECT as i8,
                                data.unwrap_or_else(asset_data),
                            ))
                        } else {
                            services
                                .script
                                .lock()
                                .unwrap_or_else(|poison| poison.into_inner())
                                .as_ref()
                                .map(|(id, data)| (*id, "script".to_owned(), 10i8, data.clone()))
                        };
                        let Some((id, name, type_code, data)) = served else {
                            return (axum::http::StatusCode::NOT_FOUND, Vec::new());
                        };
                        let asset = ferroan_services::Asset {
                            id,
                            name,
                            description: String::new(),
                            type_code,
                            local: false,
                            temporary: false,
                            creator_id: AGENT.to_string(),
                            flags: 0,
                            data,
                            upload_attempts: 0,
                        };
                        (
                            axum::http::StatusCode::OK,
                            ferroan_services::encode_asset(&asset),
                        )
                    }
                },
            )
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
                    let mode = *services
                        .mode
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    services.record("/xinventory", &body);
                    if body.contains("METHOD=GETITEM") {
                        match mode {
                            ItemMode::Fails => {
                                (axum::http::StatusCode::INTERNAL_SERVER_ERROR, String::new())
                            }
                            ItemMode::Missing => (axum::http::StatusCode::OK, missing_reply()),
                            _ => (axum::http::StatusCode::OK, item_reply(mode)),
                        }
                    } else {
                        (axum::http::StatusCode::OK, result_reply(true))
                    }
                }
            })
        };
        let app = axum::Router::new()
            .route("/assets/{id}", assets)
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

    /// A frame with the owner's parcel cover, so `CanRezObject` answers as
    /// it does for an owner on their own land. The arc is what the chat
    /// route's weak frame handle holds (Q450b).
    fn rez_frame(owner: Uuid) -> Arc<TerrainFrame> {
        let parcels = test_parcel_cover(owner, 1 | 2 | 8 | (1 << 13) | (1 << 27) | (1 << 29));
        let config = Config::parse("[Startup]\nphysics = Jolt\n").unwrap();
        Arc::new(
            TerrainFrame::with_object_settings(
                None,
                Some(parcels),
                Arc::default(),
                None,
                PhysicsScaleLimits::default(),
                true,
                false,
                String::new(),
                config,
            )
            .unwrap(),
        )
    }

    /// The estate's write landing on the frame's live model before the walk
    /// runs, installed the way `write_region_debug` moves it in production and
    /// read back as [`crate::script_rez_drive`]'s tests install it: the pin's
    /// gate reads the live setting per script instance
    /// (`SceneObjectPartInventory.cs` 494), so the test moves the frame's own
    /// model rather than passing a value down to the walk.
    async fn open_with_scripts_disabled(frame: &TerrainFrame) {
        let mut model = frame
            .region_info_state()
            .expect("a live frame answers the read")
            .wait()
            .await
            .expect("a live frame answers its own read")
            .0;
        model.settings.disable_scripts = true;
        frame
            .set_region_info_model(model)
            .expect("the frame takes the model")
            .wait()
            .await
            .expect("the frame installs it");
    }

    async fn attach_viewer(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Rez".into(),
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
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        let pose = Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(agent, pose, Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        feed
    }

    /// One `RezObjectRequest` for the test item, the packet's fields as the
    /// circuit passes them.
    fn request() -> RezObjectRequest {
        RezObjectRequest {
            attachment: None,
            agent: AGENT,
            item_id: ITEM_ID,
            group: Uuid::nil(),
            ray_start: [128.0, 128.0, 40.0],
            ray_end: [128.0, 128.0, 25.0],
            ray_target: Uuid::nil(),
            ray_end_is_intersection: false,
            rez_selected: false,
        }
    }

    /// The parts of the full updates the feed carries, by part uuid: the
    /// follow-up pass repeats a part with the same state, and the first
    /// block is the rez's own.
    fn rezzed_parts(feed: &ViewerFeed) -> Vec<(Uuid, String, [f32; 3], Uuid, Uuid, Uuid)> {
        let mut found: Vec<(Uuid, String, [f32; 3], Uuid, Uuid, Uuid)> = Vec::new();
        feed.drain_pass(
            false,
            &mut found,
            |_, _| true,
            |batch, update| {
                if let ViewerUpdate::Full { part, .. } = update {
                    let row = (
                        part.uuid,
                        part.name.clone(),
                        part.group_position,
                        part.owner_id,
                        part.group_id,
                        part.from_user_inventory_item_id,
                    );
                    if !batch.iter().any(|seen| seen.0 == row.0) {
                        batch.push(row);
                    }
                }
            },
        );
        found
    }

    /// The whole path over the worker's real HTTP: `GETITEM` answers the
    /// item, the asset service answers the XML, the frame places and adds
    /// the prim, the viewer's feed carries it, and a copyable item is not
    /// deleted while a no-copy one is, over `DELETEITEMS` with the rezzer as
    /// the principal.
    #[tokio::test]
    async fn the_worker_rezzes_the_item_and_deletes_a_consumed_no_copy_one() {
        let (base, services) = mock_services(ItemMode::Copyable).await;
        let (inventory, assets) = mock_clients(&base);
        let frame = rez_frame(AGENT);
        let feed = attach_viewer(&frame, AGENT).await;

        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &Library::root_only("OpenSim Library"),
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;

        let gets = services.bodies("METHOD=GETITEM");
        assert_eq!(gets.len(), 1, "one item read");
        let fields = ferroan_http::parse_query_string(&gets[0]).unwrap();
        assert_eq!(
            fields.get("METHOD"),
            Some(&ferroan_http::Field::Str("GETITEM".to_owned()))
        );
        assert_eq!(
            fields.get("ID"),
            Some(&ferroan_http::Field::Str(ITEM_ID.to_string()))
        );
        assert_eq!(
            fields.get("PRINCIPAL"),
            Some(&ferroan_http::Field::Str(AGENT.to_string()))
        );
        // The raw spelling, pinned against the connector rather than
        // round-tripped through Ferroan's own parser: at Pin10
        // 7dbaf74dd6d4c520d31875b7e37a31fade29323a the connector's
        // GetItem request string is `METHOD=GETITEM&ID={itemID}&PRINCIPAL=
        // {principalID}` (XInventoryServicesConnector.cs 544). The parse
        // above would pass any encoder Ferroan's parser agreed with; these
        // substrings pin the wire form a real XInventory reads.
        assert!(
            gets[0].contains("METHOD=GETITEM"),
            "the pin's method spelling: {}",
            gets[0]
        );
        assert!(
            gets[0].contains(&format!("ID={ITEM_ID}")),
            "the pin's id key and value: {}",
            gets[0]
        );
        assert!(
            gets[0].contains(&format!("PRINCIPAL={AGENT}")),
            "the pin's principal key and value: {}",
            gets[0]
        );
        assert_eq!(
            services.paths(),
            vec!["/xinventory".to_owned(), format!("/assets/{ASSET_ID}")]
        );

        let parts = rezzed_parts(&feed);
        assert_eq!(parts.len(), 1, "the prim reaches the viewer");
        assert_eq!(parts[0].1, "Inv Box", "the item renames the root");
        assert_eq!(parts[0].2, [128.0, 128.0, 25.25], "the geometric ray");
        assert_eq!(parts[0].3, AGENT, "the rezzer owns it");
        assert!(parts[0].4.is_nil(), "a no-group packet groups nothing");
        assert_eq!(parts[0].5, ITEM_ID, "the link back to the item");
        assert!(
            services.bodies("METHOD=DELETEITEMS").is_empty(),
            "a copyable item stays"
        );

        // The no-copy item: consumed, deleted for the rezzer, and the prim
        // still lands.
        *services
            .mode
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = ItemMode::NoCopy;
        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &Library::root_only("OpenSim Library"),
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;

        let deletes = services.bodies("METHOD=DELETEITEMS");
        assert_eq!(deletes.len(), 1, "the consumed item is deleted");
        let fields = ferroan_http::parse_query_string(&deletes[0]).unwrap();
        assert_eq!(
            fields.get("METHOD"),
            Some(&ferroan_http::Field::Str("DELETEITEMS".to_owned()))
        );
        assert_eq!(
            fields.get("PRINCIPAL"),
            Some(&ferroan_http::Field::Str(AGENT.to_string()))
        );
        assert_eq!(
            fields.get("ITEMS"),
            Some(&ferroan_http::Field::List(vec![ITEM_ID.to_string()]))
        );
        // The raw spelling, pinned against the connector rather than
        // round-tripped through Ferroan's own parser: at Pin10
        // 7dbaf74dd6d4c520d31875b7e37a31fade29323a DeleteItems
        // (XInventoryServicesConnector.cs 516-534) sends the dictionary
        // {METHOD, PRINCIPAL, ITEMS as List<string>} through MakeRequest's
        // BuildQueryString call (700), and ServerUtils.BuildQueryString
        // (ServerUtils.cs 355-376) writes each List<string> element as
        // `key[]=value` (365-375). The bracket pair is the wire form a real
        // XInventory parses; the parse above alone would pass any Ferroan
        // encoder that agreed with Ferroan's parser.
        assert!(
            deletes[0].contains("METHOD=DELETEITEMS"),
            "the pin's method spelling: {}",
            deletes[0]
        );
        assert!(
            deletes[0].contains(&format!("PRINCIPAL={AGENT}")),
            "the pin's principal key and value: {}",
            deletes[0]
        );
        assert!(
            deletes[0].contains(&format!("ITEMS[]={ITEM_ID}")),
            "the pin's bracket pair, ServerUtils.cs 365-375: {}",
            deletes[0]
        );
        // The second prim reaches the viewer as its own full block. The drain
        // is destructive, so this pass carries only what arrived since the
        // first: the new prim, and possibly the first prim's rez follow-up
        // repeating it. The new one is the row whose uuid differs.
        let rows = rezzed_parts(&feed);
        assert!(
            rows.iter().any(|row| row.0 != parts[0].0),
            "the second prim does not reach the viewer: {rows:?}"
        );
        let second = rows
            .iter()
            .find(|row| row.0 != parts[0].0)
            .expect("the new prim's row");
        assert_eq!(second.1, "Inv Box", "the second prim takes the item's name");
        assert_eq!(
            second.2,
            [128.0, 128.0, 25.25],
            "the second prim lands on the ray"
        );
        assert_eq!(second.3, AGENT, "the rezzer owns the second prim");
        assert!(second.4.is_nil(), "a no-group packet groups nothing");
        // The link back to the item is set only for a copyable single item
        // (DoPreRezWhenFromItem, 1163–1170): a no-copy item's prim carries
        // the zero id.
        assert!(second.5.is_nil(), "a no-copy item does not link back");
    }

    /// The coalesced-attachment refusal on the worker's whole path (Q571e1):
    /// `GETITEM` answers an item whose `<Flags>` carry `ObjectHasMultipleItems`,
    /// the request carries an attachment point as `AttachmentsModule.cs` 1303
    /// builds it, and the plan the worker hands the frame refuses at
    /// `InventoryAccessModule.cs` 917–922 — so the wearer's feed carries 920's
    /// `SendAlertMessage` text, no prim reaches the viewer, and the item is
    /// neither consumed nor deleted.
    ///
    /// The control is the same request over an item whose flag is clear, and it
    /// is what keeps the first half from passing on a worker that never read the
    /// flags off the wire: that one lands its prim with the seat's point written
    /// onto it, so the refusal above is the item's and not the request's.
    ///
    /// The pin returns null at 921 before it asks the asset service; Ferroan's
    /// worker fetches first and has no client-send path of its own, so the fetch
    /// is spent before the plan refuses. Nothing a viewer reads differs, and
    /// `crates/ferroan-scene/entries/arrival-walk-q571e1.md` records it.
    #[tokio::test]
    async fn a_coalesced_attachment_is_refused_on_the_workers_path_and_an_ordinary_one_seats() {
        use ferroan_scene::inventory_rez::AttachmentRez;

        /// The rezzed part's uuid, name, position and shape state: the seat
        /// writes the attachment point onto the root's `state`, and the drain is
        /// destructive, so one pass collects every field the control reads.
        fn seated_parts(feed: &ViewerFeed) -> Vec<(Uuid, String, [f32; 3], u8)> {
            let mut found: Vec<(Uuid, String, [f32; 3], u8)> = Vec::new();
            feed.drain_pass(
                false,
                &mut found,
                |_, _| true,
                |batch, update| {
                    if let ViewerUpdate::Full { part, .. } = update {
                        let row = (
                            part.uuid,
                            part.name.clone(),
                            part.group_position,
                            part.shape.state,
                        );
                        if !batch.iter().any(|seen| seen.0 == row.0) {
                            batch.push(row);
                        }
                    }
                },
            );
            found
        }

        let (base, services) = mock_services(ItemMode::Coalesced).await;
        let (inventory, assets) = mock_clients(&base);
        let frame = rez_frame(AGENT);
        let feed = attach_viewer(&frame, AGENT).await;
        // 1303's arguments: the bypass set, the intersection true, `RezSelected`
        // and `RemoveItem` both false, and the seat's own point and append.
        let wear = RezObjectRequest {
            attachment: Some(AttachmentRez {
                point: 4,
                append: true,
            }),
            ..request()
        };

        rez_job(
            wear,
            &frame,
            &inventory,
            &assets,
            &Library::root_only("OpenSim Library"),
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;

        let rezzed = seated_parts(&feed);
        let alerts: Vec<String> = feed
            .take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                ferroan_scene::AvatarPacket::Alert(text) => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(
            alerts,
            ["You can't attach multiple objects to one spot"],
            "920's `SendAlertMessage` is the wearer's only answer"
        );
        assert!(
            rezzed.is_empty(),
            "921's null rezzes nothing, so no prim reaches the viewer: {rezzed:?}"
        );
        assert!(
            services.bodies("METHOD=DELETEITEMS").is_empty(),
            "a refused rez consumes nothing whatever the item's copyability"
        );

        // The control: the same request over the copyable item, which the pin
        // rezzes and seats.
        *services
            .mode
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = ItemMode::Copyable;
        rez_job(
            RezObjectRequest {
                attachment: Some(AttachmentRez {
                    point: 4,
                    append: true,
                }),
                ..request()
            },
            &frame,
            &inventory,
            &assets,
            &Library::root_only("OpenSim Library"),
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;
        let seated = seated_parts(&feed);
        assert_eq!(
            seated.len(),
            1,
            "the ordinary attachment rezzes and seats: {seated:?}"
        );
        assert_eq!(seated[0].1, "Inv Box", "the item renames the root");
        assert_eq!(
            seated[0].3, 4,
            "and the seat wrote its point onto the root, which a ground rez \
             leaves at zero"
        );
    }

    /// The item the user inventory lacks is the library's: `LibraryService
    /// .GetItem` (910–914) answers it and the rez proceeds over its asset.
    #[tokio::test]
    async fn a_missing_item_falls_to_the_library_which_rezzes_its_own() {
        let (base, services) = mock_services(ItemMode::Missing).await;
        let (inventory, assets) = mock_clients(&base);
        let dir = TempDir::new("ferroan-rez-library");
        std::fs::write(
            dir.path().join("Libraries.xml"),
            r#"<Nini>
  <Section Name="OpenSim Standard Library">
    <Key Name="RootVersion" Value="429"/>
  </Section>
  <Section Name="Objects Library">
    <Key Name="foldersFile" Value="folders.xml"/>
    <Key Name="itemsFile" Value="items.xml"/>
  </Section>
</Nini>"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("folders.xml"),
            r#"<Nini><Section Name="Object Library">
    <Key Name="folderID" Value="00000112-000f-0000-0000-000100bba001"/>
    <Key Name="parentFolderID" Value="00000112-000f-0000-0000-000100bba000"/>
    <Key Name="name" Value="Object Library"/>
    <Key Name="type" Value="6"/>
  </Section></Nini>"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("items.xml"),
            format!(
                r#"<Nini>
  <Section Name="libbox">
    <Key Name="inventoryID" Value="{ITEM_ID}"/>
    <Key Name="assetID" Value="{ASSET_ID}"/>
    <Key Name="folderID" Value="00000112-000f-0000-0000-000100bba001"/>
    <Key Name="name" Value="Lib Box"/>
    <Key Name="description" Value="library box"/>
    <Key Name="inventoryType" Value="6"/>
  </Section>
</Nini>"#
            ),
        )
        .unwrap();
        let library = Library::open(&dir.path().join("Libraries.xml"), "OpenSim Library").unwrap();
        let frame = rez_frame(AGENT);
        let feed = attach_viewer(&frame, AGENT).await;

        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &library,
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;

        // The inventory read happened and answered nothing.
        assert_eq!(services.bodies("METHOD=GETITEM").len(), 1);
        assert!(services.paths().contains(&format!("/assets/{ASSET_ID}")));
        let parts = rezzed_parts(&feed);
        assert_eq!(parts.len(), 1, "the library item rezzes");
        assert_eq!(parts[0].1, "Lib Box", "the library item renames it");
        assert!(
            services.bodies("METHOD=DELETEITEMS").is_empty(),
            "the library item keeps its default copy permission"
        );
    }

    /// A zero asset id is silent and skips the fetch (950); a sale type the
    /// pin's `byte.Parse` refuses rezzes nothing (776); a service that
    /// answers nothing the library also lacks rezzes nothing (913–914); and
    /// an asset the service lacks reaches the frame as missing, which the
    /// plan turns into the agent alert and no prim.
    #[tokio::test]
    async fn the_silent_and_refused_paths_fetch_no_asset_and_rez_nothing() {
        let (base, services) = mock_services(ItemMode::ZeroAsset).await;
        let (inventory, assets) = mock_clients(&base);
        let frame = rez_frame(AGENT);
        let feed = attach_viewer(&frame, AGENT).await;
        let empty = Library::root_only("OpenSim Library");

        // A zero asset: no asset read, no prim, nothing said.
        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &empty,
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;
        assert!(
            services
                .paths()
                .iter()
                .all(|path| !path.starts_with("/assets/")),
            "a zero asset is never fetched"
        );
        assert!(rezzed_parts(&feed).is_empty());

        // A sale type outside the byte range.
        *services
            .mode
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = ItemMode::BadSale;
        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &empty,
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;
        assert!(
            services
                .paths()
                .iter()
                .all(|path| !path.starts_with("/assets/")),
            "a refused item is never fetched"
        );
        assert!(rezzed_parts(&feed).is_empty());

        // Neither inventory nor library has the item.
        *services
            .mode
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = ItemMode::Missing;
        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &empty,
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;
        assert!(rezzed_parts(&feed).is_empty());
        assert!(services.bodies("METHOD=DELETEITEMS").is_empty());

        // The service fails: the connector's caught exception is a null, the
        // empty library answers null, and nothing is rezzed.
        *services
            .mode
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = ItemMode::Fails;
        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &empty,
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;
        assert!(rezzed_parts(&feed).is_empty());
        assert!(services.bodies("METHOD=DELETEITEMS").is_empty());

        // The asset the service lacks reaches the frame as missing: the plan
        // says the agent alert, and no prim lands. The frame test pins the
        // alert's text against the pin's.
        *services
            .mode
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = ItemMode::Copyable;
        *services
            .asset_missing
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = true;
        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &empty,
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;
        assert!(rezzed_parts(&feed).is_empty());
        let alerts: Vec<String> = feed
            .take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                ferroan_scene::AvatarPacket::AgentAlert(text) => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(
            alerts,
            [format!(
                "Unable to rez: could not find asset {ASSET_ID} for item Inv Box"
            )]
        );
    }

    /// The rezzed object's script item (Q450b): the seed's ids.
    const SCRIPT_ITEM_ID: Uuid = Uuid::from_u128(0x54);
    const SCRIPT_ASSET_ID: Uuid = Uuid::from_u128(0x55);

    /// The seed item and asset id bases of the bound test
    /// (`region.rez-script-seeds`, Q450b): item `0x2000 + i`, asset
    /// `0x1000 + i` — no seed id collides with any of the fixture ids.
    const SEED_ITEM_BASE: u128 = 0x2000;
    const SEED_ASSET_BASE: u128 = 0x1000;

    /// The two seeds' asset ids of the failure-apart test (Q450b's
    /// re-review): `FAIL_ASSET_ID` gets the mock's malformed document and
    /// `SCRIPT_ASSET_ID` is one the service lacks, so one seed lands in
    /// the fetch's `Err` arm and the other in its absence arm.
    const FAIL_ASSET_ID: Uuid = Uuid::from_u128(0x56);
    /// The lacking seed's item id; the failing seed carries `SCRIPT_ITEM_ID`.
    const MISSING_ITEM_ID: Uuid = Uuid::from_u128(0x53);

    /// The rezzed object's script: `state_entry`, then `on_rez` with the
    /// load's parameter, and a `changed` that must stay silent — the rez's
    /// arrival change is 0 (`ArrivalChange`'s `NewRez` default,
    /// `PhloxExecutionScheduler.cs` 619-638), so the pin posts no changed
    /// even with the handler, and a say from `changed` is a wrong
    /// implementation's.
    const SCRIPT_SOURCE: &[u8] = b"default { state_entry() { llSay(0, \"entered\"); } on_rez(integer param) { llSay(0, (string)param); } changed(integer change) { llSay(0, (string)change); } }";

    /// The engine layout the region reads from the shipped ini, as
    /// `region_scripts`' test reads it: the seeds route with it (Q450b).
    fn shipped_engines() -> EngineLayout {
        let server = ferroan_config::Config::parse(
            "[Startup]\nDefaultScriptEngine = \"InWorldz.Phlox\"\n[YEngine]\nEnabled = true\n[InWorldz.Phlox]\nEnabled = true\n",
        )
        .unwrap();
        let layout = crate::config::script_engines(&server).unwrap();
        assert_eq!(layout.default_engine, "InWorldz.Phlox");
        layout
    }

    /// One LSL task-inventory item, as `region_scripts`' test builds it:
    /// the flag is never stored, so a parsed item is always running.
    fn lsl_item(item_id: Uuid, asset_id: Uuid) -> ferroan_scene::InventoryItem {
        ferroan_scene::InventoryItem {
            item_id,
            parent_part_id: Uuid::nil(),
            asset_id,
            parent_id: Uuid::nil(),
            inv_type: ferroan_scene::INV_TYPE_LSL,
            asset_type: 7,
            name: "script".to_owned(),
            description: String::new(),
            creation_date: 0,
            creator_id: Uuid::nil().to_string(),
            xml_creator_data: None,
            owner_id: Uuid::nil(),
            last_owner_id: Uuid::nil(),
            group_id: Uuid::nil(),
            next_permissions: 0,
            current_permissions: 0,
            base_permissions: 0,
            everyone_permissions: 0,
            group_permissions: 0,
            flags: 0,
            experience_id: Uuid::nil(),
            running: true,
            perms_granter: Uuid::nil(),
            perms_mask: 0,
            owner_changed: false,
        }
    }

    /// `asset_data()` with one LSL script item in the part's task inventory,
    /// as a stored object carrying a script is stored.
    fn scripted_asset_data(script_item: Uuid, script_asset: Uuid) -> Vec<u8> {
        let mut part = blank_part();
        part.uuid = Uuid::from_u128(0x61);
        part.name = "Stored Name".into();
        part.owner_id = AGENT;
        part.owner_mask = PERM_ALL_AND_EXPORT;
        part.base_mask = PERM_ALL_AND_EXPORT;
        part.next_owner_mask = PERM_MOVE | PERM_TRANSFER;
        part.shape.pcode = 9;
        part.shape.scale = [0.5; 3];
        part.items.push(lsl_item(script_item, script_asset));
        let group = ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        };
        let mut data = to_original_xml(&group).into_bytes();
        data.push(0);
        data
    }

    /// `scripted_asset_data`'s object with `count` LSL items in the part's
    /// task inventory, each with its own item and asset id in inventory
    /// order — the fan-out one rez drives (Q450b's bound).
    fn many_scripted_asset_data(count: usize) -> Vec<u8> {
        let mut part = blank_part();
        part.uuid = Uuid::from_u128(0x61);
        part.name = "Stored Name".into();
        part.owner_id = AGENT;
        part.owner_mask = PERM_ALL_AND_EXPORT;
        part.base_mask = PERM_ALL_AND_EXPORT;
        part.next_owner_mask = PERM_MOVE | PERM_TRANSFER;
        part.shape.pcode = 9;
        part.shape.scale = [0.5; 3];
        for index in 0..count {
            part.items.push(lsl_item(
                Uuid::from_u128(SEED_ITEM_BASE + index as u128),
                Uuid::from_u128(SEED_ASSET_BASE + index as u128),
            ));
        }
        let group = ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        };
        let mut data = to_original_xml(&group).into_bytes();
        data.push(0);
        data
    }

    /// `scripted_asset_data`'s object with the failure-apart test's two LSL
    /// items: the failing seed (`SCRIPT_ITEM_ID`, `fail_asset`) and the
    /// lacking one (`MISSING_ITEM_ID`, `miss_asset`), in inventory order.
    fn split_outcome_asset_data(fail_asset: Uuid, miss_asset: Uuid) -> Vec<u8> {
        let mut part = blank_part();
        part.uuid = Uuid::from_u128(0x61);
        part.name = "Stored Name".into();
        part.owner_id = AGENT;
        part.owner_mask = PERM_ALL_AND_EXPORT;
        part.base_mask = PERM_ALL_AND_EXPORT;
        part.next_owner_mask = PERM_MOVE | PERM_TRANSFER;
        part.shape.pcode = 9;
        part.shape.scale = [0.5; 3];
        part.items.push(lsl_item(SCRIPT_ITEM_ID, fail_asset));
        part.items.push(lsl_item(MISSING_ITEM_ID, miss_asset));
        let group = ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        };
        let mut data = to_original_xml(&group).into_bytes();
        data.push(0);
        data
    }

    /// Wait until the delivery thread has built `count` channel-0 packets,
    /// then a short window that must add none (as `region_scripts`' waits):
    /// a say delivered twice, or a `changed` the rez should not have posted,
    /// fails the second assertion.
    async fn wait_built(chat: &Arc<Mutex<StartChat>>, count: usize) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while chat
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .built()
            < count
        {
            assert!(
                std::time::Instant::now() < until,
                "only {} packets were built",
                chat.lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .built()
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert_eq!(
            chat.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .built(),
            count,
            "a say was delivered twice"
        );
    }

    /// The bound's refusals so far, read off the diag counter — as
    /// `grid.rs`' `neighbour_dns_refusals` reads its own id.
    fn rez_script_seed_refusals() -> u64 {
        let prefix =
            "ferroan_limit_hits_total{limit=\"region.rez-script-seeds\",action=\"refuse\"} ";
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The capture writer `terrain_save`'s retry test installs: the lines
    /// one test's subscriber formats, so the test reads the worker's own
    /// warn lines and its summary instead of timing them.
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

    /// The worker's end to end (Q450b): the rezzed object's script starts
    /// through the rez door — `state_entry`, then `on_rez` with the agent
    /// door's start parameter 0, and no `changed`, the `NewRez` arrival
    /// posting none — its says reach the seated viewer through the region's
    /// chat route, and the pin's order holds on the wire: the script asset
    /// is fetched, the scripts start, and only then is the consumed no-copy
    /// item deleted (`InventoryAccessModule.cs` 1114 before
    /// `DoPostRezWhenFromItem` 1319–1330).
    #[tokio::test]
    async fn the_worker_starts_the_rezzed_scripts_before_deleting_a_consumed_one() {
        let (base, services) = mock_services(ItemMode::NoCopy).await;
        *services
            .script
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            Some((SCRIPT_ASSET_ID, SCRIPT_SOURCE.to_vec()));
        *services
            .object
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            Some(scripted_asset_data(SCRIPT_ITEM_ID, SCRIPT_ASSET_ID));
        let (inventory, assets) = mock_clients(&base);
        let frame = rez_frame(AGENT);
        let feed = attach_viewer(&frame, AGENT).await;

        // The region's chat route, seated for the rezzer: the rezzed
        // object's says ride it, as the region-start walk's says do.
        let seats: Arc<Mutex<Option<ChatListener>>> = Arc::new(Mutex::new(None));
        let chat = Arc::new(Mutex::new(StartChat::new(&frame)));
        {
            let seats = Arc::clone(&seats);
            chat.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .set_audience(Arc::new(move || {
                    seats
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .as_ref()
                        .map_or_else(ChatAudience::empty, ChatListener::audience)
                }));
        }
        *seats.lock().unwrap_or_else(|poison| poison.into_inner()) =
            Some(ChatListener::seat(AGENT, "Rez"));

        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &Library::root_only("OpenSim Library"),
            true,
            false,
            "Fixture",
            &shipped_engines(),
            Some(&chat),
        )
        .await;

        let parts = rezzed_parts(&feed);
        assert_eq!(parts.len(), 1, "the prim lands");
        // The post order and the parameter: `state_entry` says first, the
        // `on_rez` says the load's parameter 0 next, and the `changed` the
        // rez's arrival does not post never says.
        wait_built(&chat, 2).await;
        let heard = seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .as_mut()
            .expect("the seat")
            .take();
        let messages: Vec<String> = heard
            .iter()
            .map(|packet| ferroan_protocol::field_str(&packet.chat_data.message))
            .collect();
        assert_eq!(
            messages,
            ["entered", "0"],
            "the pin's post order and the agent door's parameter"
        );

        // The pin's order on the wire: the script asset fetch precedes the
        // consumed item's delete, and the delete happened (no-copy).
        let recorded = services
            .recorded
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let script_at = recorded
            .iter()
            .position(|(path, _)| path == &format!("/assets/{SCRIPT_ASSET_ID}"))
            .expect("the script asset was fetched");
        let delete_at = recorded
            .iter()
            .position(|(_, body)| body.contains("METHOD=DELETEITEMS"))
            .expect("the consumed item is deleted");
        assert!(
            script_at < delete_at,
            "the scripts start before the delete: {recorded:?}"
        );
    }

    /// The `DisableScripts` setting gates the seeds (Q450b, and read live off
    /// the frame since Q450e's review): the pin's `CreateScriptInstance`
    /// returns before starting the item (`SceneObjectPartInventory.cs` 494),
    /// so no script asset is fetched and nothing is said — while the rez
    /// itself happens and the consumed item is still deleted, the object
    /// having landed. The walk reads the frame's live flag at each script's
    /// admission, which [`open_with_scripts_disabled`] moves the way the
    /// estate's write does; the stored row plays no part here.
    #[tokio::test]
    async fn the_disabled_setting_passes_the_scripts_over_but_still_rezzes_and_deletes() {
        let (base, services) = mock_services(ItemMode::NoCopy).await;
        *services
            .script
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            Some((SCRIPT_ASSET_ID, SCRIPT_SOURCE.to_vec()));
        *services
            .object
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            Some(scripted_asset_data(SCRIPT_ITEM_ID, SCRIPT_ASSET_ID));
        let (inventory, assets) = mock_clients(&base);
        let frame = rez_frame(AGENT);
        open_with_scripts_disabled(&frame).await;
        let feed = attach_viewer(&frame, AGENT).await;
        let chat = Arc::new(Mutex::new(StartChat::new(&frame)));

        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &Library::root_only("OpenSim Library"),
            true,
            false,
            "Fixture",
            &shipped_engines(),
            Some(&chat),
        )
        .await;

        assert!(
            !services
                .paths()
                .contains(&format!("/assets/{SCRIPT_ASSET_ID}")),
            "a disabled region never fetches the script asset"
        );
        assert_eq!(rezzed_parts(&feed).len(), 1, "the prim still lands");
        assert_eq!(
            services.bodies("METHOD=DELETEITEMS").len(),
            1,
            "the consumed item is still deleted"
        );
        assert_eq!(
            chat.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .built(),
            0,
            "nothing was said"
        );
    }

    /// The fan-out bound (Q450b, `region.rez-script-seeds`): an object whose
    /// task inventory carries one more LSL item than the bound still rezzes
    /// and still deletes the consumed item, but only the bound's many seeds
    /// fetch — in the object's inventory order — and the refusal reports
    /// through ferroan-diag. The counts are literals and not the constant's:
    /// without the bound every seed fetches (257), a bound that kept the
    /// wrong end leaves the first seed's fetch missing, and a bound that
    /// reports nothing leaves the counter where it was.
    #[tokio::test]
    async fn the_rez_bounds_its_script_seeds_and_reports_the_rest() {
        let (base, services) = mock_services(ItemMode::NoCopy).await;
        // No script answer is configured: every seed's fetch answers the
        // service's absence, and the bound is measured on the wire, where
        // every fetch is recorded whatever the outcome.
        *services
            .object
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(many_scripted_asset_data(257));
        let (inventory, assets) = mock_clients(&base);
        let frame = rez_frame(AGENT);
        let feed = attach_viewer(&frame, AGENT).await;

        let refusals_before = rez_script_seed_refusals();
        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &Library::root_only("OpenSim Library"),
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;

        // The bound is the script fan-out's, not the rez's: the prim lands
        // and the consumed no-copy item is still deleted.
        let parts = rezzed_parts(&feed);
        assert_eq!(parts.len(), 1, "the prim lands");
        let recorded = services
            .recorded
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let seed_fetches: Vec<String> = recorded
            .iter()
            .filter(|(path, _)| {
                (SEED_ASSET_BASE..SEED_ASSET_BASE + 257)
                    .any(|id| path == &format!("/assets/{}", Uuid::from_u128(id)))
            })
            .map(|(path, _)| path.clone())
            .collect();
        assert_eq!(
            seed_fetches.len(),
            256,
            "the bound starts at most its many seeds: {recorded:?}"
        );
        // Inventory order: the first seed fetched, the one past the bound not.
        assert!(
            seed_fetches.contains(&format!("/assets/{}", Uuid::from_u128(SEED_ASSET_BASE))),
            "the first seed fetches"
        );
        assert!(
            !seed_fetches.contains(&format!(
                "/assets/{}",
                Uuid::from_u128(SEED_ASSET_BASE + 256)
            )),
            "the seed past the bound stays unstarted"
        );
        assert!(
            recorded
                .iter()
                .any(|(_, body)| body.contains("METHOD=DELETEITEMS")),
            "the consumed item is still deleted"
        );
        assert!(
            rez_script_seed_refusals() > refusals_before,
            "the refusal reports through ferroan-diag"
        );
    }

    /// The seed's asset the service lacks (Q450b): the item is skipped with
    /// the pin's `StoreScriptError` text ("asset ID {0} could not be found",
    /// `SceneObjectPartInventory.cs` 536-544), the object still lands, and
    /// the consumed delete still follows.
    #[tokio::test]
    async fn a_missing_script_asset_skips_the_item_and_the_delete_follows() {
        let (base, services) = mock_services(ItemMode::NoCopy).await;
        // No script asset configured: the id the object names is one the
        // service lacks.
        *services
            .object
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            Some(scripted_asset_data(SCRIPT_ITEM_ID, SCRIPT_ASSET_ID));
        let (inventory, assets) = mock_clients(&base);
        let frame = rez_frame(AGENT);
        let feed = attach_viewer(&frame, AGENT).await;
        let chat = Arc::new(Mutex::new(StartChat::new(&frame)));

        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &Library::root_only("OpenSim Library"),
            true,
            false,
            "Fixture",
            &shipped_engines(),
            Some(&chat),
        )
        .await;

        assert!(
            services
                .paths()
                .contains(&format!("/assets/{SCRIPT_ASSET_ID}")),
            "the seed's asset was asked for"
        );
        assert_eq!(rezzed_parts(&feed).len(), 1, "the prim still lands");
        assert_eq!(
            services.bodies("METHOD=DELETEITEMS").len(),
            1,
            "the consumed item is still deleted"
        );
        assert_eq!(
            chat.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .built(),
            0,
            "the skipped item said nothing"
        );
    }

    /// A seed the asset service fails to answer is kept apart from a seed
    /// whose asset it lacks (Q450b, the re-review's check-4 finding): the
    /// client maps every non-success status to absence
    /// (`remote_asset.rs` 81-82), so the failure the `Err` arm sees is the
    /// malformed document's — the mock answers one seed's id with a
    /// document `decode_asset` refuses on its shape and 404s the other's.
    /// Swapping the two arms or collapsing either into the other moves the
    /// per-seed text or the counts, and this test reads both.
    #[tokio::test]
    async fn a_seed_whose_asset_service_fails_is_kept_apart_from_a_missing_one() {
        let (base, services) = mock_services(ItemMode::NoCopy).await;
        *services
            .object
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            Some(split_outcome_asset_data(FAIL_ASSET_ID, SCRIPT_ASSET_ID));
        *services
            .invalid_asset
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(FAIL_ASSET_ID);
        // No script answer is configured: `SCRIPT_ASSET_ID` is one the
        // service lacks.

        // This thread's default subscriber, as `terrain_save`'s retry test
        // installs it: the current-thread runtime polls the job here, so
        // the worker's warn lines and its summary reach the capture. A
        // global install would be process-wide state shared with every
        // other test in the binary.
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);

        let (inventory, assets) = mock_clients(&base);
        let frame = rez_frame(AGENT);
        let feed = attach_viewer(&frame, AGENT).await;
        let chat = Arc::new(Mutex::new(StartChat::new(&frame)));

        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &Library::root_only("OpenSim Library"),
            true,
            false,
            "Fixture",
            &shipped_engines(),
            Some(&chat),
        )
        .await;

        let mut text = String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .expect("the subscriber formats UTF-8");
        // The three outcome lines are production callsites every rez test
        // in the binary shares, and a callsite's interest is cached
        // process-wide on its first hit. That first hit can be a sibling
        // seed-loop test: its thread has no subscriber of its own and no
        // global one to fall back to (the console's install lands later in
        // the run, and a filtered run never lands it), so its registration
        // resolves to the none dispatcher, and the cached `Interest::never`
        // macro-gates this thread's capture at that callsite for the rest
        // of the binary. The failed-fetch line's callsite is hit only here,
        // so it registers through this thread's subscriber and always
        // arrives — a run that keeps the failure line and loses the
        // absence and summary lines has been through this. A callsite
        // registers once, so recomputing every callsite's interest against
        // this thread's subscriber undoes the raced registration, and the
        // re-drive replays the same two seeds through the same function.
        // Neither seed is fetchable — the mock's shape refusal and its
        // absence are the point — so the re-drive starts no script, says
        // nothing and deletes nothing: the assertions below still read one
        // rez, one delete and a silent chat.
        let captured = |text: &str| {
            text.contains(&format!(
                "asset service failed for asset ID {FAIL_ASSET_ID}"
            )) && text.contains(&format!("asset ID {SCRIPT_ASSET_ID} could not be found"))
                && text.contains("1 missing assets, 1 fetch failures")
        };
        for _ in 0..3 {
            if captured(&text) {
                break;
            }
            tracing::callsite::rebuild_interest_cache();
            start_rez_scripts(
                &frame,
                &assets,
                &shipped_engines(),
                Some(&chat),
                REZ_START_PARAMETER,
                vec![
                    RegionScriptItem {
                        item_id: SCRIPT_ITEM_ID,
                        part_id: Uuid::nil(),
                        asset_id: FAIL_ASSET_ID,
                    },
                    RegionScriptItem {
                        item_id: MISSING_ITEM_ID,
                        part_id: Uuid::nil(),
                        asset_id: SCRIPT_ASSET_ID,
                    },
                ],
            )
            .await;
            text = String::from_utf8(
                lines
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .clone(),
            )
            .expect("the subscriber formats UTF-8");
        }
        // Each seed's outcome names its own asset id, and neither names
        // the other's.
        assert!(
            text.contains(&format!(
                "asset service failed for asset ID {FAIL_ASSET_ID}"
            )),
            "the failed fetch reports as a service failure: {text}"
        );
        assert!(
            !text.contains(&format!("asset ID {FAIL_ASSET_ID} could not be found")),
            "the failed fetch is not the absence: {text}"
        );
        assert!(
            text.contains(&format!("asset ID {SCRIPT_ASSET_ID} could not be found")),
            "the absent asset reports as the pin's text: {text}"
        );
        assert!(
            !text.contains(&format!(
                "asset service failed for asset ID {SCRIPT_ASSET_ID}"
            )),
            "the absent asset is not the service failure: {text}"
        );
        // The summary counts each outcome once.
        assert!(
            text.contains("1 missing assets, 1 fetch failures"),
            "the summary counts one of each: {text}"
        );
        // The rez itself and the consumed delete are unaffected, and
        // neither seed said anything.
        assert_eq!(rezzed_parts(&feed).len(), 1, "the prim lands");
        assert_eq!(
            services.bodies("METHOD=DELETEITEMS").len(),
            1,
            "the consumed item is still deleted"
        );
        assert_eq!(
            chat.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .built(),
            0,
            "neither seed said anything"
        );
    }

    /// The stored-scene round trip (Q450b): the rezzed object's script
    /// starts at its rez — the walk above runs it — and the object survives
    /// the region's backup and reopen as a stored group whose scripts the
    /// region start starts with the region start's own semantics:
    /// `state_entry`, then `changed(0x400)`, and no `on_rez`. The reopen is
    /// a region start (`Scene.Inventory.cs` 75), not a rez, and the pin does
    /// not persist the start parameter across restarts (SVC-2251): the
    /// instance keeps the rez's one in memory, and the store carries no
    /// trace of it. The task inventory rides the part into the backup — the
    /// item's row is what the reopen's walk offers — so the script comes
    /// back and runs.
    #[tokio::test]
    async fn a_rezzed_scripts_object_reopens_as_a_region_start() {
        // The store: the region fixture copied, and the test's own region —
        // the fixture's seeded rows live in another one and stay out of
        // every reading.
        let dir = TempDir::new("ferroan-q450b-roundtrip");
        let path = dir.path().join("objects.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/objects.db"),
            &path,
        )
        .unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        let region = Uuid::parse_str("00000000-0000-4000-8000-000000000450").unwrap();
        let store = crate::config::ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };

        // The mock services: the scripted object, copyable so nothing is
        // deleted and the folder keeps its shape.
        let (base, services) = mock_services(ItemMode::Copyable).await;
        *services
            .script
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            Some((SCRIPT_ASSET_ID, SCRIPT_SOURCE.to_vec()));
        *services
            .object
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            Some(scripted_asset_data(SCRIPT_ITEM_ID, SCRIPT_ASSET_ID));
        let (inventory, assets) = mock_clients(&base);
        let frame = rez_frame(AGENT);

        // The writer over the copied fixture, the way the region wires it
        // (`main.rs` `start_object_backup`), and the backup policy the
        // forced collection needs: `periodic` stays off, as the Q213
        // test's comment says.
        let inbox = frame
            .take_backup_inbox()
            .expect("the frame has a backup inbox");
        let _writer = crate::objects::spawn_backup_writer(
            inbox,
            store,
            region,
            DefaultParcel {
                id: Uuid::nil(),
                owner: Uuid::nil(),
                claim_date: 0,
                local_id: 1,
            },
        );
        frame
            .install_backup(BackupPolicy {
                use_backup: true,
                periodic: false,
                ..Default::default()
            })
            .expect("the frame takes the policy request")
            .wait()
            .await
            .expect("the policy installs");

        // The rez: the worker's own job, the object landing with its script
        // started at the rez — the walk above is what asserts that half.
        rez_job(
            request(),
            &frame,
            &inventory,
            &assets,
            &Library::root_only("OpenSim Library"),
            true,
            false,
            "Fixture",
            &shipped_engines(),
            None,
        )
        .await;

        // The shutdown backup: the frame's own collection over the writer,
        // and the batch acknowledged before the store is read. The rezzed
        // item's own id is read off the collected batch: the rez's
        // `ResetIDs` gave every task item a random id
        // (`SceneObjectGroup.ResetIDs` 3971–3983 — the pin's own new-id
        // behavior `CarriedStateTests.cs` asserts with its
        // `Assert.NotEqual(item, newItem)`), and the store carries that id,
        // not the source item's, back.
        let answer = frame
            .force_backup()
            .expect("the frame collects a backup")
            .wait()
            .await
            .expect("the backup collects");
        let batch = answer.batch;
        assert!(
            !batch.save.is_empty(),
            "the rezzed object is not in the backup"
        );
        let rezzed_item_id = batch
            .save
            .iter()
            .flat_map(|group| group.parts.iter())
            .flat_map(|part| part.items.iter())
            .find(|item| {
                item.asset_id == SCRIPT_ASSET_ID && item.inv_type == ferroan_scene::INV_TYPE_LSL
            })
            .map(|item| item.item_id)
            .expect("the backup collected the rezzed script item");
        assert_eq!(
            rezzed_item_id.get_version_num(),
            4,
            "the rez did not give the task item the pin's random id"
        );
        assert_ne!(
            rezzed_item_id, SCRIPT_ITEM_ID,
            "the source item's id survived"
        );
        let (tx, ack) = tokio::sync::oneshot::channel();
        assert!(answer.land.is_empty(), "a rez queues no parcel store write");
        frame
            .backup_sender()
            .send(QueuedBackup {
                batch,
                land: None,
                removals: answer.removals,
                done: Some(tx),
                finish: false,
            })
            .await
            .unwrap();
        ack.await.unwrap().expect("the batch wrote");

        // The reopen: a fresh frame over the stored groups, and the
        // region's own walk over them.
        let stored = open_objects(&connection, region, ObjectStoreKind::Sqlite)
            .await
            .expect("the store opens");
        let reopened = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(stored), None).expect("the frame opens"),
        );
        let mut chat = StartChat::new(&reopened);
        let records = start_loaded_scripts(
            &reopened,
            Some(&assets),
            false,
            &shipped_engines(),
            &mut chat,
        )
        .await;
        chat.close();

        // The walk offered the reopened item, and the region start ran it
        // with its own semantics: `state_entry`, the arrival changed, and
        // no `on_rez` — the rez's post and parameter do not survive the
        // store.
        assert_eq!(
            records.len(),
            1,
            "the reopened store does not hold the one LSL item: {records:?}"
        );
        assert_eq!(
            records[0].item_id, rezzed_item_id,
            "the store did not carry the rezzed item's own id back"
        );
        assert_eq!(records[0].asset_id, SCRIPT_ASSET_ID);
        match &records[0].outcome {
            RegionScriptOutcome::Started {
                ran_state_entry,
                ran_changed,
                ran_on_rez,
                says,
                ..
            } => {
                assert!(*ran_state_entry);
                assert!(*ran_changed, "the region start's arrival change is posted");
                assert!(
                    !ran_on_rez,
                    "the reopen is a region start, not a rez: no on_rez runs"
                );
                let messages: Vec<&[u8]> = says.iter().map(|say| say.message.as_slice()).collect();
                assert_eq!(
                    messages,
                    vec![&b"entered"[..], &b"1024"[..]],
                    "the region start's says: the entry, and the arrival change the script \
                     says back (no `rez` line: the reopen is not a rez)"
                );
            }
            other => panic!("the reopened script did not start: {other:?}"),
        }
    }
}
