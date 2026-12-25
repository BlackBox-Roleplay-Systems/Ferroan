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
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/MapImage/MapImageServiceModule.cs
//     (Initialise 69-124, AddRegion 130-145, RemoveRegion 150-157,
//     HandleMaptileRefresh 164-189, UploadMapTile 194-216 and 223-279,
//     ConvertAndUploadMaptile 282-314)
//   Source/OpenSim.Services.Connectors/MapImage/MapImageServicesConnector.cs
//     (the class and constructors 40-59, Initialise 61-81, AddMapTile 148-222)
//   Source/OpenSim.Services.Connectors/BaseServiceConnector.cs (Initialise 19-30)
//   Source/OpenSim.Framework/ServiceAuth/BasicHttpAuthentication.cs (the
//     credential string and its base64)
//   Source/OpenSim.Server.Base/ServerUtils.cs (BuildQueryString 355-414, read
//     and not copied: `ferroan_http::build_query_string` is the port of it)
//   Source/OpenSim.Region.CoreModules/World/WorldMap/WorldMapModule.cs
//     (GenerateMaptile 1526-1549, the upload call at 1547) and
//     Source/OpenSim.Region.Framework/Scenes/Scene.cs (RegisterRegionWithGrid
//     2401-2426 and RegenerateMaptile 6427-6431, the registration trigger)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The pin's `LocalServiceModule` is a plugin name the module loads through
// `ServerUtils.LoadPlugin`; Ferroan ships one map image connector and has no
// plugin manager, so the key is the gate its empty-string test is (91-95) and
// the connector it names is `MapUploadClient` below. The tile is drawn by
// `crates/ferroan-modules` (P5.58, Q674) from a reading the frame thread
// answers (`ferroan_scene::map_tile_snapshot`); the drawing, the cut, the
// encode and the post are this file's, on the region's one worker.
// The six `[Map]` keys the shaded and textured renderers read are not this
// row's: [D-Q674-maptile-wiring-deferred](../../../docs/decisions/D-Q674-maptile-wiring-deferred.md).
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `MapImageServiceModule` (P5.59, Q675): the region's map tile upload.
//!
//! Three of the pin's pieces are here and nowhere else. `Initialise`
//! (69–124) decides whether the region uploads at all. `UploadMapTile`
//! (194–279) and `ConvertAndUploadMaptile` (282–314) draw, cut the tile into
//! [`CELL`] metre cells, encode each at JPEG quality 95 and post it. And
//! `MapImageServicesConnector.AddMapTile` (148–222) is the `POST <uri>/map`
//! with its ten-second deadline and its `Result`/`Message` reply.
//!
//! **Two triggers, the pin's two.** The refresh timer (110–114) fires
//! `HandleMaptileRefresh` (164–189) every `RefreshTime` minutes, which calls
//! `UploadMapTile(scene)` (194–216) and draws its own tile. The registration
//! upload does not come from `AddRegion` — its `OnRegionReadyStatusChange`
//! hook is commented out at 142 — but from `WorldMapModule.GenerateMaptile`'s
//! call at `WorldMapModule.cs` 1547, which `Scene.RegisterRegionWithGrid`
//! (2401–2426) reaches through `RegenerateMaptile` (6427–6431). Ferroan raises
//! the first from [`MapImageService::spawn`]'s interval and the second from
//! `stage_register` before it registers with the grid, as the pin does. The
//! gate the pin puts in front of the second — `m_generateMaptiles`,
//! `Scene.cs` 2409 — is a key Ferroan's configuration refuses to accept as
//! anything but `false` until P5.58 (Q674) lands, so `stage_register` raises
//! that permit under the condition and no configuration this build starts posts
//! a tile at registration. The refresh trigger is not gated: the pin's timer
//! posts whatever the key says (164–189), and so does this one.
//!
//! **Where the frame stops and this file starts.** The pin draws on whatever
//! thread calls it, and its own timer runs `Elapsed` on a thread-pool thread.
//! Ferroan's scene runs on its own thread and does no I/O
//! ([D6](../../../docs/DECISIONS.md)), while `create_map_tile` reaches the
//! asset service for the textured renderer's textures and the upload posts over
//! HTTP. So the frame thread takes one reading — `TerrainFrame::map_tile_snapshot`,
//! which answers `ferroan_scene::map_tile_snapshot::MapTileSnapshot` — and this
//! file's one long-lived worker draws, cuts, encodes and posts from it. The
//! frame never waits for a tile, and nothing is started per call: a second
//! request while the worker draws is refused with [`Trigger::Busy`] and
//! reported under `mapupload.busy`, never queued.
//!
//! The draw runs inline on that worker rather than on a `spawn_blocking` task
//! because a `spawn_blocking` handle ignores `abort()`, and every other worker
//! in this region's shutdown cascade is aborted
//! (`crates/ferroan-region/src/region_stop.rs` 114). What it costs is bounded:
//! the bitmap is at most `bitmap::MAX_EDGE` square, the part list is refused
//! past `maptile.prim-count` and a terrain texture past
//! `maptile.texture-samples`, and a production region is 256 by 256 metres
//! because `config` refuses any other size.
//!
//! What the pin does and this module does not carry:
//!
//! - `m_scenes`, the `Dictionary<UUID, Scene>` of every region the module was
//!   added to (52, 130–157). A Ferroan process is one region and the worker
//!   holds that region's frame, so the dictionary has one key and nothing
//!   reads it. `AddRegion` and `RemoveRegion` are the module's enabled gate and
//!   nothing else here.
//! - `ServerUtils.LoadPlugin<IMapImageService>(service, args)` (98) and its
//!   null answer (99–103). Ferroan ships one map image connector, so
//!   `LocalServiceModule` is the gate the pin's empty-string test is (91–95)
//!   and the connector it names is [`MapUploadClient`].
//! - `m_lastrefresh` and the `EnvironmentTickCountSubtract` guard (169–170).
//!   The guard does not look at whether a handler is running. It suppresses a
//!   tick only when the last one *finished* within the period, because
//!   `m_lastrefresh` is stamped at 188 after the `foreach`, so a tick arriving
//!   during a draw is skipped only by accident of that timing. A probe of the
//!   pin's own shape — `System.Timers.Timer` with `AutoReset`, one handler four
//!   times the interval, the guard and the stamp both in it — records 12 fires,
//!   2 or 3 of them skipped by the guard and 8 or 9 overlapping uploads, at
//!   both a 50 ms and a 200 ms period; the bare timer with no guard records 11
//!   fires and 10 overlapping. Ferroan refuses a second request while the
//!   worker draws, which is what this item's brief asks for and is stronger
//!   than the pin:
//!   [TB434](../../../docs/tranquillity-bugs/tb434-a-second-map-refresh-starts-while-the-first-is-drawing.md)
//!   records the defect and [docs/found/Q675.md](../../../docs/found/Q675.md)
//!   the measurement. The comment above the guard (166–168) — "we want to wait
//!   for the first upload to happen on startup" — is what `stage_register`'s
//!   request is for, and [`MapImageService::spawn`]'s interval is armed from
//!   the moment the worker starts, not from a first tick after it.
//! - `IMapImageGenerator` (199–204) and its null warning. Ferroan's generator
//!   is `crates/ferroan-modules`, which is linked, not requested from the
//!   scene; a region that cannot draw has no heightmap and answers `None` from
//!   the snapshot, the pin's null tile at 211–212.
//! - `Constants.RegionSize`'s warning that no new code should use it
//!   (`Constants.cs` 44). The cut is that constant's whole remaining use:
//!   `UploadMapTile` 223–279 addresses the map service's legacy 256 m tiles,
//!   which is the format this client posts.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ferroan_config::Config;
use ferroan_diag::{Kind, refuse};
use ferroan_http::{Field, FieldMap, FormOptions, post_form_with_client};
use ferroan_modules::map_assets::{REGION_SIZE, encode_jpeg};
use ferroan_modules::{Bitmap, MapColours, TileFailure, create_map_tile};
use ferroan_scene::TerrainFrame;
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::config::{RegionConfigError, check_uri, value};

/// `Constants.RegionSize` (`Constants.cs` 46), the legacy map tile's side in
/// metres. The cut (231–277) addresses the map service's tiles by it.
pub const CELL: u32 = REGION_SIZE;

/// `img.Encode(SKEncodedImageFormat.Jpeg, 95)`
/// (`MapImageServiceModule.cs` 289). The map service's tiles carry it; the
/// terrain asset's 100 (`map_assets::TERRAIN_QUALITY`) and the parcel overlay's
/// 95 (`map_assets::OVERLAY_QUALITY`) are the pin's other two.
pub const JPEG_QUALITY: u8 = 95;

/// `SynchronousRestFormsRequester.MakeRequest("POST", …, 10, …)` (182): the
/// ten-second deadline one tile's post carries. It is this client's
/// per-request timeout, on the one call, and nothing here retries.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// The reply one `AddMapTile` reads. It is a `ServerResponse` holding `Result`
/// and, on a failure, `Message` — the two `Util` helpers in
/// `MapAddServerConnector.cs` write it — so a few hundred bytes. The pin reads
/// the whole body with no cap; this bounds it, and `ferroan_http` reports a
/// body past the bound under `http.response-bytes`, so no id of this module's
/// own covers it.
const MAX_MAP_REPLY: usize = 4096;

/// `refreshminutes * 60 * 1000` (108) is `int` arithmetic and wraps past 35,791
/// minutes, where `35791 * 60 * 1000` is 2,147,460,000 — the last product that
/// fits an `int`. What the wrapped value does is not one thing, and
/// [found/Q675.md](../../../docs/found/Q675.md) carries the measurement.
/// 35,792 minutes wraps to -2,147,447,296, and `System.Timers.Timer.Interval`
/// (113) throws `ArgumentException` on an interval that is not greater than 0,
/// so the throw leaves `Initialise` and the module never loads: the loader's own
/// `try`/`catch` (`RegionModulesControllerPlugin.cs` 173–180) wraps
/// `Activator.CreateInstance` alone, not the `module.Initialise` call at 184.
/// The wrap is not monotone, so values past the bound can also stay positive and
/// be installed silently as an interval of days — 100,000 minutes wraps to
/// 1,705,032,704. Ferroan refuses the whole range instead of reproducing either
/// answer, and reports it under `mapupload.refresh-minutes`.
const MAX_REFRESH_MINUTES: i32 = 35_791;

/// Whether a request reached the worker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trigger {
    /// The worker will draw this region's tile.
    Accepted,
    /// The worker is drawing, so the request was refused and reported under
    /// `mapupload.busy`. The pin's guard does not look at whether a handler is
    /// running: it suppresses a tick only when the last one *finished* within
    /// the period (169–170, stamped at 188), so a tick arriving during a draw
    /// is refused only by accident of timing and otherwise starts a second
    /// upload.
    Busy,
    /// The module is off, so `AddRegion` (132–133) would have returned and no
    /// trigger reaches a drawing.
    Disabled,
}

