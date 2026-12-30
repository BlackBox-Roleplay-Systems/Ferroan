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
//       read at 10717, the `lma is null` test at 10719 and the two failure
//       sentences at 10730 and 10743)
//   Source/OpenSim.Region.CoreModules/Framework/ServiceThrottle/ServiceThrottleModule.cs
//     (OnRegionHandleRequest 107-134: the `GetRegionByUUID(UUID.Zero, regionID)`
//       read at 125, the `r.RegionHandle != 0` test at 127 and the
//       `SendRegionHandle` at 128)
//   Source/OpenSim.Server.Handlers/Asset/AssetServerConnector.cs (the configured
//       `RedirectURL` at 69, passed to the get handler at 88) and
//       Source/OpenSim.Server.Handlers/Asset/AssetServerGetHandler.cs (the 302
//       at 158), and Source/OpenSim.Framework/WebUtil.cs (the redirect-enabled
//       shared handler at 213-214 and the client the requester takes at 1592):
//       the redirect ceiling [`crate::remote_asset::ASSET_REDIRECTS`] reproduces
//   Source/OpenSim.Framework/AssetLandmark.cs (InternData 64-113, reached
//       through ferroan-scene's `decode_asset_landmark` and not re-read here)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The two sources below are the region's half of Q916's two viewer doors, and
// each keeps the pin's own answer for the case the pin has: a null asset is
// [`LandmarkAssetOutcome::Missing`] because 10719 tests `lma is null` and nothing
// else, a body `AssetLandmark` refuses is [`LandmarkAssetOutcome::Unreadable`]
// because 10735-10745 catches the exception that walk throws, and a row
// that is absent or whose `RegionHandle` is zero is [`RegionHandleOutcome::NotFound`]
// because 112-128 sends nothing for either. The two answers the pin has no case
// for are named on the variants themselves: a transport failure is
// [`LandmarkAssetOutcome::Failed`] and [`RegionHandleOutcome::Failed`], which
// the pin's connectors collapse into the null above, and a body past
// [`LANDMARK_TEXT_BYTES`] is [`LandmarkAssetOutcome::Oversize`], which the pin
// parses whatever its length.
//
// The asset client follows a service's redirects and stops at the tenth hop, the
// ceiling `WebUtil`'s shared handler sets (`WebUtil.cs` 213-214) and the one the
// requester's client runs on (1592); a configured asset service answers a 302
// from `AssetServerGetHandler.cs` 158 to hand the read to the server holding the
// asset (`AssetServerConnector.cs` 69), so a client with redirects off reads a
// valid landmark as an absent one. The ceiling, its readout and the reason are
// [`crate::remote_asset::ASSET_REDIRECTS`].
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
use crate::remote_asset::{ASSET_REDIRECTS, AssetClient};

/// The HTTP client every landmark asset read goes through, built here and not
/// inline in [`GridLandmarkAssetSource::new`] so the tests below drive **this**
/// policy and not a second one written to match it. The redirect half is the
/// reason it is a function: the source follows the service's redirects and stops
/// at [`ASSET_REDIRECTS`], the ceiling `WebUtil`'s shared handler sets
/// (`WebUtil.cs` 213-214 at Pin10) on the handler the requester's client runs on
/// (1592), because a 302 from `AssetServerGetHandler.cs` 158 is how the pin hands
/// an asset read to the server holding it (`AssetServerConnector.cs` 69) and
/// redirects off — as this had until Q916's review — read that hand-off as a
/// miss. A test with redirects off cannot redden on that, and the two cases
/// below are what keeps it from going off again.
fn landmark_asset_http() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(ASSET_REDIRECTS))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .ok()
}

