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
//   Source/OpenSim.Server.RegionServer/OpenSimBase.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.CoreModules/Framework/Monitoring/Monitors/GenericMonitor.cs
//   Source/OpenSim.Region.Framework/Scenes/SimStatsReporter.cs
//   Source/OpenSim.Region.CoreModules/Framework/Monitoring/MonitorModule.cs
//   Source/OpenSim.Framework.Console/CommandConsole.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneBase.cs
//   Source/OpenSim.Framework/SimStats.cs
//   Source/OpenSim.Region.CoreModules/Framework/Monitoring/Monitors/GCMemoryMonitor.cs
//   Source/OpenSim.Region.CoreModules/Framework/Monitoring/Monitors/ThreadCountMonitor.cs
//   KanikaBreed/OpenSim-Tranquillity @ 1d7abb8337a477842fe1d7dd84beffe389ee52ac
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Region status forms from Tranquillity Pin6 `1d7abb8337a477842fe1d7dd84beffe389ee52ac`.
//!
//! `/simstatus` follows `SimStatusHandler` in
//! `Source/OpenSim.Server.RegionServer/OpenSimBase.cs`.
//! `/monitorstats/<region id>` follows `MonitorModule.StatsPage`.
//! Managed stats follow `StatsManager.HandleStatsRequest`: `cat`, `cont` and
//! `stat` each default to `all` (TB15, #456). `/SStats` follows
//! `WebStatsModule` when `[WebStats] enabled` is true. Prometheus `/metrics`,
//! `/healthz` and `/readyz` are the `[Monitoring]` additions from D18 and stay
//! off unless `Metrics` is set. JSON logs, `LOGDIR` rotation, OTLP and the
//! remote console are P0.13.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{OriginalUri, Path, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::get;
use axum::{Router, middleware};
use ferroan_client::UdpCounters;
use ferroan_http::HTTP_404;
use ferroan_scene::{
    StatsSnapshot, TerrainFrame, VIEWER_SLOT_ACTIVE_PRIM, VIEWER_SLOT_ACTIVE_SCRIPTS,
    VIEWER_SLOT_AGENT_MS, VIEWER_SLOT_AGENT_UPDATES, VIEWER_SLOT_AGENTS, VIEWER_SLOT_FRAME_MS,
    VIEWER_SLOT_IMAGE_MS, VIEWER_SLOT_IN_PACKETS_PER_SECOND, VIEWER_SLOT_NET_MS,
    VIEWER_SLOT_OTHER_MS, VIEWER_SLOT_OUT_PACKETS_PER_SECOND, VIEWER_SLOT_PENDING_DOWNLOADS,
    VIEWER_SLOT_PENDING_UPLOADS, VIEWER_SLOT_PHYSICS_FPS, VIEWER_SLOT_PHYSICS_MS,
    VIEWER_SLOT_SCRIPT_EPS, VIEWER_SLOT_SIM_FPS, VIEWER_SLOT_SIM_SPARE_MS,
    VIEWER_SLOT_TIME_DILATION, VIEWER_SLOT_UNACKED_BYTES,
};
use uuid::Uuid;

use crate::config::MonitoringSettings;

/// Content type OSWebServer applies when a simple stream handler sets none.
const DEFAULT_HTML: &str = "text/html;charset=UTF-8";

/// `Default_Report.RenderJson` for an idle database: OSD strings, insertion order.
const SSTATS_JSON: &str = "{\"totalUsers\":\"0\",\"totalSessions\":\"0\",\"averageClientFPS\":\"0\",\"averageClientMem\":\"0\",\"averageSimFPS\":\"0\",\"averagePingTime\":\"0\",\"totalKBOut\":\"0\",\"totalKBIn\":\"0\"}";

/// Where one monitor's number comes from (`MonitorModule.AddMonitors`,
/// 138–311 at Pin10 `7dbaf74dd6`).
enum MonitorSource {
    /// `SceneGraph.GetRootAgentCount`, read as the last frame left it.
    RootAgents,
    /// `SceneGraph.GetChildAgentCount`.
    ChildAgents,
    /// `SceneGraph.GetTotalObjectsCount`.
    TotalPrims,
    /// One slot of `Scene.StatsReporter.LastReportedSimStats`, the array the
    /// reporter replaces every three seconds and `SendSimStats` reads. The
    /// slot is 0 while the region measures no counter for it, which is the
    /// constant P0.12 emitted.
    Slot(usize),
    /// A number the scene cannot count. `GCMemoryMonitor` reads
    /// `GC.GetTotalMemory(false)`, `PWSMemoryMonitor` the process private
    /// working set and `ThreadCountMonitor` the process thread count, which
    /// are .NET runtime measures this server has no equivalent of.
    /// `PhysicsFrameMonitor`, `PhysicsUpdateFrameMonitor`, `TotalFrameMonitor`,
    /// `EventFrameMonitor`, `LandFrameMonitor` and `LastFrameTimeMonitor` read
    /// the `Scene.Monitor*` fields (`Scene.cs` 791–800), per-frame stopwatch
    /// readings this region does not take. Each stays at the constant.
    Unmeasured,
}

