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
//   Source/OpenSim.Services.Connectors/Asset/AssetServicesConnector.cs
//   Source/OpenSim.Server.Handlers/Asset/AssetServerPostHandler.cs
//   KanikaBreed/OpenSim-Tranquillity @ 40432e0f83d3802434f898a4e28687bd977d5cf5
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! HTTP asset GET and POST against Robust. The region keeps no asset store.
//! Bodies are capped at 16 MiB. Failures do not include the reply.
//!
//! A **zero** id is answered locally, as the pin's connector answers it
//! ([`answered_locally`] below), and no request goes out for one.

use std::time::Duration;

use ferroan_diag::{self, ASSET_REMOTE_BODY, Kind};
use ferroan_services::{Asset, decode_asset, encode_asset};
use uuid::Uuid;

pub const MAX_ASSET_BODY: usize = 16 * 1024 * 1024;

/// Whether the connector answers this id itself instead of asking the service.
///
/// `RegionAssetConnectorModule.Get` 367-373 at Pin10 `7dbaf74dd6`:
///
/// ```csharp
/// if (asset == null)
/// {
///     if (id.Equals(Util.UUIDZeroString))
///     {
///         callBack(id, sender, null);
///         return false;
///     }
/// ```
///
/// `Util.UUIDZeroString` is `UUID.Zero.ToString()` (`OpenSim.Framework/Util.cs`
/// 196), the dashed lowercase form a `Uuid::nil()` prints as, so the two agree on
/// exactly one id. The region keeps no asset cache — `asset == null` always — so
/// this is the first thing every GET here does, on all three roads below, and the
/// null it answers is the one each caller already has a use for: the transfer
/// worker's `SendAssetNotFound` (status −2), and the two other roads' own
/// not-found.
///
/// The id is not a bound and this is not a refusal, so nothing is reported
/// through `ferroan_diag`: the pin logs nothing on this path either, and a
/// zero id is a request the viewer sent, not one the region had to turn away.
fn answered_locally(id: Uuid) -> bool {
    id.is_nil()
}

/// A transport or size failure. The reply body is not kept.
#[derive(Debug)]
pub struct AssetFailure;

impl std::fmt::Display for AssetFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("asset service request failed")
    }
}

impl std::error::Error for AssetFailure {}

#[derive(Clone)]
pub struct AssetClient {
    base: String,
    http: reqwest::Client,
}

impl AssetClient {
    pub fn new(service_uri: &str, http: reqwest::Client) -> Option<Self> {
        let base = service_uri.trim().trim_end_matches('/').to_owned();
        if base.is_empty() {
            None
        } else {
            Some(Self { base, http })
        }
    }

