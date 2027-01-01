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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs,
//   Source/Phlox.ScriptEngine/PhloxEngine.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's new-script worker (Q897, P5.103a): the half of the viewer's
//! `RezScript` (304) that is not the frame's.
//!
//! The frame gates, writes the row and answers a seed; this worker fetches the
//! script's text and starts it. The split is D6 and D39 and not a preference.
//! `RezNewScript` stores the default script asset's **id** and never its text
//! (`Scene.Inventory.cs` 2689-2692 over `SceneObjectPartInventory.cs` 533), so
//! the text is an asset read, the frame thread does no I/O, and the region's
//! asset client is the only place the read can happen. The start is the same
//! story from the other side: it runs on the script thread and the frame answers
//! it through a held door.
//!
//! This is a worker of its own and not a call into
//! [`crate::rez_drive::start_rez_scripts`], although that function is the shape
//! this walk takes. Three facts of the act do not fit it. There is one seed and
//! never a fan-out, so the seed bound and the inventory order do not apply. The
//! load posts no `on_rez` and carries no start parameter
//! (`CreateScriptInstance(taskItem, 0, false, DefaultScriptEngine, 1)`,
//! `Scene.Inventory.cs` 2732), so the door is
//! [`TerrainFrame::start_new_script`] and not the rez's. And the walk's records
//! are the rez's — "one rez's object can carry many LSL items", the consumed
//! item's delete that follows, the `rez:` label — and a script the viewer put
//! into an object's Contents is none of those. The repository's four script
//! walks are four (`region_scripts.rs` for the region start, `rez_drive.rs` for
//! the rez, `remote_load_drive.rs` for a remote load and this one), and a fifth
//! that mislabelled its own records would be worse than a fourth.
//!
//! The order the pin keeps is the order this keeps, with one act of the pin's
//! that this walk deliberately does not. The frame's answer arrives first,
//! because the add has to land before the start reads it back
//! (`SceneObjectPartInventory.cs` 500-509); `DisableScripts` is read next,
//! because the pin tests it at 494 ahead of the fetch at 533; the asset is
//! fetched after both, so a grid that holds no default script asset refuses
//! where the pin's `StoreScriptError` refuses (536) and not before the write
//! the pin has already made (2731). The parcel rule is **not read here**
//! (Q897's review FIX 1): the pin's scheduler evaluates it at the load's
//! completion (`PhloxExecutionScheduler.cs` 594), a point inside the frame's own
//! handling of the start and on the thread that holds the parcel map, so the
//! frame reads it there and this worker hands the start over with no answer. A
//! worker that read the rule and then posted the start left two queued requests
//! with a gap between them, and a land reset landing in that gap was spent on a
//! decision the frame had already made. Nothing is lost by not reading it: the
//! pin's `CreateScriptInstance` hands parcel refusals to an engine that
//! enforces them itself (`Scene.Permissions.cs` 706-757, over `PhloxEngine.cs`
//! 1331) and answers a pause and never a refusal, so a script on land that does
//! not allow it is still stored, fetched and started paused.

use std::sync::{Arc, Mutex};

use ferroan_scene::rez_script::RezScriptJob;
use ferroan_scene::{
    EngineLayout, RegionScriptItem, RegionScriptOutcome, RegionSink, TerrainFrame,
};
use tokio::sync::mpsc::Receiver;

use crate::region_scripts::StartChat;
use crate::remote_asset::AssetClient;

