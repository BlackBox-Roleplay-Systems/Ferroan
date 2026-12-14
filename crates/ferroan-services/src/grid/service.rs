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
//! the pin answers. Hypergrid stays off before P1.14: the pin resolves a
//! host-bearing URI's DNS and asks `HypergridLinker` whether the host is this
//! grid's (`GridService.cs` 543–546, 601–604 and 642–645), and this build has
//! neither. A host-bearing URI therefore answers as C# answers a non-local
//! host — null from `GetRegionByURI` and `GetLocalRegionByURI`, an empty list
//! from `GetRegionsByURI` — and `AllowHypergridMapSearch` is read at open through
//! the pin's own `GetBoolean`, so a malformed value refuses there while a true one
//! earns a warning and is dropped rather than acted on (docs/DECISIONS.md). The
//! link-region part of that is P1.14.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ferroan_diag::{GRID_NAME_BYTES, GRID_SEARCH_MAX, Kind};
use uuid::Uuid;

use crate::dotnet::convert_i32;
use crate::regions::{RegionData, RegionFlag, RegionStore, RegionStoreError};

use super::region_uri::{RegionUri, RegionUriFault};
use super::wire::{
    GridRegion, escape_for_like, handle_to_position, parse_flags, region_fields,
    region_to_world_loc, uints_to_long, world_to_region_loc,
};

/// `Constants.MaximumRegionSize` (`Constants.cs` 49), the position bound and
/// the search widening the store applies.
pub const MAXIMUM_REGION_SIZE: i32 = 4096;

/// The `NAME` bound behind `grid.name-bytes` (docs/LIMITS.md), in bytes.
///
/// `GetRegionsByURI` turns the parsed URI into the `LIKE` pattern
/// `"%" + Util.EscapeForLike(mapname) + "%"` and the store charges that pattern
/// against `regions.row-bytes`, 16 KiB: the charge sits in each provider's
/// `get_by_name` (`regions/mod.rs` 651, `regions/mysql.rs` 428, `regions/pgsql.rs` 668).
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
/// One regions lookup answers at most `regions.results`, 1,024 rows, and
/// `GetRegionsByURI` adds at most one row per row the store returned: a match
/// inserts one and may remove one, and a miss adds one only while `count` is
/// below `maxNumber`. So a `MAX` past 1,024 cannot answer more rows than a
/// smaller `MAX` does, and Ferroan refuses it rather than reading an `Int32`
/// that changes nothing.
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
}

/// A bound the request crossed, in the shape `regions/mod.rs` 395 uses: report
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
}

impl<D: RegionStore + ?Sized, C: GridClock> GridService<D, C> {
    pub fn new(store: Arc<D>, clock: Arc<C>, settings: GridSettings) -> Self {
        Self {
            store,
            clock,
            settings,
        }
    }

    pub fn store(&self) -> &Arc<D> {
        &self.store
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
        let uri = parse_name(name)?;
        if !uri.is_valid() {
            return Ok(None);
        }
        self.get_region_by_uri(scope, &uri).await
    }

    /// `GetRegionByURI` (`GridService.cs` 535–586).
    ///
    /// The pin resolves a host-bearing URI's DNS and asks the hypergrid linker
    /// whether that host is this grid's (541–547), then searches the remote
    /// map and links the region when it is not (566–585). Ferroan has no
    /// `HypergridLinker` before P1.14 and the maintainer's ruling for Q29d
    /// keeps hypergrid map search off, so a host-bearing URI answers as C#
    /// answers a non-local host with `AllowHypergridMapSearch` off: null. The
    /// setting itself is read at open and warned about when asked for
    /// (`open.rs`), which is the recorded decision (docs/DECISIONS.md).
    pub async fn get_region_by_uri(
        &self,
        scope: Uuid,
        uri: &RegionUri,
    ) -> Result<Option<GridRegion>, GridServiceError> {
        if !uri.is_valid() {
            return Ok(None);
        }
        // 541–547: a host is not local without a linker to ask about it.
        if uri.has_host() {
            return Ok(None);
        }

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
        self.first_default(scope).await
    }