    /// Missing, empty, or undecodable assets are `Ok(None)`.
    pub async fn get(&self, id: Uuid) -> Result<Option<Asset>, AssetFailure> {
        if answered_locally(id) {
            return Ok(None);
        }
        let response = self
            .http
            .get(format!("{}/assets/{id}", self.base))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|_| AssetFailure)?;
        if !response.status().is_success() {
            return Ok(None);
        }
        let bytes = read_limited(response).await?;
        let decoded = decode_asset(&bytes).map_err(|_| AssetFailure)?;
        if decoded.data_nil || decoded.asset.data.is_empty() {
            return Ok(None);
        }
        Ok(Some(decoded.asset))
    }

    /// `AssetService.Get` for the inventory rez (Q73), which tells the
    /// service's null from an asset with no data
    /// (`InventoryAccessModule.cs` 953–975 at Pin10): `Ok(None)` is the null
    /// answer, `Ok(Some(data))` an asset whose `Data` may be null or empty,
    /// and `Err` a transport or decode failure the caller maps to the null
    /// answer, as `SynchronousRestObjectRequester.MakeGetRequest` collapses
    /// an outage or an invalid document into one. [`Self::get`] keeps
    /// collapsing the empty case for the texture and bake reads.
    pub async fn get_asset(&self, id: Uuid) -> Result<Option<Vec<u8>>, AssetFailure> {
        if answered_locally(id) {
            return Ok(None);
        }
        let response = self
            .http
            .get(format!("{}/assets/{id}", self.base))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|_| AssetFailure)?;
        if !response.status().is_success() {
            return Ok(None);
        }
        let bytes = read_limited(response).await?;
        let decoded = decode_asset(&bytes).map_err(|_| AssetFailure)?;
        Ok(Some(decoded.asset.data))
    }

    /// `AssetService.Get` for an asset transfer (Q939), which needs three
    /// things [`Self::get_asset`] does not carry.
    ///
    /// The **type code**, because `AssetReceived` refuses a direct script read
    /// on it (`LLClientView.cs` 13364-13366 at Pin10) and the refusal is on the
    /// request's source and not on the asset's, so the same asset read by two
    /// roads answers differently.
    ///
    /// And the service's null answer told apart from an asset whose `Data` is
    /// nil, because the two take different answers: `Ok(None)` is the null the
    /// pin's `try`/`catch` around the GET produces and `AssetReceived` sends
    /// `SendAssetNotFound` (3810-3821) for, while `Ok(Some((type, None)))` is an
    /// asset that exists with nil data and `SendAsset` refuses at 3734-3738 with
    /// a log line and no packet. An asset with **empty** data is neither: it is
    /// `Ok(Some((type, Some(vec![]))))`, and `SendAsset` answers `TransferInfo`
    /// alone with `Size` 0 (3760). [`Self::get`] collapses the empty case and
    /// [`Self::get_asset`] does not carry the type, so neither serves the
    /// transfer.
    pub async fn get_transfer_asset(
        &self,
        id: Uuid,
    ) -> Result<Option<(i8, Option<Vec<u8>>)>, AssetFailure> {
        // The estate covenant's road (Q939). `RegionSettings.cs` 409 defaults the
        // covenant to `UUID.Zero` and a (153) whose source is `SimEstate` names no
        // asset of its own (`LLClientView.cs` 10212-10217), so this is the id the
        // default region sends here for every estate request — and the pin answers
        // it locally at `RegionAssetConnectorModule.Get` 369-373 without a fetch.
        // A GET for it would carry the 30 s timeout below and, on the region's one
        // transfer worker, hold every other viewer's queued read behind it.
        if answered_locally(id) {
            return Ok(None);
        }
        let response = self
            .http
            .get(format!("{}/assets/{id}", self.base))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|_| AssetFailure)?;
        if !response.status().is_success() {
            return Ok(None);
        }
        let bytes = read_limited(response).await?;
        let decoded = decode_asset(&bytes).map_err(|_| AssetFailure)?;
        let type_code = decoded.asset.type_code;
        let data = (!decoded.data_nil).then_some(decoded.asset.data);
        Ok(Some((type_code, data)))
    }

    /// POST an `AssetBase` document. Success requires the service to echo the id.
    ///
    /// `Ok(false)` is a **refusal**: the exchange completed and the service
    /// answered with an id of its own that is not the one sent, which is what
    /// `AssetService.Store` returns when its database would not take the
    /// document — `UUID.Zero` (`AssetService.cs` 177–180 at Pin10
    /// `7dbaf74dd6`), serialized by `AssetServerPostHandler.cs` 106–112 as a
    /// **200** carrying that zero as its `<string>`, the handler setting no
    /// status of its own on that path.
    ///
    /// A status that is not a success is **not** a refusal, and reads as the
    /// `Err` a service that could not answer produces. The pin's own handler
    /// catches nothing around `Store` (108) — `BaseStreamHandler.cs` 71 calls
    /// `ProcessRequest` unguarded — so a fault inside the service leaves the
    /// method and reaches the server's catch-all, which sets 500
    /// (`BaseHttpServer.cs` 870–880). An outage, a proxy and a shut-down
    /// listener answer the same way with a status and no document. Reading one
    /// of those as the refusal would file a fault the service never answered
    /// beside the answer it did give, and the two callers above tell apart on
    /// that line: a save keeps the reference its item had on an `Err` and
    /// persists the repoint on an `Ok(false)`. The inventory client in the same
    /// crate reads its own service's status the same way (`inventory.rs`
    /// 504–506), and that is the write the pin's 416 makes.
    pub async fn store(&self, asset: &Asset) -> Result<bool, AssetFailure> {
        let response = self
            .http
            .post(format!("{}/assets/", self.base))
            .timeout(Duration::from_secs(30))
            .header(reqwest::header::CONTENT_TYPE, "text/xml")
            .body(encode_asset(asset))
            .send()
            .await
            .map_err(|_| AssetFailure)?;
        if !response.status().is_success() {
            return Err(AssetFailure);
        }
        let bytes = read_limited(response).await?;
        Ok(xml_string(&bytes).is_some_and(|text| {
            Uuid::parse_str(text.trim())
                .ok()
                .is_some_and(|id| id == asset.id)
        }))
    }
}

