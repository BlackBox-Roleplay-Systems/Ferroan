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
//   Source/OpenSim.Services.GridService/GridService.cs (RegisterRegion 235–400,
//     RegionString 401, DeregisterRegion 414, GetNeighbours 446,
//     GetRegionByUUID 483, GetRegionByHandle 492, GetRegionByPosition 505,
//     GetRegionByName 527, GetRegionByURI 535, GetLocalRegionByName 588,
//     GetLocalRegionByURI 594, GetRegionsByName 622, GetRegionsByURI 633,
//     RegionInfo2RegionData 745, RegionData2RegionInfo 760, GetDefaultRegions
//     776, ParseFlags 1074)
//   Source/OpenSim.Framework/Constants.cs (MaximumRegionSize 49)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The grid service: registration, deregistration, the id lookups and the name
//! lookups over the regions store.
//!
//! `RegisterRegion` keeps the pin's order and its answer shapes: the zero-UUID
//! and 4096 refusals, the overlap box, the reservation and authentication
//! rules, the duplicate-name search, the move rules with their swallowed
//! delete, the `viewerLocalAddress` clearing, the configured flags, and the
//! store call whose exception the pin catches and answers as success anyway.
//! A refusal is `Ok(Refused(message))`; a store refusal or a row whose cells
//! the pin's `Convert.ToInt32` would throw on is `Err`, which the handler
//! answers as the bare failure document, as the pin's exception does.
//!
//! The pin loads an `IAuthenticationService` from `[GridService]
//! AuthenticationService`. This build has no in-process authentication plugin,
//! so a non-empty value refuses at open (`open.rs`) and a registration that
//! reaches the authenticate branch answers `No authentication possible`, as
//! the pin does when its configured service is absent.
//!
//! The name lookups parse their `NAME` with [`RegionUri`] and then answer as
//! the pin answers. A host-bearing URI is resolved through [`DnsResolver`] and
//! the host is asked of the hypergrid linker whether it is this grid's
//! (`GridService.cs` 541–547, 599–605 and 640–650). With no linker attached, or
//! with `[GridService] AllowHypergridMapSearch` off, it answers as C# answers a
//! non-local host: null from `GetRegionByURI` and `GetLocalRegionByURI`, an
//! empty list from `GetRegionsByURI`. `AllowHypergridMapSearch` is read at open
//! through the pin's own `GetBoolean`, so a malformed value refuses there
//! (docs/DECISIONS.md).

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ferroan_diag::{GRID_NAME_BYTES, GRID_RANGE_AREA, GRID_SEARCH_MAX, Kind};
use uuid::Uuid;

use crate::dotnet::convert_i32;
use crate::regions::{RegionData, RegionFlag, RegionStore, RegionStoreError, distance_compare};

use super::region_uri::{DnsResolver, RegionUri, RegionUriFault, SystemDns};
use super::wire::{
    GridRegion, REGION_SIZE, escape_for_like, handle_to_position, parse_flags, region_fields,
    region_to_world_loc, uints_to_long, world_to_region_loc,
};

/// `Constants.MaximumRegionSize` (`Constants.cs` 49), the position bound and
/// the search widening the store applies.
pub const MAXIMUM_REGION_SIZE: i32 = 4096;

/// The area bound behind `grid.range-area` (docs/LIMITS.md), in 256 m region
/// cells: 1024 x 1024 cells, a 256 km x 256 km area. `get_region_range` snaps
/// the four `Int32` coordinates to the region grid and refuses a snapped box
/// spanning more cells than this before the store is asked.
pub const MAXIMUM_RANGE_AREA: i64 = 1_048_576;

/// The `NAME` bound behind `grid.name-bytes` (docs/LIMITS.md), in bytes.
///
/// `GetRegionsByURI` turns the parsed URI into the `LIKE` pattern
/// `"%" + Util.EscapeForLike(mapname) + "%"` and the store charges that pattern
/// against `regions.row-bytes`, 16 KiB: the charge sits in each provider's
/// `get_by_name` (`regions/mod.rs` 924, `regions/mysql.rs` 438, `regions/pgsql.rs` 677).
/// `Util.EscapeForLike` at most doubles the text —
/// `\` to `\\`, `_` to `\_` and `%` to `\%` (`Util.cs` 4537–4541) —
/// and `RegionHostPortSpaceName` adds the `":/ "` separator and the port's
/// digits when the `NAME` carried a host. The two bounds are not nested: past
/// the field bound this refuses whatever the pattern would have been (8,193
/// plain bytes build an 8,195-byte pattern the store accepts), and inside the
/// bound the escaping can still carry a `NAME` past the store's: 8,192 `_`
/// double to 16,384 and the two percent wrappers reach 16,386, which `regions.row-bytes`
/// refuses. Each id names its own charge.
pub const MAXIMUM_NAME_BYTES: usize = 8 * 1024;

/// The `MAX` bound behind `grid.search-max` (docs/LIMITS.md).
///
/// `GetRegionsByURI` adds at most one row per row the store returned: a match
/// inserts one and may remove one, and a miss adds one only while `count` is
/// below `maxNumber`. The figure is Ferroan's own for the reply this method
/// builds. It followed from the store's ceiling as well — a `MAX` past
/// `regions.results` could not answer more rows than a smaller `MAX` did — and
/// Q823 raised that ceiling above this one, so where more than 1,024 rows match
/// a name pattern the pin now answers rows this refuses. No path the pin builds
/// asks that much, the grid handler's own `max` being 20
/// (`MapSearchModule.cs` 122), and raising this would let one request build a
/// reply sixteen times the size. `docs/limits/grid.search-max.md` records the
/// difference.
pub const MAXIMUM_SEARCH_RESULTS: i32 = 1024;

/// The clock `last_seen` reads, as a trait so a replay can fix it.
pub trait GridClock: Send + Sync {
    /// `Util.UnixTimeSinceEpoch`: whole seconds since the Unix epoch.
    fn unix_time(&self) -> i32;
}

#[derive(Clone, Copy, Default)]
pub struct SystemClock;

impl GridClock for SystemClock {
    fn unix_time(&self) -> i32 {
        let Ok(elapsed) = SystemTime::now().duration_since(UNIX_EPOCH) else {
            return 0;
        };
        i32::try_from(elapsed.as_secs()).unwrap_or(i32::MAX)
    }
}

/// What `RegisterRegion` answers: the pin returns the empty string on success
/// and a message on refusal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegisterOutcome {
    Success,
    Refused(String),
}

