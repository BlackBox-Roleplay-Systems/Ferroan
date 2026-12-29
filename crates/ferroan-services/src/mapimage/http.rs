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
//   Source/OpenSim.Server.Handlers/Map/MapAddServerConnector.cs
//     (MapAddServiceConnector 46–82, MapServerPostHandler 84–184)
//   Source/OpenSim.Server.Handlers/Map/MapGetServerConnector.cs
//     (MapGetServiceConnector 43–67, MapServerGetHandler 69–147)
//   Source/OpenSim.Server.Handlers/Map/MapRemoveServerConnector.cs
//     (MapRemoveServiceConnector 46–81, MapServerRemoveHandler 83–165)
//   Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs
//     (HandleRequest 605–919, the stream match 1026–1048, the simple match
//     1111–1130, the LLSD tail 1523–1580, SendHTML404 1961–1966, the
//     default 404 page 2192–2194)
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpResponse.cs
//     (DefaultContentType 10)
//   Source/OpenSim.Framework.Servers.HttpServer/BaseRequestHandler.cs
//     (the ContentType default 36–38)
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleStreamHandler.cs
//     (the auth refusal 74–110)
//   Source/OpenSim.Framework/ServiceAuth/ServiceAuth.cs (Create 35–80)
//   Source/OpenSim.Framework/ServiceAuth/DisallowLlHttpRequest.cs (34–70)
//   Source/OpenSim.Framework/Util.cs (RegionToWorldLoc 450, TrimEndSlash
//     2818–2825, sucessResultSuccess 778, ResultFailureMessage 780–789)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The three map connectors as one fallback router over Robust's port.
//!
//! The dispatch runs in the order `BaseHttpServer.HandleRequest` runs it:
//! the OPTIONS CORS branch, the root branch, `Util.TrimEndSlash`, the two
//! simple handlers on their exact paths (any method — a GET to `/map` lands
//! in the add handler, as the recording shows), then the `GET:/map` prefix
//! match, and finally the content-type tail the pin runs when no handler
//! took the request. What the pin answers from an empty server — the knomes
//! 404, the LLSD arms' empty 404, the default arm's empty 200 — this router
//! answers from its own tail, because in Robust the other services own their
//! paths as routes and only unmatched requests reach the fallback.
//!
//! The port bounds what the pin leaves unbounded, each with its limit id
//! under `docs/limits/`: the form body (`mapimage.post-body`), the decoded
//! upload (`mapimage.data-bytes`), the tile coordinate span
//! (`mapimage.coords`), and the GET handler's wait (`mapimage.get-wait`).
//! The coordinate bound is the one recorded deviation: the pin accepts
//! `X=2147483647` and writes it into a file name, and the port refuses it
//! (`docs/found/Q30.md`).

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::extract::connect_info::ConnectInfo;
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ferroan_config::Config;
use ferroan_diag::{
    Kind, MAPIMAGE_COORDS, MAPIMAGE_DATA_BYTES, MAPIMAGE_GET_WAIT, MAPIMAGE_POST_BODY,
};
use ferroan_http::{Field, HTTP_404, MAX_FIELDS, parse_query_string_limited};
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;

use crate::connector;
use crate::dotnet::{convert_i32, parse_i32, parse_uuid, parse_uuid_ctor};
use crate::grid::{GridService, SystemClock};
use crate::login::adapter::endpoint_of;
use crate::regions::RegionStore;

use super::service::{MapImageService, ServiceError};
use super::zoom::ZoomQueue;

/// The pin's section, and the three connector module strings Robust's lists
/// name them by (`GridServer.ini.example` 125–126 carries the add and get
/// ones; the remove connector is not in the shipped example). `ferroan-robust`'s
/// service table (`plan.rs`) reads these four to give the three connectors
/// their rows in the one walk every other connector takes.
pub const SECTION: &str = "MapImageService";
pub const ADD_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:MapAddServiceConnector";
pub const REMOVE_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:MapRemoveServiceConnector";
pub const GET_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:MapGetServiceConnector";

/// The pin's wire default content type (`HttpResponse.cs` 10), which carries
/// no space after the semicolon. The fixtures record .NET's normalized
/// spelling of it; the wire bytes are these.
const DEFAULT_HTML: &str = "text/html;charset=UTF-8";
/// The stream handler's preset (`BaseRequestHandler.cs` 36–38), which the
/// GET handler keeps when no branch overrides it.
const XML_PRESET: &str = "application/xml";

