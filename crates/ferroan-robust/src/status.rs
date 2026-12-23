// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Robust status forms and the Prometheus listener.
//!
//! Asset, account and alias connectors register no status route. `/get_grid_info`,
//! `/json_grid_info` and `/get_grid_stats` follow
//! `Source/OpenSim.Server.Handlers/Grid/GridInfoHandlers.cs` when
//! `[GridInfoService]` is present, and the root `POST /` XML-RPC dispatch
//! follows `HandleXmlRpcRequests` in
//! `Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs` (1133–1287)
//! over the one method `GridInfoServerInConnector.cs` 51 registers. The
//! refusals' shapes are the pin server's own: the default content type and the
//! closed connection come from `OSHttpServer/HttpResponse.cs` 10 and 255–288
//! (docs/found/Q29e.md). `/helo` follows `HeloServerGetAndHeadHandler`
//! when `[HeloService]` is present. C# loads that connector from `ServiceList`;
//! this process has no service list, so the section is the switch.
//! `/metrics`, `/healthz` and `/readyz` are off unless `[Monitoring] Metrics`
//! is set. Logging stays on P0.13.

use std::io::Read as _;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::body::Body;
use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{any, get};
use axum::{Router, middleware};
use ferroan_config::Config;
use ferroan_http::{ReplyBody, XmlValue, parse_call, serialize_reply};
use ferroan_services::{
    AccountHttp, AgentPreferencesHttp, AliasHttp, AssetHttp, AuthHttp, AvatarHttp, EstateHttp,
    ExperienceHttp, FriendsHttp, GridHttp, GridUserHttp, GroupsHttp, InventoryHttp, MuteListHttp,
    OfflineImHttp, PresenceHttp, ProfilesHttp,
};

const BUCKETS: &[f64] = &[0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0];

/// Content type OSWebServer applies when a handler sets none.
const DEFAULT_HTML: &str = "text/html;charset=UTF-8";

struct HttpCount {
    service: &'static str,
    route: String,
    status: u16,
    count: u64,
}

struct Histogram {
    buckets: [AtomicU64; 10],
    sum_nanos: AtomicU64,
    count: AtomicU64,
}

impl Histogram {
    fn new() -> Self {
        Self {
            buckets: std::array::from_fn(|_| AtomicU64::new(0)),
            sum_nanos: AtomicU64::new(0),
            count: AtomicU64::new(0),
        }
    }