/// The failure shapes that reach `ProcessRequest`'s catch as the bare
/// failure document: a store refusal, a row cell the pin's conversions throw
/// on, a `NAME` the `RegionURI` parser refuses, and the two index errors the
/// name lookups raise themselves.
#[derive(Debug, thiserror::Error)]
pub enum GridServiceError {
    #[error("regions store: {0}")]
    Store(#[from] RegionStoreError),
    #[error(transparent)]
    Region(#[from] crate::grid::wire::GridRegionError),
    #[error("the stored flags cell at {field} is not an integer")]
    Flags { field: &'static str },
    #[error("the stored row has no {field} cell")]
    MissingCell { field: &'static str },
    /// A cell the console commands read directly (`GridService.cs` 1038–1039):
    /// a missing key is the pin's `KeyNotFoundException` and a null cell its
    /// `NullReferenceException` in `AddRow`'s `value.ToString()`.
    #[error("the stored row has no readable {key} cell")]
    UnreadableCell { key: &'static str },
    /// A `NAME` the port refuses to parse (`GridService.cs` 529, 590 and 626
    /// construct the URI there). The pin's `Parse` throws nothing — `RegionURI.cs`
    /// carries no `throw`, and `osUTF8Slice`'s indexer (`OSUTF8Slice.cs` 127–149),
    /// `SubUTF8` (601–635) and `SubUTF8Self` (644–698) clamp rather than run off
    /// the buffer — so this is the port's own refusal, not the pin's exception;
    /// see [`RegionUriFault`].
    #[error(transparent)]
    Name(#[from] RegionUriFault),
    /// `defregs[0]` on an empty list (`GridService.cs` 559 and 615), which is
    /// the pin's `ArgumentOutOfRangeException`. `GetDefaultRegions` never
    /// answers null, so the `defregs != null` guard beside it is always true
    /// and the empty case reaches the index.
    #[error("GetDefaultRegions answered no region for a default-region lookup")]
    NoDefaultRegion,
    /// `rinfos.RemoveAt(count - 1)` (`GridService.cs` 678) with an index the
    /// list does not have. `maxNumber` at 0 and a match on the first row ask
    /// for index -1, which is the pin's `ArgumentOutOfRangeException`.
    #[error("GetRegionsByURI removed index {index} from {len} rows")]
    RemoveAt { index: i32, len: usize },
    /// A bound from `docs/LIMITS.md` the request crossed. The refusal is
    /// reported through `ferroan_diag` before this is built.
    #[error("{id}: {observed} past the bound of {maximum}")]
    Limit {
        id: &'static str,
        maximum: usize,
        observed: usize,
    },
    /// A hypergrid link that threw rather than answering null: the store, a row
    /// whose cells the dictionary constructor refuses, or the gatekeeper reply's
    /// cast at `GatekeeperServiceConnector.cs` 115. The pin lets all three
    /// leave `HypergridLinker.TryCreateLinkImpl` and reach the handler's catch,
    /// so they reach this and the bare failure document.
    #[error("hypergrid link: {0}")]
    Link(#[from] crate::grid::hypergrid_linker::LinkError),
}

/// A bound the request crossed, in the shape `regions/mod.rs` 408 uses: report
/// it through the diagnostics catalog, then answer as the pin's exception does,
/// the bare failure document.
///
/// Both sides are signed so a negative `MAX` reads as under the bound rather
/// than as an enormous one: the pin's `int` accumulators start at 0 and grow,
/// so a negative `maxNumber` is inert, not over.
fn check_bound(id: &'static str, maximum: i64, observed: i64) -> Result<(), GridServiceError> {
    if observed <= maximum {
        return Ok(());
    }
    ferroan_diag::refuse(id, Kind::Hard, maximum as u64, observed as u64, "grid");
    Err(GridServiceError::Limit {
        id,
        maximum: maximum as usize,
        observed: observed as usize,
    })
}

/// The `[GridService]` settings `RegisterRegion` and `DeregisterRegion` read.
/// The pin reads them from the config on every call; the values never change
/// after load, so the service holds them.
#[derive(Clone, Debug)]
pub struct GridSettings {
    /// `DeleteOnUnregister`, true by default.
    pub delete_on_unregister: bool,
    /// `AllowDuplicateNames`, false by default.
    pub allow_duplicate_names: bool,
    /// `DefaultRegionFlags`, empty by default.
    pub default_region_flags: String,
    /// `Region_<name>` and `Region_<id>` flag lines, keyed by the suffix.
    pub region_flags: Vec<(String, String)>,
    /// `SuppressConsoleCommands`, false by default (`GridService.cs` 67–85).
    /// The pin reads it once at construction and it gates both the console
    /// command registration (902–1148) and `SetExtraServiceURLs` (137–138);
    /// the opener reads it for both and the service carries it for the
    /// registration gate in `ferroan-robust`.
    pub suppress_console_commands: bool,
    /// `AllowHypergridMapSearch`, false by default (`GridService.cs` 55 and
    /// 81). It gates the two non-local arms at 566–585 and 688–723, which ask
    /// [`super::hypergrid_linker::HypergridLinker`] to link the region across;
    /// with it off, and with the linker off, a host-bearing URI answers as C#
    /// answers a non-local host: null here and an empty list there.
    pub allow_hypergrid_map_search: bool,
}

impl Default for GridSettings {
    /// The pin's `GetBoolean` defaults (`GridService.cs` 71–73): deletion on,
    /// duplicate names off.
    fn default() -> Self {
        Self {
            delete_on_unregister: true,
            allow_duplicate_names: false,
            default_region_flags: String::new(),
            region_flags: Vec::new(),
            suppress_console_commands: false,
            allow_hypergrid_map_search: false,
        }
    }
}

impl GridSettings {
    /// The flag spec for a registering row: `Region_<trimmed name with spaces
    /// replaced>` first, and `Region_<id>` only when that line is absent or
    /// empty (`GridService.cs` 368–377).
    fn flag_spec(&self, name: Option<&str>, region_id: Uuid) -> String {
        let Some(name) = name else {
            return String::new();
        };
        let trimmed = name.trim().replace(' ', "_");
        let by_name = self
            .region_flags
            .iter()
            .find(|(key, _)| key == &format!("Region_{trimmed}"))
            .map(|(_, value)| value.as_str())
            .unwrap_or("");
        if !by_name.is_empty() {
            return by_name.to_owned();
        }
        self.region_flags
            .iter()
            .find(|(key, _)| key == &format!("Region_{region_id}"))
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    }
}

pub struct GridService<D: RegionStore + ?Sized, C: GridClock> {
    store: Arc<D>,
    clock: Arc<C>,
    settings: GridSettings,
    /// `m_ExtraFeatures` (`GridService.cs` 57), built once at construction by
    /// `SetExtraServiceURLs` (144–233) and handed to `GetExtraFeatures`
    /// (1149–1152). The pin's dictionary is static and every key is written at
    /// construction; one process holds one grid service, so the pairs live on
    /// the service in the same insertion order.
    extra_features: Vec<(String, String)>,
    /// `m_HypergridLinker` (`GridService.cs` 51 and 140): `None` where the
    /// pin's constructor returns early at `HypergridLinker.cs` 67–72 and leaves
    /// the object half-built. The pin then throws a `NullReferenceException`
    /// out of `IsLocalGrid` (248–251) for a host-bearing name; Ferroan answers
    /// as a non-local host with the map search off, which is the null and the
    /// empty list those arms already answer.
    linker: Option<Arc<super::hypergrid_linker::HypergridLinker<D>>>,
    /// The resolver `GetRegionByURI` (543), `GetLocalRegionByURI` (601) and
    /// `GetRegionsByURI` (642) resolve a host through. [`SystemDns`] is the
    /// production one; [`with_dns_resolver`](Self::with_dns_resolver) replaces
    /// it for a test.
    dns: Arc<dyn DnsResolver>,
}

impl<D: RegionStore + ?Sized, C: GridClock> GridService<D, C> {
    pub fn new(
        store: Arc<D>,
        clock: Arc<C>,
        settings: GridSettings,
        extra_features: Vec<(String, String)>,
    ) -> Self {
        Self {
            store,
            clock,
            settings,
            extra_features,
            linker: None,
            dns: Arc::new(SystemDns),
        }
    }

    /// `m_HypergridLinker` attached, as `GridService.cs` 140 attaches it. The
    /// pin's field is `protected static` and every one of its four readers
    /// (545, 603, 644, 715) dereferences it without a null test, which is the
    /// throw recorded in docs/tranquillity-bugs; Ferroan's `None` answers as
    /// the map search being off.
    pub fn with_linker(mut self, linker: Arc<super::hypergrid_linker::HypergridLinker<D>>) -> Self {
        self.linker = Some(linker);
        self
    }

    /// The resolver the three URI lookups resolve a host through.
    pub fn with_dns_resolver(mut self, dns: Arc<dyn DnsResolver>) -> Self {
        self.dns = dns;
        self
    }

    /// Whether a linker is attached, which is the pin's
    /// `m_HypergridLinker != null` at `GridService.cs` 545.
    pub fn has_linker(&self) -> bool {
        self.linker.is_some()
    }

    /// `m_HypergridLinker` (`GridService.cs` 51 and 140), for the console
    /// commands `HypergridLinker.cs` 116–131 registers: the pin's handlers are
    /// methods of the linker, so [`super::hypergrid_console::HypergridConsole`]
    /// is built over the linker and the store this service holds, and
    /// `ferroan-robust` registers it only where [`has_linker`](Self::has_linker)
    /// is true, as the constructor's early return at 67–72 leaves the pin's five
    /// registrations unmade.
    pub fn linker(&self) -> Option<&Arc<super::hypergrid_linker::HypergridLinker<D>>> {
        self.linker.as_ref()
    }

    pub fn store(&self) -> &Arc<D> {
        &self.store
    }

    pub fn settings(&self) -> &GridSettings {
        &self.settings
    }

    /// `GetExtraFeatures` (`GridService.cs` 1149–1152): the dictionary
    /// `SetExtraServiceURLs` built at construction, in insertion order.
    pub fn get_extra_features(&self) -> &[(String, String)] {
        &self.extra_features
    }

    /// `RegisterRegion` (`GridService.cs` 235–400).
    pub async fn register_region(
        &self,
        scope: Uuid,
        region: &GridRegion,
    ) -> Result<RegisterOutcome, GridServiceError> {
        if region.region_id.is_nil() {
            return Ok(RegisterOutcome::Refused(
                "Invalid RegionID - cannot be zero UUID".to_owned(),
            ));
        }

        if region.region_loc_y <= MAXIMUM_REGION_SIZE {
            return Ok(RegisterOutcome::Refused(format!(
                "Region location reserved for HG links coord Y must be higher than {}",
                MAXIMUM_REGION_SIZE / 256
            )));
        }

        const OVERLAP: &str = "Region overlaps another region";
        let rdatas = self
            .store
            .get_range(
                region.region_loc_x,
                region.region_loc_y,
                region
                    .region_loc_x
                    .wrapping_add(region.region_size_x)
                    .wrapping_sub(1),
                region
                    .region_loc_y
                    .wrapping_add(region.region_size_y)
                    .wrapping_sub(1),
                scope,
            )
            .await?;
        if rdatas.len() > 1 {
            tracing::warn!(
                "grid: register region {scope} overlaps with {} regions",
                rdatas.len()
            );
            return Ok(RegisterOutcome::Refused(OVERLAP.to_owned()));
        }
        let existing = rdatas.first().map(Arc::clone);
        if let Some(row) = &existing {
            if row.region_id() != region.region_id {
                tracing::warn!("grid: register region conflict in scope {scope}");
                return Ok(RegisterOutcome::Refused(OVERLAP.to_owned()));
            }

            // The reservation and authentication rules, 270–304. The flags
            // cell of a row this service stored is always present and an
            // integer; a hand-built row that is not reaches the pin's
            // KeyNotFoundException, FormatException or OverflowException here,
            // which the handler answers as the bare failure.
            let mut flags = row_flags(row, "flags")?;
            if flags & RegionFlag::Reservation.as_bits() != 0 {
                // Regions reserved for the null key cannot be taken. The cell
                // is read as the pin casts it: a null cell compares unequal to
                // the zero string and falls into the authentication branch.
                let principal = match row.data().get("PrincipalID") {
                    Some(cell) => cell.clone(),
                    None => {
                        return Err(GridServiceError::MissingCell {
                            field: "PrincipalID",
                        });
                    }
                };
                if principal.as_deref() == Some("00000000-0000-0000-0000-000000000000") {
                    return Ok(RegisterOutcome::Refused(
                        "Region location is reserved".to_owned(),
                    ));
                }
                // Treat it as an auth request. This build loads no
                // authentication service, so the branch always answers the
                // pin's no-service refusal.
                flags |= RegionFlag::Authenticate.as_bits();
            }
            if flags & RegionFlag::Authenticate.as_bits() != 0 {
                return Ok(RegisterOutcome::Refused(
                    "No authentication possible".to_owned(),
                ));
            }
        }

        // The duplicate-name search, 308–323. The name is escaped for LIKE and
        // the search is case-folded by both providers (D163).
        if !self.settings.allow_duplicate_names {
            let name = region.region_name.as_deref().unwrap_or("");
            let dupe = self
                .store
                .get_by_name(&escape_for_like(name), scope)
                .await?;
            if let Some(rows) = dupe {
                for row in rows {
                    if row.region_id() != region.region_id {
                        tracing::warn!(
                            "grid: region tried to register using a duplicate name: {} ({}) against {} ({})",
                            name,
                            region.region_id,
                            row.region_name(),
                            row.region_id()
                        );
                        return Ok(RegisterOutcome::Refused("Duplicate region name".to_owned()));
                    }
                }
            }
        }

        // An old record for the same id elsewhere, 325–348. The pin deletes it
        // inside a try/catch that swallows the failure and carries on.
        let moved = self.store.get_by_id(region.region_id, scope).await?;
        if let Some(row) = &moved {
            // The guard ends with the block: a `MutexGuard` is not `Send`, so
            // none may be live across the `delete` below.
            let elsewhere = {
                let fields = row.fields();
                fields.pos_x != region.region_loc_x || fields.pos_y != region.region_loc_y
            };
            if elsewhere {
                let flags = row_flags(row, "flags")?;
                if flags & RegionFlag::NoMove.as_bits() != 0 {
                    return Ok(RegisterOutcome::Refused(
                        "Can't move this region".to_owned(),
                    ));
                }
                if flags & RegionFlag::LockedOut.as_bits() != 0 {
                    return Ok(RegisterOutcome::Refused("Region locked out".to_owned()));
                }
                if let Err(error) = self.store.delete(region.region_id).await {
                    // GridService.cs 340–347 catches and logs at debug.
                    tracing::debug!("grid: database exception deleting the old entry: {error}");
                }
            }
        }

        // Everything is ok, let's register, 350–397.
        let mut data = region_fields(region)?;
        data.insert(
            "regionHandle".to_owned(),
            Some(uints_to_long(region.region_loc_x, region.region_loc_y).to_string()),
        );
        data.insert(
            "owner_uuid".to_owned(),
            Some(region.estate_owner.to_string()),
        );

        // A region that no longer registers a local address clears the one
        // stored for it, 354–359.
        let clear_local = moved.is_some()
            && !data.contains_key("viewerLocalAddress")
            && moved.as_ref().is_some_and(|row| {
                row.data()
                    .get("viewerLocalAddress")
                    .and_then(|cell| cell.as_deref())
                    .is_some_and(|text| !text.is_empty())
            });
        if clear_local {
            data.insert("viewerLocalAddress".to_owned(), Some(String::new()));
        }

        let mut region_flags = 0;
        if let Some(row) = &moved {
            region_flags = row_flags(row, "flags")?;
            region_flags &= !RegionFlag::Reservation.as_bits();
        }

        if let Some(name) = region.region_name.as_deref()
            && !name.is_empty()
        {
            let mut warn = |part: &str| {
                tracing::warn!("grid: Error in flag specification: {part}");
            };
            region_flags =
                parse_flags(region_flags, &self.settings.default_region_flags, &mut warn);
            let spec = self.settings.flag_spec(Some(name), region.region_id);
            region_flags = parse_flags(region_flags, &spec, &mut warn);
        }

        region_flags |= RegionFlag::RegionOnline.as_bits();
        data.insert("flags".to_owned(), Some(region_flags.to_string()));

        // The name cell: the pin assigns `RegionName` from the constructor's
        // value, which the HTTP form always makes a string; the empty default
        // covers a null only if one ever arrives here.
        let row = RegionData::new(
            region.region_id,
            scope,
            region.region_name.clone().unwrap_or_default(),
            region.region_loc_x,
            region.region_loc_y,
            region.region_size_x,
            region.region_size_y,
            data,
        );
        row.fields().data.insert(
            "last_seen".to_owned(),
            Some(self.clock.unix_time().to_string()),
        );

        // GridService.cs 382–390 catches the store's exception and answers
        // success anyway.
        if let Err(error) = self.store.store(Arc::new(row)).await {
            tracing::debug!("grid: database exception storing the region: {error}");
        }

        Ok(RegisterOutcome::Success)
    }

    /// `DeregisterRegion` (`GridService.cs` 414–444). The lookup is under the
    /// zero scope, as the pin's is.
    pub async fn deregister_region(&self, region_id: Uuid) -> Result<bool, GridServiceError> {
        let Some(row) = self.store.get_by_id(region_id, Uuid::nil()).await? else {
            return Ok(false);
        };

        let mut flags = row_flags(&row, "flags")?;

        if !self.settings.delete_on_unregister || flags & RegionFlag::Persistent.as_bits() != 0 {
            flags &= !RegionFlag::RegionOnline.as_bits();
            {
                let mut fields = row.fields();
                fields
                    .data
                    .insert("flags".to_owned(), Some(flags.to_string()));
                fields.data.insert(
                    "last_seen".to_owned(),
                    Some(self.clock.unix_time().to_string()),
                );
            }
            // GridService.cs 431–438 catches the store's exception.
            if let Err(error) = self.store.store(Arc::clone(&row)).await {
                tracing::debug!(
                    "grid: database exception storing the deregistered region: {error}"
                );
            }
            return Ok(true);
        }

        // The pin's delete is not wrapped here: a store refusal escapes to the
        // handler's catch, as the pin's exception does.
        Ok(self.store.delete(region_id).await?)
    }

    /// `GetNeighbours` (`GridService.cs` 446–481): the ring one unit wider
    /// than the region, minus the region itself and minus hyperlinks.
    pub async fn get_neighbours(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Result<Vec<GridRegion>, GridServiceError> {
        let mut regions = Vec::new();
        let Some(region) = self.store.get_by_id(region_id, scope).await? else {
            tracing::warn!(
                "grid: GetNeighbours() called for scope {scope}, region {region_id} but no such region found"
            );
            return Ok(regions);
        };

        let (pos_x, pos_y, size_x, size_y) = {
            let fields = region.fields();
            (fields.pos_x, fields.pos_y, fields.size_x, fields.size_y)
        };
        let rdatas = self
            .store
            .get_range(
                pos_x.wrapping_sub(1),
                pos_y.wrapping_sub(1),
                pos_x.wrapping_add(size_x).wrapping_add(1),
                pos_y.wrapping_add(size_y).wrapping_add(1),
                scope,
            )
            .await?;

        for rdata in rdatas {
            if rdata.region_id() != region_id {
                let flags = row_flags(&rdata, "flags")?;
                // No hyperlinks as neighbours.
                if flags & RegionFlag::Hyperlink.as_bits() == 0 {
                    regions.push(GridRegion::from_row(&rdata)?);
                }
            }
        }

        Ok(regions)
    }

    /// `GetRegionByUUID` (`GridService.cs` 483–490).
    pub async fn get_region_by_uuid(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Result<Option<GridRegion>, GridServiceError> {
        match self.store.get_by_id(region_id, scope).await? {
            Some(row) => Ok(Some(GridRegion::from_row(&row)?)),
            None => Ok(None),
        }
    }

    /// `GetRegionByHandle` (`GridService.cs` 492–497): the handle's two
    /// halves, truncated to `int`, read as a position.
    pub async fn get_region_by_handle(
        &self,
        scope: Uuid,
        handle: u64,
    ) -> Result<Option<GridRegion>, GridServiceError> {
        let (x, y) = handle_to_position(handle);
        self.get_region_by_position(scope, x, y).await
    }

    /// `GetRegionByPosition` (`GridService.cs` 505–525): the position snapped
    /// down to the region grid, with the `uint` cast wrapping a negative
    /// coordinate.
    pub async fn get_region_by_position(
        &self,
        scope: Uuid,
        x: i32,
        y: i32,
    ) -> Result<Option<GridRegion>, GridServiceError> {
        let snap_x = region_to_world_loc(world_to_region_loc(x)) as i32;
        let snap_y = region_to_world_loc(world_to_region_loc(y)) as i32;
        match self.store.get_at(snap_x, snap_y, scope).await? {
            Some(row) => Ok(Some(GridRegion::from_row(&row)?)),
            None => Ok(None),
        }
    }

    /// `GetRegionByName` (`GridService.cs` 527–533).
    pub async fn get_region_by_name(
        &self,
        scope: Uuid,
        name: &str,
    ) -> Result<Option<GridRegion>, GridServiceError> {
        let mut uri = parse_name(name)?;
        if !uri.is_valid() {
            return Ok(None);
        }
        self.get_region_by_uri(scope, &mut uri).await
    }

    /// `GetRegionByURI` (`GridService.cs` 535–586).
    ///
    /// The pin resolves a host-bearing URI's DNS and asks the hypergrid linker
    /// whether that host is this grid's (541–547), then searches the remote
    /// map and links the region when it is not (566–585). The URI is the pin's
    /// mutable one: `ResolveDNS` writes the address into it and 546 writes the
    /// linker's answer back through the `IsLocalGrid` setter, which clears the
    /// host.
    ///
    /// With no linker attached the pin throws a `NullReferenceException` at 545
    /// instead of answering; Ferroan answers what a non-local host with
    /// `AllowHypergridMapSearch` off answers, which is null.
    pub async fn get_region_by_uri(
        &self,
        scope: Uuid,
        uri: &mut RegionUri,
    ) -> Result<Option<GridRegion>, GridServiceError> {
        if !uri.is_valid() {
            return Ok(None);
        }
        let mut local_grid = true;
        if uri.has_host() {
            // 543–544: a host nothing resolves answers null before the linker
            // is asked.
            if !uri.resolve_dns(&*self.dns).await {
                return Ok(None);
            }
            local_grid = self.is_local_host(&uri.host_url());
            uri.set_is_local_grid(local_grid);
        }

        if local_grid {
            if uri.has_region_name() {
                return Ok(
                    match self.store.get_specific(&uri.region_name, scope).await? {
                        Some(row) => Some(GridRegion::from_row(&row)?),
                        None => None,
                    },
                );
            }

            // `defregs[0]` (559): `GetDefaultRegions` builds its list and never
            // answers null, so the `defregs != null` guard beside it is always
            // true and an empty list reaches the index as the pin's
            // `ArgumentOutOfRangeException` rather than answering null.
            return self.first_default(scope).await;
        }

        // 566–567: the map search is the maintainer's ruling for Q29d and
        // turns on with the linker.
        if !self.settings.allow_hypergrid_map_search {
            return Ok(None);
        }

        // 569–582: a stored hyperlink row whose text after `://` is this map
        // name answers, and the search runs before the linker is asked at 584.
        let mapname = uri.region_host_port_space_name();
        let pattern = format!("%{}", escape_for_like(&mapname));
        if let Some(rows) = self.store.get_by_name(&pattern, scope).await? {
            for row in rows {
                if linked_row_matches(&row, &mapname) {
                    return Ok(Some(GridRegion::from_row(&row)?));
                }
            }
        }

        match &self.linker {
            Some(linker) => Ok(linker.link_region(scope, uri).await?),
            None => Ok(None),
        }
    }

    /// `m_HypergridLinker.IsLocalGrid(uri.HostUrl)` (545, 603 and 644): the
    /// pin's four readers all dereference the field without a null test, which
    /// is the throw docs/tranquillity-bugs records. With no linker attached
    /// Ferroan answers "not this grid's", which is the answer the map search
    /// being off already gives.
    fn is_local_host(&self, host: &str) -> bool {
        match &self.linker {
            Some(linker) => linker.is_local_grid(host),
            None => false,
        }
    }

    /// `GetLocalRegionByName` (`GridService.cs` 588–592). Unlike
    /// `GetRegionByName` this does not test `IsValid` first; the callee does.
    pub async fn get_local_region_by_name(
        &self,
        scope: Uuid,
        name: &str,
    ) -> Result<Option<GridRegion>, GridServiceError> {
        let mut uri = parse_name(name)?;
        self.get_local_region_by_uri(scope, &mut uri).await
    }

    /// `GetLocalRegionByURI` (`GridService.cs` 594–620). The host branch
    /// (599–605) refuses a URI that is not this grid's and, unlike 546, does
    /// not write the answer back: this reader never links, so the host stays in
    /// the URI.
    pub async fn get_local_region_by_uri(
        &self,
        scope: Uuid,
        uri: &mut RegionUri,
    ) -> Result<Option<GridRegion>, GridServiceError> {
        if !uri.is_valid() {
            return Ok(None);
        }
        if uri.has_host() {
            if !uri.resolve_dns(&*self.dns).await {
                return Ok(None);
            }
            if !self.is_local_host(&uri.host_url()) {
                return Ok(None);
            }
        }

        if uri.has_region_name() {
            return Ok(
                match self.store.get_specific(&uri.region_name, scope).await? {
                    Some(row) => Some(GridRegion::from_row(&row)?),
                    None => None,
                },
            );
        }

        // 615: the same `defregs[0]`.
        self.first_default(scope).await
    }

    /// `GetRegionsByName` (`GridService.cs` 622–631).
    pub async fn get_regions_by_name(
        &self,
        scope: Uuid,
        name: &str,
        max_number: i32,
    ) -> Result<Vec<GridRegion>, GridServiceError> {
        let mut uri = parse_name(name)?;
        if !uri.is_valid() {
            return Ok(Vec::new());
        }
        self.get_regions_by_uri(scope, &mut uri, max_number).await
    }

    /// `GetRegionsByURI` (`GridService.cs` 633–724).
    ///
    /// The `LIKE` query at 655 runs before the `localGrid` branch, so it runs
    /// for a host-bearing URI too; the local branch discards its rows and the
    /// remote one reads them as stored hyperlinks (691–713). A store refusal on
    /// either path is the pin's and reaches the handler's catch.
    pub async fn get_regions_by_uri(
        &self,
        scope: Uuid,
        uri: &mut RegionUri,
        max_number: i32,
    ) -> Result<Vec<GridRegion>, GridServiceError> {
        check_bound(
            GRID_SEARCH_MAX,
            i64::from(MAXIMUM_SEARCH_RESULTS),
            i64::from(max_number),
        )?;

        if !uri.is_valid() {
            return Ok(Vec::new());
        }

        let mut local_grid = true;
        if uri.has_host() {
            if !uri.resolve_dns(&*self.dns).await {
                return Ok(Vec::new());
            }
            local_grid = self.is_local_host(&uri.host_url());
            uri.set_is_local_grid(local_grid);
            // 647: the setter cleared the host, so `IsValid` now turns on the
            // region name alone and a bare `http://host:port/` that turned out
            // to be this grid's answers the empty list rather than the default
            // region at 660.
            if !uri.is_valid() {
                return Ok(Vec::new());
            }
        }

        let mut count: i32 = 0;

        // 651–653: `RegionHostPortSpaceName` is the pattern's text and
        // `Util.EscapeForLike` escapes it for the `LIKE`.
        let mapname = uri.region_host_port_space_name();
        let pattern = format!("%{}%", escape_for_like(&mapname));
        let rows = self.store.get_by_name(&pattern, scope).await?;

        let mut regions: Vec<GridRegion> = Vec::new();

        if local_grid {
            if !uri.has_region_name() {
                // 660–665: the first default region, and this branch does test
                // the count where 559 and 615 do not.
                let defaults = self.get_default_regions(scope).await?;
                if let Some(first) = defaults.first() {
                    regions.push(first.clone());
                }
                return Ok(regions);
            }

            // 672–682: the stored rows, matched on the whole name.
            let name = uri.region_name.to_lowercase();
            if let Some(rows) = &rows {
                for row in rows {
                    // `name.Equals(rdata.RegionName, InvariantCultureIgnoreCase)`.
                    // Folding both sides to lowercase agrees with it on ASCII
                    // and not outside it, as `get_specific` does (D163).
                    let matched = row.region_name().to_lowercase() == name;
                    add_matched(&mut regions, &mut count, max_number, matched, row)?;
                }
            }
            return Ok(regions);
        }

        // 688–689: the map search is the maintainer's ruling for Q29d and
        // turns on with the linker.
        if !self.settings.allow_hypergrid_map_search {
            return Ok(regions);
        }

        // 691–713: the rows a host-bearing URI's own map name found. A row
        // whose name holds no `://` is a local region and is skipped at 698,
        // and the list answers whatever was gathered when none matched, so the
        // linker is asked at 715 and its row joins the list at the end. A row
        // that holds `://` and says something else is not skipped: it takes the
        // `else if` at 708, which counts it and adds it while the count is
        // below `maxNumber`.
        if let Some(rows) = &rows {
            let mut have_match = false;
            for row in rows {
                let matched = match linked_suffix(&row.region_name()) {
                    None => continue,
                    Some(suffix) => suffix.to_lowercase() == mapname.to_lowercase(),
                };
                if matched {
                    have_match = true;
                }
                add_matched(&mut regions, &mut count, max_number, matched, row)?;
            }
            if have_match {
                return Ok(regions);
            }
        }

        if let Some(linker) = &self.linker
            && let Some(region) = linker.link_region(scope, uri).await?
        {
            if count == max_number {
                remove_at(&mut regions, count - 1)?;
            }
            regions.push(region);
        }

        Ok(regions)
    }

    /// `GetRegionRange` (`GridService.cs` 726–739): each coordinate snapped
    /// down to the region grid, the box handed to the store, and every row it
    /// answers converted. The snap is C#'s `int` division, which truncates
    /// toward zero, and Rust's `/` truncates the same way; `(v / 256) * 256`
    /// cannot overflow at either end of `i32` (`i32::MIN / 256 * 256` is
    /// `i32::MIN`).
    ///
    /// The snapped box is bounded before the store is asked: a box spanning
    /// more than [`MAXIMUM_RANGE_AREA`] 256 m cells refuses here and reports
    /// `grid.range-area` (docs/LIMITS.md). An inverted extent is an empty box
    /// and clamped at zero before the product, so a box inverted on both axes
    /// — whose two negative extents would otherwise multiply past the bound —
    /// passes and answers the store's empty list, as the pin's no-check does.
    /// The pin reads any four `Int32` coordinates; the store answers at most
    /// `regions.results` rows from any box, so on a grid under that ceiling the
    /// bound changes no answer an in-bound box could give, and it refuses the
    /// world-sized boxes no map or grid client asks for. The area is computed
    /// in `i64`: the two extents
    /// alone reach 2^32 at the ends of `i32`, and their product would leave
    /// `i64` at a full world box.
    pub async fn get_region_range(
        &self,
        scope: Uuid,
        xmin: i32,
        xmax: i32,
        ymin: i32,
        ymax: i32,
    ) -> Result<Vec<GridRegion>, GridServiceError> {
        let xmin_snap = (xmin / REGION_SIZE) * REGION_SIZE;
        let xmax_snap = (xmax / REGION_SIZE) * REGION_SIZE;
        let ymin_snap = (ymin / REGION_SIZE) * REGION_SIZE;
        let ymax_snap = (ymax / REGION_SIZE) * REGION_SIZE;

        // An inverted extent is an empty box, not a large one: each count is
        // clamped at zero before the product, so a box inverted on both axes
        // — two negative extents whose product would be a large positive —
        // passes as the pin's no-check does and answers the store's empty
        // list, the way docs/LIMITS.md's row says every inverted area does.
        let cells_x =
            ((i64::from(xmax_snap) - i64::from(xmin_snap)) / i64::from(REGION_SIZE) + 1).max(0);
        let cells_y =
            ((i64::from(ymax_snap) - i64::from(ymin_snap)) / i64::from(REGION_SIZE) + 1).max(0);
        let area = cells_x.saturating_mul(cells_y);
        check_bound(GRID_RANGE_AREA, MAXIMUM_RANGE_AREA, area)?;

        let rows = self
            .store
            .get_range(xmin_snap, ymin_snap, xmax_snap, ymax_snap, scope)
            .await?;
        let mut regions = Vec::new();
        for row in &rows {
            regions.push(GridRegion::from_row(row)?);
        }
        Ok(regions)
    }

    /// `GetDefaultRegions` (`GridService.cs` 776–790): the `DefaultRegion`
    /// rows that also carry `RegionOnline`, in the store's order. The `flags`
    /// cell is read through `row_flags`, as the pin's `Convert.ToInt32` does.
    ///
    /// The six name lookups reach this only through a host that is this grid's,
    /// which needs a linker to say so: each of their three `!HasRegionName`
    /// branches (559, 615 and 662) needs a URI valid without a region name, so
    /// a host, and a host is local only when the linker answers that it is this
    /// grid's. P1.14 attaches the linker, so all three now reach this and
    /// `the_local_grid_answer_is_written_back_and_the_three_read_it_back`
    /// witnesses them over a store whose flag list answers. What the Null
    /// provider cannot do is answer one: it reads a flag list from the
    /// process-wide `Instance`, which no test in this binary may install.
    pub async fn get_default_regions(
        &self,
        scope: Uuid,
    ) -> Result<Vec<GridRegion>, GridServiceError> {
        let mut regions = Vec::new();
        for row in self.store.get_default_regions(scope).await? {
            if row_flags(&row, "flags")? & RegionFlag::RegionOnline.as_bits() != 0 {
                regions.push(GridRegion::from_row(&row)?);
            }
        }
        Ok(regions)
    }

    /// `GetDefaultHypergridRegions` (`GridService.cs` 792–817): the
    /// `DefaultHgRegion` rows that also carry `RegionOnline`, with the simple
    /// default regions appended behind them (808). The two lists are each
    /// bounded by the store's `regions.results`, so the appended answer reaches
    /// twice that; docs/LIMITS.md and docs/found/Q29e.md record where the
    /// bound on this list sits.
    pub async fn get_default_hypergrid_regions(
        &self,
        scope: Uuid,
    ) -> Result<Vec<GridRegion>, GridServiceError> {
        let mut regions = Vec::new();
        for row in self.store.get_default_hypergrid_regions(scope).await? {
            if row_flags(&row, "flags")? & RegionFlag::RegionOnline.as_bits() != 0 {
                regions.push(GridRegion::from_row(&row)?);
            }
        }
        regions.extend(self.get_default_regions(scope).await?);
        Ok(regions)
    }

    /// `GetFallbackRegions` (`GridService.cs` 819–843): the `FallbackRegion`
    /// rows sorted by their distance from `(x, y)` — `RegionDataDistanceCompare`
    /// over the store's list, ahead of the filter — then the rows that carry
    /// neither `Hyperlink` nor a missing `RegionOnline`.
    ///
    /// The pin sorts with .NET's unstable `List.Sort`, so the order of two rows
    /// at the same distance is undefined there; the recording avoids ties and
    /// this sorts with Rust's stable `sort_by`, which answers every distinct
    /// distance in the one order the comparator defines.
    pub async fn get_fallback_regions(
        &self,
        scope: Uuid,
        x: i32,
        y: i32,
    ) -> Result<Vec<GridRegion>, GridServiceError> {
        let mut rows = self.store.get_fallback_regions(scope).await?;
        if rows.len() > 1 {
            let compare = distance_compare(x, y);
            rows.sort_by(|a, b| compare(a, b));
        }
        let mut regions = Vec::new();
        for row in &rows {
            let flags = row_flags(row, "flags")?;
            if flags & RegionFlag::Hyperlink.as_bits() != 0 {
                continue;
            }
            if flags & RegionFlag::RegionOnline.as_bits() != 0 {
                regions.push(GridRegion::from_row(row)?);
            }
        }
        Ok(regions)
    }

    /// `GetOnlineRegions` (`GridService.cs` 845–870): the `RegionOnline` rows
    /// sorted by their distance from `(x, y)`, the `Hyperlink` rows skipped,
    /// and the list cut at `max_count` — the pin's `ret.Count >= maxCount`
    /// break, which an `Int32` count at or below zero trips after the first
    /// row, as the comparison here does. The handler only calls this with a
    /// positive `MC` (`GridServerPostHandler.cs` 589–590); the comparison keeps
    /// the service's own answer the pin's for every other caller.
    pub async fn get_online_regions(
        &self,
        scope: Uuid,
        x: i32,
        y: i32,
        max_count: i32,
    ) -> Result<Vec<GridRegion>, GridServiceError> {
        let mut rows = self.store.get_online_regions(scope).await?;
        if rows.len() > 1 {
            let compare = distance_compare(x, y);
            rows.sort_by(|a, b| compare(a, b));
        }
        let mut regions = Vec::new();
        for row in &rows {
            let flags = row_flags(row, "flags")?;
            if flags & RegionFlag::Hyperlink.as_bits() != 0 {
                continue;
            }
            regions.push(GridRegion::from_row(row)?);
            if regions.len() as i32 >= max_count {
                break;
            }
        }
        Ok(regions)
    }

    /// `GetHyperlinks` (`GridService.cs` 872–886): the `Hyperlink` rows that
    /// also carry `RegionOnline`, in the store's order.
    pub async fn get_hyperlinks(&self, scope: Uuid) -> Result<Vec<GridRegion>, GridServiceError> {
        let mut regions = Vec::new();
        for row in self.store.get_hyperlinks(scope).await? {
            if row_flags(&row, "flags")? & RegionFlag::RegionOnline.as_bits() != 0 {
                regions.push(GridRegion::from_row(&row)?);
            }
        }
        Ok(regions)
    }

    /// `GetRegionFlags` (`GridService.cs` 888–900): the row's `flags` cell as
    /// the pin's `Convert.ToInt32` reads it, or -1 when the row is absent. A
    /// missing or unconvertible cell is the pin's exception and reaches the
    /// handler's catch as the bare failure, through `row_flags`.
    pub async fn get_region_flags(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Result<i32, GridServiceError> {
        match self.store.get_by_id(region_id, scope).await? {
            Some(row) => row_flags(&row, "flags"),
            None => Ok(-1),
        }
    }

    /// `defregs[0]` at `GridService.cs` 559 and 615, where the list comes from
    /// `GetDefaultRegions` and is therefore never null: an empty list is the
    /// pin's `ArgumentOutOfRangeException`.
    async fn first_default(&self, scope: Uuid) -> Result<Option<GridRegion>, GridServiceError> {
        let defaults = self.get_default_regions(scope).await?;
        defaults
            .into_iter()
            .next()
            .map(Some)
            .ok_or(GridServiceError::NoDefaultRegion)
    }
}

/// The `NAME` the three `*_by_name` lookups take: the bound behind
/// `grid.name-bytes` charged first, then the pin's parser.
///
/// C# reads any length the request body carries and the body is already
/// bounded by `http.query-bytes`; this is the field bound the row asks for,
/// and it is charged before the parse so a refusal costs no allocation.
fn parse_name(name: &str) -> Result<RegionUri, GridServiceError> {
    let observed = i64::try_from(name.len()).unwrap_or(i64::MAX);
    check_bound(GRID_NAME_BYTES, MAXIMUM_NAME_BYTES as i64, observed)?;
    Ok(RegionUri::parse(name)?)
}

/// `List<T>.RemoveAt(index)` (`GridService.cs` 678): a negative index and one
/// past the end are both the pin's `ArgumentOutOfRangeException`, which
/// `ProcessRequest`'s catch answers as the bare failure. `count == maxNumber`
/// with `maxNumber` at 0 asks for index -1.
fn remove_at(regions: &mut Vec<GridRegion>, index: i32) -> Result<(), GridServiceError> {
    let position = usize::try_from(index).ok().filter(|at| *at < regions.len());
    match position {
        Some(at) => {
            regions.remove(at);
            Ok(())
        }
        None => Err(GridServiceError::RemoveAt {
            index,
            len: regions.len(),
        }),
    }
}

/// `GridService.cs` 578–580 and 700–701: a stored row's text after the first
/// `://` is the map name it was linked from, and a row whose name holds no
/// `://` is a local region that never answers a map search. `://` is three
/// ASCII bytes, so `index + 3` is a character boundary.
///
/// The comparison is `mapname.Equals(rname, InvariantCultureIgnoreCase)`.
/// Folding both sides to lowercase agrees with it on ASCII and not outside it,
/// which is what the local-match branch at 674 already does (D163).
fn linked_row_matches(row: &RegionData, mapname: &str) -> bool {
    linked_suffix(&row.region_name())
        .is_some_and(|suffix| suffix.to_lowercase() == mapname.to_lowercase())
}

/// The row's text after the first `://`, and `None` where the name holds no
/// `://` and the row is a local region (575–577, 697–699).
///
/// The two callers read that `None` differently, which is why the question is
/// asked here and the answer is not: `GetRegionByURI` skips the row outright
/// (576–577), while `GetRegionsByURI` skips it too (698–699) but then counts
/// and may add a row that holds the scheme and says something else (708–709).
fn linked_suffix(name: &str) -> Option<&str> {
    let index = name.find("://")?;
    Some(&name[index + 3..])
}

/// The bookkeeping both `GetRegionsByURI` loops do with the list they are
/// building (672–682 for a local match, 700–712 for a hyperlink match): a
/// match is inserted at the front and the last row dropped when the list
/// already holds `maxNumber` of them; a miss is added only while `count` is
/// below `maxNumber`. `count++` is a post-increment and sits in the `else if`,
/// so it runs on every miss whether or not that test holds, and not at all on
/// a match.
///
/// The row is converted here rather than by the caller because the pin calls
/// `RegionData2RegionInfo` inside each branch: a row that is never added must
/// not be converted, and that constructor's failure shapes reach the handler's
/// catch.
fn add_matched(
    regions: &mut Vec<GridRegion>,
    count: &mut i32,
    max_number: i32,
    matched: bool,
    row: &RegionData,
) -> Result<(), GridServiceError> {
    if matched {
        regions.insert(0, GridRegion::from_row(row)?);
        if *count == max_number {
            remove_at(regions, *count - 1)?;
        }
    } else {
        let taken = *count < max_number;
        // At most `regions.results` rows arrive from the store, so `count`
        // cannot reach the overflow the overflow-checks leg looks for.
        *count += 1;
        if taken {
            regions.push(GridRegion::from_row(row)?);
        }
    }
    Ok(())
}

/// `Convert.ToInt32(row.Data["flags"])` at the pin's read sites: a missing
/// cell is the pin's `KeyNotFoundException` and one that does not convert is
/// its `FormatException` or `OverflowException`, all of which reach the
/// handler's catch as the bare failure. D161's folding applies to the store's
/// five flag lists, not to these reads. The conversion runs through
/// `crate::dotnet::convert_i32`, the probed `Convert.ToInt32`, and not Rust's
/// `trim().parse()`: `str::trim` strips the Unicode whitespace the parser
/// refuses and keeps the trailing NUL it accepts, so a migrated row's cell
/// would read where the pin throws and throw where the pin answers.
pub(crate) fn row_flags(row: &RegionData, field: &'static str) -> Result<i32, GridServiceError> {
    match row.data().get(field) {
        None => Err(GridServiceError::MissingCell { field }),
        Some(None) => Ok(0),
        Some(Some(text)) => match convert_i32(text) {
            Ok(value) => Ok(value),
            Err(_) => Err(GridServiceError::Flags { field }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regions::{NullRegionData, RegionFuture, RegionStore};
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    fn data(pairs: &[(&str, Option<&str>)]) -> BTreeMap<String, Option<String>> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.map(str::to_owned)))
            .collect()
    }

    fn row(
        id: u8,
        x: i32,
        y: i32,
        size: i32,
        flags: &str,
        cells: &[(&str, Option<&str>)],
    ) -> RegionData {
        let mut data = data(cells);
        data.insert("flags".to_owned(), Some(flags.to_owned()));
        RegionData::new(
            Uuid::from_u128(u128::from(id)),
            Uuid::nil(),
            format!("Region {id}"),
            x,
            y,
            size,
            size,
            data,
        )
    }

    fn svc(settings: GridSettings) -> GridService<NullRegionData, SystemClock> {
        GridService::new(
            Arc::new(NullRegionData::local()),
            Arc::new(SystemClock),
            settings,
            Vec::new(),
        )
    }

    fn registering(id: u8, x: i32, y: i32) -> GridRegion {
        GridRegion::from_cells(&data(&[
            ("uuid", Some(&Uuid::from_u128(u128::from(id)).to_string())),
            ("locX", Some(&x.to_string())),
            ("locY", Some(&y.to_string())),
            ("sizeX", Some("256")),
            ("sizeY", Some("256")),
            ("regionName", Some(&format!("Region {id}"))),
            ("serverIP", Some("10.0.0.1")),
            ("serverPort", Some("8002")),
            ("serverHttpPort", Some("9000")),
        ]))
        .unwrap()
    }

    #[tokio::test]
    async fn the_zero_uuid_and_the_position_bound_refuse_first() {
        let service = svc(GridSettings::default());
        let mut region = registering(1, 1024, 4352 + 256);
        region.region_id = Uuid::nil();
        assert_eq!(
            service.register_region(Uuid::nil(), &region).await.unwrap(),
            RegisterOutcome::Refused("Invalid RegionID - cannot be zero UUID".to_owned())
        );

        // The bound is `<=`: 4096 refuses and 4352 passes. The message carries
        // 4096/256.
        region.region_id = Uuid::from_u128(2);
        region.region_loc_y = 4096;
        assert_eq!(
            service.register_region(Uuid::nil(), &region).await.unwrap(),
            RegisterOutcome::Refused(
                "Region location reserved for HG links coord Y must be higher than 16".to_owned()
            )
        );
        region.region_loc_y = 4352;
        assert_eq!(
            service.register_region(Uuid::nil(), &region).await.unwrap(),
            RegisterOutcome::Success
        );
    }

    #[tokio::test]
    async fn the_overlap_box_refuses_a_different_id_and_allows_the_same() {
        let service = svc(GridSettings::default());
        // A region at 4352,4352 256x256.
        service
            .register_region(Uuid::nil(), &registering(1, 4352, 4352))
            .await
            .unwrap();
        // A different id whose box overlaps refuses.
        assert_eq!(
            service
                .register_region(Uuid::nil(), &registering(2, 4352 + 128, 4352))
                .await
                .unwrap(),
            RegisterOutcome::Refused("Region overlaps another region".to_owned())
        );
        // The same id re-registering at its own place succeeds.
        assert_eq!(
            service
                .register_region(Uuid::nil(), &registering(1, 4352, 4352))
                .await
                .unwrap(),
            RegisterOutcome::Success
        );
        // Adjacent, not overlapping: the box ends at locX+sizeX-1.
        assert_eq!(
            service
                .register_region(Uuid::nil(), &registering(3, 4352 + 256, 4352))
                .await
                .unwrap(),
            RegisterOutcome::Success
        );
    }

    #[tokio::test]
    async fn the_reservation_rules_answer_as_the_pin_does() {
        let service = svc(GridSettings::default());
        // A reserved row with the null key refuses even its own id's take:
        // a different id would have answered the overlap refusal first
        // (GridService.cs 264–270).
        service
            .store()
            .store(Arc::new(row(
                4,
                4352,
                4608,
                256,
                &(128 | 4).to_string(),
                &[("PrincipalID", Some("00000000-0000-0000-0000-000000000000"))],
            )))
            .await
            .unwrap();
        assert_eq!(
            service
                .register_region(Uuid::nil(), &registering(4, 4352, 4608))
                .await
                .unwrap(),
            RegisterOutcome::Refused("Region location is reserved".to_owned())
        );
        // A reserved row with a real key, and a plain authenticate row, both
        // reach the no-authentication-service branch.
        service
            .store()
            .store(Arc::new(row(
                6,
                4352,
                4864,
                256,
                &128.to_string(),
                &[("PrincipalID", Some("6ba7b810-9dad-11d1-80b4-00c04fd430c8"))],
            )))
            .await
            .unwrap();
        assert_eq!(
            service
                .register_region(Uuid::nil(), &registering(6, 4352, 4864))
                .await
                .unwrap(),
            RegisterOutcome::Refused("No authentication possible".to_owned())
        );
        service
            .store()
            .store(Arc::new(row(8, 4352, 5120, 256, &256.to_string(), &[])))
            .await
            .unwrap();
        assert_eq!(
            service
                .register_region(Uuid::nil(), &registering(8, 4352, 5120))
                .await
                .unwrap(),
            RegisterOutcome::Refused("No authentication possible".to_owned())
        );
        // A hand-built row whose flags cell is missing or not an integer
        // errors, as the pin's exception does.
        service
            .store()
            .store(Arc::new(RegionData::new(
                Uuid::from_u128(10),
                Uuid::nil(),
                "No Flags".into(),
                4352,
                5376,
                256,
                256,
                data(&[]),
            )))
            .await
            .unwrap();
        assert!(matches!(
            service
                .register_region(Uuid::nil(), &registering(10, 4352, 5376))
                .await,
            Err(GridServiceError::MissingCell { field: "flags" })
        ));
    }

    #[test]
    fn the_flags_cell_carries_the_probed_conversion_edges() {
        // Convert.ToInt32's probed edges (dotnet.rs): only the U+0009-U+000D
        // and U+0020 whitespace, a trailing NUL after the digits converts, and
        // no thousands separator - where Rust's trim().parse() strips the
        // Unicode whitespace the parser refuses and keeps the NUL it accepts,
        // answering the opposite in both directions.
        let cell = |text: &str| {
            RegionData::new(
                Uuid::from_u128(31),
                Uuid::nil(),
                "Flags Edge".into(),
                4352,
                5376,
                256,
                256,
                data(&[("flags", Some(text))]),
            )
        };
        for accepted in ["4", " 4 ", "+4", "0004", "4\0"] {
            assert!(
                matches!(row_flags(&cell(accepted), "flags"), Ok(4)),
                "{accepted:?}"
            );
        }
        for refused in ["\u{a0}4", "4\0 ", "3000000000", "1,024", "4x", ""] {
            assert!(
                matches!(
                    row_flags(&cell(refused), "flags"),
                    Err(GridServiceError::Flags { field: "flags" })
                ),
                "{refused:?}"
            );
        }
    }

    #[tokio::test]
    async fn the_duplicate_name_search_refuses_another_id() {
        let service = svc(GridSettings::default());
        service
            .register_region(Uuid::nil(), &registering(12, 4352, 5632))
            .await
            .unwrap();
        let mut same_name = registering(13, 4352, 5888);
        same_name.region_name = Some("Region 12".to_owned());
        assert_eq!(
            service
                .register_region(Uuid::nil(), &same_name)
                .await
                .unwrap(),
            RegisterOutcome::Refused("Duplicate region name".to_owned())
        );
        // The same id under the same name is its own row, not a duplicate.
        let mut own_name = registering(12, 4352, 6144);
        own_name.region_name = Some("Region 12".to_owned());
        assert_eq!(
            service
                .register_region(Uuid::nil(), &own_name)
                .await
                .unwrap(),
            RegisterOutcome::Success
        );
        // With the flag on, the duplicate answers success.
        let service = svc(GridSettings {
            allow_duplicate_names: true,
            ..GridSettings::default()
        });
        service
            .register_region(Uuid::nil(), &registering(14, 4352, 6400))
            .await
            .unwrap();
        let mut duplicate = registering(15, 4352, 6656);
        duplicate.region_name = Some("Region 14".to_owned());
        assert_eq!(
            service
                .register_region(Uuid::nil(), &duplicate)
                .await
                .unwrap(),
            RegisterOutcome::Success
        );
    }

    #[tokio::test]
    async fn the_move_rules_refuse_and_the_clean_move_replaces() {
        let service = svc(GridSettings::default());
        service
            .store()
            .store(Arc::new(row(16, 4352, 6912, 256, &64.to_string(), &[])))
            .await
            .unwrap();
        assert_eq!(
            service
                .register_region(Uuid::nil(), &registering(16, 4608, 6912))
                .await
                .unwrap(),
            RegisterOutcome::Refused("Can't move this region".to_owned())
        );
        service
            .store()
            .store(Arc::new(row(17, 4352, 7168, 256, &32.to_string(), &[])))
            .await
            .unwrap();
        assert_eq!(
            service
                .register_region(Uuid::nil(), &registering(17, 4608, 7168))
                .await
                .unwrap(),
            RegisterOutcome::Refused("Region locked out".to_owned())
        );
        // A clean move deletes the old row: the position lookup at the old
        // place answers nothing afterwards.
        service
            .register_region(Uuid::nil(), &registering(18, 4352, 7424))
            .await
            .unwrap();
        assert!(
            service
                .get_region_by_position(Uuid::nil(), 4352, 7424)
                .await
                .unwrap()
                .is_some()
        );
        service
            .register_region(Uuid::nil(), &registering(18, 4608, 7424))
            .await
            .unwrap();
        assert!(
            service
                .get_region_by_position(Uuid::nil(), 4352, 7424)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            service
                .get_region_by_position(Uuid::nil(), 4608, 7424)
                .await
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    async fn the_stored_row_carries_the_online_flag_and_the_clock() {
        let service = svc(GridSettings::default());
        service
            .register_region(Uuid::nil(), &registering(19, 4352, 7680))
            .await
            .unwrap();
        let stored = service
            .store()
            .get_by_id(Uuid::from_u128(19), Uuid::nil())
            .await
            .unwrap()
            .unwrap();
        {
            let fields = stored.fields();
            assert_eq!(
                fields.data.get("flags").and_then(|c| c.as_deref()),
                Some("4")
            );
            assert!(fields.data.contains_key("last_seen"));
            assert_eq!(
                fields.data.get("regionHandle").and_then(|c| c.as_deref()),
                // The pin's own packing, spelled out rather than read
                // through the code under test: `Util.UIntsToLong`
                // (`Util.cs` 398-401) is `((ulong)X << 32) | (ulong)Y`.
                Some(
                    ((4352u32 as u64) << 32 | 7680u32 as u64)
                        .to_string()
                        .as_str()
                )
            );
        }
        // The configured flags apply: a default plus a by-name line.
        let service = svc(GridSettings {
            default_region_flags: "DefaultRegion".to_owned(),
            region_flags: vec![("Region_Region_20".to_owned(), "FallbackRegion".to_owned())],
            ..GridSettings::default()
        });
        let mut region = registering(20, 4352, 7936);
        region.region_name = Some("Region 20".to_owned());
        service.register_region(Uuid::nil(), &region).await.unwrap();
        let stored = service
            .store()
            .get_by_id(Uuid::from_u128(20), Uuid::nil())
            .await
            .unwrap()
            .unwrap();
        // 1 | 2 | 4 = 7, and the by-id line applies when the by-name one is
        // absent... it is present here, so the id line does not run.
        assert_eq!(
            stored.fields().data.get("flags").and_then(|c| c.as_deref()),
            Some("7")
        );
    }

    #[tokio::test]
    async fn the_by_id_line_composes_when_the_by_name_one_is_absent() {
        // The pin's else branch (`GridService.cs` 375–376): with no
        // `Region_<name>` line the composition reads `Region_<id>` instead.
        // "Region 30" trims and underscores to a by-name key that no line
        // carries, so the by-id line is the only spec that applies and the
        // value is the same 1 | 2 | 4 = 7 the by-name test composes.
        let service = svc(GridSettings {
            default_region_flags: "DefaultRegion".to_owned(),
            region_flags: vec![(
                format!("Region_{}", Uuid::from_u128(30)),
                "FallbackRegion".to_owned(),
            )],
            ..GridSettings::default()
        });
        let mut region = registering(30, 4352, 8448);
        region.region_name = Some("Region 30".to_owned());
        service.register_region(Uuid::nil(), &region).await.unwrap();
        let stored = service
            .store()
            .get_by_id(Uuid::from_u128(30), Uuid::nil())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored.fields().data.get("flags").and_then(|c| c.as_deref()),
            Some("7")
        );
    }

    #[tokio::test]
    async fn an_empty_by_name_line_falls_through_to_the_by_id_one() {
        // The pin's guard is `IsNullOrEmpty` (`GridService.cs` 373–376): a
        // by-name line that is present but empty reads as absent, so the
        // by-id line still applies and composes the same 7.
        let service = svc(GridSettings {
            default_region_flags: "DefaultRegion".to_owned(),
            region_flags: vec![
                ("Region_Region_32".to_owned(), String::new()),
                (
                    format!("Region_{}", Uuid::from_u128(32)),
                    "FallbackRegion".to_owned(),
                ),
            ],
            ..GridSettings::default()
        });
        let mut region = registering(32, 4352, 8704);
        region.region_name = Some("Region 32".to_owned());
        service.register_region(Uuid::nil(), &region).await.unwrap();
        let stored = service
            .store()
            .get_by_id(Uuid::from_u128(32), Uuid::nil())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored.fields().data.get("flags").and_then(|c| c.as_deref()),
            Some("7")
        );
    }

    #[tokio::test]
    async fn the_deregister_keeps_a_persistent_row_and_deletes_the_rest() {
        let service = svc(GridSettings::default());
        service
            .register_region(Uuid::nil(), &registering(21, 4352, 8192))
            .await
            .unwrap();
        assert!(
            service
                .deregister_region(Uuid::from_u128(21))
                .await
                .unwrap()
        );
        assert!(
            service
                .get_region_by_uuid(Uuid::nil(), Uuid::from_u128(21))
                .await
                .unwrap()
                .is_none()
        );
        // An unknown id answers false.
        assert!(
            !service
                .deregister_region(Uuid::from_u128(22))
                .await
                .unwrap()
        );

        // A persistent row stays, offline.
        service
            .store()
            .store(Arc::new(row(
                23,
                4352,
                8448,
                256,
                &(16 | 4).to_string(),
                &[],
            )))
            .await
            .unwrap();
        assert!(
            service
                .deregister_region(Uuid::from_u128(23))
                .await
                .unwrap()
        );
        let kept = service
            .get_region_by_uuid(Uuid::nil(), Uuid::from_u128(23))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(kept.region_flags, Some(16));

        // With DeleteOnUnregister off, every row stays.
        let service = svc(GridSettings {
            delete_on_unregister: false,
            ..GridSettings::default()
        });
        service
            .register_region(Uuid::nil(), &registering(24, 4352, 8704))
            .await
            .unwrap();
        assert!(
            service
                .deregister_region(Uuid::from_u128(24))
                .await
                .unwrap()
        );
        let kept = service
            .get_region_by_uuid(Uuid::nil(), Uuid::from_u128(24))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(kept.region_flags, Some(0));
    }

    #[tokio::test]
    async fn the_neighbours_skip_the_region_and_the_hyperlinks() {
        let service = svc(GridSettings::default());
        // The centre at 4352,4352 with neighbours east, west and a hyperlink
        // to the south.
        service
            .register_region(Uuid::nil(), &registering(25, 4352, 4352))
            .await
            .unwrap();
        service
            .register_region(Uuid::nil(), &registering(26, 4352 + 256, 4352))
            .await
            .unwrap();
        service
            .register_region(Uuid::nil(), &registering(27, 4352 - 256, 4352))
            .await
            .unwrap();
        service
            .store()
            .store(Arc::new(row(
                28,
                4352,
                4352 + 256,
                256,
                &512.to_string(),
                &[],
            )))
            .await
            .unwrap();
        // Far away, outside the one-unit ring.
        service
            .register_region(Uuid::nil(), &registering(29, 4352 + 512, 4352))
            .await
            .unwrap();

        let neighbours = service
            .get_neighbours(Uuid::nil(), Uuid::from_u128(25))
            .await
            .unwrap();
        let ids: Vec<u128> = neighbours.iter().map(|r| r.region_id.as_u128()).collect();
        assert_eq!(ids, vec![26u128, 27u128]);

        // An unknown region answers the empty list.
        assert!(
            service
                .get_neighbours(Uuid::nil(), Uuid::from_u128(30))
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn the_position_lookup_snaps_and_the_handle_halves() {
        let service = svc(GridSettings::default());
        service
            .register_region(Uuid::nil(), &registering(31, 4352, 4352))
            .await
            .unwrap();
        // Any point inside the region snaps to its base.
        for (x, y) in [(4352, 4352), (4400, 4500), (4607, 4607)] {
            let found = service
                .get_region_by_position(Uuid::nil(), x, y)
                .await
                .unwrap();
            assert_eq!(
                found.map(|r| r.region_id),
                Some(Uuid::from_u128(31)),
                "at {x},{y}"
            );
        }
        assert!(
            service
                .get_region_by_position(Uuid::nil(), 4608, 4352)
                .await
                .unwrap()
                .is_none()
        );
        // The handle is the two positions packed.
        let handle = uints_to_long(4352, 4352);
        assert_eq!(
            service
                .get_region_by_handle(Uuid::nil(), handle)
                .await
                .unwrap()
                .map(|r| r.region_id),
            Some(Uuid::from_u128(31))
        );
        // A negative coordinate wraps through the uint cast: -1 is 0xffffffff,
        // its region cell 0x00ffffff, snapped back 0xffffff00 as an int is -256.
        let wrapped = service
            .get_region_by_position(Uuid::nil(), -1, -1)
            .await
            .unwrap();
        assert!(wrapped.is_none());
    }

    #[tokio::test]
    async fn the_viewer_local_address_clears_when_a_reregistration_omits_it() {
        let service = svc(GridSettings::default());
        let mut region = registering(32, 4352, 8960);
        region.viewer_local_address = Some("10.9.8.7".to_owned());
        service.register_region(Uuid::nil(), &region).await.unwrap();
        let stored = service
            .get_region_by_uuid(Uuid::nil(), Uuid::from_u128(32))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.viewer_local_address.as_deref(), Some("10.9.8.7"));

        // The same registration without the cell clears the stored one.
        let mut again = registering(32, 4352, 8960);
        again.viewer_local_address = None;
        service.register_region(Uuid::nil(), &again).await.unwrap();
        let stored = service
            .store()
            .get_by_id(Uuid::from_u128(32), Uuid::nil())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored
                .fields()
                .data
                .get("viewerLocalAddress")
                .and_then(|c| c.as_deref()),
            Some("")
        );
        // And the reply omits the emptied key.
        let read = service
            .get_region_by_uuid(Uuid::nil(), Uuid::from_u128(32))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(read.viewer_local_address, None);
    }

    /// A registered row under a name of its own. `registering` names every row
    /// `Region <id>`, and the name lookups read the name, so these carry one.
    async fn registered(
        service: &GridService<NullRegionData, SystemClock>,
        id: u8,
        name: &str,
        x: i32,
        y: i32,
    ) {
        let mut region = registering(id, x, y);
        region.region_name = Some(name.to_owned());
        assert_eq!(
            service.register_region(Uuid::nil(), &region).await.unwrap(),
            RegisterOutcome::Success,
            "{name} did not register"
        );
    }

    fn names(regions: &[GridRegion]) -> Vec<Option<String>> {
        regions
            .iter()
            .map(|region| region.region_name.clone())
            .collect()
    }

    /// `GetRegionByName` and `GetLocalRegionByURI` (`GridService.cs` 527–620).
    ///
    /// A host-bearing `NAME` answers null in both, which is what the pin answers
    /// for a host that is not this grid's with hypergrid map search off (566 and
    /// 601–604). This build has no `HypergridLinker`, so every host is not local
    /// and the `IsLocalGrid` question never arises; the maintainer's ruling for
    /// Q29d is the recorded decision.
    #[tokio::test]
    async fn the_name_lookups_answer_null_for_a_host_and_a_row_for_a_name() {
        let service = svc(GridSettings::default());
        registered(&service, 1, "Ferroan", 1024, 4352).await;

        let found = service
            .get_region_by_name(Uuid::nil(), "Ferroan")
            .await
            .unwrap();
        assert_eq!(
            found
                .as_ref()
                .and_then(|region| region.region_name.as_deref()),
            Some("Ferroan")
        );
        // The store compares case-insensitively (D163), as `GetSpecific` does.
        assert!(
            service
                .get_region_by_name(Uuid::nil(), "ferroan")
                .await
                .unwrap()
                .is_some(),
            "a lower-case name found nothing"
        );

        for name in [
            "http://probe.example.com/Ferroan",
            "https://probe.example.com/Ferroan",
            "probe.example.com/Ferroan",
            "http://127.0.0.1/Ferroan",
        ] {
            assert!(
                service
                    .get_region_by_name(Uuid::nil(), name)
                    .await
                    .unwrap()
                    .is_none(),
                "{name} answered a row: hypergrid map search stays off"
            );
            assert!(
                service
                    .get_local_region_by_name(Uuid::nil(), name)
                    .await
                    .unwrap()
                    .is_none(),
                "{name} answered a local row: this build has no hypergrid linker"
            );
        }

        // A form the parser refuses, an empty name and a name no row carries all
        // answer null, which is why the fixture records the parse beside the
        // reply: over the wire the three are one document.
        assert!(
            service
                .get_region_by_name(Uuid::nil(), ".Ferroan")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            service
                .get_region_by_name(Uuid::nil(), "")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            service
                .get_region_by_name(Uuid::nil(), "Nobody Here")
                .await
                .unwrap()
                .is_none()
        );
        // `GetLocalRegionByName` does not test `IsValid` first (588–592); the
        // callee does, so the refused form answers null there too.
        assert!(
            service
                .get_local_region_by_name(Uuid::nil(), ".Ferroan")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            service
                .get_local_region_by_name(Uuid::nil(), "Ferroan")
                .await
                .unwrap()
                .is_some()
        );
    }

    /// `GetRegionsByURI`'s count, its `RemoveAt(count - 1)` and its two bounds
    /// (`GridService.cs` 633–724).
    #[tokio::test]
    async fn the_region_search_counts_drops_and_bounds_max() {
        let service = svc(GridSettings::default());
        // `Probe Zero` is registered before the exact match on purpose. The Null
        // store answers a `LIKE` search in registration order, because
        // `Regions::insert` pushes a slot (`regions/mod.rs` 739–755), so with the
        // match first a plain `push` would answer the same list and the front
        // insertion at 676 would be unobservable.
        registered(&service, 4, "Probe Zero", 768, 4352).await;
        registered(&service, 1, "Probe", 1024, 4352).await;
        registered(&service, 2, "Probe Two", 1280, 4352).await;
        registered(&service, 3, "Probe Three", 1536, 4352).await;

        // The pattern is `%Probe%`, so all four rows answer the search and one of
        // them answers the exact comparison, which goes to the front ahead of the
        // miss the store answered first. A `MAX` past every row keeps all three
        // misses; they are then sorted, because their relative order is the
        // store's and not the pin's.
        let mut all = names(
            &service
                .get_regions_by_name(Uuid::nil(), "Probe", 5)
                .await
                .unwrap(),
        );
        assert_eq!(
            all.remove(0),
            Some("Probe".to_owned()),
            "the exact match is inserted at the front, ahead of a miss the store answered first"
        );
        all.sort();
        assert_eq!(
            all,
            vec![
                Some("Probe Three".to_owned()),
                Some("Probe Two".to_owned()),
                Some("Probe Zero".to_owned())
            ]
        );

        // One row and a `MAX` of 0: the match is inserted while `count` is
        // still 0, so `count == maxNumber` holds and the pin asks
        // `RemoveAt(-1)`. This is the only order in which that fires, so it
        // needs a store holding the match alone.
        let single = svc(GridSettings::default());
        registered(&single, 1, "Probe", 1024, 4352).await;
        match single.get_regions_by_name(Uuid::nil(), "Probe", 0).await {
            Err(GridServiceError::RemoveAt { index: -1, .. }) => {}
            other => {
                panic!("a match with MAX=0 must be the pin's RemoveAt(-1), answered {other:?}")
            }
        }

        // A negative `MAX` is under the bound rather than over it: `count` starts
        // at 0 and only grows, so neither comparison holds and the exact matches
        // alone answer.
        let negative = single
            .get_regions_by_name(Uuid::nil(), "Probe", -1)
            .await
            .unwrap();
        assert_eq!(names(&negative), vec![Some("Probe".to_owned())]);

        // `grid.search-max`: the figure is this method's own bound on the reply
        // it builds, so a larger `MAX` refuses whether or not the store could
        // have answered more rows for it.
        match single
            .get_regions_by_name(Uuid::nil(), "Probe", MAXIMUM_SEARCH_RESULTS + 1)
            .await
        {
            Err(GridServiceError::Limit { id, .. }) => assert_eq!(id, GRID_SEARCH_MAX),
            other => panic!("a MAX past the bound must refuse, answered {other:?}"),
        }
        assert_eq!(
            single
                .get_regions_by_name(Uuid::nil(), "Probe", MAXIMUM_SEARCH_RESULTS)
                .await
                .unwrap()
                .len(),
            1
        );

        // `grid.name-bytes`, charged before the parse. The bound is `<=`.
        match single
            .get_region_by_name(Uuid::nil(), &"a".repeat(MAXIMUM_NAME_BYTES + 1))
            .await
        {
            Err(GridServiceError::Limit { id, .. }) => assert_eq!(id, GRID_NAME_BYTES),
            other => panic!("a NAME past the bound must refuse, answered {other:?}"),
        }
        let under = single
            .get_region_by_name(Uuid::nil(), &"a".repeat(MAXIMUM_NAME_BYTES))
            .await;
        assert!(
            !matches!(under, Err(GridServiceError::Limit { .. })),
            "the byte under the bound refused: {under:?}"
        );

        // The two bounds do not nest: the escape doubles inside the field bound
        // too, so an in-bound NAME of `_` passes `grid.name-bytes` and then
        // fails the store's own pattern bound, 8,192 underscores doubling to
        // 16,384 plus the two percent wrappers.
        match single
            .get_regions_by_name(
                Uuid::nil(),
                &"_".repeat(MAXIMUM_NAME_BYTES),
                MAXIMUM_SEARCH_RESULTS,
            )
            .await
        {
            Err(GridServiceError::Store(RegionStoreError::Limit(limit))) => {
                assert_eq!(limit.id, ferroan_diag::REGIONS_ROW_BYTES);
                assert_eq!(limit.maximum, 16 * 1024);
                assert_eq!(limit.observed, MAXIMUM_NAME_BYTES * 2 + 2);
            }
            other => panic!(
                "the in-bound escaped NAME must refuse on the store's pattern bound: {other:?}"
            ),
        }
    }

    /// `GetDefaultRegions` (`GridService.cs` 776–790) hands a `"!static"`
    /// instance's flag lists to the process instance and to nothing at all when
    /// there is none, which the pin answers as a `NullReferenceException`
    /// (`NullRegionData.cs` 286–289, ported at `regions/mod.rs` 1027–1032). The
    /// `RegionOnline` filter itself is not reachable from the six name lookups:
    /// `IsValid` is `HasHost | HasRegionName`, so the `!HasRegionName` branch at
    /// 559, 615 and 662 needs a URI with a host, and a host is not local
    /// without a linker. What this test can reach is the store's own rule rather
    /// than this method's: `shared()` would install a process-wide map that
    /// another test in this binary may already hold. The filter is reached
    /// below, by a store that carries no global state.
    #[tokio::test]
    async fn the_default_regions_of_a_static_instance_refuse_as_the_pin_throws() {
        let service = svc(GridSettings {
            default_region_flags: "DefaultRegion".to_owned(),
            ..GridSettings::default()
        });
        match service.get_default_regions(Uuid::nil()).await {
            Err(GridServiceError::Store(RegionStoreError::NoNullInstance)) => {}
            other => {
                panic!("a static instance with no process instance must refuse, answered {other:?}")
            }
        }
    }

    /// A store that answers one fixed list of rows and nothing else, and
    /// records every box `get_range` was asked for.
    ///
    /// `GridService` is generic over the store (253), so this double carries no
    /// global state and no test in this binary can race it. The Null provider
    /// cannot stand in: `get_flagged` (`regions/mod.rs` 1029–1033) answers a flag
    /// list from the process-wide `Instance` unless the instance is a static
    /// one, and installing a static instance here would race whichever test
    /// already holds one.
    ///
    /// `get_flagged` filters the list by the requested bit, in the order the
    /// list was given; `get_by_id` searches the list by the row's id;
    /// `get_range` records the snapped box and answers empty. The methods
    /// beside those three are unreachable from these tests and answer the shape
    /// each provider answers when nothing matched, so a path that reached one
    /// would read as an empty result rather than as a panic.
    struct FlaggedStore(Vec<Arc<RegionData>>, Mutex<Vec<(i32, i32, i32, i32)>>);

    impl RegionStore for FlaggedStore {
        fn store(&self, _row: Arc<RegionData>) -> RegionFuture<'_, bool> {
            Box::pin(async { Ok(false) })
        }

        fn get_by_id(
            &self,
            region_id: Uuid,
            _scope: Uuid,
        ) -> RegionFuture<'_, Option<Arc<RegionData>>> {
            let found = self
                .0
                .iter()
                .find(|row| row.region_id() == region_id)
                .cloned();
            Box::pin(async move { Ok(found) })
        }

        fn get_by_name<'a>(
            &'a self,
            _pattern: &'a str,
            _scope: Uuid,
        ) -> RegionFuture<'a, Option<Vec<Arc<RegionData>>>> {
            Box::pin(async { Ok(None) })
        }

        fn get_specific<'a>(
            &'a self,
            _name: &'a str,
            _scope: Uuid,
        ) -> RegionFuture<'a, Option<Arc<RegionData>>> {
            Box::pin(async { Ok(None) })
        }

        fn get_at(
            &self,
            _pos_x: i32,
            _pos_y: i32,
            _scope: Uuid,
        ) -> RegionFuture<'_, Option<Arc<RegionData>>> {
            Box::pin(async { Ok(None) })
        }

        fn get_range(
            &self,
            start_x: i32,
            start_y: i32,
            end_x: i32,
            end_y: i32,
            _scope: Uuid,
        ) -> RegionFuture<'_, Vec<Arc<RegionData>>> {
            self.1
                .lock()
                .unwrap()
                .push((start_x, start_y, end_x, end_y));
            Box::pin(async { Ok(Vec::new()) })
        }

        fn delete(&self, _region_id: Uuid) -> RegionFuture<'_, bool> {
            Box::pin(async { Ok(false) })
        }

        /// The private `Get(int regionFlags, UUID ScopeID)`
        /// (`MySQLRegionData.cs` 403): the rows whose `flags` cell carries the
        /// requested bit, in the order the list was given.
        fn get_flagged(
            &self,
            flag: RegionFlag,
            _scope: Uuid,
        ) -> RegionFuture<'_, Vec<Arc<RegionData>>> {
            let bit = flag.as_bits();
            Box::pin(async move {
                Ok(self
                    .0
                    .iter()
                    .filter(|row| row_flags(row, "flags").is_ok_and(|value| value & bit != 0))
                    .cloned()
                    .collect())
            })
        }
    }

