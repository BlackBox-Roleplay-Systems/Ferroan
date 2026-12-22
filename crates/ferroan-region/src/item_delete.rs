// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's inventory item delete worker (Q571d, P2.13d).
//!
//! One task drains the delete channel a ground detach fills, the shape
//! [`crate::appearance_save`] (Q52) and [`crate::take_drive`] (Q212) carry.
//! Each job is one agent's item list, and the ground detach posts one: the
//! worn object's `FromItemID`, which
//! `AttachmentsModule.DetachSingleAttachmentToGround` deletes through
//! `InventoryService.DeleteItems` (`Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! 891 at Pin10 `7dbaf74dd6`) once the object is rezzed on the ground.
//!
//! The pin's call is synchronous into the service connector on the module's
//! own thread; Ferroan's frame thread does not block on HTTP (D6), so the
//! frame hands the job over and this worker runs it through the region's
//! inventory client, whose `delete_items` is the connector's
//! `XInventoryServicesConnector.DeleteItems` form (516).
//!
//! The pin's caller discards the answer (891), so a refusal or a transport
//! failure is logged and the worker keeps draining, the shape the give
//! worker's own source removal takes (`give_drive.rs` 287–295). Shutdown
//! abandons a job in flight, as it abandons a take copy and a save.

use ferroan_scene::item_delete::ItemDelete;

use crate::inventory::InventoryClient;

/// Spawn the delete worker. It drains `inbox` until the frame drops its
/// sender, then stops.
pub fn spawn(
    inbox: tokio::sync::mpsc::Receiver<ItemDelete>,
    inventory: InventoryClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(inbox, inventory).await })
}

async fn run(mut inbox: tokio::sync::mpsc::Receiver<ItemDelete>, inventory: InventoryClient) {
    while let Some(job) = inbox.recv().await {
        delete(&inventory, &job).await;
    }
}

/// One job's `DeleteItems`. The answer is the service's `RESULT`, which the
/// pin's caller ignores; a `false` and a transport failure each log and the
/// worker keeps draining.
async fn delete(inventory: &InventoryClient, job: &ItemDelete) {
    match inventory.delete_items(job.agent, &job.items).await {
        Ok(true) => {}
        Ok(false) => tracing::warn!(
            "ferroan-region: the inventory service refused the delete of {} item(s) for {}",
            job.items.len(),
            job.agent
        ),
        Err(error) => tracing::warn!(
            "ferroan-region: the inventory delete for {} failed: {error}",
            job.agent
        ),
    }
}