    fn observe(&self, seconds: f64) {
        let nanos = seconds.max(0.0) * 1_000_000_000.0;
        self.sum_nanos.fetch_add(nanos as u64, Ordering::Relaxed);
        self.count.fetch_add(1, Ordering::Relaxed);
        for (index, limit) in BUCKETS.iter().enumerate() {
            if seconds <= *limit {
                self.buckets[index].fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

#[derive(Clone, Default)]
pub struct Pools {
    asset: Option<AssetHttp>,
    account: Option<AccountHttp>,
    alias: Option<AliasHttp>,
    auth: Option<AuthHttp>,
    griduser: Option<GridUserHttp>,
    avatar: Option<AvatarHttp>,
    presence: Option<PresenceHttp>,
    agentprefs: Option<AgentPreferencesHttp>,
    friends: Option<FriendsHttp>,
    inventory: Option<InventoryHttp>,
    mutelist: Option<MuteListHttp>,
    offlineim: Option<OfflineImHttp>,
    estate: Option<EstateHttp>,
    experience: Option<ExperienceHttp>,
    grid: Option<GridHttp>,
    groups: Option<GroupsHttp>,
    profiles: Option<ProfilesHttp>,
}

impl Pools {
    pub fn asset(mut self, http: AssetHttp) -> Self {
        self.asset = Some(http);
        self
    }

    pub fn account(mut self, http: AccountHttp) -> Self {
        self.account = Some(http);
        self
    }

    pub fn alias(mut self, http: AliasHttp) -> Self {
        self.alias = Some(http);
        self
    }

    pub fn auth(mut self, http: AuthHttp) -> Self {
        self.auth = Some(http);
        self
    }

    pub fn presence(mut self, http: PresenceHttp) -> Self {
        self.presence = Some(http);
        self
    }

    pub fn avatar(mut self, http: AvatarHttp) -> Self {
        self.avatar = Some(http);
        self
    }

    pub fn griduser(mut self, http: GridUserHttp) -> Self {
        self.griduser = Some(http);
        self
    }

    pub fn agentprefs(mut self, http: AgentPreferencesHttp) -> Self {
        self.agentprefs = Some(http);
        self
    }

    pub fn friends(mut self, http: FriendsHttp) -> Self {
        self.friends = Some(http);
        self
    }

    pub fn inventory(mut self, http: InventoryHttp) -> Self {
        self.inventory = Some(http);
        self
    }

    pub fn mutelist(mut self, http: MuteListHttp) -> Self {
        self.mutelist = Some(http);
        self
    }

    pub fn offlineim(mut self, http: OfflineImHttp) -> Self {
        self.offlineim = Some(http);
        self
    }

    pub fn estate(mut self, http: EstateHttp) -> Self {
        self.estate = Some(http);
        self
    }

    pub fn experience(mut self, http: ExperienceHttp) -> Self {
        self.experience = Some(http);
        self
    }

    pub fn grid(mut self, http: GridHttp) -> Self {
        self.grid = Some(http);
        self
    }

    pub fn groups(mut self, http: GroupsHttp) -> Self {
        self.groups = Some(http);
        self
    }

    pub fn profiles(mut self, http: ProfilesHttp) -> Self {
        self.profiles = Some(http);
        self
    }
}

pub struct RobustMeters {
    http: Mutex<Vec<HttpCount>>,
    histogram: Histogram,
    pools: Pools,
}

impl RobustMeters {
    pub fn new(pools: Pools) -> Self {
        Self {
            http: Mutex::new(Vec::new()),
            histogram: Histogram::new(),
            pools,
        }
    }

    /// Pool occupancy for a diagnostic dump. Passwords and connection strings stay out.
    pub fn diag_lines(&self) -> String {
        let mut text = String::new();
        for (name, http) in [
            (
                "asset",
                self.pools.asset.as_ref().map(AssetHttp::pool_occupancy),
            ),
            (
                "account",
                self.pools.account.as_ref().map(AccountHttp::pool_occupancy),
            ),
            (
                "alias",
                self.pools.alias.as_ref().map(AliasHttp::pool_occupancy),
            ),
            (
                "auth",
                self.pools.auth.as_ref().map(AuthHttp::pool_occupancy),
            ),
            (
                "presence",
                self.pools
                    .presence
                    .as_ref()
                    .map(PresenceHttp::pool_occupancy),
            ),
            (
                "avatar",
                self.pools.avatar.as_ref().map(AvatarHttp::pool_occupancy),
            ),
            (
                "griduser",
                self.pools
                    .griduser
                    .as_ref()
                    .map(GridUserHttp::pool_occupancy),
            ),
            (
                "agentprefs",
                self.pools
                    .agentprefs
                    .as_ref()
                    .map(AgentPreferencesHttp::pool_occupancy),
            ),
            (
                "friends",
                self.pools.friends.as_ref().map(FriendsHttp::pool_occupancy),
            ),
            (
                "inventory",
                self.pools
                    .inventory
                    .as_ref()
                    .map(InventoryHttp::pool_occupancy),
            ),
            (
                "mutelist",
                self.pools
                    .mutelist
                    .as_ref()
                    .map(MuteListHttp::pool_occupancy),
            ),
            (
                "offlineim",
                self.pools
                    .offlineim
                    .as_ref()
                    .map(OfflineImHttp::pool_occupancy),
            ),
            (
                "estate",
                self.pools.estate.as_ref().map(EstateHttp::pool_occupancy),
            ),
            (
                "experience",
                self.pools
                    .experience
                    .as_ref()
                    .map(ExperienceHttp::pool_occupancy),
            ),
            (
                "grid",
                self.pools.grid.as_ref().map(GridHttp::pool_occupancy),
            ),
            (
                "groups",
                self.pools.groups.as_ref().map(GroupsHttp::pool_occupancy),
            ),
            (
                "profiles",
                self.pools
                    .profiles
                    .as_ref()
                    .map(ProfilesHttp::pool_occupancy),
            ),
        ] {
            match http {
                Some((open, idle)) => {
                    text.push_str(&format!("{name}: open={open} idle={idle}\n"));
                }
                None => text.push_str(&format!("{name}: off\n")),
            }
        }
        text
    }
}

pub fn metrics_listen(config: &Config) -> Result<Option<SocketAddr>, String> {
    let enabled = match config.get("Monitoring", "Metrics") {
        None => false,
        Some(text) => match text.trim().to_ascii_lowercase().as_str() {
            "true" => true,
            "false" => false,
            _ => return Err("[Monitoring] Metrics: expected true or false".to_owned()),
        },
    };
    if !enabled {
        return Ok(None);
    }
    match config
        .get("Monitoring", "Listen")
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        None => Ok(Some(SocketAddr::from((
            std::net::Ipv4Addr::LOCALHOST,
            9110,
        )))),
        Some(text) => text
            .parse()
            .map(Some)
            .map_err(|_| "[Monitoring] Listen: expected host:port".to_owned()),
    }
}

pub fn grid_info_enabled(config: &Config) -> bool {
    config.section_names().any(|name| name == "GridInfoService")
}

pub fn helo_enabled(config: &Config) -> bool {
    config.section_names().any(|name| name == "HeloService")
}

pub fn with_request_counts(router: Router, meters: Arc<RobustMeters>) -> Router {
    router.layer(middleware::from_fn(move |request: Request, next: Next| {
        let meters = meters.clone();
        async move {
            let started = Instant::now();
            let path = request.uri().path().to_owned();
            // Axum sets this before the per-route layer runs. A fallback has none,
            // and every unmatched path shares one row.
            let matched = request
                .extensions()
                .get::<MatchedPath>()
                .map(|matched| matched.as_str().to_owned());
            let (service, route) = match matched {
                Some(route) => (service_label(&path), route),
                None => ("other", "other".to_owned()),
            };
            let response = next.run(request).await;
            let status = response.status().as_u16();
            record(&meters, service, route, status);
            meters.histogram.observe(started.elapsed().as_secs_f64());
            response
        }
    }))
}

fn record(meters: &RobustMeters, service: &'static str, route: String, status: u16) {
    let mut rows = meters
        .http
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if let Some(row) = rows
        .iter_mut()
        .find(|row| row.service == service && row.route == route && row.status == status)
    {
        row.count = row.count.saturating_add(1);
        return;
    }
    if rows.len() < 128 {
        rows.push(HttpCount {
            service,
            route,
            status,
            count: 1,
        });
    }
}

fn service_label(path: &str) -> &'static str {
    if path.starts_with("/assets") {
        "asset"
    } else if path.starts_with("/accounts") {
        "account"
    } else if path.starts_with("/useralias") {
        "alias"
    } else if path.starts_with("/authorization") {
        "authorization"
    } else if path.starts_with("/auth") {
        "auth"
    } else if path.starts_with("/get_grid_") || path.starts_with("/json_grid_info") {
        "gridinfo"
    } else if path == "/helo" {
        "helo"
    } else {
        "other"
    }
}

#[derive(Clone)]
struct StatusApp {
    info: Vec<(String, String)>,
    helo: String,
}

pub fn status_router(config: &Config) -> Router {
    let app = StatusApp {
        info: grid_info(config),
        helo: config
            .get("HeloService", "Handlers")
            .unwrap_or("opensim-robust")
            .to_owned(),
    };
    let mut router = Router::new();
    if grid_info_enabled(config) {
        // The connector's routes are `SimpleStreamHandler`s: they match every
        // method and the handler answers a non-GET with the 405
        // (`GridInfoHandlers.cs` 209–213, 254–258, 333–337), so axum's own
        // method routing — a 405 with an `Allow` header and no content type —
        // is not what the wire carries. The routes take any method and the
        // handlers answer.
        router = router
            .route("/get_grid_info", any(grid_xml))
            .route("/json_grid_info", any(grid_json));
        let disabled = matches!(
            config
                .get("GridInfoService", "DisableStatsEndpoint")
                .map(|text| text.trim().eq_ignore_ascii_case("true")),
            Some(true)
        );
        if !disabled {
            // The stats are unavailable in this build (no grid-user wiring —
            // `docs/found/Q29e.md`), and `RestGridStatsHandler` answers 405
            // for every method while they are (333–337).
            router = router.route("/get_grid_stats", any(grid_stats_unavailable));
        }
        // The connector's XML-RPC method on the root dispatch
        // (`GridInfoServerInConnector.cs` 51). With no `[GridInfoService]`
        // section the connector is not built at all and the root answers the
        // listener's fallback, which the pin's root with no XML-RPC handlers
        // registered does not — the gap `docs/found/Q29e.md` records.
        router = router.route("/", any(root_xml_rpc));
    }
    if helo_enabled(config) {
        router = router.route("/helo", any(helo));
    }
    router.with_state(app)
}

pub fn metrics_router(meters: Arc<RobustMeters>) -> Router {
    Router::new()
        .route("/metrics", get(metrics))
        .route("/diag", get(diag))
        .route("/healthz", get(|| async { plain(StatusCode::OK, "ok\n") }))
        .route("/readyz", get(|| async { plain(StatusCode::OK, "ok\n") }))
        .with_state(meters)
}

async fn diag() -> Response {
    typed(
        StatusCode::OK,
        "text/plain; charset=utf-8",
        ferroan_diag::render(),
    )
}

fn grid_info(config: &Config) -> Vec<(String, String)> {
    let mut pairs = vec![("platform".to_owned(), "OpenSim".to_owned())];
    for (key, value) in config.keys("GridInfoService") {
        if let Some(existing) = pairs.iter_mut().find(|(name, _)| name == key) {
            existing.1 = value.to_owned();
        } else {
            pairs.push((key.to_owned(), value.to_owned()));
        }
    }
    // Later sections override, matching Util.GetConfigVarFromSections. Home
    // rides first and the aliases after it, the order the pin's assembly
    // writes them in (GridInfoHandlers.cs 143-176), so the fallback below
    // lands `home` where the pin's dictionary would insert it.
    for section in ["Startup", "Hypergrid"] {
        if let Some(value) = config
            .get(section, "HomeURI")
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            upsert(&mut pairs, "home", value);
        }
    }
    // The pin's last home source (GridInfoHandlers.cs 145-152): when no home
    // survives the two passes above, the pin reads [LoginService]
    // SRV_HomeURI — the one read with no alias — before writing `home`, and
    // its `IsNullOrEmpty` gate writes an empty one as no home at all.
    // Ferroan trims the value as the reads above trim; the pin's `GetString`
    // hands it raw.
    let home_filled = pairs
        .iter()
        .any(|(name, value)| name == "home" && !value.is_empty());
    if !home_filled
        && let Some(value) = config
            .get("LoginService", "SRV_HomeURI")
            .map(str::trim)
            .filter(|text| !text.is_empty())
    {
        upsert(&mut pairs, "home", value);
    }
    for (key, ini_key) in [
        ("homealias", "HomeURIAlias"),
        ("gatekeeper", "GatekeeperURI"),
        ("gatekeeperalias", "GatekeeperURIAlias"),
    ] {
        for section in ["Startup", "Hypergrid"] {
            if let Some(value) = config
                .get(section, ini_key)
                .map(str::trim)
                .filter(|text| !text.is_empty())
            {
                upsert(&mut pairs, key, value);
            }
        }
    }
    pairs
}

fn upsert(pairs: &mut Vec<(String, String)>, key: &str, value: &str) {
    if let Some(existing) = pairs.iter_mut().find(|(name, _)| name == key) {
        existing.1 = value.to_owned();
    } else {
        pairs.push((key.to_owned(), value.to_owned()));
    }
}

fn grid_document_xml(info: &[(String, String)]) -> String {
    let mut body = String::from("<gridinfo>");
    for (key, value) in info {
        body.push('<');
        body.push_str(key);
        body.push('>');
        body.push_str(&xml_escape(value));
        body.push_str("</");
        body.push_str(key);
        body.push('>');
    }
    body.push_str("</gridinfo>");
    body
}

fn grid_document_json(info: &[(String, String)]) -> String {
    let mut body = String::from("{");
    for (index, (key, value)) in info.iter().enumerate() {
        if index > 0 {
            body.push(',');
        }
        body.push_str(&json_string(key));
        body.push(':');
        body.push_str(&json_string(value));
    }
    body.push('}');
    body
}

/// `RestGetGridInfoMethod` (`GridInfoHandlers.cs` 206–234): KeepAlive off,
/// the non-GET 405, and the `<gridinfo>` document as `application/xml`.
async fn grid_xml(method: Method, State(app): State<StatusApp>) -> Response {
    if method != Method::GET {
        return typed(StatusCode::METHOD_NOT_ALLOWED, DEFAULT_HTML, "");
    }
    typed(
        StatusCode::OK,
        "application/xml",
        grid_document_xml(&app.info),
    )
}

/// `JsonGetGridInfoMethod` (250–272): the same shape over the JSON document.
async fn grid_json(method: Method, State(app): State<StatusApp>) -> Response {
    if method != Method::GET {
        return typed(StatusCode::METHOD_NOT_ALLOWED, DEFAULT_HTML, "");
    }
    typed(
        StatusCode::OK,
        "application/json",
        grid_document_json(&app.info),
    )
}

/// `RestGridStatsHandler` (330–362): 405 for every method while the stats are
/// unavailable, which in this build they always are — the pin's stats path
/// needs the grid service plus an `IGridUserData` plugin, and this build has
/// no grid-user wiring yet (`docs/found/Q29e.md` records the gap). The
/// handler sets no content type; OSWebServer fills the default.
async fn grid_stats_unavailable() -> Response {
    typed(StatusCode::METHOD_NOT_ALLOWED, DEFAULT_HTML, "")
}

/// The root XML-RPC dispatch (`BaseHttpServer.HandleXmlRpcRequests`
/// 1133–1287) — the same dispatch the login listener carries over its own
/// methods (`crates/ferroan-services/src/login/http.rs`), here over the one
/// method `GridInfoServerInConnector.cs` 51 registers. The pin appends three
/// params before it dispatches (1218–1233); `get_grid_info` reads none, and
/// its handler copies a dictionary and cannot throw, so the `-32603` branch
/// (1247–1262) has no case here. The two content types the root switch sends
/// elsewhere (`application/llsd+xml`, `application/json-rpc`, 659–690) belong
/// to surfaces this listener does not serve; `docs/found/Q29e.md` records
/// that, and the bound is the login root's `http.post-body`.
const MAX_ROOT_BODY: usize = 1024 * 1024;

async fn root_xml_rpc(State(app): State<StatusApp>, headers: HeaderMap, body: Body) -> Response {
    let gzip = headers
        .get(header::CONTENT_ENCODING)
        .is_some_and(|value| value == "gzip")
        || headers
            .get("x-content-encoding")
            .is_some_and(|value| value == "gzip");
    let bytes = match ferroan_http::read_body(body, MAX_ROOT_BODY).await {
        Ok(bytes) => bytes,
        Err(error) => return root_body_answer(error),
    };
    // 1143–1147: the empty stream is the 404.
    if bytes.is_empty() {
        return root_not_found();
    }
    let bytes = if gzip {
        match root_gunzip(&bytes) {
            Ok(decoded) => decoded,
            Err(RootGunzip::TooLarge) => return root_payload_too_large(),
            // 1176–1198: the decode failure is the logged 404. The pin's
            // GZipStream constructor catch never fires on a stream the server
            // handed it, so the corrupt body reaches the deserializer's catch.
            Err(RootGunzip::Corrupt) => {
                tracing::warn!("[BASE HTTP SERVER]: Fail to decode gzip XMLRPC request");
                return root_not_found();
            }
        }
    } else {
        bytes.to_vec()
    };
    let Ok(call) = parse_call(&bytes) else {
        // The pin logs the deserializer's own message; the shape is not wire,
        // and the 404 is.
        tracing::warn!("[BASE HTTP SERVER]: Fail to decode XMLRPC request");
        return root_not_found();
    };
    // 1201–1203: a whitespace method name is the 404.
    if call.method.trim().is_empty() {
        return root_not_found();
    }
    match call.method.as_str() {
        "get_grid_info" => {
            // The handler copies `_info` into a `Hashtable` (190–204); the
            // serializer writes the members in ordinal key order, the
            // canonicalization the fixture records.
            let members = app
                .info
                .iter()
                .map(|(key, value)| (key.clone(), XmlValue::Text(value.clone())))
                .collect();
            root_reply(ReplyBody::Param(XmlValue::struct_of(members)), true)
        }
        // 1264–1271: the not-found fault, and no CORS header with it.
        _ => root_reply(ReplyBody::method_not_found(&call.method), false),
    }
}

/// The 200 reply: `text/xml`, KeepAlive off (the registration's `false`), and
/// the CORS header on the found branch only (1261).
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

/// The 404s the dispatch answers on the empty stream, the decode failures and
/// the blank method: no content type set, so OSWebServer's default goes on the
/// wire with them (`OSHttpServer/HttpResponse.cs` 262, `DefaultContentType` at
/// 10 — `text/html;charset=UTF-8`, no space) and the non-2xx switch (286–288)
/// closes the connection. The body is empty either way.
fn root_not_found() -> Response {
    typed(StatusCode::NOT_FOUND, DEFAULT_HTML, "")
}

/// The two refusals of this route's own bounds — the request body past the
/// limit and the decompressed body past the gunzip cap — which the pin has no
/// shape for (`docs/found/Q29e.md` records them). They carry the same default
/// content type and closed connection as the 404s, the refusal family's shape.
fn root_payload_too_large() -> Response {
    typed(StatusCode::PAYLOAD_TOO_LARGE, DEFAULT_HTML, "")
}

/// The read's failure: the bound's own, reported at the size that breached
/// it, or the transport's, which the pin logs and answers nothing on its
/// `SocketException` and `IOException` paths while attempting the 500 on its
/// generic one (`BaseHttpServer.cs` 855–870).
fn root_body_answer(error: ferroan_http::HttpError) -> Response {
    match error {
        ferroan_http::HttpError::Limit { limit, got, .. } => {
            ferroan_diag::refuse(
                ferroan_diag::HTTP_POST_BODY,
                ferroan_diag::Kind::Hard,
                limit as u64,
                got as u64,
                "/",
            );
            root_payload_too_large()
        }
        _ => {
            tracing::warn!(
                "[BASE HTTP SERVER]: HandleRequest threw a failed request body read: {error}"
            );
            // The pin's attempted 500 goes through the same `Send`, so it
            // carries the default content type and the closed connection
            // (`BaseHttpServer.cs` 870–879).
            typed(StatusCode::INTERNAL_SERVER_ERROR, DEFAULT_HTML, "")
        }
    }
}

/// The decompression failure, split the way the dispatch splits it.
enum RootGunzip {
    /// The decoder could not read the body: the pin's logged 404.
    Corrupt,
    /// The decoded body passed the bound: the 413, reported.
    TooLarge,
}

fn root_gunzip(bytes: &[u8]) -> Result<Vec<u8>, RootGunzip> {
    let mut decoded = Vec::new();
    if flate2::read::GzDecoder::new(bytes)
        .take((MAX_ROOT_BODY + 1) as u64)
        .read_to_end(&mut decoded)
        .is_err()
    {
        return Err(RootGunzip::Corrupt);
    }
    if decoded.len() > MAX_ROOT_BODY {
        ferroan_diag::refuse(
            ferroan_diag::HTTP_POST_BODY,
            ferroan_diag::Kind::Hard,
            MAX_ROOT_BODY as u64,
            decoded.len() as u64,
            "/",
        );
        return Err(RootGunzip::TooLarge);
    }
    Ok(decoded)
}

async fn helo(State(app): State<StatusApp>, request: Request) -> Response {
    let method = request.method();
    if method != axum::http::Method::GET && method != axum::http::Method::HEAD {
        return typed(StatusCode::METHOD_NOT_ALLOWED, DEFAULT_HTML, "");
    }
    // GET and HEAD stay keep-alive. The handler only adds X-Handlers-Provided.
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::OK;
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(DEFAULT_HTML));
    if let Ok(value) = HeaderValue::from_str(&app.helo) {
        response.headers_mut().insert("X-Handlers-Provided", value);
    }
    response
}

