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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleTeleportLandmarkRequest 10709-10755: the `m_assetService.Get`
//       read at 10723 and the null asset it answers at 10729-10737)
//   Source/OpenSim.Region.CoreModules.Framework.ServiceThrottle/ServiceThrottleModule.cs
//     (OnRegionHandleRequest 107-134: the `GetRegionByUUID(UUID.Zero, regionID)`
//       read at 124 and the `r.RegionHandle != 0` test at 131)
//   Source/OpenSim.Framework/AssetLandmark.cs (InternData 64-113, reached
//       through ferroan-scene's `decode_asset_landmark` and not re-read here)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The two sources below are the region's half of Q916's two viewer doors, and
// each keeps the pin's own answer for the case the pin has: a null asset is
// [`LandmarkAssetOutcome::Missing`] because 10729 tests `lma is null` and nothing
// else, a body `AssetLandmark` refuses is [`LandmarkAssetOutcome::Unreadable`]
// because 10740-10746 catches the `FormatException` that walk throws, and a row
// that is absent or whose `RegionHandle` is zero is [`RegionHandleOutcome::NotFound`]
// because 124-131 sends nothing for either. The two answers the pin has no case
// for are named on the variants themselves: a transport failure is
// [`LandmarkAssetOutcome::Failed`] and [`RegionHandleOutcome::Failed`], which
// the pin's connectors collapse into the null above, and a body past
// [`LANDMARK_TEXT_BYTES`] is [`LandmarkAssetOutcome::Oversize`], which the pin
// parses whatever its length.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's two grid reads for the viewer's own packets (Q916): one
//! landmark asset by identifier and one region handle by identifier.
//!
//! Neither reaches the frame. `TeleportLandmarkRequest` (65) and
//! `RegionHandleRequest` (309) are grid reads the pin runs from
//! `LLClientView`'s packet handler, and Ferroan's circuit runs them off its own
//! loop through the traits installed here — [`LandmarkAssetSource`] and
//! [`RegionHandleSource`] — with the answer pushed back onto the agent's
//! server-teleport seat. That is the shape [`crate::grid::GridLandmarkSource`]'s
//! three siblings carry, and the reason nothing in this file blocks: the circuit
//! awaits the future on a task it spawned (D6).
//!
//! The two are separate sources and not one, though both read the grid's asset
//! and region services. [`GridRegionHandleSource`] answers a handle for a viewer
//! that is about to show or use a landmark and [`GridLandmarkSource`] answers a
//! whole row for a teleport already under way; they share a connector call and
//! nothing else, and sharing a trait would tie the two doors' in-flight limits
//! together.
//!
//! [`LANDMARK_TEXT_BYTES`]'s ceiling is the one bound here that the pin has no
//! counterpart for, and it is Ferroan's: the decode runs on the circuit's task
//! and sixteen of those may run at once, so a body the transport already capped
//! at `asset.remote-body` (16 MiB) would otherwise be walked sixteen times over.
//! The ceiling is the script route's own number and reports under its own limit
//! id, `region.landmark-asset-text-bytes`, so the two doors' readouts stay
//! apart.

use std::future::Future;
use std::pin::Pin;

use ferroan_client::LandmarkAssetOutcome;
use ferroan_client::LandmarkAssetSource;
use ferroan_client::RegionHandleOutcome;
use ferroan_client::RegionHandleSource;
use ferroan_diag::{Kind, REGION_LANDMARK_ASSET_TEXT_BYTES, refuse};
use ferroan_scene::inventory_edits::LANDMARK_TEXT_BYTES;
use ferroan_scene::landmark_asset::{LandmarkDecode, decode_asset_landmark};
use uuid::Uuid;

use crate::config::RegionConfig;
use crate::grid::GridClient;
use crate::remote_asset::AssetClient;

