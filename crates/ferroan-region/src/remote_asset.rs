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

use ferroan_diag::{self, ASSET_REDIRECT_HOPS, ASSET_REMOTE_BODY, Kind};
use ferroan_services::{Asset, decode_asset, encode_asset};
use uuid::Uuid;

pub const MAX_ASSET_BODY: usize = 16 * 1024 * 1024;

/// `MaxAutomaticRedirections` on the shared handler `GetNewGlobalHttpClient`
/// builds (`WebUtil.cs` 213-214 at Pin10 `7dbaf74dd6`) with
/// `AllowAutoRedirect = true`, which is the handler the asset requester's client
/// runs on (1592): the pin follows an asset service's redirect and stops at the
/// tenth hop.
///
/// The redirect exists because the asset server may hand a request to another
/// one. `AssetServerConnector.cs` 69 reads the configured `RedirectURL` and
/// `AssetServerGetHandler.cs` 152-160 sends it as a 302 at 158 when the asset is
/// held elsewhere, so a region whose asset service answers that way is a
/// deployment the pin supports and one a client with redirects off answers as a
/// miss — which is what this crate did until Q916's review, and what made a
/// same-origin redirect to a valid landmark read as an absent one.
///
/// The ceiling is the pin's and not a bound Ferroan added. A chain past it is
/// the one transport failure that is a bound being hit rather than a service
/// being unreachable, so it leaves a readout under
/// [asset.redirect-hops](../../../docs/limits/asset.redirect-hops.md) and
/// answers the caller's own failure.
///
/// Only [`AssetClient::get_asset`]'s client follows them today: the landmark
/// door builds it (`GridLandmarkAssetSource::new`). A client built with
/// `Policy::none` never produces the error the readout is on, so the readout
/// cannot fire where redirects are off.
pub const ASSET_REDIRECTS: usize = 10;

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
            .map_err(|error| {
                // A chain past [`ASSET_REDIRECTS`] is the one transport failure
                // that is a bound being hit rather than a service being
                // unreachable, so it leaves a readout; every other failure is
                // the connector's null and the caller's own answer. The same
                // reading `profiles.rs` gives its own ceiling.
                if error.is_redirect() {
                    ferroan_diag::refuse(
                        ASSET_REDIRECT_HOPS,
                        Kind::Hard,
                        ASSET_REDIRECTS as u64,
                        (ASSET_REDIRECTS + 1) as u64,
                        "asset",
                    );
                }
                AssetFailure
            })?;
        if !response.status().is_success() {
            // Not a success is the service's null, and the null is what the
            // pin's handler tests. A residual 3xx lands here too: a redirect
            // this client will not follow — one with no `Location`, or one
            // naming a scheme `reqwest` refuses — reaches the caller the way
            // the pin's `EnsureSuccessStatusCode` throws into the connector's
            // catch, and both answer null. With [`ASSET_REDIRECTS`] followed,
            // the 3xx an asset server sends to hand a request to another
            // service (`AssetServerGetHandler.cs` 158) is not among them.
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
///
/// The grammar is `crate::xmlrpc::try_parse_uuid`, which is OpenMetaverse
/// `UUID.TryParse` measured over the nineteen spellings in
/// `fixtures/xmlrpc/literals.json`: spaces on either side, the 32-hex simple
/// form or the dashed one, and nothing else — no braces, no `urn:` prefix, no
/// newline or tab padding. `AssetMetadata.ID`'s setter calls that overload
/// (`AssetBase.cs` 323), so the text the document yielded goes to it
/// untrimmed; 362's `IsNullOrEmpty` test likewise sees what the document held.
fn stored_id(bytes: &[u8]) -> Option<Uuid> {
    serializer_string(bytes)
        .and_then(|text| crate::xmlrpc::try_parse_uuid(&text))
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

/// What the serializer answered, which is three things and not two.
#[derive(Debug, PartialEq, Eq)]
enum Reply {
    /// The element's text, untrimmed, and empty for `<string/>`.
    Text(String),
    /// An element the serializer marks nil. The reference answers null from it
    /// however much text it carries. The pin says as much of the same serializer
    /// over the same shape on its request side: `AssetServerPostHandler.cs` 86
    /// carries the comment "A well-formed document such as
    /// `<AssetBase xsi:nil="true"/>` deserializes to null", and 87 tests the
    /// result for null and answers 400 rather than reading it as an error.
    Nil,
    /// A body `XmlSerializer(typeof(string))` throws on, which 353-360's `catch`
    /// turns into the same `null` an empty reply gives.
    Unreadable,
}

impl Reply {
    /// The text, and `None` for the two answers that are not one.
    fn text(self) -> Option<String> {
        match self {
            Reply::Text(text) => Some(text),
            Reply::Nil | Reply::Unreadable => None,
        }
    }
}

/// The three ways a body is written in, as far as Ferroan reads one.
///
/// `WebUtil.cs` 1712 hands the response stream to
/// `XmlSerializer(typeof(string)).Deserialize`, and .NET's reader picks the
/// encoding before it looks at an element: a byte-order mark decides, and where
/// there is none the declaration's `encoding` name decides — the measured rows
/// put each mismatch's error immediately after the declaration — and where
/// there is neither the first four bytes decide by where their nulls sit. An
/// incompatible name and bytes are an error, so the declaration is checked
/// against the encoding the bytes were read as and not only against itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DocumentEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

/// The namespace `xsi:nil` is qualified by. The pin's writer does not spell the
/// prefix: `ServerUtils.SerializeResult` over `XmlSerializer(typeof(string))`
/// emits `<string d1p1:nil="true"
/// xmlns:d1p1="http://www.w3.org/2001/XMLSchema-instance" />` with a generated
/// prefix and the declaration after the attribute, so the resolution keys on
/// this URI and not on `xsi`.
const XSI_NAMESPACE: &str = "http://www.w3.org/2001/XMLSchema-instance";

/// What a document's XML declaration said about its encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Declared<'a> {
    /// No declaration, or one carrying no `encoding` attribute: the mark or the
    /// sniff decided and there is nothing to contradict.
    Absent,
    /// A name .NET resolves. Which encodings Ferroan can then read is
    /// [`Declared::compatible_with`]'s answer and not this one's.
    Name(&'a str),
}

impl Declared<'_> {
    /// Whether a declaration naming this is compatible with bytes read as
    /// `read_as`. The names are trimmed, lowercased and stripped of the hyphens
    /// and spaces .NET's own lookup ignores, so `UTF-8`, `Utf8` and `utf-8` are
    /// one name and not three.
    ///
    /// The five names .NET resolves and Ferroan does not — `utf-32`,
    /// `us-ascii`, `ascii`, `iso-8859-1` and `latin1` — answer false here, and
    /// [`byte_order_mark`] refuses a UTF-32 mark. The reference reads all
    /// five; refusing them is 362's empty answer and leaves the asset on the
    /// drawn id, which is the direction the rest of this decoder takes. Each of
    /// the four single-byte names is witnessed in
    /// `fixtures/asset/store-replies.json` over an ASCII-only body, which is
    /// valid UTF-8, so those rows are about the name and not about a byte this
    /// decoder cannot read. It costs nothing against the pin's own writer,
    /// because `ServerUtils.SerializeResult` writes `Util.UTF8` and no other
    /// encoding, and a UTF-32 or Latin-1 store reply can only come from a server
    /// that is not this one.
    fn compatible_with(self, read_as: DocumentEncoding) -> bool {
        match self {
            Declared::Absent => true,
            Declared::Name(name) => {
                let name = normalize_encoding_name(name);
                match name.as_str() {
                    "utf8" => read_as == DocumentEncoding::Utf8,
                    // `unicode` is .NET's own name for UTF-16LE and
                    // `unicodefffe` for UTF-16BE, which the two measured rows
                    // over the opposite order pin down.
                    "utf16le" | "unicode" => read_as == DocumentEncoding::Utf16Le,
                    "utf16be" | "unicodefffe" => read_as == DocumentEncoding::Utf16Be,
                    // `utf-16` names UTF-16 and leaves the order to the mark or
                    // the sniff, which is what the reference does with it.
                    "utf16" => matches!(
                        read_as,
                        DocumentEncoding::Utf16Le | DocumentEncoding::Utf16Be
                    ),
                    _ => false,
                }
            }
        }
    }
}

/// The name as .NET's `Encoding.GetEncoding` resolves it: trimmed, lowercased,
/// and without the hyphens and spaces its own lookup ignores.
fn normalize_encoding_name(name: &str) -> String {
    name.trim()
        .chars()
        .filter(|character| !character.is_whitespace() && *character != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

/// The text of the serializer's string document, or `None` when the reference
/// answers null from it or throws on it.
///
/// The pinned reader is `XmlSerializer(typeof(string)).Deserialize(Stream)`:
/// `WebUtil.cs` 1674 builds it over `typeof(TResponse)` and 1712 calls
/// `Deserialize`, and `AssetServicesConnector.cs` 355 asks for a `string`, so
/// the reply to a store is a serialized `string` and nothing else. Its accepted
/// set was measured against .NET 10.0.15 and is recorded in
/// `fixtures/asset/store-replies.json` and with the finding in
/// `docs/found/Q911.md`; this is that set and not a guess at it.
///
/// * A byte-order mark, the XML declaration, whitespace, comments and
///   processing instructions may precede the document element.
/// * The body is read in the encoding its own mark or declaration names, and a
///   declaration that contradicts the encoding the bytes were read as throws in
///   the reference and is thrown on here. UTF-16 in either order is read; the
///   five names Ferroan cannot decode are refused, and the divergence is
///   recorded below.
/// * The element must be named `string` and carry **no default namespace**.
///   `<string xmlns="http://schemas.microsoft.com/2003/10/Serialization/">`
///   throws in the reference, as does any other name, `<STRING>`, `<html>`, a
///   document with two roots and a `<!DOCTYPE>`.
/// * Attributes are allowed and so is a prefixed namespace declaration
///   (`xmlns:p="urn:p" p:x="1"`); `xmlns=""` is the only default namespace
///   read, and every attribute must carry a quoted value.
/// * An attribute whose local name is `nil` and whose prefix resolves to
///   [`XSI_NAMESPACE`] answers null when its value is `true` or `1` and the
///   content when it is `false` or `0`, each trimmed of XML whitespace, and
///   throws on any other value. The prefix may be declared after the attribute,
///   as the pin's writer declares it. An unprefixed `nil` in no namespace is
///   ignored, as the reference ignores it.
/// * `<string/>` and `<string></string>` both yield the empty text, and the
///   text is **not** trimmed.
/// * The content is character data: text, CDATA sections, the five predefined
///   entities and numeric character references. A comment or a child element
///   inside it throws, which is how `<AssetBase><string>id</string></AssetBase>`
///   and `<string>pre<string>id</string>post</string>` throw too. A **nil**
///   element's content is the exception: the reference discards it and still
///   has to find the end tag, so a child element or a comment inside one is
///   passed over rather than thrown on.
/// * After the end tag only whitespace, comments and processing instructions
///   may follow.
///
/// Three shapes the reference does read this refuses, because descending into
/// an element nobody asked about is not a contract and the pin's own handler
/// writes none of them: `<string><a>id</a></string>`,
/// `<string><string>id</string><string>zz</string></string>` and
/// `<string x="1"><string>id</string></string>`. Each answers `None`, which
/// leaves the asset on the id that was sent and the caller logs the refusal.
///
/// Two more divergences, both refusals where the reference reads. The five
/// encoding names above are one, and the other is a `nil` attribute qualified
/// by a namespace that is not [`XSI_NAMESPACE`]: an unprefixed `nil` and a
/// `xmlns:xsi="urn:wrong"` pair are content in the reference, and a document
/// carrying two `nil` attributes in two namespaces is answered from the xsi one.
/// Ferroan reads the first `nil` attribute it finds and refuses when its prefix
/// does not resolve to [`XSI_NAMESPACE`], which on a document carrying two is
/// the order that decides. Every one of those shapes answers `None` here, so
/// none of them can move an item onto an id the pin would not have.
///
/// One further divergence, on the zero: 362 compares the reply against
/// `UUID.ZeroString` as a **string**, so a zero written in the simple or the
/// space-padded form is assigned by the pin and reaches `FullID` as nil, while
/// [`stored_id`]'s `is_nil` filter refuses it and keeps the drawn id. The
/// stricter reading is kept because a nil asset is one no inventory can name.
///
/// # Bounds
///
/// `read_limited` already bounds the body at `MAX_ASSET_BODY` under
/// `ASSET_REMOTE_BODY`, and every length this adds is a constant factor of that
/// one. The UTF-16 code units are one `u16` per two body bytes, so that
/// intermediate is at most `MAX_ASSET_BODY` bytes; the text it yields is at most
/// three UTF-8 bytes per code unit — a BMP code point outside ASCII, an astral
/// one being a surrogate pair and two bytes per unit — so at most three halves
/// of the cap, and the two together five halves of it. With the body
/// `read_limited` still holds, the peak is seven halves: 56 MiB over a 16 MiB
/// body. Nothing else grows with the body. The declaration and the attributes
/// are read with a forward cursor keeping two `&str` slices;
/// [`decode_entities`] caps a reference body at sixteen characters and so
/// replaces four or more of them — `&lt;` is the shortest that succeeds — with a
/// single `char`, never the reverse; the
/// content walk pushes substrings of the text and CDATA sections of it; and
/// nothing recurses. The walk adds no bound of its own and no limit id.
fn serializer_string(bytes: &[u8]) -> Option<String> {
    serializer_reply(bytes).text()
}

/// [`serializer_string`], keeping the null answer apart from the thrown one.
fn serializer_reply(bytes: &[u8]) -> Reply {
    let Some((text, read_as)) = document_text(bytes) else {
        return Reply::Unreadable;
    };
    // Whitespace, comments and processing instructions before the document
    // element, and the encoding name any XML declaration among them carries.
    let Some((at, declared)) = skip_leading(&text, 0) else {
        return Reply::Unreadable;
    };
    if !declared.compatible_with(read_as) {
        return Reply::Unreadable;
    }

    parse(&text, at).unwrap_or(Reply::Unreadable)
}

/// The document element and whatever follows it, or `None` for each throw the
/// reference makes: a name that is not `string`, an attribute without a quoted
/// value, a default namespace that is not the empty one, content that is not
/// character data, and anything but whitespace, comments and processing
/// instructions after the end tag.
fn parse(text: &str, at: usize) -> Option<Reply> {
    // The document element, named `string` and in no namespace.
    if !text[at..].starts_with('<') {
        return None;
    }
    let name_end = end_of_name(text, at + 1)?;
    if &text[at + 1..name_end] != "string" {
        return None;
    }
    // The first attribute named `nil` and the first prefix bound to the
    // serializer's namespace, each as a slice of the text and nothing else. A
    // body at the cap carries millions of attributes and this keeps two.
    let mut nil_attribute: Option<(&str, &str)> = None;
    let mut xsi_prefix: Option<&str> = None;
    let mut cursor = name_end;
    let content_start;
    let mut self_closed = false;
    loop {
        cursor = skip_space(text, cursor);
        match *text.as_bytes().get(cursor)? {
            b'>' => {
                content_start = cursor + 1;
                break;
            }
            b'/' => {
                if *text.as_bytes().get(cursor + 1)? != b'>' {
                    return None;
                }
                self_closed = true;
                content_start = cursor + 2;
                break;
            }
            _ => {
                let name_start = cursor;
                let name_end = end_of_name(text, name_start)?;
                let name = &text[name_start..name_end];
                cursor = skip_space(text, name_end);
                if *text.as_bytes().get(cursor)? != b'=' {
                    return None;
                }
                cursor = skip_space(text, cursor + 1);
                let quote = *text.as_bytes().get(cursor)?;
                if !matches!(quote, b'"' | b'\'') {
                    return None;
                }
                let value = &text[cursor + 1..];
                let stop = value.as_bytes().iter().position(|byte| *byte == quote)?;
                let value = &value[..stop];
                // A default namespace is read only when it is the empty one.
                if name == "xmlns" && !value.is_empty() {
                    return None;
                }
                // A prefix is what stands before the first colon, and a name
                // carrying none is in no namespace — which is why the
                // unprefixed `nil` the reference ignores is not the serializer's.
                if let Some((prefix, local)) = split_prefix(name) {
                    if local == "nil" && nil_attribute.is_none() {
                        nil_attribute = Some((prefix, value));
                    }
                    // `xmlns:P="…"` binds P, and the reference resolves `P:nil`
                    // through it wherever in the start tag the declaration sits:
                    // the pin's writer puts it after the attribute it qualifies.
                    if prefix == "xmlns"
                        && local != "nil"
                        && xsi_prefix.is_none()
                        && value == XSI_NAMESPACE
                    {
                        xsi_prefix = Some(local);
                    }
                }
                cursor = cursor + stop + 2;
            }
        }
    }

    // Whether the element is nil, which the reference answers null from and 362
    // then reads as `string.IsNullOrEmpty(newID)`.
    let nil = match nil_attribute {
        None => false,
        Some((prefix, value)) => {
            if xsi_prefix != Some(prefix) {
                // A `nil` qualified by anything but the serializer's namespace,
                // which includes an undeclared prefix. The reference ignores an
                // unprefixed one and reads a `urn:wrong` one as content, and on
                // a document carrying two `nil` attributes it answers from the
                // xsi one whatever order they stand in; Ferroan reads the first
                // and refuses, which is `None` on every one of those shapes.
                return None;
            }
            match value.trim_matches(is_xml_space) {
                "true" | "1" => true,
                "false" | "0" => false,
                // The reference throws on an empty value, on `yes` and on `TRUE`,
                // and trims XML whitespace off each before comparing.
                _ => return None,
            }
        }
    };

    let mut content = String::new();
    let mut at = content_start;
    if !self_closed {
        if nil {
            at = end_of_nil_content(text, at)?;
        } else {
            loop {
                let mark = at + text[at..].find('<')?;
                content.push_str(&decode_entities(&text[at..mark])?);
                at = mark;
                if let Some(section) = text[at..].strip_prefix("<![CDATA[") {
                    let stop = section.find("]]>")?;
                    content.push_str(&section[..stop]);
                    at = at + 9 + stop + 3;
                    continue;
                }
                // Anything else that is not the end tag: a comment, a child element or
                // a truncation, all of which the reference throws on.
                break;
            }
        }
        // The end tag, named `string`, with optional whitespace before its `>`: the
        // reference reads `<string >id</string >` as readily as `<string>id</string>`.
        if !text[at..].starts_with("</") {
            return None;
        }
        let name_end = end_of_name(text, at + 2)?;
        if &text[at + 2..name_end] != "string" {
            return None;
        }
        at = skip_space(text, name_end);
        if text.as_bytes().get(at) != Some(&b'>') {
            return None;
        }
        at += 1;
    }

    loop {
        at = skip_space(text, at);
        if text[at..].starts_with("<!--") {
            at = after_comment(text, at)?;
        } else if text[at..].starts_with("<?") {
            at = after_instruction(text, at)?;
        } else if at == text.len() {
            return Some(if nil {
                Reply::Nil
            } else {
                Reply::Text(content)
            });
        } else {
            return None;
        }
    }
}

/// A qualified name's prefix and local name, and `None` for a name carrying no
/// colon, which is a name in no namespace.
fn split_prefix(name: &str) -> Option<(&str, &str)> {
    let colon = name.find(':')?;
    Some((&name[..colon], &name[colon + 1..]))
}

/// The four characters XML calls whitespace, and all the reference trims a
/// `nil` attribute's value of.
fn is_xml_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\r' | '\n')
}

/// Where a nil element's end tag starts.
///
/// The reference discards the content of an element it answers null from and
/// still has to find the end tag: `<string xsi:nil="true"><a>x</a></string>` and
/// `<string xsi:nil="true"><!-- c -->id</string>` both answer null, while
/// `<string xsi:nil="true">id</stri` throws at the end of the document. So a
/// child element, a comment or a CDATA section inside one is passed over rather
/// than looked into, and the walk is forward with no state and costs the body
/// once.
fn end_of_nil_content(text: &str, from: usize) -> Option<usize> {
    let mut at = from;
    loop {
        let mark = at + text[at..].find('<')?;
        if text[mark..].starts_with("<![CDATA[") {
            let section = &text[mark + 9..];
            at = mark + 9 + section.find("]]>")? + 3;
        } else if text[mark..].starts_with("<!--") {
            at = after_comment(text, mark)?;
        } else if text[mark..].starts_with("</string") {
            return Some(mark);
        } else {
            // A child element or a processing instruction, neither of which is
            // entered: the next `<` is the one that follows it.
            at = mark + 1;
        }
    }
}

/// The body read as the text the document is written in, and the encoding that
/// read used. `None` when no encoding can be picked or the bytes are not
/// representable in the one picked, which is the reference's throw and not a
/// document.
fn document_text(bytes: &[u8]) -> Option<(String, DocumentEncoding)> {
    let (read_as, mark) = byte_order_mark(bytes)?;
    let body = &bytes[mark..];
    let text = match read_as {
        DocumentEncoding::Utf8 => std::str::from_utf8(body).ok()?.to_owned(),
        DocumentEncoding::Utf16Le => decode_utf16(body, true)?,
        DocumentEncoding::Utf16Be => decode_utf16(body, false)?,
    };
    Some((text, read_as))
}

/// The encoding the body's first bytes name, and how many of them the mark takes.
/// `None` for a UTF-32 mark, which is the one mark whose encoding Ferroan does
/// not read.
///
/// `FF FE 00 00` and `00 00 FE FF` are the UTF-32 marks and both begin with a
/// UTF-16 one, so they are tried first. The reference reads all three; refusing
/// a UTF-32 body is 362's empty answer and leaves the asset on the drawn id.
fn byte_order_mark(bytes: &[u8]) -> Option<(DocumentEncoding, usize)> {
    if bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) || bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF])
    {
        return None;
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        Some((DocumentEncoding::Utf8, 3))
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        Some((DocumentEncoding::Utf16Le, 2))
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        Some((DocumentEncoding::Utf16Be, 2))
    } else {
        Some((sniff(bytes), 0))
    }
}