async fn read_limited(mut response: reqwest::Response) -> Result<Vec<u8>, AssetFailure> {
    if let Some(length) = response
        .content_length()
        .filter(|length| *length > MAX_ASSET_BODY as u64)
    {
        ferroan_diag::refuse(
            ASSET_REMOTE_BODY,
            Kind::Hard,
            MAX_ASSET_BODY as u64,
            length,
            "asset",
        );
        return Err(AssetFailure);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| AssetFailure)? {
        let next = bytes.len().saturating_add(chunk.len());
        if next > MAX_ASSET_BODY {
            ferroan_diag::refuse(
                ASSET_REMOTE_BODY,
                Kind::Hard,
                MAX_ASSET_BODY as u64,
                next as u64,
                "asset",
            );
            return Err(AssetFailure);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn xml_string(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    let start = text.find("<string")?;
    let open = text[start..].find('>')? + start + 1;
    let end = text[open..].find("</string>")? + open;
    Some(text[open..end].trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_serializer_string_document_yields_the_id() {
        let id = "00000000-0000-4000-8000-0000000000aa";
        let document = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<string xmlns=\"http://schemas.microsoft.com/2003/10/Serialization/\">{id}</string>"
        );
        assert_eq!(xml_string(document.as_bytes()), Some(id));
    }

    /// `Some(true)` is the service's null, `Some(false)` an asset and `None` a
    /// failure: `AssetFailure` carries no `PartialEq` of its own, and the three
    /// roads below answer with three different payload types.
    fn is_null<T>(found: Result<Option<T>, AssetFailure>) -> Option<bool> {
        found.ok().map(|found| found.is_none())
    }

    /// A listener that records every path asked of it and then holds the reply for
    /// a second, the way a service that cannot answer in time does. The hold is
    /// what makes the wait below observable rather than merely inferred.
    async fn holding_service() -> (String, Arc<Mutex<Vec<String>>>) {
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = {
            let recorded = Arc::clone(&recorded);
            axum::Router::new().route(
                "/assets/{id}",
                axum::routing::get(
                    move |axum::extract::Path(id): axum::extract::Path<String>| {
                        let recorded = Arc::clone(&recorded);
                        async move {
                            recorded.lock().unwrap().push(format!("/assets/{id}"));
                            tokio::time::sleep(Duration::from_secs(1)).await;
                            axum::http::StatusCode::NOT_FOUND.into_response()
                        }
                    },
                ),
            )
        };
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (base, recorded)
    }

    /// Q939's fifth finding, on all three GET roads.
    ///
    /// `RegionSettings.cs` 409 defaults the covenant to `UUID.Zero`, and a
    /// (153) whose source is `SimEstate` names no asset of its own, so the estate
    /// road hands the connector that zero (`LLClientView.cs` 10212-10217 into
    /// `MakeAssetRequest` 13295-13301). The pin's connector **completes that
    /// lookup locally**: `RegionAssetConnectorModule.Get` 367-373 answers a zero
    /// id with `callBack(id, sender, null)` and returns `false` without enqueueing
    /// a fetch, and the null is what `AssetReceived` answers with
    /// `SendAssetNotFound` (3810-3821) — status −2, size 0, at once.
    ///
    /// A GET for it instead waits the 30 s this request carries, and on the
    /// region's one transfer worker it delays every other viewer's queued read
    /// behind it. So the observable is that no request went out at all.
    #[tokio::test]
    async fn the_zero_id_is_answered_locally_on_every_road_and_never_reaches_the_service() {
        let (base, recorded) = holding_service().await;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap();
        let client = AssetClient::new(&base, http).unwrap();

        let transfer = client.get_transfer_asset(Uuid::nil()).await;
        let plain = client.get_asset(Uuid::nil()).await;
        let collapsed = client.get(Uuid::nil()).await;

        let asked = recorded.lock().unwrap().clone();
        assert!(
            asked.is_empty(),
            "the connector asked the asset service for {asked:?}; the pin's \
             RegionAssetConnectorModule.Get answers UUID.Zero locally at 369-373 \
             and enqueues no fetch for it"
        );
        assert_eq!(
            (is_null(transfer), is_null(plain), is_null(collapsed)),
            (Some(true), Some(true), Some(true)),
            "every road answers the service's null, which is the `SendAssetNotFound` \
             the frame sends at status -2"
        );
    }
}
