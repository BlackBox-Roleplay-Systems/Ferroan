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
//   Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs
//     (`HandleXmlRpcRequests` 1289–1422, the three-argument overload
//      `SampleMoneyModule.processPHP` delegates to: the gzip branch, the
//      deserialization and its 404, the method lookup, the fault, the
//      serialization and the status, content type and CORS header)
//   Source/OpenSim.Region.OptionalModules/World/MoneyModule/SampleMoneyModule.cs
//     (`processPHP` 192–195, the handler `AddRegion` 149–150 registers on both
//      currency paths; the four method bodies are
//      `crates/ferroan-scene`'s `money`)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's currency endpoints: `POST /currency.php` and `POST /landtool.php`
//! (Q709).
//!
//! `SampleMoneyModule.AddRegion` (149–150) registers both paths on the region's
//! default HTTP server, each with the same handler, and `processPHP` (192–195)
//! hands the request to `BaseHttpServer.HandleXmlRpcRequests` with the four
//! method names the same method put in `m_rpcHandlers` (143–146). This module
//! is that transport: it reads the body, bounds it, inflates it when the caller
//! asked for gzip, parses the `methodCall`, dispatches the name to
//! [`ferroan_scene::money`]'s handlers, and writes the reply the pin's own
//! `XmlRpcResponseSerializer` writes. The decision — what each of the four
//! answers and what the feature key publishes — is in `ferroan-scene`, next to
//! the module that makes it.
//!
//! # What the pin does, and what Ferroan does instead
//!
//! The pin caps no inbound body: `HandleXmlRpcRequests` reads the request
//! stream whole and deserializes it (1313–1320). Ferroan refuses a longer body
//! under `xmlrpc.body-bytes`, the same bound and the same id the sibling
//! XML-RPC surface uses, and answers 413 where the pin would have answered
//! whatever the document parsed to. Every other outcome is the pin's:
//!
//! - a body that does not deserialize, and a null or whitespace method name,
//!   are 404 with no body (1336–1349);
//! - a method name the dictionary does not hold is a `-32601` fault under 200
//!   (1399–1404), and carries no `Access-Control-Allow-Origin`: 1395's
//!   `AddHeader` is the last statement of the `if (methodWasFound)` block, so
//!   the header goes out with an answered handler and not with the `else`'s
//!   fault or with either 404;
//! - a handler's reply is 200, `text/xml`, `Access-Control-Allow-Origin: *`
//!   and `KeepAlive = false` (1395, 1419–1421).
//!
//! The pin's 400 branch (1301–1311) fires only when constructing the
//! `GZipStream` throws, which for a request whose body stream exists it does
//! not: a corrupt gzip body fails inside the deserialization's `try` and is
//! the 404 above. Ferroan has no 400 path here for the same reason, and records
//! the reading in [docs/found/Q709.md](../../../docs/found/Q709.md).
//!
//! A gzip body is inflated under the same bound as an plain one, because
//! inflation is where a small post becomes a large document.

use std::io::Read;

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use flate2::read::GzDecoder;

use ferroan_diag::{self, Kind, XMLRPC_BODY_BYTES};
use ferroan_scene::money::{
    self, CURRENCY_PATH, CurrencyCall, CurrencyReply, CurrencyValue, LAND_TOOL_PATH, RequestMember,
};

use crate::xmlrpc::{self, Written, XmlValue};

/// Whether the caller asked for a gzip body, on either header the pin reads
/// (1295): `Content-Encoding` or `X-Content-Encoding`, each compared to
/// `gzip` exactly, with no token list and no quality value.
fn is_gzip(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get(header::CONTENT_ENCODING)
        .is_some_and(|value| value == "gzip")
        || headers
            .get("x-content-encoding")
            .is_some_and(|value| value == "gzip")
}

/// The region's currency routes: the two paths a registered money module puts
/// on the default server, or none at all.
///
/// `AddRegion` registers them only inside its `if (m_enabled)` guard (132), so
/// a region whose `[Economy]` section names another module — `None` included —
/// serves neither path: a request to one reaches whatever else the server has,
/// which in Ferroan is the capability fallback's 404 and not a currency reply.
/// `enabled` is [`ferroan_scene::money::MoneyModuleConfig::enabled`], the
/// resolved `[Economy]` verdict.
///
/// Both paths take any method. `SimpleStreamHandler` carries no verb and
/// `BaseHttpServer` reaches a simple handler from 706 with no method check, so
/// a GET arrives with an empty body and answers the 404 a body that does not
/// deserialize answers.
pub fn routes(enabled: bool) -> Router {
    if !enabled {
        return Router::new();
    }
    Router::new()
        .route(CURRENCY_PATH, any(handle))
        .route(LAND_TOOL_PATH, any(handle))
}