    fn flagged_service(rows: Vec<Arc<RegionData>>) -> GridService<FlaggedStore, SystemClock> {
        GridService::new(
            Arc::new(FlaggedStore(rows, Mutex::new(Vec::new()))),
            Arc::new(SystemClock),
            GridSettings::default(),
            Vec::new(),
        )
    }

    /// The same double with the store shared, so a test can read what the
    /// service asked it.
    fn recording_service(
        rows: Vec<Arc<RegionData>>,
    ) -> (GridService<FlaggedStore, SystemClock>, Arc<FlaggedStore>) {
        let store = Arc::new(FlaggedStore(rows, Mutex::new(Vec::new())));
        let service = GridService::new(
            store.clone(),
            Arc::new(SystemClock),
            GridSettings::default(),
            Vec::new(),
        );
        (service, store)
    }

    /// `DefaultRegion` is 1 and `RegionOnline` is 4, so `5` is a default row
    /// that is online, `1` one that is not and `4` an online row that is not a
    /// default. The four rows are in the order the store was given them.
    #[tokio::test]
    async fn the_default_regions_are_the_online_default_rows_in_the_stores_order() {
        let service = flagged_service(vec![
            Arc::new(row(1, 1024, 4352, 256, "1", &[])),
            Arc::new(row(2, 1024, 4352, 256, "5", &[])),
            Arc::new(row(3, 1024, 4352, 256, "4", &[])),
            Arc::new(row(4, 2048, 4352, 256, "5", &[])),
        ]);

        let regions = service
            .get_default_regions(Uuid::nil())
            .await
            .expect("the double answers a list");
        let names: Vec<Option<&str>> = regions
            .iter()
            .map(|region| region.region_name.as_deref())
            .collect();
        assert_eq!(
            names,
            vec![Some("Region 2"), Some("Region 4")],
            "the DefaultRegion rows that also carry RegionOnline, in the store's order"
        );

        let first = service
            .first_default(Uuid::nil())
            .await
            .expect("the double answers")
            .expect("two online defaults are in the list");
        assert_eq!(
            first.region_name.as_deref(),
            Some("Region 2"),
            "defregs[0] is the first online default, not the first row the store holds"
        );
    }