/// `Util.sucessResultSuccess` (Util.cs 778 — the pin's own spelling), the
/// document every accepted upload and remove answers with.
const SUCCESS_XML: &str =
    "<?xml version =\"1.0\"?><ServerResponse><Result>Success</Result></ServerResponse>";

/// `mapimage.post-body`: the whole form body, before parsing. The upload's
/// base64 alone may run to `mapimage.data-bytes`, and the body carries the
/// other fields around it.
const POST_BODY_CAP: usize = 25_000_000;
/// `mapimage.data-bytes`: the decoded upload.
const DATA_CAP: usize = 6_000_000;
/// The pin's floor: fewer than ten decoded bytes is a "Bad request." rather
/// than something the image decoder ever sees.
const MIN_DATA_BYTES: usize = 10;
/// `mapimage.coords`: the tile coordinate span the port accepts. The pin
/// takes any `Int32` and writes it into a file name; 2^23 covers every
/// coordinate the recording uses except the extreme upload the bound exists
/// to refuse.
const MAX_COORD: i64 = 8_388_608;
/// The pin's `Monitor.TryEnter(ev, 5000)` fuse on the GET handler
/// (`MapGetServerConnector.cs` 84).
const GET_WAIT: Duration = Duration::from_millis(5000);

#[derive(Debug, thiserror::Error)]
pub enum MapImageError {
    #[error("{0}")]
    Config(String),
}

pub struct MapImageHttp {
    inner: Arc<Inner>,
}

struct Inner {
    service: Arc<MapImageService>,
    grid: Option<Arc<GridService<dyn RegionStore, SystemClock>>>,
    reject_shard_header: bool,
    serve_add: bool,
    serve_remove: bool,
    serve_get: bool,
    /// The pin's static `MapServerGetHandler.ev`: one GET at a time, waited
    /// for with the pin's fuse.
    get_lock: AsyncMutex<()>,
}

impl MapImageHttp {
    /// A test constructor: all three connectors served, the given shard gate.
    pub fn new(
        service: Arc<MapImageService>,
        grid: Option<Arc<GridService<dyn RegionStore, SystemClock>>>,
        reject_shard_header: bool,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                service,
                grid,
                reject_shard_header,
                serve_add: true,
                serve_remove: true,
                serve_get: true,
                get_lock: AsyncMutex::new(()),
            }),
        }
    }

    /// The three connector constructors (`MapAddServerConnector.cs` 46–82
    /// and its two siblings): the section must exist, `LocalServiceModule`
    /// must be present — the pin loads the service from it, this build serves
    /// it in-process — and `HasProxy` is read the way the pin reads it, whose
    /// `GetBoolean` throws on an unparseable value even though the stored
    /// flag is never read afterwards. The grid check needs the process's
    /// `GridService`; Robust shares its handle, where the pin loads its own
    /// from the `GridService` key's plugin path.
    pub async fn open(
        config: &Config,
        listen_port: u16,
        grid: Option<Arc<GridService<dyn RegionStore, SystemClock>>>,
    ) -> Result<Self, MapImageError> {
        if !config.section_names().any(|name| name == SECTION) {
            return Err(MapImageError::Config(format!(
                "No section {SECTION} in config file"
            )));
        }
        let serve_add = one_selected(config, ADD_CONNECTOR, listen_port)?;
        let serve_remove = one_selected(config, REMOVE_CONNECTOR, listen_port)?;
        let serve_get = one_selected(config, GET_CONNECTOR, listen_port)?;
        connector::nonempty(config, SECTION, "LocalServiceModule")
            .ok_or_else(|| MapImageError::Config("No LocalServiceModule in config file".into()))?;
        connector::config_bool(config, SECTION, "HasProxy", false)
            .map_err(MapImageError::Config)?;
        connector::require_http(config).map_err(MapImageError::Config)?;
        connector::require_no_auth(config, SECTION).map_err(MapImageError::Config)?;
        let reject_shard_header =
            connector::reject_shard_header(config, SECTION).map_err(MapImageError::Config)?;
        let grid_on = connector::nonempty(config, SECTION, "GridService").is_some();
        if grid_on && grid.is_none() {
            return Err(MapImageError::Config(
                "the map image grid check needs the GridService service in this process".into(),
            ));
        }
        tracing::info!(
            "mapimage: GridService check is {}",
            if grid_on { "ON" } else { "OFF" }
        );
        // `MapImageService`'s constructor reads `TilesStoragePath` with the
        // pin's `"maptiles"` default; an empty value here falls back the way
        // a missing one does (`docs/found/Q30.md`).
        let tiles_path = connector::nonempty(config, SECTION, "TilesStoragePath")
            .map_or_else(|| PathBuf::from("maptiles"), PathBuf::from);
        let service = MapImageService::new(tiles_path, ZoomQueue::PIN_FUSE);
        Ok(Self {
            inner: Arc::new(Inner {
                service,
                grid: grid_on.then_some(grid).flatten(),
                reject_shard_header,
                serve_add,
                serve_remove,
                serve_get,
                get_lock: AsyncMutex::new(()),
            }),
        })
    }

    /// The whole router as one fallback: every request this port receives
    /// that no other service's route claimed arrives here, in the pin's
    /// dispatch order.
    pub fn into_router(self) -> Router {
        Router::new().fallback(dispatch).with_state(self.inner)
    }
}

