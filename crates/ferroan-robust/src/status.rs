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
// Also cited, and carrying no notice of its own:
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpResponse.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Server.Handlers/Grid/GridInfoHandlers.cs
//   Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs
//   Source/OpenSim.Server.Handlers/Grid/GridInfoServerInConnector.cs
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpResponse.cs
//   Source/OpenSim.Server.Handlers/Hypergrid/HeloServerConnector.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Robust status forms and the Prometheus listener.
//!
//! Asset, account and alias connectors register no status route. `/get_grid_info`,
//! `/json_grid_info` and `/get_grid_stats` follow
//! `Source/OpenSim.Server.Handlers/Grid/GridInfoHandlers.cs` and mount through
//! the plan, so a list that leaves `[GridInfoService]` out mounts none of
//! them. The root `POST /` XML-RPC dispatch is
//! **not** here: `/` has one owner, `ferroan_services::root` merged the
//! content-type switch of `Source/OpenSim.Framework.Servers.HttpServer/
//! BaseHttpServer.cs` (659–693, 1133–1287) into one table, and
//! [`grid_info_root_table`] hands `GridInfoServerInConnector.cs` 51's method
//! to it. The
//! refusals' shapes are the pin server's own: the default content type and the
//! closed connection come from `OSHttpServer/HttpResponse.cs` 10 and 255–288
//! (docs/found/Q29e.md). `/helo` follows `HeloServerGetAndHeadHandler` and
//! mounts through the same plan. C# loads that connector from `ServiceList`,
//! and this process reads the list the same way: a section a list does not
//! name mounts no route, and the section is the switch only when the ini
//! carries no list.
//! `/metrics`, `/healthz` and `/readyz` are off unless `[Monitoring] Metrics`
//! is set. Logging stays on P0.13.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{any, get};
use axum::{Router, middleware};
use ferroan_config::Config;
use ferroan_http::XmlValue;
use ferroan_services::root::{
    DEFAULT_HTML, RootCall, RootDispatch, RootTable, RootXmlRpcMethod, typed,
};
use ferroan_services::{
    AccountHttp, AgentPreferencesHttp, AliasHttp, AssetHttp, AuthHttp, AvatarHttp, EstateHttp,
    ExperienceHttp, FriendsHttp, GridHttp, GridUserHttp, GroupsHttp, InventoryHttp, MuteListHttp,
    OfflineImHttp, PresenceHttp, ProfilesHttp,
};

const BUCKETS: &[f64] = &[0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0];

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

/// Whether `[GridInfoService]` is present. That is the rule an ini with no
/// connector list serves by, and what `tests/hg_baseline.rs`'s two fixtures
/// carry; an ini that carries a list answers through
/// [`crate::plan::plan`] and not through this.
pub fn grid_info_enabled(config: &Config) -> bool {
    config.section_names().any(|name| name == "GridInfoService")
}

/// Whether `[HeloService]` is present, under the same rule as
/// [`grid_info_enabled`].
pub fn helo_enabled(config: &Config) -> bool {
    config.section_names().any(|name| name == "HeloService")
}

/// The module strings the pin's `[ServiceList]` names the two connectors that
/// register a simple-stream route of their own: `GridInfoServerInConnector`
/// (`GridServer.ini.example` 114, on `${Const|PublicPort}`) and
/// `HeloServiceInConnector`. Neither section is in the shipped list's key set
/// for helo, and the grid-info key is the one the shipped list carries.
pub const GRIDINFO_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:GridInfoServerInConnector";
pub const HELO_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:HeloServiceInConnector";

/// The sections those two connectors read. `GridInfoServerInConnector` has its
/// `m_ConfigName` commented out (`GridInfoServerInConnector.cs` 36) and reads
/// `config.Configs["GridInfoService"]` itself; `HeloServiceInConnector` takes
/// the entry's config name and registers `/helo` whatever it is.
pub const GRIDINFO_SECTION: &str = "GridInfoService";
pub const HELO_SECTION: &str = "HeloService";

/// Which of the two simple-stream connectors a listener serves. Each is `false`
/// when that connector is served on another listener, or not at all: the pin
/// registers them on the server its entry names
/// (`GridInfoServerInConnector.cs` 42-52, `HeloServerConnector.cs` 41), so a
/// route is on one listener's table and no other's.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StatusRoutes {
    pub grid_info: bool,
    pub helo: bool,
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