    /// An empty list is the pin's `defregs[0]` `ArgumentOutOfRangeException` and
    /// not a null, which is why 559 and 615 carry no `defregs != null` guard and
    /// why the refusal is an error rather than `Ok(None)`.
    #[tokio::test]
    async fn an_empty_default_list_is_the_refusal_and_not_a_null() {
        let service = flagged_service(vec![Arc::new(row(1, 1024, 4352, 256, "4", &[]))]);

        assert!(
            service
                .get_default_regions(Uuid::nil())
                .await
                .expect("the double answers a list")
                .is_empty(),
            "the one row is online but is not a DefaultRegion"
        );

        match service.first_default(Uuid::nil()).await {
            Err(GridServiceError::NoDefaultRegion) => {}
            other => panic!("an empty list is the pin's refusal, answered {other:?}"),
        }
    }

    /// `GetRegionRange`'s snap (`GridService.cs` 726–739): each coordinate
    /// divided by 256 and multiplied back — C#'s `int` division and Rust's `/`
    /// both truncate toward zero, so a negative corner snaps up to the zero
    /// side (`-257` to `-256`, never floor's `-512`) — and the snapped box is
    /// what the store is asked for. An inverted box goes through as it snapped:
    /// the pin has no check there, and this row's bound refuses area only.
    #[tokio::test]
    async fn the_range_box_snaps_toward_zero_and_an_inverted_one_goes_through() {
        let (service, store) = recording_service(Vec::new());

        // 255 truncates to cell 0, 511 to 256, 257 to 256 and 769 to 768.
        service
            .get_region_range(Uuid::nil(), 255, 511, 257, 769)
            .await
            .expect("an in-bound box answers");
        // Toward zero at the negative end: -257 to -256, -1 to 0, -769 to -768
        // and -511 to -256 — truncation, not the floor the containing cell's
        // start would be.
        service
            .get_region_range(Uuid::nil(), -257, -1, -769, -511)
            .await
            .expect("an in-bound box answers");
        // Exact multiples do not move, and the inverted box has a non-positive
        // area, which the bound lets through as the pin's no-check does.
        service
            .get_region_range(Uuid::nil(), 2048, 1024, 4608, 4352)
            .await
            .expect("an inverted box answers");
        // The world box refuses (the next test pins that), so it never reaches
        // the store.
        service
            .get_region_range(Uuid::nil(), i32::MIN, i32::MAX, i32::MIN, i32::MAX)
            .await
            .expect_err("the world box refuses");

        assert_eq!(
            *store.1.lock().unwrap(),
            vec![
                (0, 256, 256, 768),
                (-256, -768, 0, -256),
                (2048, 4608, 1024, 4352),
            ],
            "the snapped boxes, (xmin, ymin, xmax, ymax), the store was asked for"
        );
    }

