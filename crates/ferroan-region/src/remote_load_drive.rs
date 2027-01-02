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
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (RezScriptFromPrim 2753–2856, the copy-and-rez run this worker's
//      second half rides)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (CreateScriptInstance 454–564: the DisableScripts gate 494–495 and the
//      asset fetch 533 whose failure stores "asset ID … could not be found"
//      at 536 and starts nothing)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's remote-load worker for the frame's admitted
//! `llRemoteLoadScriptPin` starts (Q452, P4.G6.6): one task drains the queue
//! the way the pin runs each load to completion inside the calling script's
//! own run, because the frame thread must not do I/O (D39). Each job fetches
//! the copied item's asset — the pin's `CreateScriptInstance` reads it
//! (`SceneObjectPartInventory.cs` 533) — and hands the source and the start
//! parameter to [`TerrainFrame::start_remote_load_script`], the held
//! region-start door, which runs the copy's `state_entry` on the region's
//! script thread under the destination part's scene-call context and keeps
//! the session for the events after it, keyed by the item's own UUID as the
//! pin's instance registry does (`PhloxExecutionScheduler.cs` 371–372). C#
//! runs the copy and the rez on the calling thread, unqueued; the queue is
//! Ferroan's bound (`region.remote-load-jobs`), and a start the queue refuses
//! leaves the copied item in the destination's task inventory.
//!
//! The `DisableScripts` gate is the pin's own, read once at the region's
//! open like the region start reads it: a disabled region starts nothing the
//! worker holds, and the copied item stays. A missing or failed asset is the
//! pin's null: `AssetService.Get` answering null stores the script error
//! ("asset ID … could not be found", 536) and starts nothing, and a transport
//! failure collapses into the same null the way the rez worker's does. The
//! loaded script's chat rides the region's chat route — the one the rez
//! worker gives a rezzed object's `on_rez` says — so a copy that speaks is
//! spoken to its viewer and not logged (Q275's third ruling; the door is the
//! held one because the one-shot rez door refuses a start over eleven
//! pauses, which a remotely loaded script that speaks more than a few times
//! in its `state_entry` reaches). Shutdown aborts the task, as it aborts the
//! rez worker: a start in flight is abandoned the way the pin's handler
//! thread dies with the process.

#[cfg(test)]
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};

use ferroan_scene::remote_load::RemoteLoadRez;
use ferroan_scene::{RegionScriptItem, RegionScriptOutcome, RegionSink, TerrainFrame};
use ferroan_scripting::EngineLayout;

use crate::region_scripts::StartChat;
use crate::remote_asset::AssetClient;

/// Spawn the one remote-load worker. The inbox comes from
/// [`TerrainFrame::remote_load_inbox`]; `assets` the region's asset client,
/// `layout` the region's engine layout (`[Startup] DefaultScriptEngine` and
/// the engines its ini loads, as the region start reads them),
/// `scripts_disabled` the region's `DisableScripts` setting, and `chat` the
/// started copies' chat route, which is the region's and shared with the rez
/// worker under the region's mutex. `None` — a region without a frame, which
/// has no remote-load queue either — starts the copies with a sink that drops
/// their notes.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: tokio::sync::mpsc::Receiver<RemoteLoadRez>,
    assets: AssetClient,
    layout: EngineLayout,
    scripts_disabled: bool,
    chat: Option<Arc<Mutex<StartChat>>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, assets, layout, scripts_disabled, chat).await;
    })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: tokio::sync::mpsc::Receiver<RemoteLoadRez>,
    assets: AssetClient,
    layout: EngineLayout,
    scripts_disabled: bool,
    chat: Option<Arc<Mutex<StartChat>>>,
) {
    while let Some(job) = inbox.recv().await {
        remote_load_job(
            job,
            &frame,
            &assets,
            &layout,
            scripts_disabled,
            chat.as_ref(),
        )
        .await;
    }
}

