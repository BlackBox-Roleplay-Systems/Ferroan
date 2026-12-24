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
//     (the root switch 659-693, AddXmlRPCHandler's indexer 410-418,
//      HandleXmlRpcRequests 1133-1287, HandleLLSDLogin 1497-1521)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The reply shape this file's builders write - the default content type and
// Connection: close - is checked against OSHttpServer/HttpResponse.cs (262,
// 280, 286-288) of the same tree at the same revision as a behavior reference;
// no code is taken from that file.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The one owner of the root path: `BaseHttpServer.HandleRequest`'s
//! `UriPath == "/"` switch, and the one method table behind it.
//!
//! The pin serves every connector's root surface from the one
//! `BaseHttpServer` on the one listener. Its root branch (659–693 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) sets the 404 as the default,
//! then switches on the whole `Content-Type` header value:
//! `application/json-rpc` runs `HandleJsonRpcRequests` (1426–1494),
//! `application/llsd+xml` runs `HandleLLSDLogin` (1497–1521), and everything
//! else — the `default` arm, which is also what a request with no content
//! type at all reaches — first tries the query-string `method` global-handler
//! table and then runs `HandleXmlRpcRequests` (1133–1287). `OPTIONS` never
//! reaches the switch: the listener answers it before the root branch with a
//! 200 and three CORS headers.
//!
//! Ferroan mounts one router per service and axum gives a path one owner, so
//! two sections that both own `/` cannot coexist; this build refused the ini
//! at startup instead (`docs/decisions/`
//! D-Q34f-the-profiles-and-grid-info-root-pair-is-refused). This module is
//! the merged router that refusal waited for: the connectors hand it their
//! registrations and it owns the path, so no section combination is refused.
//!
//! The three arms and the tables behind them:
//!
//! - **XML-RPC**, the `default` arm and the only one more than one connector
//!   registers on. The pin keeps one dictionary, `m_rpcHandlers`, and
//!   `AddXmlRPCHandler` writes it with an indexer (410–418), so **the last
//!   registration wins** and the call always answers `true`.
//!   [`RootTable::insert`] is that indexer. `LLLoginServiceInConnector.cs`
//!   111–112 registers `login_to_simulator` and `set_login_level`, both with
//!   `keepAlive: false`; `GridInfoServerInConnector.cs` 51 registers
//!   `get_grid_info`, also `false`. The `false` is why the grid-info capture
//!   records `Connection: close` on the 200 and not only on the 404s: the flag
//!   is stored at `BaseHttpServer.cs` 415, read at 1213 and set at 1285, and
//!   `OSHttpServer/HttpResponse.cs` writes `close` at 280 for `OK` — the arm at
//!   266–284 — and at 287 for every other status. The builders carry it on all.
//! - **LLSD**, the `application/llsd+xml` arm. The pin's `HandleLLSDLogin`
//!   answers the 404 it was handed as the default when no handler is
//!   registered (1497–1505), and only `SetDefaultLLSDHandler` fills it —
//!   `LLLoginServiceInConnector.cs` 113 — so [`RootDispatch::with_llsd`] is
//!   the one registration and `None` is the pin's null handler.
//! - **JSON-RPC**, the `application/json-rpc` arm, whose table is
//!   `JsonRpcRegistry` and whose dispatch is
//!   [`crate::profiles::wire::handle_post_root`], unchanged: `AddJsonRPCHandler`
//!   uses `TryAdd` (443–449), so **the first registration wins** there, the
//!   opposite of the XML-RPC table's rule, and that is the pin's own
//!   asymmetry and not a Ferroan one.
//!
//! A content type the switch does not name, a body that is not parseable, a
//! method nobody registered and a method registered twice each answer as the
//! pin answers them, per arm: the XML-RPC arm's unknown method is the
//! `-32601` fault with no CORS header (1262–1269), its unparseable body the
//! logged 404 (1176–1198), its blank method name the 404 (1201–1202) and its
//! empty stream the 404 (1143–1147); the JSON-RPC arm's unknown, blank and
//! missing method are the `-32600` `No handler defined for` the profiles
//! capture records; the LLSD arm's undecodable body, non-map and handler
//! throw are the 400 with no body (1507–1521).
//!
//! One case the merged router does **not** take from the pin, and it is the
//! only one: a request whose content type is `application/json-rpc` with no
//! profiles connector selected. The pin reaches `HandleJsonRpcRequests` with
//! an empty table and answers `-32600`; this build answers the 404
//! `crates/ferroan-services/src/login/http.rs` answered before the merge,
//! because `docs/found/Q36a.md` records that gap for the login surface and
//! closing it here would change a recorded reply no capture of the mixed
//! setup demands. With the profiles connector selected the arm is the pin's,
//! and `fixtures/profiles/trust.json`'s two empty-table steps replay through
//! it.
//!
//! The bounds stay where each connector put them and keep their own limit
//! ids, because the brief for this merge is that every bound a connector has
//! today stays: the XML-RPC and LLSD arms read to
//! [`MAX_ROOT_BODY`] under `http.post-body` and answer the 413 and the 500
//! with the refusal family's shape, while the JSON-RPC arm reads to
//! [`crate::profiles::wire::MAX_RPC_BODY_BYTES`] under `profiles.rpc-bytes`
//! and answers the 500 with the profiles capture's content type. The arm is
//! chosen from the content type **before** the body is read, so one request
//! reports one bound and never both.