async fn metrics(State(meters): State<Arc<RobustMeters>>) -> Response {
    typed(
        StatusCode::OK,
        "text/plain; version=0.0.4",
        prometheus(&meters),
    )
}

fn prometheus(meters: &RobustMeters) -> String {
    let mut text = String::from(
        "# HELP ferroan_robust_http_requests_total HTTP requests by service, route and status.\n# TYPE ferroan_robust_http_requests_total counter\n",
    );
    let rows = meters
        .http
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    for row in rows.iter() {
        text.push_str(&format!(
            "ferroan_robust_http_requests_total{{service=\"{}\",route=\"{}\",status=\"{}\"}} {}\n",
            row.service,
            escape_label(&row.route),
            row.status,
            row.count
        ));
    }
    drop(rows);
    text.push_str("# HELP ferroan_robust_request_seconds HTTP request latency.\n# TYPE ferroan_robust_request_seconds histogram\n");
    for (index, limit) in BUCKETS.iter().enumerate() {
        let count = meters.histogram.buckets[index].load(Ordering::Relaxed);
        text.push_str(&format!(
            "ferroan_robust_request_seconds_bucket{{le=\"{limit}\"}} {count}\n"
        ));
    }
    let total = meters.histogram.count.load(Ordering::Relaxed);
    let sum_nanos = meters.histogram.sum_nanos.load(Ordering::Relaxed);
    text.push_str(&format!(
        "ferroan_robust_request_seconds_bucket{{le=\"+Inf\"}} {total}\n"
    ));
    let sum = sum_nanos as f64 / 1_000_000_000.0;
    text.push_str(&format!("ferroan_robust_request_seconds_sum {sum}\n"));
    text.push_str(&format!("ferroan_robust_request_seconds_count {total}\n"));
    text.push_str("# HELP ferroan_robust_db_pool_connections Database pool occupancy.\n# TYPE ferroan_robust_db_pool_connections gauge\n");
    for (name, http) in [
        (
            "asset",
            meters.pools.asset.as_ref().map(AssetHttp::pool_occupancy),
        ),
        (
            "account",
            meters
                .pools
                .account
                .as_ref()
                .map(AccountHttp::pool_occupancy),
        ),
        (
            "alias",
            meters.pools.alias.as_ref().map(AliasHttp::pool_occupancy),
        ),
        (
            "presence",
            meters
                .pools
                .presence
                .as_ref()
                .map(PresenceHttp::pool_occupancy),
        ),
        (
            "avatar",
            meters.pools.avatar.as_ref().map(AvatarHttp::pool_occupancy),
        ),
        (
            "griduser",
            meters
                .pools
                .griduser
                .as_ref()
                .map(GridUserHttp::pool_occupancy),
        ),
        (
            "agentprefs",
            meters
                .pools
                .agentprefs
                .as_ref()
                .map(AgentPreferencesHttp::pool_occupancy),
        ),
        (
            "friends",
            meters
                .pools
                .friends
                .as_ref()
                .map(FriendsHttp::pool_occupancy),
        ),
        (
            "inventory",
            meters
                .pools
                .inventory
                .as_ref()
                .map(InventoryHttp::pool_occupancy),
        ),
        (
            "mutelist",
            meters
                .pools
                .mutelist
                .as_ref()
                .map(MuteListHttp::pool_occupancy),
        ),
        (
            "offlineim",
            meters
                .pools
                .offlineim
                .as_ref()
                .map(OfflineImHttp::pool_occupancy),
        ),
        (
            "estate",
            meters.pools.estate.as_ref().map(EstateHttp::pool_occupancy),
        ),
        (
            "experience",
            meters
                .pools
                .experience
                .as_ref()
                .map(ExperienceHttp::pool_occupancy),
        ),
        (
            "grid",
            meters.pools.grid.as_ref().map(GridHttp::pool_occupancy),
        ),
        (
            "groups",
            meters.pools.groups.as_ref().map(GroupsHttp::pool_occupancy),
        ),
    ] {
        if let Some((open, idle)) = http {
            text.push_str(&format!(
                "ferroan_robust_db_pool_connections{{service=\"{name}\",state=\"open\"}} {open}\n"
            ));
            text.push_str(&format!(
                "ferroan_robust_db_pool_connections{{service=\"{name}\",state=\"idle\"}} {idle}\n"
            ));
        }
    }
    text.push_str(&ferroan_diag::metrics());
    text
}