fn one_selected(config: &Config, module: &str, listen_port: u16) -> Result<bool, MapImageError> {
    // Q821's plan reads the three rows through the shared `selected`; this
    // applies the same rule to the one port `open` is given: an entry naming
    // another port is not served here, and one naming none folds onto this
    // port.
    let selection =
        connector::selected(config, SECTION, module, listen_port).map_err(MapImageError::Config)?;
    Ok(matches!(
        selection,
        connector::Selection::Serve { port, .. } if port == listen_port
    ))
}

async fn dispatch(
    State(inner): State<Arc<Inner>>,
    ConnectInfo(caller): ConnectInfo<SocketAddr>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Body,
) -> Response {
    // The OPTIONS branch runs before any handler and answers every path
    // (`BaseHttpServer.cs` 622–639).
    if method == Method::OPTIONS {
        return cors();
    }
    let raw = uri.path();
    if raw == "/" {
        // The pin's root branch (641+): the map server registers no root
        // handler, so every content type it can reach answers an empty 404.
        // The recording has no root step; this is the documented
        // approximation (`docs/found/Q30.md`).
        return empty_html(StatusCode::NOT_FOUND);
    }
    let path = trim_end_slash(raw);
    // The simple handlers match their exact path on any method, before the
    // stream match — a GET to `/map` lands in the add handler, as the
    // recorded "get /map exact" and "get trailing slash" steps show.
    if inner.serve_add && path == "/map" {
        if let Some(response) = shard_refusal(&inner, &headers) {
            return response;
        }
        return handle_add(&inner, caller.ip(), body).await;
    }
    if inner.serve_remove && path == "/removemap" {
        if let Some(response) = shard_refusal(&inner, &headers) {
            return response;
        }
        return handle_remove(&inner, caller.ip(), body).await;
    }
    // The stream match is a pure prefix with no segment boundary: the
    // recorded "get prefix quirk" step shows `/mapping/whatever` answering
    // the water tile from the `GET:/map` handler.
    if inner.serve_get && method == Method::GET && path.starts_with("/map") {
        return handle_get(&inner, path).await;
    }
    tail(&headers)
}

/// `DisallowLlHttpRequest` (added by `ServiceAuth.Create` whenever
/// `AllowllHTTPRequestIn` is off, the default): the shard header alone is
/// the refusal, the status is the only thing the handler sets, and the
/// response keeps the server's default content type
/// (`SimpleStreamHandler.cs` 74–110). The GET handler registers no auth, so
/// it has no shard gate.
fn shard_refusal(inner: &Inner, headers: &HeaderMap) -> Option<Response> {
    if inner.reject_shard_header && headers.get("X-SecondLife-Shard").is_some() {
        return Some(empty_html(StatusCode::FORBIDDEN));
    }
    None
}

/// The tail `HandleRequest` runs when no handler took the request, on the
/// raw content type — case-sensitively, because C#'s `switch` is ordinal.
fn tail(headers: &HeaderMap) -> Response {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    match content_type {
        // The null and `text/html` arms run `HandleHTTPRequest`, which finds
        // no handler on this server and answers the configured 404 page —
        // the knomes string the recording holds for the unmatched POST
        // steps.
        None | Some("text/html") => knomes_404(),
        // The LLSD arms run `HandleLLSDRequests`, which finds no LLSD
        // handler and answers the empty 404 with keep-alive off. Both the
        // arm and the keep-alive flag are unrecorded: the oracle sends a
        // content type only with a body, and every recorded unmatched step
        // had none.
        Some("application/llsd+xml")
        | Some("application/xml+llsd")
        | Some("application/llsd+json") => empty_html(StatusCode::NOT_FOUND),
        // The default arm finds neither an LLSD nor an HTTP handler and
        // sends its empty 200. Also unrecorded, for the same reason.
        Some(_) => empty_html(StatusCode::OK),
    }
}