/// `LLClientView.HandleTeleportLandmarkRequest`'s asset read
/// (`LLClientView.cs` 10717 at Pin10 `7dbaf74dd6`): the landmark the grid holds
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
    /// pin's null `m_assetService` and answers [`LandmarkAssetOutcome::Failed`].
    /// The two read the same on the wire, because both are the pin's connector
    /// null and the circuit sends 10730's sentence for either; what tells them
    /// apart is the region's log, which names a read that failed and not a
    /// landmark that is absent. A region that configured no asset server throws
    /// inside `AssetService.Get` at the pin and sends nothing, so this is a
    /// divergence and [`docs/found/Q916.md`](../../../docs/found/Q916.md)
    /// records it: the viewer's own timeout is the pin's answer, and a sentence
    /// that ends the wait is the one a misconfigured region should give.
    ///
    /// The client follows the service's redirects and stops at
    /// [`ASSET_REDIRECTS`]; [`landmark_asset_http`] is where that policy lives,
    /// and why it is not written inline here.
    pub fn new(config: &RegionConfig) -> Self {
        let assets =
            landmark_asset_http().and_then(|http| AssetClient::new(&config.asset_server_uri, http));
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
                // No asset server configured, so no read was made and none can
                // be. The pin throws here and sends nothing; see
                // [`GridLandmarkAssetSource::new`] for the divergence and the
                // line in `docs/found/Q916.md` that records it.
                tracing::warn!(
                    landmark_id = %landmark_id,
                    "grid landmark asset read failed: no asset server configured"
                );
                return LandmarkAssetOutcome::Failed;
            };
            // `c.m_assetService.Get(lmid.ToString())` (10717). `AssetClient::
            // get_asset` keeps the service's null out of the asset's own empty
            // body — `Ok(None)` is the null answer and `Ok(Some(data))` an asset
            // whose `Data` may be null or empty — which is the split this door
            // needs, because the pin's null test (10719) is `lma is null` alone
            // and an empty body reaches `AssetLandmark` and throws there
            // (`AssetLandmark.cs` 66-68 decodes a null `Data` as the empty text,
            // so the walk finds no `region_id` and throws at 109-110). The
            // viewer's route reaches no type test, unlike `llTeleportAgent`'s
            // landmark leg (`LSLSystemAPI.cs` 4622), so the asset's own type is
            // not read here either.
            let data = match assets.get_asset(landmark_id).await {
                Ok(Some(data)) => data,
                // The service answered and the asset is not there. At the pin
                // this null carries two causes and the wire cannot tell them
                // apart: `AssetServicesConnector.Get` (127-140) reaches the
                // asset through `WebUtil.MakeGetRequest`, whose three catches
                // (1635-1659) leave `deserial` at the `default` 1586 gave it and
                // return it at 1666, so an outage is the same null as an absent
                // row. Ferroan splits them — the `Err` arm below is the outage —
                // and the circuit sends 10730's sentence for both, so what tells
                // them apart for an operator is this line and that one, and the
                // pin's own `LogWarning` at 10729 names the identifier the same
                // way.
                Ok(None) => {
                    tracing::warn!(
                        landmark_id = %landmark_id,
                        "grid landmark asset not found"
                    );
                    return LandmarkAssetOutcome::Missing;
                }
                // The connector's own answer for an outage, an invalid document
                // or a body past `asset.remote-body`, collapsed as
                // `SynchronousRestObjectRequester.MakeGetRequest` collapses them
                // (`InventoryAccessModule.cs` 953-975 at Pin10 records the same
                // reading). [`LandmarkAssetOutcome::Failed`] keeps an outage apart
                // from an absent asset for this log and not for the wire: the pin
                // collapses both into the null at 10719 and sends 10730's
                // sentence for either.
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
            // `new AssetLandmark(lma)` (10737) and the `FormatException` its
            // constructor's walk throws (10739-10745), through the same decode
            // Q482e's script route uses. Both refusals are the pin's one
            // `catch`, so the viewer hears one sentence for either and the
            // variant names which for the log the pin writes at 10742.
            let decoded = decode_asset_landmark(&data);
            match decoded {
                LandmarkDecode::Parsed(landmark) => LandmarkAssetOutcome::Parsed(landmark),
                LandmarkDecode::NoRegionId | LandmarkDecode::NoLocalPos => {
                    // A body that is an asset and not a landmark: empty, cut
                    // short or of another format. The pin's `LogWarning` at
                    // 10742 carries the exception's message; the walk's two
                    // refusals name which field was missing instead, which is
                    // what an operator can act on.
                    tracing::warn!(
                        landmark_id = %landmark_id,
                        bytes = data.len(),
                        reason = if matches!(decoded, LandmarkDecode::NoRegionId) {
                            "no region id"
                        } else {
                            "no local position"
                        },
                        "grid landmark asset could not be read"
                    );
                    LandmarkAssetOutcome::Unreadable
                }
            }
        })
    }
}

