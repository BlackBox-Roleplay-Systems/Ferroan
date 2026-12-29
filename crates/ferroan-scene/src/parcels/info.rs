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
// Ported to Rust for Ferroan from:
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//       ClientOnParcelInfoRequest 2296-2373, GetLandObjectByfakeID 937-954,
//       GetLandObjectClippedXY 985-1018, UpdateLandObject 252-275, the cache
//       field 99
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//       SendParcelInfo 3836-3868, HandleParcelInfoRequest 10828-10836, the
//       dispatch table entry 8625
//   Source/OpenSim.Framework/Util.cs
//       ParseFakeParcelID 2509-2519, ConvertMaturityToAccessLevel 2669-2687,
//       ConvertAccessLevelToMaturity 2689-2697
//   Source/OpenSim.Framework/ExpiringCacheOS.cs
//       CheckTimer 65-68, Purge 101-144, Add 179-199, TryGetValue 296-323
//   Source/OpenSim.Framework/RegionInfo.cs
//       AccessLevel 295-298, RegionLocX/RegionLocY 397-412, RegionHandle
//       427-430
//   Source/OpenSim.Framework/LandData.cs (AABBMin/AABBMax 212-239)
//   Source/OpenSim.Services.Interfaces/IGridService.cs (GridRegion(RegionInfo)
//       283-303)
//   Source/OpenSim.Region.CoreModules/World/Land/DwellModule.cs (GetDwell
//       117-122, the config gate 52-63)
//   OpenMetaverse 1.2.9 Utils.StringToBytes, both overloads — the bytes the
//       `tools/parcel-info-oracle` fixture records, not assumed
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the cache carries the entry cap the pin's unbounded one
// does not (`region.parcel-info-cache`); the foreign-handle branch caches the
// null the stock region's local land service answers, Ferroan having no grid
// service behind it (Q701c); the dwell truncation has no config gate because
// the stock region ini enables the module; the purge timer runs on the frame
// tick the way `appearance_due` stands in for the C# timer; and the reply
// rides the avatar feed the way `AvatarPacket::ParcelOverlay` does although
// the pin writes it on the land category.
// SPDX-License-Identifier: MIT

//! The `ParcelInfoRequest` handler and the `ParcelInfoReply` packet, at Pin10
//! `7dbaf74dd6`.
//!
//! [`crate::frame::TerrainFrame`] routes the inbound packet here; this module
//! holds the parts the frame does not: the two maturity conversions and the
//! reply builder ([`reply_packet`], `LLClientView.SendParcelInfo` 3836-3868),
//! the land snapshot the reply reads ([`ParcelInfoLand`]), and the 30-second
//! reply cache ([`ParcelInfoCache`], `ExpiringCacheOS`).
//!
//! The cache is the pin's `ExpiringCacheOS<UUID, ExtendedLandData>` built
//! `new(10000)` (`LandManagementModule.cs` 99) — the 10000 is the purge-check
//! interval, not a capacity, and the pin's cache is unbounded. Its observable
//! rules, all recorded by the oracle:
//!
//! - a lookup refreshes a present entry's expiry to now + 30 s **without
//!   testing the expiry** (`TryGetValue` 296-323), so an entry answers again
//!   and lives another 30 s from every request;
//! - a purge runs on the 10 s timer and removes entries whose expiry is
//!   strictly before now (`Purge` 101-144), re-arming while entries remain
//!   and disposing when the cache empties;
//! - a failed lookup caches the pin's null (`data = null`, `Add` 2339), so an
//!   unparseable id or a foreign handle answers nothing again while the entry
//!   lives — and the zero id (2297-2298) answers nothing and caches nothing.
//!
//! Ferroan adds two bounds the pin does not have: the entry cap
//! [`PARCEL_INFO_CACHE_CAP`], reported through `region.parcel-info-cache`,
//! and the text bound [`PARCEL_INFO_CACHE_TEXT_CAP`], reported through
//! `region.parcel-info-text-bytes`. A refused insert caches nothing and the
//! reply still goes out, because the pin's cache never gates a reply.
//!
//! Those two bounds, and the reply's own cuts under `parcel.info-text`, are
//! process-global counters while this crate's lib tests run in parallel
//! threads, so a test that reads one by delta holds
//! `crate::parcels::limits_lock` — and so does every test that can raise one:
//! a raiser that does not lands inside another test's window between its two
//! readings and moves them. The reply builder's cut tests and the frame's
//! refusal-path tests are the raisers for these three ids.
//!
//! The maturity byte keeps its three sources distinct (open question 4). The
//! base byte runs the pin's whole chain: the handler captures
//! `data.RegionAccess = RegionInfo.AccessLevel` — `ConvertMaturityToAccessLevel`
//! of the stored maturity — at the miss, the HACK `RegionInfo` (2364-2369)
//! converts it back with `ConvertAccessLevelToMaturity`, and `SendParcelInfo`
//! converts it again before the bits are added: the `ForSale` flag sets
//! `1 << 7` and `IsGroupOwned` sets `0x04` (3847-3852). An implementation
//! that writes the stored maturity, or the access level, straight into the
//! byte differs from the pin at maturity 3 and above; [`reply_packet`] runs
//! each conversion as its own step so the difference is a test, not a comment.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use ferroan_diag::{
    Action, Hit, Kind, PARCEL_INFO_TEXT, REGION_PARCEL_INFO_CACHE, REGION_PARCEL_INFO_TEXT_BYTES,
    hit,
};
use ferroan_protocol::msgs;
use uuid::Uuid;

use super::Parcel;

/// The reply cache's entry lifetime: the handler asks for 30000 ms at both
/// the lookup (2301) and the insert (2339), and `ExpiringCacheOS` raises any
/// expire below its `m_expire` of 10000, so an entry lives 30 seconds from
/// the last touch.
pub const PARCEL_INFO_TTL: Duration = Duration::from_millis(30_000);

/// The purge cadence: `CheckTimer` arms a one-shot 10 s timer on the first
/// insert and `Purge` re-arms it while entries remain (`ExpiringCacheOS.cs`
/// 65-68, 101-144). The frame tick stands in for the timer, the way it does
/// for the appearance sends.
const PARCEL_INFO_PURGE_PERIOD: Duration = Duration::from_millis(10_000);

/// Entries the cache holds before a new insert is refused
/// (`region.parcel-info-cache`, docs/LIMITS.md). One entry is one parcel
/// id's snapshot. The cap is Ferroan's: the pin's cache is unbounded.
pub const PARCEL_INFO_CACHE_CAP: usize = 1_024;

/// The text bytes the cache's entries retain before an insert whose charge
/// would carry the retained total past it is refused
/// (`region.parcel-info-text-bytes`, docs/LIMITS.md). An entry's charge is
/// its snapshot's Name and Description UTF-8 lengths; a cached null charges
/// nothing. The bound is Ferroan's: the pin's entries hold a reference to
/// the live `LandData` (`LandManagementModule.cs` 55, 2321) and never
/// duplicate the text, while Ferroan's snapshot gives every requested id
/// its own clone — every synthetic point inside one parcel is its own key.
/// The viewer's own update packet carries at most 255 bytes of each string
/// (`parcel.update-text`), so the entry cap bounds viewer-written text at
/// 1,024 × 510 = 522,240 bytes; 1 MiB is the next power of two above twice
/// that figure, leaving the full-occupancy case room the way `event.bytes`
/// leaves the largest legitimate element room. Load-path text
/// (`region.parcel-bytes` and `oar.parcel-xml-bytes`, 64 MiB a region)
/// carries no per-entry bound, and this cap is what bounds what the cache
/// retains.
pub const PARCEL_INFO_CACHE_TEXT_CAP: u64 = 1_048_576;

/// `ParcelFlags.ForSale` (the probe recorded the enum's value at the pinned
/// OpenMetaverse): the flag whose bit sets the reply's `1 << 7`. Not the
/// reply's own bit — `ForSaleObjects` is a different flag at a different
/// value, and `SendParcelInfo` reads only `ForSale`.
const PARCEL_FOR_SALE: u32 = 4;

/// `Utils.StringToBytes(land.Name, 63)` (`LLClientView.cs` 3842): the text
/// room is 62 bytes and the NUL terminator the 63rd.
const NAME_MAX_WITH_NUL: usize = 63;

/// `Utils.StringToBytes(land.Description, 255)` (3843).
const DESC_MAX_WITH_NUL: usize = 255;

/// The reply's `SimName` field: `Variable 1` in the template
/// (`message_template.msg` 1176), so 254 text bytes and the NUL. The pin's
/// one-argument conversion has no cap of its own (3862) and the capture
/// records what that costs a name wider than the field; [`sim_name_field`]
/// carries the decision.
const SIM_NAME_MAX_WITH_NUL: usize = 255;

/// `Util.ConvertMaturityToAccessLevel` (`Util.cs` 2669-2687): 0 is 13 (PG),
/// 1 is 21 (Mature), 2 is 42 (Adult) and every other value is 0. The pin's
/// argument is the `uint` cast of the stored `int` maturity, so a negative
/// value becomes a huge `uint` and lands on the same 0 — the
/// `u32::try_from` failure carries that.
pub fn maturity_to_access(maturity: i32) -> u8 {
    match u32::try_from(maturity) {
        Ok(0) => 13,
        Ok(1) => 21,
        Ok(2) => 42,
        Ok(_) | Err(_) => 0,
    }
}

/// `Util.ConvertAccessLevelToMaturity` (`Util.cs` 2689-2697): an access level
/// of 13 or less is 0, 21 or less is 1, and everything above is 2. The pin's
/// return type is `uint`; the values are 0, 1 and 2.
pub fn access_to_maturity(access: u8) -> u32 {
    if access <= 13 {
        0
    } else if access <= 21 {
        1
    } else {
        2
    }
}

/// `DefaultDwellModule.GetDwell(LandData)` (`DwellModule.cs` 117-122):
/// `(int)land.Dwell`, which the handler assigns back to the float field
/// (2355) — so a fractional dwell is truncated permanently, on the live
/// `LandData` the cache entry holds and the store keeps until an edit
/// replaces it. The `.NET 10` cast the probe recorded saturates the way
/// Rust's `as i32` does: 12.7 is 12, NaN is 0, +inf is `i32::MAX` and -inf
/// is `i32::MIN`.
pub fn truncated_dwell(dwell: f32) -> f32 {
    (dwell as i32) as f32
}

/// The `LandData` fields `SendParcelInfo` reads, snapshotted at the miss.
///
/// The pin's cache holds the live `LandData` object, and an edit replaces
/// that object rather than mutating it (`UpdateLandObject` 265:
/// `land.LandData = newData`), so a cached entry goes stale exactly like this
/// snapshot does. The one mutation the send path performs on it — the dwell
/// truncation — is the entry's own write-back ([`ParcelInfoCache::set_dwell`]),
/// and on a miss the store's as well, the two being one object there.
#[derive(Debug, Clone)]
pub struct ParcelInfoLand {
    /// `LandData.OwnerID`.
    pub owner: Uuid,
    /// `LandData.Name`, the full stored text: the reply cuts it per send.
    pub name: String,
    /// `LandData.Description`, the full stored text.
    pub description: String,
    /// `LandData.Area`, which fills both `ActualArea` and `BillableArea`.
    pub area: i32,
    /// `LandData.Flags`, for the `ForSale` bit only.
    pub flags: u32,
    /// `LandData.IsGroupOwned`, for the `0x04` bit.
    pub group_owned: bool,
    /// `LandData.Dwell`, truncated on the first send (2355).
    pub dwell: f32,
    /// `LandData.SalePrice`.
    pub sale_price: i32,
    /// `LandData.AuctionID`, a `uint` the reply casts to `int`.
    pub auction: u32,
    /// `LandData.SnapshotID`.
    pub snapshot: Uuid,
    /// `LandData.UserLocation`, the store's `UserLocationX/Y/Z` columns.
    pub user_location: [f32; 3],
    /// `LandData.AABBMin` as `update_geometry` stored it.
    pub aabb_min: [f32; 3],
    /// `LandData.AABBMax` as `update_geometry` stored it.
    pub aabb_max: [f32; 3],
}