use std::collections::HashMap;
use std::future::Future;
use std::io::Read as _;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{ConnectInfo, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::any,
};
use ferroan_http::{Call, ReplyBody, XmlValue, parse_call, serialize_reply};
use ferroan_llsd::{Llsd, from_xml, to_xml};
use flate2::read::GzDecoder;
use futures_util::{Stream, StreamExt as _};

use crate::login::handlers::Appended;
use crate::profiles::wire::{
    JsonRpcRegistry, MAX_RPC_BODY_BYTES, WireReply, handle_post_root, refuse_oversize_body,
};

/// The content type the pin's switch names for the JSON-RPC arm, compared
/// against the raw header with no parameters stripped (`BaseHttpServer.cs`
/// 661). A charset suffix and `application/json` are different requests to
/// the pin and both miss this arm.
pub const JSON_RPC_CONTENT_TYPE: &str = "application/json-rpc";

/// The content type the pin's switch names for the LLSD arm (`BaseHttpServer.cs`
/// 670).
pub const LLSD_CONTENT_TYPE: &str = "application/llsd+xml";

/// The content type OSWebServer puts on a reply whose handler set none
/// (`OSHttpServer/HttpResponse.cs` 262, `DefaultContentType` at 10): no
/// space before the charset, which is the profiles capture's
/// `text/html; charset=UTF-8` minus its space and not a typo.
pub const DEFAULT_HTML: &str = "text/html;charset=UTF-8";

/// The bound the XML-RPC and LLSD arms read to, under `http.post-body`: 1 MiB,
/// the login root's own bound and the grid-info root's, which were the same
/// number before the merge. The pin reads the stream with no cap.
pub const MAX_ROOT_BODY: usize = 1024 * 1024;

/// One XML-RPC call the merged table dispatches: the wire params the
/// deserializer produced and the values `BaseHttpServer` appends after them
/// (1218–1233), owned rather than borrowed so a handler's future owns what it
/// reads and the table entry is `Send`.
#[derive(Debug, Clone)]
pub struct RootCall {
    /// The `<param>` elements the request carried, in order.
    pub params: Vec<XmlValue>,
    /// The connection's own address, `request.RemoteIPEndPoint`.
    pub peer: SocketAddr,
    /// Whether the request carried `X-SecondLife-Shard`, which is what
    /// `ScriptRequestEndPoint.Of` tests (1218–1226).
    pub marked: bool,
    /// The `X-Forwarded-For` header's value, `None` when the request carried
    /// none (1233).
    pub xff: Option<String>,
}

impl RootCall {
    /// The three appended values as `LLLoginHandlers` reads them.
    pub fn appended(&self) -> Appended<'_> {
        Appended {
            marked: self.marked,
            xff: self.xff.as_deref(),
        }
    }
}

/// One registered XML-RPC method. `Err` carries the exception text the pin's
/// handler throws, which the dispatch answers with the `-32603` fault whose
/// address is the connection's own and never the forwarded-for one
/// (1247–1261); a handler that answers a value gets the 200 with the CORS
/// header (1260).
pub type RootXmlRpcMethod = Arc<
    dyn Fn(RootCall) -> Pin<Box<dyn Future<Output = Result<XmlValue, String>> + Send>>
        + Send
        + Sync,
>;

/// The LLSD arm's handler: `m_LLSDLoginHandler`, which
/// `SetDefaultLLSDHandler` fills and only the login connector fills
/// (`LLLoginServiceInConnector.cs` 113). `Err` is the exception text
/// `HandleLLSDLogin`'s catch answers the 400 for (1507–1521).
pub type RootLlsdMethod = Arc<
    dyn for<'a> Fn(
            &'a Llsd,
            SocketAddr,
        ) -> Pin<Box<dyn Future<Output = Result<Llsd, String>> + Send + 'a>>
        + Send
        + Sync,
>;

/// The pin's `m_rpcHandlers`: one dictionary every selected connector writes
/// into, so a name two connectors register is answered by whichever wrote
/// last (`BaseHttpServer.cs` 410–418's indexer, not `TryAdd`).
#[derive(Clone, Default)]
pub struct RootTable {
    handlers: HashMap<String, RootXmlRpcMethod>,
}

impl RootTable {
    /// An empty table: the pin's server with no connector yet, which answers
    /// every method `-32601`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `m_rpcHandlers[method] = handler`: the last registration wins, and the
    /// call always succeeds. A connector registered twice under one name is
    /// the second registration answering, which is what the pin does and what
    /// [`RootDispatch`] composes when two sections name the same method.
    pub fn insert(&mut self, name: impl Into<String>, handler: RootXmlRpcMethod) {
        self.handlers.insert(name.into(), handler);
    }

    /// Every entry of `other`, each overwriting an entry of the same name —
    /// the pin's `[ServiceList]` order, connector by connector.
    pub fn extend(&mut self, other: RootTable) {
        for (name, handler) in other.handlers {
            self.insert(name, handler);
        }
    }