/// `IMonitor.GetFriendlyValue`'s format for one monitor.
///
/// The two whole-unit forms differ, and the probe on .NET 10.0.14 settled
/// which: `(int)GetValue()` truncates toward zero (`(int)2.999` is 2), while
/// `ToString("0.")` rounds half away from zero and prints no decimal point
/// (`(2.999).ToString("0.")` is "3", `(0.75).ToString("0.")` is "1").
enum MonitorValue {
    /// `(int)GetValue() + "<suffix>"`: a truncation toward zero.
    Truncated(&'static str),
    /// `(int)(GetValue() / (1024 * 1024)) + "<suffix>"`.
    Mebi(&'static str),
    /// `GetValue().ToString("0.")`: whole units, half away from zero, and no
    /// decimal point. The two names that use it carry an empty suffix.
    Rounded(&'static str),
    /// `GetValue().ToString("0.#")`.
    Tenth,
    /// `string.Format("{0} per second", GetValue())`.
    PerSecond,
    /// `string.Format("{0}", GetValue())`.
    Plain,
    /// `string.Format("{0:0.###} ms", GetValue())`.
    Millis,
}

/// One `MonitorModule.AddMonitors` entry, in the order the module adds it:
/// `GetName()` is the `/monitorstats` element name, `GetFriendlyName()` and
/// `GetFriendlyValue()` are what `monitor report` prints (313–328).
///
/// The nineteen `GenericMonitor` entries carry their own name as the friendly
/// name. `GenericMonitor`'s constructor takes a friendly name and assigns
/// `FriendlyName = name` anyway (`GenericMonitor.cs` 41–50 at Pin10
/// `7dbaf74dd6`), so the recording names them `TimeDilationMonitor`,
/// `SimFPSMonitor` and the rest, and `monitor report` prints those.
struct Monitor {
    name: &'static str,
    friendly: &'static str,
    source: MonitorSource,
    value: MonitorValue,
}

/// `MonitorModule.AddMonitors` order. `GetName()` is the element name.
const MONITORS: &[Monitor] = &[
    Monitor {
        name: "AgentCountMonitor",
        friendly: "Root Agent Count",
        source: MonitorSource::RootAgents,
        value: MonitorValue::Truncated(" agent(s)"),
    },
    Monitor {
        name: "ChildAgentCountMonitor",
        friendly: "Child Agent Count",
        source: MonitorSource::ChildAgents,
        value: MonitorValue::Truncated(" child agent(s)"),
    },
    Monitor {
        name: "GCMemoryMonitor",
        friendly: "GC Reported Memory",
        source: MonitorSource::Unmeasured,
        value: MonitorValue::Mebi("MB (Global)"),
    },
    Monitor {
        name: "ObjectCountMonitor",
        friendly: "Total Objects Count",
        source: MonitorSource::TotalPrims,
        value: MonitorValue::Truncated(" Object(s)"),
    },
    Monitor {
        name: "PhysicsFrameMonitor",
        friendly: "Total Physics Frame Time",
        source: MonitorSource::Unmeasured,
        value: MonitorValue::Truncated("ms"),
    },
    Monitor {
        name: "PhysicsUpdateFrameMonitor",
        friendly: "Physics Update Frame Time",
        source: MonitorSource::Unmeasured,
        value: MonitorValue::Truncated("ms"),
    },
    Monitor {
        name: "PWSMemoryMonitor",
        friendly: "Private Working Set Memory",
        source: MonitorSource::Unmeasured,
        value: MonitorValue::Mebi("MB (Global)"),
    },
    Monitor {
        name: "ThreadCountMonitor",
        friendly: "Total Threads",
        source: MonitorSource::Unmeasured,
        value: MonitorValue::Truncated(" Thread(s) (Global)"),
    },
    Monitor {
        name: "TotalFrameMonitor",
        friendly: "Total Frame Time",
        source: MonitorSource::Unmeasured,
        value: MonitorValue::Truncated("ms"),
    },
    Monitor {
        name: "EventFrameMonitor",
        friendly: "Total Event Frame Time",
        source: MonitorSource::Unmeasured,
        value: MonitorValue::Truncated("ms"),
    },
    Monitor {
        name: "LandFrameMonitor",
        friendly: "Land Frame Time",
        source: MonitorSource::Unmeasured,
        value: MonitorValue::Truncated("ms"),
    },
    Monitor {
        name: "LastFrameTimeMonitor",
        friendly: "Last Completed Frame At",
        source: MonitorSource::Unmeasured,
        value: MonitorValue::Truncated("ms ago"),
    },
    Monitor {
        name: "TimeDilationMonitor",
        friendly: "TimeDilationMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_TIME_DILATION),
        value: MonitorValue::Tenth,
    },
    Monitor {
        name: "SimFPSMonitor",
        friendly: "SimFPSMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_SIM_FPS),
        value: MonitorValue::Tenth,
    },
    Monitor {
        name: "PhysicsFPSMonitor",
        friendly: "PhysicsFPSMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_PHYSICS_FPS),
        value: MonitorValue::Tenth,
    },
    Monitor {
        name: "AgentUpdatesPerSecondMonitor",
        friendly: "AgentUpdatesPerSecondMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_AGENT_UPDATES),
        value: MonitorValue::PerSecond,
    },
    Monitor {
        name: "ActiveObjectCountMonitor",
        friendly: "ActiveObjectCountMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_ACTIVE_PRIM),
        value: MonitorValue::Rounded(""),
    },
    Monitor {
        name: "ActiveScriptsMonitor",
        friendly: "ActiveScriptsMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_ACTIVE_SCRIPTS),
        value: MonitorValue::Rounded(""),
    },
    Monitor {
        name: "ScriptEventsPerSecondMonitor",
        friendly: "ScriptEventsPerSecondMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_SCRIPT_EPS),
        value: MonitorValue::PerSecond,
    },
    Monitor {
        name: "InPacketsPerSecondMonitor",
        friendly: "InPacketsPerSecondMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_IN_PACKETS_PER_SECOND),
        value: MonitorValue::PerSecond,
    },
    Monitor {
        name: "OutPacketsPerSecondMonitor",
        friendly: "OutPacketsPerSecondMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_OUT_PACKETS_PER_SECOND),
        value: MonitorValue::PerSecond,
    },
    Monitor {
        name: "UnackedBytesMonitor",
        friendly: "UnackedBytesMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_UNACKED_BYTES),
        value: MonitorValue::Plain,
    },
    Monitor {
        name: "PendingDownloadsMonitor",
        friendly: "PendingDownloadsMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_PENDING_DOWNLOADS),
        value: MonitorValue::Plain,
    },
    Monitor {
        name: "PendingUploadsMonitor",
        friendly: "PendingUploadsMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_PENDING_UPLOADS),
        value: MonitorValue::Plain,
    },
    Monitor {
        name: "TotalFrameTimeMonitor",
        friendly: "TotalFrameTimeMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_FRAME_MS),
        value: MonitorValue::Millis,
    },
    Monitor {
        name: "NetFrameTimeMonitor",
        friendly: "NetFrameTimeMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_NET_MS),
        value: MonitorValue::Millis,
    },
    Monitor {
        name: "PhysicsFrameTimeMonitor",
        friendly: "PhysicsFrameTimeMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_PHYSICS_MS),
        value: MonitorValue::Millis,
    },
    Monitor {
        name: "SimulationFrameTimeMonitor",
        friendly: "SimulationFrameTimeMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_FRAME_MS),
        value: MonitorValue::Millis,
    },
    Monitor {
        name: "AgentFrameTimeMonitor",
        friendly: "AgentFrameTimeMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_AGENT_MS),
        value: MonitorValue::Millis,
    },
    Monitor {
        name: "ImagesFrameTimeMonitor",
        friendly: "ImagesFrameTimeMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_IMAGE_MS),
        value: MonitorValue::Millis,
    },
    Monitor {
        name: "SpareFrameTimeMonitor",
        friendly: "SpareFrameTimeMonitor",
        source: MonitorSource::Slot(VIEWER_SLOT_SIM_SPARE_MS),
        value: MonitorValue::Millis,
    },
];

/// `RegisterStatsManagerRegionStatistics` names. Sorted, as `SortedDictionary` emits them.
const MANAGED_STATS: &[&str] = &[
    "ActivePrims",
    "ActiveScripts",
    "AgentTime",
    "AgentUpdates",
    "ChildAgents",
    "FrameTime",
    "ImageTime",
    "NetTime",
    "NPCs",
    "OtherTime",
    "PhysicsFPS",
    "PhysicsTime",
    "RootAgents",
    "ScriptEPS",
    "SimFPS",
    "SimSpareMS",
    "SlowFrames",
    "TimeDilation",
    "TotalPrims",
];

struct HttpCount {
    route: &'static str,
    status: u16,
    count: u64,
}

/// Gauges and counters for one region process.
pub struct RegionMeters {
    root_agents: AtomicU64,
    child_agents: AtomicU64,
    circuits: AtomicU64,
    udp: Arc<UdpCounters>,
    eq_polls: AtomicU64,
    eq_events: AtomicU64,
    http: Mutex<Vec<HttpCount>>,
    registered: AtomicBool,
    managed_prefix: Mutex<String>,
}

impl RegionMeters {
    pub fn new() -> Self {
        Self {
            root_agents: AtomicU64::new(0),
            child_agents: AtomicU64::new(0),
            circuits: AtomicU64::new(0),
            udp: Arc::new(UdpCounters::default()),
            eq_polls: AtomicU64::new(0),
            eq_events: AtomicU64::new(0),
            http: Mutex::new(Vec::new()),
            registered: AtomicBool::new(false),
            managed_prefix: Mutex::new(String::new()),
        }
    }

    pub fn udp(&self) -> Arc<UdpCounters> {
        self.udp.clone()
    }

    /// Circuits, agent counts and UDP totals for a diagnostic dump.
    pub fn diag_lines(&self) -> String {
        format!(
            "circuits: {}\nroot_agents: {}\nchild_agents: {}\npackets_in: {}\nunacked: {}\n",
            self.circuits.load(Ordering::Relaxed),
            self.root_agents.load(Ordering::Relaxed),
            self.child_agents.load(Ordering::Relaxed),
            self.udp.packets_in.load(Ordering::Relaxed),
            self.udp.unacked.load(Ordering::Relaxed),
        )
    }

    pub fn set_managed_prefix(&self, prefix: &str) {
        *self
            .managed_prefix
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = prefix.to_owned();
    }

    /// Root agents, child agents kept after a source hop, and circuits.
    pub fn set_agents(&self, root: u64, child: u64, circuits: u64) {
        self.root_agents.store(root, Ordering::Relaxed);
        self.child_agents.store(child, Ordering::Relaxed);
        self.circuits.store(circuits, Ordering::Relaxed);
    }

    pub fn set_registered(&self, registered: bool) {
        self.registered.store(registered, Ordering::Relaxed);
    }

    pub fn registered(&self) -> bool {
        self.registered.load(Ordering::Relaxed)
    }

    pub fn record_http(&self, route: &'static str, status: u16) {
        let mut rows = self
            .http
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(row) = rows
            .iter_mut()
            .find(|row| row.route == route && row.status == status)
        {
            row.count = row.count.saturating_add(1);
            return;
        }
        if rows.len() < 64 {
            rows.push(HttpCount {
                route,
                status,
                count: 1,
            });
        }
    }

    pub fn note_event_poll(&self) {
        self.eq_polls.fetch_add(1, Ordering::Relaxed);
    }
}

impl Default for RegionMeters {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct StatusState {
    region_id: Uuid,
    region_name: String,
    monitor_enabled: bool,
    managed_uri: String,
    managed_password: String,
    web_stats: bool,
    meters: Arc<RegionMeters>,
    /// The scene, when the region loaded one. The monitor page, the managed
    /// stats and `monitor report` read their figures from it (Q700).
    frame: Option<Arc<TerrainFrame>>,
}

impl StatusState {
    pub fn new(
        region_id: Uuid,
        region_name: String,
        monitoring: &MonitoringSettings,
        meters: Arc<RegionMeters>,
        frame: Option<Arc<TerrainFrame>>,
    ) -> Self {
        if !monitoring.managed_stats_uri.is_empty() {
            meters.set_managed_prefix(&format!("/{}", monitoring.managed_stats_uri));
        }
        Self {
            region_id,
            region_name,
            monitor_enabled: monitoring.monitor_enabled,
            managed_uri: monitoring.managed_stats_uri.clone(),
            managed_password: monitoring.managed_stats_password.clone(),
            web_stats: monitoring.web_stats,
            meters,
            frame,
        }
    }

    pub fn meters(&self) -> Arc<RegionMeters> {
        self.meters.clone()
    }

    /// The figures this region publishes (Q700).
    ///
    /// `MonitorModule` reads `m_scene.SceneGraph` and
    /// `m_scene.StatsReporter.LastReportedSimStats` (138–311 and 404–426 at
    /// Pin10 `7dbaf74dd6`). A region with no scene has neither, and publishes
    /// the zeros the initial array and the empty scene graph hold.
    pub fn figures(&self) -> StatsSnapshot {
        published_figures(self.frame.as_deref())
    }
}

/// The figures a region publishes (Q700): the scene's snapshot when it
/// loaded one, or the all-zero array the pin's field starts as when it
/// loaded none. [`StatusState::figures`] and the `monitor report` console
/// command read through this, so the page and the console cannot drift.
pub fn published_figures(frame: Option<&TerrainFrame>) -> StatsSnapshot {
    frame.map_or_else(StatsSnapshot::default, |frame| frame.stats_snapshot())
}

pub fn region_router(state: StatusState) -> Router {
    let mut router = Router::new().route("/simstatus", axum::routing::any(simstatus));
    if state.monitor_enabled {
        router = router.route("/monitorstats/{id}", axum::routing::any(monitor));
    }
    if !state.managed_uri.is_empty() {
        let root = format!("/{}", state.managed_uri);
        let slash = format!("/{}/", state.managed_uri);
        let rest = format!("/{}/{{*rest}}", state.managed_uri);
        router = router
            .route(&root, axum::routing::any(managed))
            .route(&slash, axum::routing::any(managed))
            .route(&rest, axum::routing::any(managed));
    }
    if state.web_stats {
        router = router
            .route("/SStats", axum::routing::any(sstats))
            .route("/SStats/{*rest}", axum::routing::any(sstats));
    }
    router.with_state(state)
}

pub fn metrics_router(meters: Arc<RegionMeters>) -> Router {
    Router::new()
        .route("/metrics", get(metrics))
        .route("/diag", get(diag))
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .with_state(meters)
}

pub fn with_request_counts(router: Router, meters: Arc<RegionMeters>) -> Router {
    router.layer(middleware::from_fn(move |request: Request, next: Next| {
        let meters = meters.clone();
        async move { count_request(meters, request, next).await }
    }))
}

async fn count_request(meters: Arc<RegionMeters>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let response = next.run(request).await;
    let status = response.status().as_u16();
    meters.record_http(route_label(&path, &meters), status);
    if path.starts_with("/CE/") {
        meters.note_event_poll();
    }
    response
}

fn route_label(path: &str, meters: &RegionMeters) -> &'static str {
    let managed = meters
        .managed_prefix
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    if path == "/simstatus" {
        "/simstatus"
    } else if path.starts_with("/monitorstats/") {
        "/monitorstats"
    } else if path == "/SStats" || path.starts_with("/SStats/") {
        "/SStats"
    } else if path.starts_with("/agent/") {
        "/agent"
    } else if path.starts_with("/CE/") {
        "/CE"
    } else if path.starts_with("/CAPS/") {
        "/CAPS"
    } else if !managed.is_empty() && (path == managed || path.starts_with(&format!("{managed}/"))) {
        "/managed-stats"
    } else {
        "other"
    }
}

async fn simstatus() -> Response {
    // SimStatusHandler leaves the content type unset. OSWebServer then sends
    // text/html;charset=UTF-8.
    raw(StatusCode::OK, Some(DEFAULT_HTML), "OK")
}

async fn monitor(
    State(state): State<StatusState>,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
    request: Request,
) -> Response {
    if !monitor_target(&state, &id) {
        return raw(StatusCode::NOT_FOUND, Some(DEFAULT_HTML), Vec::new());
    }
    if request.method() != axum::http::Method::GET {
        return raw(StatusCode::NOT_FOUND, Some(DEFAULT_HTML), Vec::new());
    }
    if let Some(name) = query_first(uri.query(), "monitor") {
        let figures = state.figures();
        return match monitor_value(&figures, &name) {
            Some(value) => raw(StatusCode::OK, Some(DEFAULT_HTML), value),
            None => raw(StatusCode::NOT_FOUND, Some(DEFAULT_HTML), Vec::new()),
        };
    }
    raw(
        StatusCode::OK,
        Some("text/xml"),
        monitor_document(&state.figures()),
    )
}

fn monitor_target(state: &StatusState, id: &str) -> bool {
    id == state.region_id.to_string() || percent_decode(id) == state.region_name
}

/// `StatsPage`'s `?monitor=<name>` answer: `monitor.GetValue().ToString()`.
fn monitor_value(figures: &StatsSnapshot, name: &str) -> Option<String> {
    let value = monitor_number(figures, name)?;
    Some(csharp_real(value))
}

fn monitor_number(figures: &StatsSnapshot, name: &str) -> Option<f64> {
    MONITORS
        .iter()
        .find(|monitor| monitor.name == name)
        .map(|monitor| monitor_figure(figures, monitor))
}

/// One monitor's number (Q700): the scene graph's count or one slot of the
/// reporter's published array, and 0 for a name the scene cannot count.
fn monitor_figure(figures: &StatsSnapshot, monitor: &Monitor) -> f64 {
    match monitor.source {
        MonitorSource::RootAgents => f64::from(figures.root_agents),
        MonitorSource::ChildAgents => f64::from(figures.child_agents),
        MonitorSource::TotalPrims => f64::from(figures.total_prims),
        MonitorSource::Slot(slot) => f64::from(figures.stat(slot)),
        MonitorSource::Unmeasured => 0.0,
    }
}

/// `StatsPage`'s document: every static monitor in `AddMonitors` order.
///
/// The pin appends `GetExtraSimStats` after them (380–383 at Pin10
/// `7dbaf74dd6`). Ferroan's reporter measures no extra stat, so nothing is
/// appended; the pin's two keys appear only when a physics scene exists
/// (`SimStatsReporter.cs` 415–421).
fn monitor_document(figures: &StatsSnapshot) -> String {
    let mut xml = String::from("<data>");
    for monitor in MONITORS {
        let text = csharp_real(monitor_figure(figures, monitor));
        xml.push('<');
        xml.push_str(monitor.name);
        xml.push('>');
        xml.push_str(&text);
        xml.push_str("</");
        xml.push_str(monitor.name);
        xml.push('>');
    }
    xml.push_str("</data>");
    xml
}

/// The remote console's help entry for `monitor report`, in the shape
/// `Bakes::DELETE_HELP` uses. `MonitorModule.AddRegion` registers the command
/// with the help text and description the pin's `Scene.AddCommand` call carries
/// (91–94 at Pin10 `7dbaf74dd6`).
pub const MONITOR_REPORT_HELP: &str = r#"<Level Name="monitor"><Level Name="report"><Command><Module>General</Module><Shared>False</Shared><HelpText>monitor report</HelpText><LongHelp>Returns a variety of statistics about the current region and/or simulator</LongHelp><Description></Description></Command></Level></Level>"#;

/// `monitor report`'s figures: `DebugMonitors` (313–328 at Pin10
/// `7dbaf74dd6`), one line per static monitor, in `AddMonitors` order.
///
/// `[MONITOR MODULE]: {0} reports {1} = {2}` with the region name,
/// `GetFriendlyName()` and `GetFriendlyValue()`. The pin prints the extra sim
/// stats after them; Ferroan measures none, so it prints none.
pub fn monitor_report(region_name: &str, figures: &StatsSnapshot) -> String {
    let mut out = String::new();
    for monitor in MONITORS {
        let value = monitor_figure(figures, monitor);
        out.push_str(&format!(
            "[MONITOR MODULE]: {region_name} reports {} = {}\n",
            monitor.friendly,
            friendly_value(monitor, value)
        ));
    }
    out
}

/// Wires `monitor report` onto the remote console the way
/// `MonitorModule.AddRegion` does at the pin: the command is registered
/// unconditionally (`MonitorModule.cs` 91–94 at Pin10 `7dbaf74dd6`), and a
/// region that loaded no scene prints the zeros [`published_figures`] falls
/// back to — the same figures the monitor page and the managed stats serve.
///
/// `main.rs` calls this, and the console test drives it the same way, so the
/// registration, the closure and the help entry are one piece of code.
pub fn register_monitor_report(
    log_guard: &ferroan_log::Guard,
    region_name: &str,
    frame: Option<&Arc<TerrainFrame>>,
) {
    let region_name = region_name.to_owned();
    let frame = frame.cloned();
    log_guard.register_console_command(&["monitor", "report"], MONITOR_REPORT_HELP, move |_args| {
        let figures = published_figures(frame.as_deref());
        monitor_report(&region_name, &figures)
    });
}

/// `GetFriendlyValue`'s text for one monitor's figure.
fn friendly_value(monitor: &Monitor, value: f64) -> String {
    match monitor.value {
        MonitorValue::Truncated(suffix) => format!("{}{suffix}", truncated(value)),
        MonitorValue::Rounded(suffix) => format!("{}{suffix}", dot_net_fixed(value, 0)),
        MonitorValue::Mebi(suffix) => {
            format!("{}{suffix}", truncated(value / (1024.0 * 1024.0)))
        }
        MonitorValue::Tenth => dot_net_fixed(value, 1),
        MonitorValue::PerSecond => format!("{} per second", csharp_real(value)),
        MonitorValue::Plain => csharp_real(value),
        MonitorValue::Millis => format!("{} ms", dot_net_fixed(value, 3)),
    }
}

/// C#'s `(int)` cast: toward zero. Where the double is outside the `int`
/// range the cast is unspecified at the pin and Rust saturates here; no
/// monitor's figure reaches that.
fn truncated(value: f64) -> i32 {
    value as i32
}

/// .NET's custom fixed-point format: the exact value rounded half away from
/// zero to `places` decimals, trailing zeros dropped and the point dropped
/// with them. That is `"0.#"` (1), `"0."` (0) and `"0.###"` (3).
///
/// `f64::round` is half away from zero, which is what the probe on .NET
/// 10.0.14 showed (`(1.25).ToString("0.#")` is "1.3", not "1.2"). Rust's
/// `{:.1}` rounds a tie to even and would print "1.2", so the rounding is
/// done on the scaled value and the digits are written out.
fn dot_net_fixed(value: f64, places: u32) -> String {
    if !value.is_finite() {
        // A custom format prints NaN and the infinities as the general format
        // does. The reporter maps a NaN dilation to 0, so this is a guard.
        return csharp_real(value);
    }
    let scale = 10f64.powi(i32::try_from(places).unwrap_or(0));
    let units = value * scale;
    // `-0.0 < 0.0` is false, so a negative zero keeps no sign.
    let sign = if units < 0.0 { "-" } else { "" };
    let units = units.abs().round() as u128;
    let scale = scale as u128;
    let mut text = format!("{sign}{}", units / scale);
    let fraction = units % scale;
    if fraction > 0 {
        let digits = format!("{fraction:0width$}", width = places as usize);
        let digits = digits.trim_end_matches('0');
        text.push('.');
        text.push_str(digits);
    }
    text
}

async fn managed(State(state): State<StatusState>, OriginalUri(uri): OriginalUri) -> Response {
    let pass = query_first(uri.query(), "pass").unwrap_or_default();
    if !state.managed_password.is_empty() && pass != state.managed_password {
        let mut response = raw(StatusCode::OK, Some("text/plain"), "Access denied");
        response.headers_mut().insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            header::HeaderValue::from_static("*"),
        );
        return response;
    }
    // HandleStatsRequest reads cat, cont and stat independently. A missing
    // name is AllSubCommand ("all"). cont is the container (TB15, #456).
    let category = query_first(uri.query(), "cat").unwrap_or_else(|| "all".to_owned());
    let container = query_first(uri.query(), "cont").unwrap_or_else(|| "all".to_owned());
    let stat = query_first(uri.query(), "stat").unwrap_or_else(|| "all".to_owned());
    let mut body = managed_json(&state, &state.figures(), &category, &container, &stat);
    if let Some(callback) = query_first(uri.query(), "callback")
        && callback.len() <= 128
        && !callback.bytes().any(|byte| byte == b'\r' || byte == b'\n')
    {
        body = format!("{callback}({body});");
    }
    let mut response = raw(StatusCode::OK, Some("text/json"), body);
    response.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        header::HeaderValue::from_static("*"),
    );
    response
}

fn managed_json(
    state: &StatusState,
    figures: &StatsSnapshot,
    category: &str,
    container: &str,
    stat: &str,
) -> String {
    if !selector_matches(category, "scene") {
        return "{}".to_owned();
    }
    let mut containers = String::new();
    if selector_matches(container, &state.region_name) {
        let mut stats = String::new();
        let mut first = true;
        for name in MANAGED_STATS {
            if !selector_matches(stat, name) {
                continue;
            }
            if !first {
                stats.push(',');
            }
            first = false;
            let value = managed_value(figures, name);
            stats.push_str(&json_string(name));
            stats.push_str(":{\"Value\":");
            stats.push_str(&osd_real(value));
            stats.push('}');
        }
        containers.push_str(&json_string(&state.region_name));
        containers.push_str(":{");
        containers.push_str(&stats);
        containers.push('}');
    }
    format!("{{\"scene\":{{{containers}}}}}")
}

/// One managed stat's value (Q700), from `RegisterStatsManagerRegionStatistics`
/// (`MonitorModule.cs` 404–426 at Pin10 `7dbaf74dd6`) and the `SlowFrames`
/// stat the reporter registers (`SimStatsReporter.cs` 202–214).
///
/// The pin's six scene-graph counts are read as the last frame left them, and
/// its twelve array-backed values read the reporter's published array — the
/// same floats `SendSimStats` sends. One differs in source: the pin reads
/// `ActiveScripts` from `SceneGraph.GetActiveScriptsCount()` (411) while
/// Ferroan reads the published slot, which `SimStatsReporter.cs` 365 and 387
/// fill from that same call, so the number is the one the pin publishes.
///
/// Two notes on the pin. `AgentTime` reads `StatsIndex.Agents`, the root
/// agent count, not `StatsIndex.AgentMS` (422) — Ferroan follows the cited
/// slot, so `AgentTime` equals `RootAgents` here as it would at the pin. And
/// the pin's closures capture the array once at registration, before the
/// first report replaces it (`SimStatsReporter.cs` 123, 258 and 403), so its
/// twelve array-backed managed values stay at the zeros that array held.
/// Ferroan reads the current report instead, which is what the row asks for;
/// the capture is recorded in `docs/TRANQUILLITY_BUGS.md`.
fn managed_value(figures: &StatsSnapshot, name: &str) -> f64 {
    match name {
        "RootAgents" => f64::from(figures.root_agents),
        "ChildAgents" => f64::from(figures.child_agents),
        "NPCs" => f64::from(figures.npcs),
        "TotalPrims" => f64::from(figures.total_prims),
        "ActivePrims" => f64::from(figures.active_prims),
        "ActiveScripts" => f64::from(figures.stat(VIEWER_SLOT_ACTIVE_SCRIPTS)),
        "TimeDilation" => f64::from(figures.stat(VIEWER_SLOT_TIME_DILATION)),
        "SimFPS" => f64::from(figures.stat(VIEWER_SLOT_SIM_FPS)),
        "PhysicsFPS" => f64::from(figures.stat(VIEWER_SLOT_PHYSICS_FPS)),
        "AgentUpdates" => f64::from(figures.stat(VIEWER_SLOT_AGENT_UPDATES)),
        "FrameTime" => f64::from(figures.stat(VIEWER_SLOT_FRAME_MS)),
        "NetTime" => f64::from(figures.stat(VIEWER_SLOT_NET_MS)),
        "OtherTime" => f64::from(figures.stat(VIEWER_SLOT_OTHER_MS)),
        "PhysicsTime" => f64::from(figures.stat(VIEWER_SLOT_PHYSICS_MS)),
        "AgentTime" => f64::from(figures.stat(VIEWER_SLOT_AGENTS)),
        "ImageTime" => f64::from(figures.stat(VIEWER_SLOT_IMAGE_MS)),
        "ScriptEPS" => f64::from(figures.stat(VIEWER_SLOT_SCRIPT_EPS)),
        "SimSpareMS" => f64::from(figures.stat(VIEWER_SLOT_SIM_SPARE_MS)),
        // `SlowFrames` counts the frames longer than 120% of the target frame
        // time (`SimStatsReporter.cs` 200 and 475 at Pin10 `7dbaf74dd6`).
        // Ferroan's frame loop paces itself against `FRAME_TIME` but measures
        // no per-frame duration, so this region takes no such reading and the
        // count stays at the constant P0.12 emits. `docs/found/Q700.md`
        // records what closing the gap would take.
        _ => 0.0,
    }
}

fn selector_matches(selector: &str, name: &str) -> bool {
    selector.is_empty() || selector == "all" || selector == name
}

async fn sstats(State(_state): State<StatusState>, OriginalUri(uri): OriginalUri) -> Response {
    let path = uri.path();
    // WebStatsModule keeps paths of length 9 or less (`/SStats` and `/SStats/`)
    // on default.report, and drops the first 8 bytes of a longer path.
    let report = if path.len() > 9 {
        path.get(8..).unwrap_or("")
    } else {
        "default.report"
    };
    if report != "default.report" {
        return raw(StatusCode::NOT_FOUND, Some("text/html"), HTTP_404);
    }
    let json = query_first(uri.query(), "json").is_some();
    if json {
        // Pin5's query uses COALESCE, so an empty table succeeds (TB16, #456).
        // Ferroan has no viewer-stats database, so the idle summary is that
        // zero document. The n_in/n_out alias swap in the C# query is unchanged.
        return raw(StatusCode::OK, Some("text/json"), SSTATS_JSON);
    }
    raw(StatusCode::OK, Some("text/html"), default_report_html())
}

fn default_report_html() -> String {
    // Markers from Default_Report.rep_Default_report_view. The SQLite
    // viewer-stats database is not ported; idle counters stay 0.
    "<HTML><HEAD><STYLE>\nTABLE.defaultr { }\nTR.defaultr { padding: 5px; }\n</STYLE></HEAD><BODY>\
         <TABLE class=\"defaultr\"><TR class=\"defaultr\"><TD class=\"header\"># Users Total</TD>\
         <TD class=\"header\"># Sessions Total</TD><TD class=\"header\">Avg Client FPS</TD>\
         <TD class=\"header\">Avg Client Mem Use</TD><TD class=\"header\">Avg Sim FPS</TD>\
         <TD class=\"header\">Avg Ping</TD><TD class=\"header\">KB Out Total</TD>\
         <TD class=\"header\">KB In Total</TD></TR>\
         <TR class=\"defaultr\"><TD class=\"content\">0</TD><TD class=\"content\">0</TD>\
         <TD class=\"content\">0</TD><TD class=\"content\">0</TD><TD class=\"content\">0</TD>\
         <TD class=\"content\">0</TD><TD class=\"content\">0</TD><TD class=\"content\">0</TD></TR></TABLE></BODY></HTML>"
        .to_string()
}

async fn metrics(State(meters): State<Arc<RegionMeters>>) -> Response {
    raw(
        StatusCode::OK,
        Some("text/plain; version=0.0.4"),
        prometheus(&meters),
    )
}

async fn diag() -> Response {
    raw(
        StatusCode::OK,
        Some("text/plain; charset=utf-8"),
        ferroan_diag::render(),
    )
}

async fn healthz() -> Response {
    raw(StatusCode::OK, Some("text/plain"), "ok\n")
}

async fn readyz(State(meters): State<Arc<RegionMeters>>) -> Response {
    if meters.registered() {
        raw(StatusCode::OK, Some("text/plain"), "ok\n")
    } else {
        raw(
            StatusCode::SERVICE_UNAVAILABLE,
            Some("text/plain"),
            "unregistered\n",
        )
    }
}

fn prometheus(meters: &RegionMeters) -> String {
    let root = meters.root_agents.load(Ordering::Relaxed);
    let child = meters.child_agents.load(Ordering::Relaxed);
    let circuits = meters.circuits.load(Ordering::Relaxed);
    let polls = meters.eq_polls.load(Ordering::Relaxed);
    let events = meters.eq_events.load(Ordering::Relaxed);
    let registered = u64::from(meters.registered());
    let packets_in = meters.udp.packets_in.load(Ordering::Relaxed);
    let bytes_in = meters.udp.bytes_in.load(Ordering::Relaxed);
    let packets_out = meters.udp.packets_out.load(Ordering::Relaxed);
    let bytes_out = meters.udp.bytes_out.load(Ordering::Relaxed);
    let resends = meters.udp.resends.load(Ordering::Relaxed);
    let unacked = meters.udp.unacked.load(Ordering::Relaxed);
    let mut text = String::new();
    gauge(
        &mut text,
        "ferroan_region_root_agents",
        "Root agents in this region.",
        root,
    );
    gauge(
        &mut text,
        "ferroan_region_child_agents",
        "Child agents. A source hop demotes its root into one and keeps the circuit.",
        child,
    );
    gauge(
        &mut text,
        "ferroan_region_circuits",
        "Circuits reserved by an active session.",
        circuits,
    );
    counter(
        &mut text,
        "ferroan_region_udp_packets_in_total",
        "UDP datagrams received.",
        packets_in,
    );
    counter(
        &mut text,
        "ferroan_region_udp_bytes_in_total",
        "UDP payload bytes received.",
        bytes_in,
    );
    counter(
        &mut text,
        "ferroan_region_udp_packets_out_total",
        "UDP datagrams sent.",
        packets_out,
    );
    counter(
        &mut text,
        "ferroan_region_udp_bytes_out_total",
        "UDP payload bytes sent.",
        bytes_out,
    );
    counter(
        &mut text,
        "ferroan_region_udp_resends_total",
        "Reliable UDP payloads resent.",
        resends,
    );
    gauge(
        &mut text,
        "ferroan_region_udp_unacked",
        "Reliable UDP payloads waiting for acknowledgement.",
        unacked,
    );
    counter(
        &mut text,
        "ferroan_region_event_queue_polls_total",
        "Event-queue polls on /CE/.",
        polls,
    );
    counter(
        &mut text,
        "ferroan_region_event_queue_events_total",
        "Event-queue events enqueued. The source hop enqueues TeleportFinish on the agent queue. This counter stays 0.",
        events,
    );
    gauge(
        &mut text,
        "ferroan_region_frame_seconds",
        "Last scene frame time in seconds. Ferroan has no scene frame loop yet, so this stays 0.",
        0,
    );
    gauge(
        &mut text,
        "ferroan_region_frame_rate",
        "Scene frames per second. Ferroan has no scene frame loop yet, so this stays 0.",
        0,
    );
    text.push_str("# HELP ferroan_region_http_requests_total HTTP requests by route and status.\n");
    text.push_str("# TYPE ferroan_region_http_requests_total counter\n");
    let rows = meters
        .http
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    for row in rows.iter() {
        let route = row.route;
        let status = row.status;
        let count = row.count;
        text.push_str(&format!(
            "ferroan_region_http_requests_total{{route=\"{route}\",status=\"{status}\"}} {count}\n"
        ));
    }
    drop(rows);
    gauge(
        &mut text,
        "ferroan_region_registered",
        "1 after the region is registered with the grid.",
        registered,
    );
    text.push_str(&ferroan_diag::metrics());
    text
}

fn gauge(text: &mut String, name: &str, help: &str, value: u64) {
    text.push_str("# HELP ");
    text.push_str(name);
    text.push(' ');
    text.push_str(help);
    text.push('\n');
    text.push_str("# TYPE ");
    text.push_str(name);
    text.push_str(" gauge\n");
    text.push_str(name);
    text.push(' ');
    text.push_str(&value.to_string());
    text.push('\n');
}

fn counter(text: &mut String, name: &str, help: &str, value: u64) {
    text.push_str("# HELP ");
    text.push_str(name);
    text.push(' ');
    text.push_str(help);
    text.push('\n');
    text.push_str("# TYPE ");
    text.push_str(name);
    text.push_str(" counter\n");
    text.push_str(name);
    text.push(' ');
    text.push_str(&value.to_string());
    text.push('\n');
}

fn raw(status: StatusCode, content_type: Option<&str>, body: impl Into<Vec<u8>>) -> Response {
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONNECTION, "close");
    if let Some(content_type) = content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }
    builder
        .body(Body::from(body.into()))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

