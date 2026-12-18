// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// The source file carries both grants this notice lists: the Halcyon and
// OpenSimulator contributor lines at LSLSystemAPI.cs 2-3 and the BSD-3-Clause
// grant of 9-36, the Halcyon text in licenses/Halcyon.txt and the
// OpenSimulator text in licenses/OpenSimulator-BSD-3-Clause.txt (NOTICE.md).
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (llRequestInventoryData 5880-5953 — the queued asset read 5912-5917,
//      whose null-asset answer the worker reproduces and whose parse the frame
//      runs)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: the pin queues on the process-wide thread pool with no
// bound and reads the asset inside the queued body; Ferroan's frame thread does
// no I/O (D39), so the job rides a bounded channel to the region's one landmark
// task and the GET runs there, under `region.landmark-fetch-jobs`. The worker
// fetches and hands the bytes back; it does not type-check the asset, as the
// pin's body does not, and it does not parse — the frame parses what comes back
// (`crate::inventory_edits::parse_landmark_text`), so the answer's spelling
// stays with the code that posts it.
// Ferroan changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's landmark asset worker (Q448, the P4.G6.2 row).
//!
//! `llRequestInventoryData`'s queued read
//! (`LSLSystemAPI.cs` 5912-5917 at Pin10): the frame admits a landmark hit,
//! answers the query key and leaves the script its second, and the asset GET
//! runs here — the one place a region task may do the I/O the frame thread may
//! not (D39). The pin's body reads the asset, parses its text and posts the
//! answer on the process thread pool; this worker does the first of those and
//! hands the bytes to the frame, which parses and posts (D6: one task, not one
//! per call).
//!
//! A null answer — no asset, or a transport or decode failure — is
//! [`LandmarkFetch::Missing`], and the frame posts the empty text the pin's
//! null-asset branch posts (5917). No type check runs: the pin's body reads
//! `asset.Data` whatever the asset's type is, so a landmark id that points at
//! a texture answers that texture's bytes and the parse finds no `local_pos`
//! line and answers the origin.

use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::inventory_edits::{LandmarkFetch, LandmarkJob};
use tokio::sync::mpsc::Receiver;
use uuid::Uuid;

use crate::remote_asset::AssetClient;

/// Spawn the one landmark worker. The inbox comes from
/// [`TerrainFrame::landmark_inbox`], and `assets` is the region's asset service
/// client. The drain ends when the frame drops its sender, as every drive's
/// does.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: Receiver<LandmarkJob>,
    assets: AssetClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, assets).await;
    })
}

async fn run(frame: Arc<TerrainFrame>, mut inbox: Receiver<LandmarkJob>, assets: AssetClient) {
    while let Some(job) = inbox.recv().await {
        let asset = job.asset;
        let fetch = fetch_landmark(&assets, asset).await;
        if let Err(error) = frame.landmark_fetched(job, fetch) {
            tracing::warn!("ferroan-region: the landmark fetch answer was not posted: {error}");
        }
    }
}

/// The pin's GET (5916) and its null-asset branch (5917). Split out from the
/// drain loop so a test can drive it against a service without a frame, as
/// `notecard_drive`'s is.
async fn fetch_landmark(assets: &AssetClient, asset: Uuid) -> LandmarkFetch {
    match assets.get(asset).await {
        Ok(Some(fetched)) => LandmarkFetch::Data(fetched.data),
        // A missing asset, a transport failure and a decode failure are one
        // answer here: the empty text, which the frame posts.
        _ => LandmarkFetch::Missing,
    }
}