impl ParcelInfoLand {
    /// The snapshot of a stored parcel.
    pub fn from_parcel(parcel: &Parcel) -> Self {
        Self::assemble(parcel, parcel.name.clone(), parcel.description.clone())
    }

    /// The snapshot of a stored parcel for a send that is not cached — the
    /// refusal path's: the two text fields cut to the widths the reply's
    /// fields hold before the snapshot exists, so a refused request's copies
    /// do not scale with the stored text the bound refuses to retain. The
    /// wire result is unchanged: [`text_field`] cuts the same widths and the
    /// cut is idempotent, so the field bytes and the single truncation
    /// readout are what the full text produces.
    pub fn from_parcel_uncached(parcel: &Parcel) -> Self {
        Self::assemble(
            parcel,
            text_field_for_snapshot(&parcel.name, NAME_MAX_WITH_NUL),
            text_field_for_snapshot(&parcel.description, DESC_MAX_WITH_NUL),
        )
    }

    fn assemble(parcel: &Parcel, name: String, description: String) -> Self {
        Self {
            owner: parcel.owner,
            name,
            description,
            area: parcel.area,
            flags: parcel.flags,
            group_owned: parcel.group_owned,
            dwell: parcel.dwell,
            sale_price: parcel.sale_price,
            auction: parcel.auction,
            snapshot: parcel.snapshot,
            user_location: parcel.location,
            aabb_min: parcel.aabb_min,
            aabb_max: parcel.aabb_max,
        }
    }
}

/// One cache entry's payload: `ExtendedLandData` (`LandManagementModule.cs`
/// 53) — the land snapshot, the parsed id's handle and x/y, and the access
/// level captured at the miss. Nothing here identifies the map generation the
/// snapshot came from: the dwell write-back to the store runs on the miss,
/// where the frame holds that generation, and a cached send writes nothing
/// back, so an entry retains no parcel map of its own.
#[derive(Clone)]
pub struct ParcelInfoData {
    /// `ExtendedLandData.LandData`, the miss-time snapshot.
    pub land: ParcelInfoLand,
    /// `ExtendedLandData.RegionHandle`, the parsed handle.
    pub region_handle: u64,
    /// `ExtendedLandData.X`, the parsed x in metres.
    pub x: u32,
    /// `ExtendedLandData.Y`, the parsed y in metres.
    pub y: u32,
    /// `ExtendedLandData.RegionAccess`: `RegionInfo.AccessLevel` at the
    /// miss, which a later maturity change does not refresh.
    pub region_access: u8,
}

/// `ExpiringCacheOS`'s stored value: the payload — or the pin's cached null,
/// the lookup ran and found nothing — and the expiry the cache computed.
#[derive(Clone)]
pub struct ParcelInfoEntry {
    /// `None` is the cached null (2303, 2339): nothing is sent while the
    /// entry lives, and every request refreshes it.
    pub data: Option<ParcelInfoData>,
    /// `m_expireControl[key]`: the last touch plus [`PARCEL_INFO_TTL`].
    pub expires: Instant,
}

/// The text bytes one entry's snapshot retains: the Name and Description
/// UTF-8 lengths [`PARCEL_INFO_CACHE_TEXT_CAP`] bounds. A cached null
/// charges nothing. The sums saturate — two lengths cannot overflow a
/// `u64`, and the overflow-check leg must not turn that into a panic.
fn text_charge(data: Option<&ParcelInfoData>) -> u64 {
    match data {
        None => 0,
        Some(data) => text_charge_of(&data.land.name, &data.land.description),
    }
}

/// The same charge computed off a stored parcel's own Name and Description.
/// The handler's charge-before-copy decision asks it before any snapshot
/// exists: [`ParcelInfoCache::refusal`] runs on the parcel the lookup found,
/// so a refused insert's cache side allocates nothing.
pub fn parcel_text_charge(parcel: &Parcel) -> u64 {
    text_charge_of(&parcel.name, &parcel.description)
}

fn text_charge_of(name: &str, description: &str) -> u64 {
    u64::try_from(name.len())
        .unwrap_or(u64::MAX)
        .saturating_add(u64::try_from(description.len()).unwrap_or(u64::MAX))
}

/// Which bound an insert would hit, decided in [`ParcelInfoCache::insert`]'s
/// own order: the entry cap for a new key at the cap, then the text bound's
/// retained total. One source for the decision — the insert, the handler's
/// pre-copy query and the refusal's readout all run through it, so the three
/// can never disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParcelInfoRefusal {
    /// The entry cap: `want` is the entry count the refused insert would
    /// have made.
    EntryCap { want: u64 },
    /// The text bound: `total` is the retained bytes the refused insert
    /// would have carried.
    TextCap { total: u64 },
}

impl ParcelInfoRefusal {
    /// The refusal's readout: the same [`ferroan_diag::refuse`] call
    /// [`ParcelInfoCache::insert`] makes, under the bound's own id and the
    /// value [`ParcelInfoCache::refusal`] decided on.
    pub fn report(&self) {
        match self {
            ParcelInfoRefusal::EntryCap { want } => ferroan_diag::refuse(
                REGION_PARCEL_INFO_CACHE,
                Kind::Hard,
                PARCEL_INFO_CACHE_CAP as u64,
                *want,
                "parcel-info",
            ),
            ParcelInfoRefusal::TextCap { total } => ferroan_diag::refuse(
                REGION_PARCEL_INFO_TEXT_BYTES,
                Kind::Hard,
                PARCEL_INFO_CACHE_TEXT_CAP,
                *total,
                "parcel-info",
            ),
        }
    }
}

/// The `ParcelInfoRequest` reply cache, `m_parcelInfoCache`
/// (`LandManagementModule.cs` 99): `ExpiringCacheOS<UUID, ExtendedLandData>`
/// with a 10 s purge interval and no capacity. The frame thread owns it; no
/// lock and no timer thread, the purge riding the frame tick.
#[derive(Default)]
pub struct ParcelInfoCache {
    entries: HashMap<Uuid, ParcelInfoEntry>,
    /// The retained text bytes the entries charge ([`text_charge`]), kept
    /// current by insert, purge and clear so
    /// [`PARCEL_INFO_CACHE_TEXT_CAP`] bounds what the cache holds.
    text_bytes: u64,
    /// `CheckTimer`'s one-shot timer: when the next purge runs, or `None`
    /// while the timer is disposed — the cache empty, or never inserted into.
    purge_at: Option<Instant>,
}

impl ParcelInfoCache {
    /// `TryGetValue(parcelID, 30000, out data)` (`ExpiringCacheOS.cs`
    /// 296-323): a present key refreshes its expiry to now + 30 s whatever
    /// state it is in — the expiry is never tested here, so an entry past its
    /// expiry but before its purge still answers and lives another 30 s — and
    /// returns a copy of the entry. An absent key is `None` and refreshes
    /// nothing.
    pub fn get(&mut self, id: Uuid, now: Instant) -> Option<ParcelInfoEntry> {
        let entry = self.entries.get_mut(&id)?;
        entry.expires = now + PARCEL_INFO_TTL;
        Some(entry.clone())
    }

    /// `Add(parcelID, data, 30000)` (`ExpiringCacheOS.cs` 179-199) under
    /// Ferroan's two caps: a new key at the entry cap, or any insert whose
    /// charge would carry the retained text past
    /// [`PARCEL_INFO_CACHE_TEXT_CAP`], is refused with a readout and caches
    /// nothing, while the reply still goes out — the pin's cache never gates
    /// a reply. A stored key is the pin's overwrite, replacing the old
    /// entry's charge; an overwrite that would carry the total past the cap
    /// is refused and keeps the old entry. The handler's miss path only ever
    /// inserts an absent key — the lookup runs first, on the same frame
    /// thread — so the overwrite branch guards the invariant rather than a
    /// production path. The first insert arms the purge timer (`CheckTimer`
    /// arms it on every add, and it is disposed only while the cache is
    /// empty).
    pub fn insert(&mut self, id: Uuid, data: Option<ParcelInfoData>, now: Instant) {
        let charge = text_charge(data.as_ref());
        if let Some(refusal) = self.refusal(&id, charge) {
            refusal.report();
            return;
        }
        let total = self.total_if_inserted(&id, charge);
        self.text_bytes = total;
        self.entries.insert(
            id,
            ParcelInfoEntry {
                data,
                expires: now + PARCEL_INFO_TTL,
            },
        );
        if self.purge_at.is_none() {
            self.purge_at = Some(now + PARCEL_INFO_PURGE_PERIOD);
        }
    }

    /// The retained-text total the cache would hold after an insert of
    /// `charge` bytes under `id`: the stored key's own charge replaced, an
    /// absent key's added. One source for the commit inside [`insert`] and
    /// the text branch of [`refusal`], so the decision and the commit can
    /// never disagree.
    fn total_if_inserted(&self, id: &Uuid, charge: u64) -> u64 {
        match self.entries.get(id) {
            Some(old) => self
                .text_bytes
                .saturating_sub(text_charge(old.data.as_ref()))
                .saturating_add(charge),
            None => self.text_bytes.saturating_add(charge),
        }
    }

    /// The bound an insert of `charge` bytes under `id` would hit, or `None`
    /// when the insert would land: the entry cap first — a new key at the
    /// cap, which [`insert`] refuses before it looks at any text — then the
    /// text bound's total. The handler asks before it copies, so a refused
    /// insert's cache side builds no snapshot and no clone under either
    /// bound, and [`ParcelInfoRefusal::report`] rides the bound's own id.
    pub fn refusal(&self, id: &Uuid, charge: u64) -> Option<ParcelInfoRefusal> {
        if !self.entries.contains_key(id) && self.entries.len() >= PARCEL_INFO_CACHE_CAP {
            return Some(ParcelInfoRefusal::EntryCap {
                want: (self.entries.len() + 1) as u64,
            });
        }
        let total = self.total_if_inserted(id, charge);
        if total > PARCEL_INFO_CACHE_TEXT_CAP {
            return Some(ParcelInfoRefusal::TextCap { total });
        }
        None
    }

    /// The dwell write-back the pin's in-place `data.LandData.Dwell = ...`
    /// (2355) performs on the object the entry holds: the entry's snapshot
    /// takes the truncated value, so later cached sends serve it.
    pub fn set_dwell(&mut self, id: Uuid, dwell: f32) {
        if let Some(data) = &mut self
            .entries
            .get_mut(&id)
            .and_then(|entry| entry.data.as_mut())
        {
            data.land.dwell = dwell;
        }
    }

