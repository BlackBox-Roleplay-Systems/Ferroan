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
//! whatever the document parsed to. The other outcomes are the pin's, with the
//! divergences [D194](../../../docs/DECISIONS.md), [D218](../../../docs/DECISIONS.md)
//! and [D219](../../../docs/DECISIONS.md) record: an `<i4>` the pin's
//! deserializer refuses at a position the shared parser reads no number from,
//! or reads no members from at all, answers a quote here rather than the pin's
//! 404, and the refusal's comment below carries the measurements:
//!
//! - a body that does not deserialize, a stream that cannot be read at all, and
//!   a null or whitespace method name, are 404 with no body (1313–1349);
//! - a method name the dictionary does not hold is a `-32601` fault under 200
//!   (1399–1404), and carries no `Access-Control-Allow-Origin`: 1395's
//!   `AddHeader` is the last statement of the `if (methodWasFound)` block, so
//!   the header goes out with an answered handler and not with the `else`'s
//!   fault or with either 404;
//! - a handler's reply is 200, `text/xml`, `Access-Control-Allow-Origin: *`
//!   and `KeepAlive = false` (1395, 1419–1421).
//!
//! Two further divergences are in the shape of the request rather than in its
//! numbers, and both are deferrals rather than fixes: a path carrying a trailing
//! slash matches no route here, because axum does not normalize it, while the pin
//! trims it at 704 and reaches `processPHP` ([D218](../../../docs/DECISIONS.md)); and
//! a `Content-Encoding` posted twice inflates here, because `is_gzip` reads the
//! first value, while the pin's own parser adds one value per header line and 1295's
//! exact comparison refuses the joined one
//! ([D219](../../../docs/DECISIONS.md)). Each is pinned by a named departure in
//! `tests/currency_endpoints.rs`.
//!
//! The pin's 400 branch (1301–1311) fires only when constructing the
//! `GZipStream` throws, which for a request whose body stream exists it does
//! not: a corrupt gzip body fails inside the deserialization's `try` and is
//! the 404 above. Ferroan has no 400 path here for the same reason, and records
//! the reading in [docs/found/Q709.md](../../../docs/found/Q709.md).
//!
//! A gzip body is inflated under the same bound as a plain one, because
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

use crate::config::RegionConfig;
use crate::simulation::SimulationState;
use crate::xmlrpc::{self, Written, XmlValue};

/// Whether the caller asked for a gzip body, on either header the pin reads
/// (1295): `Content-Encoding` or `X-Content-Encoding`, each compared to
/// `gzip` exactly, with no token list and no quality value. The money oracle
/// `Require`s the pin's comparison line and the `GZipStream` line beside it
/// (1298); it cannot drive `HandleXmlRpcRequests` itself, so
/// `currency_endpoints.rs` measures the header variants on this side.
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
        // A body past the bound is the one refusal Ferroan adds, reported under
        // `xmlrpc.body-bytes` with the bound plus one as the observed value.
        Err(ferroan_http::HttpError::Limit { .. }) => return refused(route),
        // Anything else is a stream that could not be read at all. The pin's own
        // `StreamReader` throws inside the deserialization's `try` (1313–1327),
        // leaves the request null and answers 404 at 1336–1341, so this is the
        // 404 and not a bound: reporting a limit id for a broken connection
        // would put a size readout on a read that never reached one.
        Err(_) => return not_found(),
    };
    let decoded = if gzip {
        match inflate(&bytes, route) {
            Ok(decoded) => decoded,
            // `inflate` charged the bound and reported it itself, with the
            // decoded length as the observed value, so this answers without a
            // second report.
            Err(Inflate::Over) => return too_large(),
            // A body that will not inflate did not deserialize, which is the
            // 404 at 1336–1341.
            Err(Inflate::Corrupt) => return not_found(),
        }
    } else {
        bytes.to_vec()
    };
    let call = match xmlrpc::parse_call(&decoded) {
        Ok(call) => call,
        // `parse_call` charges two bounds and reports either itself, under the
        // route its own reader names (`xmlrpc`), so this arm answers without a
        // second report. The body one cannot fire after `read_body` above,
        // which stops at the same cap; the value one can, on a member name or
        // text past `xmlrpc.value-bytes` inside a body under the body cap.
        Err(xmlrpc::XmlRpcError::Bound(_)) => return too_large(),
        // 1313–1327: a document the deserializer refuses leaves the request
        // null, and 1336–1341 answers 404 with no body. A repeated member name
        // is in that set, measured twice: `deserialize-duplicate-member` in
        // `fixtures/money/currency.txt` records the deserializer throwing
        // `ArgumentException` on one, as Q568's `queue-duplicate-int-value`
        // measured before it, and `read_members` refuses the same document
        // here rather than choosing an end.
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
    // where the pin answers 404. `parse_call` reads the first parameter's
    // `<struct>` alone and discards the rest, so an integer past `Int32` at a
    // position past it — in a second `<param>`, or in a first parameter that is
    // not a struct — is read by neither the parser nor this refusal, and the
    // document answers the quote its first parameter earns;
    // `deserialize-second-param-overflow` and `deserialize-non-struct-param-overflow`
    // measure the pin's whole-document failure at those two positions. The fix
    // is a distinct value shape in Q568's `parse_value`, which that row left
    // unchanged, so the divergences are pinned by named departures in
    // `currency_endpoints.rs` and recorded in [D194](../../../docs/DECISIONS.md)
    // and [docs/found/Q709.md](../../../docs/found/Q709.md).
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
/// path: 1337–1340 and 1345–1348 return before 1421's `text/xml`, and the 413
/// is Ferroan's own. A status with headers and no body is also what the region
/// answers elsewhere (`region_scripts.rs` 693, `rez_drive.rs` 483).
fn too_large() -> Response {
    refusal(StatusCode::PAYLOAD_TOO_LARGE)
}

/// 404 with no body, as 1337–1340 and 1345–1348 answer.
fn not_found() -> Response {
    refusal(StatusCode::NOT_FOUND)
}

/// One refusal: the status, the closed connection, and no body.
///
/// The closed connection is the pin's on every one of these outcomes, not only
/// on the answered path. `KeepAlive = false` appears four times in
/// `HandleXmlRpcRequests`: 1309 in the 400 branch, **1339 and 1347 inside the
/// two 404 arms before their `return`**, and 1420 after the if/else. The two
/// 404s therefore skip 1419–1421's content type and 1395's CORS header and set
/// the connection themselves, which is the whole of the header set
/// `refusal` writes.
fn refusal(status: StatusCode) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
    (status, headers).into_response()
}