/// The encoding a body with no mark is written in, from its first four bytes: a
/// little-endian unit puts its null in the second and fourth byte and a
/// big-endian one in the first and third. Both is a body of nulls and neither is
/// UTF-8, which carries no null at all — so UTF-8 is what the reference falls
/// back to and what lets a document that is neither refuse on its structure
/// rather than here.
fn sniff(bytes: &[u8]) -> DocumentEncoding {
    let little = bytes.get(1) == Some(&0) && bytes.get(3) == Some(&0);
    let big = bytes.first() == Some(&0) && bytes.get(2) == Some(&0);
    if little && !big {
        DocumentEncoding::Utf16Le
    } else if big && !little {
        DocumentEncoding::Utf16Be
    } else {
        DocumentEncoding::Utf8
    }
}

/// UTF-16 in one order or the other, and `None` for an odd number of bytes or a
/// lone surrogate, either of which the reference throws on. One `u16` per two
/// body bytes, so the intermediate is the body's own length and no more.
fn decode_utf16(bytes: &[u8], little: bool) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        units.push(if little {
            u16::from_le_bytes([pair[0], pair[1]])
        } else {
            u16::from_be_bytes([pair[0], pair[1]])
        });
    }
    String::from_utf16(&units).ok()
}

/// The document `AssetServerPostHandler.cs` 108-112 writes for the string
/// `AssetService.Store` answered: `ServerUtils.SerializeResult` over
/// `XmlSerializer(typeof(string))`, whose element [`serializer_string`] reads.
/// The recorded bytes are `fixtures/asset/scalar/string-id.xml`, which carries
/// the byte-order mark `Util.UTF8` writes and this leaves out. Every mock asset
/// service in the crate answers with it, so no mock can hand the reader a shape
/// the pinned serializer throws on.
#[cfg(test)]
pub(crate) fn serializer_document(text: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<string>{text}</string>")
}