    /// `GetLocalRegionByName` (`GridService.cs` 588–592). Unlike
    /// `GetRegionByName` this does not test `IsValid` first; the callee does.
    pub async fn get_local_region_by_name(
        &self,
        scope: Uuid,
        name: &str,
    ) -> Result<Option<GridRegion>, GridServiceError> {
        let uri = parse_name(name)?;
        self.get_local_region_by_uri(scope, &uri).await
    }

    /// `GetLocalRegionByURI` (`GridService.cs` 594–620).
    pub async fn get_local_region_by_uri(
        &self,
        scope: Uuid,
        uri: &RegionUri,
    ) -> Result<Option<GridRegion>, GridServiceError> {
        if !uri.is_valid() {
            return Ok(None);
        }
        // 596–603: the pin resolves the host and refuses one that is not this
        // grid's, so a host-bearing URI answers null here as it does in
        // `get_region_by_uri`.
        if uri.has_host() {
            return Ok(None);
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
        let uri = parse_name(name)?;
        if !uri.is_valid() {
            return Ok(Vec::new());
        }
        self.get_regions_by_uri(scope, &uri, max_number).await
    }

    /// `GetRegionsByURI` (`GridService.cs` 633–724).
    ///
    /// The `LIKE` query at 655 runs before the `localGrid` branch, so it runs
    /// for a host-bearing URI too and its rows are discarded there; a store
    /// refusal on that path is the pin's and reaches the handler's catch.
    pub async fn get_regions_by_uri(
        &self,
        scope: Uuid,
        uri: &RegionUri,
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

        // 639–650: the pin resolves the host, asks the linker whether it is
        // this grid's and writes the answer back through the `IsLocalGrid`
        // setter. Ferroan has no linker, so a host-bearing URI is not local,
        // the setter is never reached and the `!m_AllowHypergridMapSearch` arm
        // at 688–689 answers the list as it stands, which is empty.
        let local_grid = !uri.has_host();

        // 651–653: `RegionHostPortSpaceName` is the pattern's text and
        // `Util.EscapeForLike` escapes it for the `LIKE`.
        let mapname = uri.region_host_port_space_name();
        let pattern = format!("%{}%", escape_for_like(&mapname));
        let rows = self.store.get_by_name(&pattern, scope).await?;

        let mut regions: Vec<GridRegion> = Vec::new();
        if !local_grid {
            return Ok(regions);
        }

        if !uri.has_region_name() {
            // 660–665: the first default region, and this branch does test
            // the count where 559 and 615 do not.
            let defaults = self.default_regions(scope).await?;
            if let Some(first) = defaults.first() {
                regions.push(first.clone());
            }
            return Ok(regions);
        }

        // 672–682: an exact match is inserted at the front and the last row
        // dropped when the list already holds `maxNumber` of them; a miss is
        // added only while `count` is below `maxNumber`. `count++` is a
        // post-increment and sits in the `else if`, so it runs on every miss
        // whether or not that test holds, and not at all on a match.
        let name = uri.region_name.to_lowercase();
        let mut count: i32 = 0;
        if let Some(rows) = &rows {
            for row in rows {
                // `name.Equals(rdata.RegionName, InvariantCultureIgnoreCase)`.
                // Folding both sides to lowercase agrees with it on ASCII and
                // not outside it, as `get_specific` does (D163).
                if row.region_name().to_lowercase() == name {
                    regions.insert(0, GridRegion::from_row(row)?);
                    if count == max_number {
                        remove_at(&mut regions, count - 1)?;
                    }
                } else {
                    let taken = count < max_number;
                    // At most `regions.results`, 1,024 rows, so `count` cannot
                    // reach the overflow the overflow-checks leg looks for.
                    count += 1;
                    if taken {
                        regions.push(GridRegion::from_row(row)?);
                    }
                }
            }
        }

        Ok(regions)
    }

    /// `GetDefaultRegions` (`GridService.cs` 776–790): the `DefaultRegion`
    /// rows that also carry `RegionOnline`, in the store's order. The `flags`
    /// cell is read through `row_flags`, as the pin's `Convert.ToInt32` does.
    ///
    /// The six name lookups do not reach this. Each of their three
    /// `!HasRegionName` branches (559, 615 and 662) needs a URI that is valid
    /// without a region name, which means a host, and a host is not local
    /// without a linker to ask whether it is this grid's, so all three answer
    /// before they get here (D201). What reaches it is
    /// `the_default_regions_are_the_online_default_rows_in_the_stores_order`,
    /// which drives a store double: P1.14 is what makes a host local, and the
    /// Null provider answers a flag list from the process-wide `Instance`,
    /// which no test in this binary may install.
    async fn default_regions(&self, scope: Uuid) -> Result<Vec<GridRegion>, GridServiceError> {
        let mut regions = Vec::new();
        for row in self.store.get_default_regions(scope).await? {
            if row_flags(&row, "flags")? & RegionFlag::RegionOnline.as_bits() != 0 {
                regions.push(GridRegion::from_row(&row)?);
            }
        }
        Ok(regions)
    }

    /// `defregs[0]` at `GridService.cs` 559 and 615, where the list comes from
    /// `GetDefaultRegions` and is therefore never null: an empty list is the
    /// pin's `ArgumentOutOfRangeException`.
    async fn first_default(&self, scope: Uuid) -> Result<Option<GridRegion>, GridServiceError> {
        let defaults = self.default_regions(scope).await?;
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

/// `Convert.ToInt32(row.Data["flags"])` at the pin's read sites: a missing
/// cell is the pin's `KeyNotFoundException` and one that does not convert is
/// its `FormatException` or `OverflowException`, all of which reach the
/// handler's catch as the bare failure. D161's folding applies to the store's
/// five flag lists, not to these reads. The conversion runs through
/// `crate::dotnet::convert_i32`, the probed `Convert.ToInt32`, and not Rust's
/// `trim().parse()`: `str::trim` strips the Unicode whitespace the parser
/// refuses and keeps the trailing NUL it accepts, so a migrated row's cell
/// would read where the pin throws and throw where the pin answers.
fn row_flags(row: &RegionData, field: &'static str) -> Result<i32, GridServiceError> {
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
    use crate::regions::{NullRegionData, RegionFuture};
    use std::collections::BTreeMap;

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
        // `Regions::insert` pushes a slot (`regions/mod.rs` 466–482), so with the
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

        // `grid.search-max`: one regions lookup answers at most
        // `regions.results` rows and this adds at most one per row the store
        // returned, so a larger `MAX` cannot answer more.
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
    /// (`NullRegionData.cs` 286–289, ported at `regions/mod.rs` 745–750). The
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
        match service.default_regions(Uuid::nil()).await {
            Err(GridServiceError::Store(RegionStoreError::NoNullInstance)) => {}
            other => {
                panic!("a static instance with no process instance must refuse, answered {other:?}")
            }
        }
    }

    /// A store that answers one fixed list of rows and nothing else.
    ///
    /// `GridService` is generic over the store (253), so this double carries no
    /// global state and no test in this binary can race it. The Null provider
    /// cannot stand in: `get_flagged` (`regions/mod.rs` 747–751) answers a flag
    /// list from the process-wide `Instance` unless the instance is a static
    /// one, and installing a static instance here would race whichever test
    /// already holds one.
    ///
    /// The seven methods beside `get_flagged` are unreachable from the two
    /// tests below and answer the shape each provider answers when nothing
    /// matched, so a path that reached one would read as an empty result
    /// rather than as a panic.
    struct FlaggedStore(Vec<Arc<RegionData>>);

    impl RegionStore for FlaggedStore {
        fn store(&self, _row: Arc<RegionData>) -> RegionFuture<'_, bool> {
            Box::pin(async { Ok(false) })
        }

        fn get_by_id(
            &self,
            _region_id: Uuid,
            _scope: Uuid,
        ) -> RegionFuture<'_, Option<Arc<RegionData>>> {
            Box::pin(async { Ok(None) })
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
            _start_x: i32,
            _start_y: i32,
            _end_x: i32,
            _end_y: i32,
            _scope: Uuid,
        ) -> RegionFuture<'_, Vec<Arc<RegionData>>> {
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
            Arc::new(FlaggedStore(rows)),
            Arc::new(SystemClock),
            GridSettings::default(),
        )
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
            .default_regions(Uuid::nil())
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
                .default_regions(Uuid::nil())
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
}