    /// The `grid.range-area` bound at literal coordinates, so the constant it
    /// pins cannot move with the test: 1024 by 1024 cells — a box snapped to
    /// 0..261888 on both axes — is the last area that answers, one cell wider
    /// on x (262144) is 1,049,600 and refuses with the bound's own id, and the
    /// world box refuses without overflowing: the two extents alone reach 2^32
    /// and the area is computed in `i64`.
    #[tokio::test]
    async fn the_range_area_bound_refuses_one_cell_past_1048576() {
        let (service, store) = recording_service(Vec::new());

        service
            .get_region_range(Uuid::nil(), 0, 261888, 0, 261888)
            .await
            .expect("1024 by 1024 cells is the bound, and the bound is inclusive");

        match service
            .get_region_range(Uuid::nil(), 0, 262144, 0, 261888)
            .await
        {
            Err(GridServiceError::Limit {
                id,
                maximum,
                observed,
            }) => {
                assert_eq!(id, "grid.range-area");
                assert_eq!(maximum, 1_048_576);
                assert_eq!(observed, 1_049_600);
            }
            other => panic!("one cell past the bound must refuse, answered {other:?}"),
        }

        match service
            .get_region_range(Uuid::nil(), i32::MIN, i32::MAX, i32::MIN, i32::MAX)
            .await
        {
            Err(GridServiceError::Limit { id, .. }) => assert_eq!(id, "grid.range-area"),
            other => panic!("the world box must refuse, answered {other:?}"),
        }

        // The bound refuses before the store is asked: only the passing box
        // reached it.
        assert_eq!(
            *store.1.lock().unwrap(),
            vec![(0, 0, 261888, 261888)],
            "the refusals never reached the store"
        );
    }