/// Whitespace, comments and processing instructions before the document
/// element, the encoding name any XML declaration among them carries, and
/// `None` when anything else is there.
///
/// A declaration is read here rather than after the fact because the body cannot
/// be decoded until its encoding is known and the encoding is what the
/// declaration names. A second one refuses, as does one that is not pseudo
/// attributes: `<?xml junk?>` is a document the reference throws on, and reading
/// it would answer an id the pin never would.
fn skip_leading(text: &str, mut at: usize) -> Option<(usize, Declared<'_>)> {
    let mut declared = Declared::Absent;
    loop {
        at = skip_space(text, at);
        if text[at..].starts_with("<!--") {
            at = after_comment(text, at)?;
        } else if text[at..].starts_with("<?") {
            let close = text[at + 2..].find("?>")?;
            let body = &text[at + 2..at + 2 + close];
            if let Some(rest) = body.strip_prefix("xml") {
                if declared != Declared::Absent {
                    return None;
                }
                declared = declaration_encoding(rest)?;
            }
            at = at + 2 + close + 2;
        } else {
            return Some((at, declared));
        }
    }
}

/// The `encoding` attribute of an XML declaration, whose body is what stands
/// between `<?xml` and `?>`. Whitespace is allowed around each `=`, which the
/// reference allows: `<?xml version = "1.0" encoding = "utf-16" ?>` is read
/// there and its name contradicts its bytes.
fn declaration_encoding(body: &str) -> Option<Declared<'_>> {
    let mut at = skip_space(body, 0);
    loop {
        let name_end = end_of_name(body, at)?;
        let name = &body[at..name_end];
        at = skip_space(body, name_end);
        if *body.as_bytes().get(at)? != b'=' {
            return None;
        }
        at = skip_space(body, at + 1);
        let quote = *body.as_bytes().get(at)?;
        if !matches!(quote, b'"' | b'\'') {
            return None;
        }
        let value = &body[at + 1..];
        let stop = value.as_bytes().iter().position(|byte| *byte == quote)?;
        if name == "encoding" {
            return Some(Declared::Name(&value[..stop]));
        }
        at = skip_space(body, at + stop + 2);
        if at >= body.len() {
            return Some(Declared::Absent);
        }
        at = skip_space(body, at);
    }
}