    /// Whether any connector registered a method.
    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }

    /// How many names the table answers. One per name however many connectors
    /// registered it, which is the pin's one dictionary and not a log of its
    /// writes: [`tests::the_last_registration_wins_on_a_repeated_method`]
    /// extends two tables that both registered one name and reads this.
    pub fn len(&self) -> usize {
        self.handlers.len()
    }
}

/// The three arms and their tables: what `ferroan-robust` assembles from the
/// sections its ini selected, and what owns `/` on the one listener.
#[derive(Clone, Default)]
pub struct RootDispatch {
    xml_rpc: RootTable,
    llsd: Option<RootLlsdMethod>,
    json_rpc: Option<JsonRpcRegistry>,
}

impl RootDispatch {
    /// An empty dispatch. [`RootDispatch::into_router`] mounts no route for
    /// it, which is the listener's own 404 and what this build answered before
    /// the merge when no root-serving section was selected.
    pub fn new() -> Self {
        Self::default()
    }

    /// The XML-RPC table: every method the selected connectors registered.
    pub fn with_xml_rpc(mut self, table: RootTable) -> Self {
        self.xml_rpc.extend(table);
        self
    }

    /// The LLSD arm's handler, when a connector registered one.
    pub fn with_llsd(mut self, handler: RootLlsdMethod) -> Self {
        self.llsd = Some(handler);
        self
    }

    /// The JSON-RPC registry, when the profiles connector was selected.
    pub fn with_json_rpc(mut self, registry: JsonRpcRegistry) -> Self {
        self.json_rpc = Some(registry);
        self
    }

    /// Whether any arm is present. A dispatch with none mounts nothing.
    pub fn is_empty(&self) -> bool {
        self.xml_rpc.is_empty() && self.llsd.is_none() && self.json_rpc.is_none()
    }

    /// The router that owns `/`. Serve it with connect-info so the peer
    /// address is available: the pin reads `request.RemoteIPEndPoint` itself
    /// and every arm here does the same (`ferroan-region`'s
    /// `into_make_service_with_connect_info` is the pattern).
    ///
    /// The route takes every method. The pin's root branch is
    /// method-independent — only `OPTIONS` is answered before it, at the
    /// listener — so a `GET /` with no content type reaches the XML-RPC arm
    /// and the empty stream is the 404 (1143–1147), exactly as the pin's
    /// `UriPath == "/"` branch answers it.
    pub fn into_router(self) -> Router {
        if self.is_empty() {
            return Router::new();
        }
        Router::new()
            .route("/", any(root))
            .with_state(Arc::new(self))
    }
}

/// The root branch: the default 404, then the content-type switch
/// (`BaseHttpServer.cs` 659–690).
async fn root(
    State(dispatch): State<Arc<RootDispatch>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    // The raw header is compared exactly and a missing or unreadable one is
    // the empty string, which is the `default` arm's.
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    match content_type {
        JSON_RPC_CONTENT_TYPE => match &dispatch.json_rpc {
            Some(registry) => json_rpc_arm(registry, &headers, peer, body).await,
            // The gap `docs/found/Q36a.md` records: the login surface
            // answers the json-rpc type the 404, and the merge leaves that
            // answer where no profiles connector is selected.
            None => not_found(),
        },
        LLSD_CONTENT_TYPE => match &dispatch.llsd {
            Some(handler) => llsd_arm(handler, peer, body).await,
            // 1497–1505: `HandleLLSDLogin` with no handler set leaves the
            // default 404 on the response.
            None => not_found(),
        },
        // 674–690: the `default` arm. The pin first tries the query-string
        // `method` against the global-handler table; this build registers no
        // global handler, so `TryGetGlobalMethodHandler` is always false and
        // the XML-RPC dispatch is what runs.
        _ => xml_rpc_arm(&dispatch.xml_rpc, &headers, peer, body).await,
    }
}

// ---------------------------------------------------------------------------
// The XML-RPC arm (1133–1287), over the merged table.
// ---------------------------------------------------------------------------

/// `HandleXmlRpcRequests`, in the pin's order, over every method the selected
/// connectors registered.
async fn xml_rpc_arm(
    table: &RootTable,
    headers: &HeaderMap,
    peer: SocketAddr,
    body: Body,
) -> Response {
    // 1156–1173: either header equal to `gzip` selects the decompressor.
    let gzip = headers
        .get(header::CONTENT_ENCODING)
        .is_some_and(|value| value == "gzip")
        || headers
            .get("x-content-encoding")
            .is_some_and(|value| value == "gzip");
    let bytes = match read_root_body(body.into_data_stream()).await {
        Ok(bytes) => bytes,
        Err(failure) => return body_answer(failure),
    };
    // 1143–1147: the empty stream is the 404.
    if bytes.is_empty() {
        return not_found();
    }
    let bytes = if gzip {
        match gunzip(&bytes) {
            Ok(decoded) => decoded,
            Err(Gunzip::TooLarge) => return payload_too_large(),
            // 1176–1198: the decode failure is the logged 404. The pin's
            // GZipStream constructor catch (1168–1172) never fires on a stream
            // the server handed it, so the corrupt body reaches the
            // deserializer's catch, and so does this.
            Err(Gunzip::Corrupt) => {
                tracing::warn!("[BASE HTTP SERVER]: Fail to decode gzip XMLRPC request {peer}");
                return not_found();
            }
        }
    } else {
        bytes
    };
    let Ok(Call { method, params }) = parse_call(&bytes) else {
        // The pin logs the deserializer's own message; the shape is not wire,
        // and the 404 is.
        tracing::warn!("[BASE HTTP SERVER]: Fail to decode XMLRPC request {peer}");
        return not_found();
    };
    // 1201–1202: a whitespace method name is the 404.
    if method.trim().is_empty() {
        return not_found();
    }
    // 1218–1233: the three values the pin appends after the wire params
    // before it dispatches.
    let call = RootCall {
        params,
        peer,
        marked: headers.contains_key("x-secondlife-shard"),
        xff: headers
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned),
    };
    match table.handlers.get(&method) {
        Some(handler) => match handler(call).await {
            Ok(value) => root_reply(ReplyBody::Param(value), true),
            // 1247–1261: the handler's throw, whose address is the connection's
            // own (RemoteIPEndPoint.Address), never the forwarded-for one.
            Err(message) => root_reply(
                ReplyBody::handler_fault(&method, &peer.ip().to_string(), &message),
                true,
            ),
        },
        // 1262–1269: the not-found fault, and no CORS header with it.
        None => root_reply(ReplyBody::method_not_found(&method), false),
    }
}