    /// `Purge` (`ExpiringCacheOS.cs` 101-144) at the frame tick's stand-in
    /// for its 10 s timer: entries whose expiry is strictly before now are
    /// removed (`expire > 0 && expire < now` — an expiry is always positive
    /// here), the timer re-arms 10 s later while entries remain, and it
    /// disposes when the cache empties, to be armed again by the next insert.
    pub fn purge(&mut self, now: Instant) {
        if !self.purge_at.is_some_and(|at| now >= at) {
            return;
        }
        let mut freed = 0u64;
        self.entries.retain(|_, entry| {
            if entry.expires >= now {
                true
            } else {
                freed = freed.saturating_add(text_charge(entry.data.as_ref()));
                false
            }
        });
        self.text_bytes = self.text_bytes.saturating_sub(freed);
        if self.entries.is_empty() {
            self.purge_at = None;
        } else {
            self.purge_at = Some(now + PARCEL_INFO_PURGE_PERIOD);
        }
    }

    /// The entry count, for the tests and the cap's readout.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// The retained text bytes the entries charge, for the tests and the
    /// cap's readout.
    pub fn text_bytes(&self) -> u64 {
        self.text_bytes
    }

    /// Whether the cache holds no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Empties the cache and disposes the timer, `Clear` (215-227). The
    /// handler never calls it; the tests use it between cases.
    #[cfg(test)]
    pub fn clear(&mut self) {
        self.entries.clear();
        self.text_bytes = 0;
        self.purge_at = None;
    }
}

/// Everything [`reply_packet`] reads: the requested id and the agent, the
/// parsed x/y, the land snapshot, and the send-time region inputs — the live
/// `RegionInfo` fields the pin's `new GridRegion(m_scene.RegionInfo)` copies
/// (2350), and the miss-time `data.RegionAccess`.
pub struct ParcelInfoInput<'a> {
    /// The requested parcel id. The reply echoes **this** id, not the land's
    /// own fake id: "we need to transfer the fake parcelID, not the one in
    /// landData, so the viewer can match it to the landmark" (2362-2363).
    pub parcel_id: Uuid,
    /// `reply.AgentData.AgentID = m_agentId` (3840): the requesting client.
    pub agent_id: Uuid,
    /// `data.X`, the parsed x in metres.
    pub x: u32,
    /// `data.Y`, the parsed y in metres.
    pub y: u32,
    /// `data.LandData`, the snapshot the fields are read from. Its dwell is
    /// the truncated one by the time the send path gets here (2352-2356).
    pub land: &'a ParcelInfoLand,
    /// `m_scene.RegionInfo.RegionName`, live at send time.
    pub sim_name: &'a str,
    /// The handle's world metres: `GridRegion.RegionLocX/Y` copies
    /// `RegionInfo.WorldLocX/Y` (`IGridService.cs` 286-287), which the
    /// handle packs (`RegionInfo.cs` 427-430). [`world_loc_of_handle`] is
    /// the split, shared with the send path that derives it.
    pub world_loc: [u32; 2],
    /// `data.RegionAccess`, captured at the miss.
    pub region_access: u8,
}

/// The world metres a region handle carries: the pin packs
/// `Util.UIntsToLong(WorldLocX, WorldLocY)` as `(X << 32) | Y` (`Util.cs`
/// 398-401) and `RegionInfo.RegionHandle` returns that packing (`RegionInfo.cs`
/// 427-430), so the high half is the world X and the low half the world Y.
/// The production send path (`send_parcel_info` in the frame) and the fixture
/// replay both derive [`ParcelInfoInput::world_loc`] through here, so the
/// replay checks the split against the recorded handle instead of restating
/// the assumption: the recorded handle's halves are asserted against the
/// case's own configured world locs, and the recorded datagram's `GlobalX/Y`
/// carry the high half's world metres.
pub fn world_loc_of_handle(handle: u64) -> [u32; 2] {
    [(handle >> 32) as u32, handle as u32]
}

/// `LLClientView.SendParcelInfo` (3836-3868), with the handler's HACK
/// `RegionInfo` (2364-2369) folded in.
///
/// The maturity byte's three sources stay distinct (open question 4): the
/// base runs the pin's chain — the HACK maturity is
/// `ConvertAccessLevelToMaturity` of the cached access level, `SendParcelInfo`
/// reads `RegionInfo.AccessLevel`, `ConvertMaturityToAccessLevel` of that
/// maturity, back through `ConvertAccessLevelToMaturity` — and the two bits
/// are added after it: `ForSale` sets `1 << 7` and `IsGroupOwned` sets
/// `0x04` (3847-3852).
pub fn reply_packet(input: &ParcelInfoInput) -> msgs::ParcelInfoReply {
    let mut reply = msgs::ParcelInfoReply::default();
    reply.agent_data.agent_id = input.agent_id;
    reply.data.parcel_id = input.parcel_id;
    reply.data.owner_id = input.land.owner;
    reply.data.name = name_field(&input.land.name);
    reply.data.desc = desc_field(&input.land.description);
    // 3844-3845: both area fields take the stored `LandData.Area`, and the
    // replay's byte-for-byte compare carries the number in each field. The
    // pin leaves its own question about the second assignment unanswered;
    // docs/found/Q701b.md records it and the source carries no marker.
    reply.data.actual_area = input.land.area;
    reply.data.billable_area = input.land.area;

    // The HACK RegionInfo (2364-2369): the maturity written into the fresh
    // RegionInfo is the inverse conversion of the cached access level, and
    // SendParcelInfo reads the RegionInfo's AccessLevel — the forward
    // conversion of that maturity — back through the inverse again.
    let hacked_maturity = access_to_maturity(input.region_access);
    let info_access = maturity_to_access(hacked_maturity as i32);
    let mut flags = access_to_maturity(info_access);
    if input.land.flags & PARCEL_FOR_SALE != 0 {
        flags |= 1 << 7;
    }
    if input.land.group_owned {
        flags |= 0x04;
    }
    reply.data.flags = flags as u8;

    // `land.UserLocation`, or the box's centre when it is zero (3855-3860).
    // `Vector3.IsZero` compares each component to zero, which treats -0.0 as
    // zero — the probe recorded it, and Rust's `==` does the same.
    let pos_z = if input.land.user_location == [0.0; 3] {
        (input.land.aabb_max[2] + input.land.aabb_min[2]) * 0.5
    } else {
        input.land.user_location[2]
    };
    // `info.RegionLocX + x` (3861-3862). The HACK RegionInfo round-trips the
    // world metre through the RegionLocX setter (`WorldLocX = value * 256`,
    // `RegionInfo.cs` 400) and getter (`WorldLocX / 256`, 399), which leaves
    // the world metre modulo 2^24, and the `uint` sum wraps before the float
    // assignment.
    reply.data.global_x = (input.world_loc[0] & 0x00ff_ffff).wrapping_add(input.x) as f32;
    reply.data.global_y = (input.world_loc[1] & 0x00ff_ffff).wrapping_add(input.y) as f32;
    reply.data.global_z = pos_z;
    reply.data.sim_name = sim_name_field(input.sim_name);
    reply.data.snapshot_id = input.land.snapshot;
    reply.data.dwell = input.land.dwell;
    reply.data.sale_price = input.land.sale_price;
    reply.data.auction_id = input.land.auction as i32;
    reply
}

/// `Utils.StringToBytes(land.Name, 63)` (3842).
fn name_field(text: &str) -> Vec<u8> {
    text_field(text, NAME_MAX_WITH_NUL)
}

/// `Utils.StringToBytes(land.Description, 255)` (3843).
fn desc_field(text: &str) -> Vec<u8> {
    text_field(text, DESC_MAX_WITH_NUL)
}

/// `Utils.StringToBytes(str, max)` — the two-argument overload the probe
/// recorded: the UTF-8 text cut on a character boundary at `max - 1` bytes, a
/// U+0000 ending the text before it is encoded, one NUL appended, and nothing
/// written for the empty text. The same conversion `create_update.rs` and
/// `descendents.rs` port at 255, reported under this packet's own limit id
/// (`parcel.info-text`).
///
/// A U+0000 reports too, as the field of the same rule in `region_info.rs`
/// does (TB298 records the reason): the text after it is dropped, and a name
/// carrying one is a typo rather than text a viewer depends on. For the name
/// and the description the stop is not a divergence — the two-argument
/// overload stops there as this does — and for the sim name it is, because the
/// one-argument overload counts the whole text and appends one NUL (TB354).
fn text_field(text: &str, max_with_nul: usize) -> Vec<u8> {
    let held = text_field_for_snapshot(text, max_with_nul);
    if held.is_empty() {
        return Vec::new();
    }
    let mut out = held.into_bytes();
    out.push(0);
    out
}

