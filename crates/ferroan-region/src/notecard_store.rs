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
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//     (SaveNotecard 2268-2317, the World.AssetService.Store at 2286)
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (OsslSaveNotecard 12235-12281, the World.AssetService.Store at 12254)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's notecard asset store worker (Q537, P4.G19.3).
//!
//! One task drains the queue the frame's `osMakeNotecard` handler fills, the
//! way [`crate::terrain_save`] drains the store channel. Each job is one
//! admitted call's asset — the Linden text the frame composed
//! ([`ferroan_scene::notecard::notecard_asset_data`]) — and the worker posts
//! it to the asset service, the write the pin's deferred call runs
//! synchronously (`World.AssetService.Store`, `OSSL_Api.cs` 2286 at Pin10).
//! The pin runs the same store inside the script engine's own thread;
//! Ferroan's frame thread does no I/O (D6), so the store is a task of its own
//! and the queue bound reports here (`region.notecard-assets`,
//! docs/LIMITS.md).
//!
//! The pin ignores the store's answer, and a store that fails leaves the
//! inventory item pointing at an asset the service never took; this worker
//! logs a refused or failed store and keeps draining, leaving the item the
//! same way. The worker stops when the frame drops its sender; a job already
//! queued is still stored, the channel delivering it before the close. A
//! region without an asset service URI spawns no worker: the receiver is
//! taken and dropped either way, which closes the queue, so the frame takes
//! its silent closed path instead of filling the channel and reporting a
//! full-queue refusal for a store nothing would perform.

use ferroan_scene::notecard::NotecardAsset;
use ferroan_services::Asset;

use crate::remote_asset::AssetClient;

/// Spawn the store worker. It drains `inbox` until the frame drops its
/// sender, then stops.
pub fn spawn(
    inbox: tokio::sync::mpsc::Receiver<NotecardAsset>,
    assets: AssetClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(inbox, assets).await })
}

async fn run(mut inbox: tokio::sync::mpsc::Receiver<NotecardAsset>, assets: AssetClient) {
    while let Some(job) = inbox.recv().await {
        store(&assets, &job).await;
    }
}