/// The 200 reply: `text/xml`, the connection closed as the registration's
/// `keepAlive: false` closes it, and the CORS header on the found branch only
/// (1260).
fn root_reply(body: ReplyBody, cors: bool) -> Response {
    let mut response = typed(StatusCode::OK, "text/xml", serialize_reply(&body));
    if cors {
        response.headers_mut().insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static("*"),
        );
    }
    response
}

// ---------------------------------------------------------------------------
// The LLSD arm (1497–1521).
// ---------------------------------------------------------------------------

/// `HandleLLSDLogin`: everything the pin catches answers 400 with no body, and
/// a reply is 200 `application/llsd+xml`. The shapes here are the login
/// connector's own and the merge leaves them as it found them — no capture of
/// the mixed setup records a header for this arm's failures.
async fn llsd_arm(handler: &RootLlsdMethod, peer: SocketAddr, body: Body) -> Response {
    let bytes = match read_root_body(body.into_data_stream()).await {
        Ok(bytes) => bytes,
        Err(failure) => return body_answer(failure),
    };
    let Ok(llsd) = from_xml(&bytes) else {
        return bad_request();
    };
    if !llsd.is_map() {
        return bad_request();
    }
    let Ok(reply) = handler(&llsd, peer).await else {
        return bad_request();
    };
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/llsd+xml")],
        to_xml(&reply),
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// The JSON-RPC arm (1426–1494), the profiles connector's own.
// ---------------------------------------------------------------------------

/// The JSON-RPC arm, which is `UserProfilesConnector`'s `POST /` unchanged:
/// the body read to the wire layer's own bound and reported under
/// `profiles.rpc-bytes`, the caller's address and shard header placed for the
/// handlers, and [`handle_post_root`] answering.
pub(crate) async fn json_rpc_arm(
    registry: &JsonRpcRegistry,
    headers: &HeaderMap,
    peer: SocketAddr,
    body: Body,
) -> Response {
    // The raw header is compared exactly (BaseHttpServer.cs 661-666) by
    // `handle_post_root` itself, so this arm passes the request's own value
    // and not the constant the switch matched: the connector's standalone
    // route reaches the same function with a content type the switch would
    // have refused, and the profiles capture's typed steps record the 404.
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    // 1460: `request.Headers["X-SecondLife-Shard"] != null`.
    let shard = headers.contains_key("X-SecondLife-Shard");
    let bytes = match axum::body::to_bytes(body, MAX_RPC_BODY_BYTES).await {
        Ok(bytes) => bytes,
        // axum's own limit test, from its `to_bytes` documentation: the
        // error's source is `LengthLimitError` exactly when the read stopped
        // at the cap. Only that case is the bound being hit.
        Err(error) if read_hit_the_cap(&error) => {
            // The read stopped at the cap, so the body's length is unknown;
            // the refusal reports the first size past it, as the friends route
            // reports its query cap, and the 500 the in-layer check answers is
            // the answer.
            return wire_response(refuse_oversize_body(MAX_RPC_BODY_BYTES as u64 + 1));
        }
        // A transport error or an aborted client: the body never crossed the
        // bound, so no limit hit is reported and the readout stays true to the
        // bound it guards.
        Err(_) => return wire_response(WireReply::empty(500)),
    };
    let reply = handle_post_root(content_type, &bytes, peer.ip(), shard, registry).await;
    wire_response(reply)
}

/// Whether a `to_bytes` error is the length limit being hit. axum's
/// documentation for `to_bytes` gives this test — the error's own source is
/// `http_body_util::LengthLimitError` when `Limited` stopped the read at the
/// cap — and every other source is a transport error or an aborted client,
/// which never crossed the bound and must not report a hit on it.
fn read_hit_the_cap(error: &axum::Error) -> bool {
    std::error::Error::source(error)
        .is_some_and(|source| source.is::<http_body_util::LengthLimitError>())
}

/// One wire reply as an HTTP response: the status, the content type the layer
/// recorded for every step, and the body bytes. No `Connection` header, which
/// is what the profiles route carried before the merge and what the capture's
/// steps were taken against.
fn wire_response(reply: WireReply) -> Response {
    // The layer answers 200, 404 and 500; an unknown code would be a bug in
    // this crate, and the pin's own failure answer is the 500.
    let status = StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (
        status,
        [(header::CONTENT_TYPE, reply.content_type)],
        reply.body,
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// The bounded read, the gunzip and the refusal family.
// ---------------------------------------------------------------------------

/// The read's two failures, told apart: the bound's own, at the size that
/// breached it, and a stream that failed for another reason.
#[derive(Debug)]
pub(crate) enum BodyFailure {
    /// Past the bound.
    TooLarge(u64),
    /// The transport's own error: a client that went away mid-body.
    Failed,
}

/// The read's failure as the arm answers it. The bound's is the 413 with its
/// counted refusal at the size that breached it; a stream's own failure is
/// logged and answered the 500, because the pin logs a failed request read and
/// answers nothing on its `SocketException` and `IOException` paths while
/// attempting the 500 on its generic one (`BaseHttpServer.cs` 855–870 at
/// Pin10) — and an axum handler must return a response, where on a connection
/// the client has dropped nobody reads it, which the pin's own note at 857–860
/// says happens spuriously on Linux.
fn body_answer(failure: BodyFailure) -> Response {
    match failure {
        BodyFailure::TooLarge(observed) => {
            refuse_root_body(observed);
            payload_too_large()
        }
        BodyFailure::Failed => {
            tracing::warn!("[BASE HTTP SERVER]: HandleRequest threw a failed request body read");
            typed(StatusCode::INTERNAL_SERVER_ERROR, DEFAULT_HTML, "")
        }
    }
}

/// The bounded read both the XML-RPC and the LLSD arm make, over the body's
/// chunk stream, so the bound's own refusal is told from a failure of the
/// stream. The pin reads the stream without a bound; this build bounds it and
/// reports the refusal under `http.post-body`, as the region's surface reports
/// its own. The bound is checked before each copy, so it holds and the size the
/// refusal reports is the one that breached it — and since the read stops
/// there, that size is the body's length's floor and not its exact length.
async fn read_root_body<S, E>(stream: S) -> Result<Vec<u8>, BodyFailure>
where
    S: Stream<Item = Result<Bytes, E>>,
{
    let mut bytes = Vec::new();
    // Pinned rather than bounded Unpin: `Pin<&mut S>` is a Stream and is Unpin
    // itself, so the read takes any stream the body gives.
    let mut pinned = std::pin::pin!(stream);
    while let Some(chunk) = pinned.as_mut().next().await {
        let chunk = chunk.map_err(|_| BodyFailure::Failed)?;
        // Saturating, so the bound the doc above promises holds by construction
        // and not by an argument about how small a chunk the stream can hand
        // over: `bytes.len()` is at most `MAX_ROOT_BODY` once this check has run
        // once, and the sum is what is compared.
        let total = bytes.len().saturating_add(chunk.len());
        if total > MAX_ROOT_BODY {
            return Err(BodyFailure::TooLarge(total as u64));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// The decompression failure, split the way the dispatch splits it.
enum Gunzip {
    /// The decoder could not read the body: the pin's logged 404.
    Corrupt,
    /// The decoded body passed the bound: the 413, reported.
    TooLarge,
}

fn gunzip(bytes: &[u8]) -> Result<Vec<u8>, Gunzip> {
    let mut decoded = Vec::new();
    if GzDecoder::new(bytes)
        .take((MAX_ROOT_BODY + 1) as u64)
        .read_to_end(&mut decoded)
        .is_err()
    {
        return Err(Gunzip::Corrupt);
    }
    if decoded.len() > MAX_ROOT_BODY {
        ferroan_diag::refuse(
            ferroan_diag::HTTP_POST_BODY,
            ferroan_diag::Kind::Hard,
            MAX_ROOT_BODY as u64,
            decoded.len() as u64,
            "/",
        );
        return Err(Gunzip::TooLarge);
    }
    Ok(decoded)
}

/// The refusal for a wire body that passed the bound, at the size that
/// breached it. The decompressed bound reports the decoded length at its own
/// site ([`gunzip`]), so the two never count one request twice.
fn refuse_root_body(observed: u64) {
    ferroan_diag::refuse(
        ferroan_diag::HTTP_POST_BODY,
        ferroan_diag::Kind::Hard,
        MAX_ROOT_BODY as u64,
        observed,
        "/",
    );
}

/// The refusal family's shape: the default content type and the closed
/// connection the non-2xx switch puts on the wire (`OSHttpServer/HttpResponse.cs`
/// 262, 286–288), with an empty body.
fn not_found() -> Response {
    typed(StatusCode::NOT_FOUND, DEFAULT_HTML, "")
}

fn bad_request() -> Response {
    typed(StatusCode::BAD_REQUEST, DEFAULT_HTML, "")
}

fn payload_too_large() -> Response {
    typed(StatusCode::PAYLOAD_TOO_LARGE, DEFAULT_HTML, "")
}

/// A reply with an explicit content type and the connection closed.
pub fn typed(status: StatusCode, content_type: &str, body: impl Into<Body>) -> Response {
    let mut response = Response::new(body.into());
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(content_type)
            .unwrap_or_else(|_| HeaderValue::from_static("text/plain")),
    );
    response
        .headers_mut()
        .insert(header::CONNECTION, HeaderValue::from_static("close"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt as _;

    /// The refusal counter the tests below must not move by accident, and the
    /// lock every test that touches it takes first: a delta assertion on a
    /// process-global counter is only sound where no concurrent test raises the
    /// same id. The lock is tokio's because a std guard held across an await
    /// point is a lint this workspace denies.
    static COUNTER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// A counted refusal's own metric line.
    fn refuse_hits() -> u64 {
        let prefix = "ferroan_limit_hits_total{limit=\"http.post-body\",action=\"refuse\"} ";
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// A method that answers a value, for the table's dispatch tests.
    fn echo(value: XmlValue) -> RootXmlRpcMethod {
        Arc::new(move |_call: RootCall| {
            let value = value.clone();
            Box::pin(async move { Ok(value) })
        })
    }

    /// A method whose handler throws: the `-32603` branch's case.
    fn throws(message: &'static str) -> RootXmlRpcMethod {
        Arc::new(move |_call: RootCall| {
            let message = message.to_string();
            Box::pin(async move { Err(message) })
        })
    }

    /// A chunk stream whose first chunk fails: the transport error a client that
    /// went away mid-request produces, and not a breach of the bound. `Send`
    /// because [`Body::from_stream`] asks for it, which is what lets the test
    /// below drive a real body and not a bare stream.
    fn failing() -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send {
        futures_util::stream::once(async {
            Err(std::io::Error::new(
                std::io::ErrorKind::ConnectionReset,
                "the client went away mid-body",
            ))
        })
    }

    /// One request through the merged router, with the peer the connect-info
    /// layer supplies in production.
    async fn call(
        dispatch: RootDispatch,
        method: &str,
        uri: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
        peer: SocketAddr,
    ) -> Answer {
        let mut builder = axum::http::Request::builder().method(method).uri(uri);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let request = builder.body(Body::from(body)).expect("request");
        let app = dispatch
            .into_router()
            .layer(axum::extract::connect_info::MockConnectInfo(peer));
        let response = app.oneshot(request).await.expect("service");
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let connection = response
            .headers()
            .get(header::CONNECTION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let cors = response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = axum::body::to_bytes(response.into_body(), 4_000_000)
            .await
            .expect("body")
            .to_vec();
        Answer {
            status,
            content_type: content_type.unwrap_or_default(),
            cors,
            connection,
            body,
        }
    }

    fn peer() -> SocketAddr {
        SocketAddr::from(([192, 0, 2, 10], 4711))
    }

    /// The XML-RPC call the arm parses: one param, a struct with `first`.
    fn method_call(name: &str) -> Vec<u8> {
        format!(
            "<?xml version=\"1.0\"?><methodCall><methodName>{name}</methodName>\
             <params><param><value><struct>\
             <member><name>first</name><value><string>F</string></value></member>\
             </struct></value></param></params></methodCall>"
        )
        .into_bytes()
    }

    /// The three arms the switch reaches, each by its content type, and the
    /// `default` arm's two entries: a type the switch does not name and no
    /// type at all.
    #[tokio::test]
    async fn the_switch_reaches_one_arm_per_content_type() {
        let dispatch = RootDispatch::new()
            .with_xml_rpc(table_with(
                "get_grid_info",
                echo(XmlValue::Text("grid".into())),
            ))
            .with_llsd(llsd_handler());

        // `application/llsd+xml` reaches the LLSD arm, not the XML-RPC table
        // the same dispatch also fills.
        let answer = call(
            dispatch.clone(),
            "POST",
            "/",
            &[("content-type", "application/llsd+xml")],
            br#"<llsd><map><key>first</key><string>F</string></map></llsd>"#.to_vec(),
            peer(),
        )
        .await;
        assert_eq!(answer.status, 200);
        assert_eq!(answer.content_type, "application/llsd+xml");
        assert!(!answer.body.is_empty(), "the LLSD arm answered");

        // The XML-RPC type reaches the table.
        let answer = call(
            dispatch.clone(),
            "POST",
            "/",
            &[("content-type", "text/xml")],
            method_call("get_grid_info"),
            peer(),
        )
        .await;
        assert_eq!(answer.status, 200);
        assert_eq!(answer.content_type, "text/xml");
        assert_eq!(answer.cors.as_deref(), Some("*"));
        assert_eq!(answer.connection.as_deref(), Some("close"));
        assert!(
            answer.text().contains("<string>grid</string>"),
            "the table's method answered: {}",
            answer.text()
        );

        // No content type at all is the `default` arm: the pin compares the
        // raw header and an absent one is the empty string.
        let answer = call(
            dispatch.clone(),
            "POST",
            "/",
            &[],
            method_call("get_grid_info"),
            peer(),
        )
        .await;
        assert_eq!(
            answer.status, 200,
            "a missing content type is the default arm"
        );

        // A type the switch does not name is the same arm.
        let answer = call(
            dispatch.clone(),
            "POST",
            "/",
            &[("content-type", "application/xml")],
            method_call("get_grid_info"),
            peer(),
        )
        .await;
        assert_eq!(answer.status, 200);

        // `application/json-rpc` with no registry is the recorded gap and not
        // the pin's `-32600`: the 404, empty.
        let answer = call(
            dispatch,
            "POST",
            "/",
            &[("content-type", "application/json-rpc")],
            br#"{"jsonrpc":"2.0","method":"avatar_notes_request","id":1}"#.to_vec(),
            peer(),
        )
        .await;
        assert_eq!(answer.status, 404);
        assert!(answer.body.is_empty());
    }

    /// A registry present is the JSON-RPC arm, and the content type the switch
    /// matched is the one the layer compares again — so the arm answers, not
    /// the 404 the login surface answers with no registry. The empty registry
    /// is the pin's own answer for a server no connector filled, which
    /// `fixtures/profiles/trust.json` records twice.
    #[tokio::test]
    async fn the_json_arm_answers_when_a_registry_is_present() {
        let answer = call(
            RootDispatch::new().with_json_rpc(JsonRpcRegistry::new()),
            "POST",
            "/",
            &[("content-type", "application/json-rpc")],
            br#"{"jsonrpc":"2.0","method":"avatar_notes_request","id":1}"#.to_vec(),
            peer(),
        )
        .await;
        assert_eq!(
            answer.status, 200,
            "the pin answers every JSON-RPC call 200"
        );
        assert_eq!(answer.content_type, "text/html; charset=UTF-8");
        let text = answer.text();
        assert!(
            text.contains("-32600") && text.contains("No handler defined for avatar_notes_request"),
            "the capture's unknown-method envelope: {text}"
        );

        // A name the registry holds is dispatched to, and a handler that
        // answers `false` with no code of its own is the `-32604` the pin's
        // catch answers (BaseHttpServer.cs 1471-1477).
        let mut registry = JsonRpcRegistry::new();
        registry.insert(
            "avatar_notes_request",
            Arc::new(|_osd, _response| Box::pin(std::future::ready(false))),
        );
        let text = call(
            RootDispatch::new().with_json_rpc(registry),
            "POST",
            "/",
            &[("content-type", "application/json-rpc")],
            br#"{"jsonrpc":"2.0","method":"avatar_notes_request","id":1}"#.to_vec(),
            peer(),
        )
        .await
        .text();
        assert!(
            text.contains("-32604"),
            "the handler's unspecified error: {text}"
        );
    }

    /// The table's rule is the pin's indexer, not `TryAdd`: the last
    /// registration wins, so a name two connectors register is answered by the
    /// second and the first's handler never runs.
    #[tokio::test]
    async fn the_last_registration_wins_on_a_repeated_method() {
        let mut first = RootTable::new();
        first.insert("login_to_simulator", echo(XmlValue::Text("first".into())));
        let mut second = RootTable::new();
        second.insert("login_to_simulator", echo(XmlValue::Text("second".into())));

        // The representation the indexer rule depends on, and the one part the
        // answer below cannot show: one entry per name however many connectors
        // wrote it. A table that appended rather than overwrote would still
        // answer "second" and would be a log of registrations, not the pin's
        // one dictionary.
        let mut merged = RootTable::new();
        merged.extend(first.clone());
        merged.extend(second.clone());
        assert_eq!(
            merged.len(),
            1,
            "two registrations of one name leave one entry"
        );

        let dispatch = RootDispatch::new().with_xml_rpc(first).with_xml_rpc(second);
        let text = call(
            dispatch,
            "POST",
            "/",
            &[("content-type", "text/xml")],
            method_call("login_to_simulator"),
            peer(),
        )
        .await
        .text();
        assert!(
            text.contains("<string>second</string>"),
            "the later connector's handler answered: {text}"
        );
        assert!(
            !text.contains("first"),
            "the earlier handler must not answer: {text}"
        );
    }

    /// An unknown method is the `-32601` fault with **no** CORS header, and the
    /// handler's throw is the `-32603` fault **with** it — the two branches the
    /// capture tells apart.
    #[tokio::test]
    async fn the_unknown_method_and_the_handler_throw_are_told_apart() {
        let mut table = RootTable::new();
        table.insert("boom", throws("the handler threw"));
        let dispatch = RootDispatch::new().with_xml_rpc(table);

        let answer = call(
            dispatch.clone(),
            "POST",
            "/",
            &[("content-type", "text/xml")],
            method_call("nobody_registered_this"),
            peer(),
        )
        .await;
        assert_eq!(answer.status, 200);
        let text = answer.text();
        assert!(
            text.contains("-32601") && text.contains("nobody_registered_this"),
            "the method-not-found fault: {text}"
        );
        assert_eq!(
            answer.cors, None,
            "the not-found branch carries no CORS header"
        );

        let answer = call(
            dispatch,
            "POST",
            "/",
            &[("content-type", "text/xml")],
            method_call("boom"),
            peer(),
        )
        .await;
        assert_eq!(answer.status, 200);
        let text = answer.text();
        assert!(
            text.contains("-32603")
                && text.contains("192.0.2.10")
                && text.contains("the handler threw"),
            "the handler-fault branch names the connection's own address: {text}"
        );
        assert_eq!(
            answer.cors.as_deref(),
            Some("*"),
            "the found branch carries it"
        );
    }

    /// The four cases the merged root owes the pin: the empty stream, a body
    /// that is not XML-RPC, a whitespace method name and a gzip body that is
    /// not gzip are each the 404 with the refusal family's shape.
    #[tokio::test]
    async fn the_unparseable_bodies_are_the_404s_the_capture_records() {
        let dispatch = RootDispatch::new().with_xml_rpc(table_with(
            "get_grid_info",
            echo(XmlValue::Text("grid".into())),
        ));

        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("the empty stream", Vec::new()),
            (
                "a body that is not xml rpc",
                b"not xml at all".to_vec(),
            ),
            (
                "a blank method name",
                b"<?xml version=\"1.0\"?><methodCall><methodName>   </methodName><params/></methodCall>"
                    .to_vec(),
            ),
            (
                "a gzip body that is not gzip",
                vec![0x1f, 0x8b, 0x00, 0x00],
            ),
        ];
        for (name, body) in cases {
            let answer = call(
                dispatch.clone(),
                "POST",
                "/",
                &[("content-type", "text/xml"), ("content-encoding", "gzip")],
                body,
                peer(),
            )
            .await;
            assert_eq!(answer.status, 404, "{name} is the 404");
            assert_eq!(
                answer.content_type, DEFAULT_HTML,
                "{name} carries the default"
            );
            assert_eq!(answer.connection.as_deref(), Some("close"), "{name} closes");
            assert_eq!(answer.cors, None, "{name} carries no CORS header");
            assert!(answer.body.is_empty(), "{name} answers no body");
        }
    }

    /// A body past the bound is the 413 with its counted refusal under
    /// `http.post-body`, and a stream that failed is the 500 with **no**
    /// refusal: the two the read tells apart and the counter must show.
    #[tokio::test]
    async fn the_bound_reports_once_and_a_stream_failure_reports_never() {
        let _counter = COUNTER.lock().await;
        let dispatch =
            RootDispatch::new().with_xml_rpc(table_with("get_grid_info", echo(XmlValue::Nil)));
        let before = refuse_hits();

        let answer = call(
            dispatch.clone(),
            "POST",
            "/",
            &[("content-type", "text/xml")],
            vec![b'A'; MAX_ROOT_BODY + 1],
            peer(),
        )
        .await;
        assert_eq!(answer.status, 413);
        assert_eq!(answer.content_type, DEFAULT_HTML);
        assert_eq!(answer.connection.as_deref(), Some("close"));
        assert_eq!(refuse_hits(), before + 1, "the breach is counted once");

        // Driven through a real `axum::body::Body` and not a bare stream, so
        // what is proved is the router's own path and not this function's:
        // axum's router boxes hyper's request body with `Body::new`, whose
        // `B::Error: Into<BoxError>` bound keeps the error, `Body`'s error type
        // is `axum_core::Error` and not `Infall`, and the data stream's
        // `poll_next` propagates a frame error with a `?`. A transport failure
        // therefore reaches `read_root_body` as an `Err` and not as a clean
        // close, and a close would answer the 404 the empty stream answers and
        // not the 500 — an answer no assertion below could tell apart if the
        // drive stopped at the bare stream.
        let failure = read_root_body(Body::from_stream(failing()).into_data_stream())
            .await
            .expect_err("the stream failed");
        assert!(matches!(failure, BodyFailure::Failed), "{failure:?}");
        assert_eq!(
            body_answer(failure).status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(
            refuse_hits(),
            before + 1,
            "a stream failure is not a breach"
        );
    }

    /// A dispatch with no arm mounts no route: the listener's own 404, which is
    /// what this build answered before the merge when no root-serving section
    /// was selected.
    #[tokio::test]
    async fn an_empty_dispatch_owns_no_path() {
        assert!(RootDispatch::new().is_empty());
        // A table with nothing in it is still no arm, so the dispatch mounts
        // nothing and the listener's own 404 answers.
        assert!(
            RootDispatch::new()
                .with_xml_rpc(RootTable::new())
                .is_empty()
        );
        assert!(
            !RootDispatch::new()
                .with_xml_rpc(table_with(
                    "x",
                    Arc::new(|_call: RootCall| {
                        Box::pin(std::future::ready(Ok(XmlValue::Text("v".into()))))
                    })
                ))
                .is_empty()
        );

        let router = RootDispatch::new().into_router();
        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/")
            .body(Body::from(Vec::new()))
            .expect("request");
        let response = router
            .layer(axum::extract::connect_info::MockConnectInfo(peer()))
            .oneshot(request)
            .await
            .expect("service");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    /// One request's answer: the status, the content type, the CORS header,
    /// the connection header and the body bytes.
    struct Answer {
        status: u16,
        content_type: String,
        cors: Option<String>,
        connection: Option<String>,
        body: Vec<u8>,
    }

    impl Answer {
        fn text(&self) -> String {
            String::from_utf8_lossy(&self.body).to_string()
        }
    }

    fn table_with(name: &str, handler: RootXmlRpcMethod) -> RootTable {
        let mut table = RootTable::new();
        table.insert(name, handler);
        table
    }

    /// The LLSD arm's handler: it answers whatever the request carried.
    fn llsd_handler() -> RootLlsdMethod {
        Arc::new(|_request: &Llsd, _peer: SocketAddr| {
            Box::pin(std::future::ready(Ok(Llsd::new_map())))
                as Pin<Box<dyn Future<Output = Result<Llsd, String>> + Send>>
        })
    }
}