/// Why one tile did not reach the map image service. Every variant is a place
/// the pin answers without uploading. `PartialEq` so a test can compare the
/// reason the reply carried against the one the pin's connector read.
#[derive(Debug, PartialEq, thiserror::Error)]
pub enum UploadFailure {
    /// `WorldMapModule.cs` 1529–1530: the region has no heightmap, so there is
    /// no tile to cut. It is the worker's whole answer for a region whose
    /// terrain row never loaded.
    #[error("the region has no heightmap")]
    NoHeightmap,
    /// `CreateMapTile` threw and `MapImageModule.cs` 137–141 turned the throw
    /// into a null tile, which 211–212 returns on. The variant is the drawing
    /// module's own refusal.
    #[error(transparent)]
    Draw(#[from] TileFailure),
    /// `ConvertAndUploadMaptile` 286–298: the encode threw and its catch at
    /// 294–298 logged "Failed encoding SKBitmap to JPEG for region {1}: {2}", or
    /// answered the empty array 300–304 refuses.
    #[error("the map tile's JPEG encode answered nothing")]
    Encode,
    /// `AddMapTile` answered false (307–312). The reason is the reply's
    /// `Message` on a `failure`, and the connector's own answer on an empty or
    /// unknown `Result`, an empty reply, a non-2xx status or a throw.
    #[error("the map image service refused the tile: {0}")]
    Service(String),
}

/// What one drawing posted.
///
/// The pin's cut loop logs the cell count it expects as an area ratio
/// (241–243), and that ratio is not the loop's iteration count on a side that
/// is not a multiple of [`CELL`]: the loop runs `ceil(w / 256) * ceil(h / 256)`
/// times and the ratio is `floor(w * h / 65536)`, which are equal only when
/// both sides are multiples. [`cut_and_upload`] logs the ratio where the pin
/// logs it and carries the two counts this report splits out instead, because
/// the loop's iterations are not all posts: an iteration whose rect runs past
/// the bitmap's edge fails its extract (262–266) and is skipped, so the
/// iteration count is [`Self::cells`] plus [`Self::subtiles`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct UploadReport {
    /// Cells the cut extracted and then posted or attempted. The loop's
    /// iteration count is this plus [`Self::subtiles`].
    pub cells: usize,
    /// Cells `AddMapTile` answered true for.
    pub uploaded: usize,
    /// Cells whose `ExtractSubset` failed (262–266): the warning, then
    /// `continue`.
    pub subtiles: usize,
    /// Whether the loop stopped at the first false (268–274), the pin's
    /// `return; // abort rest`. The single-cell path never sets it: 231–238
    /// has no second cell to abort.
    pub aborted: bool,
}

/// The region's map image service module, as `[Modules]` and
/// `[MapImageService]` leave it after `Initialise` (69–124).
///
/// [`MapImageService::off`] is `m_enabled` false (49): `AddRegion` and
/// `RemoveRegion` (130–157) do nothing, no trigger asks for a tile, and
/// [`MapImageService::spawn`] starts no worker and arms no timer.
///
/// No `Debug`, as [`crate::alias::AliasClient`] has none: the endpoint is a
/// configured service address.
#[derive(Clone)]
pub struct MapImageService {
    inner: Option<Arc<Inner>>,
    /// The one line this start writes about itself, held until the log layer
    /// exists. [`MapImageService::write_notice`] is what puts it there.
    notice: Option<Notice>,
}

/// One line [`MapImageService::from_config`] writes about the start it produced,
/// and the level for it.
///
/// The read runs inside `RegionConfig::load`, which the region binary calls from
/// `start_config` before `stage_config` installs its log layer, so an event
/// written there reaches no subscriber and is dropped. The pin writes its own
/// two enable lines inside `Initialise` (`MapImageServiceModule.cs` 117 and
/// 122), where its console is long up, so the line is held here and written by
/// [`MapImageService::write_notice`] once the layer exists.
#[derive(Clone)]
enum Notice {
    Warn(String),
    Info(String),
}

struct Inner {
    /// `m_MapService`: the endpoint and the `m_Auth` header.
    client: MapUploadClient,
    /// `m_refreshtime` (108), and `None` for the pin's `refreshminutes > 0`
    /// false branch (120–123): the module loads and the timer does not.
    refresh: Option<Duration>,
    /// One permit at a time. `notify_one` stores the permit when the worker is
    /// not yet waiting on it, so a request that arrives between two selections
    /// is not lost, and a request that arrives while it draws is refused by
    /// [`Inner::busy`] before it reaches here.
    trigger: Notify,
    /// Whether the worker is drawing. The one-in-flight guard, and what
    /// `mapupload.busy` reports.
    busy: AtomicBool,
}

impl Inner {
    /// The one-in-flight guard, and the permit the worker waits on.
    ///
    /// The flag is cleared only by the worker, when its drawing finishes, and
    /// never by a refused request: a refusal that cleared it would let a third
    /// request through while the worker was still drawing, and the permit
    /// stored by the second would then start a third drawing. A request that
    /// arrives in the moment the worker is finishing is refused, and the next
    /// refresh or registration takes it. The pin has no slot to hold: its
    /// guard (169–170) is measured against the last completed refresh, stamped
    /// at 188, so an `Elapsed` arriving during a draw passes it and starts a
    /// second one — [docs/found/Q675.md](../../../docs/found/Q675.md) carries
    /// the measurement.
    fn request(&self) -> Trigger {
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            refuse(ferroan_diag::MAPUPLOAD_BUSY, Kind::Hard, 1, 2, "map-upload");
            tracing::debug!(
                "ferroan-region: the map upload worker is drawing; this request was refused"
            );
            return Trigger::Busy;
        }
        self.trigger.notify_one();
        Trigger::Accepted
    }
}

/// `MapImageServicesConnector`: the `POST <MapImageServerURI>/map` and the
/// `Result`/`Message` reply.
///
/// No `Debug`: the endpoint is a configured service address.
#[derive(Clone)]
pub struct MapUploadClient {
    /// `m_ServerURI + "/map"` (182), on the trimmed server URI the
    /// constructor's `TrimEnd('/')` leaves (53 and 79).
    endpoint: String,
    http: reqwest::Client,
}

impl MapImageService {
    /// `m_enabled` false: what the shipped configuration selects, and what a
    /// region whose `[Modules]` or `[MapImageService]` key refuses the module
    /// gets.
    pub fn off() -> Self {
        Self {
            inner: None,
            notice: None,
        }
    }

    /// `m_enabled` false, with the one line the start holds for its operator.
    fn off_with(notice: Notice) -> Self {
        Self {
            inner: None,
            notice: Some(notice),
        }
    }

    /// Writes the one line this start holds about itself, and nothing when it
    /// holds none.
    ///
    /// The region binary calls it from `stage_config` right after
    /// `ferroan_log::install`, and once per start: every start reads the
    /// configuration again and so holds a notice of its own, which is how the
    /// pin writes one line per `Initialise`.
    pub fn write_notice(&self) {
        match self.notice.as_ref() {
            Some(Notice::Warn(text)) => tracing::warn!("{text}"),
            Some(Notice::Info(text)) => tracing::info!("{text}"),
            None => {}
        }
    }

    /// `Initialise` (69–124), with the connector's own `Initialise`
    /// (`MapImageServicesConnector.cs` 61–81) and `BaseServiceConnector`'s
    /// (19–30) folded in: Ferroan loads no plugin, so the three are one
    /// configuration surface here.
    ///
    /// The module is off when any of the pin's four early returns fires. A
    /// section that is present and names the module turns it on, with the timer
    /// only when `RefreshTime` reads above zero (106–123) — so **a region with
    /// no `RefreshTime` leaves the timer off and the module loaded**, and
    /// uploads at registration only.
    pub fn from_config(config: &Config) -> Result<Self, RegionConfigError> {
        // 71-77: the `[Modules]` gate. The pin reads `source.Configs["Modules"]`
        // and gates only when that section is present, then reads the key inside
        // it with `GetString("MapImageService", "")` -- so a `[Modules]` section
        // whose `MapImageService` key is absent reads "" and `"" != Name` returns
        // the module off, exactly as a wrong value does. The gate is skipped whole
        // only when the section itself is absent, so a configuration with no
        // `[Modules]` section at all reaches the `[MapImageService]` gate below.
        // `Config::get` answers `None` for an absent key within a present section
        // as readily as for an absent section (parse.rs 175-183), so the section
        // test is what tells the two apart and the key is read with an empty
        // default, closing the gate the pin's does.
        if config.section_names().any(|name| name == "Modules") {
            let name = config.get("Modules", "MapImageService").unwrap_or("");
            if name != "MapImageServiceModule" {
                return Ok(Self::off());
            }
        }
        // 79-81: no `[MapImageService]` section, no module.
        if !config.section_names().any(|name| name == "MapImageService") {
            return Ok(Self::off());
        }
        let minutes = refresh_minutes(config)?;
        if minutes < 0 {
            // 84-88: the warning and the return. A negative value is not the
            // same as an absent one; an absent key reads 0 and leaves the timer
            // off with the module on.
            return Ok(Self::off_with(Notice::Warn(
                "ferroan-region: negative refresh time given in map image service config; module disabled"
                    .to_owned(),
            )));
        }
        if minutes > MAX_REFRESH_MINUTES {
            // 108 would wrap. See the constant, and the measurement in
            // docs/found/Q675.md for what the wrapped value does at the pin.
            refuse(
                ferroan_diag::MAPUPLOAD_REFRESH_MINUTES,
                Kind::Hard,
                MAX_REFRESH_MINUTES as u64,
                minutes as u64,
                "map-upload",
            );
            return Err(value(
                "MapImageService",
                "RefreshTime",
                "the pin's int millisecond product wraps past 35791 minutes",
            ));
        }
        // 90-95: the plugin name, and the pin's empty-string gate is the whole
        // of this key here. The pin tests `service.Length == 0` at 91 and lets
        // a whitespace-only name reach `LoadPlugin` (98), which answers null
        // and takes the second gate (99-103); trimming folds those two inputs
        // onto this one branch and reaches the same answer, the module off.
        // A name that is neither empty nor blank is *not* checked against
        // anything: Ferroan has no plugin manager and ships one map image
        // connector, so every other name is taken as `MapUploadClient` and the
        // module is on, where the pin would have refused it and logged its own
        // second warning. That departure is
        // [D-Q675-the-map-service-plugin-name-is-the-empty-string-gate](../../../docs/decisions/D-Q675-the-map-service-plugin-name-is-the-empty-string-gate.md),
        // and `a_plugin_name_the_pin_could_not_load_still_enables_the_module`
        // holds it.
        let service = config
            .get("MapImageService", "LocalServiceModule")
            .unwrap_or("")
            .trim();
        if service.is_empty() {
            return Ok(Self::off_with(Notice::Warn(
                "ferroan-region: no service dll given in map image service config; unable to proceed"
                    .to_owned(),
            )));
        }
        // The connector's own `Initialise` (61-81): `MapImageServerURI`, and an
        // empty one is a `LogError` and a throw. The throw does not stop the
        // region. `ServerUtils.LoadPlugin` (234-289) runs the constructor
        // inside a `try` and answers null on its exception (255-271), the
        // module takes its second gate (`MapImageServiceModule.Initialise`
        // 99-103) and returns with `m_enabled` false, and the region goes on.
        // Ferroan loads no plugin, so the connector and the module are one
        // branch here: the upload is off, one line, and the start continues.
        // The line is held rather than written, because this read runs before
        // the region installs its log layer (`Notice`) and an event written here
        // would reach no subscriber.
        // The shipped standalone configuration is this shape -- `Standalone.ini`
        // 23 and 128-129 name the module and a service object and carry no URI
        // at all, because the name they name is the in-process service, which
        // posts nowhere. At the pin that name answers `LoadPlugin`, the null
        // gate passes and the module is enabled with no URI to post to (124);
        // Ferroan links no in-process service, so the chain above is what
        // applies here, the module is off, and the gap in both directions is
        // recorded in [D-Q675-the-map-service-plugin-name-is-the-empty-string-gate](../../../docs/decisions/D-Q675-the-map-service-plugin-name-is-the-empty-string-gate.md).
        let uri = config
            .get("MapImageService", "MapImageServerURI")
            .unwrap_or("")
            .trim();
        if uri.is_empty() {
            return Ok(Self::off_with(Notice::Warn(
                "ferroan-region: no server URI named in map image service config; module disabled"
                    .to_owned(),
            )));
        }
        // A URI that is present and unusable is not a gate at the pin: the
        // constructor trims it (79) and the region starts, and the post fails
        // when it is made. The bound below is therefore Ferroan's own, and it
        // refuses rather than starts a region whose every post would fail.
        check_uri(uri).map_err(|why| value("MapImageService", "MapImageServerURI", why))?;
        // 108-114: `refreshminutes * 60 * 1000` milliseconds and the timer.
        // Zero leaves `m_refreshtime` at 0 and builds no timer, while
        // `m_enabled` still reaches true (124).
        let refresh = if minutes > 0 {
            let seconds = u64::try_from(minutes).unwrap_or_default();
            Some(Duration::from_secs(seconds.saturating_mul(60)))
        } else {
            None
        };
        let notice = if refresh.is_some() {
            Notice::Info(format!(
                "ferroan-region: map image service enabled with refresh time {minutes} min and service object {service}"
            ))
        } else {
            Notice::Info(format!(
                "ferroan-region: map image service enabled with no refresh and service object {service}"
            ))
        };
        let client = MapUploadClient::new(uri, basic_auth(config, "MapImageService")?)?;
        Ok(Self {
            inner: Some(Arc::new(Inner {
                client,
                refresh,
                trigger: Notify::new(),
                busy: AtomicBool::new(false),
            })),
            notice: Some(notice),
        })
    }