/// Spawn the one new-script worker. The inbox comes from
/// [`TerrainFrame::rez_new_script_inbox`]; `assets` is the region's asset
/// service client, the same one the rez worker reads, or `None` where the region
/// has no asset-service URI.
///
/// `None` is a supported configuration and not a reason to skip the worker
/// (`config.rs` 460-461: "Empty when this region has no asset service"). The
/// worker is the queue's one receiver, so not spawning it closes the queue and
/// every later New Script packet is discarded at the frame
/// (`scene_rez_new_script.rs` 125-130) — and the owner loses the requested
/// inventory item, even with scripts disabled. The pin stores the row at
/// `Scene.Inventory.cs` 2731 before it tests `DisableScripts`
/// (`SceneObjectPartInventory.cs` 494) or handles an absent asset (534-543), so
/// the gate and the write are the part of the act this configuration must keep,
/// and only the start is lost: with no client there is no fetch to make, and the
/// outcome is the pin's own missing-asset refusal.
///
/// The script facts are the ones [`crate::script_rez_drive::spawn`] takes and
/// for the same reasons: `engines` is the region's engine layout and `chat` the
/// started item's chat route, which the script's says ride. A region without a
/// chat route starts the script with a sink that drops its notes, as the two
/// walks beside it do.
///
/// The `RegionSettings.DisableScripts` flag is not among them (Q450e's review,
/// which this walk follows): the pin tests it per script instance
/// (`SceneObjectPartInventory.cs` 494), so the walk reads the frame's live
/// model at the script's admission and an estate write that moves the flag
/// while the region runs governs the scripts after it.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: Receiver<RezScriptJob>,
    assets: Option<AssetClient>,
    engines: EngineLayout,
    chat: Option<Arc<Mutex<StartChat>>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(frame, inbox, assets, engines, chat).await })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: Receiver<RezScriptJob>,
    assets: Option<AssetClient>,
    engines: EngineLayout,
    chat: Option<Arc<Mutex<StartChat>>>,
) {
    while let Some(job) = inbox.recv().await {
        new_script_job(job, &frame, assets.as_ref(), &engines, chat.as_ref()).await;
    }
}

/// One job end to end: the frame's gate and write, the flag, the fetch and the
/// start.
async fn new_script_job(
    job: RezScriptJob,
    frame: &TerrainFrame,
    assets: Option<&AssetClient>,
    engines: &EngineLayout,
    chat: Option<&Arc<Mutex<StartChat>>>,
) {
    // The name the two refusals below quote, taken before the job moves into
    // the post: the packet's own words are the only handle an operator has on
    // a script that never landed.
    let name = job.name.clone();
    // The frame's half, and the half that decides whether there is anything to
    // do. A stopped frame answers nothing and the script is not started, which
    // is the state a shutdown leaves the region in; the row, if it landed,
    // stays in the object's Contents for the next start.
    let answer = match frame.rez_new_script_apply(job.agent, job) {
        Ok(pending) => match pending.wait().await {
            Ok(answer) => answer,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: new script: the frame did not answer the gate and the write for {name}: {error}"
                );
                return;
            }
        },
        Err(error) => {
            tracing::warn!(
                "ferroan-region: new script: the gate and the write for {name} were not queued: {error}"
            );
            return;
        }
    };
    // Every refusal of the gate or of the part answers no seed, and so does the
    // arm this row does not carry (`Scene.Inventory.cs` 2594-2647). Nothing was
    // put into the object's Contents and the pin sends the viewer nothing on
    // those paths either: `partWhereRezzed?.SendPropertiesToClient` (2584) is a
    // null-conditional.
    let Some(seed) = answer.seed else { return };
    start_new_script(seed, frame, assets, engines, chat).await;
}

