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
//   Source/OpenSim.Services.GridService/HypergridLinker.cs (63, 65-161, 162-241, 243-287, 289-416, 418-445, 493-500, 502-505, 507-510)
//   Source/OpenSim.Services.GridService/GridService.cs (505-525, 745-758; read, not copied)
//   Source/OpenSim.Framework/Util.cs (528-641; read, not copied)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The hypergrid linker's link half (Q37a2a): what a grid does when a client
//! asks for a region by an address that is not its own. [`super::gatekeeper`]
//! answers the same question from the other side and
//! [`super::gatekeeper_connector`] is the call this module makes.
//!
//! [`HypergridLinker`] follows `HypergridLinker.cs` 65–510. [`HypergridLinker::open`]
//! is the constructor's gate (65–95): with no `[GridService]` section, or
//! without `HypergridLinker = true`, the pin returns early and leaves
//! `m_ThisGridInfo` null, and its `IsLocalGrid` (248–251) then dereferences
//! that null — a `NullReferenceException` out of `GridService.GetRegionByURI`
//! for any host-bearing name on a default configuration. Ferroan answers `None`
//! from [`HypergridLinker::open`] and the grid service answers as it did before
//! P1.14; the throw is recorded in docs/tranquillity-bugs. With the key on, the
//! pin builds a `GridInfo` and throws when it has no hypergrid configuration
//! (93–95), and [`HypergridLinker::open`] refuses the same way: a gatekeeper
//! this grid cannot name is the one thing the linker cannot work without.
//!
//! [`HypergridLinker::link_region`] is the `RegionURI` form (145–160) and
//! [`HypergridLinker::link_region_coords`] the map and console form (138–143,
//! 253–274). Both land in one of the two `TryCreateLinkImpl` bodies (163–240
//! and 289–416), which differ in how they fill the row before the call and are
//! the same afterwards: [`HypergridLinker::finish_link`]. The row is stored by
//! [`HypergridLinker::add_hyperlink_region`] (493–500) with the flags
//! `Hyperlink + NoDirectLogin + RegionOnline`, 512 + 8 + 4 = 524.
//!
//! Three things the pin does are not ported, each because the dependency is not
//! in this build rather than because the behavior is unwanted:
//!
//! * [`HypergridLinker::get_map_image`] (507–510) delegates to the connector's
//!   `GetMapImage` (`GatekeeperServiceConnector.cs` 161–216), whose second arm
//!   downloads the tile, decodes it with SkiaSharp, re-encodes it as JPEG and
//!   stores it through `IAssetService`. `ferroan-services` holds no asset
//!   service, so Ferroan always takes the pin's first arm (163–167) and a
//!   linked region's `TerrainImage` is [`map_image`], the placeholder.
//!   GridServer.HG.ini.example 404 does set `AssetService`, so a grid running
//!   that file fetches a tile and this one does not; [`HypergridLinker::open`]
//!   warns when the key is present.
//! * `m_MapTileDirectory` (91) and the `Directory.CreateDirectory` at 105–113
//!   are read and kept but never used: nothing is written to the directory
//!   while the arm above is unreachable, and creating one that stays empty is a
//!   side effect with no reader.
//! * The five-minute `dnscache` behind `RegionURI.ResolveDNS` (`Util.cs` 1779)
//!   is not ported; [`super::region_uri`] bounds each lookup instead.
//!
//! `TryUnlinkRegion` (418–445) and `RemoveHyperlinkRegion` (502–505) are
//! Q37a2b's and live here, because the member sits on the public
//! `IHypergridLinker`; the console commands that reach them (516–794), the XML
//! link file and the auto-mapping statics live in [`super::hypergrid_console`].

use std::sync::Arc;

use tokio::sync::Mutex;
use uuid::Uuid;

use ferroan_config::Config;
use ferroan_config::grid_info::GridInfo;

use crate::grid::gatekeeper_connector::{
    ConnectorError, GatekeeperSender, LinkReport, RemoteLink, map_image,
};
use crate::grid::open::parse_bool;
use crate::grid::region_uri::{RegionUri, build_hg_region_uri};
use crate::grid::wire::{
    GridRegion, escape_for_like, region_fields, region_to_world_loc, server_uri_setter,
    uints_to_long, world_to_region_loc,
};
use crate::regions::{RegionData, RegionFlag, RegionStore, RegionStoreError};

/// `[GridService] MapTileDirectory`'s default (91): `"maptiles"`.
pub const DEFAULT_MAP_TILE_DIRECTORY: &str = "maptiles";

/// `short.MaxValue`, the exclusive upper bound of the coordinate the map search
/// draws (141, 156).
const SHORT_MAX_VALUE: i32 = 32767;