/// `MapServerPostHandler.ProcessRequest` (`MapAddServerConnector.cs`
/// 100–183): the form parses under one try whose every failure is a
/// "Bad request.", the grid check runs under a second try whose exception is
/// an "Unexpected server error", and the service's own verdict decides the
/// answer.
async fn handle_add(inner: &Arc<Inner>, caller: IpAddr, body: Body) -> Response {
    let Some(bytes) = read_body(body, "mapimage.add").await else {
        return empty_html(StatusCode::PAYLOAD_TOO_LARGE);
    };
    // The pin reads through a `StreamReader`, which drops a leading UTF-8
    // BOM, and trims the rest.
    let text = String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes));
    let fields = match parse_query_string_limited(text.trim(), POST_BODY_CAP, MAX_FIELDS) {
        Ok(fields) => fields,
        Err(_) => return bad_request(),
    };
    // `Int32.Parse(request["X"].ToString())`: a missing key, a list value's
    // type name, a non-number and an overflow all throw into the same
    // "Bad request." catch.
    let Some(Field::Str(x_text)) = fields.get("X") else {
        return bad_request();
    };
    let Ok(x) = convert_i32(x_text) else {
        return bad_request();
    };
    let Some(Field::Str(y_text)) = fields.get("Y") else {
        return bad_request();
    };
    let Ok(y) = convert_i32(y_text) else {
        return bad_request();
    };
    let rogue = (x as i64).abs().max((y as i64).abs());
    if rogue > MAX_COORD {
        ferroan_diag::refuse(
            MAPIMAGE_COORDS,
            Kind::Hard,
            MAX_COORD as u64,
            rogue as u64,
            "mapimage.add",
        );
        return bad_request();
    }
    // `UUID.TryParse` with the result ignored on failure: a missing,
    // unparseable or list-valued SCOPE leaves the pin's `UUID.Zero`.
    let scope = match fields.get("SCOPE") {
        Some(Field::Str(text)) => parse_uuid(text).unwrap_or(Uuid::nil()),
        _ => Uuid::nil(),
    };
    let data = match fields.get("DATA") {
        None => None,
        Some(Field::Str(text)) => {
            // Bound the decoded upload before decoding it: `n` base64
            // characters carry at most `ceil(n / 4) * 3` bytes.
            let bound = text.len().div_ceil(4) * 3;
            if bound > DATA_CAP {
                ferroan_diag::refuse(
                    MAPIMAGE_DATA_BYTES,
                    Kind::Hard,
                    DATA_CAP as u64,
                    bound as u64,
                    "mapimage.add",
                );
                return bad_request();
            }
            // `Convert.FromBase64String` is strict: the recorded raw-plus
            // step decodes `+` to a space through the form parser and the
            // space throws here, while the `%2B` step's real plus decodes.
            let Ok(decoded) = STANDARD.decode(text) else {
                return bad_request();
            };
            if decoded.len() < MIN_DATA_BYTES {
                return bad_request();
            }
            Some(decoded)
        }
        // A list value answers `ToString()`'s type name, which is not
        // base64.
        Some(_) => return bad_request(),
    };
    if let Some(grid) = &inner.grid {
        match grid_check(grid, scope, x, y, caller).await {
            GridVerdict::Unexpected => return unexpected(),
            // The add handler logs the impersonation and the miss and keeps
            // going: both of its `return`s are commented out, and the
            // failure strings it sets there are overwritten by the result
            // assignment below (`MapAddServerConnector.cs` 133–155).
            GridVerdict::Mismatch | GridVerdict::NotFound | GridVerdict::Proceed => {}
        }
    }
    // An absent DATA field removes rather than adds, as at the pin.
    let result = match data {
        None => inner.service.remove_map_tile(x, y, scope),
        Some(bytes) => inner.service.add_map_tile(x, y, &bytes, scope),
    };
    match result {
        Ok(()) => ok_xml(SUCCESS_XML),
        Err(ServiceError::Reason(reason)) => ok_xml(&failure_xml(&reason)),
        Err(ServiceError::Unexpected(reason)) => {
            tracing::error!("mapimage: {reason}");
            unexpected()
        }
    }
}