fn skip_space(text: &str, mut at: usize) -> usize {
    while matches!(
        text.as_bytes().get(at),
        Some(b' ') | Some(b'\t') | Some(b'\r') | Some(b'\n')
    ) {
        at += 1;
    }
    at
}

/// An XML name: it ends at the first character that cannot be in one, and an
/// empty one is not a name.
fn end_of_name(text: &str, at: usize) -> Option<usize> {
    let mut cursor = at;
    while let Some(byte) = text.as_bytes().get(cursor) {
        if matches!(
            byte,
            b' ' | b'\t' | b'\r' | b'\n' | b'=' | b'>' | b'/' | b'<'
        ) {
            break;
        }
        cursor += 1;
    }
    (cursor > at).then_some(cursor)
}

fn after_comment(text: &str, at: usize) -> Option<usize> {
    let close = text[at..].find("-->")?;
    Some(at + close + 3)
}

fn after_instruction(text: &str, at: usize) -> Option<usize> {
    let close = text[at..].find("?>")?;
    Some(at + close + 2)
}

/// The five predefined entities and the numeric character references, in one
/// pass over the text between two markup runs. A reference body is capped at
/// sixteen characters exactly as `ferroan_services`'s own XML reader caps it —
/// a syntax limit and not a size one, so it adds no bound of its own. That
/// reader is crate-private, as `ferroan_services::dotnet` is, so this keeps its
/// own copy rather than widening another crate's API.
fn decode_entities(raw: &str) -> Option<String> {
    if !raw.contains('&') {
        return Some(raw.to_owned());
    }
    let mut decoded = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(position) = rest.find('&') {
        decoded.push_str(&rest[..position]);
        rest = &rest[position + 1..];
        let stop = rest.find(';')?;
        let body = &rest[..stop];
        if body.len() > 16 {
            return None;
        }
        decoded.push(reference(body)?);
        rest = &rest[stop + 1..];
    }
    decoded.push_str(rest);
    Some(decoded)
}

