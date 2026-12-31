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

/// The text of the serializer's string document, or `None` when the body is not
/// one.
///
/// The pinned reader is `XmlSerializer(typeof(string)).Deserialize(Stream)`:
/// `WebUtil.cs` 1674 builds it over `typeof(TResponse)` and 1712 calls
/// `Deserialize`, and `AssetServicesConnector.cs` 355 asks for a `string`, so
/// the reply to a store is a serialized `string` and nothing else. Its accepted
/// set was measured against .NET 10.0.15 and is recorded with the finding in
/// `docs/found/Q911.md`; this is that set and not a guess at it.
///
/// * A byte-order mark, the XML declaration, whitespace, comments and
///   processing instructions may precede the document element.
/// * The element must be named `string` and carry **no default namespace**.
///   `<string xmlns="http://schemas.microsoft.com/2003/10/Serialization/">`
///   throws in the reference, as does any other name, `<STRING>`, `<html>`, a
///   document with two roots and a `<!DOCTYPE>`.
/// * Attributes are allowed and so is a prefixed namespace declaration
///   (`xmlns:p="urn:p" p:x="1"`); `xmlns=""` is the only default namespace
///   read, and every attribute must carry a quoted value.
/// * `<string/>` and `<string></string>` both yield the empty text, and the
///   text is **not** trimmed.
/// * The content is character data: text, CDATA sections, the five predefined
///   entities and numeric character references. A comment or a child element
///   inside it throws, which is how `<AssetBase><string>id</string></AssetBase>`
///   and `<string>pre<string>id</string>post</string>` throw too.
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
/// One further divergence, on the zero: 362 compares the reply against
/// `UUID.ZeroString` as a **string**, so a zero written in the simple or the
/// space-padded form is assigned by the pin and reaches `FullID` as nil, while
/// [`stored_id`]'s `is_nil` filter refuses it and keeps the drawn id. The
/// stricter reading is kept because a nil asset is one no inventory can name.
///
/// `read_limited` already bounds the body at `MAX_ASSET_BODY`, and this walks it
/// once with a forward cursor and no recursion, so it adds no bound of its own
/// and no limit id.
fn serializer_string(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    // A UTF-8 byte-order mark survives decoding as U+FEFF and is skipped once.
    let mut at = if text.starts_with('\u{feff}') {
        "\u{feff}".len()
    } else {
        0
    };

    at = skip_leading(text, at)?;

    // The document element, named `string` and in no namespace.
    if !text[at..].starts_with('<') {
        return None;
    }
    let name_end = end_of_name(text, at + 1)?;
    if &text[at + 1..name_end] != "string" {
        return None;
    }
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
                // A default namespace is read only when it is the empty one.
                if name == "xmlns" && !value[..stop].is_empty() {
                    return None;
                }
                cursor = cursor + stop + 2;
            }
        }
    }
    if self_closed {
        return Some(String::new());
    }

    let mut content = String::new();
    let mut at = content_start;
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

    loop {
        at = skip_space(text, at);
        if text[at..].starts_with("<!--") {
            at = after_comment(text, at)?;
        } else if text[at..].starts_with("<?") {
            at = after_instruction(text, at)?;
        } else {
            return (at == text.len()).then_some(content);
        }
    }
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
/// element, and `None` when anything else is there.
fn skip_leading(text: &str, mut at: usize) -> Option<usize> {
    loop {
        at = skip_space(text, at);
        if text[at..].starts_with("<!--") {
            at = after_comment(text, at)?;
        } else if text[at..].starts_with("<?") {
            at = after_instruction(text, at)?;
        } else {
            return Some(at);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The id `fixtures/asset/scalar/string-id.xml` records.
    const RECORDED_ID: &str = "00112233-4455-6677-8899-aabbccddeeff";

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
}