    /// A box inverted on both axes is an empty box, not a large one: the two
    /// extents are each negative, and their product would be a large positive
    /// past the bound. The pin has no check — `GetRegionRange` (726–739) hands
    /// the snapped box straight to the store, which answers no row for it —
    /// so the bound clamps each count at zero and the box passes with the
    /// store's empty list. Without the clamp this refuses, where the pin and
    /// docs/LIMITS.md's row both answer the empty list.
    #[tokio::test]
    async fn a_box_inverted_on_both_axes_passes_the_area_bound() {
        let (service, store) = recording_service(Vec::new());

        let regions = service
            .get_region_range(Uuid::nil(), i32::MAX, i32::MIN, i32::MAX, i32::MIN)
            .await
            .expect("a box inverted on both axes is an empty box, not a large one");
        assert!(regions.is_empty(), "the store answers no row for it");

        // The clamp lets the box reach the store, inverted and all: the
        // snapped coordinates are what the pin would have handed it too.
        let snap_max = (i32::MAX / 256) * 256;
        assert_eq!(
            *store.1.lock().unwrap(),
            vec![(snap_max, snap_max, i32::MIN, i32::MIN)],
            "the passing box reached the store"
        );
    }

    /// `GetFallbackRegions` (`GridService.cs` 819–843): the distance sort runs
    /// over the store's list ahead of the filter, so the `Hyperlink` row
    /// nearest the origin is skipped where the offline row farther out is, and
    /// the answer is the online non-link rows in distance order. A tie keeps
    /// the store's order: the pin sorts with .NET's unstable `List.Sort` and
    /// its tie order is undefined, the recording avoids ties, and this sorts
    /// stably.
    #[tokio::test]
    async fn the_fallback_list_sorts_before_it_filters() {
        // FallbackRegion is 2, RegionOnline is 4 and Hyperlink is 512.
        let service = flagged_service(vec![
            Arc::new(row(1, 4096, 4096, 256, "6", &[])), // far, online
            Arc::new(row(2, 64, 64, 256, "2", &[])),     // near, offline
            Arc::new(row(3, 256, 256, 256, "6", &[])),   // near, online
            Arc::new(row(4, 32, 32, 256, "518", &[])),   // nearest, a link
        ]);

        let regions = service
            .get_fallback_regions(Uuid::nil(), 0, 0)
            .await
            .expect("the double answers a list");
        let names: Vec<Option<&str>> = regions
            .iter()
            .map(|region| region.region_name.as_deref())
            .collect();
        assert_eq!(
            names,
            vec![Some("Region 3"), Some("Region 1")],
            "distance order with the link and the offline row skipped"
        );

        let tied = flagged_service(vec![
            Arc::new(row(5, 0, 100, 256, "6", &[])),
            Arc::new(row(6, 100, 0, 256, "6", &[])),
        ]);
        let tied_regions = tied
            .get_fallback_regions(Uuid::nil(), 0, 0)
            .await
            .expect("the double answers a list");
        let names: Vec<Option<&str>> = tied_regions
            .iter()
            .map(|region| region.region_name.as_deref())
            .collect();
        assert_eq!(
            names,
            vec![Some("Region 5"), Some("Region 6")],
            "a tie keeps the store's order"
        );
    }