fn plain(status: StatusCode, body: &'static str) -> Response {
    typed(status, "text/plain", body)
}

fn typed(status: StatusCode, content_type: &str, body: impl Into<axum::body::Body>) -> Response {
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

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn escape_label(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_info_matches_the_captured_grid() {
        let config = Config::parse(
            "[GridInfoService]\n\
             login = http://127.0.0.1:8002/\n\
             gridname = \"Ferroan Test Grid\"\n\
             gridnick = ferroan\n",
        )
        .expect("ini");
        let info = grid_info(&config);
        assert_eq!(
            grid_document_xml(&info),
            include_str!("../../../fixtures/status/grid-info.xml")
        );
        assert_eq!(
            grid_document_json(&info),
            include_str!("../../../fixtures/status/grid-json.json")
        );
    }

    /// The pin's last home source (GridInfoHandlers.cs 145-152): with no home
    /// in `[GridInfoService]`, `[Startup]` or `[Hypergrid]`, the pin reads
    /// `[LoginService] SRV_HomeURI` before writing `home`, and the captured
    /// grid ini carries no `[LoginService]` section, so the replay never
    /// exercised the read until this test (docs/found/Q29e.md). The expected
    /// value is the config the test itself writes; the rule it answers under
    /// is the pin's — fallback only when no home survived, written only when
    /// non-empty, and written before the aliases.
    #[test]
    fn home_falls_back_to_the_login_service_section() {
        // The fallback: no other home source at all.
        let config = Config::parse(
            "[GridInfoService]\n\
             gridname = test\n\
             [LoginService]\n\
             SRV_HomeURI = http://example.com/\n",
        )
        .expect("ini");
        let info = grid_info(&config);
        assert_eq!(
            info.iter()
                .find(|(name, _)| name == "home")
                .map(|(_, value)| value.as_str()),
            Some("http://example.com/"),
            "the login service's home URI did not become the grid info's home"
        );
        // The pin's write order: home before the aliases (the dictionary
        // insertion order the REST and JSON documents enumerate). The
        // [GridInfoService] section keeps the config inside the shape the
        // pin assembles identically — its absence takes the pin's login
        // default branch, outside this fix's scope.
        let config = Config::parse(
            "[GridInfoService]\n\
             gridname = test\n\
             [LoginService]\n\
             SRV_HomeURI = http://example.com/\n\
             [Hypergrid]\n\
             GatekeeperURI = http://gate.example.com/\n",
        )
        .expect("ini");
        let info = grid_info(&config);
        let order: Vec<&str> = info.iter().map(|(name, _)| name.as_str()).collect();
        let home_at = order.iter().position(|name| *name == "home");
        let gate_at = order.iter().position(|name| *name == "gatekeeper");
        assert!(
            home_at.zip(gate_at).is_some_and(|(h, g)| h < g),
            "home did not ride before the gatekeeper: {order:?}"
        );
        // An existing home stands: the fallback reads only an empty one.
        let config = Config::parse(
            "[GridInfoService]\n\
             home = http://grid.example.com/\n\
             [LoginService]\n\
             SRV_HomeURI = http://example.com/\n",
        )
        .expect("ini");
        let info = grid_info(&config);
        assert_eq!(
            info.iter()
                .find(|(name, _)| name == "home")
                .map(|(_, value)| value.as_str()),
            Some("http://grid.example.com/"),
            "the login service overwrote a home the grid info already had"
        );
        // An empty fallback writes nothing, as the pin's IsNullOrEmpty gate
        // does; neither does an absent key.
        let config = Config::parse(
            "[GridInfoService]\n\
             gridname = test\n\
             [LoginService]\n\
             SRV_HomeURI =\n",
        )
        .expect("ini");
        let info = grid_info(&config);
        assert!(
            !info.iter().any(|(name, _)| name == "home"),
            "an empty SRV_HomeURI wrote a home pair"
        );
        let config = Config::parse("[GridInfoService]\ngridname = test\n").expect("ini");
        let info = grid_info(&config);
        assert!(
            !info.iter().any(|(name, _)| name == "home"),
            "a config with no home source wrote a home pair"
        );
    }

    #[tokio::test]
    async fn junk_paths_share_one_row_and_a_known_route_is_still_counted() {
        let config =
            Config::parse("[GridInfoService]\nlogin = http://127.0.0.1:8002/\n").expect("ini");
        let router = status_router(&config).route("/assets/{id}/data", get(|| async { "ok" }));
        let meters = Arc::new(RobustMeters::new(Pools::default()));
        let app = with_request_counts(router, Arc::clone(&meters));
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("bind");
        let address = listener.local_addr().expect("addr");
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        for index in 0..160 {
            http_get(address, &format!("/junk-{index}")).await;
        }
        http_get(
            address,
            "/assets/6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01/missing",
        )
        .await;
        http_get(address, "/assets/6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01/data").await;
        http_get(address, "/get_grid_info").await;
        server.abort();

        let rows = meters.http.lock().expect("rows");
        let count = |route: &str| -> u64 {
            rows.iter()
                .filter(|row| row.route == route)
                .map(|row| row.count)
                .sum()
        };
        assert_eq!(count("other"), 161);
        assert_eq!(count("/assets/{id}/data"), 1);
        assert_eq!(count("/get_grid_info"), 1);
        assert_eq!(rows.len(), 3);
        assert!(rows.len() < 128);
    }

    async fn http_get(address: std::net::SocketAddr, path: &str) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(address)
            .await
            .expect("connect");
        let request =
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.expect("write");
        let mut body = Vec::new();
        stream.read_to_end(&mut body).await.expect("read");
        assert!(
            body.windows(5).any(|window| window == b"HTTP/"),
            "{path} got no status line"
        );
    }
}