    /// `m_enabled` (49, 124).
    pub fn enabled(&self) -> bool {
        self.inner.is_some()
    }

    /// `m_refreshtime` (108) as a period, and `None` for the pin's no-refresh
    /// branch (106, 120–123).
    pub fn refresh(&self) -> Option<Duration> {
        self.inner.as_ref().and_then(|inner| inner.refresh)
    }

    /// The endpoint one post goes to, for a readout.
    pub fn endpoint(&self) -> Option<&str> {
        self.inner.as_ref().map(|inner| inner.client.endpoint())
    }

    /// Ask the worker to draw and post this region's tile, once.
    ///
    /// The frame never waits for it and no task is started for it: the request
    /// is a permit on the worker's own [`Notify`], and a worker that is drawing
    /// refuses the request rather than queueing a second one.
    pub fn request(&self) -> Trigger {
        match self.inner.as_ref() {
            Some(inner) => inner.request(),
            // The module is off, so `AddRegion` (132-133) would return here
            // too and no trigger reaches a drawing. Nothing is logged: the
            // pin's trigger never reaches a disabled module either.
            None => Trigger::Disabled,
        }
    }

    /// The region's one map upload worker ([D6](../../../docs/DECISIONS.md):
    /// not the frame thread, and one task for the whole run, never one per
    /// call). It waits for [`MapImageService::request`] or for the refresh
    /// interval, then takes the frame's reading, draws the tile, cuts it into
    /// [`CELL`] metre cells, encodes each at [`JPEG_QUALITY`] and posts it.
    ///
    /// `None` is a module that is off: no worker and no timer, and a region
    /// that stops has nothing of this module's to stop. The handle runs until
    /// it is aborted, as every other worker in this region's cascade is; a
    /// drawing in flight is abandoned the way the pin's timer thread dies with
    /// the process.
    pub fn spawn(&self, frame: Arc<TerrainFrame>) -> Option<tokio::task::JoinHandle<()>> {
        let inner = self.inner.clone()?;
        let period = inner.refresh;
        Some(tokio::spawn(async move {
            let mut interval = period.map(|period| {
                let mut interval =
                    tokio::time::interval_at(tokio::time::Instant::now() + period, period);
                // A delayed tick is not a queued one, and not a refused one
                // either. The drawing and the tick are two `select!` branches,
                // so while a drawing is awaited the interval is not polled and a
                // tick whose deadline falls inside the draw is not observed
                // then; the slot is cleared when the drawing finishes, before the
                // loop next polls it. The overdue tick is therefore not what
                // `mapupload.busy` refuses -- that refuses a request an outside
                // caller raises while a drawing holds the slot -- but fires once,
                // late, as the worker returns to the loop, and is accepted:
                // `MissedTickBehavior::Delay` absorbs the missed ticks into that
                // one and schedules the next a full period later, so the worker
                // draws again straight away rather than bursting through them.
                // The pin's `System.Timers.Timer` with `AutoReset` instead fires
                // again during a draw and its guard at 169–170 is measured
                // against the last completed refresh, so the pin posts a second
                // tile for the same region instead; docs/found/Q675.md carries
                // the measurement.
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                interval
            });
            loop {
                tokio::select! {
                    // The registration request, or any refresh that reached
                    // the worker.
                    _ = inner.trigger.notified() => {
                        draw_and_post(&frame, &inner.client).await;
                        inner.busy.store(false, Ordering::Release);
                    }
                    // `HandleMaptileRefresh` (164-189): one region, one
                    // drawing, and a refusal while the previous one is still
                    // going. `request` reports and logs it.
                    _ = async {
                        match interval.as_mut() {
                            Some(interval) => {
                                interval.tick().await;
                            }
                            // No `RefreshTime`: the pin builds no timer at all
                            // (110-114), so this arm can never complete.
                            None => std::future::pending().await,
                        }
                    } => {
                        inner.request();
                    }
                }
            }
        }))
    }
}

/// `Convert.ToInt32(config.GetString("RefreshTime"))` (83).
///
/// An absent key reads `null` and `Convert.ToInt32(null)` is 0, so the timer
/// stays off and the module still loads: a region with no `RefreshTime` is the
/// pin's, not a startup error. A key that is present is the pinned runtime's
/// own integer rule — `ferroan_services::parse_i32`, the trim and the digit
/// rules `Convert.ToInt32` follows, with the twenty recorded spellings in
/// `fixtures/friends/dotnet-parse.json` — and text it refuses throws at the pin,
/// which stops startup here rather than falling back, as every other malformed
/// configuration value does (AGENTS.md 6).
fn refresh_minutes(config: &Config) -> Result<i32, RegionConfigError> {
    match config.get("MapImageService", "RefreshTime") {
        None => Ok(0),
        Some(text) => ferroan_services::parse_i32(text)
            .ok_or_else(|| value("MapImageService", "RefreshTime", "expected an integer")),
    }
}

/// `BaseServiceConnector.Initialise` (19–30) and `BasicHttpAuthentication`'s
/// constructor: `AuthType`, `HttpAuthUsername` and `HttpAuthPassword`, each
/// read over `["Network", section]` with the section last, so the section's own
/// value wins and `Network` is the fallback, and the default `AuthType` is
/// `None`. Any other `AuthType` leaves `m_Auth` null and the post carries no
/// header, as the pin's does.
fn basic_auth(config: &Config, section: &str) -> Result<Option<HeaderValue>, RegionConfigError> {
    let setting = |key| {
        config
            .get(section, key)
            .or_else(|| config.get("Network", key))
            .unwrap_or_default()
    };
    if setting("AuthType") != "BasicHttpAuthentication" {
        return Ok(None);
    }
    // `m_Username + ":" + m_Password`, UTF-8, base64. A credential that is not
    // valid header text is refused rather than sent, as the pin's
    // `HeaderValue` constructor would throw.
    let credentials = format!(
        "{}:{}",
        setting("HttpAuthUsername"),
        setting("HttpAuthPassword")
    );
    let mut header = HeaderValue::from_str(&format!("Basic {}", STANDARD.encode(credentials)))
        .map_err(|_| value(section, "AuthType", "invalid credentials"))?;
    header.set_sensitive(true);
    Ok(Some(header))
}

impl MapUploadClient {
    /// The connector's constructors (47–59) and `Initialise` (61–81): the
    /// trimmed server URI and the `Authorization` header `m_Auth` gives.
    pub fn new(service_uri: &str, auth: Option<HeaderValue>) -> Result<Self, RegionConfigError> {
        let mut headers = HeaderMap::new();
        if let Some(auth) = auth {
            headers.insert(AUTHORIZATION, auth);
        }
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| {
                value(
                    "MapImageService",
                    "MapImageServerURI",
                    "could not open HTTP client",
                )
            })?;
        Ok(Self {
            // 182: `m_ServerURI + "/map"`, and the constructor already trimmed
            // the trailing slashes, so this appends to the trimmed URI as
            // `grid.rs`'s own comment records for the grid endpoints.
            endpoint: format!("{}/map", service_uri.trim_end_matches('/')),
            http,
        })
    }

    /// The endpoint one post goes to.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// `AddMapTile` (148–222): one tile, one post, one attempt.
    ///
    /// The body is `ServerUtils.BuildQueryString` over the connector's
    /// dictionary in its own order — `X`, `Y`, `SCOPE`, `TYPE`, `DATA`, and no
    /// `SCOPE` term at all when the scope id is zero (154–178) — so
    /// `ferroan_http::build_query_string` builds the same bytes, `HttpUtility
    /// .UrlEncode`'s lowercase escapes and `+` for a space included, and the
    /// base64 `DATA` arrives as the pin's `%2b`, `%2f` and `%3d`. A body past
    /// the two mebibyte cap is `http.built-bytes`; a reply past
    /// [`MAX_MAP_REPLY`] is `http.response-bytes`.
    ///
    /// The reply is the pin's: `Result` compared case-insensitively against
    /// `success` and `failure`, `Message` the reason on a failure, and every
    /// other answer, an empty reply and a throw all false (183–221). The reply
    /// body and the URL are not logged, as `ferroan_http` scrubs both out of
    /// its errors.
    pub async fn add_map_tile(
        &self,
        x: i32,
        y: i32,
        scope: Uuid,
        jpeg: &[u8],
    ) -> Result<(), UploadFailure> {
        let mut fields = FieldMap::new();
        fields.insert("X".into(), Field::Int(x));
        fields.insert("Y".into(), Field::Int(y));
        // 154: `scopeID.IsNotZero()`. The zero scope sends no `SCOPE` term,
        // which is the whole difference between the two dictionaries the pin
        // builds.
        if !scope.is_nil() {
            fields.insert("SCOPE".into(), Field::Uuid(scope.hyphenated().to_string()));
        }
        fields.insert("TYPE".into(), Field::Str("image/jpeg".to_string()));
        fields.insert("DATA".into(), Field::Str(STANDARD.encode(jpeg)));
        let reply = post_form_with_client(
            &self.http,
            &self.endpoint,
            &fields,
            FormOptions::checked(REQUEST_TIMEOUT, MAX_MAP_REPLY),
        )
        .await
        .map_err(|error| UploadFailure::Service(transport_reason(&error)))?;
        // 183-205. A `Result` the parser does not answer as a string is
        // `resultobj as string` null at 188, which `string.IsNullOrEmpty` then
        // accepts, so it reads as the unknown field the pin logs and refuses.
        let result = match as_str(reply.get("Result")) {
            Some(result) => result,
            None => {
                tracing::debug!("ferroan-region: map image service reply carries no Result field");
                return Err(UploadFailure::Service(
                    "the reply carries no Result field".to_string(),
                ));
            }
        };
        if result.is_empty() {
            tracing::debug!("ferroan-region: map image service AddMapTile unknown result field");
            return Err(UploadFailure::Service("unknown result field".to_string()));
        }
        if result.eq_ignore_ascii_case("success") {
            return Ok(());
        }
        if result.eq_ignore_ascii_case("failure") {
            // 198: the reply's `Message`, or the empty string the pin's
            // `TryGetValue` false branch leaves. A `Message` the parser does
            // not answer as a string is not reproduced: the pin's
            // `value.ToString()` over one is a type name, and no map service
            // writes it.
            let reason = as_str(reply.get("Message")).unwrap_or_default().to_string();
            tracing::debug!("ferroan-region: map image service AddMapTile failed: {reason}");
            return Err(UploadFailure::Service(reason));
        }
        tracing::debug!(
            "ferroan-region: map image service AddMapTile unknown result field contents"
        );
        Err(UploadFailure::Service(
            "unknown result field contents".to_string(),
        ))
    }
}