/// `LLClientView.HandleTeleportLandmarkRequest`'s asset read
/// (`LLClientView.cs` 10723 at Pin10 `7dbaf74dd6`): the landmark the grid holds
/// under one identifier, read and parsed.
///
/// Unlike [`crate::grid::GridLandmarkSource`], nothing blocks here either: the
/// circuit runs this future on its own task and the seat carries the answer
/// back, so the asset service's own 30 second deadline — [`AssetClient`]'s, not
/// this file's — is the only bound on it.
pub struct GridLandmarkAssetSource {
    assets: Option<AssetClient>,
}

impl GridLandmarkAssetSource {
    /// The source for one region's configuration. An unset `asset_server_uri`
    /// or an unbuildable client leaves [`Self::assets`] `None`, which is the
    /// pin's null `m_assetService` and answers [`LandmarkAssetOutcome::Failed`]
    /// rather than [`LandmarkAssetOutcome::Missing`]: the pin's null service
    /// throws inside `AssetService.Get`, whose connector collapses that into a
    /// null and the handler reads it as the missing-asset sentence (10729-10736)
    /// — but a region that configured no asset server has not been asked and
    /// answered, and telling a viewer its landmark does not exist would be a
    /// claim this region cannot support. Every other asset site in this crate
    /// leaves the same `None` unbound and answers its own door's silence.
    pub fn new(config: &RegionConfig) -> Self {
        let assets = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .ok()
            .and_then(|http| AssetClient::new(&config.asset_server_uri, http));
        Self { assets }
    }
}

impl LandmarkAssetSource for GridLandmarkAssetSource {
    fn landmark_asset(
        &self,
        landmark_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = LandmarkAssetOutcome> + Send + '_>> {
        Box::pin(async move {
            let Some(assets) = self.assets.as_ref() else {
                return LandmarkAssetOutcome::Failed;
            };
            // `c.m_assetService.Get(lmid.ToString())` (10723). `AssetClient::
            // get_asset` keeps the service's null out of the asset's own empty
            // body — `Ok(None)` is the null answer and `Ok(Some(data))` an asset
            // whose `Data` may be null or empty — which is the split this door
            // needs, because the pin's null test (10729) is `lma is null` alone
            // and an empty body reaches `AssetLandmark` and throws there
            // (`AssetLandmark.cs` 66-68 decodes a null `Data` as the empty text,
            // so the walk finds no `region_id` and throws at 109-110). The
            // viewer's route reaches no type test, unlike `llTeleportAgent`'s
            // landmark leg (`LSLSystemAPI.cs` 4622), so the asset's own type is
            // not read here either.
            let data = match assets.get_asset(landmark_id).await {
                Ok(Some(data)) => data,
                Ok(None) => return LandmarkAssetOutcome::Missing,
                // The connector's own answer for an outage, an invalid document
                // or a body past `asset.remote-body`, collapsed as
                // `SynchronousRestObjectRequester.MakeGetRequest` collapses them
                // (`InventoryAccessModule.cs` 953-975 at Pin10 records the same
                // reading). [`LandmarkAssetOutcome::Failed`] carries the split
                // from the pin's null, as its three siblings do.
                Err(error) => {
                    tracing::warn!(
                        landmark_id = %landmark_id,
                        "grid landmark asset read failed: {error}"
                    );
                    return LandmarkAssetOutcome::Failed;
                }
            };
            // Ferroan's own ceiling, and the only bound on this leg the pin has
            // no counterpart for: the transport caps the body at
            // `asset.remote-body` (16 MiB) and this caps the work the read's own
            // task then does with it, because sixteen of those tasks may run at
            // once (`client.server-teleport-landmark-asset-reads`). The script
            // route carries the same ceiling under `region.landmark-text-bytes`
            // and for the same reason, on the frame thread.
            if data.len() > LANDMARK_TEXT_BYTES {
                refuse(
                    REGION_LANDMARK_ASSET_TEXT_BYTES,
                    Kind::Hard,
                    LANDMARK_TEXT_BYTES as u64,
                    data.len() as u64,
                    "landmark asset",
                );
                return LandmarkAssetOutcome::Oversize;
            }
            // `new AssetLandmark(lma)` (10740) and the `FormatException` its
            // constructor's walk throws (10741-10746), through the same decode
            // Q482e's script route uses. Both refusals are the pin's one
            // `catch`, so the viewer hears one sentence for either and the
            // variant names which for the log the pin writes at 10746.
            match decode_asset_landmark(&data) {
                LandmarkDecode::Parsed(landmark) => LandmarkAssetOutcome::Parsed(landmark),
                LandmarkDecode::NoRegionId | LandmarkDecode::NoLocalPos => {
                    LandmarkAssetOutcome::Unreadable
                }
            }
        })
    }
}