fn reference(body: &str) -> Option<char> {
    if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
        return char::from_u32(u32::from_str_radix(hex, 16).ok()?);
    }
    if let Some(decimal) = body.strip_prefix('#') {
        return char::from_u32(decimal.parse::<u32>().ok()?);
    }
    match body {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

/// What `Encoding.Unicode.GetBytes` writes for `text`: UTF-16LE, one code unit
/// per character, and **no** byte-order mark, because `GetBytes` writes no
/// preamble and only `Encoding.GetPreamble` does. Both the rig answer that
/// serves it in the landmark tests and this file's recorded probe body go
/// through here, and `utf16le_writes_the_bytes_the_probe_measured` pins it
/// against those bytes.
#[cfg(test)]
pub(crate) fn utf16le(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len().saturating_mul(2));
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

/// The document text of the review's first probe: a declaration naming
/// `utf-16`, a newline, and a `<string>` element carrying `id`, written
/// UTF-16LE with no byte-order mark. The pin's writer emits a mark of its own,
/// so this is the shape a hand-built reply takes and not `ServerUtils.cs` 164's;
/// [`utf16le`] writes its bytes. Both the rig answer that serves it in the
/// landmark tests and this file's measurement of the probe body read it from
/// here, so the shape exists once and a drift between the two fails.
#[cfg(test)]
pub(crate) fn probe_utf16_document(id: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"utf-16\"?>\n<string>{id}</string>")
}