/// `MapServerRemoveHandler.ProcessRequest` (`MapRemoveServerConnector.cs`
/// 95–164): one try, so a parse failure is an "Unexpected server error" at
/// 200 and only the missing X or Y key is the 400.
async fn handle_remove(inner: &Arc<Inner>, caller: IpAddr, body: Body) -> Response {
    let Some(bytes) = read_body(body, "mapimage.remove").await else {
        return empty_html(StatusCode::PAYLOAD_TOO_LARGE);
    };
    let text = String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes));
    let fields = match parse_query_string_limited(text.trim(), POST_BODY_CAP, MAX_FIELDS) {
        Ok(fields) => fields,
        Err(_) => {
            tracing::error!("mapimage: the remove form body did not parse");
            return unexpected();
        }
    };
    if !fields.contains_key("X") || !fields.contains_key("Y") {
        return missing_key();
    }
    // `Int32.TryParse` with the result ignored: an unparseable coordinate
    // removes the tile at 0, as the recorded "remove bad x" step shows. A
    // list value's type name parses to nothing and lands on the same 0.
    let x = fields
        .get("X")
        .and_then(field_text)
        .and_then(parse_i32)
        .unwrap_or(0);
    let y = fields
        .get("Y")
        .and_then(field_text)
        .and_then(parse_i32)
        .unwrap_or(0);
    let rogue = (x as i64).abs().max((y as i64).abs());
    if rogue > MAX_COORD {
        ferroan_diag::refuse(
            MAPIMAGE_COORDS,
            Kind::Hard,
            MAX_COORD as u64,
            rogue as u64,
            "mapimage.remove",
        );
        return missing_key();
    }
    let scope = match fields.get("SCOPE") {
        Some(Field::Str(text)) => parse_uuid(text).unwrap_or(Uuid::nil()),
        _ => Uuid::nil(),
    };
    if let Some(grid) = &inner.grid {
        // The remove connector asks for the region at `UUID.Zero` whatever
        // the SCOPE field said (`MapRemoveServerConnector.cs` 128), while
        // the remove itself uses the parsed scope — and here both refusals
        // are real: the handler answers and returns.
        match grid_check(grid, Uuid::nil(), x, y, caller).await {
            GridVerdict::Unexpected => return unexpected(),
            GridVerdict::Mismatch => {
                return ok_xml(&failure_xml(
                    "IP address of caller does not match IP address of registered region",
                ));
            }
            GridVerdict::NotFound => {
                return ok_xml(&failure_xml("Region not found at given coordinates"));
            }
            GridVerdict::Proceed => {}
        }
    }
    match inner.service.remove_map_tile(x, y, scope) {
        Ok(()) => ok_xml(SUCCESS_XML),
        Err(ServiceError::Reason(reason)) => ok_xml(&failure_xml(&reason)),
        Err(ServiceError::Unexpected(reason)) => {
            tracing::error!("mapimage: {reason}");
            unexpected()
        }
    }
}