pub fn status_router(config: &Config, routes: StatusRoutes) -> Router {
    let app = StatusApp {
        info: grid_info(config),
        helo: config
            .get(HELO_SECTION, "Handlers")
            .unwrap_or("opensim-robust")
            .to_owned(),
    };
    let mut router = Router::new();
    if routes.grid_info {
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
        // The connector's XML-RPC method is **not** mounted here: `/` has one
        // owner, and [`grid_info_root_table`] hands the method to the merged
        // root dispatch `ferroan-robust` mounts (`BaseHttpServer.cs`
        // 659-693 at Pin10, `GridInfoServerInConnector.cs` 51). With no
        // `[GridInfoService]` section the connector is not built at all and
        // the root answers whatever the other selected connectors registered,
        // which is the pin's answer.
    }
    if routes.helo {
        router = router.route("/helo", any(helo));
    }
    router.with_state(app)
}

/// The last routers `ferroan-robust` mounts on one listener: the merged root
/// dispatch, which owns `/` for every connector that registered a method on
/// it, [`status_router`], which owns the status paths and the two
/// simple-stream routes [`StatusRoutes`] names for this listener, and the
/// pin's answer for a path this listener serves no route for. `/` has one
/// owner, so the root route is on the dispatch alone and `status_router`
/// mounts no route for it (Q816).
///
/// Every listener gets this mount, so a route the pin registers on another
/// server — a private connector's path requested on the public port, say — is
/// answered here as an unknown path and not as a missing route with no body.
pub fn mount_root_and_status(
    router: Router,
    config: &Config,
    root: RootDispatch,
    routes: StatusRoutes,
) -> Router {
    router
        .merge(root.into_router())
        .merge(status_router(config, routes))
        .fallback(not_found)
}

/// The mount for the listener serving a map image connector (Q30): the same
/// root and status routers as [`mount_root_and_status`], but the answer for a
/// path no route claimed is the router the caller passes — the pin's dispatch
/// and its `HandleRequest` tail — rather than the unknown-path page. axum
/// keeps one fallback per router and `.fallback(not_found)` replaces any
/// fallback already on the router, so the map dispatch joins as the fallback
/// itself; merged among the routers it would both lose to this page and, on a
/// second such merge, panic the startup (Q821).
pub fn mount_root_and_status_with_fallback(
    router: Router,
    config: &Config,
    root: RootDispatch,
    routes: StatusRoutes,
    fallback: Router,
) -> Router {
    router
        .merge(root.into_router())
        .merge(status_router(config, routes))
        .fallback_service(fallback)
}

/// `BaseHttpServer.SendHTML404` (1961-1973): the status, the content type and
/// the page a request for a path this server has no handler for gets
/// (1744-1747). The content type carries no charset, as the pin's does not.
///
/// The pin reads `./http_404.html` into `HTTP404` when it starts and uses the
/// knomes default when that file is absent, empty or unreadable
/// (`SetHTTP404` 2197-2213). This build serves the captured default and does
/// not read the file; `docs/found/Q821.md` records the gap.
async fn not_found() -> Response {
    typed(StatusCode::NOT_FOUND, "text/html", ferroan_http::HTTP_404)
}

/// `GridInfoServerInConnector.cs` 51's registration —
/// `AddXmlRPCHandler("get_grid_info", XmlRpcGridInfoMethod, false)` — as the
/// entry the merged root dispatch answers on `/`. [`mount_root_and_status`] is
/// the mount it joins, and `tests/grid_info.rs` replays the recorded surface
/// through it, so the evidence runs the production path and not a copy of it.
///
/// The handler copies `_info` into a `Hashtable` (`GridInfoHandlers.cs`
/// 190-204) and the serializer writes the members in ordinal key order, the
/// canonicalization `fixtures/grid/gridinfo.json` records; `grid_info` builds
/// that pair list once, at assembly, and the entry clones it into every call.
/// The handler reads none of the three params `BaseHttpServer` appends and
/// cannot throw, so neither the `-32603` branch (1247-1261) nor the appended
/// values have a case here; the `false` is the `Connection: close`
/// [`ferroan_services::root`] puts on every answer, and the capture records it
/// on the 200 and not only on the 404s.
pub fn grid_info_root_table(config: &Config) -> RootTable {
    let info = grid_info(config);
    let mut table = RootTable::new();
    let method: RootXmlRpcMethod = Arc::new(move |_call: RootCall| {
        let info = info.clone();
        Box::pin(async move {
            let members = info
                .iter()
                .map(|(key, value)| (key.clone(), XmlValue::Text(value.clone())))
                .collect();
            Ok(XmlValue::struct_of(members))
        })
    });
    table.insert("get_grid_info", method);
    table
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
        let router = status_router(
            &config,
            StatusRoutes {
                grid_info: true,
                helo: false,
            },
        )
        .route("/assets/{id}/data", get(|| async { "ok" }));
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
