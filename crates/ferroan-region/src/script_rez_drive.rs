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
//! A lookup that fails is the pin's null: `AssetService.Get` answers null for
//! an asset that is not there and for an outage alike
//! (`LocalAssetServiceConnector.cs` 139–163), and
//! [`TerrainFrame`]'s plan turns a null into `RezChecked`'s
//! "The object failed to rez" answer (`LSLSystemAPI.cs` 6490–6495). The bytes
//! the asset service returns are bounded before they are read: the service's
//! own reply ceiling (`http.asset-body`) and the object-document ceiling the
//! plan's reader applies (`object.xml-bytes`, docs/LIMITS.md).
//!
//! Shutdown aborts the task, as it aborts the copy and rez workers: a rez in
//! flight is abandoned the way the pin's handler thread dies with the process,
//! and the caller's answer is the frame's stopped error rather than a hang.

use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::inventory_rez::RezAsset;
use ferroan_scene::script_rez::{RezJob, ScriptRezAnswer};
use tokio::sync::{mpsc::Receiver, oneshot::Sender};

use crate::remote_asset::AssetClient;

/// Spawn the one script-rez worker. The inbox comes from
/// [`TerrainFrame::script_rez_inbox`]; `assets` is the region's asset service
/// client, the same one the agent's rez worker reads.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: Receiver<(RezJob, Sender<ScriptRezAnswer>)>,
    assets: AssetClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(frame, inbox, assets).await })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: Receiver<(RezJob, Sender<ScriptRezAnswer>)>,
    assets: AssetClient,
) {
    while let Some((job, reply)) = inbox.recv().await {
        let asset_id = job.item.asset_id;
        let asset = match assets.get_asset(asset_id).await {
            Ok(Some(data)) => RezAsset::Data(data),
            Ok(None) => RezAsset::Missing,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the asset service failed for asset {asset_id}: {error}; the pin's Get answers null and the rez says the object failed to rez"
                );
                RezAsset::Missing
            }
        };
        if let Err(error) = frame.script_rez_asset(job, reply, asset) {
            // The reply went with the job, so dropping the send leaves the
            // caller's answer the frame's stopped error rather than a hang.
            tracing::warn!(
                "ferroan-region: the script rez of asset {asset_id} was not queued: {error}"
            );
        }
    }
}