/// `resultobj as string` (188) and `value.ToString()` (198) over a reply the
/// XML parser did not answer as text: null to the pin, which
/// `string.IsNullOrEmpty` accepts and the `TryGetValue` false branch leaves
/// empty.
fn as_str(field: Option<&Field>) -> Option<&str> {
    match field {
        Some(Field::Str(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// The connector's own line for a throw (211–214): "AddMapTile Exception at
/// {0}/map: {1}". The URL and the message are not carried, as `ferroan_http`
/// scrubs both out of its errors.
fn transport_reason(error: &ferroan_http::HttpError) -> String {
    format!("the map image service call failed: {error}")
}

/// Draw, cut, encode and post one region's tile: `UploadMapTile(IScene,
/// SKBitmap)` (223–279) over the bitmap `WorldMapModule.GenerateMaptile`'s
/// `CreateMapTile` (1538–1547) answered, and `ConvertAndUploadMaptile`
/// (282–314) per cell.
///
/// `texture_on_map_tile` is false and the colours are the shipped defaults:
/// `TextureOnMapTile` and the five colour keys belong to the wiring row
/// [D-Q674-maptile-wiring-deferred](../../../docs/decisions/D-Q674-maptile-wiring-deferred.md)
/// names, and the code defaults are what an absent key selects
/// (`MapImageModule.cs` 120–121). The shaded renderer that false selects draws
/// no texture, so [`no_texture_fetch`] is never called; it answers the pin's
/// `fetchTexture` miss — `Ok(None)`, which the renderer answers with a log line
/// and its default colour — should a later row select the textured renderer
/// without a fetch wired.
pub async fn upload_region_tile(
    frame: &TerrainFrame,
    client: &MapUploadClient,
) -> Result<UploadReport, UploadFailure> {
    let pending = frame.map_tile_snapshot().map_err(|error| {
        UploadFailure::Service(format!("the frame refused the reading: {error}"))
    })?;
    let snapshot = pending.wait().await.map_err(|error| {
        UploadFailure::Service(format!("the frame stopped before answering: {error}"))
    })?;
    // 1529-1530, and the pin's null tile at 211-212.
    let Some(snapshot) = snapshot else {
        return Err(UploadFailure::NoHeightmap);
    };
    let bitmap = create_map_tile(
        &snapshot.terrain,
        false,
        &MapColours::defaults(),
        &no_texture_fetch(),
        &snapshot.prims,
        snapshot.region_size,
    )?;
    // 307: `scene.RegionInfo.ScopeID`, the `SCOPE` field of the post.
    Ok(cut_and_upload(
        client,
        snapshot.scope_id,
        &snapshot.region_name,
        &snapshot.region_loc,
        &bitmap,
    )
    .await)
}

/// The drawing one worker run answers, and the one log line it writes when it
/// does not: `UploadMapTile(IScene)` 194–216, which asks the generator for the
/// tile, returns on null and hands the bitmap to the overload at 223.
async fn draw_and_post(frame: &TerrainFrame, client: &MapUploadClient) {
    match upload_region_tile(frame, client).await {
        Ok(report) => {
            tracing::debug!(
                "ferroan-region: map tile upload answered {} of {} cells",
                report.uploaded,
                report.cells
            );
        }
        // 211-212 returns without a log line for a null tile, and
        // 1529-1530 for a null heightmap; the rest are the connector's and the
        // encoder's own lines, already written where they happened.
        Err(UploadFailure::NoHeightmap) | Err(UploadFailure::Draw(_)) => {}
        Err(failure) => {
            tracing::debug!("ferroan-region: map tile upload failed: {failure}");
        }
    }
}

/// The textured renderer's `fetchTexture` for a region that selects the shaded
/// one, which never calls it. `Ok(None)` is the pin's miss.
fn no_texture_fetch() -> impl Fn(Uuid) -> Result<Option<Vec<u8>>, TileFailure> {
    |_id| Ok(None)
}

/// `UploadMapTile(IScene, SKBitmap)` (223–279) and `ConvertAndUploadMaptile`
/// (282–314), over a bitmap this side already drew.
///
/// `region_loc` is `RegionInfo.RegionLocX` and `RegionLocY`, the first cell's
/// `X` and `Y`; every later cell adds its own offset (269–270). The cut is
/// the pin's: one cell when the bitmap is already [`CELL`] square, and the
/// nested loop otherwise, with `top = Height - yy - CELL` because images are
/// addressed from the upper left and regions from the lower left (252–256). A
/// cell whose subset is outside the bitmap is the pin's failed `ExtractSubset`:
/// the warning, then `continue` (262–266). A cell the service refuses aborts
/// the rest (268–274).
pub async fn cut_and_upload(
    client: &MapUploadClient,
    scope: Uuid,
    region_name: &str,
    region_loc: &[u32; 2],
    tile: &Bitmap,
) -> UploadReport {
    let width = tile.width();
    let height = tile.height();
    let cell = i32::try_from(CELL).unwrap_or(i32::MAX);
    if width == cell && height == cell {
        // 231-238: the legacy-sized region uploads the one tile. A refusal
        // leaves `aborted` false, because 231-238 has no second cell to abort.
        tracing::debug!("ferroan-region: upload maptile for {region_name}");
        let mut uploaded = 0;
        if convert_and_upload(client, scope, region_name, region_loc, tile)
            .await
            .is_ok()
        {
            uploaded = 1;
        }
        return UploadReport {
            cells: 1,
            uploaded,
            ..UploadReport::default()
        };
    }
    // 241-243: the count the pin's debug line names is the area ratio, not the
    // loop's iteration count, and a side that is not a multiple of `CELL` makes
    // them differ.
    // `i64` first: the product of two `i32` sides fits it, so `-C
    // overflow-checks=on` cannot panic on a bitmap the size of
    // `bitmap::MAX_EDGE` square or larger.
    let sides = i64::from(width.max(0)) * i64::from(height.max(0));
    let counted = u64::try_from(sides).unwrap_or_default() / (u64::from(CELL) * u64::from(CELL));
    tracing::debug!("ferroan-region: upload {counted} maptiles for {region_name}");
    let mut report = UploadReport::default();
    // 248-250: the pin walks `xx` on the outside over the width and `yy` on the
    // inside over the height, so the cells post `(L, M)`, `(L, M+1)`,
    // `(L+1, M)`, `(L+1, M+1)` and a refusal aborts that prefix. The swapped
    // nest posts the same four cells but aborts a different set, which
    // `a_refusal_aborts_the_rest_of_the_cells` witnesses.
    let mut xx = 0;
    while xx < width {
        let mut yy = 0;
        while yy < height {
            // 252-254: images from the upper left, regions from the lower left.
            let left = xx;
            let top = height - yy - cell;
            match extract_subset(tile, left, top, cell, cell) {
                None => {
                    tracing::warn!("ferroan-region: failed to extract sub-tile at {left},{top}");
                    report.subtiles += 1;
                }
                Some(sub) => {
                    let loc = [
                        region_loc[0].saturating_add(u32::try_from(xx / cell).unwrap_or(u32::MAX)),
                        region_loc[1].saturating_add(u32::try_from(yy / cell).unwrap_or(u32::MAX)),
                    ];
                    report.cells += 1;
                    if convert_and_upload(client, scope, region_name, &loc, &sub)
                        .await
                        .is_err()
                    {
                        // 274: `return; // abort rest`.
                        tracing::debug!(
                            "ferroan-region: upload maptileS for {region_name} aborted!"
                        );
                        report.aborted = true;
                        return report;
                    }
                    report.uploaded += 1;
                }
            }
            yy += cell;
        }
        xx += cell;
    }
    report
}

/// `ConvertAndUploadMaptile` (282–314): encode one cell at [`JPEG_QUALITY`]
/// and post it.
async fn convert_and_upload(
    client: &MapUploadClient,
    scope: Uuid,
    region_name: &str,
    loc: &[u32; 2],
    tile: &Bitmap,
) -> Result<(), UploadFailure> {
    let jpeg = match encode_jpeg(tile, JPEG_QUALITY) {
        Ok(jpeg) => jpeg,
        // 286-298: the try and its catch, and the empty-bytes test at
        // 300-304 the encoder answers as `Err` rather than as an empty array.
        Err(_) => {
            tracing::warn!(
                "ferroan-region: failed encoding the map tile to JPEG for region {region_name}"
            );
            return Err(UploadFailure::Encode);
        }
    };
    // 307: `(int)locX` and `(int)locY`, the pin's narrowing of its two
    // `uint`s into the connector's `int` parameters. A grid location past
    // `i32::MAX` cannot exist and the pin's own cast wraps there; this clamps
    // instead, so the post carries a location the service refuses rather than
    // one that names another region.
    let x = i32::try_from(loc[0]).unwrap_or(i32::MAX);
    let y = i32::try_from(loc[1]).unwrap_or(i32::MAX);
    match client.add_map_tile(x, y, scope, &jpeg).await {
        Ok(()) => Ok(()),
        Err(failure) => {
            // 309-310: "Unable to upload tile image for {1} at {2}-{3}: {4}".
            tracing::debug!(
                "ferroan-region: unable to upload tile image for {region_name} at {x}-{y}: {failure}"
            );
            Err(failure)
        }
    }
}

/// `SKBitmap.ExtractSubset` (262), which answers false when the subset is not
/// inside the source bitmap — the pin's failed extraction and its `continue` at
/// 262–266. A region whose side is not a multiple of [`CELL`] reaches it on the
/// last cell of that side, and `top` is legitimately negative there.
///
/// `None` from a field copy is the same false: [`Bitmap::get_pixel`] answers it
/// for a coordinate outside the source, which the bound check above cannot
/// produce and which would otherwise be a panic.
fn extract_subset(tile: &Bitmap, left: i32, top: i32, width: i32, height: i32) -> Option<Bitmap> {
    // `i64` throughout, so `-C overflow-checks=on` cannot panic on a side near
    // `i32::MAX`: the sum is checked before it is compared.
    let right = i64::from(left) + i64::from(width);
    let bottom = i64::from(top) + i64::from(height);
    if left < 0 || top < 0 || right > i64::from(tile.width()) || bottom > i64::from(tile.height()) {
        return None;
    }
    let mut out = Bitmap::new(width, height)?;
    for y in 0..height {
        for x in 0..width {
            let colour = tile.get_pixel(left + x, top + y)?;
            out.set_pixel(x, y, colour);
        }
    }
    Some(out)
}

/// The region frame the row's evidence names, and the only description of it:
/// the ignored test that writes the tile the C# service oracle posts draws from
/// here, and this crate's own tests draw from here too, so the tile the oracle
/// records and the tile this side posts are the same drawing of the same scene
/// and not two scenes that look alike.
///
/// A 256 by 256 heightmap, so the drawn tile is one [`CELL`] square and one post
/// carries it, and one visible prim, so the drawing goes through the frame's
/// `map_prims` walk and not only through the terrain. The frame starts a thread
/// of its own (D6) and answers the worker's reading on it, which is what makes a
/// test of it a test of the worker and not of the frame.
///
/// Not part of the crate's interface. It is public so an integration test and
/// the fixture generator can reach it; nothing outside this crate should build a
/// region on it.
///
/// It answers a [`ferroan_scene::TerrainError`] and not a frame, which is the
/// one place this fixture builder differs from the frame builders that sit
/// inside a `#[cfg(test)]` module. The workspace denies `expect` in library
/// code and this helper is compiled for every target, test or not, so it cannot
/// make the call loud itself; and the call is genuinely fallible, so the refusal
/// cannot be argued away either. [`TerrainFrame::with_objects`] reaches
/// `TerrainError::Thread` when the frame's own thread does not start, and that
/// is the host, not the fixture. The caller decides: every caller here is a
/// test, and a test may `expect`.
#[doc(hidden)]
pub fn evidence_frame() -> Result<TerrainFrame, ferroan_scene::TerrainError> {
    let mut part = ferroan_scene::blank_part();
    // `pcode` 9 with a zero state is the pin's box, and the scale is inside
    // every default `PhysicsScaleLimits` bound, as in the frame's own tests:
    // 8 is under `phys_max` 10.0 as well as under `nonphys_max` 256.0.
    //
    // The side is 8 metres and not 1 or 2 because the tile is one pixel per
    // metre, so a 1 by 2 by 3 box projects to a 2 by 2 block whose every pixel
    // is an antialiased edge: four pixels at about three quarters coverage of
    // the dot colour, which the pin's quality-80 re-encode inside `AddMapTile`
    // erases entirely — measured, and recorded in
    // [docs/found/Q675.md](../../../docs/found/Q675.md). At 8 metres the same
    // prim draws a solid 8 by 8 block of 64 pixels at the dot colour exactly,
    // which is the "visible prim" the row's acceptance names and the size the
    // committed tile is drawn at.
    part.shape.pcode = 9;
    part.shape.state = 0;
    part.shape.scale = [8.0, 8.0, 8.0];
    part.group_position = [10.0, 20.0, 30.0];
    let mut entry = ferroan_types::TextureEntry::new(Uuid::nil());
    entry.apply_default(&ferroan_types::TextureFaceSet {
        rgba: Some(ferroan_types::Color4::from_bytes(200, 100, 50, 255)),
        ..ferroan_types::TextureFaceSet::default()
    });
    part.shape.texture = entry.to_bytes();
    TerrainFrame::with_objects(
        Some(ferroan_scene::Heightmap::from_cells(
            256,
            256,
            vec![12.0f32; 256 * 256],
        )),
        Arc::new(vec![ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_modules::Rgba;
    use std::sync::Mutex;

    /// A configuration that turns the module on: the pin's module name over
    /// `[Modules]`, a plugin name and a server URI, with the case's own keys
    /// appended. Every gate below is one the pin's `Initialise` (69–124) and the
    /// connector's (61–81) return on.
    fn ini(uri: &str, extra: &str) -> Config {
        Config::parse(&format!(
            "[Modules]\nMapImageService = MapImageServiceModule\n\
             [MapImageService]\n\
             LocalServiceModule = MapImageService\n\
             MapImageServerURI = {uri}\n{extra}"
        ))
        .unwrap()
    }

    /// The four early returns of `Initialise` (69–95) and the connector's two
    /// throws (60–69). The first three leave the module off and the region
    /// running; the last two stop the start as the other service URIs do.
    #[test]
    fn the_module_is_off_when_any_gate_fires() {
        // 71-77: a `[Modules]` key that is not the pin's module name.
        let other = Config::parse(
            "[Modules]\nMapImageService = LocalMapImageService\n[MapImageService]\nMapImageServerURI = http://127.0.0.1:9\n",
        )
        .unwrap();
        assert!(!MapImageService::from_config(&other).unwrap().enabled());
        // 71-77: a `[Modules]` section present but without the `MapImageService`
        // key at all. The pin's `GetString("MapImageService", "")` reads "" and
        // `"" != Name` returns the module off, so an absent key closes the gate
        // as a wrong value does -- it is not skipped whole the way an absent
        // *section* is. `Config::get` answers `None` for both, which is why the
        // gate tests the section and reads the key with an empty default.
        let key_absent = Config::parse(
            "[Modules]\nExperienceModule = ExperienceModule\n[MapImageService]\nLocalServiceModule = MapImageService\nMapImageServerURI = http://127.0.0.1:9\n",
        )
        .unwrap();
        assert!(!MapImageService::from_config(&key_absent).unwrap().enabled());
        // No `[Modules]` section at all: the gate is skipped and the next one
        // fires, so the module is off either way.
        let no_modules = Config::parse("[Network]\nhttp_listener_port=9100\n").unwrap();
        assert!(!MapImageService::from_config(&no_modules).unwrap().enabled());
        // 79-81: no `[MapImageService]` section.
        let no_section =
            Config::parse("[Modules]\nMapImageService = MapImageServiceModule\n").unwrap();
        assert!(!MapImageService::from_config(&no_section).unwrap().enabled());
        // 84-88: a negative refresh time.
        let negative =
            MapImageService::from_config(&ini("http://127.0.0.1:9", "RefreshTime = -1\n")).unwrap();
        assert!(!negative.enabled());
        // 90-95: no plugin name. The pin tests `service.Length == 0` at 91, so a
        // whitespace-only value passes that gate and reaches `LoadPlugin` (98),
        // which answers null and takes the module's second gate (99-103).
        // Ferroan trims, which folds the two into one and reaches the same answer.
        let blank = Config::parse(
            "[Modules]\nMapImageService = MapImageServiceModule\n[MapImageService]\nLocalServiceModule =    \nMapImageServerURI = http://127.0.0.1:9\n",
        )
        .unwrap();
        assert!(!MapImageService::from_config(&blank).unwrap().enabled());
        // On, and the endpoint is the trimmed URI plus `/map` (53, 79, 182).
        let on = MapImageService::from_config(&ini("http://127.0.0.1:9///", "")).unwrap();
        assert!(on.enabled());
        assert_eq!(on.endpoint(), Some("http://127.0.0.1:9/map"));
        // An unusable URI is refused, and only that one: an empty one is the
        // connector's throw into `LoadPlugin`, which
        // `a_name_with_no_address_leaves_the_module_off_and_the_region_running`
        // below carries.
        assert!(MapImageService::from_config(&ini("not a uri", "")).is_err());
        assert!(MapImageService::off().endpoint().is_none());
        assert!(!MapImageService::off().enabled());
    }

    /// The capture the log witness below installs. Each module in this crate
    /// carries its own copy and none is exported.
    struct CapturedLines(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            CapturedLines(Arc::clone(&self.0))
        }
    }

    /// The log captured so far.
    fn captured(lines: &Arc<Mutex<Vec<u8>>>) -> String {
        String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .unwrap()
    }

    /// A subscriber writing into `lines`, installed as the process default for
    /// the duration of `body`. `body` can read what it has written so far with
    /// [`captured`], which is how the two halves of a held line are told apart.
    fn capture_into<T>(lines: &Arc<Mutex<Vec<u8>>>, body: impl FnOnce() -> T) -> T {
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(CapturedLines(Arc::clone(lines)))
            .finish();
        ferroan_testkit::log_capture::with_default(subscriber, body)
    }

    /// The shape `Standalone.ini` 23 and 128–129 ship — the module named, a
    /// service object named, no `MapImageServerURI` — and the two
    /// configurations either side of it: a `[Modules]` name that is not the
    /// pin's, and the name with an address. The first and the last answer as
    /// the pin answers them, off at its first gate (71–77) and on with the
    /// trimmed URI plus `/map`.
    /// The middle one is not one chain at the pin, and which it is depends on
    /// the name the section carries. The shipped includes name the in-process
    /// `MapImageService`, whose `MapImageService(IConfigSource)` constructor
    /// (`MapImageService.cs` 68–88) reads `TilesStoragePath` and no URI, so
    /// `LoadPlugin` answers the service, the null gate passes and `m_enabled`
    /// reaches true (124). The name `Grid.ini` 64 carries is the remote
    /// connector, and there the chain this round reproduces is the pin's: the
    /// constructor throws on an absent or empty URI
    /// (`MapImageServicesConnector.Initialise` 61–81), `ServerUtils.LoadPlugin`
    /// catches it and answers null (255–271), and the module's own second gate
    /// takes the null and returns with `m_enabled` false (99–103).
    /// Ferroan loads no plugin and ships only the connector, so the two names
    /// are one branch here: with no address there is nowhere to post, the
    /// module is off, one line is held, and the region starts. A region that
    /// stopped on the shipped shape instead would not start on the pin's own
    /// standalone configuration, which is what the merge queue found, and the
    /// gap between the two names' answers at the pin is recorded in
    /// [D-Q675-the-map-service-plugin-name-is-the-empty-string-gate](../../../docs/decisions/D-Q675-the-map-service-plugin-name-is-the-empty-string-gate.md).
    #[test]
    fn a_name_with_no_address_leaves_the_module_off_and_the_region_running() {
        // No `MapImageService` name under `[Modules]`: the gate at 71–77 closes
        // before the address is read at all.
        let no_name = Config::parse(
            "[Modules]\nMapImageService = LocalMapImageService\n[MapImageService]\nLocalServiceModule = MapImageService\nMapImageServerURI = http://127.0.0.1:9\n",
        )
        .unwrap();
        assert!(!MapImageService::from_config(&no_name).unwrap().enabled());
        // The name with no address, the key present and empty: `Ok`, the module
        // off, and one line -- held by the read and written by `write_notice`,
        // because the read runs before the region installs its log layer and an
        // event written there reaches no subscriber.
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        capture_into(&lines, || {
            let service = MapImageService::from_config(&ini("", "")).unwrap();
            assert!(!service.enabled());
            assert_eq!(service.endpoint(), None);
            assert!(
                !captured(&lines).contains("no server URI named"),
                "the read holds the line rather than losing it: {}",
                captured(&lines)
            );
            service.write_notice();
        });
        let logged = captured(&lines);
        assert_eq!(
            logged
                .matches("no server URI named in map image service config")
                .count(),
            1,
            "the pin writes one line for this gate, and the start goes on past it: {logged}"
        );
        assert!(
            logged.contains("WARN"),
            "a gate refusal is a warning and not an info line: {logged}"
        );
        // The name with no address, the key absent whole -- the shipped
        // standalone shape, and the same answer: the line is held, written once,
        // and the region goes on.
        let absent = Config::parse(
            "[Modules]\nMapImageService = MapImageServiceModule\n[MapImageService]\nLocalServiceModule = OpenSim.Services.MapImageService.dll:MapImageService\n",
        )
        .unwrap();
        let absent = MapImageService::from_config(&absent).unwrap();
        assert!(!absent.enabled());
        assert_eq!(absent.endpoint(), None);
        let shipped = Arc::new(Mutex::new(Vec::<u8>::new()));
        capture_into(&shipped, || absent.write_notice());
        assert_eq!(
            captured(&shipped)
                .matches("no server URI named in map image service config")
                .count(),
            1,
            "the shipped standalone shape is the one the merge queue started on: {}",
            captured(&shipped)
        );
        // The name with an address: the module on, and the endpoint the trimmed
        // URI plus `/map` (53, 79, 182).
        let on = MapImageService::from_config(&ini("http://127.0.0.1:9", "")).unwrap();
        assert!(on.enabled());
        assert_eq!(on.endpoint(), Some("http://127.0.0.1:9/map"));
    }

    /// The pin's second gate is not reproduced. At the pin a name `LoadPlugin`
    /// cannot load answers null (98) and the module stays off (99–103); here a
    /// name that is neither empty nor blank enables the module whatever it
    /// names, because Ferroan has no plugin manager and ships one connector.
    /// [D-Q675-the-map-service-plugin-name-is-the-empty-string-gate](../../../docs/decisions/D-Q675-the-map-service-plugin-name-is-the-empty-string-gate.md)
    /// records the departure. The first two names are the ones the shipped
    /// includes carry -- `Standalone.ini` 129 and `StandaloneHypergrid.ini` 143
    /// the in-process service, `Grid.ini` 64 and `GridHypergrid.ini` 90 the
    /// remote connector -- and the third is one no build at the pin loads. A
    /// port that added the pin's allowlist would redden the third.
    #[test]
    fn a_plugin_name_the_pin_could_not_load_still_enables_the_module() {
        for name in [
            "OpenSim.Services.MapImageService.dll:MapImageService",
            "OpenSim.Services.Connectors.dll:MapImageServicesConnector",
            "No.Such.Assembly.dll:NoSuchConnector",
        ] {
            let config = Config::parse(&format!(
                "[Modules]\nMapImageService = MapImageServiceModule\n\
                 [MapImageService]\n\
                 LocalServiceModule = {name}\n\
                 MapImageServerURI = http://127.0.0.1:9\n"
            ))
            .unwrap();
            let service = MapImageService::from_config(&config).unwrap();
            assert!(
                service.enabled(),
                "{name} must enable the module: the empty-string gate at 91 \
                 is the only one this key reaches"
            );
            assert_eq!(service.endpoint(), Some("http://127.0.0.1:9/map"));
        }
    }

    /// Every line the pin's `Initialise` writes about a start, and whether the
    /// module is on when it writes it: the three gate refusals (84–88, 90–95 and
    /// the connector's 73–77) and the two "enabled" lines (117 and 122). The
    /// read holds each one and `write_notice` writes it exactly once, at the
    /// level the pin writes it at, because the read runs before the region
    /// installs its log layer. A start that refused the module before any of
    /// these gates holds nothing.
    #[test]
    fn every_line_is_held_by_the_read_and_written_once() {
        let cases = [
            (
                ini("http://127.0.0.1:9", "RefreshTime = -1\n"),
                "negative refresh time given in map image service config",
                false,
                "WARN",
            ),
            (
                Config::parse(
                    "[Modules]\nMapImageService = MapImageServiceModule\n[MapImageService]\nLocalServiceModule = \nMapImageServerURI = http://127.0.0.1:9\n",
                )
                .unwrap(),
                "no service dll given in map image service config",
                false,
                "WARN",
            ),
            (
                ini("", ""),
                "no server URI named in map image service config",
                false,
                "WARN",
            ),
            (
                ini("http://127.0.0.1:9", ""),
                "enabled with no refresh and service object MapImageService",
                true,
                "INFO",
            ),
            (
                ini("http://127.0.0.1:9", "RefreshTime = 5\n"),
                "enabled with refresh time 5 min and service object MapImageService",
                true,
                "INFO",
            ),
        ];
        for (config, phrase, on, level) in cases {
            let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
            let service = capture_into(&lines, || {
                let service = MapImageService::from_config(&config).unwrap();
                assert!(
                    !captured(&lines).contains(phrase),
                    "the read holds the line rather than writing it to no subscriber: {phrase}"
                );
                service
            });
            assert_eq!(service.enabled(), on, "the module state for: {phrase}");
            capture_into(&lines, || service.write_notice());
            let logged = captured(&lines);
            assert_eq!(
                logged.matches(phrase).count(),
                1,
                "one line per start, written once: {phrase}"
            );
            assert!(
                logged.contains(level),
                "{phrase} is written at {level}, as the pin writes it: {logged}"
            );
        }
        // The two gates before the lines both hold nothing: this configuration
        // names no module and carries no `[MapImageService]` section, so it
        // refuses at the second, and `off()` holds no line either.
        let quiet = Arc::new(Mutex::new(Vec::<u8>::new()));
        capture_into(&quiet, || {
            MapImageService::off().write_notice();
            MapImageService::from_config(&Config::parse("[Network]\n").unwrap())
                .unwrap()
                .write_notice();
        });
        assert_eq!(
            captured(&quiet),
            "",
            "a gate before the lines writes nothing"
        );
    }

    /// 106–123: `refreshminutes * 60 * 1000` and the timer only above zero, so
    /// **a region with no `RefreshTime` leaves the timer off and the module
    /// loaded**. An absent key reads `null` and `Convert.ToInt32(null)` is 0.
    #[test]
    fn an_absent_or_zero_refresh_leaves_the_timer_off_and_the_module_loaded() {
        let absent = MapImageService::from_config(&ini("http://127.0.0.1:9", "")).unwrap();
        assert!(absent.enabled());
        assert_eq!(absent.refresh(), None);
        let zero =
            MapImageService::from_config(&ini("http://127.0.0.1:9", "RefreshTime = 0\n")).unwrap();
        assert!(zero.enabled());
        assert_eq!(zero.refresh(), None);
        let five =
            MapImageService::from_config(&ini("http://127.0.0.1:9", "RefreshTime = 5\n")).unwrap();
        assert_eq!(five.refresh(), Some(Duration::from_secs(5 * 60)));
        // The pin's own spelling: `Convert.ToInt32` trims and takes a sign.
        let spaced =
            MapImageService::from_config(&ini("http://127.0.0.1:9", "RefreshTime = +7\n")).unwrap();
        assert_eq!(spaced.refresh(), Some(Duration::from_secs(7 * 60)));
    }

    /// Text `Convert.ToInt32` throws on, and the one minute past which `108`'s
    /// `refreshminutes * 60 * 1000` overflows an `int`. `35791 * 60 * 1000` is
    /// 2147460000, the last that fits; `docs/found/Q675.md` measures both.
    #[test]
    fn a_garbage_or_wrapping_refresh_time_stops_startup() {
        assert!(
            MapImageService::from_config(&ini("http://127.0.0.1:9", "RefreshTime = soon\n"))
                .is_err()
        );
        assert!(
            MapImageService::from_config(&ini("http://127.0.0.1:9", "RefreshTime = 35792\n"))
                .is_err()
        );
        assert!(
            MapImageService::from_config(&ini("http://127.0.0.1:9", "RefreshTime = 35791\n"))
                .is_ok()
        );
    }

    /// `BaseServiceConnector.Initialise` (19–30): each key read over
    /// `["Network", section]` with the section last, so the section wins and
    /// `Network` is the fallback, and any `AuthType` but
    /// `BasicHttpAuthentication` leaves `m_Auth` null. The credentials are
    /// `BasicHttpAuthentication`'s `m_Username + ":" + m_Password`, base64.
    #[test]
    fn the_credentials_follow_the_sections_order() {
        let none = basic_auth(&ini("http://127.0.0.1:9", ""), "MapImageService").unwrap();
        assert!(none.is_none());
        let other = basic_auth(
            &ini("http://127.0.0.1:9", "AuthType = Digest\n"),
            "MapImageService",
        )
        .unwrap();
        assert!(other.is_none());

        let section_wins = Config::parse(
            "[Network]\nAuthType = BasicHttpAuthentication\nHttpAuthUsername = n\nHttpAuthPassword = p\n\
             [MapImageService]\nAuthType = BasicHttpAuthentication\nHttpAuthUsername = s\nHttpAuthPassword = q\n",
        )
        .unwrap();
        let header = basic_auth(&section_wins, "MapImageService")
            .unwrap()
            .expect("the section asks for Basic");
        assert_eq!(credentials(&header), "s:q");
        assert!(header.is_sensitive());

        // No section key: `Network` answers all three.
        let network_only = Config::parse(
            "[Network]\nAuthType = BasicHttpAuthentication\nHttpAuthUsername = n\nHttpAuthPassword = p\n\
             [MapImageService]\nMapImageServerURI = http://127.0.0.1:9\n",
        )
        .unwrap();
        let header = basic_auth(&network_only, "MapImageService")
            .unwrap()
            .expect("Network asks for Basic");
        assert_eq!(credentials(&header), "n:p");

        // A section `AuthType` of `None` over a `Network` one: the section's own
        // value wins, so no header, which is the pin's `GetConfigVarFromSections`.
        let section_none = Config::parse(
            "[Network]\nAuthType = BasicHttpAuthentication\nHttpAuthUsername = n\nHttpAuthPassword = p\n\
             [MapImageService]\nAuthType = None\n",
        )
        .unwrap();
        assert!(
            basic_auth(&section_none, "MapImageService")
                .unwrap()
                .is_none()
        );
    }

    /// `Basic <base64(user:pass)>`, read back off the header.
    fn credentials(header: &HeaderValue) -> String {
        let text = std::str::from_utf8(header.as_bytes()).unwrap();
        let encoded = text.strip_prefix("Basic ").unwrap();
        String::from_utf8(STANDARD.decode(encoded).unwrap()).unwrap()
    }

    /// One drawing per region and no queue: the worker holds the single slot
    /// and is the only thing that clears it, so a third request must not open a
    /// second drawing once the first finishes. The pin holds no slot — its
    /// guard (169–170) is measured against the last completed refresh, stamped
    /// at 188, and an `Elapsed` arriving during a draw passes it
    /// (docs/found/Q675.md carries the measurement) — so this is the brief's
    /// requirement and not a port of the pin's.
    #[test]
    fn one_slot_and_no_queue() {
        let service =
            MapImageService::from_config(&ini("http://127.0.0.1:9", "RefreshTime = 60\n")).unwrap();
        assert_eq!(service.request(), Trigger::Accepted);
        assert_eq!(service.request(), Trigger::Busy);
        assert_eq!(service.request(), Trigger::Busy);
        // A module that is off never reaches a drawing, and logs nothing
        // (`AddRegion` 132-133 returns before any line either).
        assert_eq!(MapImageService::off().request(), Trigger::Disabled);
    }

    /// The frame the row's evidence names, built by the one description the
    /// crate and the fixture generator share.
    fn region_frame() -> TerrainFrame {
        evidence_frame().expect("a region with a heightmap starts a frame")
    }

    /// A loopback map service that records every posted body and announces each
    /// arrival on the returned receiver. With `hold_first` the first reply waits
    /// on the returned [`Notify`], so a test can put a second request in while
    /// the worker is still drawing; [`Notify::notify_one`] stores a permit, so
    /// the release may land before or after that wait and the test does not have
    /// to order them.
    async fn recording_stub(
        hold_first: bool,
    ) -> (
        u16,
        Arc<std::sync::Mutex<Vec<String>>>,
        Option<Arc<Notify>>,
        tokio::sync::mpsc::Receiver<()>,
        tokio::task::JoinHandle<()>,
    ) {
        use axum::{Router, routing::post};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let gate = hold_first.then(|| Arc::new(Notify::new()));
        let (arrived_tx, arrived_rx) = tokio::sync::mpsc::channel(8);
        let held_first = Arc::new(AtomicBool::new(true));
        let recorder = Arc::clone(&seen);
        let held = gate.clone();
        let opener = held_first;
        let app = Router::new().route(
            "/map",
            post(move |body: String| {
                let recorder = Arc::clone(&recorder);
                let held = held.clone();
                let opener = Arc::clone(&opener);
                let arrived_tx = arrived_tx.clone();
                async move {
                    recorder.lock().unwrap().push(body);
                    let _ = arrived_tx.try_send(());
                    if let Some(held) = held.as_ref() {
                        // Only the first reply is held; every later one answers
                        // at once, which is what lets the second drawing finish.
                        if opener.swap(false, Ordering::AcqRel) {
                            held.notified().await;
                        }
                    }
                    (axum::http::StatusCode::OK, success())
                }
            }),
        );
        let server = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (port, seen, gate, arrived_rx, server)
    }

    /// Wait for the stub to announce an arrival, under a deadline: the worker
    /// draws on a task and posts over a socket, and a missing deadline would
    /// hang the test instead of failing it.
    async fn arrived(rx: &mut tokio::sync::mpsc::Receiver<()>, what: &str) {
        let got = tokio::time::timeout(Duration::from_secs(60), rx.recv())
            .await
            .unwrap_or_else(|_| panic!("the stub saw no arrival within 60 s: {what}"));
        got.expect("the stub is still up");
    }

    /// Take the one slot under a deadline. A refused [`MapImageService::request`]
    /// consumes nothing and starts nothing, so retrying is safe, and the deadline
    /// is what turns a worker that never cleared the slot into a failure rather
    /// than a hang.
    async fn request_until_accepted(service: &MapImageService) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
        loop {
            if service.request() == Trigger::Accepted {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the worker never released the one slot"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// The worker itself, which no other test in the crate reaches:
    /// [`MapImageService::spawn`] is called nowhere else, so the permit at 320,
    /// the drawing it wakes and the release at 524 could each be deleted and the
    /// suite would stay green. This drives the real loop over a real frame and a
    /// real socket: an accepted request draws and posts, a request that lands
    /// while that drawing is in flight is refused on the same slot and not
    /// queued, and once the drawing has finished a later one is accepted and
    /// posts again. `one_slot_and_no_queue` above witnesses the CAS alone.
    #[tokio::test]
    async fn the_worker_draws_and_posts_and_holds_the_one_slot() {
        let (port, seen, gate, mut arrivals, server) = recording_stub(true).await;
        let service =
            MapImageService::from_config(&ini(&format!("http://127.0.0.1:{port}"), "")).unwrap();
        assert!(service.enabled());
        let frame = Arc::new(region_frame());
        let worker = service
            .spawn(Arc::clone(&frame))
            .expect("an enabled module starts one worker");

        // The registration request `startup.rs` 2016 raises, answered by the
        // worker and not by the caller: the frame thread only took the reading.
        assert_eq!(service.request(), Trigger::Accepted);
        arrived(&mut arrivals, "the registration drawing").await;

        // The stub is holding that drawing's reply, so the worker is inside
        // `draw_and_post` and the slot is taken. A second request -- the pin's
        // second `Elapsed`, which its guard at 169-170 lets through and which
        // TB434 files -- is refused here and not queued behind the first.
        assert_eq!(service.request(), Trigger::Busy);
        assert_eq!(service.request(), Trigger::Busy);
        assert_eq!(seen.lock().unwrap().len(), 1, "a refusal posts nothing");

        // Release the reply. The worker finishes the drawing and is the only
        // thing that clears the slot, so the next request is accepted and draws
        // and posts a second time.
        gate.expect("the stub holds the first reply").notify_one();
        request_until_accepted(&service).await;
        arrived(&mut arrivals, "the second drawing").await;

        worker.abort();
        server.abort();
        frame.stop();
        let bodies = seen.lock().unwrap();
        assert_eq!(bodies.len(), 2, "two drawings, two posts, nothing queued");
        for body in bodies.iter() {
            // One 256 m cell for a 256 by 256 metre region: the region's own
            // location, the pin's term order and the JPEG the encoder wrote.
            assert!(body.starts_with("X=0&Y=0&"), "the region's first cell");
            assert!(body.contains("TYPE=image%2fjpeg"), "a JPEG post");
            assert!(body.contains("&DATA="), "the tile's bytes");
        }
    }

    /// The refresh arm. `HandleMaptileRefresh` (164-189) fires from a timer and
    /// `spawn`'s interval arm at 529-540 is what arms it, so a tick alone must
    /// draw and post with nobody calling [`MapImageService::request`]. The
    /// period cannot come from the configuration -- `refresh_minutes` (557)
    /// reads minutes and `m_refreshtime = refreshminutes * 60 * 1000` (108)
    /// multiplies by 60 -- so a test that waited for the shortest configured
    /// period would wait a minute; this builds the worker's own state at 50 ms
    /// instead, and `an_absent_or_zero_refresh_leaves_the_timer_off_and_the_module_loaded`
    /// witnesses the half `from_config` owns.
    #[tokio::test]
    async fn the_refresh_interval_arms_a_drawing_without_a_request() {
        let (port, seen, _gate, mut arrivals, server) = recording_stub(false).await;
        // `notice: None` because this service is not one `from_config` produced,
        // so it has no start line to hold; the held line is covered by
        // `every_line_is_held_by_the_read_and_written_once`.
        let service = MapImageService {
            inner: Some(Arc::new(Inner {
                client: MapUploadClient::new(&format!("http://127.0.0.1:{port}"), None).unwrap(),
                refresh: Some(Duration::from_millis(50)),
                trigger: Notify::new(),
                busy: AtomicBool::new(false),
            })),
            notice: None,
        };
        let frame = Arc::new(region_frame());
        let worker = service
            .spawn(Arc::clone(&frame))
            .expect("an enabled module starts one worker");

        // No `request` from anyone: the tick is the only trigger, and it is the
        // registration path that is covered above.
        arrived(&mut arrivals, "the refresh tick's drawing").await;

        worker.abort();
        server.abort();
        frame.stop();
        let bodies = seen.lock().unwrap();
        assert_eq!(bodies.len(), 1, "one tick, one drawing, one post");
        assert!(bodies[0].contains("TYPE=image%2fjpeg"));
    }

    /// `SKBitmap.ExtractSubset` (262) answers false when the subset is outside
    /// the source, which is the pin's failed extraction and its `continue` at
    /// 262–266. `top` is legitimately negative on a side that is not a multiple
    /// of [`CELL`], and the sums are taken in `i64` so a side near `i32::MAX`
    /// cannot panic under `-C overflow-checks=on`.
    #[test]
    fn a_subset_outside_the_bitmap_is_the_pins_failed_extraction() {
        let tile = Bitmap::new(4, 3).unwrap();
        let inside = extract_subset(&tile, 1, 1, 2, 2).expect("inside");
        assert_eq!((inside.width(), inside.height()), (2, 2));
        // The four refusals, one per bound.
        assert!(extract_subset(&tile, -1, 0, 2, 2).is_none());
        assert!(extract_subset(&tile, 0, -1, 2, 2).is_none());
        assert!(extract_subset(&tile, 3, 0, 2, 2).is_none());
        assert!(extract_subset(&tile, 0, 2, 2, 2).is_none());
        // The sums are `i64`: `left + width` at the top of the range does not
        // wrap, so this is a refusal and not a panic.
        assert!(extract_subset(&tile, i32::MAX - 1, 0, 2, 2).is_none());
        assert!(extract_subset(&tile, 0, i32::MAX - 1, 2, 2).is_none());
    }

    /// The field copy: a subset carries the source's pixels at the source's
    /// coordinates, not at its own. `Bitmap::new` fills with zeroed RGBA, so the
    /// pixel a subset did not copy is that and nothing else.
    #[test]
    fn a_subset_carries_the_pixels_it_copies() {
        let mut tile = Bitmap::new(3, 3).unwrap();
        tile.set_pixel(1, 2, Rgba::rgb(9, 8, 7));
        let subset = extract_subset(&tile, 1, 1, 2, 2).expect("inside");
        // Source (1, 2) is subset (0, 1) under the `left, top` the call gave.
        assert_eq!(subset.get_pixel(0, 1), Some(Rgba::rgb(9, 8, 7)));
        // Source (2, 1), subset (1, 0), was never painted.
        assert_eq!(
            subset.get_pixel(1, 0),
            Some(Rgba {
                red: 0,
                green: 0,
                blue: 0,
                alpha: 0
            })
        );
        // The source is untouched by the copy.
        assert_eq!(tile.get_pixel(1, 2), Some(Rgba::rgb(9, 8, 7)));
    }

    /// The stub the reply-shape cases post to, keyed by the `X` the request
    /// carries. One and two are the two answers `MapServerPostHandler`
    /// (`MapAddServerConnector.cs` 84–184) writes — `Util.sucessResultSuccess`
    /// at 174 and its `ResultFailureMessage` for the refused region at 163 —
    /// three is its failure with an empty message. The rest are the shapes a
    /// non-Tranquillity or half-written map service can send: seven the empty
    /// reply the connector's `IsNullOrEmpty` branch takes, eight the status
    /// that makes `EnsureSuccessStatusCode` throw into its `catch`, nine a
    /// well-formed `<Result>` outside the envelope the pin reads to, and ten
    /// the same success spelled in upper case.
    async fn stub() -> (u16, tokio::task::JoinHandle<()>) {
        use axum::{Router, routing::post};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let app = Router::new().route(
            "/map",
            post(|body: String| async move {
                let x = body
                    .split('&')
                    .find(|term| term.starts_with("X="))
                    .map(|term| &term[2..])
                    .unwrap_or_default();
                match x {
                    "1" => (axum::http::StatusCode::OK, success()),
                    "2" => (
                        axum::http::StatusCode::OK,
                        failure("Region not found at given coordinates"),
                    ),
                    "3" => (axum::http::StatusCode::OK, failure("")),
                    "4" => (axum::http::StatusCode::OK, envelope("<Result></Result>")),
                    "5" => (
                        axum::http::StatusCode::OK,
                        envelope("<Result>Maybe</Result>"),
                    ),
                    "6" => (
                        axum::http::StatusCode::OK,
                        envelope("<Other>something</Other>"),
                    ),
                    "7" => (axum::http::StatusCode::OK, String::new()),
                    "8" => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, success()),
                    // No `ServerResponse` element at all: the pin's
                    // `ReadToFollowing` never finds one and answers an empty map,
                    // which reads here as no `Result` field.
                    "9" => (
                        axum::http::StatusCode::OK,
                        "<Result>Success</Result>".to_owned(),
                    ),
                    "10" => (
                        axum::http::StatusCode::OK,
                        envelope("<Result>SUCCESS</Result>"),
                    ),
                    _ => (axum::http::StatusCode::OK, success()),
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (port, task)
    }

    fn success() -> String {
        "<?xml version =\"1.0\"?><ServerResponse><Result>Success</Result></ServerResponse>"
            .to_owned()
    }

    fn failure(message: &str) -> String {
        format!(
            "<?xml version =\"1.0\"?><ServerResponse><Result>Failure</Result><Message>{message}</Message></ServerResponse>"
        )
    }

    /// The envelope `ServerUtils.ParseXmlResponse` reads to before it reads any
    /// child, spelled the way the pin's own helpers spell it (Util.cs 778) so the
    /// only difference between a case and `success()` is the `Result` text.
    fn envelope(body: &str) -> String {
        format!("<?xml version =\"1.0\"?><ServerResponse>{body}</ServerResponse>")
    }

    /// A loopback map service that records the `X` and `Y` of every cell it is
    /// asked for, in the order the cut walks them, and refuses one chosen cell
    /// with the pin's `Region not found at given coordinates` failure. `None`
    /// refuses nothing. The recorded sequence is the pin's observable:
    /// `UploadMapTile` (248–250) walks `xx` on the outside over the width and
    /// `yy` on the inside over the height, so which prefix a refusal aborts
    /// depends on the nest, and a count alone cannot see the difference.
    async fn cut_recorder(
        refuse: Option<(i32, i32)>,
    ) -> (
        u16,
        std::sync::Arc<std::sync::Mutex<Vec<(i32, i32)>>>,
        tokio::task::JoinHandle<()>,
    ) {
        use axum::{Router, routing::post};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorder = std::sync::Arc::clone(&seen);
        let app = Router::new().route(
            "/map",
            post(move |body: String| {
                let recorder = std::sync::Arc::clone(&recorder);
                async move {
                    let term = |key: &str| {
                        body.split('&')
                            .find(|term| term.starts_with(key))
                            .map(|term| term[key.len()..].to_owned())
                            .unwrap_or_default()
                    };
                    let xy = (
                        term("X=").parse::<i32>().unwrap_or(i32::MIN),
                        term("Y=").parse::<i32>().unwrap_or(i32::MIN),
                    );
                    recorder.lock().unwrap().push(xy);
                    if Some(xy) == refuse {
                        (
                            axum::http::StatusCode::OK,
                            failure("Region not found at given coordinates"),
                        )
                    } else {
                        (axum::http::StatusCode::OK, success())
                    }
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (port, seen, task)
    }

    /// Every answer the C# map service writes, the shapes a half-written service
    /// can send, and the two shapes `ServerUtils.ParseXmlResponse` reads as
    /// nothing at all. `fixtures/map-upload/` records the pin's own connector
    /// answering each of them, and
    /// `every_recorded_case_matches_the_pinned_connector` in
    /// `crates/ferroan-region/tests/map_upload_fixtures.rs` compares the two.
    #[tokio::test]
    async fn the_reply_shapes_answer_as_the_pin_does() {
        let (port, task) = stub().await;
        let client = MapUploadClient::new(&format!("http://127.0.0.1:{port}"), None).unwrap();
        let scope = Uuid::from_u128(3);
        let tile = [0xFBu8, 0xFF, 0xBF, 0x00];
        let cases: [(i32, Result<(), UploadFailure>); 9] = [
            (1, Ok(())),
            (
                2,
                Err(UploadFailure::Service(
                    "Region not found at given coordinates".to_owned(),
                )),
            ),
            (3, Err(UploadFailure::Service(String::new()))),
            (
                4,
                Err(UploadFailure::Service("unknown result field".to_owned())),
            ),
            (
                5,
                Err(UploadFailure::Service(
                    "unknown result field contents".to_owned(),
                )),
            ),
            (
                6,
                Err(UploadFailure::Service(
                    "the reply carries no Result field".to_owned(),
                )),
            ),
            // An empty reply never reaches the parser: `IsNullOrEmpty` at 183
            // sends it to the `else` at 206, which logs "reply data does not
            // contain result field" (208). A reply that parses but carries no
            // `Result` falls out of the `if` at 204 and logs nothing. Both
            // return false at 221 with `reason` still the empty string it was
            // set to at 150, so the two are indistinguishable through the
            // connector's return value. docs/found/Q675.md records that.
            (
                7,
                Err(UploadFailure::Service(
                    "the reply carries no Result field".to_owned(),
                )),
            ),
            (
                8,
                Err(UploadFailure::Service(
                    "the map image service call failed: http: unsuccessful response status 500"
                        .to_owned(),
                )),
            ),
            // The envelope is what the pin reads to; a well-formed `<Result>`
            // outside it is not found.
            (
                9,
                Err(UploadFailure::Service(
                    "the reply carries no Result field".to_owned(),
                )),
            ),
        ];
        for (x, expected) in &cases {
            let got = client.add_map_tile(*x, 0, scope, &tile).await;
            assert_eq!(
                &got, expected,
                "X={x}: the reply the pin's handler writes was not read as the pin reads it"
            );
        }
        // `InvariantCultureIgnoreCase` on both words (194, 196), which is the
        // case the recording carries as `result-uppercase` and `failure-uppercase`.
        assert!(client.add_map_tile(10, 0, scope, &tile).await.is_ok());
        // A tile the service refuses on size is still posted and still refused:
        // the connector does not check the bitmap, the service does.
        task.abort();
    }

    /// `UploadMapTile` (231–238): a region of one cell uploads the one tile and
    /// reports one cell.
    #[tokio::test]
    async fn a_single_cell_region_uploads_one_tile() {
        let (port, task) = stub().await;
        let client = MapUploadClient::new(&format!("http://127.0.0.1:{port}"), None).unwrap();
        let cell = i32::try_from(CELL).unwrap();
        let tile = Bitmap::new(cell, cell).unwrap();
        let report =
            cut_and_upload(&client, Uuid::from_u128(3), "Test", &[1024, 2048], &tile).await;
        assert_eq!(
            report,
            UploadReport {
                cells: 1,
                uploaded: 1,
                subtiles: 0,
                aborted: false
            }
        );
        task.abort();
    }

    /// A larger region is cut into cells (248–277): two by two here, and the
    /// `X` and `Y` of each cell step by one cell from the region's own location.
    /// The pin walks `xx` on the outside over the width and `yy` on the inside
    /// over the height (248–250), so the four cells post in the order
    /// `(L, M)`, `(L, M+1)`, `(L+1, M)`, `(L+1, M+1)`. This records that
    /// sequence and not only the count, which a swapped nest also answers.
    #[tokio::test]
    async fn a_larger_region_is_cut_into_cells() {
        let (port, seen, task) = cut_recorder(None).await;
        let client = MapUploadClient::new(&format!("http://127.0.0.1:{port}"), None).unwrap();
        let tile = Bitmap::new(512, 512).unwrap();
        let report =
            cut_and_upload(&client, Uuid::from_u128(3), "Test", &[1024, 2048], &tile).await;
        assert_eq!(
            report,
            UploadReport {
                cells: 4,
                uploaded: 4,
                subtiles: 0,
                aborted: false
            }
        );
        assert_eq!(
            *seen.lock().unwrap(),
            vec![(1024, 2048), (1024, 2049), (1025, 2048), (1025, 2049)],
            "the pin's xx-outer cell order, not the yy-outer one"
        );
        task.abort();
    }

    /// A side that is not a multiple of [`CELL`] reaches the pin's failed
    /// extraction on the last cell of that side and on the `top` the flip makes
    /// negative, and those cells are counted as failed subtiles (262–266), not
    /// as uploads. 300 by 300 gives one cell inside and three refusals.
    #[tokio::test]
    async fn a_side_that_is_not_a_multiple_of_the_cell_counts_its_failed_subtiles() {
        let (port, task) = stub().await;
        let client = MapUploadClient::new(&format!("http://127.0.0.1:{port}"), None).unwrap();
        let tile = Bitmap::new(300, 300).unwrap();
        let report = cut_and_upload(&client, Uuid::from_u128(3), "Test", &[0, 0], &tile).await;
        assert_eq!(
            report,
            UploadReport {
                cells: 1,
                uploaded: 1,
                subtiles: 3,
                aborted: false
            }
        );
        task.abort();
    }

    /// 268–274: a cell the service refuses aborts the rest, so the report
    /// carries the cells it reached and `aborted`. This refuses the pin's third
    /// cell, `(L+1, M)` = `(1, 0)` for a region at the origin, which the
    /// xx-outer nest reaches only after `(0, 0)` and `(0, 1)`: the pin stores
    /// those two and stops, while a yy-outer nest would refuse `(1, 0)` second
    /// and stop after one. Refusing every cell instead would abort on the first
    /// of either order and witness nothing, so the refused cell is one specific
    /// cell and the recorded sequence is the witness.
    #[tokio::test]
    async fn a_refusal_aborts_the_rest_of_the_cells() {
        let (port, seen, task) = cut_recorder(Some((1, 0))).await;
        let client = MapUploadClient::new(&format!("http://127.0.0.1:{port}"), None).unwrap();
        let tile = Bitmap::new(512, 512).unwrap();
        let report = cut_and_upload(&client, Uuid::from_u128(3), "Test", &[0, 0], &tile).await;
        assert_eq!(
            report,
            UploadReport {
                cells: 3,
                uploaded: 2,
                subtiles: 0,
                aborted: true
            }
        );
        assert_eq!(
            *seen.lock().unwrap(),
            vec![(0, 0), (0, 1), (1, 0)],
            "the pin stops at the refused cell and never asks for (1, 1)"
        );
        task.abort();
    }

    /// A single-cell region whose one tile is refused reports the refusal and
    /// does not abort: 231–238 has no second cell to abort (268–274).
    #[tokio::test]
    async fn a_refused_single_cell_does_not_report_an_abort() {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        use axum::{Router, routing::post};
        let app = Router::new().route(
            "/map",
            post(|| async move {
                (
                    axum::http::StatusCode::OK,
                    envelope("<Result>Maybe</Result>"),
                )
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = MapUploadClient::new(&format!("http://127.0.0.1:{port}"), None).unwrap();
        let cell = i32::try_from(CELL).unwrap();
        let tile = Bitmap::new(cell, cell).unwrap();
        let report = cut_and_upload(&client, Uuid::from_u128(3), "Test", &[0, 0], &tile).await;
        assert_eq!(
            report,
            UploadReport {
                cells: 1,
                uploaded: 0,
                subtiles: 0,
                aborted: false
            }
        );
        task.abort();
    }

    /// The zero scope sends no `SCOPE` term (154), and a non-zero one sends it
    /// hyphenated. Both go to the same endpoint, so the two dictionaries the pin
    /// builds differ in one term and the stub reads it back.
    #[tokio::test]
    async fn the_scope_term_comes_and_goes_with_the_scope_id() {
        use axum::{Router, routing::post};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorder = std::sync::Arc::clone(&seen);
        let app = Router::new().route(
            "/map",
            post(move |body: String| {
                let recorder = std::sync::Arc::clone(&recorder);
                async move {
                    recorder.lock().unwrap().push(body);
                    (axum::http::StatusCode::OK, success())
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = MapUploadClient::new(&format!("http://127.0.0.1:{port}"), None).unwrap();
        let scope = Uuid::parse_str("00000000-0000-4000-8000-000000000003").unwrap();
        client
            .add_map_tile(1, 2, scope, &[0xFB, 0xFF, 0xBF, 0x00])
            .await
            .unwrap();
        client
            .add_map_tile(1, 2, Uuid::nil(), &[0xFB, 0xFF, 0xBF, 0x00])
            .await
            .unwrap();
        task.abort();
        let bodies = seen.lock().unwrap();
        assert_eq!(bodies.len(), 2);
        assert!(bodies[0].contains("SCOPE=00000000-0000-4000-8000-000000000003"));
        assert!(!bodies[1].contains("SCOPE"));
        // The order the pin's dictionary writes in, and the escape its encoder
        // makes of `image/jpeg`'s slash. The body's bytes are not asserted here:
        // `fixtures/map-upload/scope-success.json` records what the pin's own
        // connector posts for this very tile, and the integration test compares
        // Ferroan's body against it byte for byte rather than against a reading
        // of the base64.
        assert_eq!(
            bodies[0]
                .split('&')
                .map(|term| term.split('=').next().unwrap_or_default().to_owned())
                .collect::<Vec<_>>(),
            ["X", "Y", "SCOPE", "TYPE", "DATA"]
        );
        assert!(bodies[0].contains("TYPE=image%2fjpeg"));
        assert!(bodies[0].starts_with("X=1&Y=2&SCOPE="));
        assert!(bodies[1].starts_with("X=1&Y=2&TYPE=image%2fjpeg&DATA="));
    }
}