/// `MapServerGetHandler.ProcessRequest` (`MapGetServerConnector.cs`
/// 82–146): the pin's static monitor around the whole handler, then the
/// scope-and-name segments, then the service. The handler registers no auth,
/// so it has no shard gate, and its preset content type survives every
/// branch that does not override it.
async fn handle_get(inner: &Arc<Inner>, path: &str) -> Response {
    // Unrecorded: the oracle never holds two GETs open at once. The pin
    // writes the handler's preset onto the response before `ProcessRequest`
    // runs (`BaseHttpServer.cs` 729 — "Lets do this defaulting before in
    // case handler has varying content type"), and this branch overrides
    // nothing, so the refusal carries `application/xml` the way the recorded
    // nine-zeros step does.
    let Ok(_guard) = tokio::time::timeout(GET_WAIT, inner.get_lock.lock()).await else {
        ferroan_diag::refuse(
            MAPIMAGE_GET_WAIT,
            Kind::Hard,
            GET_WAIT.as_millis() as u64,
            (GET_WAIT.as_millis() as u64) + 1,
            "mapimage.get",
        );
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            [
                (header::RETRY_AFTER, "10"),
                (header::CONTENT_TYPE, XML_PRESET),
            ],
            Vec::<u8>::new(),
        )
            .into_response();
    };
    // The handler trims every leading and trailing slash, reads the scope
    // from the second segment and the tile name from the third, and discards
    // anything after it.
    let trimmed = path.trim_matches('/');
    let bits: Vec<&str> = trimmed.split('/').collect();
    let mut scope = Uuid::nil();
    let file_name;
    if bits.len() > 2 {
        // `new UUID(bits[1])` throws into the handler's own catch, which
        // answers nine zero bytes under the preset — the recorded "get bad
        // scope uuid" and "get empty scope absolute" steps.
        let Some(parsed) = parse_uuid_ctor(bits[1]) else {
            return (
                StatusCode::OK,
                [(header::CONTENT_TYPE, XML_PRESET)],
                vec![0u8; 9],
            )
                .into_response();
        };
        scope = parsed;
        file_name = bits[2].trim_matches('/').to_string();
    } else {
        file_name = trimmed.to_string();
    }
    if file_name.is_empty() {
        return (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "text/plain")],
            Vec::<u8>::new(),
        )
            .into_response();
    }
    let (bytes, format) = inner.service.get_map_tile(&file_name, scope);
    if !bytes.is_empty() {
        // The content type follows the file's extension, not its bytes: the
        // recorded planted-PNG-under-a-`.jpg`-name step answers the water
        // tile as image/jpeg, and the planted extensionless file keeps the
        // preset.
        let content_type = match format.as_str() {
            ".png" => "image/png",
            ".jpg" | ".jpeg" => "image/jpeg",
            _ => XML_PRESET,
        };
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, content_type)],
            bytes,
        )
            .into_response();
    }
    // The pin's else branch. Its `GetMapTile` never returns an empty buffer,
    // so this is unreachable through the service; it stays for faithfulness.
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/plain")],
        Vec::<u8>::new(),
    )
        .into_response()
}

/// The connector's region check (`MapAddServerConnector.cs` 129–155,
/// `MapRemoveServerConnector.cs` 126–152), with the pin's coordinate
/// conversion: `(int)Util.RegionToWorldLoc((uint)x)` (Util.cs 450) — the
/// tile coordinate as `uint`, shifted left by eight, read back as `int`, so
/// a negative tile coordinate lands on a large negative world coordinate the
/// store's snap leaves alone. The grid module keeps its wire conversions
/// private, so the shift is inlined here.
enum GridVerdict {
    Proceed,
    Mismatch,
    NotFound,
    Unexpected,
}

async fn grid_check(
    grid: &GridService<dyn RegionStore, SystemClock>,
    scope: Uuid,
    x: i32,
    y: i32,
    caller: IpAddr,
) -> GridVerdict {
    let world_x = (x as u32).wrapping_shl(8) as i32;
    let world_y = (y as u32).wrapping_shl(8) as i32;
    let region = match grid.get_region_by_position(scope, world_x, world_y).await {
        Ok(region) => region,
        Err(error) => {
            tracing::error!("mapimage: the region lookup failed: {error}");
            return GridVerdict::Unexpected;
        }
    };
    let Some(region) = region else {
        // The pin logs the raw tile coordinates here, not the world ones.
        tracing::warn!(
            "mapimage: IP address {caller} may be rogue. Region not found at coordinates {x}-{y}"
        );
        return GridVerdict::NotFound;
    };
    match endpoint_of(&region) {
        None => {
            // The pin's `ExternalEndPoint.Address` throws here — the
            // region's endpoint is null — and the connector's catch answers
            // "Unexpected server error". The recorded q30-any and q30-noport
            // regions both land here.
            tracing::error!(
                "mapimage: the region at {x}-{y} has no usable endpoint, like the pin's null one"
            );
            GridVerdict::Unexpected
        }
        Some(endpoint) if endpoint.ip() != caller => {
            tracing::warn!(
                "mapimage: IP address {caller} may be trying to impersonate region in IP {}",
                endpoint.ip()
            );
            GridVerdict::Mismatch
        }
        Some(_) => GridVerdict::Proceed,
    }
}