    /// `GetOnlineRegions` (`GridService.cs` 845–870): the distance sort, the
    /// `Hyperlink` skip, and the cut at `max_count` — the pin's
    /// `ret.Count >= maxCount` break, which trips after the first row for a
    /// count at or below zero, so a zero or negative count answers one row and
    /// not none. The handler only asks with a positive `MC`
    /// (`GridServerPostHandler.cs` 589–590); the comparison keeps the
    /// service's answer the pin's for every other caller.
    #[tokio::test]
    async fn the_online_list_sorts_skips_links_and_cuts_at_the_pins_comparison() {
        // RegionOnline is 4, Hyperlink 512; the link is nearest the origin.
        let rows = || {
            vec![
                Arc::new(row(1, 4096, 4096, 256, "4", &[])), // far
                Arc::new(row(2, 128, 128, 256, "516", &[])), // nearest, a link
                Arc::new(row(3, 256, 256, 256, "4", &[])),   // near
            ]
        };
        async fn online_names(
            service: GridService<FlaggedStore, SystemClock>,
            max: i32,
        ) -> Vec<Option<String>> {
            service
                .get_online_regions(Uuid::nil(), 0, 0, max)
                .await
                .expect("the double answers a list")
                .iter()
                .map(|region| region.region_name.clone())
                .collect()
        }

        let all = online_names(flagged_service(rows()), 100).await;
        assert_eq!(
            all,
            vec![Some("Region 3".to_owned()), Some("Region 1".to_owned())],
            "distance order with the link skipped"
        );
        let one = online_names(flagged_service(rows()), 1).await;
        assert_eq!(one, vec![Some("Region 3".to_owned())], "the cut at one");
        let zero = online_names(flagged_service(rows()), 0).await;
        assert_eq!(
            zero,
            vec![Some("Region 3".to_owned())],
            "a zero count trips the break after the first row, as the pin's does"
        );
        let negative = online_names(flagged_service(rows()), -5).await;
        assert_eq!(
            negative,
            vec![Some("Region 3".to_owned())],
            "a negative count trips it the same way"
        );
    }

    /// `GetDefaultHypergridRegions` (`GridService.cs` 792–817): the online
    /// `DefaultHgRegion` rows in the store's order, with the online simple
    /// default rows appended behind them (808). DefaultHgRegion is 1024, so
    /// 1028 is an online hg default and 1024 one that is not.
    #[tokio::test]
    async fn the_hypergrid_list_appends_the_simple_defaults_behind_the_hg_rows() {
        let service = flagged_service(vec![
            Arc::new(row(1, 1024, 4352, 256, "1024", &[])), // hg, offline
            Arc::new(row(2, 1024, 4352, 256, "1028", &[])), // hg, online
            Arc::new(row(3, 1024, 4352, 256, "1", &[])),    // default, offline
            Arc::new(row(4, 1024, 4352, 256, "5", &[])),    // default, online
        ]);

        let regions = service
            .get_default_hypergrid_regions(Uuid::nil())
            .await
            .expect("the double answers a list");
        let names: Vec<Option<&str>> = regions
            .iter()
            .map(|region| region.region_name.as_deref())
            .collect();
        assert_eq!(
            names,
            vec![Some("Region 2"), Some("Region 4")],
            "the online hg row, then the online default appended behind it"
        );
    }

    /// `GetHyperlinks` (`GridService.cs` 872–886): the `Hyperlink` rows that
    /// also carry `RegionOnline`, in the store's order.
    #[tokio::test]
    async fn the_hyperlink_list_keeps_only_the_online_links() {
        let service = flagged_service(vec![
            Arc::new(row(1, 1024, 4352, 256, "512", &[])), // offline link
            Arc::new(row(2, 1024, 4352, 256, "516", &[])), // online link
        ]);

        let regions = service
            .get_hyperlinks(Uuid::nil())
            .await
            .expect("the double answers a list");
        let names: Vec<Option<&str>> = regions
            .iter()
            .map(|region| region.region_name.as_deref())
            .collect();
        assert_eq!(names, vec![Some("Region 2")], "the offline link is skipped");
    }

    /// `GetRegionFlags` (`GridService.cs` 888–900): the row's `flags` cell as
    /// the pin's `Convert.ToInt32` reads it, or -1 when the row is absent, and
    /// a row whose `flags` cell is missing is the pin's exception reaching the
    /// handler's catch as the bare failure.
    #[tokio::test]
    async fn the_region_flags_scalar_reads_the_row_or_answers_minus_one() {
        let service = flagged_service(vec![
            Arc::new(row(7, 1024, 4352, 256, "1028", &[])),
            Arc::new(RegionData::new(
                Uuid::from_u128(8),
                Uuid::nil(),
                "No Flags".into(),
                1024,
                4352,
                256,
                256,
                data(&[]),
            )),
        ]);

        assert_eq!(
            service
                .get_region_flags(Uuid::nil(), Uuid::from_u128(7))
                .await
                .expect("the row answers"),
            1028
        );
        assert_eq!(
            service
                .get_region_flags(Uuid::nil(), Uuid::from_u128(9))
                .await
                .expect("an absent row answers"),
            -1,
            "an absent row is the pin's -1, not an error"
        );
        match service
            .get_region_flags(Uuid::nil(), Uuid::from_u128(8))
            .await
        {
            Err(GridServiceError::MissingCell { field }) => assert_eq!(field, "flags"),
            other => panic!("a missing flags cell is the pin's exception, answered {other:?}"),
        }
    }

    use crate::grid::{
        ConnectorFuture, DnsFuture, DnsResolver, GatekeeperSender, HypergridLinker, SendFailure,
    };
    use ferroan_config::Config;
    use std::collections::VecDeque;
    use std::net::IpAddr;

    /// The addresses the pair `fixtures/hg-baseline/baselines.json` records for
    /// grid a: its own gatekeeper, and the partner's. `OWN_URI` is this grid's
    /// own address with a region name, `OWN_BARE` the same address with none —
    /// valid on the host alone, which is the shape 559, 615 and 660 need.
    const OWN: &str = "http://127.0.0.1:9010/";
    const OWN_URI: &str = "http://127.0.0.1:9010/Ferroan HG";
    const OWN_BARE: &str = "http://127.0.0.1:9010/";
    /// The partner's gatekeeper, and the descriptor the console command carries.
    const REMOTE_URI: &str = "http://127.0.0.1:9013/ Ferroan HG Partner";

    /// What the programmed resolver answers every lookup with.
    #[derive(Clone, Copy)]
    enum DnsAnswer {
        /// The address, as `Util.GetHostFromDNS` answers a literal.
        Literal(IpAddr),
        /// The pin's `return null`: an empty name, an address that is `Any`, or
        /// a host nothing resolves (1777, 1786 and 1798).
        Null,
        /// The pin's `catch` at 1796–1799, and the deadline behind it.
        Refused,
    }

    /// The resolver the three URI lookups resolve a host through: it records the
    /// hosts it was asked and answers them all the same way. The bound behind it
    /// is `hypergrid.dns-seconds` (docs/LIMITS.md); a programmed answer means no
    /// test here pays it.
    struct DnsProbe(Mutex<Vec<String>>, DnsAnswer);

    impl DnsProbe {
        fn new(answer: DnsAnswer) -> Arc<Self> {
            Arc::new(Self(Mutex::new(Vec::new()), answer))
        }

        fn asked(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    impl DnsResolver for DnsProbe {
        fn lookup<'a>(&'a self, host: &'a str) -> DnsFuture<'a, Option<IpAddr>> {
            self.0.lock().unwrap().push(host.to_owned());
            let answer = self.1;
            Box::pin(async move {
                match answer {
                    DnsAnswer::Literal(address) => Ok(Some(address)),
                    DnsAnswer::Null => Ok(None),
                    DnsAnswer::Refused => Err(()),
                }
            })
        }
    }

    /// The gatekeeper transport, recording the URL of every POST and answering
    /// the programmed replies. An empty list answers the transport failure the
    /// pin's catch answers, which the connector turns into `linked` false and
    /// the contact text, so a lookup that reached the linker with no reply
    /// programmed still witnesses that it did.
    struct GateProbe(Mutex<Vec<String>>, Mutex<VecDeque<Vec<u8>>>);

    impl GateProbe {
        fn new(replies: Vec<Vec<u8>>) -> Arc<Self> {
            Arc::new(Self(Mutex::new(Vec::new()), Mutex::new(replies.into())))
        }

        fn sent_to(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    impl GatekeeperSender for GateProbe {
        fn send<'a>(
            &'a self,
            url: &'a str,
            _body: &'a [u8],
        ) -> ConnectorFuture<'a, Result<Vec<u8>, SendFailure>> {
            let reply = self.1.lock().unwrap().pop_front();
            self.0.lock().unwrap().push(url.to_owned());
            Box::pin(async move {
                match reply {
                    Some(reply) => Ok(reply),
                    None => Err(SendFailure::Transport),
                }
            })
        }
    }

    /// A store over the Null provider's own map, so the `LIKE` and the equality
    /// comparison the name lookups go through are the provider's and not a
    /// restatement, plus the one list the provider refuses to answer: its flag
    /// lists come from the process-wide `Instance`
    /// (`NullRegionData.cs` 286–289), which no test in this binary may install.
    struct MapStore {
        map: NullRegionData,
        list: Mutex<Vec<Arc<RegionData>>>,
    }

    impl MapStore {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                map: NullRegionData::local(),
                list: Mutex::new(Vec::new()),
            })
        }