/// The fetch and the start for one seed the frame landed (Q897, P5.103a).
async fn start_new_script(
    seed: RegionScriptItem,
    frame: &TerrainFrame,
    assets: Option<&AssetClient>,
    engines: &EngineLayout,
    chat: Option<&Arc<Mutex<StartChat>>>,
) {
    // The pin's gate, read before the fetch as 494 sits ahead of 533. The frame
    // thread owns the model (D39), so the read is a request like the walk's
    // others.
    let live = match frame.region_info_state() {
        Ok(pending) => pending.wait().await.ok(),
        Err(_) => None,
    };
    let Some((model, _)) = live else {
        tracing::warn!(
            "ferroan-region: new script: the frame did not answer the scripts-disabled read; it has stopped, so item {} does not start",
            seed.item_id
        );
        return;
    };
    if model.settings.disable_scripts {
        tracing::info!(
            "ferroan-region: new script: scripts disabled by region settings; item {} not started",
            seed.item_id,
        );
        return;
    }
    // The chat route is the region's, shared with the region-start walk and the
    // rez walk under the region's mutex; the lock is held only to build the
    // sink, never across an await.
    let sink: RegionSink = match chat {
        Some(chat) => chat
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .sink(seed.part_id, seed.item_id),
        None => Box::new(|_| {}),
    };
    // The fetch, or the record that there is none to make. An empty
    // asset-service URI is a supported configuration (`config.rs` 460-461), and
    // the pin's answer for an asset it cannot get is the null at 533 and the
    // refusal at 534-543, so the outcome is `MissingAsset` either way; what is
    // specific to the configuration is named here, because the row the frame
    // landed is the part of the act this configuration must not lose and the
    // start is the part it does. The line is an `info` and not the `warn` below
    // it: a region with no asset service is a deployment's choice, and the
    // consequence is reported once, by `report`.
    let fetched = match assets {
        None => {
            tracing::info!(
                "ferroan-region: new script: the region has no asset service, so asset {} was not fetched",
                seed.asset_id,
            );
            Ok(None)
        }
        Some(assets) => assets.get_asset(seed.asset_id).await,
    };
    let outcome = match fetched {
        // The service failed: a transport failure, an oversized reply or a
        // malformed document, kept apart from the absent asset so the operator
        // can tell why the script did not start.
        Err(error) => {
            tracing::warn!(
                "ferroan-region: new script: the asset service failed for asset {}: {error}; the pin's Get answers null and item {} does not start",
                seed.asset_id,
                seed.item_id
            );
            RegionScriptOutcome::FetchFailed
        }
        // The service answered that the asset is absent, empty or nil: the
        // pin's `StoreScriptError` "asset ID {0} could not be found" (536). On
        // this act that is the grid's own gap — the row stores
        // `Constants.DefaultScriptID` and the comment beside it asks that the
        // asset be on the default assets and in the cache — so the line names
        // the asset and not the item.
        Ok(None) => RegionScriptOutcome::MissingAsset,
        Ok(Some(data)) => {
            // The parcel is **not** read here (Q897 FIX 1). The pin evaluates the
            // rule at the load's completion (`PhloxExecutionScheduler.cs` 594),
            // and a worker that read it and then posted the start left a gap: the
            // read was one queued frame request and the start another, so a land
            // reset landing between them was spent on a decision already taken and
            // the script started paused over land that now allowed it. The frame
            // reads it in its own handler, after it re-reads the item and before
            // it drives the session — the pin's point — and the answer still
            // arrives as a pause and not a refusal: `false` lands the item with
            // its events queued (`PauseForParcel`, 2778-2800) and the outcome is
            // `RegionScriptOutcome::Paused`.
            match frame.start_new_script(seed, &data, sink, engines.clone()) {
                Ok(pending) => pending
                    .wait()
                    .await
                    .unwrap_or_else(|error| RegionScriptOutcome::Refused(error.to_string())),
                Err(error) => RegionScriptOutcome::Refused(error.to_string()),
            }
        }
    };
    report(&seed, &outcome);
}

/// One line per outcome, in the walk's own voice and not the rez's: `on_rez` is
/// never true here, because the load posts none (`Scene.Inventory.cs` 2732).
fn report(seed: &RegionScriptItem, outcome: &RegionScriptOutcome) {
    match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            says,
            says_truncated,
            finished,
            ..
        } => {
            tracing::debug!(
                "ferroan-region: new script: item {} state_entry={ran_state_entry} says={}{}{}",
                seed.item_id,
                says.len(),
                if *says_truncated { " (truncated)" } else { "" },
                if *finished { "" } else { " (unfinished)" },
            );
        }
        RegionScriptOutcome::Restored { finished, .. } => {
            tracing::debug!(
                "ferroan-region: new script: item {} came back from its saved state, finished={finished}",
                seed.item_id,
            );
        }
        RegionScriptOutcome::Paused { .. } => {
            tracing::info!(
                "ferroan-region: new script: the parcel does not allow item {} here; it is paused with its events queued",
                seed.item_id,
            );
        }
        // The add refused, or the part or the item is gone. The pin's own
        // reading of both is "TaskItem ID {0} could not be found"
        // (`SceneObjectPartInventory.cs` 500-509), and the row stays in the
        // object's Contents when the flag is the reason.
        RegionScriptOutcome::Stopped => {
            tracing::info!(
                "ferroan-region: new script: item {} did not start; the scene holds no runnable task item for it",
                seed.item_id,
            );
        }
        RegionScriptOutcome::MissingAsset => {
            tracing::warn!(
                "ferroan-region: new script: asset {} could not be found; the grid has no default script asset, so item {} does not start",
                seed.asset_id,
                seed.item_id,
            );
        }
        // Already reported, with the service's own error, where the fetch
        // produced it; a second line here would say the same thing twice.
        RegionScriptOutcome::FetchFailed => {}
        RegionScriptOutcome::Refused(reason) => {
            tracing::warn!(
                "ferroan-region: new script: the frame refused item {}: {reason}",
                seed.item_id,
            );
        }
        RegionScriptOutcome::YEngineOnly(_) => {
            tracing::info!(
                "ferroan-region: new script: item {} compiles only under YEngine and is not started",
                seed.item_id,
            );
        }
    }
}
