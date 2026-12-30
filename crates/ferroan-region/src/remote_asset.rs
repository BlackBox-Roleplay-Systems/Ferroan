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

use std::time::Duration;

use ferroan_diag::{self, ASSET_REMOTE_BODY, Kind};
use ferroan_services::{Asset, decode_asset, encode_asset};
use uuid::Uuid;

pub const MAX_ASSET_BODY: usize = 16 * 1024 * 1024;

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

    /// POST an `AssetBase` document and answer with the id the asset carries
    /// afterwards.
    ///
    /// `Ok(Some(id))` is the exchange completed and the service answered with an
    /// id of its own: `id` is what `asset.ID` holds once the store is over, and
    /// it equals `asset.id` when the service echoed it. `AssetServicesConnector.
    /// Store` (`Source/OpenSim.Services.Connectors/Asset/AssetServicesConnector.cs`
    /// 352-377 at Pin10 `7dbaf74dd6`) asks for the reply at 355, tests
    /// `newID != asset.ID` at 368 and assigns it at 372 — the assignment the
    /// pin's own comment at 370-371 puts there for old asset servers.
    /// `AssetBase.ID` forwards to `AssetMetadata.ID` (`Source/OpenSim.Framework/
    /// AssetBase.cs` 211-215), whose setter (321-330) takes a value that parses
    /// as a UUID into **both** `m_id` and `m_fullid`, and `FullID`'s getter
    /// (303-307) returns `m_fullid`. A service that answered a different valid
    /// UUID therefore replaces the one `CreateAsset` drew, and a caller that
    /// reads `FullID` after the store reads the replacement — which
    /// `InventoryAccessModule.cs` 218 does, for the landmark's item.
    ///
    /// `Ok(None)` is a **refusal**: the exchange completed and the service
    /// answered with nothing that reaches `FullID`. 362-365 returns
    /// `string.Empty` for an empty reply or for `UUID.Zero`, which is what
    /// `AssetService.Store` answers when its database would not take the
    /// document (`Source/OpenSim.Services.AssetService/AssetService.cs`
    /// 177-180), serialized by `AssetServerPostHandler.cs` 106-112 as a **200**
    /// carrying that zero as its `<string>`, the handler setting no status of
    /// its own on that path. A reply that parses as no UUID at all does reach
    /// 368 and is assigned, but the setter's `UUID.TryParse` at 323 fails and
    /// takes it into `m_id` alone, leaving `m_fullid` — and so every reader of
    /// `FullID` — on the drawn id. That is `None` here too, and it is the reason
    /// this answers an id and not a bool: the two answers the pin gives are
    /// "the asset now carries this" and "the asset still carries what it had",
    /// and a bool cannot tell the first from the second when the first is the id
    /// already sent.
    ///
    /// A status that is not a success is **not** a refusal, and reads as the
    /// `Err` a service that could not answer produces. The pin's own handler
    /// catches nothing around `Store` (108) — `BaseStreamHandler.cs` 71 calls
    /// `ProcessRequest` unguarded — so a fault inside the service leaves the
    /// method and reaches the server's catch-all, which sets 500
    /// (`BaseHttpServer.cs` 870-880). An outage, a proxy and a shut-down
    /// listener answer the same way with a status and no document. The
    /// connector does catch it on this side: 353-360 wraps the request in a
    /// `try` whose `catch` answers `null`, and 362 reads `null` the way it reads
    /// an empty reply, so an `Err` here leaves the asset's id where a refusal
    /// leaves it. The two are kept apart because the callers log them apart, and
    /// reading an outage as a refusal would file a fault the service never
    /// answered beside the answer it did give. The inventory client in the same
    /// crate reads its own service's status the same way (`inventory.rs`
    /// 504-506), and that is the write the pin's 416 makes.
    pub async fn store(&self, asset: &Asset) -> Result<Option<Uuid>, AssetFailure> {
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
        Ok(stored_id(&bytes))
    }
}

/// 362-374's answer over one reply body: the id the asset carries once the
/// store is over, or `None` when nothing in the reply reaches `FullID`.
///
/// An absent `<string>` element, a body that is not the serializer's document,
/// a `<string>` that parses as no UUID and the zero UUID all answer `None`,
/// because each leaves `asset.ID` — and so `FullID` — on the id that was sent.
/// A reply that parses as a non-zero UUID answers `Some` of it whether or not it
/// differs from the one sent: 368's `newID != asset.ID` only skips the
/// assignment, and an assignment of the same value changes nothing.
fn stored_id(bytes: &[u8]) -> Option<Uuid> {
    xml_string(bytes)
        .and_then(|text| Uuid::parse_str(text.trim()).ok())
        .filter(|id| !id.is_nil())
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

    #[test]
    fn a_serializer_string_document_yields_the_id() {
        let id = "00000000-0000-4000-8000-0000000000aa";
        let document = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<string xmlns=\"http://schemas.microsoft.com/2003/10/Serialization/\">{id}</string>"
        );
        assert_eq!(xml_string(document.as_bytes()), Some(id));
    }

    /// One `<string>` document in the shape
    /// `AssetServerPostHandler.cs` 108-112 writes with
    /// `ServerUtils.SerializeResult(new XmlSerializer(typeof(string)), id)`.
    fn reply(text: &str) -> Vec<u8> {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<string xmlns=\"http://schemas.microsoft.com/2003/10/Serialization/\">{text}</string>"
        )
        .into_bytes()
    }

    /// Q911 finding 1, over the pin's own three outcomes. The source is
    /// `AssetServicesConnector.cs` 352-377 and `AssetBase.cs` 303-331 at Pin10
    /// `7dbaf74dd6`: an id that parses and is not zero is assigned at 372 and
    /// the setter at 323 takes it into `m_fullid`, which `FullID` returns; the
    /// zero, the empty and the unparseable each leave it alone.
    #[test]
    fn a_store_reply_replaces_the_id_only_when_it_parses_as_one() {
        let sent = Uuid::parse_str("00000000-0000-4000-8000-0000000000aa").unwrap();
        let replacement = Uuid::parse_str("00000000-0000-4000-8000-0000000000bb").unwrap();
        // 368's `newID != asset.ID` false: the echo assigns nothing, and the id
        // the asset carries is the one it already had.
        assert_eq!(stored_id(&reply(&sent.to_string())), Some(sent));
        // 368 true and 372's assignment: `AssetMetadata.ID`'s setter (323) takes
        // a parseable value into `m_fullid`, so `FullID` — and 218's item — read
        // the service's id and not the drawn one.
        assert_eq!(
            stored_id(&reply(&replacement.to_string())),
            Some(replacement),
            "a valid reply replaces the drawn id"
        );
        // `AssetService.Store` 177-180's `UUID.Zero`, which 362 reads as an
        // empty answer and returns `string.Empty` for without assigning.
        assert_eq!(stored_id(&reply(&Uuid::nil().to_string())), None);
        // 362's `string.IsNullOrEmpty` half: a document with no text at all.
        assert_eq!(stored_id(&reply("")), None);
        // A body that parses as no UUID reaches 368 and is assigned, but the
        // setter's `TryParse` at 323 fails and takes it into `m_id` alone.
        assert_eq!(stored_id(&reply("not-a-uuid")), None);
        // No `<string>` element for `xml_string` to find, which is the shape a
        // handler fault or a proxy's own page answers with.
        assert_eq!(stored_id(b"<html></html>"), None);
        assert_eq!(stored_id(b""), None);
    }
}