/// The two things a registered money module does to a Ferroan region at
/// startup, in one function so that one test drives both (Q709).
///
/// `SampleMoneyModule.AddRegion` (149–150) puts the two paths on the region's
/// default HTTP server, and `RegionLoaded` (177–190) publishes the
/// `currency-base-uri` feature. Ferroan has no per-region module lifecycle to
/// hang those on — one process is one region, and the router is built once — so
/// `serve` calls this once and this is the whole of the wiring. A test that
/// drives it covers both lines: deleting either inside this function reddens
/// `the_startup_wiring_serves_the_paths_and_publishes_the_key`, and the only
/// line left outside a test is `serve`'s single call to it.
pub fn attach(app: Router, config: &RegionConfig, simulation: &SimulationState) -> Router {
    publish_currency_base_uri(config, simulation);
    app.merge(routes(config.money.enabled))
}

/// `SampleMoneyModule.RegionLoaded` (177–190): the money module publishes the
/// region's own server URI as the `currency-base-uri` extra feature, unless the
/// region's config supplies an economy URL or another module published the key
/// first (Q709). The decision is [`ferroan_scene::money::currency_base_uri`];
/// this is the call `serve` makes once at startup, the write it answers with,
/// and the log line the pin's module leaves silent.
///
/// It lives here rather than in `main.rs` so a test drives the function the
/// binary calls and reads the map back, rather than reading the decision as a
/// pure function and leaving the wiring to the eye.
///
/// The decision and the write take the features lock in two acquisitions, as
/// the pin's check (`TryGetOpenSimExtraFeature`, 186–187) and its write
/// (`AddOpenSimExtraFeature`, 188) each take the features module's lock.
/// `serve` is the only caller and runs it once at startup, so no two
/// publications race; a second call leaves what the first published, as the
/// test below asserts, and one lock across both would make Ferroan atomic
/// where the pin is not.
///
/// The guard's source is the region's own config, not a grid reply: the pin
/// builds `SceneGridInfo` from it (`Scene.cs` 948, `new GridInfo(config,
/// RegionInfo.ServerURI)`), and `GridInfo` reads `economy` from `[Economy]`,
/// then `[GridInfo]`, the later section overwriting (`GridInfo.cs` 507,
/// `Util.cs` 2135–2173). `RegionConfig::grid_economy_url` carries that read,
/// and a region whose ini sets the URL publishes no key: the wiring test below
/// drives it over a real config, the oracle's `feature-grid-economy-url` case
/// measures the guard over the decision, and the oracle's `=== economy` block
/// measures the config read itself. The pin refuses startup when a set URL has
/// an invalid or unresolvable host (`GridInfo.cs` 508–516); Ferroan does not
/// validate the URL here, and docs/found/Q709.md records that divergence.
/// `Scene.AllModulesLoaded` (1374–1378), which publishes the grid's own
/// economy URL when the key is free, runs after every module's `RegionLoaded`
/// and is not this row.
pub fn publish_currency_base_uri(config: &RegionConfig, simulation: &SimulationState) {
    let features = simulation.features();
    let published = {
        let guard = features.lock().unwrap_or_else(|poison| poison.into_inner());
        money::currency_base_uri(
            config.money.enabled,
            config.grid_economy_url.as_deref(),
            &config.server_uri,
            &guard,
        )
    };
    let Some(uri) = published else {
        return;
    };
    features
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .add_open_sim_extra_feature(money::CURRENCY_BASE_URI, uri.as_str());
    tracing::info!(
        "ferroan-region: published simulator feature {} {uri}",
        money::CURRENCY_BASE_URI
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_client::CapsRegistry;
    use tokio::sync::mpsc;

    /// One region over the shipped defaults, with an `[Economy]` section the
    /// caller chooses. The shape is the one `config.rs`'s own tests build.
    fn region_config(economy: &str) -> RegionConfig {
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:9000\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:9000\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:9000\n\
             [Map]\nGenerateMaptiles=false\n{economy}"
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000002\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        RegionConfig::from_configs(&server, &regions).unwrap()
    }

    fn state(config: &RegionConfig) -> SimulationState {
        let caps = CapsRegistry::new("http://127.0.0.1:9000").unwrap();
        let (sender, _receiver) = mpsc::channel(1);
        SimulationState::new(config, caps, sender)
    }

    /// The published value read back the way the pin reads it, or `None` when
    /// the map holds no key. The store holds an `Llsd` (Q918 widened it to the
    /// pin's `OSD` typing), and the pin's caller does `AsString()` on the value
    /// `TryGetOpenSimExtraFeature` hands back, so `to_string_value` is the
    /// conversion and a writer's string survives it unchanged.
    fn published(simulation: &SimulationState) -> Option<String> {
        simulation
            .features()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .try_get_open_sim_extra_feature(money::CURRENCY_BASE_URI)
            .map(ferroan_llsd::Llsd::to_string_value)
    }

    /// The startup call writes the key the shipped module publishes, and reads
    /// the two config fields the pin's `RegionLoaded` reads: `m_enabled` and
    /// `scene.RegionInfo.ServerURI` (141, 179–180, 188).
    #[tokio::test]
    async fn the_startup_publication_writes_the_key_into_the_regions_features() {
        let config = region_config("");
        assert!(
            config.money.enabled,
            "the shipped section registers the module"
        );
        let simulation = state(&config);
        assert_eq!(published(&simulation), None, "a fresh region holds no key");
        publish_currency_base_uri(&config, &simulation);
        // `config.rs` 500 builds the URI the pin's `RegionInfo.ServerURI`
        // getter builds, trailing slash included, so the published value is
        // that URI and not a second slash appended to it.
        assert_eq!(
            published(&simulation).as_deref(),
            Some("http://127.0.0.1:9000/")
        );
        assert_eq!(config.server_uri, "http://127.0.0.1:9000/");
        // A second call leaves what the first published, as 186–187 does.
        publish_currency_base_uri(&config, &simulation);
        assert_eq!(
            published(&simulation).as_deref(),
            Some("http://127.0.0.1:9000/")
        );
    }

    /// A region whose `[Economy]` names another module publishes nothing, as
    /// 179–180 returns before the write.
    #[tokio::test]
    async fn a_module_named_elsewhere_publishes_no_key() {
        let config = region_config("[Economy]\nEconomyModule = None\n");
        assert!(!config.money.enabled);
        let simulation = state(&config);
        publish_currency_base_uri(&config, &simulation);
        assert_eq!(published(&simulation), None);
    }

    /// A region whose ini sets the economy URL publishes nothing: the pin's
    /// guard at 181–182 returns when `SceneGridInfo.EconomyURL` is non-empty,
    /// and that `SceneGridInfo` is built from the region's own config
    /// (`Scene.cs` 948), its `EconomyURL` read from `economy` in `[Economy]`
    /// then `[GridInfo]` (`GridInfo.cs` 507). A wiring that passed `None`, as
    /// this function did before the review fix, publishes the server URI here
    /// and turns this test red.
    #[tokio::test]
    async fn a_configured_economy_url_leaves_the_map_empty() {
        let config = region_config("[Economy]\neconomy = http://economy.example/\n");
        assert_eq!(
            config.grid_economy_url.as_deref(),
            Some("http://economy.example/")
        );
        let simulation = state(&config);
        publish_currency_base_uri(&config, &simulation);
        assert_eq!(published(&simulation), None);
        // A second call leaves the map empty, as it leaves what the first
        // published when there is no URL.
        publish_currency_base_uri(&config, &simulation);
        assert_eq!(published(&simulation), None);
    }

    /// `[GridInfo]`'s economy key overrides `[Economy]`'s — the later section
    /// wins (`Util.cs` 2154–2173) — and either way the guard sees a non-empty
    /// URL and publishes nothing.
    #[tokio::test]
    async fn a_gridinfo_economy_url_overrides_the_economy_section() {
        let config = region_config(
            "[Economy]\neconomy = http://economy.example/\n\
             [GridInfo]\neconomy = http://gridinfo.example/\n",
        );
        assert_eq!(
            config.grid_economy_url.as_deref(),
            Some("http://gridinfo.example/")
        );
        let simulation = state(&config);
        publish_currency_base_uri(&config, &simulation);
        assert_eq!(published(&simulation), None);
    }

    /// An empty economy value is not a URL: the pin's `IsNullOrEmpty` at 181
    /// lets the module publish anyway, so the resolver must read `economy =`
    /// as `Some("")` rather than dropping the key, and the guard must treat
    /// the empty string as no URL.
    #[tokio::test]
    async fn an_empty_economy_value_publishes_anyway() {
        let config = region_config("[Economy]\neconomy =\n");
        assert_eq!(config.grid_economy_url.as_deref(), Some(""));
        let simulation = state(&config);
        publish_currency_base_uri(&config, &simulation);
        assert_eq!(
            published(&simulation).as_deref(),
            Some("http://127.0.0.1:9000/")
        );
    }

    /// A quote carrying `currencyBuy` 5, the shape `fixtures/money/currency.txt`
    /// records for `quote-int`.
    const QUOTE: &str = concat!(
        "<?xml version=\"1.0\"?><methodCall><methodName>getCurrencyQuote</methodName>",
        "<params><param><value><struct>",
        "<member><name>currencyBuy</name><value><i4>5</i4></value></member>",
        "</struct></value></param></params></methodCall>",
    );

    /// A serving task that stops with the test that started it.
    ///
    /// Dropping a `JoinHandle` detaches its task rather than cancelling it, so a
    /// helper that spawns a listener and throws the handle away leaves it
    /// serving for the rest of the test process. Holding the handle in a guard
    /// whose `Drop` aborts the task makes the test's own scope the bound on the
    /// work it started.
    ///
    /// `tests/currency_endpoints.rs` carries the same guard under the same name
    /// and the two are not shared: a `#[cfg(test)]` module of the library is not
    /// visible to the crate's integration tests, so they are separate
    /// compilation units and neither can import the other's helper.
    struct Server(tokio::task::JoinHandle<()>);

    impl Drop for Server {
        fn drop(&mut self) {
            self.0.abort();
        }
    }

    /// A listener serving `attach` over one region, its base URL, and the guard
    /// that aborts the serving task when the test that called this ends.
    async fn serving(config: &RegionConfig, simulation: &SimulationState) -> (String, Server) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = attach(Router::new(), config, simulation);
        let handle = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (base, Server(handle))
    }

    /// The wiring `serve` calls, driven end to end: both paths answer a
    /// registered region and the feature map holds the published key. Deleting
    /// either line inside `attach` reddens this, which is what the two separate
    /// tests above cannot show.
    #[tokio::test]
    async fn the_startup_wiring_serves_the_paths_and_publishes_the_key() {
        let config = region_config("");
        let simulation = state(&config);
        let (base, _server) = serving(&config, &simulation).await;
        for path in [money::CURRENCY_PATH, money::LAND_TOOL_PATH] {
            let response = reqwest::Client::new()
                .post(format!("{base}{path}"))
                .body(QUOTE)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::OK, "{path}");
            let text = response.text().await.unwrap();
            assert!(!text.contains("<fault>"), "{path} answered a fault: {text}");
            assert!(text.contains("<i4>5</i4>"), "{path} answered {text}");
        }
        assert_eq!(
            published(&simulation).as_deref(),
            Some("http://127.0.0.1:9000/"),
            "the one call that served the paths published the key too"
        );
    }

    /// An unregistered module serves neither path and publishes nothing: the
    /// router holds no route for either, and 179–180 returns before the write.
    #[tokio::test]
    async fn the_startup_wiring_of_a_module_named_elsewhere_serves_neither_path() {
        let config = region_config("[Economy]\nEconomyModule = None\n");
        let simulation = state(&config);
        let (base, _server) = serving(&config, &simulation).await;
        let response = reqwest::Client::new()
            .post(format!("{base}{}", money::CURRENCY_PATH))
            .body(QUOTE)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
        assert_eq!(published(&simulation), None);
    }
}
