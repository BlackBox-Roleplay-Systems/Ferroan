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
//! null-asset branch posts (5917). The three shapes are one **answer** and not
//! one **readout**: the pin's own REST layer logs an outage at Error and an
//! undecodable body at Debug, and logs nothing for a 404
//! (`WebUtil.cs` 1635-1659 at Pin10, the layer
//! `AssetServicesConnector.Get` 127-149 reaches through), so the failure arm
//! warns here with the asset id and the absent arm leaves no line. No type
//! check runs: the pin's body reads `asset.Data` whatever the asset's type is,
//! so a landmark id that points at a texture answers that texture's bytes and
//! the parse finds no `local_pos` line and answers the origin.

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

/// The drain loop: one job at a time, the fetch and the post-back both on this
/// task's thread (D6), ending when the frame drops its sender as every drive's
/// does.
///
/// **This loop's seam is untested, and that is recorded rather than overlooked.**
/// [`fetch_landmark`] is witnessed below and not here. The frame-side end to end
/// in `crates/ferroan-scene/src/frame/tests/inventory_edits_replay.rs` hand-posts
/// the fetch, because ferroan-scene does not depend on ferroan-region and cannot
/// spawn this worker at all; and driving `run` from this crate needs a
/// `TerrainFrame` whose request channel has registered the job's query, which is
/// the teardown seam `TerrainFrame` does not expose and which the row's second
/// review round already weighed and set aside (`docs/found/Q448.md`). So the
/// chain is witnessed frame→inbox and fetch→answer, and these nine lines between
/// them are the uncovered span.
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
///
/// All three null shapes answer the same and are read out differently, because
/// the pin's own transport reads them differently. Its catch block
/// (`WebUtil.cs` 1635-1659 at Pin10, in `MakeGetRequest` 1578, the layer
/// `AssetServicesConnector.Get` 127-149 reaches through at 140) logs an outage
/// at Error (1649, the statusless branch) and an undecodable body at Debug
/// (1654), and skips the one status that is not a failure — a 404 (1643, where
/// `NotFound` is the status the `else if` lets fall through with no line). So
/// `Ok(None)` is the silent null and `Err` is the null with a line naming the
/// asset id: the shape the crate's three rez workers already carry
/// (`rez_drive.rs` 223-233, `script_rez_drive.rs` 68-78 and
/// `remote_load_drive.rs` 122-138 at this tip), each of which splits the same
/// match and warns in the `Err` arm while the answer stays the pin's null.
async fn fetch_landmark(assets: &AssetClient, asset: Uuid) -> LandmarkFetch {
    match assets.get(asset).await {
        Ok(Some(fetched)) => LandmarkFetch::Data {
            type_code: fetched.type_code,
            data: fetched.data,
        },
        // The service holds no asset for the id. The pin's 404 branch is
        // silent, so this is the null with no line: the empty text, which the
        // frame posts.
        Ok(None) => LandmarkFetch::Missing,
        // A transport or decode failure. The answer is still the pin's null —
        // its `catch` posts the same empty text (5948) — and the line is the
        // readout its own transport layer leaves for an outage, so a dead
        // asset service is not told apart from a landmark whose asset does not
        // exist only by the script.
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the asset service failed for landmark asset {asset}: {error}; the pin's Get answers null and the frame posts the empty text"
            );
            LandmarkFetch::Missing
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use ferroan_scene::inventory_edits::ASSET_TYPE_LANDMARK;
    use std::sync::Mutex;
    use std::time::Duration;

    /// The landmark asset the mock serves and the reads name.
    fn landmark_asset() -> Uuid {
        Uuid::from_u128(0x448_00a5)
    }

    /// The landmark's text, as a served asset carries it.
    fn landmark_text() -> Vec<u8> {
        b"Landmark version 2\nlocal_pos 128.5 256.25 40\n".to_vec()
    }

    /// What the mock asset service answers with.
    #[derive(Clone)]
    enum Serve {
        /// The landmark, encoded as the asset service encodes an asset.
        Landmark,
        /// A 404: the id the service does not hold.
        Absent,
        /// A 200 whose body is not an asset, so the decode fails.
        Garbage,
    }

    /// The mock asset service (the `notecard_drive` tests' shape): one GET route
    /// answering the landmark asset — the only id it knows — and 404 for every
    /// other id.
    async fn mock_asset_server(serve: Serve) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let landmark = landmark_asset();
        let app = axum::Router::new().route(
            "/assets/{id}",
            axum::routing::get(
                move |axum::extract::Path(id): axum::extract::Path<String>| {
                    let serve = serve.clone();
                    async move {
                        let Ok(asset_id) = Uuid::parse_str(&id) else {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        };
                        if asset_id != landmark {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        }
                        match serve {
                            Serve::Landmark => {
                                let asset = ferroan_services::Asset {
                                    id: asset_id,
                                    name: "landmark".to_owned(),
                                    description: String::new(),
                                    type_code: ASSET_TYPE_LANDMARK as i8,
                                    local: false,
                                    temporary: false,
                                    creator_id: Uuid::nil().to_string(),
                                    flags: 0,
                                    data: landmark_text(),
                                    upload_attempts: 0,
                                };
                                (
                                    axum::http::StatusCode::OK,
                                    [(axum::http::header::CONTENT_TYPE, "text/xml")],
                                    ferroan_services::encode_asset(&asset),
                                )
                                    .into_response()
                            }
                            Serve::Garbage => (
                                axum::http::StatusCode::OK,
                                [(axum::http::header::CONTENT_TYPE, "text/xml")],
                                b"not an asset".to_vec(),
                            )
                                .into_response(),
                            Serve::Absent => axum::http::StatusCode::NOT_FOUND.into_response(),
                        }
                    }
                },
            ),
        );
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        base
    }

    fn asset_client(base: &str) -> AssetClient {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        AssetClient::new(base, http).unwrap()
    }

    /// A base nothing listens on: the listener is bound to learn a free port and
    /// then dropped, so the GET meets a refused connection and not the client's
    /// own timeout.
    async fn dead_base() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        base
    }

    /// The hit: the worker hands back the asset's own bytes, untyped and
    /// unparsed, which is the split the module doc names — the frame parses what
    /// comes back, and the pin's body reads `asset.Data` whatever the type is. A
    /// mutation that type-checked the asset here, or parsed its text, reddens on
    /// the bytes.
    #[tokio::test]
    async fn the_fetch_hands_back_the_landmarks_own_bytes() {
        let base = mock_asset_server(Serve::Landmark).await;
        let assets = asset_client(&base);
        let LandmarkFetch::Data { type_code, data } =
            fetch_landmark(&assets, landmark_asset()).await
        else {
            panic!("the landmark asset read as the null answer");
        };
        assert_eq!(data, landmark_text());
        // The asset's own type code rides with the bytes, because the teleport
        // leg (Q482e) type-checks the asset as well as the inventory item it
        // found; the dataserver leg never looks at it.
        assert_eq!(type_code, ASSET_TYPE_LANDMARK as i8);
    }

    /// The service does not hold the id: the null answer, which the frame posts
    /// as the empty text the pin's null-asset branch posts (5917), and no line,
    /// which is what the pin's own transport leaves for a 404
    /// (`WebUtil.cs` 1643 at Pin10). The witness below measures that silence
    /// against a subscriber its other half proves arrives.
    #[tokio::test]
    async fn a_missing_asset_is_the_null_answer() {
        let base = mock_asset_server(Serve::Absent).await;
        let assets = asset_client(&base);
        assert_eq!(
            fetch_landmark(&assets, landmark_asset()).await,
            LandmarkFetch::Missing
        );
    }

    /// A body the decoder refuses is the same null answer and not a different
    /// one, as the module doc's "a transport or decode failure" says. The pin
    /// reads it at Debug rather than Error (`WebUtil.cs` 1651-1655 at Pin10);
    /// one warn for both is the shape the crate's three rez workers carry,
    /// because `AssetFailure` keeps no detail to tell the two apart by.
    #[tokio::test]
    async fn an_undecodable_asset_is_the_null_answer() {
        let base = mock_asset_server(Serve::Garbage).await;
        let assets = asset_client(&base);
        assert_eq!(
            fetch_landmark(&assets, landmark_asset()).await,
            LandmarkFetch::Missing
        );
    }

    /// An outage is the same null answer too: `World.AssetService.Get` answering
    /// null with the outage included (5916-5917), which is why this arm is not
    /// a retry. The line it leaves is the readout the pin's own transport leaves
    /// for it (`WebUtil.cs` 1649 at Pin10), and the witness below is what holds
    /// that line and the absent arm's silence in place together.
    #[tokio::test]
    async fn a_transport_failure_is_the_null_answer() {
        let base = dead_base().await;
        let assets = asset_client(&base);
        assert_eq!(
            fetch_landmark(&assets, landmark_asset()).await,
            LandmarkFetch::Missing
        );
    }

    /// The capture writer `rez_drive`'s and `terrain_save`'s retry tests
    /// install: the lines one test's subscriber formats, so the witness reads
    /// the worker's own warn line instead of timing it.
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

    fn captured(lines: &Arc<Mutex<Vec<u8>>>) -> String {
        String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .expect("the subscriber formats UTF-8")
    }

    /// The readout split the arm makes, witnessed through one capture: an
    /// outage leaves a line naming the asset id and an absent asset leaves
    /// none, which is the pin's own transport's split (`WebUtil.cs`
    /// 1635-1659 at Pin10 — Error at 1649 for a statusless failure, nothing at
    /// 1643 for a 404). Both drives share the buffer, so the absent arm's
    /// silence is measured against a subscriber the failure arm's line has
    /// already proved arrives: a mutation that warned in the `Ok(None)` arm
    /// reddens the first assertion, and one that dropped the `Err` arm's warn
    /// reddens the second rather than passing on an empty buffer.
    #[tokio::test]
    async fn the_outage_leaves_a_line_and_the_absent_asset_does_not() {
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        // A callsite's interest is cached process-wide on its first hit, and
        // the two null-arm tests above hit this one on threads carrying no
        // subscriber of their own; recomputing it against this thread's
        // subscriber undoes that, as `rez_drive`'s re-drive does.
        tracing::callsite::rebuild_interest_cache();

        // The absent shape first, while the buffer is still empty.
        let absent = mock_asset_server(Serve::Absent).await;
        let assets = asset_client(&absent);
        assert_eq!(
            fetch_landmark(&assets, landmark_asset()).await,
            LandmarkFetch::Missing
        );
        let text = captured(&lines);
        assert!(
            !text.contains("asset service failed"),
            "the pin's 404 branch is silent and this one shouted: {text}"
        );

        // Then the outage, which is the shape that must leave a line.
        let outage = dead_base().await;
        let assets = asset_client(&outage);
        let expected = format!(
            "the asset service failed for landmark asset {}:",
            landmark_asset()
        );
        for _ in 0..3 {
            assert_eq!(
                fetch_landmark(&assets, landmark_asset()).await,
                LandmarkFetch::Missing
            );
            if captured(&lines).contains(&expected) {
                break;
            }
            tracing::callsite::rebuild_interest_cache();
        }
        let text = captured(&lines);
        assert!(
            text.contains(&expected),
            "the outage left no line naming the asset id; captured: {text}"
        );
    }
}
