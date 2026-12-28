// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's script-rez worker (Q450d, P4.G6.4d): one task drains the
//! queue the frame's admitted script rez jobs arrive on, reads the object
//! asset and hands it back through [`TerrainFrame::script_rez_asset`].
//!
//! The split is the one [`crate::rez_drive`] runs for the agent's own
//! inventory: the frame thread owns the scene state and does no I/O (D39), so
//! [`TerrainFrame::script_rez`] answers every refusal that reads no asset at
//! once and queues the jobs that reached the object. C# reads the asset
//! synchronously inside `Scene.RezObject`
//! (`SceneObjectPartInventory.cs` 1241, `Scene.AssetService.Get`), on the
//! script's own async worker, and Ferroan's equivalent of that worker is this
//! task.
//!
//! One task, so one job at a time, and the hold is the worker's: it takes a job
//! off the queue and keeps that job's reply sender across the whole `get_asset`
//! await, so a slow asset service parks every queued caller for up to the
//! client's thirty-second timeout (`crates/ferroan-region/src/main.rs` 986).
//! The pin does not narrow this — each script's rez runs to completion on its
//! own async worker. The queue's own slot frees when `recv` takes the job, so a
//! region at its bound keeps admitting and every job behind a slow read waits
//! for it. The serial drain is Ferroan's bound and the shape [`crate::rez_drive`]
//! runs for the agent's inventory rez; overlapping the reads would put a task on
//! the region's per call, which D6 does not allow.
//!
//! A lookup that fails is the pin's null: `AssetService.Get` answers null for
//! an asset that is not there and for an outage alike
//! (`LocalAssetServiceConnector.cs` 139–163), and
//! [`TerrainFrame`]'s plan turns a null into `RezChecked`'s
//! "The object failed to rez" answer (`LSLSystemAPI.cs` 6490–6495). The bytes
//! the asset service returns are bounded before they are read: the service's
//! own reply ceiling (`http.asset-body`) and the object-document ceiling the
//! plan's reader applies (`object.xml-bytes`, in docs/limits/).
//!
//! The job's owner's group memberships are read in the same round trip (Q876's
//! second review finding). The pin's `Scene.RezObject` hands
//! `PermissionsModule.CanRezObject` the source part's `OwnerID`
//! (`Scene.Inventory.cs` 3498) and that call asks the group service for the
//! parcel's group by UUID (`PermissionsModule.cs` 1814, 1816) — no presence and
//! no client cache — so a script whose owner logged out still rez'd on that
//! owner's group powers at Pin10. The frame thread does no I/O (D39) and the
//! scene's copy of those powers is keyed by an agent with an open viewer, so the
//! worker carries the map back beside the asset and the plan's parcel gate reads
//! it. A failed fetch is the pin's null here as well: `GroupMemberPowers`
//! answers false when the connector fails (546–560), which is an empty map.
//!
//! Shutdown aborts the task, as it aborts the copy and rez workers: a rez in
//! flight is abandoned the way the pin's handler thread dies with the process,
//! and the caller's reply channel drops with the task instead of hanging it.

use std::collections::BTreeMap;
use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::inventory_rez::RezAsset;
use ferroan_scene::script_rez::{RezJob, ScriptRezAnswer};
use tokio::sync::{mpsc::Receiver, oneshot::Sender};

use crate::groups::GroupsClient;
use crate::remote_asset::AssetClient;