fn query_first(query: Option<&str>, key: &str) -> Option<String> {
    let query = query?;
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(name) == key {
            return Some(percent_decode(value));
        }
    }
    None
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'+' {
            out.push(b' ');
            index += 1;
            continue;
        }
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2]))
        {
            out.push((high << 4) | low);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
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

/// OSD JSON real: invariant general format, with `.0` when there is no point or exponent.
fn osd_real(value: f64) -> String {
    let text = csharp_real(value);
    if text.contains(['.', 'E', 'e']) {
        text
    } else {
        format!("{text}.0")
    }
}

/// .NET `double.ToString()` general format for the finite values these stats use.
fn csharp_real(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-Infinity".to_owned()
        } else {
            "Infinity".to_owned()
        };
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let text = format!("{value}");
    if text.contains(['e', 'E']) {
        return format!("{value:.15}");
    }
    text
}

/// Bind address for the metrics listener. `None` when `[Monitoring] Metrics` is not set.
pub fn metrics_listen(monitoring: &MonitoringSettings) -> Option<SocketAddr> {
    monitoring.metrics_listen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MonitoringSettings;
    use ferroan_scene::{
        VIEWER_SLOT_CHILD_AGENTS, VIEWER_SLOT_PHYSICS_STEP_MS, VIEWER_SLOT_SCRIPT_MS,
        VIEWER_SLOT_TOTAL_PRIM, VIEWER_STAT_IDS,
    };
    use std::net::Ipv4Addr;

    fn state() -> StatusState {
        let meters = Arc::new(RegionMeters::new());
        meters.set_agents(1, 0, 1);
        StatusState::new(
            Uuid::parse_str("6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01").unwrap(),
            "Ferroan Test".to_owned(),
            &MonitoringSettings {
                monitor_enabled: true,
                metrics_listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 9109))),
                managed_stats_uri: "ManagedStats".to_owned(),
                managed_stats_password: "status-test".to_owned(),
                web_stats: true,
            },
            meters,
            None,
        )
    }

    /// A scene's figures with every name the row gives a number distinct, so
    /// a wrong slot or a dropped count changes the page. Slots 4 to 7 carry
    /// the same four counts, as `RegionReport::from_inputs` writes them.
    fn snapshot() -> StatsSnapshot {
        let mut viewer_stats = [0.0_f32; VIEWER_STAT_IDS.len()];
        viewer_stats[VIEWER_SLOT_AGENTS] = 2.0;
        viewer_stats[VIEWER_SLOT_CHILD_AGENTS] = 3.0;
        viewer_stats[VIEWER_SLOT_TOTAL_PRIM] = 5.0;
        viewer_stats[VIEWER_SLOT_ACTIVE_PRIM] = 12.0;
        viewer_stats[VIEWER_SLOT_TIME_DILATION] = 0.75;
        viewer_stats[VIEWER_SLOT_SIM_FPS] = 45.0;
        viewer_stats[VIEWER_SLOT_PHYSICS_FPS] = 30.0;
        viewer_stats[VIEWER_SLOT_AGENT_UPDATES] = 8.0;
        viewer_stats[VIEWER_SLOT_ACTIVE_SCRIPTS] = 7.0;
        viewer_stats[VIEWER_SLOT_SCRIPT_EPS] = 2.5;
        StatsSnapshot {
            viewer_stats,
            root_agents: 2,
            child_agents: 3,
            npcs: 4,
            total_prims: 5,
            active_prims: 6,
        }
    }

    #[test]
    fn monitor_xml_lists_every_static_name_and_the_root_agent() {
        let xml = monitor_document(&snapshot());
        let mut cursor = 0;
        for monitor in MONITORS {
            let start = xml
                .find(&format!("<{}>", monitor.name))
                .unwrap_or_else(|| panic!("{}", monitor.name));
            assert!(start >= cursor, "{}", monitor.name);
            cursor = start;
        }
        assert!(xml.contains("<AgentCountMonitor>2</AgentCountMonitor>"));
        assert!(xml.contains("<ChildAgentCountMonitor>3</ChildAgentCountMonitor>"));
        assert!(xml.contains("<ObjectCountMonitor>5</ObjectCountMonitor>"));
        // The names the scene cannot count stay at the constant P0.12 emitted.
        assert!(xml.contains("<GCMemoryMonitor>0</GCMemoryMonitor>"));
        assert!(xml.contains("<PWSMemoryMonitor>0</PWSMemoryMonitor>"));
        assert!(xml.contains("<ThreadCountMonitor>0</ThreadCountMonitor>"));
        assert!(xml.contains("<TotalFrameMonitor>0</TotalFrameMonitor>"));
        assert!(xml.contains("<LastFrameTimeMonitor>0</LastFrameTimeMonitor>"));
        // The array-backed names read the published report, and the ones the
        // reporter does not fill read 0.
        assert!(xml.contains("<TimeDilationMonitor>0.75</TimeDilationMonitor>"));
        assert!(xml.contains("<SimFPSMonitor>45</SimFPSMonitor>"));
        assert!(xml.contains("<PhysicsFPSMonitor>30</PhysicsFPSMonitor>"));
        assert!(xml.contains("<AgentUpdatesPerSecondMonitor>8</AgentUpdatesPerSecondMonitor>"));
        assert!(xml.contains("<ActiveObjectCountMonitor>12</ActiveObjectCountMonitor>"));
        assert!(xml.contains("<ActiveScriptsMonitor>7</ActiveScriptsMonitor>"));
        assert!(xml.contains("<ScriptEventsPerSecondMonitor>2.5</ScriptEventsPerSecondMonitor>"));
        assert!(xml.contains("<InPacketsPerSecondMonitor>0</InPacketsPerSecondMonitor>"));
        assert!(xml.contains("<UnackedBytesMonitor>0</UnackedBytesMonitor>"));
        assert!(xml.contains("<SpareFrameTimeMonitor>0</SpareFrameTimeMonitor>"));
        assert!(xml.starts_with("<data>"));
        assert!(xml.ends_with("</data>"));
    }

    #[test]
    fn a_region_with_no_scene_publishes_the_zeros() {
        // `StatusState::figures` on a region that loaded no scene: the pin's
        // initial array and an empty scene graph.
        let xml = monitor_document(&state().figures());
        assert!(xml.contains("<AgentCountMonitor>0</AgentCountMonitor>"));
        assert!(xml.contains("<TimeDilationMonitor>0</TimeDilationMonitor>"));
        let body = managed_json(&state(), &StatsSnapshot::default(), "all", "all", "all");
        assert!(body.contains("\"RootAgents\":{\"Value\":0.0}"));
        assert!(body.contains("\"NPCs\":{\"Value\":0.0}"));
    }

    #[test]
    fn every_managed_name_reads_its_own_figure() {
        let body = managed_json(&state(), &snapshot(), "all", "all", "all");
        for (name, value) in [
            ("RootAgents", "2.0"),
            ("ChildAgents", "3.0"),
            ("NPCs", "4.0"),
            ("TotalPrims", "5.0"),
            ("ActivePrims", "6.0"),
            ("ActiveScripts", "7.0"),
            ("TimeDilation", "0.75"),
            ("SimFPS", "45.0"),
            ("PhysicsFPS", "30.0"),
            ("AgentUpdates", "8.0"),
            ("ScriptEPS", "2.5"),
            // `AgentTime` reads `StatsIndex.Agents` at the pin (422), so it
            // carries the root agent count, not a frame time.
            ("AgentTime", "2.0"),
            // The names the scene cannot count stay at the constant.
            ("FrameTime", "0.0"),
            ("NetTime", "0.0"),
            ("OtherTime", "0.0"),
            ("PhysicsTime", "0.0"),
            ("ImageTime", "0.0"),
            ("SimSpareMS", "0.0"),
            ("SlowFrames", "0.0"),
        ] {
            assert!(
                body.contains(&format!("\"{name}\":{{\"Value\":{value}}}")),
                "{name} = {value} in {body}"
            );
        }
        // Every name the fixture lists is covered, so a dropped name fails.
        for name in MANAGED_STATS {
            assert!(body.contains(&format!("\"{name}\":")), "{name} missing");
        }
    }

    #[test]
    fn monitor_report_prints_the_pinned_lines() {
        let report = monitor_report("Ferroan Test", &snapshot());
        let lines: Vec<&str> = report.lines().collect();
        assert_eq!(lines.len(), MONITORS.len(), "{report}");
        assert_eq!(
            lines[0],
            "[MONITOR MODULE]: Ferroan Test reports Root Agent Count = 2 agent(s)"
        );
        assert_eq!(
            lines[1],
            "[MONITOR MODULE]: Ferroan Test reports Child Agent Count = 3 child agent(s)"
        );
        assert_eq!(
            lines[2],
            "[MONITOR MODULE]: Ferroan Test reports GC Reported Memory = 0MB (Global)"
        );
        assert_eq!(
            lines[3],
            "[MONITOR MODULE]: Ferroan Test reports Total Objects Count = 5 Object(s)"
        );
        // `ToString("0.#")` for the dilation and the two FPS, and the general
        // format for the per-second and plain names. The nineteen generic
        // monitors print their own name as the friendly name.
        assert_eq!(
            lines[12],
            "[MONITOR MODULE]: Ferroan Test reports TimeDilationMonitor = 0.8"
        );
        assert_eq!(
            lines[13],
            "[MONITOR MODULE]: Ferroan Test reports SimFPSMonitor = 45"
        );
        assert_eq!(
            lines[15],
            "[MONITOR MODULE]: Ferroan Test reports AgentUpdatesPerSecondMonitor = 8 per second"
        );
        // `ToString("0.")` rounds to whole units and prints no point.
        assert_eq!(
            lines[16],
            "[MONITOR MODULE]: Ferroan Test reports ActiveObjectCountMonitor = 12"
        );
        assert_eq!(
            lines[18],
            "[MONITOR MODULE]: Ferroan Test reports ScriptEventsPerSecondMonitor = 2.5 per second"
        );
        assert_eq!(
            lines[21],
            "[MONITOR MODULE]: Ferroan Test reports UnackedBytesMonitor = 0"
        );
        assert!(report.ends_with('\n'));
    }

    #[test]
    fn friendly_value_formats_follow_the_pinned_formats() {
        // The probe on .NET 10.0.14, culture en-US.
        assert_eq!(dot_net_fixed(0.0, 1), "0");
        assert_eq!(dot_net_fixed(0.75, 1), "0.8");
        // A tie goes away from zero, not to even: Rust's `{:.1}` gives "1.2".
        assert_eq!(dot_net_fixed(1.25, 1), "1.3");
        assert_eq!(dot_net_fixed(2.45, 1), "2.5");
        assert_eq!(dot_net_fixed(45.0, 1), "45");
        assert_eq!(dot_net_fixed(2.67, 1), "2.7");
        assert_eq!(dot_net_fixed(12.7, 1), "12.7");
        assert_eq!(dot_net_fixed(-3.7, 1), "-3.7");
        assert_eq!(dot_net_fixed(0.75, 0), "1");
        assert_eq!(dot_net_fixed(2.45, 0), "2");
        assert_eq!(dot_net_fixed(12.7, 0), "13");
        assert_eq!(dot_net_fixed(-3.7, 0), "-4");
        assert_eq!(dot_net_fixed(0.3333333333333333, 3), "0.333");
        assert_eq!(dot_net_fixed(1.25, 3), "1.25");
        assert_eq!(dot_net_fixed(1234.5678, 3), "1234.568");
        // `(int)` truncates toward zero, and the two memory names divide first.
        assert_eq!(truncated(2.999), 2);
        assert_eq!(truncated(-3.7), -3);
        assert_eq!(truncated(37115912.0 / (1024.0 * 1024.0)), 35);
        assert_eq!(truncated(366104576.0 / (1024.0 * 1024.0)), 349);
    }

    #[test]
    fn managed_stats_omit_a_missing_name_and_read_cat_for_cont() {
        let body = managed_json(&state(), &snapshot(), "all", "all", "all");
        assert!(body.contains("\"RootAgents\":{\"Value\":2.0}"));
        assert!(body.contains("\"ChildAgents\":{\"Value\":3.0}"));
        assert!(!body.contains("GCMemory"));
        let filtered = managed_json(&state(), &snapshot(), "scene", "Ferroan Test", "RootAgents");
        assert!(filtered.contains("\"RootAgents\":{\"Value\":2.0}"));
        assert!(!filtered.contains("\"ChildAgents\""));
        // A container that is not the region name stays empty. The captured
        // body used cont=not-the-region.
        let wrong_container = managed_json(
            &state(),
            &snapshot(),
            "scene",
            "not-the-region",
            "RootAgents",
        );
        assert_eq!(wrong_container, "{\"scene\":{}}");
        let named = managed_json(&state(), &snapshot(), "all", "Ferroan Test", "RootAgents");
        assert!(named.contains("\"RootAgents\":{\"Value\":2.0}"));
        let absent = managed_json(&state(), &snapshot(), "all", "all", "DoesNotExist");
        assert!(absent.contains("\"Ferroan Test\":{}"));
        let wrong_category = managed_json(&state(), &snapshot(), "nope", "all", "all");
        assert_eq!(wrong_category, "{}");
    }

    #[test]
    fn prometheus_text_names_the_region_series() {
        let meters = Arc::new(RegionMeters::new());
        meters.set_agents(1, 0, 1);
        meters.set_registered(true);
        let text = prometheus(&meters);
        assert!(text.contains("ferroan_region_root_agents 1\n"));
        assert!(text.contains("ferroan_region_child_agents 0\n"));
        assert!(text.contains("ferroan_region_frame_seconds 0\n"));
        assert!(text.contains("ferroan_region_frame_rate 0\n"));
        assert!(text.contains("ferroan_region_registered 1\n"));
        assert!(text.contains("# TYPE ferroan_region_udp_resends_total counter\n"));
    }

    #[tokio::test]
    async fn simstatus_and_readyz_follow_registration() {
        let state = state();
        let meters = state.meters();
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let app = region_router(state.clone()).merge(metrics_router(meters.clone()));
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let client = reqwest::Client::new();
        let base = format!("http://{address}");
        let sim = client
            .get(format!("{base}/simstatus"))
            .send()
            .await
            .unwrap();
        assert_eq!(sim.status(), reqwest::StatusCode::OK);
        assert_eq!(sim.text().await.unwrap(), "OK");
        let ready = client.get(format!("{base}/readyz")).send().await.unwrap();
        assert_eq!(ready.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);
        meters.set_registered(true);
        let ready = client.get(format!("{base}/readyz")).send().await.unwrap();
        assert_eq!(ready.status(), reqwest::StatusCode::OK);
        let denied = client
            .get(format!("{base}/ManagedStats/"))
            .send()
            .await
            .unwrap();
        assert_eq!(denied.status(), reqwest::StatusCode::OK);
        assert_eq!(denied.text().await.unwrap(), "Access denied");
        let missing = client
            .get(format!(
                "{base}/monitorstats/6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01?monitor=DoesNotExist"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(missing.status(), reqwest::StatusCode::NOT_FOUND);
        let unknown = client
            .get(format!("{base}/SStats/no-such-report"))
            .send()
            .await
            .unwrap();
        assert_eq!(unknown.status(), reqwest::StatusCode::NOT_FOUND);
        assert_eq!(unknown.text().await.unwrap(), HTTP_404);
        let missing_cat = client
            .get(format!(
                "{base}/ManagedStats/fetch?pass=status-test&cont=scene"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(missing_cat.status(), reqwest::StatusCode::OK);
        assert_eq!(missing_cat.text().await.unwrap(), "{\"scene\":{}}");
        let named = client
            .get(format!(
                "{base}/ManagedStats/fetch?pass=status-test&cont=Ferroan%20Test"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(named.status(), reqwest::StatusCode::OK);
        assert!(named.text().await.unwrap().contains("RootAgents"));
    }

    /// The page through the real router. `simstatus_and_readyz_follow_registration`
    /// reaches `/monitorstats` only through its 404 branch, so this asserts the
    /// 200 answer: the whole `StatsPage` document, every element in
    /// `AddMonitors` order and nothing after the last one, plus one
    /// `?monitor=<name>` answer. `state()` holds no frame, so every figure is
    /// the pin's initial zero and this checks the names; the values are
    /// `the_monitor_figures_match_the_pinned_recording`'s.
    #[tokio::test]
    async fn the_monitor_page_answers_through_the_real_route() {
        let state = state();
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let app = region_router(state.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let client = reqwest::Client::new();
        let base = format!("http://{address}");
        let id = "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01";
        let page = client
            .get(format!("{base}/monitorstats/{id}"))
            .send()
            .await
            .unwrap();
        assert_eq!(page.status(), reqwest::StatusCode::OK);
        let content_type = page
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        assert_eq!(content_type, "text/xml");
        let body = page.text().await.unwrap();
        assert!(body.starts_with("<data>"), "{body}");
        // Each element must open, close and follow the one before it, so a
        // swapped pair or a dropped monitor is missing rather than out of
        // place, and an unclosed one leaves the length short.
        let mut at = "<data>".len();
        for monitor in MONITORS {
            let open = format!("<{}>", monitor.name);
            let close = format!("</{}>", monitor.name);
            let found = body[at..]
                .find(&open)
                .unwrap_or_else(|| panic!("{} is missing from the page: {body}", monitor.name));
            let after_open = at + found + open.len();
            let closed = body[after_open..]
                .find(&close)
                .unwrap_or_else(|| panic!("{} is not closed: {body}", monitor.name));
            at = after_open + closed + close.len();
        }
        assert_eq!(body.len(), at + "</data>".len(), "{body}");
        // Ferroan answers a monitor's own name. The pin strips the type
        // namespace from `ToString()` instead, so it 404s this one and answers
        // `?monitor=GenericMonitor` with the first generic monitor's value
        // (TB339).
        let one = client
            .get(format!("{base}/monitorstats/{id}?monitor=SimFPSMonitor"))
            .send()
            .await
            .unwrap();
        assert_eq!(one.status(), reqwest::StatusCode::OK);
        assert_eq!(one.text().await.unwrap(), "0");
    }

    /// `monitor report` through the console router, wired the way `main.rs`
    /// wires it: the same [`register_monitor_report`] call for a region that
    /// loaded no scene, a real `ferroan_log::Guard` from `install`, and the
    /// command issued over HTTP. The pin registers the command
    /// unconditionally (`MonitorModule.cs` 91–94 at Pin10 `7dbaf74dd6`), so
    /// the scene-less region answers it with the zeros
    /// [`StatusState::figures`] falls back to. Every printed name and value
    /// below comes from the recording's `idle` case, not from Ferroan's own
    /// output read back. What each part of that covers: the registration, the
    /// closure and the scene-less fallback are checked through the router;
    /// the help entry is checked as served, with its `Module`, `HelpText` and
    /// `LongHelp` asserted against the literals the pin's `AddCommand` call
    /// carries (`MonitorModule.cs` 91–94). The entry's XML shape is a cited
    /// transcription, not a recording: the command's words nest as `Level`
    /// elements (`CommandConsole.cs` 290–311) and the `Command` writes
    /// `Module`, `Shared`, `HelpText`, `LongHelp` and `Description` in that
    /// order (`CommandConsole.cs` 545–589); `Shared` is false for this
    /// non-shared module (`MonitorModule.cs` 44, `SceneBase.cs` 590) and the
    /// description empty (`SceneBase.cs` 550–553). No oracle run starts the
    /// pin's console.
    #[tokio::test]
    async fn the_monitor_report_command_answers_through_the_console_router() {
        let settings = ferroan_log::Settings::remote_console(
            "ferroan-region",
            "console-test-user",
            "console-test-pass",
        );
        let guard = ferroan_log::install(&settings).expect("the console log guard");
        register_monitor_report(&guard, "Ferroan Test", None);
        let router = guard.console_router().expect("the console router");
        let listen = ferroan_log::listen(router)
            .await
            .expect("the console listener");
        let client = reqwest::Client::new();
        let base = format!("http://{}", listen.addr);

        // The session opens with the help tree, and the registered entry is
        // in it: the module, the command's own help text and the long help
        // the pin's `AddCommand` call carries (`MonitorModule.cs` 91–94).
        let start = client
            .post(format!("{base}/StartSession/"))
            .body("USER=console-test-user&PASS=console-test-pass")
            .send()
            .await
            .unwrap();
        assert_eq!(start.status(), reqwest::StatusCode::OK);
        let start = start.text().await.unwrap();
        assert!(start.contains(MONITOR_REPORT_HELP), "{start}");
        assert!(start.contains("<Module>General</Module>"), "{start}");
        assert!(
            start.contains("<HelpText>monitor report</HelpText>"),
            "{start}"
        );
        assert!(
            start.contains(
                "<LongHelp>Returns a variety of statistics about the current region and/or simulator</LongHelp>"
            ),
            "{start}"
        );
        let id = start
            .split("<SessionID>")
            .nth(1)
            .and_then(|rest| rest.split("</SessionID>").next())
            .expect("the session id");

        // The command runs on the open session.
        let run = client
            .post(format!("{base}/SessionCommand/"))
            .body(format!("ID={id}&COMMAND=monitor%20report"))
            .send()
            .await
            .unwrap();
        assert_eq!(run.status(), reqwest::StatusCode::OK);
        assert!(run.text().await.unwrap().contains("<Result>OK</Result>"));

        // The served line is the whole report, and the report is the
        // recording's `idle` case: the twenty-seven recorded monitors at
        // their recorded friendly names and values, and the four the
        // recording leaves out at the constant 0 with their recorded
        // suffixes.
        let recorded: Recorded =
            serde_json::from_str(include_str!("../../../fixtures/monitor-stats/figures.json"))
                .expect("the monitor-stats fixture");
        assert_eq!(
            recorded.pin, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording is not at the pin"
        );
        let idle = recorded
            .cases
            .iter()
            .find(|case| case.name == "idle")
            .expect("the idle case");
        let mut expected = String::new();
        for monitor in MONITORS {
            let (friendly, value) = match recorded
                .volatile_friendly
                .iter()
                .find(|entry| entry.name == monitor.name)
            {
                Some(entry) => (entry.friendly_name.as_str(), format!("0{}", entry.format)),
                None => {
                    let entry = idle
                        .monitors
                        .iter()
                        .find(|entry| entry.name == monitor.name)
                        .unwrap_or_else(|| panic!("{} is not in the recording", monitor.name));
                    (entry.friendly_name.as_str(), entry.friendly_value.clone())
                }
            };
            expected.push_str(&format!(
                "[MONITOR MODULE]: Ferroan Test reports {friendly} = {value}\n"
            ));
        }
        let read = client
            .post(format!("{base}/ReadResponses/{id}"))
            .send()
            .await
            .unwrap();
        assert_eq!(read.status(), reqwest::StatusCode::OK);
        let served = read.text().await.unwrap();
        assert!(
            served.contains(&format!(
                "Level=\"Info\" Prompt=\"false\" Command=\"false\" Input=\"false\">{expected}</Line>"
            )),
            "the served line is not the report: {served}"
        );
    }

    #[test]
    fn captured_status_forms_match() {
        assert_eq!(
            include_bytes!("../../../fixtures/status/simstatus.body"),
            b"OK"
        );
        assert_eq!(
            include_str!("../../../fixtures/status/managed-denied.body"),
            "Access denied"
        );
        assert_eq!(
            include_str!("../../../fixtures/status/managed-cont.body"),
            managed_json(
                &state(),
                &StatsSnapshot::default(),
                "scene",
                "not-the-region",
                "RootAgents",
            )
        );
        assert_eq!(
            include_str!("../../../fixtures/status/http404.body"),
            HTTP_404
        );
        let monitor = include_str!("../../../fixtures/status/monitor.xml");
        let mut cursor = 0;
        for entry in MONITORS {
            let start = monitor
                .find(&format!("<{}>", entry.name))
                .unwrap_or_else(|| panic!("{}", entry.name));
            assert!(start >= cursor, "{}", entry.name);
            cursor = start;
        }
        let captured = include_str!("../../../fixtures/status/sstats-json.json").trim_end();
        assert_eq!(captured.replace("\"1\"", "\"0\""), SSTATS_JSON);
        let page = include_str!("../../../fixtures/status/sstats.html");
        let idle = default_report_html();
        for marker in [
            "# Users Total",
            "# Sessions Total",
            "Avg Client FPS",
            "Avg Client Mem Use",
            "Avg Sim FPS",
            "Avg Ping",
            "KB Out Total",
            "KB In Total",
            "TABLE.defaultr",
            "class=\"defaultr\"",
        ] {
            assert!(page.contains(marker), "{marker}");
            assert!(idle.contains(marker), "{marker}");
        }
        let names: Vec<&str> = include_str!("../../../fixtures/status/scene-stats.txt")
            .lines()
            .filter(|line| !line.is_empty())
            .collect();
        assert_eq!(names.as_slice(), MANAGED_STATS);
    }

    /// The managed names Ferroan cannot count, which stay at the constant
    /// P0.12 emits.
    ///
    /// `SlowFrames` counts the frames whose duration exceeded 120% of the
    /// target frame time (`SimStatsReporter.cs` 200 and 475 at Pin10
    /// `7dbaf74dd6`). Ferroan's frame loop paces itself against `FRAME_TIME`
    /// but measures no per-frame duration: `StatsShared::add_frame` takes the
    /// frame's start and the heartbeat closes the interval, so there is no
    /// length to compare. [docs/found/Q700.md](../../../docs/found/Q700.md)
    /// records what a later row would have to add.
    const UNCOUNTED_MANAGED: &[&str] = &["SlowFrames"];

    /// Every `VIEWER_SLOT_*` constant against the pin's own `StatsIndex`, which
    /// the oracle reflects from the compiled enum (`SimStats.cs` 104–161).
    ///
    /// The four cases cannot do this job on their own. 23 of the 41 viewer slots
    /// are 0 in every case and seven of those are slots a constant names, so a
    /// constant pointing at the wrong one still reads 0 and every figure still
    /// matches: measured, with `VIEWER_SLOT_NET_MS` set to 11 the whole workspace
    /// passed 4834 tests, the only failure being `xtask/src/live.rs:2735`, a
    /// loaded-host flake that passed in the green workspace run. One of the
    /// seven, `PendingUploads`, can never be made nonzero by any recording,
    /// because the pin never fills it (`m_pendingUploads`, `SimStatsReporter.cs`
    /// 150, "FIXME: Not currently filled in"). The table below covers all
    /// twenty-four constants the crate defines, including the two the region's
    /// production code does not index with.
    #[test]
    fn the_slot_constants_are_the_pins_own_stats_index() {
        let recorded: Recorded =
            serde_json::from_str(include_str!("../../../fixtures/monitor-stats/figures.json"))
                .expect("the monitor-stats fixture");
        // (the pin's enum member, the constant) for all twenty-four.
        const SLOTS: [(&str, usize); 24] = [
            ("TimeDilation", VIEWER_SLOT_TIME_DILATION),
            ("SimFPS", VIEWER_SLOT_SIM_FPS),
            ("PhysicsFPS", VIEWER_SLOT_PHYSICS_FPS),
            ("AgentUpdates", VIEWER_SLOT_AGENT_UPDATES),
            ("Agents", VIEWER_SLOT_AGENTS),
            ("ChildAgents", VIEWER_SLOT_CHILD_AGENTS),
            ("TotalPrim", VIEWER_SLOT_TOTAL_PRIM),
            ("ActivePrim", VIEWER_SLOT_ACTIVE_PRIM),
            ("FrameMS", VIEWER_SLOT_FRAME_MS),
            ("NetMS", VIEWER_SLOT_NET_MS),
            ("PhysicsMS", VIEWER_SLOT_PHYSICS_MS),
            ("ImageMS", VIEWER_SLOT_IMAGE_MS),
            ("OtherMS", VIEWER_SLOT_OTHER_MS),
            ("InPacketsPerSecond", VIEWER_SLOT_IN_PACKETS_PER_SECOND),
            ("OutPacketsPerSecond", VIEWER_SLOT_OUT_PACKETS_PER_SECOND),
            ("UnAckedBytes", VIEWER_SLOT_UNACKED_BYTES),
            ("AgentMS", VIEWER_SLOT_AGENT_MS),
            ("PendingDownloads", VIEWER_SLOT_PENDING_DOWNLOADS),
            ("PendingUploads", VIEWER_SLOT_PENDING_UPLOADS),
            ("ActiveScripts", VIEWER_SLOT_ACTIVE_SCRIPTS),
            ("SimSpareMs", VIEWER_SLOT_SIM_SPARE_MS),
            ("SimPhysicsStepMs", VIEWER_SLOT_PHYSICS_STEP_MS),
            ("ScriptEps", VIEWER_SLOT_SCRIPT_EPS),
            ("ScriptMS", VIEWER_SLOT_SCRIPT_MS),
        ];
        assert_eq!(SLOTS.len(), 24, "the table is not the whole family");
        for (name, slot) in SLOTS {
            let held = recorded.stats_index.get(name).copied();
            assert!(
                held.is_some(),
                "{name} is not in the recording's stats_index"
            );
            assert_eq!(held.unwrap_or_default(), slot as u32, "{name}");
        }
        // The recording holds the whole enum, and the two members that share 41
        // are both present: the names drive the reflection, not the values.
        assert_eq!(recorded.stats_index.len(), 50);
        for (name, want) in [
            ("ViewerArraySize", 41u32),
            ("internalLSLScriptLinesPerSecond", 41),
            ("ArraySize", 48),
        ] {
            let held = recorded.stats_index.get(name).copied();
            assert!(
                held.is_some(),
                "{name} is not in the recording's stats_index"
            );
            assert_eq!(held.unwrap_or_default(), want, "{name}");
        }
    }

    /// The four monitors the recording leaves out, against the pin's own reflection.
    ///
    /// `the_monitor_figures_match_the_pinned_recording` compares twenty-seven of
    /// the thirty-one friendly names and their formatted values. The other four
    /// read the .NET process rather than the scene — `GC.GetTotalMemory`, the
    /// private working set, the process thread count and `Environment.TickCount` —
    /// so their values move between runs and no fixture can compare them. Two
    /// parts of each do not move: `GetFriendlyName` is a string literal in the
    /// class, and `GetFriendlyValue` is the value's text followed by a literal
    /// suffix (`(int)(GetValue() / (1024*1024)) + "MB (Global)"` at
    /// `GCMemoryMonitor.cs` 51, `(int)GetValue() + " Thread(s) (Global)"` at
    /// `ThreadCountMonitor.cs` 52). The oracle records both under
    /// `volatile_friendly`, so the four are checked against the compiled pin like
    /// the other twenty-seven rather than against a transcription.
    ///
    /// Before this, three of the four had no check at all: `Private Working Set
    /// Memory`, `Total Threads` and `Last Completed Frame At` appeared in this file
    /// only at their table definitions, so a wrong one passed every test in the
    /// workspace, and `GC Reported Memory` was covered by
    /// `monitor_report_prints_the_pinned_lines` alone. The certification the crate
    /// README named for them was a script under `.scratch/`, which the tree does
    /// not ship.
    #[test]
    fn the_four_the_recording_leaves_out_keep_the_pins_names_and_formats() {
        let recorded: Recorded =
            serde_json::from_str(include_str!("../../../fixtures/monitor-stats/figures.json"))
                .expect("the monitor-stats fixture");
        assert_eq!(recorded.volatile_friendly.len(), 4);
        // The same four, and no fifth: `volatile_monitors` is what the per-case
        // walk skips, and the two keys must not disagree about which they are.
        assert_eq!(
            recorded.volatile_monitors.len(),
            recorded.volatile_friendly.len()
        );
        for entry in &recorded.volatile_friendly {
            assert!(
                recorded.volatile_monitors.contains(&entry.name),
                "{} is not among the volatile monitors",
                entry.name
            );
            let monitor = MONITORS
                .iter()
                .find(|monitor| monitor.name == entry.name)
                .unwrap_or_else(|| panic!("{} is not in the table", entry.name));
            assert_eq!(monitor.friendly, entry.friendly_name, "{}", entry.name);
            // A name the scene cannot count keeps the constant P0.12 emits, so the
            // figure is 0 and the line `monitor report` prints is that 0 followed
            // by the pin's own literal suffix.
            assert!(
                matches!(monitor.source, MonitorSource::Unmeasured),
                "{} reads a number Ferroan does take",
                entry.name
            );
            let figure = monitor_figure(&StatsSnapshot::default(), monitor);
            assert_eq!(figure, 0.0, "{} does not keep the constant", entry.name);
            assert_eq!(
                friendly_value(monitor, figure),
                format!("0{}", entry.format),
                "{}",
                entry.name
            );
        }
        // Every one of the thirty-one is now named by a check that ships: the
        // twenty-seven by the recording's per-case walk, these four by the key
        // above. Nothing is certified only by a script the tree does not carry.
        let named: Vec<&str> = recorded.cases[0]
            .monitors
            .iter()
            .map(|entry| entry.name.as_str())
            .chain(
                recorded
                    .volatile_friendly
                    .iter()
                    .map(|entry| entry.name.as_str()),
            )
            .collect();
        assert_eq!(
            named.len(),
            MONITORS.len(),
            "the two keys do not cover the table"
        );
        for monitor in MONITORS {
            assert!(
                named.contains(&monitor.name),
                "{} is certified by nothing the tree ships",
                monitor.name
            );
        }
    }

    /// The pinned `MonitorModule`'s own figures (Q700), recorded by
    /// `tools/monitor-stats-oracle` at the revision [REFERENCES.md](../../../docs/REFERENCES.md)
    /// pins.
    ///
    /// Each case's snapshot is built from the recording's array and counts, so
    /// the mapping from a name to its source and the friendly formats are the
    /// only things Ferroan supplies: every value and every string it must
    /// produce comes from the compiled pin.
    #[test]
    fn the_monitor_figures_match_the_pinned_recording() {
        let recorded: Recorded =
            serde_json::from_str(include_str!("../../../fixtures/monitor-stats/figures.json"))
                .expect("the monitor-stats fixture");
        assert_eq!(recorded.runtime, "10.0.14");
        assert_eq!(
            recorded.pin, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording is not at the pin"
        );
        assert_eq!(recorded.case_count, recorded.cases.len());
        assert_eq!(recorded.digest.len(), 64);
        assert_eq!(recorded.volatile_monitors.len(), 4);
        // Every static name is either recorded or one of the four the recording
        // leaves out, and the two sets do not overlap.
        assert_eq!(
            MONITORS.len() - recorded.volatile_monitors.len(),
            recorded.cases[0].monitors.len()
        );

        for case in &recorded.cases {
            let figures = case.figures();
            let context = case.name.as_str();

            // The element order is `AddMonitors`'s, less the four monitors that
            // read the process.
            let ferroan_names: Vec<&str> = MONITORS
                .iter()
                .map(|monitor| monitor.name)
                .filter(|name| !recorded.volatile_monitors.iter().any(|held| held == *name))
                .collect();
            let recorded_names: Vec<&str> = case
                .monitors
                .iter()
                .map(|entry| entry.name.as_str())
                .collect();
            assert_eq!(ferroan_names, recorded_names, "{context}: the name order");

            let xml = monitor_document(&figures);
            let report = monitor_report("Ferroan Test", &figures);
            // The document lists them in this order, so a swapped pair is red
            // here and not only in the route test. `contains` below cannot see
            // an order: the reversed-document mutant left it green.
            let mut at = 0;
            for name in &ferroan_names {
                let open = format!("<{name}>");
                let found = xml[at..].find(&open).unwrap_or_else(|| {
                    panic!("{context}: {name} does not follow the names before it")
                });
                at += found + open.len();
            }
            for entry in &case.monitors {
                let name = entry.name.as_str();
                let monitor = MONITORS
                    .iter()
                    .find(|monitor| monitor.name == name)
                    .unwrap_or_else(|| panic!("{context}: {name} is missing"));
                let value = double_from_bits(&entry.value_bits);
                assert_eq!(
                    monitor_figure(&figures, monitor),
                    value,
                    "{context}: {name} reads {}, not the recorded {}",
                    monitor_figure(&figures, monitor),
                    entry.value_bits
                );
                assert_eq!(csharp_real(value), entry.text, "{context}: {name}");
                assert_eq!(monitor.friendly, entry.friendly_name, "{context}: {name}");
                assert_eq!(
                    friendly_value(monitor, value),
                    entry.friendly_value,
                    "{context}: {name}"
                );
                assert!(
                    xml.contains(&format!("<{name}>{}</{name}>", entry.text)),
                    "{context}: {name} is not in the document"
                );
                assert!(
                    report.contains(&format!(
                        "[MONITOR MODULE]: Ferroan Test reports {} = {}\n",
                        entry.friendly_name, entry.friendly_value
                    )),
                    "{context}: {name} is not in the report"
                );
            }
            // A name the scene cannot count keeps the constant P0.12 emits, and
            // the four that read the process are among them.
            for name in &recorded.volatile_monitors {
                assert!(
                    xml.contains(&format!("<{name}>0</{name}>")),
                    "{context}: {name} is not the constant"
                );
            }
            assert_eq!(
                report.lines().filter(|line| !line.is_empty()).count(),
                MONITORS.len(),
                "{context}: the report lost a line"
            );

            let mut seen = 0;
            for entry in &case.managed {
                let name = entry.name.as_str();
                assert!(
                    MANAGED_STATS.contains(&name),
                    "{context}: {name} is not a managed name"
                );
                if UNCOUNTED_MANAGED.contains(&name) {
                    // The one name the scene cannot count, which stays at the
                    // constant P0.12 emits. The recording's `distinct` case
                    // feeds the pin three 0.8 s frames against a 45 ms target
                    // and so counts three; Ferroan measures no per-frame
                    // duration to count.
                    assert_eq!(managed_value(&figures, name), 0.0, "{context}: {name}");
                    continue;
                }
                assert_eq!(
                    managed_value(&figures, name),
                    double_from_bits(&entry.value_bits),
                    "{context}: {name} reads {}, not the recorded {}",
                    managed_value(&figures, name),
                    entry.value_bits
                );
                seen += 1;
            }
            assert_eq!(
                seen + UNCOUNTED_MANAGED.len(),
                MANAGED_STATS.len(),
                "{context}: the managed names"
            );

            let body = managed_json(&state(), &figures, "all", "all", "all");
            let document: serde_json::Value =
                serde_json::from_str(&body).unwrap_or_else(|error| panic!("{context}: {error}"));
            assert_eq!(
                document["scene"]["Ferroan Test"]
                    .as_object()
                    .map_or(0, serde_json::Map::len),
                MANAGED_STATS.len(),
                "{context}: the body lost a stat"
            );
            for entry in &case.managed {
                assert!(
                    body.contains(&format!(
                        "\"{}\":{{\"Value\":{}}}",
                        entry.name,
                        osd_real(managed_value(&figures, &entry.name))
                    )),
                    "{context}: {} is not in the body",
                    entry.name
                );
            }
            // `GetExtraSimStats` is empty for the short scene, which is why
            // Ferroan's document and report carry no extra lines.
            assert!(case.extra.is_empty(), "{context}: {:?}", case.extra);
        }
    }

    /// The pin registers its region statistics in `AddRegion` (`MonitorModule.cs`
    /// 102 at Pin10 `7dbaf74dd6`), before its first report, and the closures
    /// capture the array that holds then into a local (`MonitorModule.cs` 413).
    /// `SimStatsReporter` allocates a fresh 48-slot array every three seconds
    /// and assigns it (`SimStatsReporter.cs` 96, 258 and 403), so the pin's
    /// twelve array-backed managed values stay at the zeros the capture held
    /// while the report moves on. The monitors do not: they read
    /// `Scene.StatsReporter.LastReportedSimStats` through the property on every
    /// call (`MonitorModule.cs` 158–214), which is why only the managed values
    /// go stale.
    ///
    /// The recording proves it two ways: nothing served moves when the array
    /// does, and two of them contradict the live array, which holds 0.75 and
    /// 45.0 where they serve 0. Ferroan reads the current report instead, which
    /// is the divergence [TRANQUILLITY_BUGS.md](../../../docs/TRANQUILLITY_BUGS.md)
    /// records.
    #[test]
    fn the_pinned_managed_stats_keep_the_array_they_captured() {
        let recorded: Recorded =
            serde_json::from_str(include_str!("../../../fixtures/monitor-stats/figures.json"))
                .expect("the monitor-stats fixture");
        let order = &recorded.registration_order;
        assert_eq!(order.captured_slots.len(), VIEWER_STAT_IDS.len());
        assert!(
            order.captured_slots.iter().all(|slot| slot == "00000000"),
            "the captured array is not the pin's initial zeros"
        );
        assert_eq!(order.live_slots.len(), 48, "the reporter's array is wider");
        assert_eq!(
            order.served_before, order.served_after,
            "a served value moved"
        );

        let served = |name: &str| {
            double_from_bits(
                order
                    .served_after
                    .iter()
                    .find(|stat| stat.name == name)
                    .unwrap_or_else(|| panic!("{name} is missing"))
                    .value_bits
                    .as_str(),
            )
        };
        // The array a heartbeat assigned in place of the capture.
        assert_eq!(
            float_from_bits(&order.live_slots[VIEWER_SLOT_TIME_DILATION]),
            0.75
        );
        assert_eq!(
            float_from_bits(&order.live_slots[VIEWER_SLOT_SIM_FPS]),
            45.0
        );
        assert_eq!(
            float_from_bits(&order.live_slots[VIEWER_SLOT_ACTIVE_PRIM]),
            12.0
        );
        assert_ne!(
            order.live_slots[VIEWER_SLOT_TIME_DILATION],
            order.captured_slots[VIEWER_SLOT_TIME_DILATION],
            "the report did not replace the array"
        );

        // The scene graph's counts are read live, so they moved with the scene.
        for name in ["RootAgents", "ChildAgents", "TotalPrims"] {
            assert!(served(name) > 0.0, "{name} did not follow the scene graph");
        }
        // The two the live array contradicts: it holds 0.75 and 45.0, and they
        // serve the zeros of the array captured at registration.
        for name in ["TimeDilation", "SimFPS"] {
            assert_eq!(
                served(name),
                0.0,
                "{name} followed the array, not the capture"
            );
        }
        // The rest of the array-backed names are zero on both sides, which is
        // consistent with the capture but does not prove it.
        for name in [
            "PhysicsFPS",
            "ActiveScripts",
            "AgentUpdates",
            "FrameTime",
            "NetTime",
            "OtherTime",
            "PhysicsTime",
            "AgentTime",
            "ImageTime",
            "ScriptEPS",
            "SimSpareMS",
            "SlowFrames",
        ] {
            assert_eq!(served(name), 0.0, "{name} moved without the array");
        }

        // The divergence itself: Ferroan reads the current report, so it does
        // not reproduce the capture. The `distinct` case's published array
        // holds 0.5 and 3.0 in those two slots, and the pin's managed stats
        // served 0 for both.
        let distinct = recorded
            .cases
            .iter()
            .find(|case| case.name == "distinct")
            .expect("the distinct case");
        let figures = distinct.figures();
        for name in ["TimeDilation", "SimFPS"] {
            let ferroan = managed_value(&figures, name);
            assert!(ferroan > 0.0, "Ferroan serves {name} as {ferroan}");
            assert_ne!(
                ferroan,
                served(name),
                "Ferroan reproduced the pin's capture for {name}"
            );
        }
    }

    /// The runtime's own formats, recorded on the runtime the pin runs on:
    /// `"0.#"`, `"0."`, `"0.###"`, the general format, `"{} per second"` and
    /// the `(int)` cast.
    #[test]
    fn the_recorded_formats_are_the_ones_ferroan_reproduces() {
        let recorded: Recorded =
            serde_json::from_str(include_str!("../../../fixtures/monitor-stats/figures.json"))
                .expect("the monitor-stats fixture");
        assert!(!recorded.formats.is_empty());
        for probe in &recorded.formats {
            let value: f64 = probe
                .value
                .parse()
                .unwrap_or_else(|error| panic!("{}: {error}", probe.value));
            assert_eq!(
                dot_net_fixed(value, 1),
                probe.tenth,
                "0.# of {}",
                probe.value
            );
            assert_eq!(
                dot_net_fixed(value, 0),
                probe.whole,
                "0. of {}",
                probe.value
            );
            assert_eq!(
                format!("{} ms", dot_net_fixed(value, 3)),
                probe.millis,
                "0.### of {}",
                probe.value
            );
            assert_eq!(
                csharp_real(value),
                probe.general,
                "general of {}",
                probe.value
            );
            assert_eq!(
                format!("{} per second", probe.general),
                probe.per_second,
                "per second of {}",
                probe.value
            );
            assert_eq!(
                i64::from(truncated(value)),
                probe
                    .truncated
                    .parse::<i64>()
                    .unwrap_or_else(|error| panic!("{}: {error}", probe.truncated)),
                "(int) of {}",
                probe.value
            );
        }
    }

    #[derive(Debug, serde::Deserialize)]
    struct Recorded {
        runtime: String,
        pin: String,
        case_count: usize,
        digest: String,
        volatile_monitors: Vec<String>,
        /// The four volatile monitors' two static parts, reflected from the
        /// compiled pin by the oracle. Outside `canonical`, like the metadata
        /// around it, so the digest is the one the cases produce.
        volatile_friendly: Vec<VolatileFriendly>,
        /// The pin's own `StatsIndex`, reflected from the compiled enum by the
        /// oracle. Outside `canonical`, as `registration_order` and `formats` are.
        stats_index: std::collections::BTreeMap<String, u32>,
        registration_order: RegistrationOrder,
        formats: Vec<FormatProbe>,
        cases: Vec<Case>,
    }

    #[derive(Debug, serde::Deserialize)]
    struct RegistrationOrder {
        captured_slots: Vec<String>,
        live_slots: Vec<String>,
        served_before: Vec<ManagedRecord>,
        served_after: Vec<ManagedRecord>,
    }

    #[derive(Debug, serde::Deserialize)]
    struct FormatProbe {
        value: String,
        tenth: String,
        whole: String,
        millis: String,
        general: String,
        per_second: String,
        truncated: String,
    }

    #[derive(Debug, serde::Deserialize)]
    struct Case {
        name: String,
        array: Vec<String>,
        counts: Counts,
        monitors: Vec<MonitorRecord>,
        managed: Vec<ManagedRecord>,
        extra: std::collections::BTreeMap<String, String>,
    }

    #[derive(Debug, serde::Deserialize)]
    struct Counts {
        root_agents: i32,
        child_agents: i32,
        npcs: i32,
        total_prims: i32,
        active_prims: i32,
    }

    #[derive(Debug, serde::Deserialize)]
    struct MonitorRecord {
        name: String,
        friendly_name: String,
        value_bits: String,
        text: String,
        friendly_value: String,
    }

    /// One monitor whose value moves between runs, with the two parts of it
    /// that do not: `GetFriendlyName` is a literal in the pin's class and
    /// `format` is the literal suffix `GetFriendlyValue` appends to the value.
    #[derive(Debug, serde::Deserialize)]
    struct VolatileFriendly {
        name: String,
        friendly_name: String,
        format: String,
    }

    #[derive(Debug, PartialEq, serde::Deserialize)]
    struct ManagedRecord {
        name: String,
        #[allow(dead_code)]
        unit: String,
        value_bits: String,
        text: String,
    }

    impl Case {
        /// The snapshot the pin's own figures were read from.
        fn figures(&self) -> StatsSnapshot {
            let mut viewer_stats = [0.0_f32; VIEWER_STAT_IDS.len()];
            assert_eq!(self.array.len(), viewer_stats.len(), "{}", self.name);
            for (slot, bits) in self.array.iter().enumerate() {
                viewer_stats[slot] = float_from_bits(bits);
            }
            StatsSnapshot {
                viewer_stats,
                root_agents: self.counts.root_agents,
                child_agents: self.counts.child_agents,
                npcs: self.counts.npcs,
                total_prims: self.counts.total_prims,
                active_prims: self.counts.active_prims,
            }
        }
    }

    /// The `f64` a recorded IEEE-754 bit pattern holds. The oracle writes the
    /// pattern as hex, not the host's bytes, so the recording reads the same on
    /// every machine (`Program.cs`'s `Bits` and `Slots`).
    fn double_from_bits(bits: &str) -> f64 {
        assert_eq!(bits.len(), 16, "{bits}");
        let value = u64::from_str_radix(bits, 16).unwrap_or_else(|error| panic!("{bits}: {error}"));
        f64::from_bits(value)
    }

    /// The `f32` a recorded IEEE-754 bit pattern holds.
    fn float_from_bits(bits: &str) -> f32 {
        assert_eq!(bits.len(), 8, "{bits}");
        let value = u32::from_str_radix(bits, 16).unwrap_or_else(|error| panic!("{bits}: {error}"));
        f32::from_bits(value)
    }
}