/// One request: bound it, inflate it, parse it, dispatch it, write the reply.
async fn handle(uri: axum::http::Uri, request: Request) -> Response {
    // The refusal reports the path it came in on, as every other bound in the
    // region does.
    let route = uri.path();
    let gzip = is_gzip(request.headers());
    let bytes = match ferroan_http::read_body(request.into_body(), xmlrpc::BODY_BYTE_CAP).await {
        Ok(bytes) => bytes,
        Err(_) => return refused(route),
    };
    let decoded = if gzip {
        match inflate(&bytes, route) {
            Ok(decoded) => decoded,
            Err(Inflate::Over) => return refused(route),
            // A body that will not inflate did not deserialize, which is the
            // 404 at 1336–1341.
            Err(Inflate::Corrupt) => return not_found(),
        }
    } else {
        bytes.to_vec()
    };
    let call = match xmlrpc::parse_call(&decoded) {
        Ok(call) => call,
        // `parse_call` charged the same bound and reported it itself, under the
        // route its own reader names, so this arm answers without a second
        // report. It cannot fire after `read_body` above, which stops at the
        // same cap.
        Err(xmlrpc::XmlRpcError::Bound(_)) => return too_large(),
        // 1313–1327: a document the deserializer refuses leaves the request
        // null, and 1336–1341 answers 404 with no body. A repeated member name
        // is in that set, because both of the pin's deserializers build their
        // `Hashtable` with `Add`.
        Err(_) => return not_found(),
    };
    if money::method_blank(&call.method) {
        return not_found();
    }
    // The pin's deserializer reads an `<i4>` or an `<int>` into an `Int32` and
    // throws on one it cannot, so the whole document fails to deserialize and
    // 1336–1341 answers 404 before any handler runs. Both throws are measured at
    // Pin10 in `fixtures/money/currency.txt`: `deserialize-overflow` records
    // `OverflowException` on `<i4>2147483648</i4>` and `deserialize-unparsable-i4`
    // records `FormatException` on `<i4>abc</i4>`. Ferroan's shared parser keeps
    // the first as an `i64`, so the same refusal is made here over the members it
    // read; the second it downgrades to `XmlValue::Other`, along with an integer
    // nested in a struct it does not descend into, and those answer a quote of 0
    // where the pin answers 404. The fix is a distinct value shape in Q568's
    // `parse_value`, which that row left unchanged, so the divergence is pinned by
    // `an_unparsable_i4_answers_a_quote_where_the_pin_refuses_the_document` and
    // recorded in [docs/found/Q709.md](../../../docs/found/Q709.md).
    if call.param.as_ref().is_some_and(|members| {
        members.iter().any(|(_, value)| {
            matches!(value, XmlValue::Number(number) if i32::try_from(*number).is_err())
        })
    }) {
        return not_found();
    }
    let members: Option<Vec<(String, RequestMember)>> = call.param.as_ref().map(|members| {
        members
            .iter()
            .map(|(name, value)| (name.clone(), request_member(value)))
            .collect()
    });
    let reply = money::currency_dispatch(&CurrencyCall {
        method: &call.method,
        members: members.as_deref(),
    });
    let (status, body, cors) = match reply {
        CurrencyReply::Answered(value) => (
            StatusCode::OK,
            xmlrpc::reply_struct(&written_members(&value)),
            true,
        ),
        CurrencyReply::Fault { code, message } => {
            (StatusCode::OK, xmlrpc::reply_fault(code, &message), false)
        }
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/xml"));
    // 1395's `AddHeader` is the last statement of the `if (methodWasFound)`
    // block, so the pin sends this header with an answered handler and with a
    // handler's own `-32603` fault, and with neither the `-32601` not-found
    // fault the `else` at 1397–1404 builds nor either 404. A browser reading a
    // cross-origin fault sees no CORS header; that is the pin's behaviour and
    // [docs/found/Q709.md](../../../docs/found/Q709.md) records it.
    if cors {
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static("*"),
        );
    }
    // `response.KeepAlive = false` (1420).
    headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
    (status, headers, body).into_response()
}