        async fn rows(&self) -> Vec<Arc<RegionData>> {
            self.list.lock().unwrap().clone()
        }
    }

    impl RegionStore for MapStore {
        fn store(&self, row: Arc<RegionData>) -> RegionFuture<'_, bool> {
            Box::pin(async move {
                let stored = self.map.store(Arc::clone(&row)).await?;
                self.list.lock().unwrap().push(row);
                Ok(stored)
            })
        }

        fn get_by_id(
            &self,
            region_id: Uuid,
            scope: Uuid,
        ) -> RegionFuture<'_, Option<Arc<RegionData>>> {
            Box::pin(async move { self.map.get_by_id(region_id, scope).await })
        }

        fn get_by_name<'a>(
            &'a self,
            pattern: &'a str,
            scope: Uuid,
        ) -> RegionFuture<'a, Option<Vec<Arc<RegionData>>>> {
            Box::pin(async move { self.map.get_by_name(pattern, scope).await })
        }

        fn get_specific<'a>(
            &'a self,
            name: &'a str,
            scope: Uuid,
        ) -> RegionFuture<'a, Option<Arc<RegionData>>> {
            Box::pin(async move { self.map.get_specific(name, scope).await })
        }

        fn get_at(
            &self,
            pos_x: i32,
            pos_y: i32,
            scope: Uuid,
        ) -> RegionFuture<'_, Option<Arc<RegionData>>> {
            Box::pin(async move { self.map.get_at(pos_x, pos_y, scope).await })
        }

        fn get_range(
            &self,
            start_x: i32,
            start_y: i32,
            end_x: i32,
            end_y: i32,
            scope: Uuid,
        ) -> RegionFuture<'_, Vec<Arc<RegionData>>> {
            Box::pin(async move {
                self.map
                    .get_range(start_x, start_y, end_x, end_y, scope)
                    .await
            })
        }

        fn delete(&self, region_id: Uuid) -> RegionFuture<'_, bool> {
            Box::pin(async move { self.map.delete(region_id).await })
        }

        /// The private `Get(int regionFlags, UUID ScopeID)`
        /// (`MySQLRegionData.cs` 403): the planted rows whose `flags` cell
        /// carries the requested bit, in the order they were planted.
        fn get_flagged(
            &self,
            flag: RegionFlag,
            _scope: Uuid,
        ) -> RegionFuture<'_, Vec<Arc<RegionData>>> {
            let bit = flag.as_bits();
            let rows: Vec<Arc<RegionData>> = self
                .list
                .lock()
                .unwrap()
                .iter()
                .filter(|row| row_flags(row, "flags").is_ok_and(|value| value & bit != 0))
                .cloned()
                .collect();
            Box::pin(async move { Ok(rows) })
        }
    }

    /// A row under a name of its own. `row` names every row `Region <id>`, and
    /// a stored hyperlink row is named by the address it was linked from
    /// (`GatekeeperService.cs` 234–240), so the map-search tests carry one.
    fn named(id: u8, name: &str, x: i32, y: i32, flags: &str) -> RegionData {
        RegionData::new(
            Uuid::from_u128(u128::from(id)),
            Uuid::nil(),
            name.to_owned(),
            x,
            y,
            256,
            256,
            data(&[("flags", Some(flags))]),
        )
    }

    /// A grid service with a linker attached, as `GridService.cs` 140 attaches
    /// it, over a store and behind a resolver and a gate whose answers are
    /// programmed. `OWN` is this grid's gatekeeper, so a URI whose host and port
    /// are that address is the local grid and any other is remote.
    fn linking(
        store: Arc<MapStore>,
        dns: Arc<DnsProbe>,
        gate: Arc<GateProbe>,
        settings: GridSettings,
    ) -> GridService<MapStore, SystemClock> {
        let config = Config::parse(&format!(
            "[GridService]\nHypergridLinker = true\n[Hypergrid]\nGatekeeperURI = {OWN}\n"
        ))
        .expect("the config parses");
        let sender: Arc<dyn GatekeeperSender> = gate.clone();
        let linker = HypergridLinker::<MapStore>::open(&config, Arc::clone(&store), sender)
            .expect("the gate is open and the config names a gatekeeper")
            .expect("the linker was built");
        GridService::new(store, Arc::new(SystemClock), settings, Vec::new())
            .with_linker(Arc::new(linker))
            .with_dns_resolver(dns)
    }

    fn map_search() -> GridSettings {
        GridSettings {
            allow_hypergrid_map_search: true,
            ..GridSettings::default()
        }
    }

    /// `GridService.cs` 543–544, 601–602 and 642–643: a host nothing resolves answers
    /// null and the empty list, and the linker is never asked. The URI here is
    /// this grid's own address, so a rewrite that dropped the test would answer
    /// the row the store holds under that name rather than refusing.
    #[tokio::test]
    async fn a_host_that_nothing_resolves_answers_before_the_linker_is_asked() {
        for answer in [DnsAnswer::Refused, DnsAnswer::Null] {
            let store = MapStore::new();
            store
                .store(Arc::new(named(1, "Ferroan HG", 1024, 4352, "5")))
                .await
                .expect("the bounds hold");
            let dns = DnsProbe::new(answer);
            let gate = GateProbe::new(Vec::new());
            let service = linking(
                Arc::clone(&store),
                Arc::clone(&dns),
                gate.clone(),
                map_search(),
            );

            let mut uri = RegionUri::parse(OWN_URI).expect("the pin parses it");
            assert_eq!(
                service
                    .get_region_by_uri(Uuid::nil(), &mut uri)
                    .await
                    .expect("a refusal is the pin's null, not an error"),
                None
            );
            let mut uri = RegionUri::parse(OWN_URI).expect("the pin parses it");
            assert_eq!(
                service
                    .get_local_region_by_uri(Uuid::nil(), &mut uri)
                    .await
                    .expect("a refusal is the pin's null, not an error"),
                None
            );
            let mut uri = RegionUri::parse(OWN_URI).expect("the pin parses it");
            assert_eq!(
                service
                    .get_regions_by_uri(Uuid::nil(), &mut uri, 10)
                    .await
                    .expect("a refusal is the pin's empty list, not an error"),
                Vec::new()
            );

            assert_eq!(
                dns.asked(),
                vec!["127.0.0.1"; 3],
                "all three asked the resolver about the host"
            );
            assert!(
                gate.sent_to().is_empty(),
                "the linker was not asked after a refusal"
            );
        }
    }

    /// 545–546 and 644–645 write the linker's answer back through the
    /// `IsLocalGrid` setter, which clears the host and the `HasHost` flag;
    /// 599–605 does not write it back, so this reader keeps the host. 647's
    /// second `IsValid` test is what turns a bare local address into the empty
    /// list rather than the default region at 660, and 559 and 615 answer the
    /// default region for the same URI where they are reached.
    #[tokio::test]
    async fn the_local_grid_answer_is_written_back_and_the_three_read_it_back() {
        let store = MapStore::new();
        store
            .store(Arc::new(named(1, "Ferroan HG", 1024, 4352, "5")))
            .await
            .expect("the bounds hold");
        let dns = DnsProbe::new(DnsAnswer::Literal("127.0.0.1".parse().expect("a literal")));
        let gate = GateProbe::new(Vec::new());
        let service = linking(
            Arc::clone(&store),
            Arc::clone(&dns),
            gate.clone(),
            map_search(),
        );

        let planted = store.rows().await;
        let mut uri = RegionUri::parse(OWN_URI).expect("the pin parses it");
        assert_eq!(
            service
                .get_region_by_uri(Uuid::nil(), &mut uri)
                .await
                .expect("the store answers"),
            Some(GridRegion::from_row(&planted[0]).expect("the row stored under its own name")),
            "553: the row stored under the URI's region name"
        );
        assert!(uri.is_local_grid(), "546 wrote the answer back");
        assert_eq!(uri.host_url(), "", "and the setter cleared the host");

        // 599–605 refuses a host that is not this grid's and does not write a
        // host that is one back.
        let mut uri = RegionUri::parse(OWN_URI).expect("the pin parses it");
        assert!(
            service
                .get_local_region_by_uri(Uuid::nil(), &mut uri)
                .await
                .expect("the store answers")
                .is_some()
        );
        assert_eq!(
            uri.host_url(),
            "http://127.0.0.1:9010",
            "this reader keeps the host"
        );
        assert!(!uri.is_local_grid(), "and sets no flag");

        // 645 writes it back, and 647's test then answers the empty list.
        let mut uri = RegionUri::parse(OWN_URI).expect("the pin parses it");
        let found = service
            .get_regions_by_uri(Uuid::nil(), &mut uri, 10)
            .await
            .expect("the store answers");
        assert_eq!(
            names(&found),
            vec![Some("Ferroan HG".to_owned())],
            "674: the row stored under the region name"
        );
        assert_eq!(uri.host_url(), "", "645 wrote the answer back here too");

        let mut bare = RegionUri::parse(OWN_BARE).expect("the pin parses it");
        assert!(bare.has_host() && !bare.has_region_name());
        assert_eq!(
            service
                .get_regions_by_uri(Uuid::nil(), &mut bare, 10)
                .await
                .expect("the store answers"),
            Vec::new(),
            "647: the host is gone, so the list is empty and 660 is not reached"
        );

        // The same URI over the two readers that index `defregs[0]`.
        let mut bare = RegionUri::parse(OWN_BARE).expect("the pin parses it");
        assert_eq!(
            service
                .get_region_by_uri(Uuid::nil(), &mut bare)
                .await
                .expect("the store answers")
                .map(|region| region.region_name),
            Some(Some("Ferroan HG".to_owned())),
            "559: the first default region"
        );
        let mut bare = RegionUri::parse(OWN_BARE).expect("the pin parses it");
        assert_eq!(
            service
                .get_local_region_by_uri(Uuid::nil(), &mut bare)
                .await
                .expect("the store answers")
                .map(|region| region.region_name),
            Some(Some("Ferroan HG".to_owned())),
            "615: the same"
        );

        assert!(
            gate.sent_to().is_empty(),
            "a local grid is never linked, and the resolver was asked {n} times",
            n = dns.asked().len()
        );
    }

    /// 569–582 and 691–713: the stored hyperlink row whose text after `://` is
    /// this map name answers, and two rows that do not are skipped — a local
    /// row with no `://` at all (576, 698) and a row that holds `://` and says
    /// something else, which 698 does not skip but 708 counts and adds while the
    /// count is below `maxNumber`.
    #[tokio::test]
    async fn the_map_search_answers_the_stored_hyperlink_row_and_counts_the_rest() {
        let store = MapStore::new();
        // The row the pin recorded for grid a, under the name it recorded.
        store
            .store(Arc::new(named(
                2,
                "http://127.0.0.1:9013/ Ferroan HG Partner",
                256000,
                256000,
                "524",
            )))
            .await
            .expect("the bounds hold");
        let dns = DnsProbe::new(DnsAnswer::Literal("127.0.0.1".parse().expect("a literal")));
        let gate = GateProbe::new(Vec::new());
        let service = linking(
            Arc::clone(&store),
            Arc::clone(&dns),
            gate.clone(),
            map_search(),
        );

        let mut uri = RegionUri::parse(REMOTE_URI).expect("the pin parses it");
        assert_eq!(
            uri.region_host_port_space_name(),
            "127.0.0.1:9013/ Ferroan HG Partner",
            "the text the stored row carries after its scheme"
        );
        let found = service
            .get_regions_by_uri(Uuid::nil(), &mut uri, 10)
            .await
            .expect("the store answers");
        assert_eq!(
            names(&found),
            vec![Some("http://127.0.0.1:9013/ Ferroan HG Partner".to_owned())],
            "704: the match is inserted at the front"
        );
        assert_eq!(
            gate.sent_to(),
            Vec::<String>::new(),
            "711: a match answers before the linker is asked"
        );
    }

    /// The same loop with no row matching: 708 adds a row that holds `://` and
    /// says something else, `haveMatch` stays false, and 715 asks the linker,
    /// whose contact failure answers null and leaves the gathered row in the
    /// list. A row with no `://` is not gathered, which is the skip at 698.
    #[tokio::test]
    async fn a_hyperlink_row_that_says_something_else_is_counted_and_the_linker_is_asked() {
        let store = MapStore::new();
        for (id, name, flags) in [
            (
                3u8,
                "http://127.0.0.1:9013/ Ferroan HG Partner extra",
                "524",
            ),
            (4, "linked 127.0.0.1:9013/ Ferroan HG Partner", "4"),
        ] {
            store
                .store(Arc::new(named(id, name, 256000, 256000, flags)))
                .await
                .expect("the bounds hold");
        }
        let dns = DnsProbe::new(DnsAnswer::Literal("127.0.0.1".parse().expect("a literal")));
        let gate = GateProbe::new(Vec::new());
        let service = linking(
            Arc::clone(&store),
            Arc::clone(&dns),
            gate.clone(),
            map_search(),
        );

        let mut uri = RegionUri::parse(REMOTE_URI).expect("the pin parses it");
        let found = service
            .get_regions_by_uri(Uuid::nil(), &mut uri, 10)
            .await
            .expect("the store answers");
        assert_eq!(
            names(&found),
            vec![Some(
                "http://127.0.0.1:9013/ Ferroan HG Partner extra".to_owned()
            )],
            "708: the miss arm adds it, and 698 skips the row with no scheme"
        );
        assert_eq!(
            gate.sent_to(),
            vec!["http://127.0.0.1:9013/".to_owned()],
            "715: the linker was asked, at the URI's own address"
        );
    }

    /// 566–567 and 688–689: with a linker attached and the map search off, a
    /// remote host answers the gate's null and empty list before the stored-row
    /// search and before the linker is asked. The planted row is the one the
    /// map search answers when the gate stands open, so deleting either gate
    /// answers it here, and the probe witnesses the linker was never reached in
    /// either reader. `GridSettings::default()` carries the key off, as the
    /// shipped `GridServer.HG.ini.example` leaves it until the operator sets it.
    #[tokio::test]
    async fn the_map_search_gate_answers_the_null_and_the_empty_before_the_linker() {
        let store = MapStore::new();
        // The row the map search would answer, under the name the pin recorded.
        store
            .store(Arc::new(named(
                2,
                "http://127.0.0.1:9013/ Ferroan HG Partner",
                256000,
                256000,
                "524",
            )))
            .await
            .expect("the bounds hold");
        let dns = DnsProbe::new(DnsAnswer::Literal("127.0.0.1".parse().expect("a literal")));
        let gate = GateProbe::new(Vec::new());
        let service = linking(
            Arc::clone(&store),
            Arc::clone(&dns),
            gate.clone(),
            GridSettings::default(),
        );

        let mut uri = RegionUri::parse(REMOTE_URI).expect("the pin parses it");
        assert_eq!(
            service
                .get_region_by_uri(Uuid::nil(), &mut uri)
                .await
                .expect("the gate answers, not an error"),
            None,
            "566: the map search off answers null before the stored row at 569"
        );
        let mut uri = RegionUri::parse(REMOTE_URI).expect("the pin parses it");
        assert!(
            service
                .get_regions_by_uri(Uuid::nil(), &mut uri, 10)
                .await
                .expect("the gate answers, not an error")
                .is_empty(),
            "688: the map search off answers the empty list before the row at 691"
        );
        assert_eq!(
            gate.sent_to(),
            Vec::<String>::new(),
            "the linker was never asked in either reader"
        );
    }

    /// 672–682, the bookkeeping both loops do. A match is inserted at the front
    /// and the last row dropped when the list already holds `maxNumber` of them;
    /// a miss is added only while `count` is below `maxNumber`, and `count++`
    /// runs on every miss whether or not that test holds. The Null provider
    /// answers a `LIKE` in registration order, so the match arrives behind one
    /// miss here: with `MAX` at 0 the guard at 677 reads `count` 1 against 0,
    /// does not fire, and the match answers alone. `the_region_search_counts_drops_and_bounds_max`
    /// carries the order in which it does fire.
    #[tokio::test]
    async fn the_count_bookkeeping_inserts_matches_and_counts_misses() {
        let rows = || {
            vec![
                Arc::new(named(1, "Ferroan East", 1024, 4352, "4")),
                Arc::new(named(2, "Ferroan", 2048, 4352, "4")),
                Arc::new(named(3, "Ferroan West", 3072, 4352, "4")),
                Arc::new(named(4, "Other", 4096, 4352, "4")),
            ]
        };

        let store = MapStore::new();
        for row in rows() {
            store.store(row).await.expect("the bounds hold");
        }
        let dns = DnsProbe::new(DnsAnswer::Literal("127.0.0.1".parse().expect("a literal")));
        let gate = GateProbe::new(Vec::new());
        let service = linking(Arc::clone(&store), dns, gate, map_search());

        async fn found(
            service: &GridService<MapStore, SystemClock>,
            max: i32,
        ) -> Vec<Option<String>> {
            let mut uri =
                RegionUri::parse("http://127.0.0.1:9010/Ferroan").expect("the pin parses it");
            service
                .get_regions_by_uri(Uuid::nil(), &mut uri, max)
                .await
                .expect("the store answers")
                .iter()
                .map(|region| region.region_name.clone())
                .collect()
        }

        assert_eq!(
            found(&service, 10).await,
            vec![
                Some("Ferroan".to_owned()),
                Some("Ferroan East".to_owned()),
                Some("Ferroan West".to_owned())
            ],
            "the match at the front and both misses behind it, `Other` not matching the pattern"
        );
        assert_eq!(
            found(&service, 1).await,
            vec![Some("Ferroan East".to_owned())],
            "677: the match is inserted and then dropped by `RemoveAt(count - 1)`"
        );
        assert_eq!(
            found(&service, 0).await,
            vec![Some("Ferroan".to_owned())],
            "677: `count` is 1 by the match, so the guard is false and nothing is dropped"
        );
    }
}