/// Spawn the one script-rez worker. The inbox comes from
/// [`TerrainFrame::script_rez_inbox`]; `assets` is the region's asset service
/// client, the same one the agent's rez worker reads, and `groups` is the
/// region's groups client, which the job's owner's memberships are read from
/// beside the asset (Q876's second review finding).
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: Receiver<(RezJob, Sender<ScriptRezAnswer>)>,
    assets: AssetClient,
    groups: GroupsClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(frame, inbox, assets, groups).await })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: Receiver<(RezJob, Sender<ScriptRezAnswer>)>,
    assets: AssetClient,
    groups: GroupsClient,
) {
    while let Some((job, reply)) = inbox.recv().await {
        let asset_id = job.item.asset_id;
        // The two reads the pin makes for this one rez, together: `Scene.RezObject`
        // reads the asset and `PermissionsModule.CanRezObject` the owner's
        // parcel-group membership, and the frame thread can run neither (D39).
        // `join!` polls both on this task and starts no second one, so the
        // serial drain above is unchanged and the rez's wait is the slower of the
        // two reads rather than their sum.
        let owner = job.owner;
        let (asset, memberships) =
            tokio::join!(assets.get_asset(asset_id), groups.memberships(owner),);
        let asset = match asset {
            Ok(Some(data)) => RezAsset::Data(data),
            Ok(None) => RezAsset::Missing,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the asset service failed for asset {asset_id}: {error}; the pin's Get answers null and the rez says the object failed to rez"
                );
                RezAsset::Missing
            }
        };
        let memberships = match memberships {
            Ok(map) => map,
            Err(error) => {
                // The pin's null for a failed connector fetch: `GroupMemberPowers`
                // answers false when `GroupsModule.GetMembershipData` fails
                // (546–560), so an empty map refuses the group terms and leaves
                // the parcel's own owner and `CreateObject` arms to answer.
                tracing::warn!(
                    "ferroan-region: the groups service failed for owner {owner}: {error}; the pin's GroupMemberPowers answers false and the rez reads no group powers"
                );
                BTreeMap::new()
            }
        };
        if let Err(error) = frame.script_rez_asset(job, reply, asset, memberships) {
            // The reply went with the job, so a failed send leaves the caller's
            // channel dropped and its wait ended, not hung.
            tracing::warn!(
                "ferroan-region: the script rez of asset {asset_id} was not queued: {error}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::time::Duration;

    use ferroan_scene::script_rez::{Refusal, ScriptRezRequest};
    use ferroan_scene::{ASSET_TYPE_OBJECT, INV_TYPE_OBJECT, ObjectGroup, blank_part};
    use ferroan_scripting::SceneOwner;
    use ferroan_types::PERM_ALL_EFFECTIVE;
    use uuid::Uuid;

    const PRIM: u128 = 0x6101;
    const OWNER: u128 = 0x6202;
    const ITEM: u128 = 0x6103;
    const ASSET: u128 = 0x6104;
    const AT: [f32; 3] = [128.0, 128.0, 25.0];

    /// One prim holding one object item, the shape [`TerrainFrame::script_rez`]
    /// admits, so the call reaches the queue and this worker owns what happens
    /// next. The frame carries no parcel map and needs none: `script_rez::plan`
    /// returns on `RezAsset::Missing` at its first arm, before it asks the scene
    /// anything, so the parcel gate is not what refuses here.
    fn prim_frame() -> Arc<TerrainFrame> {
        let mut part = blank_part();
        part.uuid = Uuid::from_u128(PRIM);
        part.group_position = AT;
        part.shape.pcode = 9;
        part.name = "Prim".to_owned();
        part.owner_id = Uuid::from_u128(OWNER);
        part.items = vec![object_item()];
        Arc::new(
            TerrainFrame::with_objects(
                None,
                Arc::new(vec![ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part],
                }]),
                None,
            )
            .expect("a frame over one prim"),
        )
    }

    /// The object item the prim holds, with the permissions the scene crate's
    /// own queue tests give it: an `InventoryType.Object` row named `box`,
    /// copyable and running, which is what `RezChecked`'s lookup and type check
    /// admit. `blank_item` stays inside the scene crate, so the row is written
    /// out whole.
    fn object_item() -> ferroan_scene::InventoryItem {
        ferroan_scene::InventoryItem {
            item_id: Uuid::from_u128(ITEM),
            parent_part_id: Uuid::nil(),
            asset_id: Uuid::from_u128(ASSET),
            parent_id: Uuid::nil(),
            inv_type: INV_TYPE_OBJECT,
            asset_type: ASSET_TYPE_OBJECT,
            name: "box".to_owned(),
            description: String::new(),
            creation_date: 0,
            creator_id: Uuid::nil().to_string(),
            xml_creator_data: None,
            owner_id: Uuid::from_u128(OWNER),
            last_owner_id: Uuid::nil(),
            group_id: Uuid::nil(),
            next_permissions: PERM_ALL_EFFECTIVE,
            current_permissions: PERM_ALL_EFFECTIVE,
            base_permissions: PERM_ALL_EFFECTIVE,
            everyone_permissions: PERM_ALL_EFFECTIVE,
            group_permissions: PERM_ALL_EFFECTIVE,
            flags: 0,
            experience_id: Uuid::nil(),
            running: true,
            perms_granter: Uuid::nil(),
            perms_mask: 0,
        }
    }

    fn request() -> ScriptRezRequest {
        ScriptRezRequest {
            caller: SceneOwner::Part(Uuid::from_u128(PRIM)),
            item: "box".to_owned(),
            position: AT,
            velocity: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            parameter: 7,
            at_root: false,
        }
    }

    /// A port nothing listens on. `AssetClient::get_asset` turns the connect
    /// error into `Err` (`remote_asset.rs` 100–107), which is one of the two
    /// branches this worker maps onto the pin's null: `AssetService.Get` answers
    /// null for an asset that is not there and for an outage alike
    /// (`LocalAssetServiceConnector.cs` 139–163). The test does not depend on
    /// which of the two it gets — a refused connect, a reset, a 404 and an
    /// undecodable body all land on `RezFailed` — so an ephemeral port another
    /// process has taken in the meantime cannot change the answer.
    fn closed_port() -> AssetClient {
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .expect("an ephemeral port");
        let port = listener.local_addr().expect("its address").port();
        drop(listener);
        AssetClient::new(&format!("http://127.0.0.1:{port}"), reqwest::Client::new())
            .expect("the client takes any URI")
    }

    /// A failed lookup still answers the caller. The reply rides inside the job,
    /// so a worker that took the job and called the frame nothing would drop the
    /// sender and end the caller's wait on a dropped channel rather than hang it:
    /// the timeout is what turns a true hang into a failure rather than a stall.
    #[tokio::test]
    async fn a_failed_asset_lookup_answers_the_caller_rather_than_hanging() {
        let frame = prim_frame();
        let assets = closed_port();
        let inbox = frame
            .script_rez_inbox()
            .expect("the frame has a script-rez queue");
        let worker = spawn(Arc::clone(&frame), inbox, assets, GroupsClient::default());

        let call = frame
            .script_rez(request())
            .expect("the call is made on a live frame");
        let answer = tokio::time::timeout(Duration::from_secs(60), call.wait())
            .await
            .expect("the worker answers rather than leaving the caller waiting");
        let answer = answer.expect("a live frame answers its own call");
        assert_eq!(
            answer.refusal,
            Some(Refusal::RezFailed),
            "the plan's answer for an asset the service did not return"
        );
        // The text is the second half of the proof that the answer came from the
        // placement and not from an admission refusal: `checked` answers a host
        // the scene does not hold with the same variant and `error: None`, so a
        // call refused at the door would pass the variant alone.
        assert_eq!(
            answer.error.as_deref(),
            Some(
                "Object 'Prim' is unable to create object 'box' at <128,128,25>. \
                 The object failed to rez"
            ),
            "the pin's text for the null, quoted whole rather than read off the code"
        );
        assert!(!answer.rezzed(), "nothing was rezzed");
        worker.abort();
    }
}