/// `ServiceThrottleModule.OnRegionHandleRequest`'s row read
/// (`ServiceThrottleModule.cs` 124 at Pin10 `7dbaf74dd6`): the handle of one
/// region, asked for by a viewer that is about to show or use a landmark.
///
/// A second source over the connector call [`crate::grid::GridLandmarkSource`]
/// makes, and separate from it for the reason the module doc gives. Nothing
/// blocks here: the circuit runs this future on its own task and the seat
/// carries the answer back.
pub struct GridRegionHandleSource {
    grid: GridClient,
}

impl GridRegionHandleSource {
    pub fn new(config: &RegionConfig) -> Self {
        Self {
            grid: GridClient::new(config),
        }
    }
}

impl RegionHandleSource for GridRegionHandleSource {
    fn region_handle(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = RegionHandleOutcome> + Send + '_>> {
        Box::pin(async move {
            match self.grid.region_handle_by_uuid(scope, region_id).await {
                Err(error) => {
                    tracing::warn!(
                        region_id = %region_id,
                        "grid region handle read failed: {error}"
                    );
                    RegionHandleOutcome::Failed
                }
                // The connector's null for a region the grid does not know, an
                // empty reply or a cell that throws (`GridServicesConnector.cs`
                // 229-248), which the module reads as `r == null` at 124 and
                // sends nothing for.
                Ok(None) => RegionHandleOutcome::NotFound,
                // The pin's second half of the same test (131):
                // `r.RegionHandle != 0`. A row that answered with a zero handle
                // is silence too, and
                // [`GridClient::region_handle_by_uuid`] packs `locX`/`locY` into
                // it, so a region the grid answers at world location (0, 0) is
                // this case and not a destination — unlike the landmark leg,
                // whose module tests the null row and not the handle
                // (`EntityTransferModule.cs` 1653).
                Ok(Some(0)) => RegionHandleOutcome::NotFound,
                Ok(Some(region_handle)) => RegionHandleOutcome::Found(region_handle),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use ferroan_http::{Field, FieldMap};
    use ferroan_scene::inventory_edits::ASSET_TYPE_LANDMARK;

    /// The identifier the asset read is asked for, and the region the body it
    /// answers names.
    const LANDMARK_ID: Uuid = Uuid::from_u128(0x916);
    const LANDMARK_REGION_ID: Uuid = Uuid::from_u128(0x1234);
    /// One landmark document, the shape `landmark_asset.rs`'s own tests read:
    /// version 2, a region, a local position and a handle (`AssetLandmark.cs`
    /// 64-113 at Pin10).
    const LANDMARK_BODY: &str = "Landmark version 2\n\
        region_id 00000000-0000-0000-0000-000000001234\n\
        local_pos 10 20 30\n\
        region_handle 1099511628032000\n";
    /// The same document with no `local_pos`, the second of the pin's two
    /// refusals (111-112).
    const LANDMARK_NO_POSITION: &str =
        "Landmark version 2\nregion_id 00000000-0000-0000-0000-000000001234\n";

    /// Count the refusals one limit id has reported. The diag metrics are a
    /// process-wide counter, so a test snapshots the count before and after to
    /// prove the bound fired exactly once — the shape `grid.rs`'s own tests use
    /// for `region.grid-name-search-rows`.
    fn limit_refusals(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// One `AssetBase` document carrying `data`, the form the pin's asset
    /// service answers a `Get` with and [`AssetClient::get_asset`] decodes.
    /// The type is the pin's own (`AssetType.Landmark`, `LSLSystemAPI.cs` 4622
    /// at Pin10) and this door reads no type, so the number is decoration here
    /// and not an assertion.
    fn asset_document(id: Uuid, data: &[u8]) -> Vec<u8> {
        ferroan_services::encode_asset(&ferroan_services::Asset {
            id,
            name: "Landmark".to_owned(),
            description: String::new(),
            type_code: ASSET_TYPE_LANDMARK as i8,
            local: false,
            temporary: false,
            creator_id: Uuid::nil().to_string(),
            flags: 0,
            data: data.to_vec(),
            upload_attempts: 0,
        })
    }

    /// The grid's `result` map as the handler's kvp carries it
    /// (`IGridService.cs` 411-438 at Pin10): `GetRegionByUUID` always answers
    /// `serverIP` and `serverPort`, and a cell passed as `None` is one this
    /// crate's reader defaults.
    fn region_row(cells: &[(&str, Option<&str>)]) -> Vec<u8> {
        let mut region = FieldMap::new();
        region.insert(
            "uuid".to_owned(),
            Field::Str(LANDMARK_REGION_ID.to_string()),
        );
        for (key, value) in cells {
            if let Some(value) = value {
                region.insert((*key).to_owned(), Field::Str((*value).to_owned()));
            }
        }
        let mut ok = FieldMap::new();
        ok.insert("result".to_owned(), Field::Map(region));
        ferroan_http::build_xml_response(&ok).unwrap().into_bytes()
    }

    /// The grid's null: `result` is not a map, which
    /// [`GridClient::region_handle_by_uuid`] answers `Ok(None)` for and the pin
    /// reads as `r == null` (`ServiceThrottleModule.cs` 124).
    fn null_row() -> Vec<u8> {
        let mut null = FieldMap::new();
        null.insert("result".to_owned(), Field::Str("null".to_owned()));
        ferroan_http::build_xml_response(&null)
            .unwrap()
            .into_bytes()
    }

    /// The queue [`local_service`] serves one `(status, body)` reply from per
    /// request, and the record of the path and body the last one asked for.
    /// Names and not spellings in place: the nested `Arc<Mutex<…>>` over a
    /// `VecDeque` of tuples is past clippy's complexity bound for a parameter
    /// type, and the bound is right — both read better once they have a name.
    type Replies = Arc<Mutex<VecDeque<(u16, Vec<u8>)>>>;
    type Seen = Arc<Mutex<String>>;

    /// A local HTTP service answering one queued `(status, body)` per request
    /// and recording the path and body the last one asked for, the shape
    /// `grid.rs`'s own production-source tests stand up. Returned: the base URI
    /// and the server task, which the test aborts.
    async fn local_service(replies: Replies, seen: Seen) -> (String, tokio::task::JoinHandle<()>) {
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            let (status, served) = replies
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .pop_front()
                .expect("one queued reply per request");
            *seen.lock().unwrap_or_else(|poison| poison.into_inner()) =
                format!("{} {body}", uri.path());
            async move {
                (
                    axum::http::StatusCode::from_u16(status).expect("a status this test wrote"),
                    [(axum::http::header::CONTENT_TYPE, "text/xml")],
                    served,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (base, serving)
    }

    /// A `MakeWriter` collecting everything the subscriber formats, as `grid.rs`'s
    /// capture does, so the failed read's line is an observed fact rather than a
    /// timing claim.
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

    /// The HTTP client [`GridLandmarkAssetSource::new`] builds, the two settings
    /// it sets and the one this source depends on: no redirect, because the pin's
    /// `AssetService.Get` follows none either.
    fn asset_http() -> reqwest::Client {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap()
    }

    /// The outcome as the word for its variant. [`LandmarkAssetOutcome`] carries
    /// no `PartialEq` — the pin's handler is a chain of branches on which of the
    /// five it is and never compares two of them — so an assertion here names the
    /// variant the same way the handler's own order does, rather than teaching
    /// the enum a derive the port does not have.
    fn outcome_name(outcome: LandmarkAssetOutcome) -> &'static str {
        match outcome {
            LandmarkAssetOutcome::Parsed(_) => "Parsed",
            LandmarkAssetOutcome::Missing => "Missing",
            LandmarkAssetOutcome::Unreadable => "Unreadable",
            LandmarkAssetOutcome::Oversize => "Oversize",
            LandmarkAssetOutcome::Failed => "Failed",
        }
    }

    /// The production [`GridLandmarkAssetSource`] over a local asset service, and
    /// not a stub of the trait: every answer the pin's handler reads off one
    /// `AssetService.Get` (`LLClientView.cs` 10723-10754 at Pin10) plus the one
    /// ceiling that is Ferroan's own.
    ///
    /// The four the pin has are a document that reads, a status that is not a
    /// success (its null at 10729, and [`LandmarkAssetOutcome::Missing`]), an
    /// empty body (which reaches the walk and is refused there, because
    /// `AssetLandmark.cs` 66-68 decodes a null `Data` as the empty text and the
    /// walk finds no `region_id` and throws at 109-110), and a document whose
    /// last `region_id` reads but carries no `local_pos` (111-112) — the two
    /// refusals are one `catch` at 10741-10746, so both answer
    /// [`LandmarkAssetOutcome::Unreadable`]. A reply that is not a document is
    /// [`LandmarkAssetOutcome::Failed`], the arm a transport failure takes too,
    /// and the two the pin's connector collapses into the null above and this
    /// crate does not; the difference is recorded on the variant. A source with
    /// no asset server configured is [`LandmarkAssetOutcome::Failed`] and asks
    /// nothing.
    ///
    /// The ceiling case is the one that reddens on a wrong implementation: its
    /// body is a **valid** landmark padded past [`LANDMARK_TEXT_BYTES`], so
    /// deleting the `data.len() > LANDMARK_TEXT_BYTES` refusal turns it into
    /// `Parsed` and the assertion below fails. The refusal count beside it
    /// witnesses the bound and not only the answer, which is the half a viewer
    /// cannot see.
    #[tokio::test]
    async fn grid_landmark_asset_source_reads_the_pins_legs_and_its_own_ceiling() {
        // The number `docs/limits/region.landmark-asset-text-bytes.md` records.
        // The case below pads a body past the constant and counts the refusal,
        // but neither pins the constant against the recorded bound, and a ceiling
        // moved without its document would otherwise redden nothing.
        assert_eq!(LANDMARK_TEXT_BYTES, 65536, "docs/limits/ records 65536");
        let oversize = format!("{LANDMARK_BODY}{}", "x".repeat(LANDMARK_TEXT_BYTES + 1));
        let replies = Arc::new(Mutex::new(VecDeque::from([
            (
                200u16,
                asset_document(LANDMARK_ID, LANDMARK_BODY.as_bytes()),
            ),
            (404u16, Vec::new()),
            (200u16, asset_document(LANDMARK_ID, b"")),
            (
                200u16,
                asset_document(LANDMARK_ID, LANDMARK_NO_POSITION.as_bytes()),
            ),
            (200u16, b"not a document".to_vec()),
            (200u16, asset_document(LANDMARK_ID, oversize.as_bytes())),
        ])));
        let seen = Arc::new(Mutex::new(String::new()));
        let (base, serving) = local_service(Arc::clone(&replies), Arc::clone(&seen)).await;
        let source = GridLandmarkAssetSource {
            assets: AssetClient::new(&base, asset_http()),
        };

        // The document the pin reads: version, region, position and handle, all
        // four of them the walk's own fields and none of them a type.
        match source.landmark_asset(LANDMARK_ID).await {
            LandmarkAssetOutcome::Parsed(landmark) => {
                assert_eq!(landmark.version, 2);
                assert_eq!(landmark.region_id, LANDMARK_REGION_ID);
                assert_eq!(landmark.position, [10.0, 20.0, 30.0]);
                assert_eq!(landmark.region_handle, 1099511628032000);
                assert_eq!(&*landmark.gatekeeper, "");
            }
            other => panic!("the service's document reads: {other:?}"),
        }
        // 10723 asks the asset service for the landmark's own identifier.
        assert_eq!(
            seen.lock().unwrap().clone(),
            format!("/assets/{LANDMARK_ID} "),
            "the read is a GET of the asset the packet named"
        );

        // 10729's null: a status that is not a success.
        assert_eq!(
            outcome_name(source.landmark_asset(LANDMARK_ID).await),
            "Missing",
            "a 404 is the pin's null asset and the sentence at 10735"
        );

        // An empty body reaches the walk and the walk throws.
        assert_eq!(
            outcome_name(source.landmark_asset(LANDMARK_ID).await),
            "Unreadable",
            "an empty body is the pin's FormatException and the sentence at 10747"
        );
        // A region and no local position: the second refusal, the same sentence.
        assert_eq!(
            outcome_name(source.landmark_asset(LANDMARK_ID).await),
            "Unreadable",
            "a document with no local_pos is the same catch"
        );

        // A reply that is not a document, the arm an outage takes too.
        assert_eq!(
            outcome_name(source.landmark_asset(LANDMARK_ID).await),
            "Failed",
            "an undecodable reply sends nothing, as its three siblings do"
        );

        // Ferroan's own ceiling, and the only bound on this leg the pin has no
        // counterpart for: the body is a valid landmark, so this case answers
        // Oversize and not Parsed *only* because the ceiling runs first.
        let before = limit_refusals(ferroan_diag::REGION_LANDMARK_ASSET_TEXT_BYTES);
        assert_eq!(
            outcome_name(source.landmark_asset(LANDMARK_ID).await),
            "Oversize",
            "a body past the ceiling is refused before the walk, and answers the \
             pin's 10747 sentence like every other unreadable body"
        );
        assert_eq!(
            limit_refusals(ferroan_diag::REGION_LANDMARK_ASSET_TEXT_BYTES),
            before + 1,
            "the ceiling reports under its own limit id"
        );

        // A region that configured no asset server asks nothing and answers the
        // arm an outage takes, not the null: telling a viewer its landmark does
        // not exist would be a claim this region cannot support.
        let unconfigured = GridLandmarkAssetSource { assets: None };
        assert_eq!(
            outcome_name(unconfigured.landmark_asset(LANDMARK_ID).await),
            "Failed",
            "an unconfigured region is not a grid that answered null"
        );
        assert!(
            replies.lock().unwrap().is_empty(),
            "the unconfigured source made no request"
        );

        serving.abort();
    }

    /// The production [`GridRegionHandleSource`] over a local grid service, and
    /// not a stub of the trait: the pin's two halves of one test and the two
    /// answers that are not the pin's.
    ///
    /// `ServiceThrottleModule.OnRegionHandleRequest` (`ServiceThrottleModule.cs`
    /// 107-134 at Pin10) sends `SendRegionHandle(regionID, r.RegionHandle)`
    /// (132) only when the client is live, a row answered **and** its handle not
    /// zero. So a row that answers carries the handle packed from its world
    /// location (`Util.UIntsToLong`, `IGridService.cs` 496-499), a `result` that
    /// is not a map is the connector's null (229-248) and `r == null` at 124, a
    /// row at world location (0, 0) packs to a zero handle and is the second
    /// half at 131, and a transport failure is [`RegionHandleOutcome::Failed`] —
    /// which the pin's connector collapses into the null above and this crate
    /// does not.
    ///
    /// The (0, 0) row is the case that tells this door from the landmark one and
    /// is asserted as such: `grid.rs`'s own test records that
    /// [`crate::grid::GridLandmarkSource`] answers **Found** for the same row,
    /// because the landmark leg reaches the handle overload, which tests no
    /// handle at all (`EntityTransferModule.cs` 1662, 1666 into 5430-5451).
    /// Refusing the zero handle here, or accepting it there, would answer a
    /// viewer for a region the pin would teleport to.
    ///
    /// The scope is `UUID.Zero` on every request because 124 passes it and not a
    /// scope the caller holds, and the reply carries the **request's** identifier
    /// through at 132 rather than one read back off the row.
    #[tokio::test]
    async fn grid_region_handle_source_keeps_the_pins_two_halves_of_one_test() {
        let replies = Arc::new(Mutex::new(VecDeque::from([
            (
                200u16,
                region_row(&[
                    ("locX", Some("256")),
                    ("locY", Some("512")),
                    ("sizeX", Some("256")),
                    ("sizeY", Some("512")),
                    ("serverIP", Some("127.0.0.1")),
                    ("serverPort", Some("8002")),
                ]),
            ),
            (200u16, null_row()),
            (
                200u16,
                region_row(&[
                    ("locX", Some("0")),
                    ("locY", Some("0")),
                    ("sizeX", Some("256")),
                    ("sizeY", Some("256")),
                    ("serverIP", Some("127.0.0.1")),
                    ("serverPort", Some("8002")),
                ]),
            ),
            // A non-2xx, which `MakePostRequest`'s status check turns into the
            // error the connector's catch answers null for (GridServicesConnector.cs
            // 231, 243-246) and this source keeps apart from the null.
            (500u16, b"error".to_vec()),
        ])));
        let seen = Arc::new(Mutex::new(String::new()));
        let (base, serving) = local_service(Arc::clone(&replies), Arc::clone(&seen)).await;
        let source = GridRegionHandleSource {
            grid: GridClient::from_base(&base),
        };
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let capture = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(capture);
        let region_id = Uuid::from_u128(17);

        assert_eq!(
            source.region_handle(Uuid::nil(), region_id).await,
            RegionHandleOutcome::Found((256u64 << 32) | 512),
            "the handle is the reply's world location, packed the way \
             GridRegion.RegionHandle derives it"
        );
        let request = seen.lock().unwrap().clone();
        assert!(request.contains("METHOD=get_region_by_uuid"), "{request}");
        assert!(
            request.contains(&format!("SCOPEID={}", Uuid::nil())),
            "{request}"
        );
        assert!(
            request.contains(&format!("REGIONID={region_id}")),
            "{request}"
        );

        assert_eq!(
            source.region_handle(Uuid::nil(), region_id).await,
            RegionHandleOutcome::NotFound,
            "a result that is not a map is the pin's `r == null` at 124"
        );
        assert_eq!(
            source.region_handle(Uuid::nil(), region_id).await,
            RegionHandleOutcome::NotFound,
            "a row at world location (0, 0) packs to a zero handle and the pin \
             tests `r.RegionHandle != 0` at 131 — unlike the landmark leg"
        );
        assert_eq!(
            source.region_handle(Uuid::nil(), region_id).await,
            RegionHandleOutcome::Failed,
            "a transport failure sends nothing, as its three siblings do"
        );
        let logged =
            String::from_utf8(lines.lock().unwrap().clone()).expect("the subscriber formats UTF-8");
        assert!(
            logged.contains("grid region handle read failed"),
            "the failed read is logged; captured:\n{logged}"
        );

        serving.abort();
    }
}