/// One admitted remote load, in the pin's order.
async fn remote_load_job(
    job: RemoteLoadRez,
    frame: &TerrainFrame,
    assets: &AssetClient,
    layout: &EngineLayout,
    scripts_disabled: bool,
    chat: Option<&Arc<Mutex<StartChat>>>,
) {
    // `RegionSettings.DisableScripts` (494–495): the pin starts nothing with
    // the region's scripts disabled, and the copied item stays. The flag is
    // the region's setting, read once at the region's open as the region
    // start reads it.
    if scripts_disabled {
        tracing::info!(
            "ferroan-region: the region's scripts are disabled; the copied item {} of part {} was not started",
            job.item_id,
            job.part
        );
        return;
    }
    // `AssetService.Get(item.AssetID)` (533): the null answer stores the
    // script error (536) and starts nothing. A transport failure collapses
    // into the same null, as the rez worker's does.
    let source = match assets.get_asset(job.asset_id).await {
        Ok(Some(source)) => source,
        Ok(None) => {
            tracing::warn!(
                "ferroan-region: asset {} of the copied item {} was not found; the pin stores the script error and starts nothing",
                job.asset_id,
                job.item_id
            );
            return;
        }
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the asset service failed for asset {}: {error}; the pin's Get answers null and nothing is started",
                job.asset_id
            );
            return;
        }
    };
    // The chat route is the region's, shared with the rez worker and the
    // region-start walk; the lock is held only to build the sink, never
    // across an await. The item's two ids name the stored row the door
    // re-reads, so the job carries no routing of its own.
    let item = RegionScriptItem {
        item_id: job.item_id,
        part_id: job.part,
        asset_id: job.asset_id,
    };
    let sink: RegionSink = match chat {
        Some(chat) => chat
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .sink(job.part, job.item_id),
        None => Box::new(|_| {}),
    };
    // `CreateScriptInstance`'s start (555–558) through `RezScriptFromPrim`'s
    // call (2849): the copy runs its `state_entry` on the script thread, keeps
    // the call's start parameter (`PhloxExecutionScheduler.cs` 368) and posts
    // no `on_rez`. `parcel_allows` is true — this worker runs no parcel gate,
    // the answer the pin's own recording ran under (docs/found/Q452.md) — and
    // the error the pin's compile refusal stores is this worker's log line.
    match frame.start_remote_load_script(item, &source, true, sink, layout.clone(), job.start_param)
    {
        Ok(pending) => match pending.wait().await {
            Ok(outcome) => match &outcome {
                RegionScriptOutcome::Started {
                    says,
                    says_truncated,
                    finished,
                    ..
                } => tracing::debug!(
                    "ferroan-region: the remote-loaded item {} of part {} ran; its start said {}{} and is {}",
                    job.item_id,
                    job.part,
                    says.len(),
                    if *says_truncated { " (truncated)" } else { "" },
                    if *finished {
                        "finished"
                    } else {
                        "parked; the engine holds the drive"
                    },
                ),
                RegionScriptOutcome::Stopped => tracing::warn!(
                    "ferroan-region: the remote-loaded item {} of part {} was gone or stopped by the time the worker reached it; the copied item stays",
                    job.item_id,
                    job.part
                ),
                other => tracing::warn!(
                    "ferroan-region: the remote-loaded item {} of part {} was not started: {other:?}; the copied item stays",
                    job.item_id,
                    job.part
                ),
            },
            Err(error) => tracing::warn!(
                "ferroan-region: the frame stopped before the remote load of item {} of part {} finished: {error}; the copied item stays",
                job.item_id,
                job.part
            ),
        },
        Err(error) => tracing::warn!(
            "ferroan-region: the remote-load start of item {} of part {} was not queued: {error}; the copied item stays",
            job.item_id,
            job.part
        ),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::Path;
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;
    use ferroan_scene::terse::ViewerUpdate;
    use ferroan_scene::{
        AvatarLook, DeleteRights, INV_TYPE_LSL, Presence, RegionScriptItem, RegionScriptOutcome,
        ViewerLink, blank_part,
    };
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;
    use uuid::Uuid;

    /// The scene's fixed ids: the source and destination parts, the loader
    /// item and its asset, and the scales the copy's run writes and the
    /// caller's guard would have read.
    const SRC: Uuid = Uuid::from_u128(0x4520_0111);
    const DEST: Uuid = Uuid::from_u128(0x4520_0001);
    const OWNER: Uuid = Uuid::from_u128(0x4520_0222);
    const LOADER_ITEM: Uuid = Uuid::from_u128(0x4520_0011);
    const LOADER_ASSET: Uuid = Uuid::from_u128(0x4520_0012);
    const WROTE: [f32; 3] = [9.0, 8.0, 7.0];

    /// What the mock asset service answers a fetch.
    #[derive(Clone, Copy, PartialEq)]
    enum AssetMode {
        /// The copy's source, encoded.
        Present,
        /// The service has no such asset: the pin's null.
        Missing,
        /// The transport fails: the pin's Get answers null the same way.
        Fails,
    }

    /// The mock asset service: one encoded body for every id, the mode
    /// choosing the answer. The counter records every fetch, so a test can
    /// see whether the worker fetched at all.
    async fn mock_assets(body: Vec<u8>, mode: AssetMode) -> (String, Arc<Mutex<Vec<Uuid>>>) {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let fetched: Arc<Mutex<Vec<Uuid>>> = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&fetched);
        let app = axum::Router::new().route(
            "/assets/{id}",
            axum::routing::get(move |Path(id): Path<String>| {
                let seen = Arc::clone(&seen);
                let body = body.clone();
                async move {
                    let Ok(asset_id) = Uuid::parse_str(&id) else {
                        return StatusCode::NOT_FOUND.into_response();
                    };
                    seen.lock().unwrap().push(asset_id);
                    match mode {
                        AssetMode::Present => (
                            StatusCode::OK,
                            [(header::CONTENT_TYPE, "text/xml")],
                            body.clone(),
                        )
                            .into_response(),
                        AssetMode::Missing => StatusCode::NOT_FOUND.into_response(),
                        AssetMode::Fails => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                    }
                }
            }),
        );
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (base, fetched)
    }

    /// The copy's asset document: the source the worker fetches and rez's.
    /// Its run writes the destination's scale and says, so the happy path's
    /// proof is the write reaching a viewer.
    fn copy_asset_body() -> Vec<u8> {
        let source =
            b"default { state_entry() { llSetScale(<9.0, 8.0, 7.0>); llSay(0, \"ran\"); } }";
        ferroan_services::encode_asset(&ferroan_services::Asset {
            id: LOADER_ASSET,
            name: "script".to_owned(),
            description: String::new(),
            type_code: 10,
            local: false,
            temporary: false,
            creator_id: Uuid::nil().to_string(),
            flags: 0,
            data: source.to_vec(),
            upload_attempts: 0,
        })
    }

    /// The source's loader item: the script of the scan's name and type.
    fn loader_item() -> ferroan_scene::InventoryItem {
        ferroan_scene::InventoryItem {
            item_id: LOADER_ITEM,
            parent_part_id: Uuid::nil(),
            asset_id: LOADER_ASSET,
            parent_id: Uuid::nil(),
            inv_type: INV_TYPE_LSL,
            asset_type: 10,
            name: "loader".to_owned(),
            description: String::new(),
            creation_date: 0,
            creator_id: Uuid::nil().to_string(),
            xml_creator_data: None,
            owner_id: Uuid::nil(),
            last_owner_id: Uuid::nil(),
            group_id: Uuid::nil(),
            next_permissions: 0x7fff_ffff,
            current_permissions: 0x7fff_ffff,
            base_permissions: 0x7fff_ffff,
            everyone_permissions: 0x7fff_ffff,
            group_permissions: 0x7fff_ffff,
            flags: 0,
            experience_id: Uuid::nil(),
            running: true,
            perms_granter: Uuid::nil(),
            perms_mask: 0,
            owner_changed: false,
        }
    }

    /// The frame: the source part holding the loader item and the passing
    /// destination beside it — the same owner, the pin set, Modify granted.
    fn scene_frame() -> Arc<TerrainFrame> {
        let mut src = blank_part();
        src.uuid = SRC;
        src.owner_id = OWNER;
        src.items.push(loader_item());
        let mut dest = blank_part();
        dest.uuid = DEST;
        dest.owner_id = OWNER;
        dest.owner_mask |= ferroan_types::PERM_MODIFY;
        dest.script_access_pin = 99;
        Arc::new(
            TerrainFrame::with_objects(
                None,
                Arc::new(vec![ferroan_scene::ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![src, dest],
                }]),
                None,
            )
            .unwrap(),
        )
    }

    /// The caller's source: the pin-form call the recording's match section
    /// runs, on the source part at the default scale.
    fn caller_source() -> String {
        format!(
            "default {{ state_entry() {{ llRemoteLoadScriptPin(\"{DEST}\", \"loader\", 99, 1, 424242); }} }}"
        )
    }

    /// The engine layout the frame's own replay uses: Phlox the default,
    /// both engines enabled.
    fn layout() -> EngineLayout {
        EngineLayout::from_region("InWorldz.Phlox", true, true)
    }

    /// The loader's region start: the drive that makes the call, posts the
    /// start and parks on the call's three seconds.
    async fn start_loader(frame: &TerrainFrame) -> RegionScriptOutcome {
        frame
            .start_region_script(
                RegionScriptItem {
                    item_id: LOADER_ITEM,
                    part_id: SRC,
                    asset_id: LOADER_ASSET,
                },
                caller_source().as_bytes(),
                true,
                Box::new(|_| {}),
                layout(),
            )
            .unwrap()
            .wait()
            .await
            .unwrap()
    }

    /// The disabled gate: the worker holds every start the region posts,
    /// fetches nothing and rezzes nothing.
    #[tokio::test]
    async fn the_disabled_gate_fetches_nothing() {
        let (base, fetched) = mock_assets(copy_asset_body(), AssetMode::Present).await;
        let assets = AssetClient::new(&base, reqwest::Client::new()).unwrap();
        let frame = scene_frame();
        let inbox = frame
            .remote_load_inbox()
            .expect("the frame holds the remote-load inbox");
        let worker = spawn(Arc::clone(&frame), inbox, assets, layout(), true, None);
        let outcome = start_loader(&frame).await;
        assert!(
            matches!(outcome, RegionScriptOutcome::Started { .. }),
            "{outcome:?}"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(
            fetched.lock().unwrap().is_empty(),
            "the disabled region fetched assets: {:?}",
            fetched.lock().unwrap()
        );
        worker.abort();
    }

    /// The pin's null asset (`SceneObjectPartInventory.cs` 533-537 at
    /// Pin10): the fetch is made and answers nothing, so the worker stores
    /// no start — the copied item stays and nothing is rez'd.
    #[tokio::test]
    async fn a_missing_asset_starts_nothing() {
        let (base, fetched) = mock_assets(copy_asset_body(), AssetMode::Missing).await;
        let assets = AssetClient::new(&base, reqwest::Client::new()).unwrap();
        let frame = scene_frame();
        let inbox = frame
            .remote_load_inbox()
            .expect("the frame holds the remote-load inbox");
        let worker = spawn(Arc::clone(&frame), inbox, assets, layout(), false, None);
        let outcome = start_loader(&frame).await;
        assert!(
            matches!(outcome, RegionScriptOutcome::Started { .. }),
            "{outcome:?}"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            fetched.lock().unwrap().as_slice(),
            [LOADER_ASSET],
            "the worker did not fetch the copy's asset"
        );
        worker.abort();
    }

    /// The transport failure collapses into the same null the rez worker's
    /// does: the worker warns and starts nothing.
    #[tokio::test]
    async fn a_failed_asset_starts_nothing() {
        let (base, fetched) = mock_assets(copy_asset_body(), AssetMode::Fails).await;
        let assets = AssetClient::new(&base, reqwest::Client::new()).unwrap();
        let frame = scene_frame();
        let inbox = frame
            .remote_load_inbox()
            .expect("the frame holds the remote-load inbox");
        let worker = spawn(Arc::clone(&frame), inbox, assets, layout(), false, None);
        let outcome = start_loader(&frame).await;
        assert!(
            matches!(outcome, RegionScriptOutcome::Started { .. }),
            "{outcome:?}"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            fetched.lock().unwrap().as_slice(),
            [LOADER_ASSET],
            "the worker did not fetch the copy's asset"
        );
        worker.abort();
    }

    /// The whole path over the worker's real HTTP and the frame's real
    /// scene state: the loader's call posts the start, the worker fetches
    /// the copy's asset, starts it through the held door under the
    /// destination's uuid, and the copy's scale write reaches an attached
    /// viewer — the write proving the door resolved the job's part to the
    /// destination and took the stored copy's own routing, and the say
    /// admissibility proving the runner took the source. The region's chat
    /// route is seated as production seats it (Q275's third ruling); no
    /// viewer's audience is installed here, so the copy's says are built and
    /// delivered to nobody, which is the route's own empty-audience case.
    #[tokio::test]
    async fn the_worker_rezzes_the_copy_under_its_destination() {
        let (base, fetched) = mock_assets(copy_asset_body(), AssetMode::Present).await;
        let assets = AssetClient::new(&base, reqwest::Client::new()).unwrap();
        let frame = scene_frame();
        let inbox = frame
            .remote_load_inbox()
            .expect("the frame holds the remote-load inbox");
        let chat = Arc::new(Mutex::new(StartChat::new(&frame)));
        let worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            layout(),
            false,
            Some(Arc::clone(&chat)),
        );

        // The viewer that watches the destination part.
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Load".into(),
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
        frame.attach(OWNER, link).unwrap().wait().await.unwrap();
        frame
            .post_login(
                OWNER,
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

        let outcome = start_loader(&frame).await;
        assert!(
            matches!(outcome, RegionScriptOutcome::Started { .. }),
            "{outcome:?}"
        );

        // The copy's scale write reaches the viewer: the destination part's
        // full updates, polled until the written scale arrives.
        let mut seen = false;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while !seen && tokio::time::Instant::now() < deadline {
            let mut found: Vec<[f32; 3]> = Vec::new();
            feed.drain_pass(
                false,
                &mut found,
                |_, _| true,
                |batch, update| {
                    if let ViewerUpdate::Full { part, .. } = update
                        && part.uuid == DEST
                        && !batch.contains(&part.shape.scale)
                    {
                        batch.push(part.shape.scale);
                    }
                },
            );
            if found.contains(&WROTE) {
                seen = true;
            } else {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        assert!(
            seen,
            "the copy's scale write never reached the viewer: the worker did not rez it under the destination"
        );
        assert_eq!(
            fetched.lock().unwrap().as_slice(),
            [LOADER_ASSET],
            "the worker did not fetch the copy's asset"
        );
        worker.abort();
    }
}