/// The text the field holds, without the field's NUL: [`text_field`]'s own
/// cut and stop with its own readout, as a `String` — the form the refusal
/// path's uncached snapshot keeps, so [`text_field`]'s cut of the same widths
/// over it is a silent no-op and the reply's bytes and the single truncation
/// report are what the full text produces.
fn text_field_for_snapshot(text: &str, max_with_nul: usize) -> String {
    if text.is_empty() {
        return String::new();
    }
    let room = max_with_nul - 1;
    let mut out = String::new();
    let mut cut = false;
    let mut stopped_at_nul = false;
    for ch in text.chars() {
        if ch == '\0' {
            stopped_at_nul = true;
            break;
        }
        let mut buf = [0u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        if out.len() + encoded.len() > room {
            cut = true;
            break;
        }
        out.push(ch);
    }
    if cut || stopped_at_nul {
        hit(&Hit {
            id: PARCEL_INFO_TEXT,
            kind: Kind::Hard,
            configured: max_with_nul as u64,
            observed: u64::try_from(text.len()).unwrap_or(u64::MAX),
            action: Action::Truncate,
            route: "parcel-info",
            agent_id: None,
        });
    }
    out
}

/// `Utils.StringToBytes(info.RegionName)` (`LLClientView.cs` 3862) — the
/// one-argument overload, which has no cap of its own. The capture records
/// what that costs a name wider than the field: a 300-character region name
/// goes out as all 301 bytes it produces under a length byte of 45, the
/// field's one-byte width truncating while the data does not, so a reader that
/// trusts the length takes the rest of the name for `SnapshotID`, `Dwell`,
/// `SalePrice` and `AuctionID` (`simname-long` in
/// `fixtures/parcel-info/observations.json`).
///
/// Ferroan cuts the field to the width the template gives it — 254 text bytes
/// and the NUL, on a character boundary — and reports the cut, which is the
/// decision TB298 records for the same library behaviour at
/// `RegionInfo.SimName` and what [`text_field`] already does for this reply's
/// name and description. A name within 254 bytes and free of U+0000 encodes
/// exactly as the pin does; for the wider name the replay compares the two
/// forms field by field rather than pretending they agree.
fn sim_name_field(text: &str) -> Vec<u8> {
    text_field(text, SIM_NAME_MAX_WITH_NUL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    fn land() -> ParcelInfoLand {
        ParcelInfoLand {
            owner: Uuid::from_bytes([1; 16]),
            name: "Home".into(),
            description: String::new(),
            area: 1024,
            flags: 0,
            group_owned: false,
            dwell: 1.5,
            sale_price: 0,
            auction: 0,
            snapshot: Uuid::from_bytes([2; 16]),
            user_location: [8.0, 8.0, 3.0],
            aabb_min: [0.0, 0.0, -1.0],
            aabb_max: [32.0, 32.0, 7.0],
        }
    }

    fn input<'a>(land: &'a ParcelInfoLand, region_access: u8) -> ParcelInfoInput<'a> {
        ParcelInfoInput {
            parcel_id: Uuid::from_bytes([3; 16]),
            agent_id: Uuid::from_bytes([4; 16]),
            x: 300,
            y: 64,
            land,
            sim_name: "Test Region",
            world_loc: [1024, 2048],
            region_access,
        }
    }

    /// The base byte runs the pin's whole chain: the stored maturity's access
    /// level, converted back at the HACK RegionInfo, converted forward again
    /// for `RegionInfo.AccessLevel`, and converted back once more in
    /// `SendParcelInfo`. A stored maturity outside 0-2 lands on 0, and a
    /// negative one lands on 0 too because the `uint` cast has no arm for it.
    #[test]
    fn the_base_byte_runs_the_whole_chain() {
        for (maturity, expected) in [(0, 0u8), (1, 1), (2, 2), (3, 0), (99, 0), (-1, 0)] {
            let land = land();
            // The frame captures sim_access() at the miss.
            let region_access = maturity_to_access(maturity);
            let reply = reply_packet(&input(&land, region_access));
            assert_eq!(reply.data.flags, expected, "maturity {maturity}");
        }
    }

    /// The two bits are added after the chain and are distinct from it:
    /// `ForSale` sets `1 << 7`, group-owned sets `0x04`, and neither touches
    /// the base. An implementation that wrote the base from the stored
    /// maturity, or confused `ForSale` with the reply's own `0x80` bit's
    /// meaning, differs here.
    #[test]
    fn the_forsale_and_group_bits_or_in_after_the_chain() {
        for (flags, group_owned, expected) in [
            (0u32, false, 1u8),             // base only, maturity 1
            (PARCEL_FOR_SALE, false, 0x81), // ForSale bit
            (0, true, 0x05),                // group-owned bit
            (PARCEL_FOR_SALE, true, 0x85),  // both
        ] {
            let mut land = land();
            land.flags = flags;
            land.group_owned = group_owned;
            let reply = reply_packet(&input(&land, maturity_to_access(1)));
            assert_eq!(
                reply.data.flags, expected,
                "flags {flags:#x} group {group_owned}"
            );
        }
        // Maturity 3 with both bits: the base is 0, the bits still ride.
        let mut land = land();
        land.flags = PARCEL_FOR_SALE;
        land.group_owned = true;
        let reply = reply_packet(&input(&land, maturity_to_access(3)));
        assert_eq!(reply.data.flags, 0x84);
    }

    /// The name cut at 62 bytes and the description cut at 254, on character
    /// boundaries, stopping at the first NUL and appending one. The ASCII
    /// shapes are asserted here and the wide ones against the recording: each
    /// wide case's stored text goes through [`reply_packet`] and the field is
    /// compared with the one its own recorded datagram carries.
    #[test]
    fn the_name_and_desc_cuts_match_the_probe() {
        // A raiser of `parcel.info-text`: the lock is the module doc's, so
        // the delta readings elsewhere in this binary stay exact.
        let _limits = crate::parcels::limits_lock();
        let mut land = land();
        land.name = "d".repeat(300);
        land.description = "d".repeat(300);
        let reply = reply_packet(&input(&land, 13));
        assert_eq!(reply.data.name.len(), 63);
        assert!(reply.data.name.iter().take(62).all(|b| *b == b'd'));
        assert_eq!(reply.data.name[62], 0);
        assert_eq!(reply.data.desc.len(), 255);
        assert!(reply.data.desc.iter().take(254).all(|b| *b == b'd'));
        assert_eq!(reply.data.desc[254], 0);

        // A NUL ends the text before the cap.
        land.name = "ab\0cd".into();
        let reply = reply_packet(&input(&land, 13));
        assert_eq!(reply.data.name, vec![b'a', b'b', 0]);
        // The empty text writes nothing.
        land.name = String::new();
        let reply = reply_packet(&input(&land, 13));
        assert!(reply.data.name.is_empty());
        // The wide text takes its expectation from the recording: the case's
        // own stored text in, the field the pin wrote out. `name-straddle` is
        // the sharp one — 30 three-byte characters in a 62-byte room hold 20 of
        // them and leave two bytes unused, which tells a cut on a character
        // boundary (61 bytes here) from a byte cut landing inside one (63) and
        // from a count of characters (91).
        for id in ["name-wide", "name-straddle", "desc-wide", "desc-straddle"] {
            let (recorded_land, recorded) = recorded_case(id);
            let reply = reply_packet(&input(&recorded_land, 13));
            assert_eq!(reply.data.name, recorded.data.name, "case {id}");
            assert_eq!(reply.data.desc, recorded.data.desc, "case {id}");
        }
    }

    /// The sim name: the pin's one-argument conversion has no cap, and the
    /// capture records the wider name going out under a length byte that
    /// truncates (TB298's shape at this call site). Ferroan cuts the field to
    /// the width the template gives it, stops at a U+0000 as the name and
    /// description do, and writes nothing for the empty text; a name inside
    /// the width and free of a NUL is the one case that encodes exactly as the
    /// pin does.
    #[test]
    fn the_sim_name_field_is_cut_at_the_width_the_field_holds() {
        // A raiser of `parcel.info-text`, as above.
        let _limits = crate::parcels::limits_lock();
        assert_eq!(sim_name_field("abc"), vec![b'a', b'b', b'c', 0]);
        assert!(sim_name_field("").is_empty());
        // A NUL ends the text; the one-argument overload zero-fills past it.
        assert_eq!(sim_name_field("ab\0cd"), vec![b'a', b'b', 0]);
        assert!(sim_name_field("\0abc").is_empty());
        // 254 text bytes and the NUL — the captured name's own shape.
        let long = sim_name_field(&"R".repeat(300));
        assert_eq!(long.len(), SIM_NAME_MAX_WITH_NUL);
        assert!(long.iter().take(254).all(|b| *b == b'R'));
        assert_eq!(long[254], 0);
        // A character that would cross the boundary stays out whole: 127
        // two-byte characters fill the 254-byte room. The recorded
        // `simname-wide` case carries the same text and the pin's 401 bytes of
        // it go out under a length byte of 145 (TB354), so the two forms cannot
        // be compared whole; what they share is this prefix, and the replay's
        // `the_cut_sim_name_field` compares them field by field.
        let wide = sim_name_field(&"é".repeat(200));
        assert_eq!(wide.len(), SIM_NAME_MAX_WITH_NUL);
        let mut expected = Vec::new();
        for _ in 0..127 {
            expected.extend_from_slice(&[0xc3, 0xa9]);
        }
        expected.push(0);
        assert_eq!(wide, expected);
        let (_, recorded) = recorded_case("simname-wide");
        assert_eq!(
            wide[..recorded.data.sim_name.len()],
            recorded.data.sim_name[..],
            "the prefix the recording's own length byte reaches"
        );
    }

    /// `GlobalX/Y`: the world metre plus the parsed x/y, with the HACK
    /// RegionInfo's `*256 / 256` round-trip leaving the world metre modulo
    /// 2^24. The float conversion rounds to nearest, as the pin's does.
    #[test]
    fn the_global_fields_follow_the_round_trip() {
        let land = land();
        let reply = reply_packet(&input(&land, 13));
        assert_eq!(reply.data.global_x, 1324.0);
        assert_eq!(reply.data.global_y, 2112.0);

        // A world metre past 2^24 comes back modulo 2^24 through the
        // round-trip: 2^24 + 5 is 5.
        let mut wide = input(&land, 13);
        wide.world_loc = [(1 << 24) + 5, 7];
        let reply = reply_packet(&wide);
        assert_eq!(reply.data.global_x, 305.0);
        assert_eq!(reply.data.global_y, 71.0);
    }

    /// `GlobalZ`: the user location's Z, or the box's centre Z when the
    /// location is zero — and -0.0 counts as zero, as `Vector3.IsZero` does.
    #[test]
    fn the_global_z_falls_back_to_the_box_centre() {
        let mut land = land();
        let reply = reply_packet(&input(&land, 13));
        assert_eq!(reply.data.global_z, 3.0);

        land.user_location = [0.0; 3];
        let reply = reply_packet(&input(&land, 13));
        assert_eq!(reply.data.global_z, 3.0); // (-1.0 + 7.0) * 0.5

        land.user_location = [-0.0, -0.0, -0.0];
        let reply = reply_packet(&input(&land, 13));
        assert_eq!(reply.data.global_z, 3.0);
    }

    /// The auction id is the `uint` cast to `int`: 4294967295 is -1, as the
    /// probe recorded and the pin's `(int)land.AuctionID` (3865) does.
    #[test]
    fn the_auction_id_wraps_like_the_cast() {
        let mut land = land();
        land.auction = u32::MAX;
        let reply = reply_packet(&input(&land, 13));
        assert_eq!(reply.data.auction_id, -1);
    }

    /// The reply echoes the requested id and the agent, and the land's other
    /// fields ride as the pin assigns them.
    #[test]
    fn the_reply_carries_the_requested_id_and_the_land_fields() {
        let mut land = land();
        land.sale_price = 500;
        let parcel_id = Uuid::from_bytes([9; 16]);
        let agent_id = Uuid::from_bytes([7; 16]);
        let mut inp = input(&land, 42);
        inp.parcel_id = parcel_id;
        inp.agent_id = agent_id;
        let reply = reply_packet(&inp);
        assert_eq!(reply.agent_data.agent_id, agent_id);
        assert_eq!(reply.data.parcel_id, parcel_id);
        assert_eq!(reply.data.owner_id, land.owner);
        assert_eq!(reply.data.snapshot_id, land.snapshot);
        assert_eq!(reply.data.actual_area, 1024);
        assert_eq!(reply.data.billable_area, 1024);
        assert_eq!(reply.data.sale_price, 500);
        assert_eq!(reply.data.sim_name, b"Test Region\0".to_vec());
    }

    /// `truncated_dwell` saturates the way the `.NET 10` cast does.
    #[test]
    fn the_dwell_truncation_saturates_like_the_cast() {
        assert_eq!(truncated_dwell(12.7), 12.0);
        assert_eq!(truncated_dwell(-12.7), -12.0);
        assert_eq!(truncated_dwell(12.0), 12.0);
        assert_eq!(truncated_dwell(f32::NAN), 0.0);
        assert_eq!(truncated_dwell(f32::INFINITY), i32::MAX as f32);
        assert_eq!(truncated_dwell(f32::NEG_INFINITY), i32::MIN as f32);
        assert_eq!(truncated_dwell(1e30), i32::MAX as f32);
    }

    fn data(id: u8) -> ParcelInfoData {
        ParcelInfoData {
            land: land(),
            region_handle: 0x0400_0000_0800,
            x: 300,
            y: 64,
            region_access: maturity_to_access(id as i32),
        }
    }

    /// An entry snapshot carrying the given text lengths: the name is
    /// `name_len` ASCII bytes and the description `desc_len`, so the bytes
    /// the cache retains for it are their sum.
    fn data_with(name_len: usize, desc_len: usize) -> ParcelInfoData {
        let mut land = land();
        land.name = "n".repeat(name_len);
        land.description = "d".repeat(desc_len);
        ParcelInfoData {
            land,
            region_handle: 0x0400_0000_0800,
            x: 300,
            y: 64,
            region_access: 13,
        }
    }

    /// A distinct cache key per index, for the cap test.
    fn key(i: usize) -> Uuid {
        let mut bytes = [0u8; 16];
        bytes[0..8].copy_from_slice(&(i as u64).to_le_bytes());
        Uuid::from_bytes(bytes)
    }

    /// A present key refreshes its expiry whatever state it is in, and an
    /// entry past its expiry but before its purge still answers — the
    /// `TryGetValue` rule the handler relies on for the sliding 30 s.
    #[test]
    fn a_lookup_refreshes_and_never_tests_the_expiry() {
        let mut cache = ParcelInfoCache::default();
        let id = Uuid::from_bytes([5; 16]);
        let t0 = Instant::now();
        cache.insert(id, Some(data(1)), t0);
        assert_eq!(cache.len(), 1);

        // Past the expiry, before any purge: still a hit, refreshed.
        let late = t0 + PARCEL_INFO_TTL + Duration::from_millis(1);
        let entry = cache.get(id, late).expect("an expired entry still answers");
        assert!(entry.data.is_some());
        assert_eq!(entry.expires, late + PARCEL_INFO_TTL);

        // An absent key is a miss and refreshes nothing.
        assert!(cache.get(Uuid::from_bytes([6; 16]), late).is_none());
    }

    /// The cached null: a `None` payload answers nothing and still refreshes,
    /// exactly like the pin's `data = null` entry.
    #[test]
    fn the_cached_null_answers_nothing() {
        let mut cache = ParcelInfoCache::default();
        let id = Uuid::from_bytes([5; 16]);
        let t0 = Instant::now();
        cache.insert(id, None, t0);
        let entry = cache.get(id, t0).expect("the null entry is present");
        assert!(entry.data.is_none());
        assert_eq!(cache.len(), 1);
    }

    /// The purge removes expiries strictly before now and keeps an entry
    /// expiring exactly at it — `expire > 0 && expire < now` (127-131).
    #[test]
    fn the_purge_is_strict_and_reatms() {
        let mut cache = ParcelInfoCache::default();
        let t0 = Instant::now();
        let first = Uuid::from_bytes([5; 16]);
        let second = Uuid::from_bytes([6; 16]);
        cache.insert(first, Some(data(1)), t0);
        // The second entry expires a second later.
        cache.insert(second, Some(data(1)), t0 + Duration::from_secs(1));
        assert_eq!(cache.len(), 2);

        // Before the purge period: nothing runs.
        cache.purge(t0 + Duration::from_secs(5));
        assert_eq!(cache.len(), 2);

        // At the first expiry plus one millisecond: the first entry (expiry
        // t0+30s) is still past its purge... the purge at t0+10s+1ms removes
        // nothing because both expiries are later; step to each expiry.
        cache.purge(t0 + PARCEL_INFO_PURGE_PERIOD + Duration::from_millis(1));
        assert_eq!(cache.len(), 2, "neither expiry has passed");

        // Past the first expiry: it goes, the timer re-arms, the second stays.
        let past_first = t0 + PARCEL_INFO_TTL + Duration::from_millis(1);
        cache.purge(past_first);
        assert_eq!(cache.len(), 1);
        assert!(cache.get(second, past_first).is_some());

        // An entry expiring exactly at the purge moment stays (strict).
        let mut cache2 = ParcelInfoCache::default();
        let exact = Uuid::from_bytes([7; 16]);
        cache2.insert(exact, Some(data(1)), t0);
        cache2.purge(t0 + PARCEL_INFO_TTL);
        assert_eq!(cache2.len(), 1, "expire < now is strict");

        // When the last entry goes, the timer disposes; a later insert arms
        // it again.
        cache.purge(past_first + PARCEL_INFO_TTL + Duration::from_secs(1));
        assert!(cache.is_empty());
        cache.insert(Uuid::from_bytes([8; 16]), Some(data(1)), past_first);
        cache.purge(past_first + PARCEL_INFO_PURGE_PERIOD - Duration::from_millis(1));
        assert_eq!(cache.len(), 1, "the re-armed timer waits its period");
    }

    /// The cap: a new key at the cap is refused and caches nothing while an
    /// existing key overwrites, and the purge frees room first.
    #[test]
    fn the_cap_refuses_a_new_key_and_frees_room_first() {
        // The bound docs/LIMITS.md documents, as a literal: every assertion
        // below builds its inputs from the constant, so they hold at whatever
        // value the constant takes and cannot kill a change to it.
        assert_eq!(PARCEL_INFO_CACHE_CAP, 1_024);
        let mut cache = ParcelInfoCache::default();
        let t0 = Instant::now();
        for i in 0..PARCEL_INFO_CACHE_CAP {
            cache.insert(key(i), Some(data(1)), t0);
        }
        assert_eq!(cache.len(), PARCEL_INFO_CACHE_CAP);
        // A new key at the cap is refused.
        cache.insert(key(PARCEL_INFO_CACHE_CAP), Some(data(1)), t0);
        assert_eq!(cache.len(), PARCEL_INFO_CACHE_CAP);
        // An existing key overwrites.
        cache.insert(key(0), Some(data(2)), t0);
        assert_eq!(cache.len(), PARCEL_INFO_CACHE_CAP);

        // Past every expiry, the purge frees the room and the insert lands.
        let later = t0 + PARCEL_INFO_TTL + Duration::from_secs(1);
        cache.purge(later);
        assert_eq!(cache.len(), 0);
        cache.insert(key(PARCEL_INFO_CACHE_CAP), Some(data(1)), later);
        assert_eq!(cache.len(), 1);
    }

    /// The text bound docs/LIMITS.md documents, as a literal beside the
    /// derived inputs: the assertions build their sizes from the constant, so
    /// they hold at whatever value the constant takes and cannot kill a
    /// change to it — the literal is what kills it, the way the entry cap
    /// test above does for its own.
    #[test]
    fn the_text_cap_refuses_an_insert_that_would_pass_it() {
        assert_eq!(PARCEL_INFO_CACHE_TEXT_CAP, 1_048_576);
        let mut cache = ParcelInfoCache::default();
        let t0 = Instant::now();
        // An 11-byte name over a 2,048-byte description: a 2,059-byte charge
        // per entry, so the cap admits CAP / 2,059 = 509 of them — under the
        // entry cap, which never fires here.
        let charge = 11u64 + 2_048;
        let admitted = (PARCEL_INFO_CACHE_TEXT_CAP / charge) as usize;
        assert_eq!(admitted, 509);
        for i in 0..admitted {
            cache.insert(key(i), Some(data_with(11, 2_048)), t0);
        }
        assert_eq!(cache.len(), admitted);
        assert_eq!(cache.text_bytes(), (admitted as u64) * charge);

        // One more would carry the total past the cap: refused, reported
        // under its own id, and nothing stored.
        let _limits = crate::parcels::limits_lock();
        let before = crate::parcels::limit_hits("region.parcel-info-text-bytes", "refuse");
        cache.insert(key(admitted), Some(data_with(11, 2_048)), t0);
        assert_eq!(cache.len(), admitted, "the refused entry is not stored");
        assert_eq!(cache.text_bytes(), (admitted as u64) * charge);
        assert_eq!(
            crate::parcels::limit_hits("region.parcel-info-text-bytes", "refuse"),
            before + 1,
            "the refusal reports under its own id"
        );

        // A null charges nothing and still caches at a full text total.
        cache.insert(key(admitted), None, t0);
        assert_eq!(cache.len(), admitted + 1);
        assert_eq!(cache.text_bytes(), (admitted as u64) * charge);

        // An overwrite that shrinks lands and frees the difference; one that
        // would carry the total past the cap is refused and keeps the old
        // entry's text and charge.
        cache.insert(key(0), Some(data_with(4, 0)), t0);
        let shrunk = (admitted as u64) * charge - charge + 4;
        assert_eq!(cache.text_bytes(), shrunk);
        let room = PARCEL_INFO_CACHE_TEXT_CAP - shrunk;
        let grow_to = usize::try_from(room + charge + 1).expect("the test's arithmetic");
        cache.insert(key(1), Some(data_with(11, grow_to - 11)), t0);
        assert_eq!(
            cache.text_bytes(),
            shrunk,
            "the refused overwrite keeps the old entry"
        );
        assert_eq!(cache.len(), admitted + 1);

        // Past every expiry the purge frees the charge with the entries, and
        // the inserts land again.
        let later = t0 + PARCEL_INFO_TTL + Duration::from_secs(1);
        cache.purge(later);
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.text_bytes(), 0);
        cache.insert(key(admitted + 1), Some(data_with(11, 2_048)), later);
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.text_bytes(), charge);
    }

    /// The refusal path's uncached snapshot answers the same bytes and the
    /// same single readout as the full-text snapshot (the self-review's
    /// pass-14 check-2 finding): the two text fields cut to the reply's own
    /// field widths before the snapshot exists — a name stopping at its
    /// U+0000, a description cut on a character boundary inside its room —
    /// and the reply then cuts the same widths over either, silently off the
    /// cut one. The temporary VmHWM probe recorded in docs/found/Q701b.md
    /// measures what the cut removes: the refusal's reply-side transient at
    /// a 64 MiB description, 127 MiB before the cut and none after it.
    #[test]
    fn the_uncached_snapshot_answers_the_same_bytes() {
        let owner = Uuid::from_u128(7011);
        let map = crate::parcels::ParcelMap::test_cover(owner, 0);
        let mut parcel = map.parcels()[0].clone();
        parcel.name = "ab\0cd".into();
        parcel.description = "é".repeat(200) + "tail";
        let _limits = crate::parcels::limits_lock();
        let before = crate::parcels::limit_hits("parcel.info-text", "truncate");

        // The full snapshot carries the stored text and reports nothing; the
        // uncached one holds the field's text — the name stopped at its U+0000,
        // the description cut at the 254-byte room on a character boundary —
        // and reports the two cuts.
        let full = ParcelInfoLand::from_parcel(&parcel);
        assert_eq!(full.name, parcel.name);
        let cut = ParcelInfoLand::from_parcel_uncached(&parcel);
        assert_eq!(cut.name, "ab", "the name stops at its U+0000");
        assert_eq!(cut.description.len(), 254, "the description's room");
        assert_eq!(
            cut.description.chars().count(),
            127,
            "cut on a character boundary"
        );
        assert_eq!(
            crate::parcels::limit_hits("parcel.info-text", "truncate"),
            before + 2,
            "the uncached snapshot reports the two cuts it makes"
        );

        // The reply's whole value is identical off either snapshot, and the
        // reply over the cut one stays silent: the second cut is a no-op.
        let world = world_loc_of_handle((1024u64 << 32) | 2048);
        let input_full = ParcelInfoInput {
            parcel_id: Uuid::from_u128(7012),
            agent_id: Uuid::from_u128(7013),
            x: 100,
            y: 100,
            land: &full,
            sim_name: "Test Region",
            world_loc: world,
            region_access: 0,
        };
        let reply_full = reply_packet(&input_full);
        assert_eq!(
            crate::parcels::limit_hits("parcel.info-text", "truncate"),
            before + 4,
            "the full snapshot's reply reports the two cuts again"
        );
        let input_cut = ParcelInfoInput {
            parcel_id: Uuid::from_u128(7012),
            agent_id: Uuid::from_u128(7013),
            x: 100,
            y: 100,
            land: &cut,
            sim_name: "Test Region",
            world_loc: world,
            region_access: 0,
        };
        let reply_cut = reply_packet(&input_cut);
        assert_eq!(reply_cut, reply_full, "the same bytes off either snapshot");
        assert_eq!(
            crate::parcels::limit_hits("parcel.info-text", "truncate"),
            before + 4,
            "the reply over the cut snapshot stays silent"
        );
        assert_eq!(
            reply_cut.data.name,
            b"ab\0".to_vec(),
            "the name field carries the stop"
        );
        assert_eq!(reply_cut.data.desc.len(), 255, "the cut description field");
    }

    /// The handler's pre-refusal query is the insert's own decision, asked
    /// before the copies: on both bounds the query answers what the insert
    /// would do — including an overwrite whose total lands exactly on the
    /// cap, which the bound admits (it refuses past it, not at it), and the
    /// entry cap's turn first for a new key at the cap, under its own
    /// readout, with an overwrite at the cap left to the text decision. (The
    /// self-review's check-2 findings: the refused insert's cache side must
    /// allocate nothing under either bound, which only holds if the query
    /// never misanswers.)
    #[test]
    fn the_text_cap_query_agrees_with_the_insert() {
        assert_eq!(PARCEL_INFO_CACHE_TEXT_CAP, 1_048_576);
        let _limits = crate::parcels::limits_lock();
        let t0 = Instant::now();
        let mut cache = ParcelInfoCache::default();
        let charge = 11u64 + 2_048;
        let admitted = (PARCEL_INFO_CACHE_TEXT_CAP / charge) as usize;
        assert_eq!(admitted, 509);

        // An absent key under the cap: the query admits it and the insert
        // caches it.
        assert!(cache.refusal(&key(0), charge).is_none());
        cache.insert(key(0), Some(data_with(11, 2_048)), t0);
        assert_eq!(cache.len(), 1);
        for i in 1..admitted {
            assert!(
                cache.refusal(&key(i), charge).is_none(),
                "the query admits {i} under the bound"
            );
            cache.insert(key(i), Some(data_with(11, 2_048)), t0);
        }
        assert_eq!(cache.len(), admitted);
        assert_eq!(cache.text_bytes(), (admitted as u64) * charge);

        // The 510th at the full total: the query refuses before any copy
        // with the total it would have carried, the report reads out once
        // and caches nothing, and the insert — asked the same question with
        // the same value — refuses identically.
        let text_before = crate::parcels::limit_hits("region.parcel-info-text-bytes", "refuse");
        assert_eq!(
            cache.refusal(&key(admitted), charge),
            Some(ParcelInfoRefusal::TextCap {
                total: (admitted as u64 + 1) * charge
            }),
            "the query refuses with the total the insert would have carried"
        );
        if let Some(refusal) = cache.refusal(&key(admitted), charge) {
            refusal.report();
        }
        assert_eq!(cache.len(), admitted, "the report caches nothing");
        assert_eq!(cache.text_bytes(), (admitted as u64) * charge);
        assert_eq!(
            crate::parcels::limit_hits("region.parcel-info-text-bytes", "refuse"),
            text_before + 1,
            "the note reports once"
        );
        cache.insert(key(admitted), Some(data_with(11, 2_048)), t0);
        assert_eq!(cache.len(), admitted, "the insert refuses too");
        assert_eq!(
            crate::parcels::limit_hits("region.parcel-info-text-bytes", "refuse"),
            text_before + 2,
            "and reports its own"
        );

        // The overwrite branch: a shrink lands, an overwrite whose total
        // lands exactly on the cap lands, and one past the cap is refused
        // by all three doors — query, note and insert — keeping the old
        // entry's text and charge.
        cache.insert(key(0), Some(data_with(4, 0)), t0);
        let shrunk = cache.text_bytes();
        assert_eq!(shrunk, (admitted as u64) * charge - charge + 4);
        let room = PARCEL_INFO_CACHE_TEXT_CAP - shrunk;
        let to_cap = room + charge;
        assert!(
            cache.refusal(&key(1), to_cap).is_none(),
            "the cap-exact overwrite is admitted"
        );
        cache.insert(
            key(1),
            Some(data_with(
                11,
                usize::try_from(to_cap - 11).expect("the test's arithmetic"),
            )),
            t0,
        );
        assert_eq!(
            cache.text_bytes(),
            PARCEL_INFO_CACHE_TEXT_CAP,
            "the total sits exactly on the cap"
        );
        let over_cap = to_cap + 1;
        assert_eq!(
            cache.refusal(&key(1), over_cap),
            Some(ParcelInfoRefusal::TextCap {
                total: PARCEL_INFO_CACHE_TEXT_CAP + 1
            }),
            "one past the cap is refused with the total"
        );
        if let Some(refusal) = cache.refusal(&key(1), over_cap) {
            refusal.report();
        }
        assert_eq!(
            cache.text_bytes(),
            PARCEL_INFO_CACHE_TEXT_CAP,
            "the report keeps the old entry"
        );
        assert_eq!(cache.len(), admitted);
        cache.insert(
            key(1),
            Some(data_with(
                11,
                usize::try_from(over_cap - 11).expect("the test's arithmetic"),
            )),
            t0,
        );
        assert_eq!(
            cache.text_bytes(),
            PARCEL_INFO_CACHE_TEXT_CAP,
            "the insert keeps the old entry"
        );
        assert!(cache.get(key(1), t0).is_some(), "the entry still stands");

        // The entry cap answers first and only for a new key: at the cap the
        // combined decision answers the entry cap even for a charge past the
        // text bound, in the insert's own order, and the insert — asked the
        // same question — refuses under the entry cap's own id. An overwrite
        // at the cap is not the entry cap's: the stored key's entry stands,
        // so the text decision answers.
        let mut full = ParcelInfoCache::default();
        for i in 0..PARCEL_INFO_CACHE_CAP {
            full.insert(key(i), None, t0);
        }
        assert_eq!(full.len(), PARCEL_INFO_CACHE_CAP);
        let entry_before = crate::parcels::limit_hits("region.parcel-info-cache", "refuse");
        let text_at_cap = crate::parcels::limit_hits("region.parcel-info-text-bytes", "refuse");
        assert_eq!(
            full.refusal(&key(PARCEL_INFO_CACHE_CAP), PARCEL_INFO_CACHE_TEXT_CAP * 2),
            Some(ParcelInfoRefusal::EntryCap {
                want: (PARCEL_INFO_CACHE_CAP + 1) as u64
            }),
            "the entry cap's ordering is the insert's"
        );
        if let Some(refusal) =
            full.refusal(&key(PARCEL_INFO_CACHE_CAP), PARCEL_INFO_CACHE_TEXT_CAP * 2)
        {
            refusal.report();
        }
        assert_eq!(
            crate::parcels::limit_hits("region.parcel-info-cache", "refuse"),
            entry_before + 1,
            "the report rides the entry cap's id"
        );
        assert_eq!(
            crate::parcels::limit_hits("region.parcel-info-text-bytes", "refuse"),
            text_at_cap,
            "and not the text id"
        );
        full.insert(key(PARCEL_INFO_CACHE_CAP), Some(data_with(11, 2_048)), t0);
        assert_eq!(
            full.len(),
            PARCEL_INFO_CACHE_CAP,
            "the insert refuses at the entry cap"
        );
        assert_eq!(
            crate::parcels::limit_hits("region.parcel-info-cache", "refuse"),
            entry_before + 2,
            "and reports its own on the insert"
        );
        assert!(
            full.refusal(&key(0), 11 + 2_048).is_none(),
            "an overwrite at the cap is left to the text decision"
        );
        full.insert(key(0), Some(data_with(11, 2_048)), t0);
        assert_eq!(
            full.len(),
            PARCEL_INFO_CACHE_CAP,
            "the overwrite lands without growing the count"
        );
        assert_eq!(
            full.text_bytes(),
            11 + 2_048,
            "the overwrite's charge stands"
        );
    }

    /// The 30 seconds, tied to the recording rather than to itself: every
    /// fresh entry the fixture records expires 30000 ms past the cache's
    /// clock, and the replay reads that number instead of producing it, so a
    /// TTL moved here would pass every other test in the module. The two
    /// past-due entries record the harness's sentinel and are apart.
    #[test]
    fn the_ttl_is_the_thirty_seconds_the_recording_records() {
        let fixture = fixture();
        let mut seen = 0;
        for row in &fixture.cases {
            for (index, step) in row.observed.steps.iter().enumerate() {
                let Some(ms) = step.cache.as_ref().and_then(|cache| cache.expire_after_ms) else {
                    continue;
                };
                if ms <= 0 {
                    continue;
                }
                assert_eq!(
                    PARCEL_INFO_TTL,
                    Duration::from_millis(ms as u64),
                    "case {} step {index}",
                    row.input.id
                );
                seen += 1;
            }
        }
        // 41 recorded expiries across the 38 cases, the 2 sentinels apart.
        assert!(seen >= 41, "only {seen} recorded expiries");
    }

    /// `set_dwell` writes the truncated value into the entry's snapshot, the
    /// cache-side half of the pin's in-place mutation.
    #[test]
    fn set_dwell_updates_the_snapshot() {
        let mut cache = ParcelInfoCache::default();
        let id = Uuid::from_bytes([5; 16]);
        let t0 = Instant::now();
        cache.insert(id, Some(data(1)), t0);
        cache.set_dwell(id, 12.0);
        let entry = cache.get(id, t0).expect("present");
        assert_eq!(entry.data.expect("payload").land.dwell, 12.0);
        // A null entry ignores the write.
        cache.insert(Uuid::from_bytes([6; 16]), None, t0);
        cache.set_dwell(Uuid::from_bytes([6; 16]), 1.0);
        assert!(
            cache
                .get(Uuid::from_bytes([6; 16]), t0)
                .expect("present")
                .data
                .is_none()
        );
    }

    // ── the fixture replay ───────────────────────────────────────────────

    /// `fixtures/parcel-info/observations.json`, relative to this crate: what
    /// the pinned `ClientOnParcelInfoRequest` (LandManagementModule.cs
    /// 2296-2373) and `SendParcelInfo` (LLClientView.cs 3836-3868) answered
    /// for each case, recorded by `cargo xtask parcel-info generate` at the
    /// row's pin. The suites below run every case in the file, so a
    /// regenerated fixture moves them with it.
    fn fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/parcel-info/observations.json")
    }

    fn fixture() -> Fixture {
        let text = std::fs::read_to_string(fixture_path()).expect("the fixture reads");
        serde_json::from_str(&text).expect("the fixture parses")
    }

    #[derive(Deserialize)]
    struct Fixture {
        users: Users,
        cases: Vec<Row>,
    }

    #[derive(Deserialize)]
    struct Users {
        scope: String,
        agent: String,
    }

    #[derive(Deserialize)]
    struct Row {
        input: CaseInput,
        observed: Observed,
    }

    /// The case fields the replay reads. The region's identity stays fixed
    /// per case; the steps carry the rest, and the recorded observations
    /// carry what the send path read.
    #[derive(Deserialize)]
    struct CaseInput {
        id: String,
        #[serde(rename = "regionName")]
        region_name: String,
        #[serde(rename = "worldLocX")]
        world_loc_x: u32,
        #[serde(rename = "worldLocY")]
        world_loc_y: u32,
    }

    #[derive(Deserialize)]
    struct Observed {
        /// The pin's `RegionInfo.RegionHandle` for the case: `Util.UIntsToLong
        /// (WorldLocX, WorldLocY)` (`Util.cs` 398-401, `RegionInfo.cs`
        /// 427-430) — the world X the oracle configured in the high half, the
        /// world Y in the low. The replay derives the reply's world metres
        /// from this recorded handle and asserts the halves against the
        /// case's own `worldLocX`/`worldLocY`, so the word order is checked
        /// against the capture and not assumed.
        #[serde(rename = "regionHandle")]
        region_handle: String,
        steps: Vec<Step>,
        #[serde(rename = "serviceCalls")]
        service_calls: Vec<ServiceCall>,
    }

    /// One `GetLandData` call the remote branch made (2331-2333).
    #[derive(Deserialize)]
    struct ServiceCall {
        scope: String,
        handle: u64,
        x: u32,
        y: u32,
    }

    #[derive(Deserialize)]
    struct Step {
        action: String,
        #[serde(default)]
        arg: Option<String>,
        #[serde(default)]
        requested: Option<String>,
        #[serde(default)]
        parse: Option<Parse>,
        #[serde(default)]
        datagram: Option<String>,
        #[serde(default)]
        threw: Option<String>,
        #[serde(default)]
        cache: Option<Cache>,
        #[serde(default)]
        stored: Option<Stored>,
    }

    /// What the pin's own `ParseFakeParcelID` (Util.cs 2509-2520) made of the
    /// requested id; the out values are recorded even when the validation
    /// rejects the id.
    #[derive(Deserialize)]
    struct Parse {
        ok: bool,
        handle: String,
        x: u32,
        y: u32,
    }

    #[derive(Deserialize)]
    struct Cache {
        count: usize,
        #[serde(rename = "hasId")]
        has_id: bool,
        #[serde(rename = "expireAfterMs", default)]
        expire_after_ms: Option<i64>,
        #[serde(default)]
        payload: Option<Payload>,
    }

    /// The cached `ExtendedLandData` (LandManagementModule.cs 53-59): the
    /// land snapshot, the parsed id's fields, and the access level the miss
    /// captured (2323).
    #[derive(Deserialize)]
    struct Payload {
        #[serde(rename = "regionHandle")]
        region_handle: u64,
        x: u32,
        y: u32,
        #[serde(rename = "regionAccess")]
        region_access: u8,
        #[serde(default)]
        land: Option<Stored>,
    }

    /// The stored `LandData`: every field the reply reads (3839-3866) and the
    /// cache entry carries, recorded after each step so the dwell write-back
    /// and the staleness rules are visible per request.
    #[derive(Deserialize)]
    struct Stored {
        #[serde(rename = "localId")]
        local_id: i32,
        name: String,
        description: String,
        #[serde(rename = "ownerId")]
        owner_id: String,
        #[serde(rename = "isGroupOwned")]
        is_group_owned: bool,
        flags: u32,
        area: i32,
        dwell: f32,
        #[serde(rename = "salePrice")]
        sale_price: i32,
        #[serde(rename = "auctionId")]
        auction_id: u32,
        #[serde(rename = "snapshotId")]
        snapshot_id: String,
        #[serde(rename = "fakeId")]
        fake_id: String,
        #[serde(rename = "userLocation")]
        user_location: [f32; 3],
        #[serde(rename = "aabbMin")]
        aabb_min: [f32; 3],
        #[serde(rename = "aabbMax")]
        aabb_max: [f32; 3],
    }

    impl Stored {
        fn land(&self) -> ParcelInfoLand {
            ParcelInfoLand {
                owner: self.owner_id.parse().expect("the recorded owner"),
                name: self.name.clone(),
                description: self.description.clone(),
                area: self.area,
                flags: self.flags,
                group_owned: self.is_group_owned,
                dwell: self.dwell,
                sale_price: self.sale_price,
                auction: self.auction_id,
                snapshot: self.snapshot_id.parse().expect("the recorded snapshot"),
                user_location: self.user_location,
                aabb_min: self.aabb_min,
                aabb_max: self.aabb_max,
            }
        }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&text[index..index + 2], 16).expect("the hex"))
            .collect()
    }

    /// A recorded case's stored land and the reply the pin sent for it. The
    /// wide-text expectations below take the pin's own bytes from here instead
    /// of restating the rule the port implements.
    fn recorded_case(id: &str) -> (ParcelInfoLand, msgs::ParcelInfoReply) {
        let fixture = fixture();
        let row = fixture
            .cases
            .iter()
            .find(|row| row.input.id == id)
            .unwrap_or_else(|| panic!("the fixture has no case {id}"));
        let stored = row
            .observed
            .steps
            .iter()
            .find_map(|step| step.stored.as_ref())
            .unwrap_or_else(|| panic!("case {id} records no stored parcel"));
        let datagram = row
            .observed
            .steps
            .iter()
            .find_map(|step| step.datagram.as_deref())
            .unwrap_or_else(|| panic!("case {id} records no datagram"));
        let reply: msgs::ParcelInfoReply = ferroan_protocol::parse_packet(&unhex(datagram))
            .expect("the recorded datagram parses")
            .decode()
            .expect("the recorded datagram decodes");
        (stored.land(), reply)
    }

    /// Whether the recorded sim name is where the two sides part company: the
    /// pin's one-argument conversion has no cap and zero-fills past a U+0000,
    /// so a name wider than the field or carrying one encodes differently
    /// (TB298's shape at this call site). Every other name compares whole.
    fn the_sim_name_leaves_the_field(text: &str) -> bool {
        text.len() + 1 > SIM_NAME_MAX_WITH_NUL || text.contains('\0')
    }

    /// The captured wide sim name against the cut this port writes. Both forms
    /// are compared where they can be: every byte up to the field's length
    /// byte, the length bytes themselves (Ferroan's the width it holds, the
    /// pin's the low byte of what the one-argument conversion produced), the
    /// text bytes inside the width, and everything after each field — the pin's
    /// data running past the width is what the cut replaces, and the fields
    /// behind it are the ones a reader that trusts the length would take for
    /// the rest of the name.
    fn the_cut_sim_name_field(ferroan: &[u8], pinned: &str, text: &str, case: &str) {
        let pinned = unhex(pinned);
        let width = SIM_NAME_MAX_WITH_NUL;
        let whole = text.len() + 1;
        assert!(whole > width, "case {case}: the name is inside the field");
        let split = ferroan
            .iter()
            .zip(&pinned)
            .position(|(left, right)| left != right)
            .unwrap_or_else(|| panic!("case {case}: the two forms share every byte"));
        assert_eq!(
            (ferroan[split], pinned[split]),
            (width as u8, (whole & 0xFF) as u8),
            "case {case}: the length byte"
        );
        assert_eq!(
            &ferroan[split + 1..split + width],
            &pinned[split + 1..split + width],
            "case {case}: the text bytes inside the width"
        );
        assert_eq!(ferroan[split + width], 0, "case {case}: Ferroan's NUL");
        assert_ne!(
            pinned[split + width],
            0,
            "case {case}: the pin's data runs past the width"
        );
        assert_eq!(
            &ferroan[split + width + 1..],
            &pinned[split + whole + 1..],
            "case {case}: the fields behind the sim name"
        );
    }

    /// Every recorded datagram against the bytes the pin captured: the
    /// production `reply_packet` over the recorded inputs, framed the way the
    /// circuit frames it — sequence 1, because the capture's fresh client
    /// sends its first packet at 1 — equals them byte for byte for the 31
    /// whose sim name fits the field, and the two recorded names wider than
    /// the field compare field by field through `the_cut_sim_name_field`,
    /// which states both forms rather than skipping the case. The flags and
    /// the sequence are part of the compare: a reply that dropped the
    /// zerocode flag, reordered the fields, or echoed the land's own fake id
    /// instead of the requested one fails here.
    #[test]
    fn the_reply_encodes_to_the_pinned_datagram() {
        // A raiser of `parcel.info-text`: the recorded wide cases cut through
        // the same field the delta readings in this module measure, so the
        // lock is the module doc's here too.
        let _limits = crate::parcels::limits_lock();
        let fixture = fixture();
        let agent: Uuid = fixture.users.agent.parse().expect("the recorded agent");
        let mut compared = 0;
        for row in &fixture.cases {
            // The word order of the recorded handle is a fact about the pin,
            // not an assumption: the oracle configured the pin's `RegionInfo`
            // with the case's `WorldLocX`/`WorldLocY`, and the pin's
            // `RegionHandle` packs them through `Util.UIntsToLong` (`Util.cs`
            // 398-401, `RegionInfo.cs` 427-430) — high half X, low half Y.
            // The input below takes its world metres from this recorded
            // handle through the same function the production send path
            // uses, so a split that read the halves the other way round
            // would answer the wrong `GlobalX`/`GlobalY` here too.
            let handle = row
                .observed
                .region_handle
                .parse::<u64>()
                .expect("the recorded handle");
            assert_eq!(
                (handle >> 32) as u32,
                row.input.world_loc_x,
                "case {}: the recorded handle's high half is the world X",
                row.input.id
            );
            assert_eq!(
                handle as u32, row.input.world_loc_y,
                "case {}: the recorded handle's low half is the world Y",
                row.input.id
            );
            let mut sim_name = row.input.region_name.clone();
            for (index, step) in row.observed.steps.iter().enumerate() {
                match step.action.as_str() {
                    "simname" => sim_name = step.arg.clone().expect("the sim name"),
                    "request" => {
                        let Some(datagram) = &step.datagram else {
                            continue;
                        };
                        let payload = step
                            .cache
                            .as_ref()
                            .and_then(|cache| cache.payload.as_ref())
                            .expect("a datagram means the entry carries a payload");
                        // The reply reads the cache entry's land: a miss's
                        // entry holds the store's own object, a hit serves the
                        // miss-time snapshot, and the recorded post-request
                        // stored copy stands in for an entry the payload
                        // lacks. The dwell the send path truncated is in both.
                        let source = payload
                            .land
                            .as_ref()
                            .or(step.stored.as_ref())
                            .expect("the land");
                        let land = source.land();
                        let parse = step.parse.as_ref().expect("the parse");
                        let inp = ParcelInfoInput {
                            parcel_id: step
                                .requested
                                .as_deref()
                                .expect("the requested id")
                                .parse()
                                .expect("the uuid"),
                            agent_id: agent,
                            x: parse.x,
                            y: parse.y,
                            land: &land,
                            sim_name: &sim_name,
                            world_loc: world_loc_of_handle(handle),
                            region_access: payload.region_access,
                        };
                        let reply = reply_packet(&inp);
                        let mut bytes = Vec::new();
                        ferroan_protocol::build_packet(&reply, 1, true, false, &[], &mut bytes)
                            .unwrap();
                        if the_sim_name_leaves_the_field(&sim_name) {
                            the_cut_sim_name_field(&bytes, datagram, &sim_name, &row.input.id);
                        } else {
                            assert_eq!(
                                hex(&bytes),
                                *datagram,
                                "case {} step {index}",
                                row.input.id
                            );
                        }
                        compared += 1;
                    }
                    _ => {}
                }
            }
        }
        // Every datagram the recording carries: 33 steps across the 38 cases —
        // the five validation rejections answer nothing, as `unparseable-id`
        // does, so no step of theirs reaches the compare.
        assert!(compared >= 33, "only {compared} datagrams compared");
    }

    /// The cache semantics the fixture records, case by case: which requests
    /// answered, which threw, and what the cache holds after each. The gap
    /// cell throws and caches nothing — the pin's clipped lookup indexes
    /// `m_landList[0]` on an unmarked cell and the `KeyNotFoundException`
    /// escapes its catch (985-1017), so the Add at 2339 never runs. The zero
    /// id answers nothing and caches nothing (2298-2299). The unparseable id
    /// and the foreign handle with a connector cache the null and never
    /// answer. The foreign handle without one throws the NRE at 2331 and
    /// caches nothing. The clipped lookup's clamp answers where a truncating
    /// lookup would refuse.
    #[test]
    fn the_cache_semantics_match_the_recorded_observations() {
        let fixture = fixture();
        for row in &fixture.cases {
            let steps = &row.observed.steps;
            let first = steps.first().expect("every case has a step");
            // The cached entry carries the id the handler parsed, and the
            // record's own parse agrees with it; the store's parcel is the one
            // the reply's data came from, under the local id the land store
            // handed out and the fake id its geometry pass wrote.
            let stored = first.stored.as_ref().expect("the stored parcel");
            assert_eq!(stored.local_id, 1);
            if let (Some(parse), Some(payload)) = (
                first.parse.as_ref(),
                first
                    .cache
                    .as_ref()
                    .and_then(|cache| cache.payload.as_ref()),
            ) {
                assert!(parse.ok, "a cached payload means the id parsed");
                assert_eq!(
                    payload.region_handle,
                    parse.handle.parse::<u64>().expect("the recorded handle")
                );
                assert_eq!((payload.x, payload.y), (parse.x, parse.y));
            }
            match row.input.id.as_str() {
                // The requested id IS the parcel's own fake id here: the
                // exact-map hit answers it.
                "own-fakeid" => assert_eq!(
                    stored.fake_id,
                    first.requested.as_deref().expect("the requested id")
                ),
                // And here it is not: a point id resolves to the same parcel
                // and the reply still carries the requested one.
                "synthetic-inside" => assert_ne!(
                    stored.fake_id,
                    first.requested.as_deref().expect("the requested id")
                ),
                "gap-cell" => {
                    assert_eq!(
                        first.threw.as_deref(),
                        Some("System.Collections.Generic.KeyNotFoundException")
                    );
                    assert!(first.datagram.is_none());
                    let cache = first.cache.as_ref().expect("the cache");
                    assert_eq!((cache.count, cache.has_id), (0, false));
                }
                "zero-id" => {
                    assert!(first.threw.is_none());
                    assert!(first.datagram.is_none());
                    let cache = first.cache.as_ref().expect("the cache");
                    assert_eq!((cache.count, cache.has_id), (0, false));
                }
                "unparseable-id" => {
                    // The first request caches the null; the second hits it,
                    // refreshes its expiry, and still answers nothing.
                    for step in steps {
                        assert!(step.threw.is_none());
                        assert!(step.datagram.is_none());
                        let cache = step.cache.as_ref().expect("the cache");
                        assert_eq!((cache.count, cache.has_id), (1, true));
                        assert!(cache.payload.is_none(), "the cached null");
                        assert_eq!(cache.expire_after_ms, Some(30_000));
                    }
                }
                "remote-with-connector" => {
                    assert!(first.datagram.is_none());
                    assert!(first.threw.is_none());
                    let cache = first.cache.as_ref().expect("the cache");
                    assert_eq!((cache.count, cache.has_id), (1, true));
                    assert!(cache.payload.is_none());
                    // The remote branch passes the region's own scope and the
                    // parsed handle, x and y of the requested id.
                    let call = row
                        .observed
                        .service_calls
                        .first()
                        .expect("the service call");
                    assert_eq!(call.scope, fixture.users.scope);
                    assert_eq!(call.handle, (2048u64 << 32) | 4096);
                    assert_eq!((call.x, call.y), (100, 100));
                }
                "remote-without-connector" => {
                    assert_eq!(
                        first.threw.as_deref(),
                        Some("System.NullReferenceException")
                    );
                    assert!(first.datagram.is_none());
                    let cache = first.cache.as_ref().expect("the cache");
                    assert_eq!((cache.count, cache.has_id), (0, false));
                }
                "clipped-clamp" => {
                    // x = 300 clamps to 255 and finds the east parcel; the
                    // reply's GlobalX is the world loc plus the parsed x.
                    assert!(first.threw.is_none());
                    let bytes = unhex(first.datagram.as_deref().expect("the clamp answers"));
                    let reply: msgs::ParcelInfoReply = ferroan_protocol::parse_packet(&bytes)
                        .unwrap()
                        .decode()
                        .unwrap();
                    assert_eq!(
                        reply.data.parcel_id.to_string(),
                        first.requested.clone().unwrap()
                    );
                    assert_eq!(reply.data.global_x, 1024.0 + 300.0);
                }
                "cache-refresh" => {
                    // The miss caches with the 30 s TTL; past the expiry the
                    // entry stays and the hit still answers, refreshing it;
                    // the purge then removes it and the next request re-adds.
                    assert_eq!(
                        steps[0].cache.as_ref().unwrap().expire_after_ms,
                        Some(30_000)
                    );
                    let past = steps[1].cache.as_ref().unwrap().expire_after_ms.unwrap();
                    assert!(past < 0, "the rewind leaves it past due: {past}");
                    assert!(steps[2].datagram.is_some(), "the hit still answers");
                    assert_eq!(
                        steps[2].cache.as_ref().unwrap().expire_after_ms,
                        Some(30_000)
                    );
                    let purged = steps[4].cache.as_ref().unwrap();
                    assert_eq!((purged.count, purged.has_id), (0, false));
                    assert!(steps[5].datagram.is_some());
                    assert_eq!(
                        steps[5].cache.as_ref().unwrap().expire_after_ms,
                        Some(30_000)
                    );
                }
                "dwell-truncate" => {
                    // The first send truncates the stored object in place and
                    // the second serves the truncated value from the cache.
                    for step in steps {
                        let bytes = unhex(step.datagram.as_deref().expect("both requests answer"));
                        let reply: msgs::ParcelInfoReply = ferroan_protocol::parse_packet(&bytes)
                            .unwrap()
                            .decode()
                            .unwrap();
                        assert_eq!(reply.data.dwell, 12.0);
                    }
                    assert_eq!(first.stored.as_ref().expect("the stored").dwell, 12.0);
                }
                "dwell-module-absent" => {
                    // Without the dwell module the fraction goes out.
                    let bytes = unhex(first.datagram.as_deref().expect("the request answers"));
                    let reply: msgs::ParcelInfoReply = ferroan_protocol::parse_packet(&bytes)
                        .unwrap()
                        .decode()
                        .unwrap();
                    assert_eq!(reply.data.dwell, 12.7);
                    assert_eq!(first.stored.as_ref().expect("the stored").dwell, 12.7);
                }
                "cache-hit-stale" => {
                    // The hit serves the miss-time name; the region name is
                    // live at send time.
                    let last = steps.last().expect("the steps");
                    let bytes = unhex(last.datagram.as_deref().expect("the hit answers"));
                    let reply: msgs::ParcelInfoReply = ferroan_protocol::parse_packet(&bytes)
                        .unwrap()
                        .decode()
                        .unwrap();
                    assert_eq!(reply.data.name, b"First Name\0".to_vec());
                    assert_eq!(reply.data.sim_name, b"Renamed\0".to_vec());
                }
                _ => {}
            }
        }
    }

    /// The maturity byte read off the wire — the row's open question 4. The
    /// base runs the region maturity through the pin's chain and lands on 0,
    /// 1 or 2 for stored maturity 0, 1, 2, and on 0 for 3 and -1, whose
    /// access level has no arm; the `ForSale` `1 << 7` bit and the
    /// group-owned `0x04` bit OR in after it (3850-3856) and never fold into
    /// it. The frozen case is the miss-time capture: the maturity changes
    /// between its two requests and the cached access level still builds the
    /// second byte, where a live read would answer 2.
    #[test]
    fn the_maturity_byte_keeps_its_three_sources_distinct() {
        let fixture = fixture();
        let table: [(&str, usize, u8); 10] = [
            ("maturity-0", 0, 0x00),
            ("maturity-1", 0, 0x01),
            ("maturity-2", 0, 0x02),
            ("maturity-3", 0, 0x00),
            ("maturity-negative", 0, 0x00),
            ("forsale-bit", 0, 0x81),
            ("group-owned-bit", 0, 0x06),
            ("forsale-group-bits", 0, 0x86),
            ("maturity-frozen-at-miss", 0, 0x00),
            ("maturity-frozen-at-miss", 2, 0x00),
        ];
        for (id, index, expected) in table {
            let row = fixture
                .cases
                .iter()
                .find(|row| row.input.id == id)
                .unwrap_or_else(|| panic!("the fixture has no case {id}"));
            let step = &row.observed.steps[index];
            let bytes = unhex(step.datagram.as_deref().expect("the case answers"));
            let reply: msgs::ParcelInfoReply = ferroan_protocol::parse_packet(&bytes)
                .unwrap()
                .decode()
                .unwrap();
            assert_eq!(reply.data.flags, expected, "case {id} step {index}");
        }
    }

    /// `land_id::parse_fake_parcel_id` against the pin's own
    /// `ParseFakeParcelID` for every id the fixture requests: the two rejects
    /// the validation names, the zero id — which parses with an all-zero
    /// handle and x/y, the handler's zero check being its own — and the
    /// foreign handle whose parsed fields the remote branch passes on.
    #[test]
    fn the_parse_agrees_with_the_pin_on_every_requested_id() {
        let fixture = fixture();
        let mut checked = 0;
        for row in &fixture.cases {
            for step in &row.observed.steps {
                let Some(parse) = &step.parse else { continue };
                let id: Uuid = step
                    .requested
                    .as_deref()
                    .expect("the id")
                    .parse()
                    .expect("the uuid");
                let handle: u64 = parse.handle.parse().expect("the handle");
                let expected = parse.ok.then_some((handle, parse.x, parse.y));
                assert_eq!(
                    crate::land_id::parse_fake_parcel_id(id),
                    expected,
                    "case {} requested {}",
                    row.input.id,
                    step.requested.as_deref().unwrap()
                );
                checked += 1;
            }
        }
        // Every recorded parse: one per request step, 44 across the 38 cases —
        // the six validation conditions the pin tests each carried by a case
        // whose id fails that byte alone.
        assert!(checked >= 44, "only {checked} parses checked");
    }
}