/// The document text of the review's second probe: a UTF-8 `<string>` marked
/// `xsi:nil="true"` and carrying a valid `id`. The prefix has to resolve through
/// an `xmlns:` in the same start tag — the pin's writer may put that declaration
/// after the attribute — which is why [`XSI_NAMESPACE`] is written out here and
/// not repeated at each call site.
#[cfg(test)]
pub(crate) fn probe_nil_document(id: &str) -> String {
    format!("<string xmlns:xsi=\"{XSI_NAMESPACE}\" xsi:nil=\"true\">{id}</string>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use std::sync::{Arc, Mutex};

    /// The id `fixtures/asset/scalar/string-id.xml` records.
    const RECORDED_ID: &str = "00112233-4455-6677-8899-aabbccddeeff";

    /// The first probe body of the review at
    /// `codex-review-auto-20261230-2211.md`, byte for byte: `<?xml
    /// version="1.0" encoding="utf-16"?>`, a newline, `<string>`, [`RECORDED_ID`]
    /// and `</string>`, encoded UTF-16LE with no byte-order mark. 186 bytes,
    /// which is the count the review names, and the reference's reader returned
    /// the id from them. Recorded in `fixtures/asset/store-replies.json` as
    /// `utf16le-declaration-no-mark`.
    const PROBE_UTF16LE: &str = concat!(
        "3C003F0078006D006C002000760065007200730069006F006E003D00220031",
        "002E0030002200200065006E0063006F00640069006E0067003D0022007500",
        "740066002D003100360022003F003E000A003C0073007400720069006E0067",
        "003E00300030003100310032003200330033002D0034003400350035002D00",
        "36003600370037002D0038003800390039002D006100610062006200630063",
        "006400640065006500660066003C002F0073007400720069006E0067003E00",
    );

    /// The second probe body of the same review: a UTF-8 `<string>` marked
    /// `xsi:nil="true"` and carrying [`RECORDED_ID`], which the reference
    /// answers null from. 122 bytes, recorded as `nil-declared-true`.
    const PROBE_NIL: &str = concat!(
        "3C737472696E6720786D6C6E733A7873693D22687474703A2F2F7777772E77",
        "332E6F72672F323030312F584D4C536368656D612D696E7374616E63652220",
        "7873693A6E696C3D2274727565223E30303131323233332D343435352D3636",
        "37372D383839392D6161626263636464656566663C2F737472696E673E",
    );

    /// The rig's encoder writes the bytes the probe measured, so the landmark
    /// test that serves a UTF-16 reply serves that shape and not one of its own.
    #[test]
    fn utf16le_writes_the_bytes_the_probe_measured() {
        let document = super::probe_utf16_document(RECORDED_ID);
        assert_eq!(super::utf16le(&document), unhex(PROBE_UTF16LE));
    }

    /// The same for the nil builder: the rig that serves it and this file's
    /// measurement of the second probe body read the one builder, so the shape
    /// cannot drift between the two.
    #[test]
    fn the_nil_builder_writes_the_bytes_the_probe_measured() {
        assert_eq!(
            super::probe_nil_document(RECORDED_ID).as_bytes(),
            unhex(PROBE_NIL).as_slice()
        );
    }

    /// The uppercase-hex decoding of the two recorded bodies above. A test
    /// helper over two constants this file carries, and nothing reads it from
    /// outside.
    fn unhex(text: &str) -> Vec<u8> {
        // `Convert.ToHexString`, which is what the probe recorded the bodies as.
        fn nibble(byte: u8) -> u8 {
            match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                b'A'..=b'F' => byte - b'A' + 10,
                _ => panic!("not a hex digit"),
            }
        }
        let bytes = text.as_bytes();
        assert!(bytes.len().is_multiple_of(2), "an odd number of hex digits");
        (0..bytes.len() / 2)
            .map(|index| nibble(bytes[2 * index]) << 4 | nibble(bytes[2 * index + 1]))
            .collect()
    }

    /// The reply `AssetServerPostHandler.cs` 110 wrote for [`RECORDED_ID`],
    /// recorded by the asset oracle at Pin10 `7dbaf74dd6`: a byte-order mark,
    /// the declaration, a newline, `<string>`, the id and no namespace.
    const RECORDED_REPLY: &[u8] = include_bytes!("../../../fixtures/asset/scalar/string-id.xml");

    /// One `<string>` document in the shape the pin's handler writes, which is
    /// the recorded reply's shape less its byte-order mark.
    fn reply(text: &str) -> Vec<u8> {
        serializer_document(text).into_bytes()
    }

    /// The success case, taken from the bytes the reference wrote and not from
    /// a shape this crate hand-wrote.
    #[test]
    fn the_recorded_reply_yields_the_id_it_records() {
        assert_eq!(
            serializer_string(RECORDED_REPLY).as_deref(),
            Some(RECORDED_ID),
            "the pin's own recorded reply decodes to the id it records"
        );
        assert_eq!(
            stored_id(RECORDED_REPLY),
            Uuid::parse_str(RECORDED_ID).ok(),
            "and the id it records is the id the store answers"
        );
        let without_mark = std::str::from_utf8(RECORDED_REPLY)
            .ok()
            .and_then(|document| document.strip_prefix('\u{feff}'));
        assert_eq!(
            without_mark,
            Some(serializer_document(RECORDED_ID).as_str()),
            "the shape every mock answers with is the recorded reply's minus its byte-order mark"
        );
    }

    /// The bodies `XmlSerializer(typeof(string))` reads on .NET 10.0.15, with
    /// the text each yields. Recorded with the finding in `docs/found/Q911.md`.
    #[test]
    fn a_document_the_reference_reads_is_read_the_same_way() {
        let id = RECORDED_ID;
        let accepted: Vec<(Vec<u8>, String)> = vec![
            // The root the pin's handler writes, with and without a mark.
            (format!("<string>{id}</string>").into_bytes(), id.to_owned()),
            (reply(id), id.to_owned()),
            (
                format!("\u{feff}{}", serializer_document(id)).into_bytes(),
                id.to_owned(),
            ),
            // A declaration, whitespace, a comment and an instruction before it.
            (
                format!("  \n<!-- c --><?pi x?>\r\n<string>{id}</string>\r\n").into_bytes(),
                id.to_owned(),
            ),
            // An empty default namespace, a prefixed declaration and attributes.
            (
                format!("<string xmlns=\"\">{id}</string>").into_bytes(),
                id.to_owned(),
            ),
            (
                format!("<string xmlns:p=\"urn:p\" p:x=\"1\">{id}</string>").into_bytes(),
                id.to_owned(),
            ),
            (
                format!("<string x=\"1\" >{id}</string >").into_bytes(),
                id.to_owned(),
            ),
            // CDATA, and character data mixed with it.
            (
                format!("<string><![CDATA[{id}]]></string>").into_bytes(),
                id.to_owned(),
            ),
            (
                format!("<string><![CDATA[a]]>{id}<![CDATA[c]]></string>").into_bytes(),
                format!("a{id}c"),
            ),
            // Entities, numeric and named.
            (
                b"<string>&#48;0112233-4455-6677-8899-aabbccddeeff</string>".to_vec(),
                id.to_owned(),
            ),
            (
                b"<string>&#x30;0112233-4455-6677-8899-aabbccddeeff</string>".to_vec(),
                id.to_owned(),
            ),
            (b"<string>a&amp;b</string>".to_vec(), "a&b".to_owned()),
            // The text is not trimmed, and the empty element yields nothing.
            (
                format!("<string>  {id}  </string>").into_bytes(),
                format!("  {id}  "),
            ),
            (b"<string>   </string>".to_vec(), "   ".to_owned()),
            (b"<string></string>".to_vec(), String::new()),
            (b"<string/>".to_vec(), String::new()),
            // The simple 32-hex form the pinned `UUID.TryParse` also reads.
            (
                b"<string>00112233445566778899aabbccddeeff</string>".to_vec(),
                "00112233445566778899aabbccddeeff".to_owned(),
            ),
        ];
        for (body, text) in accepted {
            assert_eq!(
                serializer_string(&body).as_deref(),
                Some(text.as_str()),
                "{}",
                String::from_utf8_lossy(&body)
            );
        }
    }

    /// The bodies the same serializer throws on, each of which leaves the asset
    /// on the id that was sent. The rows marked as refused on purpose are the
    /// three nested shapes [`serializer_string`] turns down although the
    /// reference reads them, and the divergence is recorded in
    /// `docs/found/Q911.md`.
    #[test]
    fn a_document_the_reference_refuses_is_refused() {
        let id = RECORDED_ID;
        let refused = [
            // The namespaced root Q911 finding 1 names in the landmark rig: the
            // shape every mock in this crate answered with before this fix, and
            // one the reference throws on.
            format!(
                "<string xmlns=\"http://schemas.microsoft.com/2003/10/Serialization/\">{id}</string>"
            ),
            format!("\u{feff}<string xmlns=\"urn:example\">{id}</string>"),
            format!("<AssetBase><string>{id}</string></AssetBase>"),
            format!("<foo><string>a</string><string>{id}</string></foo>"),
            format!("<string>a</string><string>{id}</string>"),
            // Refused on purpose: the reference reads these by descending into
            // an element nobody asked about, and no asset service writes one.
            format!("<string><a>{id}</a></string>"),
            format!("<string><string>{id}</string><string>zz</string></string>"),
            format!("<string x=\"1\"><string>{id}</string></string>"),
            format!("<string>pre<string>{id}</string>post</string>"),
            format!("<string><!-- c -->{id}</string>"),
            format!("<STRING>{id}</string>"),
            "<html></html>".to_owned(),
            format!("<!DOCTYPE string><string>{id}</string>"),
            format!("<string>{id}</string"),
            format!("leading text<string>{id}</string>"),
            format!("<string>{id}</string>trailing"),
            format!("<string>{id}&unknown;</string>"),
            format!("<string>{id}</string></string>"),
        ];
        for body in refused {
            assert_eq!(serializer_string(body.as_bytes()), None, "{body}");
            assert_eq!(stored_id(body.as_bytes()), None, "{body}");
        }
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
        // The pinned `UUID.TryParse` reads the simple form and spaces either
        // side of it, and 323 takes either into `m_fullid`.
        assert_eq!(
            stored_id(&reply(&format!(
                "  {}  ",
                replacement.to_string().replace('-', "")
            ))),
            Some(replacement),
            "the simple form and padding the pinned grammar reads"
        );
        // `AssetService.Store` 177-180's `UUID.Zero`, which 362 reads as an
        // empty answer and returns `string.Empty` for without assigning.
        assert_eq!(stored_id(&reply(&Uuid::nil().to_string())), None);
        // 362's `string.IsNullOrEmpty` half: a document with no text at all.
        assert_eq!(stored_id(&reply("")), None);
        assert_eq!(stored_id(b"<string/>"), None);
        // A body that parses as no UUID reaches 368 and is assigned, but the
        // setter's `TryParse` at 323 fails and takes it into `m_id` alone.
        assert_eq!(stored_id(&reply("not-a-uuid")), None);
        // A braced or `urn:` form, which the pinned grammar refuses and
        // `Uuid::parse_str` would have taken.
        assert_eq!(
            stored_id(&reply(&format!("{{{replacement}}}"))),
            None,
            "braces"
        );
        assert_eq!(
            stored_id(&reply(&format!("urn:uuid:{replacement}"))),
            None,
            "a urn prefix"
        );
        // No `<string>` document at all, which is the shape a handler fault or a
        // proxy's own page answers with.
        assert_eq!(stored_id(b"<html></html>"), None);
        assert_eq!(stored_id(b""), None);
    }

    /// Every mock in the crate answers with [`serializer_document`], so no mock
    /// can hand the reader a shape the pinned serializer throws on.
    #[test]
    fn no_mock_answers_with_a_document_the_reference_refuses() {
        for text in [
            "",
            "   ",
            RECORDED_ID,
            "not-a-uuid",
            &Uuid::nil().to_string(),
        ] {
            let document = serializer_document(text);
            assert!(
                serializer_string(document.as_bytes()).is_some(),
                "the shape itself is read: {document}"
            );
        }
    }

    /// The review's first probe: a replacement UUID serialized as a UTF-16
    /// string document, which the reference serializer returned from the same 186
    /// bytes it served.
    ///
    /// The expectation is the pin's own reader over these bytes, recorded in
    /// `fixtures/asset/store-replies.json` as `utf16le-declaration-no-mark` and
    /// reproduced by `docs/found/Q911.md`: `ACCEPT
    /// 00112233-4455-6677-8899-aabbccddeeff`. `WebUtil.cs` 1674 builds
    /// `XmlSerializer(typeof(string))` and 1712 calls `Deserialize` on the
    /// response stream, so the encoding is the document's own and not UTF-8.
    #[test]
    fn a_utf16_store_reply_yields_the_id_the_reference_reads_from_it() {
        let body = unhex(PROBE_UTF16LE);
        assert_eq!(body.len(), 186, "the byte count the review names");
        assert_eq!(
            stored_id(&body),
            Uuid::parse_str(RECORDED_ID).ok(),
            "the reference returns the id from these bytes, so 372 assigns it"
        );
    }

    /// The review's second probe: a UTF-8 `<string>` marked `xsi:nil="true"` and
    /// containing a UUID, from which the reference returned null.
    ///
    /// Recorded in `fixtures/asset/store-replies.json` as `nil-declared-true`:
    /// `ACCEPT <null>`. The connector reads that null at 362's
    /// `string.IsNullOrEmpty(newID)` and returns `string.Empty` without reaching
    /// 372, so the item keeps the id `CreateAsset` drew.
    #[test]
    fn a_nil_store_reply_answers_nothing_and_assigns_no_id() {
        let body = unhex(PROBE_NIL);
        assert_eq!(body.len(), 122, "the body the reference answers null from");
        assert_eq!(
            stored_id(&body),
            None,
            "a null answer is 362's empty reply, and 372 assigns nothing"
        );
    }

    /// The replacement id the review's first probe serialized.
    const REPLACEMENT_ID: &str = "00000000-0000-0000-0000-000009110dea";

    /// Every store reply the asset oracle recorded at Pin10 `7dbaf74dd6`, each
    /// with the answer the pin's own reader returned from it. The fixture is
    /// written by `tools/asset-oracle` through `cargo xtask asset generate`: a
    /// body is written the way a service writes it and read back through
    /// `XmlSerializer(typeof(string)).Deserialize` at `WebUtil.cs` 1674 and 1712,
    /// which is the deserializer `AssetServicesConnector.cs` 355's
    /// `MakeRequest<AssetBase, string>` runs over the response stream. Every
    /// expectation in the test below is therefore the reference's answer to a
    /// recorded body, and none of them is this crate's reading of one.
    const STORE_REPLIES: &str = include_str!("../../../fixtures/asset/store-replies.json");

    /// The recorded cases this decoder refuses although the reference reads them,
    /// each with the reason `docs/found/Q911.md` gives. Every other recorded case
    /// has to agree with the pin exactly, and a name listed here that the fixture
    /// no longer carries fails the test, so the list cannot go stale in either
    /// direction: a new case the reference reads and this decoder refuses fails
    /// until it is named here with a reason, and a reason that stops being a
    /// divergence fails here.
    const REFUSED_ON_PURPOSE: &[(&str, &str)] = &[
        (
            "utf32-mark",
            "the reference resolves UTF-32 from the byte-order mark and this decoder refuses both UTF-32 marks",
        ),
        (
            "utf32-declaration-no-mark",
            "the reference resolves UTF-32 from the declared name and this decoder does not know it",
        ),
        // The four single-byte names over an ASCII-only body. That the body is
        // valid UTF-8 is the point: the reference reads it in the name it declares
        // and this decoder refuses it, so each row witnesses the name rule and not
        // a byte this decoder cannot read.
        (
            "us-ascii-declaration",
            "the reference resolves `us-ascii` from the declaration and this decoder does not know the name",
        ),
        (
            "ascii-declaration",
            "the reference resolves `ascii` from the declaration and this decoder does not know the name",
        ),
        (
            "iso-8859-1-declaration",
            "the reference resolves `iso-8859-1` from the declaration and this decoder does not know the name",
        ),
        (
            "latin1-declaration",
            "the reference resolves `latin1` from the declaration and this decoder does not know the name",
        ),
        // The same two names over a high byte, which is the shape a real reply
        // takes. The two rows diverge for different reasons and each says which,
        // because the fixture's own bytes do: `iso-8859-1` keeps the 0xE9, so its
        // body is 99 bytes, the lone 0xE9 is not UTF-8, and the decoder refuses it
        // as a byte before it reaches the name; `us-ascii` replaces the 0xE9 with
        // `?`, so its body is 97 bytes, holds no byte above 127, is valid ASCII and
        // is refused on the name alone — the rule the four ASCII-only rows above
        // witness. Reading a lone 0xE9 into both rows is what the earlier draft of
        // this list did, and the fixture contradicts it.
        (
            "iso-8859-1-high-byte",
            "the reference resolves `iso-8859-1` from the declaration and reads the high byte; this decoder's UTF-8 reading refuses the lone 0xE9 before it reaches the name, which it does not know either",
        ),
        (
            "us-ascii-high-byte",
            "the reference resolves `us-ascii` from the declaration and answers `?` for the high byte it cannot encode; that body is 97 bytes of valid ASCII, so this decoder refuses the name it does not know and not a byte, as the four rows above do",
        ),
        (
            "nil-wrong-namespace",
            "the reference ignores a `nil` whose prefix resolves to some other namespace and reads the element's content; this decoder refuses the attribute",
        ),
    ];

    /// One recorded case: the body, and what the pin's reader made of it.
    fn recorded_cases() -> Vec<(String, Vec<u8>, Option<String>)> {
        let document: serde_json::Value =
            serde_json::from_str(STORE_REPLIES).expect("the asset oracle's fixture is JSON");
        assert_eq!(document["format"].as_u64(), Some(1));
        let cases = document["cases"]
            .as_array()
            .expect("the fixture carries cases");
        assert!(
            cases.len() >= 40,
            "the oracle recorded {} store replies, which is fewer than the cases below name",
            cases.len()
        );
        cases
            .iter()
            .map(|case| {
                let name = case["name"]
                    .as_str()
                    .expect("every recorded case carries a name")
                    .to_owned();
                let bytes = unhex(
                    case["bytes_hex"]
                        .as_str()
                        .expect("every case carries its body"),
                );
                let threw = case["threw"].as_bool().expect("every case carries threw");
                let is_null = case["is_null"]
                    .as_bool()
                    .expect("every case carries is_null");
                assert!(
                    !(threw && is_null),
                    "{name} records both an exception and a null answer"
                );
                // An exception and the serializer's null result are both `None`
                // at `AssetServicesConnector.cs` 362, which reads `newID` as
                // empty and returns `string.Empty` without reaching 372.
                let answer = if threw || is_null {
                    None
                } else {
                    Some(case["value"].as_str().expect("a value").to_owned())
                };
                (name, bytes, answer)
            })
            .collect()
    }

    /// Both FIXes of `codex-review-auto-20261230-2211.md`, against the fixture
    /// the oracle recorded rather than against a constant this file writes.
    #[test]
    fn every_recorded_store_reply_is_answered_as_the_reference_answers_it() {
        let cases = recorded_cases();
        let mut agreed = 0;
        let mut diverged = 0;
        for (name, body, answer) in &cases {
            let actual = serializer_reply(body).text();
            match REFUSED_ON_PURPOSE
                .iter()
                .find(|(refused, _)| refused == name)
            {
                Some((_, reason)) => {
                    diverged += 1;
                    assert_eq!(
                        actual, None,
                        "{name} is refused on purpose — {reason} — but the decoder answered {actual:?}"
                    );
                    assert!(
                        answer.is_some(),
                        "{name} is listed as a divergence, yet the reference refused it too"
                    );
                }
                None => {
                    agreed += 1;
                    assert_eq!(
                        actual.as_deref(),
                        answer.as_deref(),
                        "{name}: the reference answered {answer:?} from {} bytes",
                        body.len()
                    );
                }
            }
        }
        for (name, _) in REFUSED_ON_PURPOSE {
            assert!(
                cases.iter().any(|(carried, _, _)| carried == name),
                "{name} is refused on purpose, but the fixture carries no such case"
            );
        }
        assert_eq!(
            agreed + diverged,
            cases.len(),
            "every recorded case was checked"
        );
    }

    /// The two bodies the review names, tied to the fixture: the bytes this file
    /// measures are the bytes the oracle recorded, and the answers the review
    /// quotes are the answers the oracle recorded for them.
    #[test]
    fn the_fixture_carries_the_two_bodies_the_review_names() {
        let cases = recorded_cases();
        let row = |name: &str| {
            cases
                .iter()
                .find(|(carried, _, _)| carried == name)
                .unwrap_or_else(|| panic!("the fixture carries no case named {name}"))
        };

        // FIX 1. The 186 bytes `PROBE_UTF16LE` carries, and the replacement
        // document the review serialized over the same shape.
        let (name, body, answer) = row("utf16le-declaration-no-mark");
        assert_eq!(
            body.as_slice(),
            unhex(PROBE_UTF16LE).as_slice(),
            "{name} is not the body measured"
        );
        assert_eq!(body.len(), 186, "the byte count the review names");
        assert_eq!(answer.as_deref(), Some(RECORDED_ID));

        let (name, body, answer) = row("utf16le-declaration-no-mark-replacement");
        assert_eq!(body.len(), 186, "{name} is the review's length too");
        assert_eq!(
            answer.as_deref(),
            Some(REPLACEMENT_ID),
            "the reference returned the replacement UUID from these bytes"
        );
        // The bytes the landmark rig serves for that row, which is the builder
        // over the replacement id and not a second transcription of it.
        assert_eq!(
            super::utf16le(&super::probe_utf16_document(REPLACEMENT_ID)).as_slice(),
            body.as_slice(),
            "the rig serves the body the reference answered the replacement from"
        );

        // FIX 2. The 122 bytes `PROBE_NIL` carries, which the reference answers
        // null from although they carry the id.
        let (name, body, answer) = row("nil-declared-true");
        assert_eq!(
            body.as_slice(),
            unhex(PROBE_NIL).as_slice(),
            "{name} is not the body measured"
        );
        assert_eq!(body.len(), 122, "the body the reference answers null from");
        assert!(answer.is_none(), "the serializer's null result");
        // And the bytes the rig serves for the replacement id, which is the same
        // builder over the other id and the row the landmark test names.
        assert_eq!(
            super::probe_nil_document(REPLACEMENT_ID).as_bytes(),
            row("nil-replacement").1.as_slice(),
            "the rig serves the body the reference answers null from"
        );
    }

    /// The cap is the only bound on the decoder's input, so the intermediates the
    /// encoding step adds are bounded by it and not by the reply's shape: the
    /// UTF-16 decode holds one `u16` per two body bytes, which is the body's own
    /// length, and the decoded text is at most three UTF-8 bytes per code unit.
    /// This body is the most [`MAX_ASSET_BODY`] allows — the closest body to the
    /// cap the shape permits — in the encoding the sniff reads and the shape the
    /// reference reads, and its filler is ASCII, so the two intermediates measure
    /// 16,777,186 and 8,388,593 bytes and not the 25,165,824 the three-bytes-per-
    /// unit worst case would. It is the witness for the `prlimit --as` run the
    /// lane's report records.
    #[test]
    fn a_body_at_the_cap_is_read_within_the_cap() {
        const HEAD: &str = "<string>";
        const TAIL: &str = "</string>";
        const FILLER: &str = "0123456789abcdef";
        // `utf16le` writes two bytes per code unit and no mark, so the body is
        // twice the text and the cap allows half of it in code units.
        let cap_in_units = MAX_ASSET_BODY / 2;
        let mut text = String::with_capacity(cap_in_units);
        text.push_str(HEAD);
        while text.len() + TAIL.len() + FILLER.len() <= cap_in_units {
            text.push_str(FILLER);
        }
        text.push_str(TAIL);
        let body = super::utf16le(&text);
        assert_eq!(body.len(), text.len() * 2);
        assert!(body.len() <= MAX_ASSET_BODY, "{}", body.len());
        // The loop stops one filler and the tail short of the cap, so this is the
        // most the cap allows and not merely a body under it.
        let slack = MAX_ASSET_BODY - body.len();
        assert!(
            slack < 2 * (TAIL.len() + FILLER.len()),
            "{slack} bytes of slack left the cap"
        );
        let inner = text.len() - HEAD.len() - TAIL.len();
        assert_eq!(
            serializer_string(&body).as_deref().map(str::len),
            Some(inner),
            "the whole of a capped body is read, and the cap is what stopped it"
        );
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

    /// The `None` the region's workers turn on, and the reason Q897's FIX 4 made
    /// the asset client optional. An empty `asset_server_uri` is a supported
    /// configuration — `config.rs` 460-461 documents the field as "Empty when
    /// this region has no asset service" — and this is the answer that made
    /// `stage_workers` skip spawning the new-script walk before the FIX, dropping
    /// the queue's one receiver so every later New Script packet was discarded at
    /// the frame and the owner lost the requested inventory item even with
    /// scripts disabled. A blank URI and a bare slash answer the same `None`
    /// because the base is trimmed of whitespace and trailing slashes before the
    /// test, and a real one answers `Some`. Nothing else covers this: a `new`
    /// that answered `Some` for `""` would hand the walk a base with no host and
    /// send every fetch to a relative URL, and the stage's own text is all that
    /// witnesses the decision to spawn anyway.
    #[test]
    fn an_empty_service_uri_answers_no_client() {
        let http = reqwest::Client::builder()
            .build()
            .expect("a client with no sends made");
        for uri in ["", "   ", "/"] {
            assert!(
                AssetClient::new(uri, http.clone()).is_none(),
                "`{uri}` configures no asset service, so there is no client"
            );
        }
        assert!(AssetClient::new("http://127.0.0.1:8003/", http).is_some());
    }
}