/// One job: the asset the frame composed, posted with `AssetBase`'s own
/// defaults (`AssetBase.cs` 47-65 at the pin: local and temporary false,
/// flags zero, and the store's upload-attempt counter starting at zero) and
/// the creator the call named — the part's owner, the asset's creator key
/// (`OSSL_Api.cs` 2271). The pin discards the store's answer (2286), so a
/// refusal or a transport failure is logged and the worker keeps draining:
/// the item the frame already landed points at an asset the service never
/// took, exactly as the pin's outage leaves it.
async fn store(assets: &AssetClient, job: &NotecardAsset) {
    let asset = Asset {
        id: job.id,
        name: job.name.clone(),
        description: job.description.clone(),
        type_code: job.type_code,
        local: false,
        temporary: false,
        creator_id: job.creator_id.clone(),
        flags: 0,
        data: job.data.clone(),
        upload_attempts: 0,
    };
    match assets.store(&asset).await {
        // The pin discards the answer at 2286 but reads the post-store id at
        // 2308, and `AssetServicesConnector.Store` puts that id on
        // `asset.FullID` (`AssetBase.cs` 321-330 and 303-307). The item the
        // frame already landed keeps the drawn id, so a service that answered a
        // UUID of its own leaves the two apart. Queued as its own reference
        // mismatch; meanwhile the difference is logged rather than dropped.
        Ok(Some(stored)) if stored != asset.id => {
            tracing::warn!(
                "ferroan-region: the notecard asset service answered {} for the asset {} the item \
                 names; OSSL_Api.cs 2308 reads the post-store id and this write does not yet",
                stored,
                asset.id
            );
        }
        Ok(Some(_)) => {}
        Ok(None) | Err(_) => {
            tracing::error!(
                "ferroan-region: notecard asset {} was not stored; the item still points at it",
                asset.id
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_scene::notecard::{NOTECARD_DESCRIPTION, notecard_asset_data};
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    /// The recorded stores: one entry per POST the service saw, in order.
    #[derive(Default)]
    struct Recorded {
        attempts: Vec<Asset>,
    }

    /// A mock asset service on a local listener: every POST records its
    /// decoded asset and answers the id the pin's service echoes. `refuse_first`
    /// makes the first store answer `UUID.Zero`, the reply `AssetService.cs`
    /// 177-180 gives when its database would not take the document and
    /// `AssetServicesConnector.Store` 362-365 reads as `string.Empty` — the
    /// refusal `store` answers `Ok(None)` for. A different *valid* id is not a
    /// refusal there: 368 compares and 372 assigns it, and the arm above logs
    /// the difference. The server task runs until the test's runtime ends, as
    /// the buy and copy workers' mocks do.
    async fn mock_service(refuse_first: bool) -> (String, Arc<Mutex<Recorded>>) {
        let recorded = Arc::new(Mutex::new(Recorded::default()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let services = Arc::clone(&recorded);
        tokio::spawn(async move {
            let app = axum::Router::new().route(
                "/assets/",
                axum::routing::post(move |request: axum::extract::Request| {
                    let services = Arc::clone(&services);
                    async move {
                        let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                            .await
                            .unwrap();
                        let decoded = ferroan_services::decode_asset(&bytes).unwrap();
                        let first = {
                            let mut guard =
                                services.lock().unwrap_or_else(|poison| poison.into_inner());
                            guard.attempts.push(decoded.asset.clone());
                            guard.attempts.len() == 1
                        };
                        let reply_id = if refuse_first && first {
                            // The zero the pin's service answers when its
                            // database would not take the document, not a
                            // random id: a valid id is a replacement 372
                            // assigns, which is the arm above that logs.
                            Uuid::nil()
                        } else {
                            decoded.asset.id
                        };
                        (
                            axum::http::StatusCode::OK,
                            crate::remote_asset::serializer_document(&reply_id.to_string()),
                        )
                    }
                }),
            );
            axum::serve(listener, app).await.unwrap();
        });
        (base, recorded)
    }

    fn mock_client(base: &str) -> AssetClient {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        AssetClient::new(base, http).unwrap()
    }

    /// One admitted call's asset: the frame's own composition of a small
    /// notecard, with the ids and creator the pin draws.
    fn job() -> NotecardAsset {
        NotecardAsset {
            id: Uuid::from_u128(0x537),
            name: "made".to_string(),
            description: NOTECARD_DESCRIPTION.to_string(),
            creator_id: "00000000-0000-4000-8000-000000000001".to_string(),
            type_code: ferroan_scene::notecard::ASSET_TYPE_NOTECARD as i8,
            data: notecard_asset_data(b"hello\n"),
        }
    }

    /// The worker stores the asset the frame queued, byte for byte: the id,
    /// the name, the description, the notecard type, the owner as creator and
    /// the Linden text the frame composed, with `AssetBase`'s own defaults.
    #[tokio::test]
    async fn the_worker_stores_the_asset_the_frame_queued() {
        let (base, recorded) = mock_service(false).await;
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let worker = spawn(rx, mock_client(&base));
        let sent = job();
        tx.send(sent.clone()).await.unwrap();
        drop(tx);
        worker.await.unwrap();
        let guard = recorded.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(guard.attempts.len(), 1, "one store per job");
        let stored = &guard.attempts[0];
        assert_eq!(stored.id, sent.id);
        assert_eq!(stored.name, sent.name);
        assert_eq!(stored.description, sent.description);
        assert_eq!(stored.type_code, 7, "AssetType.Notecard");
        assert_eq!(stored.creator_id, sent.creator_id);
        assert_eq!(stored.data, sent.data);
        assert!(!stored.local && !stored.temporary && stored.flags == 0);
        assert_eq!(stored.upload_attempts, 0);
    }

    /// A refused store does not stop the worker: the first job's answer carries
    /// `UUID.Zero`, the refusal `AssetClient::store` answers `Ok(None)` for and
    /// this module logs, and the second job still posts, the drain continuing
    /// exactly as the pin's ignored store answer lets it.
    #[tokio::test]
    async fn a_refused_store_does_not_stop_the_worker() {
        let (base, recorded) = mock_service(true).await;
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let worker = spawn(rx, mock_client(&base));
        let first = job();
        let mut second = job();
        second.id = Uuid::from_u128(0x538);
        tx.send(first).await.unwrap();
        tx.send(second.clone()).await.unwrap();
        drop(tx);
        worker.await.unwrap();
        let guard = recorded.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(guard.attempts.len(), 2, "the worker kept draining");
        assert_eq!(guard.attempts[0].id, Uuid::from_u128(0x537));
        assert_eq!(guard.attempts[1].id, second.id);
    }
}