/// `axum::body::to_bytes` under `mapimage.post-body`: `None` means the body
/// ran past the cap, the refusal is recorded — the streamed size is unknown
/// past the cap, so the readout reports the cap and one more — and the
/// caller answers the pin's empty 413, the shape the grid's body bound
/// answers. A `Result` whose error is a `Response` trips clippy's
/// `result_large_err`, the shape `asset/http.rs` records.
async fn read_body(body: Body, route: &str) -> Option<axum::body::Bytes> {
    match axum::body::to_bytes(body, POST_BODY_CAP).await {
        Ok(bytes) => Some(bytes),
        Err(_) => {
            ferroan_diag::refuse(
                MAPIMAGE_POST_BODY,
                Kind::Hard,
                POST_BODY_CAP as u64,
                (POST_BODY_CAP as u64) + 1,
                route,
            );
            None
        }
    }
}

fn field_text(field: &Field) -> Option<&str> {
    match field {
        Field::Str(text) => Some(text),
        _ => None,
    }
}

/// `Util.TrimEndSlash` (Util.cs 2818–2825): one trailing slash, and only
/// when a character remains before it.
fn trim_end_slash(path: &str) -> &str {
    if path.len() > 1 && path.as_bytes()[path.len() - 1] == b'/' {
        &path[..path.len() - 1]
    } else {
        path
    }
}

fn ok_xml(body: &str) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, DEFAULT_HTML)],
        body.as_bytes().to_vec(),
    )
        .into_response()
}

fn bad_request() -> Response {
    ok_xml(&failure_xml("Bad request."))
}

fn unexpected() -> Response {
    ok_xml(&failure_xml("Unexpected server error"))
}

fn missing_key() -> Response {
    (
        StatusCode::BAD_REQUEST,
        [(header::CONTENT_TYPE, DEFAULT_HTML)],
        failure_xml("Bad request.").into_bytes(),
    )
        .into_response()
}

fn knomes_404() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/html")],
        HTTP_404.as_bytes().to_vec(),
    )
        .into_response()
}

fn empty_html(status: StatusCode) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, DEFAULT_HTML)],
        Vec::<u8>::new(),
    )
        .into_response()
}

/// The OPTIONS branch's three watched headers plus the server's default
/// content type, on an empty 200 (`BaseHttpServer.cs` 622–639).
fn cors() -> Response {
    (
        StatusCode::OK,
        [
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (
                header::ACCESS_CONTROL_ALLOW_METHODS,
                "GET, POST, DELETE, PUT, OPTIONS",
            ),
            (header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type"),
            (header::CONTENT_TYPE, DEFAULT_HTML),
        ],
        Vec::<u8>::new(),
    )
        .into_response()
}

/// `Util.ResultFailureMessage` (Util.cs 780–789), appended raw.
fn failure_xml(message: &str) -> String {
    format!(
        "<?xml version =\"1.0\"?><ServerResponse><Result>Failure</Result><Message>{message}</Message></ServerResponse>"
    )
}
#[cfg(test)]
mod tests {
    use super::*;

    /// The pin's `Monitor.TryEnter(ev, 5000)` fuse on the GET handler
    /// (`MapGetServerConnector.cs` 84): when another GET holds the handler's
    /// static lock past the fuse, the refusal carries `Retry-After: 10` and
    /// an empty body, and its content type is the handler's preset — the
    /// server writes the handler's `ContentType` onto the response before
    /// `ProcessRequest` runs (`BaseHttpServer.cs` 729), and this branch
    /// overrides nothing, the way the recorded nine-zeros step keeps
    /// `application/xml`. Unrecorded at the pin: the oracle never holds two
    /// GETs open at once.
    #[tokio::test]
    async fn a_held_get_lock_answers_503_with_the_preset_and_retry_after() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-get-wait");
        let service = MapImageService::new(dir.path().to_path_buf(), Duration::from_millis(50));
        let http = MapImageHttp::new(service, None, true);
        let guard = http.inner.get_lock.lock().await;
        let inner = Arc::clone(&http.inner);
        let started = tokio::time::Instant::now();
        let response =
            tokio::time::timeout(Duration::from_secs(7), handle_get(&inner, "/map/x.jpg"))
                .await
                .expect("the fuse fires well inside the test's patience");
        assert!(
            started.elapsed() >= GET_WAIT,
            "the handler answered before the fuse expired"
        );
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            response
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok()),
            Some("10")
        );
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some(XML_PRESET)
        );
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .expect("the body reads");
        assert!(body.is_empty(), "the refusal carries no body");
        assert!(
            ferroan_diag::metrics().contains("mapimage.get-wait"),
            "the refusal left its readout"
        );
        drop(guard);
    }
}