/// The flags [`HypergridLinker::add_hyperlink_region`] writes (496):
/// `RegionFlags.Hyperlink + NoDirectLogin + RegionOnline`, 524.
pub const HYPERLINK_FLAGS: i32 = RegionFlag::Hyperlink as i32
    + RegionFlag::NoDirectLogin as i32
    + RegionFlag::RegionOnline as i32;

/// What a link fails with that is not the pin's null.
///
/// Every arm is an exception the pin lets leave `TryCreateLinkImpl` and reach
/// the handler's catch: the store's, a row whose cells the dictionary
/// constructor refuses, and the gatekeeper reply's cast at
/// `GatekeeperServiceConnector.cs` 115, which sits outside that method's `try`.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("regions store: {0}")]
    Store(#[from] RegionStoreError),
    #[error("the linked row's cells are not readable: {0}")]
    Row(#[from] crate::grid::wire::GridRegionError),
    #[error("the gatekeeper reply could not be read: {0}")]
    Remote(#[from] ConnectorError),
    /// `Convert.ToInt32(regions[0].Data["flags"])` (426), the one read
    /// `TryUnlinkRegion` makes of a stored cell: a row with no `flags` cell is
    /// the pin's `KeyNotFoundException` and a cell that holds no number its
    /// `FormatException`. Both leave the method and reach the console
    /// dispatcher with no catch around the handler.
    ///
    /// Boxed, because [`crate::grid::service::GridServiceError`] carries this
    /// enum in its own `Link` variant for the request path, so a variant
    /// holding it whole would make the two recursive without indirection.
    /// `service::row_flags` answers only `Flags` and `MissingCell`, and neither
    /// is built anywhere else, so the box never carries anything the two shapes
    /// do not.
    #[error(transparent)]
    Cell(#[from] Box<crate::grid::service::GridServiceError>),
}

/// The constructor's four `[GridService]` keys (71–95), read by
/// [`HypergridLinker::open`].
#[derive(Clone, Debug)]
pub struct LinkerSettings {
    /// `HypergridLinker`, false by default (71–72): the gate.
    pub enabled: bool,
    /// `AssetService` (78–80). Ferroan loads no plugin, so a value here is
    /// reported and dropped, and [`map_image`] is what a link answers either
    /// way.
    pub asset_service: Option<String>,
    /// `ScopeID` (85–87): the zero UUID when the key is absent or does not
    /// parse, which is what `UUID.TryParse` leaves in the `out`.
    pub scope_id: Uuid,
    /// `MapTileDirectory` (91), `"maptiles"` by default and empty when the key
    /// is empty.
    pub map_tile_directory: String,
}

/// [`HypergridLinker`], the linker's link half: the remote call and the row it
/// stores.
///
/// The pin holds `IRegionData`, `GridService`, `IAssetService`,
/// `GatekeeperServiceConnector`, `GridInfo` and a scope (54–63). Of those, the
/// two lookups `TryCreateLinkImpl` makes of `m_GridService` —
/// `GetRegionByPosition` (`GridService.cs` 505–525) and `GetRegionByUUID` — are
/// the store's own, snapped and read here from the same `Arc<D>` the grid
/// service holds, so the linker carries no reference back to the service that
/// would hold a reference to it.
pub struct HypergridLinker<D: RegionStore + ?Sized> {
    store: Arc<D>,
    sender: Arc<dyn GatekeeperSender>,
    grid_info: GridInfo,
    settings: LinkerSettings,
    /// `lock (this)` (283), held across the gatekeeper call by
    /// [`HypergridLinker::try_create_link`]. The `RegionURI` form (163) is
    /// called without it at the pin and is called without it here.
    lock: Mutex<()>,
}

impl<D: RegionStore + ?Sized> HypergridLinker<D> {
    /// `new HypergridLinker(config, gridService, db)` (65–131), the link half
    /// of it: the gate at 65–72, the four keys at 71–95, the `GridInfo` and its
    /// throw at 93–95, and the connector at 99. The console registrations
    /// (116–131) are Q37a2b's.
    ///
    /// `Ok(None)` is the gate's early return and `Err` the throw at 93–95.
    pub fn new(
        config: &Config,
        store: Arc<D>,
        sender: Arc<dyn GatekeeperSender>,
        settings: LinkerSettings,
    ) -> Result<Option<Self>, String> {
        if !settings.enabled {
            return Ok(None);
        }
        if let Some(asset) = settings
            .asset_service
            .as_deref()
            .filter(|asset| !asset.is_empty())
        {
            // 78–83: the pin loads the plugin here. This build has no asset
            // service to load it into, so the map tile is the placeholder
            // either way and the operator is told.
            tracing::warn!(
                "grid: [GridService] AssetService = {asset} is set, but this build stores no \
                 assets, so a linked region's map image is the placeholder"
            );
        }
        // 93: `new GridInfo(config)`, whose `defaultURI` argument defaults to
        // the empty string (`GridInfo.cs` 372).
        let grid_info = GridInfo::from_config(config, "");
        if !grid_info.has_hg_config {
            // 93–95: `throw new Exception("missing HyperGrid configuration")`.
            return Err("missing HyperGrid configuration".to_owned());
        }
        tracing::debug!(
            "[HYPERGRID LINKER]: Local Gatekeeper: {}",
            grid_info.gatekeeper_url()
        );
        tracing::debug!("[HYPERGRID LINKER]: Loaded all services...");
        Ok(Some(Self {
            store,
            sender,
            grid_info,
            settings,
            lock: Mutex::new(()),
        }))
    }

    /// The gate at 65–72 on its own: `[GridService] HypergridLinker`, read the
    /// way the other `[GridService]` keys are read. [`HypergridLinker::open`]
    /// asks it through this, so a caller deciding whether to build a transport
    /// before it calls `open` asks the same question with the same grammar.
    pub fn enabled(config: &Config) -> Result<bool, String> {
        match config.get("GridService", "HypergridLinker") {
            Some(text) => parse_bool("GridService", "HypergridLinker", text)
                .map_err(|error| error.to_string()),
            None => Ok(false),
        }
    }

    /// The constructor over the config, for the caller that has nothing else to
    /// read: the four keys at 71–95 and the gate at 65–72.
    pub fn open(
        config: &Config,
        store: Arc<D>,
        sender: Arc<dyn GatekeeperSender>,
    ) -> Result<Option<Self>, String> {
        Self::new(
            config,
            store,
            sender,
            LinkerSettings {
                enabled: Self::enabled(config)?,
                asset_service: config.get("GridService", "AssetService").map(str::to_owned),
                // 85–87: `UUID.TryParse` leaves the zero standing on a
                // failure, under [`crate::dotnet::parse_uuid`]'s grammar —
                // the pin's measured rule, not Rust's `Uuid::parse_str`.
                scope_id: config
                    .get("GridService", "ScopeID")
                    .and_then(crate::dotnet::parse_uuid)
                    .unwrap_or_else(Uuid::nil),
                map_tile_directory: config
                    .get("GridService", "MapTileDirectory")
                    .unwrap_or(DEFAULT_MAP_TILE_DIRECTORY)
                    .to_owned(),
            },
        )
    }

    /// `m_ScopeID` (85–87). Part one reads it nowhere: `TryUnlinkRegion` (423 and 431)
    /// and the auto-mapping statics (50–52) do, and they are Q37a2b's.
    pub fn scope_id(&self) -> Uuid {
        self.settings.scope_id
    }

    /// `m_MapTileDirectory` (91), kept as read and used by nothing while the
    /// asset arm of [`HypergridLinker::get_map_image`] is unreachable.
    pub fn map_tile_directory(&self) -> &str {
        &self.settings.map_tile_directory
    }

    /// `IsLocalGrid(string UriHost)` (248–251): `m_ThisGridInfo.IsLocalGrid`
    /// read as a boolean, so `-1` (a host this parse refuses) and `0` (a remote
    /// grid) both answer false and only this grid's own gatekeeper, or an alias
    /// of it, answers true.
    pub fn is_local_grid(&self, host: &str) -> bool {
        self.grid_info.is_local_grid_host(host)
    }

    /// `GetMapImage(UUID regionID, string imageURL)` (507–510), which delegates
    /// to the connector's `GetMapImage` (161–216). Ferroan takes that method's
    /// first arm (163–167) always: no asset service is loaded, so the tile is
    /// not retrieved and the placeholder is what a linked region carries.
    pub fn get_map_image(&self, region_id: Uuid, image_url: &str) -> Uuid {
        // 177–178: the debug line the pin writes before it decides.
        tracing::debug!(
            "[GATEKEEPER SERVICE CONNECTOR]: Map image at {image_url}, cached at {}",
            self.map_tile_path(region_id)
        );
        map_image()
    }

    /// `Path.Combine(storagePath, name + ".jpg")` (176), for the log line above
    /// and nothing else.
    fn map_tile_path(&self, region_id: Uuid) -> String {
        if self.settings.map_tile_directory.is_empty() {
            return format!("{region_id}.jpg");
        }
        format!("{}/{region_id}.jpg", self.settings.map_tile_directory)
    }

    /// `LinkRegion(UUID scopeID, RegionURI rurl)` (145–160): the map search's
    /// entry. An invalid URI and a local grid both answer null, and the
    /// coordinate is drawn rather than given.
    pub async fn link_region(
        &self,
        scope: Uuid,
        uri: &RegionUri,
    ) -> Result<Option<GridRegion>, LinkError> {
        if !uri.is_valid() {
            return Ok(None);
        }
        if uri.is_local_grid() {
            // 150–154. The flag was set by the caller: `GridService.cs` 546 and
            // 645 write `IsLocalGrid` from this module's own answer before they
            // reach here, and `RegionURI`'s constructor sets it for a name with
            // no host at all.
            tracing::info!("[HYPERGRID LINKER]: Cannot hyperlink to regions on the same grid");
            return Ok(None);
        }
        // 159: `Random.Shared.Next(0, short.MaxValue) << 8`.
        let xloc = map_xloc(rand::random_range(0..SHORT_MAX_VALUE));
        self.create_link_uri(scope, xloc, 0, uri, Uuid::nil()).await
    }

    /// `LinkRegion(UUID scopeID, string regionDescriptor)` (138–143), the form
    /// with no caller in the pin's tree: it draws a coordinate and hands the
    /// descriptor to [`HypergridLinker::link_region_coords`].
    ///
    /// The two `LinkRegion` overloads draw the coordinate by different
    /// expressions and to the same value: 141 writes
    /// `Util.RegionToWorldLoc((uint)Random.Shared.Next(0, Int16.MaxValue))`,
    /// which is `Util.cs` 450's `<< 8` on a `uint`, and 156 writes
    /// `Random.Shared.Next(0, short.MaxValue) << 8` in `int`. Both draw below
    /// `short.MaxValue`, so neither wraps and [`map_xloc`] serves both.
    pub async fn link_region_descriptor(
        &self,
        scope: Uuid,
        descriptor: &str,
    ) -> Result<Option<GridRegion>, LinkError> {
        let xloc = map_xloc(rand::random_range(0..SHORT_MAX_VALUE));
        // 141: the pin answers the `GridRegion` and drops the `out reason`.
        Ok(self
            .link_region_coords(scope, descriptor, xloc, 0, Uuid::nil())
            .await?
            .0)
    }

    /// `TryLinkRegionToCoords(UUID, string, int, int, UUID, out string)`
    /// (253–274), the member `IGridService.cs` 130 declares.
    ///
    /// Nothing at the pin reaches it. The comment over the private overload at
    /// 242 calls it "From the command line link-region (obsolete) and the map",
    /// but `RunLinkRegionCommand` (562–578) calls `TryCreateLink` (281–287)
    /// directly and never splits a descriptor, and `GridService.GetRegionByURI`
    /// (584) calls `LinkRegion(UUID, RegionURI)` (145–160); the one caller in
    /// the tree is `LinkRegion(UUID, string)` (138–143), which nothing calls.
    /// It is ported because the row names it, and because its `out reason` is
    /// the one public reading of the shared tail's reason. The console command's
    /// own entry, `TryCreateLink` under the lock, is Q37a2b's.
    ///
    /// [`build_hg_region_uri`] splits the descriptor into the address and the
    /// name, and 269 then overwrites the *answered* region's name with the
    /// address and the name joined and no separator. The stored row keeps the
    /// reply's `external_name`, which the remote gatekeeper built as its own
    /// URI with its slash, a space and the name (`GatekeeperService.cs` 240),
    /// so the answered name and the stored cell differ by that one space. The
    /// answer is the pin's: null on every refusal, with `reason` holding what
    /// the pin wrote into its `out`.
    pub async fn link_region_coords(
        &self,
        scope: Uuid,
        descriptor: &str,
        xloc: i32,
        yloc: i32,
        owner: Uuid,
    ) -> Result<(Option<GridRegion>, String), LinkError> {
        let mut reason = String::new();
        let Some((server_uri, region_name)) = build_hg_region_uri(descriptor) else {
            // 261–265.
            reason = "Wrong URI format for link-region".to_owned();
            return Ok((None, reason));
        };
        let mut linked = self
            .try_create_link(
                scope,
                xloc,
                yloc,
                // 267 hands the descriptor's name part on as a string, empty
                // among them, and never as a null.
                Some(region_name.as_str()),
                0,
                None,
                Some(&server_uri),
                owner,
                &mut reason,
            )
            .await?;
        if let Some(region) = linked.as_mut() {
            // 269: `regInfo.RegionName = serverURI + regionName`.
            region.region_name = Some(format!("{server_uri}{region_name}"));
        }
        Ok((linked, reason))
    }

    /// `TryCreateLink(...)` (281–287): the `lock (this)` around the string form
    /// of `TryCreateLinkImpl`. The lock is what stops two links from passing the
    /// free-coordinate check at 335–343 for the same coordinate.
    ///
    /// `pub(super)` for Q37a2b: the console commands in
    /// [`super::hypergrid_console`] are the three callers the pin's comment at
    /// 242 names — `RunLinkRegionCommand` (562–578), the deprecated
    /// `link-region` branch (636–674) and `ReadLinkFromConfig` (765–768) — and
    /// all three sit outside this module. `server_uri` is `None` for the two
    /// calls that go through the nine-argument overload at 276–279.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn try_create_link(
        &self,
        scope: Uuid,
        xloc: i32,
        yloc: i32,
        remote_region_name: Option<&str>,
        external_port: u32,
        external_host_name: Option<&str>,
        server_uri: Option<&str>,
        owner: Uuid,
        reason: &mut String,
    ) -> Result<Option<GridRegion>, LinkError> {
        let _guard = self.lock.lock().await;
        self.create_link_cells(
            scope,
            xloc,
            yloc,
            remote_region_name,
            external_port,
            external_host_name,
            server_uri,
            owner,
            reason,
        )
        .await
    }

    /// `TryCreateLinkImpl(UUID, int, int, RegionURI, UUID, out GridRegion)`
    /// (163–240): the row is filled from the URI, then the shared tail.
    ///
    /// This form has no `out reason`; every refusal here is a log line and a
    /// null, which is why `finish_link` takes a reason it cannot answer with.
    async fn create_link_uri(
        &self,
        scope: Uuid,
        xloc: i32,
        yloc: i32,
        uri: &RegionUri,
        owner: Uuid,
    ) -> Result<Option<GridRegion>, LinkError> {
        tracing::info!(
            "[HYPERGRID LINKER]: Link to {} {}, in <{}, {}>",
            uri.host_url(),
            uri.region_name,
            world_to_region_loc(xloc),
            world_to_region_loc(yloc)
        );
        // 169–178: the free-coordinate check, before the row is built.
        if self.occupied(scope, xloc, yloc).await?.is_some() {
            tracing::warn!(
                "[HYPERGRID LINKER]: Coordinates <{}, {}> are already occupied",
                world_to_region_loc(xloc),
                world_to_region_loc(yloc)
            );
            return Ok(None);
        }
        let mut region = GridRegion::blank();
        // 182–192. `HttpPort` is the URI's own port and `ServerURI` runs
        // through the property setter, which appends the slash (163).
        region.http_port = u32::try_from(uri.port).unwrap_or(0);
        region.external_host_name = Some(uri.host.clone());
        region.server_uri = Some(server_uri_setter(Some(&uri.host_url())));
        region.region_name = Some(uri.region_name.clone());
        region.region_loc_x = xloc;
        region.region_loc_y = yloc;
        region.scope_id = scope;
        region.estate_owner = owner;
        // 162: `dummyIP = new IPEndPoint(0, 0)`.
        region.internal_end_point_port = Some(0);

        let mut reason = String::new();
        // 201: the call. `None` on a zero id, as 204–208 answers.
        let linked = self.finish_link(scope, region, &mut reason, None).await?;
        if linked.is_none() {
            tracing::warn!("[HYPERGRID LINKER]: Unable to link region: {reason}");
        }
        Ok(linked)
    }

    /// `TryCreateLinkImpl(UUID, int, int, string, uint, string, string, UUID,
    /// out GridRegion, out string)` (289–416): the row is filled from four
    /// optional parts, and a `serverURI` present overrides the host and the
    /// port it was given (307–317).
    #[allow(clippy::too_many_arguments)]
    async fn create_link_cells(
        &self,
        scope: Uuid,
        xloc: i32,
        yloc: i32,
        remote_region_name: Option<&str>,
        external_port: u32,
        external_host_name: Option<&str>,
        server_uri: Option<&str>,
        owner: Uuid,
        reason: &mut String,
    ) -> Result<Option<GridRegion>, LinkError> {
        reason.clear();
        tracing::info!(
            "[HYPERGRID LINKER]: Link to {} {}, in <{}, {}>",
            match server_uri {
                Some(text) => text.to_owned(),
                None => format!(
                    "{}:{}",
                    external_host_name.unwrap_or("0.0.0.0"),
                    external_port
                ),
            },
            // 296: the name as the pin's format writes it, and a null formats
            // as the empty string.
            remote_region_name.unwrap_or(""),
            world_to_region_loc(xloc),
            world_to_region_loc(yloc)
        );

        let mut region = GridRegion::blank();
        // 300–302: the port of 80 when none was given.
        region.http_port = if external_port > 0 { external_port } else { 80 };
        // 303–306: `"0.0.0.0"` when no host was given.
        region.external_host_name = Some(external_host_name.unwrap_or("0.0.0.0").to_owned());
        if let Some(text) = server_uri {
            region.server_uri = Some(server_uri_setter(Some(text)));
            // 307–316: `new Uri(serverURI)` inside a `try` with an empty
            // `catch`, so a text the parse refuses leaves the host and the port
            // as they were.
            if let Ok(parsed) = url::Url::parse(text) {
                if let Some(host) = parsed.host_str() {
                    region.external_host_name = Some(host.to_owned());
                }
                // `(uint)uri.Port`, which is 80 or 443 where the text carries
                // no port. `port_or_known_default` answers `None` for a scheme
                // .NET has no default port for, and there `Uri.Port` throws
                // into the empty `catch`, so the port 300–302 chose stands.
                if let Some(port) = parsed.port_or_known_default() {
                    region.http_port = u32::from(port);
                }
            }
        }
        // 319–320: `remoteRegionName != string.Empty`, which a **null** passes
        // and an empty string does not. The blank row above carries
        // `string.Empty` for the name — the pin's field initialiser, and the
        // reason the empty string leaves it alone — so the three cases are the
        // three below, and the null is not the empty string: the connector sends
        // `info.RegionName` whatever it holds (84), and
        // `fixtures/grid/linker.json` records the two spellings the writer gives
        // them, `<value />` for this null (steps 13 and 19) and `<string />` for
        // the empty one (the sixteen deprecated-form and link-file bodies).
        match remote_region_name {
            // 319's comparison is false, so the blank's empty string stands.
            Some("") => {}
            Some(name) => region.region_name = Some(name.to_owned()),
            // 319's comparison is true for a null, and it assigns null.
            None => region.region_name = None,
        }
        region.region_loc_x = xloc;
        region.region_loc_y = yloc;
        region.scope_id = scope;
        region.estate_owner = owner;

        // 327–332: the same-grid refusal, before the coordinate is taken. This
        // check is the string form's own; the `RegionURI` form made it at 150.
        //
        // 327 reads the `ServerURI` **property**, not `RawServerURI`
        // (`IGridService.cs` 150–161), and the two commands that reach here
        // through the eight-argument overload at 276–278, which passes a null
        // `serverURI` at 278, leave `m_serverURI` empty: the deprecated
        // four-word form (662–663) and every section of a link file
        // (`ReadLinkFromConfig` 768–769). The property then generates
        // `http://<ExternalHostName>:<HttpPort>/` from what the command was
        // given, so the check compares that host and port against this grid's
        // gatekeeper. Reading the raw field instead would compare the empty
        // string, which `OSHHTPHost` carries as `OSHTTPURIFlags.Empty`
        // (`GridInfo.cs` 189–198) and `IsLocalGrid` answers `1` for
        // (603–613) — every link-file section and the deprecated form would be
        // refused as same-grid, which `fixtures/grid/linker.json` steps 24 and
        // 39 record the pin doing no such thing to.
        let server = region.server_uri_text();
        if self.is_local_grid(&server) {
            tracing::info!("[HYPERGRID LINKER]: Cannot hyperlink to regions on the same grid");
            *reason = "Cannot hyperlink to regions on the same grid".to_owned();
            return Ok(None);
        }
        // 335–343: the free-coordinate check, after the row this time.
        if let Some(occupied) = self
            .occupied(scope, region.region_loc_x, region.region_loc_y)
            .await?
        {
            tracing::warn!(
                "[HYPERGRID LINKER]: Coordinates <{}, {}> are already occupied by region {} \
                 with uuid {}",
                world_to_region_loc(xloc),
                world_to_region_loc(yloc),
                occupied.region_name.as_deref().unwrap_or(""),
                occupied.region_id
            );
            *reason = "Coordinates are already in use".to_owned();
            return Ok(None);
        }
        // 345–354: `new IPEndPoint(IPAddress.Parse("0.0.0.0"), 0)` inside a
        // `try` whose `catch` answers `"Internal error"`. Neither literal
        // throws, so the arm is unreachable and the port stands at zero.
        region.internal_end_point_port = Some(0);

        self.finish_link(
            scope,
            region,
            reason,
            Some("Remote region could not be found"),
        )
        .await
    }

    /// The tail both `TryCreateLinkImpl` bodies share (199–240 and 361–416):
    /// the gatekeeper call, the zero-id refusal, the row already stored under
    /// the id the reply named, and then the name, the map tile, the secret and
    /// the stored hyperlink row.
    ///
    /// `reason` is the pin's `out string`, which the connector writes into on
    /// its own failure paths; `zero_id` is what the string form replaces it
    /// with at 369 when the call answered true and named no region, and `None`
    /// is the `RegionURI` form, which logs the connector's own reason instead
    /// (207).
    async fn finish_link(
        &self,
        scope: Uuid,
        mut region: GridRegion,
        reason: &mut String,
        zero_id: Option<&'static str>,
    ) -> Result<Option<GridRegion>, LinkError> {
        // The property again, because the connector sends to it: 94 logs
        // `info.ServerURI` and 99 sends to it
        // (`GatekeeperServiceConnector.cs`), and for the two forms whose
        // `m_serverURI` is empty that is the generated
        // `http://<host>:<port>/`, not the empty string.
        let server_uri = region.server_uri_text();
        // 84 assigns `info.RegionName` whatever it holds, null included, and the
        // writer gives the two cases different spellings. The `unwrap_or_default`
        // this replaced carried the null across as the empty string, so the
        // preferred `link-region` form's request differed from the capture's in
        // that one member (Q37a2b's finding 4).
        let remote_name = region.region_name.clone();
        let report: LinkReport = crate::grid::gatekeeper_connector::link_region(
            &*self.sender,
            &server_uri,
            remote_name.as_deref(),
        )
        .await?;
        // The seven outs as they stand when the call answered, whose two size
        // defaults are `Constants.RegionSize` (199–200, 361–362).
        let link: RemoteLink = report.link;
        if !report.linked {
            // 202 and 364: the connector already wrote its reason in.
            reason.clone_from(&link.reason);
            return Ok(None);
        }
        if link.region_id.is_nil() {
            // 204–208 and 366–371.
            if let Some(text) = zero_id {
                *reason = text.to_owned();
            }
            return Ok(None);
        }

        // 210–217 and 373–380: a row already stored under that id wins, and the
        // row this call built is discarded. The guard ends with its block:
        // [`GridRegion::from_row`] locks the same row's fields again and a
        // `MutexGuard` is not reentrant.
        if let Some(existing) = self.store.get_by_id(link.region_id, scope).await? {
            let (pos_x, pos_y) = {
                let fields = existing.fields();
                (fields.pos_x, fields.pos_y)
            };
            tracing::debug!(
                "[HYPERGRID LINKER]: Region already exists in coordinates <{}, {}>",
                world_to_region_loc(pos_x),
                world_to_region_loc(pos_y)
            );
            return Ok(Some(GridRegion::from_row(&existing)?));
        }

        region.region_id = link.region_id;
        region.region_size_x = link.size_x;
        region.region_size_y = link.size_y;
        // 223–226 and 399–402: the external name when the reply carried one,
        // and the address itself when it did not. 400 assigns the property, so
        // the generated form is what a row with no `m_serverURI` is named.
        let named = if link.external_name.is_empty() {
            region.server_uri_text()
        } else {
            link.external_name.clone()
        };
        region.region_name = Some(named);
        tracing::debug!(
            "[HYPERGRID LINKER]: naming linked region {}, handle {}",
            region.region_name.as_deref().unwrap_or(""),
            link.handle
        );
        // 231 and 407: the map tile.
        region.terrain_image = self.get_map_image(link.region_id, &link.image_url);
        // 234 and 410: the origin's coordinates, stored in the secret.
        region.region_secret = Some(link.handle.to_string());
        // 236 and 412: the hyperlink row.
        self.add_hyperlink_region(&region).await?;
        tracing::info!(
            "[HYPERGRID LINKER]: Successfully linked to region {} at <{}, {}> with image {}",
            region.region_name.as_deref().unwrap_or(""),
            world_to_region_loc(region.region_loc_x),
            world_to_region_loc(region.region_loc_y),
            region.terrain_image
        );
        Ok(Some(region))
    }

    /// `GetRegionByPosition` (`GridService.cs` 505–525) over the store the grid
    /// service reads: the position snapped down to the region grid, the `uint`
    /// cast wrapping a negative coordinate.
    async fn occupied(&self, scope: Uuid, x: i32, y: i32) -> Result<Option<GridRegion>, LinkError> {
        let snap_x = region_to_world_loc(world_to_region_loc(x)) as i32;
        let snap_y = region_to_world_loc(world_to_region_loc(y)) as i32;
        match self.store.get_at(snap_x, snap_y, scope).await? {
            Some(row) => Ok(Some(GridRegion::from_row(&row)?)),
            None => Ok(None),
        }
    }

    /// `AddHyperlinkRegion(GridRegion, ulong)` (493–500):
    /// `RegionInfo2RegionData` (`GridService.cs` 745–758) with the flags cell
    /// overwritten, then `Store`. The handle the pin takes as its second
    /// argument is the one already written into `region_secret` at 410, so the
    /// row carries it and this does not take it twice.
    async fn add_hyperlink_region(&self, region: &GridRegion) -> Result<(), LinkError> {
        let mut data = region_fields(region)?;
        data.insert(
            "regionHandle".to_owned(),
            Some(uints_to_long(region.region_loc_x, region.region_loc_y).to_string()),
        );
        data.insert(
            "owner_uuid".to_owned(),
            Some(region.estate_owner.to_string()),
        );
        // 495–496: the flags cell is the three bits, not the row's own.
        data.insert("flags".to_owned(), Some(HYPERLINK_FLAGS.to_string()));
        let row = RegionData::new(
            region.region_id,
            region.scope_id,
            region.region_name.clone().unwrap_or_default(),
            region.region_loc_x,
            region.region_loc_y,
            region.region_size_x,
            region.region_size_y,
            data,
        );
        if !self.store.store(Arc::new(row)).await? {
            // `Store` answers false when no statement matched. The pin ignores
            // the answer and so does this; the row is simply not there.
            tracing::debug!("[HYPERGRID LINKER]: the hyperlink row was not stored");
        }
        Ok(())
    }

    /// `TryUnlinkRegion(string mapName)` (418–445): the one member of part two
    /// that sits on the public `IHypergridLinker` (`IGridService.cs` 128–132).
    ///
    /// The name search is `Util.EscapeForLike` output with no wildcard around
    /// it (423), so it matches one name exactly and case-insensitively under
    /// both providers. Only the *first* row the search answers is read, and
    /// only when its own `flags` cell carries the `Hyperlink` bit: a row that
    /// matches the name and is not a hyperlink leaves `regInfo` null and the
    /// command answers "region not found", even where a hyperlink of that name
    /// stands further down the list (TB466). The store's order is the pin's —
    /// MySQL's `order by regionName`, the Null provider's dictionary order —
    /// and both sides read the same first row.
    ///
    /// The `flags` cell is read with `Convert.ToInt32` (426), which throws out
    /// of this method for a row that carries no `flags` cell at all and for one
    /// that holds no number; both reach the console dispatcher with no catch
    /// around the handler, so [`LinkError`] carries them and the caller logs
    /// instead of answering a line.
    pub async fn try_unlink_region(&self, map_name: &str) -> Result<bool, LinkError> {
        tracing::debug!("[HYPERGRID LINKER]: Request to unlink {map_name}");
        let pattern = escape_for_like(map_name);
        let rows = self
            .store
            .get_by_name(&pattern, self.settings.scope_id)
            .await?;
        let mut region_id = None;
        if let Some(rows) = rows.as_ref().filter(|rows| !rows.is_empty()) {
            let first = &rows[0];
            let flags = super::service::row_flags(first, "flags").map_err(Box::new)?;
            if flags & RegionFlag::Hyperlink.as_bits() != 0 {
                region_id = Some(first.region_id());
            }
        }
        match region_id {
            Some(region_id) => {
                self.remove_hyperlink_region(region_id).await?;
                Ok(true)
            }
            None => {
                // 442: the log line is the only answer the pin gives, and the
                // console's own text is the caller's.
                tracing::info!("[HYPERGRID LINKER]: Region {map_name} not found");
                Ok(false)
            }
        }
    }

    /// `RemoveHyperlinkRegion(UUID regionID)` (502–505): the row goes. The
    /// store's answer is not read, as at the pin.
    async fn remove_hyperlink_region(&self, region_id: Uuid) -> Result<(), LinkError> {
        self.store.delete(region_id).await?;
        Ok(())
    }
}

/// `Random.Shared.Next(0, short.MaxValue) << 8` (141, 156): a drawn coordinate
/// on the region grid. `Next`'s upper bound is exclusive, so the draw is
/// `[0, 32766]` and the shift cannot leave `i32`. The pin's two `sizeX`/`sizeY`
/// out defaults (199–200, 361–362) read the same `Constants.RegionSize` the
/// connector's [`RemoteLink::defaults`] already carry, so nothing here restates
/// it.
fn map_xloc(draw: i32) -> i32 {
    draw.clamp(0, SHORT_MAX_VALUE - 1) << 8
}

#[cfg(test)]
mod tests;