/// Why an inflated body could not be read.
enum Inflate {
    /// Past [`xmlrpc::BODY_BYTE_CAP`], reported under `xmlrpc.body-bytes`.
    Over,
    /// Not a gzip stream, so the deserialization's `try` would have thrown.
    Corrupt,
}

/// Inflate a gzip body under the same bound as a plain one.
///
/// The pin has no bound here and neither can Ferroan read an unbounded
/// expansion, so the decoded size is charged against
/// [`xmlrpc::BODY_BYTE_CAP`] and reported before the document is parsed. A
/// reader stops at one byte past the cap, so a body at the cap is never
/// refused for being one byte over.
fn inflate(bytes: &[u8], route: &str) -> Result<Vec<u8>, Inflate> {
    let mut decoded = Vec::new();
    let mut reader = GzDecoder::new(bytes).take((xmlrpc::BODY_BYTE_CAP as u64) + 1);
    match reader.read_to_end(&mut decoded) {
        Ok(_) => {
            if decoded.len() > xmlrpc::BODY_BYTE_CAP {
                ferroan_diag::refuse(
                    XMLRPC_BODY_BYTES,
                    Kind::Hard,
                    xmlrpc::BODY_BYTE_CAP as u64,
                    decoded.len() as u64,
                    route,
                );
                Err(Inflate::Over)
            } else {
                Ok(decoded)
            }
        }
        Err(_) => Err(Inflate::Corrupt),
    }
}

/// `(int)requestData["currencyBuy"]` (475) over one member of the parsed
/// document. Only an integer that fits an `Int32` survives the cast; the
/// transport's own parser has already turned an unparseable `<i4>` into
/// [`XmlValue::Other`], and text, a boolean, a double and a nested document
/// are all casts the pin throws into the `catch` at 477.
fn request_member(value: &XmlValue) -> RequestMember {
    match value {
        XmlValue::Number(number) => i32::try_from(*number)
            .map(RequestMember::Int)
            .unwrap_or(RequestMember::Other),
        XmlValue::Text(_) | XmlValue::Other => RequestMember::Other,
    }
}

/// The members of a reply as the writer takes them. Every one of the four
/// handlers answers a struct, so the struct is the reply's value; a value that
/// is not one has no members to write and answers the empty struct, which the
/// pin's serializer writes as `<struct />`.
fn written_members(value: &CurrencyValue) -> Vec<(&'static str, Written)> {
    match value {
        CurrencyValue::Struct(members) => members
            .iter()
            .map(|(name, value)| (*name, written(value)))
            .collect(),
        _ => Vec::new(),
    }
}

/// One reply value as the writer takes it. The tree is the module's; the
/// spelling is `xmlrpc`'s, measured against the pin.
fn written(value: &CurrencyValue) -> Written {
    match value {
        CurrencyValue::Bool(flag) => Written::Bool(*flag),
        CurrencyValue::Int(number) => Written::Number(i64::from(*number)),
        CurrencyValue::Text(text) => Written::Text((*text).to_owned()),
        CurrencyValue::Struct(members) => Written::Struct(
            members
                .iter()
                .map(|(name, value)| (*name, written(value)))
                .collect(),
        ),
    }
}

/// 413 for a body past the bound, reported under `xmlrpc.body-bytes` first.
/// The pin caps no body, so the status is Ferroan's, and the observed value is
/// the bound plus one, which is what the reader stopped at.
fn refused(route: &str) -> Response {
    ferroan_diag::refuse(
        XMLRPC_BODY_BYTES,
        Kind::Hard,
        xmlrpc::BODY_BYTE_CAP as u64,
        xmlrpc::BODY_BYTE_CAP as u64 + 1,
        route,
    );
    too_large()
}

/// The 413 itself, for a refusal whose report is already on record.
///
/// Both refusals carry no body part. An empty `&str` would answer them with
/// `text/plain; charset=utf-8`, and the pin sets no content type on either
/// path: 1337–1340 and 1345–1348 return before 1420's `text/xml`, and the 413
/// is Ferroan's own. A status with headers and no body is also what the region
/// answers elsewhere (`region_scripts.rs` 693, `rez_drive.rs` 483).
fn too_large() -> Response {
    refusal(StatusCode::PAYLOAD_TOO_LARGE)
}

/// 404 with no body, as 1337–1340 and 1345–1348 answer.
fn not_found() -> Response {
    refusal(StatusCode::NOT_FOUND)
}

/// One refusal: the status, the closed connection 1420 asks for, and no body.
fn refusal(status: StatusCode) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
    (status, headers).into_response()
}