/// `ServiceThrottleModule.OnRegionHandleRequest`'s row read
/// (`ServiceThrottleModule.cs` 125 at Pin10 `7dbaf74dd6`): the handle of one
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
                // 229-248), which the module reads as `r == null` at 127 and
                // sends nothing for.
                Ok(None) => RegionHandleOutcome::NotFound,
                // The pin's second half of the same test (127):
                // `r.RegionHandle != 0`. A row that answered with a zero handle
                // is silence too, and [`GridClient::region_handle_by_uuid`]
                // packs `locX`/`locY` into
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
    /// reads as `r == null` (`ServiceThrottleModule.cs` 127).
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

    /// A queued `(status, Location, body)` reply and the paths asked for in
    /// order, named as [`Replies`] and [`Seen`] are: the nested
    /// `Arc<Mutex<…>>` is past clippy's complexity bound for a parameter type,
    /// and the bound is right.
    type Hops = Arc<Mutex<VecDeque<(u16, String, Vec<u8>)>>>;
    type Paths = Arc<Mutex<Vec<String>>>;

    /// A local asset service answering one queued `(status, Location, body)` per
    /// request and recording every path it was asked for, in order —
    /// [`local_service`] with the header this pair of cases turns on, which its
    /// queued reply has no place to put and which records one path and not the
    /// chain.
    ///
    /// Once the queue runs out the service answers with a redirect to the next
    /// path and carries on counting, because the ceiling is what bounds an
    /// endless chain and not the queue: a queue that ran out would answer with a
    /// dropped connection, which reads as a transport failure and would let the
    /// ceiling case below pass for the wrong reason.
    async fn redirect_service(
        replies: Hops,
        paths: Paths,
    ) -> (String, tokio::task::JoinHandle<()>) {
        // The body is the second extractor and unread. axum's handler macro
        // requires its **last** argument to impl `FromRequest` and the rest
        // `FromRequestParts`, and `Uri` is only the latter, so a one-argument
        // handler cannot take one; [`local_service`] carries `body: String` for
        // the same reason. This takes `Bytes` and reads neither, because a
        // redirect carries no request body to record.
        //
        // The reply is a tuple and not a built `Response`, for the reason the
        // macro's own body gives: it ends in `.into_response()`, which for a
        // `Response<T>` yields `Response<T>` and not the `Response<BoxBody>` the
        // handler's future has to produce. A tuple composes to that body.
        let app =
            axum::Router::new().fallback(move |uri: axum::http::Uri, _body: axum::body::Bytes| {
                let path = uri.path().to_owned();
                paths
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(path.clone());
                let (status, location, served) = replies
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .pop_front()
                    .unwrap_or((302u16, format!("{path}/hop"), Vec::new()));
                async move {
                    let mut headers = axum::http::HeaderMap::new();
                    if !location.is_empty() {
                        headers.insert(
                            axum::http::header::LOCATION,
                            axum::http::HeaderValue::from_str(&location)
                                .expect("a path this test built"),
                        );
                    }
                    (
                        axum::http::StatusCode::from_u16(status).expect("a status this test wrote"),
                        headers,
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

    /// The HTTP client [`GridLandmarkAssetSource::new`] builds, taken from that
    /// function and not written out here: the redirect policy is the half of the
    /// client the two cases below turn on, and a second builder in this module
    /// would test a policy production never runs.
    fn asset_http() -> reqwest::Client {
        landmark_asset_http().expect("a client reqwest builds from a ceiling and a deadline")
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
    /// `AssetService.Get` (`LLClientView.cs` 10717-10754 at Pin10) plus the one
    /// ceiling that is Ferroan's own.
    ///
    /// The four the pin has are a document that reads, a status that is not a
    /// success (its null at 10719, and [`LandmarkAssetOutcome::Missing`]), an
    /// empty body (which reaches the walk and is refused there, because
    /// `AssetLandmark.cs` 66-68 decodes a null `Data` as the empty text and the
    /// walk finds no `region_id` and throws at 109-110), and a document whose
    /// last `region_id` reads but carries no `local_pos` (111-112) — the two
    /// refusals are one `catch` at 10739-10745, so both answer
    /// [`LandmarkAssetOutcome::Unreadable`]. A reply that is not a document is
    /// [`LandmarkAssetOutcome::Failed`], the arm a transport failure takes too,
    /// and the two are what the pin's connector collapses into the null above.
    /// They answer the same sentence the null answers (10730), and the variant
    /// keeps them apart for this crate's log and not for the viewer's. A source
    /// with no asset server configured is also [`LandmarkAssetOutcome::Failed`]
    /// and asks nothing.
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
        // 10717 asks the asset service for the landmark's own identifier.
        assert_eq!(
            seen.lock().unwrap().clone(),
            format!("/assets/{LANDMARK_ID} "),
            "the read is a GET of the asset the packet named"
        );

        // 10719's null: a status that is not a success.
        assert_eq!(
            outcome_name(source.landmark_asset(LANDMARK_ID).await),
            "Missing",
            "a 404 is the pin's null asset and the sentence at 10730"
        );

        // An empty body reaches the walk and the walk throws.
        assert_eq!(
            outcome_name(source.landmark_asset(LANDMARK_ID).await),
            "Unreadable",
            "an empty body is the pin's FormatException and the sentence at 10743"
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
            "an undecodable reply is the connector's null and the circuit sends \
             10730's sentence for it"
        );

        // Ferroan's own ceiling, and the only bound on this leg the pin has no
        // counterpart for: the body is a valid landmark, so this case answers
        // Oversize and not Parsed *only* because the ceiling runs first.
        let before = limit_refusals(ferroan_diag::REGION_LANDMARK_ASSET_TEXT_BYTES);
        assert_eq!(
            outcome_name(source.landmark_asset(LANDMARK_ID).await),
            "Oversize",
            "a body past the ceiling is refused before the walk, and answers the \
             pin's 10743 sentence like every other unreadable body"
        );
        assert_eq!(
            limit_refusals(ferroan_diag::REGION_LANDMARK_ASSET_TEXT_BYTES),
            before + 1,
            "the ceiling reports under its own limit id"
        );

        // A region that configured no asset server asks nothing and answers the
        // arm an outage takes, not the null: the grid was never asked, so there
        // is no answer to tell apart. The circuit sends 10730's sentence for it
        // as it does for an outage, which is a divergence from the pin — a null
        // `m_assetService` throws out of the handler there and the viewer gets
        // nothing — and `docs/found/Q916.md` records it.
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

    /// A redirect the service answers on its own origin is followed and the asset
    /// behind it is read (Q916, the review's finding 3).
    ///
    /// The pin's asset service hands a read it cannot serve to the server holding
    /// the asset: `AssetServerGetHandler` answers its own 404 with
    /// `httpResponse.Redirect(rurl)` (`AssetServerGetHandler.cs` 152-160 at Pin10,
    /// the redirect at 158) from the `RedirectURL` `AssetServerConnector.cs` 69
    /// read and passed to that handler at 88, and the requester runs on the
    /// redirect-enabled shared handler (`WebUtil.cs` 213-214 into 1592). So the
    /// 302 is not a miss. A client built with redirects off — as this source's was
    /// until the review — reads it as one, answers [`LandmarkAssetOutcome::Missing`]
    /// for a landmark that exists, and the circuit sends 10730's "Could not find
    /// the landmark asset data" for it.
    ///
    /// The two paths are this test's own and same-origin, which is the case the
    /// review names and the one that needs no foreign grid: the first holds nothing
    /// and points at the second, which holds the document. The assertion that
    /// reddens on a client with redirects off is the path list, because such a
    /// client makes one request and never asks for the second.
    #[tokio::test]
    async fn a_same_origin_asset_redirect_is_followed_and_the_landmark_is_read() {
        let moved = format!("/moved/{LANDMARK_ID}");
        let replies = Arc::new(Mutex::new(VecDeque::from([
            (302u16, moved.clone(), Vec::new()),
            (
                200u16,
                String::new(),
                asset_document(LANDMARK_ID, LANDMARK_BODY.as_bytes()),
            ),
        ])));
        let paths = Arc::new(Mutex::new(Vec::<String>::new()));
        let (base, serving) = redirect_service(Arc::clone(&replies), Arc::clone(&paths)).await;
        let source = GridLandmarkAssetSource {
            assets: AssetClient::new(&base, asset_http()),
        };

        match source.landmark_asset(LANDMARK_ID).await {
            LandmarkAssetOutcome::Parsed(landmark) => {
                assert_eq!(landmark.version, 2);
                assert_eq!(landmark.region_id, LANDMARK_REGION_ID);
                assert_eq!(landmark.position, [10.0, 20.0, 30.0]);
                assert_eq!(landmark.region_handle, 1099511628032000);
            }
            other => panic!(
                "a redirect on the service's own origin is the pin's hand-off and \
                 not its null at 10719: {other:?}"
            ),
        }
        assert_eq!(
            *paths.lock().unwrap(),
            vec![format!("/assets/{LANDMARK_ID}"), moved],
            "the read was handed off and then made at the path the hand-off named"
        );

        serving.abort();
    }

    /// The pin's redirect ceiling and the request count its own runtime made at
    /// one, both read out of
    /// [`fixtures/profiles/redirects.json`](../../../fixtures/profiles/redirects.json)
    /// and not retyped here. The recording is `tools/profiles-oracle redirects`
    /// driving `WebUtil.PostToService` at Pin10 on .NET 10.0.15: its
    /// `handler.max_automatic_redirects` is the `MaxAutomaticRedirections`
    /// `WebUtil.cs` 213-214 sets on the shared handler the asset requester's
    /// client is taken from (1592) — the handler
    /// [`docs/limits/asset.redirect-hops.md`](../../../docs/limits/asset.redirect-hops.md)
    /// cites and [`landmark_asset_http`] composes — and its `chains` rows are the
    /// endless chains that same runtime ran: ten hops followed, the eleventh
    /// refused, `source_failures: 0` and a redirect status in the returned
    /// message, which is the shape `reqwest::Error::is_redirect` names.
    ///
    /// Both figures come from the recording rather than from [`ASSET_REDIRECTS`]
    /// because a case that reads its own expectation out of the constant under
    /// test stays green at any value that constant is moved to. The recording is
    /// the ceiling's witness here and the constant is what is measured against
    /// it, so raising or lowering one reddens this case instead of carrying its
    /// figure along.
    fn recorded_redirect_chain() -> (usize, usize) {
        let recording: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/profiles/redirects.json"))
                .expect("the recording");
        let figure = |value: &serde_json::Value| -> usize {
            value
                .as_u64()
                .expect("a recorded figure")
                .try_into()
                .expect("a recorded figure that fits a usize")
        };
        let ceiling = figure(&recording["handler"]["max_automatic_redirects"]);
        let chains = recording["chains"].as_array().expect("the recorded chains");
        assert!(!chains.is_empty(), "the recording holds no endless chain");
        let requests = figure(&chains[0]["requests_to_source"]);
        for chain in chains {
            assert_eq!(
                figure(&chain["requests_to_source"]),
                requests,
                "the recording's endless chains disagree on what its ceiling costs"
            );
            assert_eq!(
                chain["source_failures"].as_u64(),
                Some(0),
                "a recorded chain that failed before reaching the ceiling"
            );
        }
        assert_eq!(
            requests,
            ceiling + 1,
            "the recording's own two figures disagree: {requests} requests at a \
             ceiling of {ceiling}"
        );
        (ceiling, requests)
    }

    /// An endless chain stops at the pin's tenth hop and says so
    /// (`asset.redirect-hops`).
    ///
    /// The ceiling is the pin's and not Ferroan's: `MaxAutomaticRedirections = 10`
    /// (`WebUtil.cs` 213-214 at Pin10) on the shared handler the requester's
    /// client is taken from (1592), and Q860 measured the same shape on the
    /// profile door — an endless chain cost the pin's runtime eleven requests,
    /// ten followed and the eleventh refused. Both figures are read out of
    /// [`fixtures/profiles/redirects.json`](../../../fixtures/profiles/redirects.json)
    /// by [`recorded_redirect_chain`] and not out of [`ASSET_REDIRECTS`], which
    /// is the constant under test; see that function for why.
    ///
    /// The answer is [`LandmarkAssetOutcome::Failed`] and not
    /// [`LandmarkAssetOutcome::Missing`]: no asset was absent, the read failed, and
    /// the distinction is the one [`GridLandmarkAssetSource::landmark_asset`] keeps
    /// for the region's log. The circuit sends 10730's sentence for either, so the
    /// viewer sees the same silence — which is also what the pin gives a chain it
    /// cannot follow, its connector collapsing the error into the null at 10719.
    #[tokio::test]
    async fn an_endless_asset_redirect_stops_at_the_pins_ceiling_and_reports_it() {
        let refusals = limit_refusals(ferroan_diag::ASSET_REDIRECT_HOPS);
        let paths = Arc::new(Mutex::new(Vec::<String>::new()));
        // An empty queue, so the service redirects every request and the only
        // thing that ends the chain is the client.
        let (base, serving) =
            redirect_service(Arc::new(Mutex::new(VecDeque::new())), Arc::clone(&paths)).await;
        let source = GridLandmarkAssetSource {
            assets: AssetClient::new(&base, asset_http()),
        };

        assert_eq!(
            outcome_name(source.landmark_asset(LANDMARK_ID).await),
            "Failed",
            "a chain past the ceiling is a read that failed and not an asset that \
             is absent"
        );
        let (ceiling, requests) = recorded_redirect_chain();
        assert_eq!(
            ASSET_REDIRECTS, ceiling,
            "the ceiling [`landmark_asset_http`] composes is the one the pin's \
             handler ran, as the recording measures it"
        );
        let asked = paths.lock().unwrap().len();
        assert_eq!(
            asked, requests,
            "the recording's own figure for an endless chain: every hop the \
             ceiling allows followed and the next one refused"
        );
        assert!(
            asked > 1,
            "the chain was followed at all, and not refused on its first hop"
        );
        assert_eq!(
            limit_refusals(ferroan_diag::ASSET_REDIRECT_HOPS),
            refusals + 1,
            "the refused hop reports under its own limit id"
        );

        serving.abort();
    }

    /// The production [`GridRegionHandleSource`] over a local grid service, and
    /// not a stub of the trait: the pin's two halves of one test and the two
    /// answers that are not the pin's.
    ///
    /// `ServiceThrottleModule.OnRegionHandleRequest` (`ServiceThrottleModule.cs`
    /// 107-134 at Pin10) sends `SendRegionHandle(regionID, r.RegionHandle)`
    /// (128) only when the client is live, a row answered **and** its handle not
    /// zero. So a row that answers carries the handle packed from its world
    /// location (`Util.UIntsToLong`, `IGridService.cs` 496-499), a `result` that
    /// is not a map is the connector's null (229-248) and `r == null` at 127, a
    /// row at world location (0, 0) packs to a zero handle and is the second
    /// half at 127, and a transport failure is [`RegionHandleOutcome::Failed`] —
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
    /// The scope is `UUID.Zero` on every request because 125 passes it and not a
    /// scope the caller holds, and the reply carries the **request's** identifier
    /// through at 128 rather than one read back off the row.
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
            "a result that is not a map is the pin's `r == null` at 127"
        );
        assert_eq!(
            source.region_handle(Uuid::nil(), region_id).await,
            RegionHandleOutcome::NotFound,
            "a row at world location (0, 0) packs to a zero handle and the pin \
             tests `r.RegionHandle != 0` at 127 — unlike the landmark leg"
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
