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
//       ClientOnParcelInfoRequest 2296-2372, GetLandObjectByfakeID 937-953,
//       GetLandObjectClippedXY 985-1018, UpdateLandObject 252-274, the cache
//       field 99
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//       SendParcelInfo 3836-3868, HandleParcelInfoRequest 10828-10836, the
//       dispatch table entry 8625
//   Source/OpenSim.Framework/Util.cs
//       ParseFakeParcelID 2509-2519, ConvertMaturityToAccessLevel 2669-2687,
//       ConvertAccessLevelToMaturity 2689-2697
//   Source/OpenSim.Framework/ExpiringCacheOS.cs
//       CheckTimer 66-70, Purge 104-143, Add 183-201, TryGetValue 296-322
//   Source/OpenSim.Framework/RegionInfo.cs
//       AccessLevel 295-298, RegionLocX/RegionLocY 397-412, RegionHandle
//       427-430
//   Source/OpenSim.Framework/LandData.cs (AABBMin/AABBMax 212-239)
//   Source/OpenSim.Services.Interfaces/IGridService.cs (GridRegion(RegionInfo)
//       283-303)
//   Source/OpenSim.Region.CoreModules/World/Land/DwellModule.cs (GetDwell
//       117-122, the config gate 52-61)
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
//!   testing the expiry** (`TryGetValue` 296-322), so an entry answers again
//!   and lives another 30 s from every request;
//! - a purge runs on the 10 s timer and removes entries whose expiry is
//!   strictly before now (`Purge` 104-143), re-arming while entries remain
//!   and disposing when the cache empties;
//! - a failed lookup caches the pin's null (`data = null`, `Add` 2339), so an
//!   unparseable id or a foreign handle answers nothing again while the entry
//!   lives — and the zero id (2297-2298) answers nothing and caches nothing.
//!
//! Ferroan adds one bound the pin does not have: the entry cap
//! [`PARCEL_INFO_CACHE_CAP`], reported through `region.parcel-info-cache`.
//! A refused insert caches nothing and the reply still goes out, because the
//! pin's cache never gates a reply.
//!
//! The maturity byte keeps its three sources distinct (open question 4). The
//! base byte runs the pin's whole chain: the handler captures
//! `data.RegionAccess = RegionInfo.AccessLevel` — `ConvertMaturityToAccessLevel`
//! of the stored maturity — at the miss, the HACK `RegionInfo` (2364-2369)
//! converts it back with `ConvertAccessLevelToMaturity`, and `SendParcelInfo`
//! converts it again before the bits are added: the `ForSale` flag sets
//! `1 << 7` and `IsGroupOwned` sets `0x04` (3847-3853). An implementation
//! that writes the stored maturity, or the access level, straight into the
//! byte differs from the pin at maturity 3 and above; [`reply_packet`] runs
//! each conversion as its own step so the difference is a test, not a comment.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ferroan_diag::{Action, Hit, Kind, PARCEL_INFO_TEXT, REGION_PARCEL_INFO_CACHE, hit};
use ferroan_protocol::msgs;
use uuid::Uuid;

use super::{Parcel, ParcelMap};

/// The reply cache's entry lifetime: the handler asks for 30000 ms at both
/// the lookup (2301) and the insert (2339), and `ExpiringCacheOS` raises any
/// expire below its `m_expire` of 10000, so an entry lives 30 seconds from
/// the last touch.
pub const PARCEL_INFO_TTL: Duration = Duration::from_millis(30_000);

/// The purge cadence: `CheckTimer` arms a one-shot 10 s timer on the first
/// insert and `Purge` re-arms it while entries remain (`ExpiringCacheOS.cs`
/// 66-70, 104-143). The frame tick stands in for the timer, the way it does
/// for the appearance sends.
const PARCEL_INFO_PURGE_PERIOD: Duration = Duration::from_millis(10_000);

/// Entries the cache holds before a new insert is refused
/// (`region.parcel-info-cache`, docs/LIMITS.md). One entry is one parcel
/// id's snapshot. The cap is Ferroan's: the pin's cache is unbounded.
pub const PARCEL_INFO_CACHE_CAP: usize = 1_024;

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
/// truncation — is the entry's own write-back ([`ParcelInfoCache::set_dwell`])
/// plus the store's, while the store still holds the same generation.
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
        Self {
            owner: parcel.owner,
            name: parcel.name.clone(),
            description: parcel.description.clone(),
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
/// level captured at the miss — plus the map generation the snapshot came
/// from, which the dwell write-back compares against the frame's current map.
#[derive(Clone)]
pub struct ParcelInfoData {
    /// `ExtendedLandData.LandData`, the miss-time snapshot.
    pub land: ParcelInfoLand,
    /// The stored parcel's local id, for the dwell write-back.
    pub local_id: i32,
    /// The parcel map the snapshot came from.
    pub map: Arc<ParcelMap>,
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

/// The `ParcelInfoRequest` reply cache, `m_parcelInfoCache`
/// (`LandManagementModule.cs` 99): `ExpiringCacheOS<UUID, ExtendedLandData>`
/// with a 10 s purge interval and no capacity. The frame thread owns it; no
/// lock and no timer thread, the purge riding the frame tick.
#[derive(Default)]
pub struct ParcelInfoCache {
    entries: HashMap<Uuid, ParcelInfoEntry>,
    /// `CheckTimer`'s one-shot timer: when the next purge runs, or `None`
    /// while the timer is disposed — the cache empty, or never inserted into.
    purge_at: Option<Instant>,
}

impl ParcelInfoCache {
    /// `TryGetValue(parcelID, 30000, out data)` (`ExpiringCacheOS.cs`
    /// 296-322): a present key refreshes its expiry to now + 30 s whatever
    /// state it is in — the expiry is never tested here, so an entry past its
    /// expiry but before its purge still answers and lives another 30 s — and
    /// returns a copy of the entry. An absent key is `None` and refreshes
    /// nothing.
    pub fn get(&mut self, id: Uuid, now: Instant) -> Option<ParcelInfoEntry> {
        let entry = self.entries.get_mut(&id)?;
        entry.expires = now + PARCEL_INFO_TTL;
        Some(entry.clone())
    }

    /// `Add(parcelID, data, 30000)` (`ExpiringCacheOS.cs` 183-201) under
    /// Ferroan's cap: a new key at the cap is refused with a readout and
    /// caches nothing, while the reply still goes out — the pin's cache never
    /// gates a reply. A stored key is the pin's overwrite. The first insert
    /// arms the purge timer (`CheckTimer` arms it on every add, and it is
    /// disposed only while the cache is empty).
    pub fn insert(&mut self, id: Uuid, data: Option<ParcelInfoData>, now: Instant) {
        if !self.entries.contains_key(&id) && self.entries.len() >= PARCEL_INFO_CACHE_CAP {
            ferroan_diag::refuse(
                REGION_PARCEL_INFO_CACHE,
                Kind::Hard,
                PARCEL_INFO_CACHE_CAP as u64,
                (self.entries.len() + 1) as u64,
                "parcel-info",
            );
            return;
        }
        self.entries
            .insert(id, ParcelInfoEntry { data, expires: now + PARCEL_INFO_TTL });
        if self.purge_at.is_none() {
            self.purge_at = Some(now + PARCEL_INFO_PURGE_PERIOD);
        }
    }

    /// The dwell write-back the pin's in-place `data.LandData.Dwell = ...`
    /// (2355) performs on the object the entry holds: the entry's snapshot
    /// takes the truncated value, so later cached sends serve it.
    pub fn set_dwell(&mut self, id: Uuid, dwell: f32) {
        if let Some(data) = &mut self.entries.get_mut(&id).and_then(|entry| entry.data.as_mut()) {
            data.land.dwell = dwell;
        }
    }

    /// `Purge` (`ExpiringCacheOS.cs` 104-143) at the frame tick's stand-in
    /// for its 10 s timer: entries whose expiry is strictly before now are
    /// removed (`expire > 0 && expire < now` — an expiry is always positive
    /// here), the timer re-arms 10 s later while entries remain, and it
    /// disposes when the cache empties, to be armed again by the next insert.
    pub fn purge(&mut self, now: Instant) {
        if !self.purge_at.is_some_and(|at| now >= at) {
            return;
        }
        self.entries.retain(|_, entry| entry.expires >= now);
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

    /// Whether the cache holds no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Empties the cache and disposes the timer, `Clear` (215-227). The
    /// handler never calls it; the tests use it between cases.
    #[cfg(test)]
    pub fn clear(&mut self) {
        self.entries.clear();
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
    /// handle packs (`RegionInfo.cs` 427-430).
    pub world_loc: [u32; 2],
    /// `data.RegionAccess`, captured at the miss.
    pub region_access: u8,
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
/// `0x04` (3847-3853).
pub fn reply_packet(input: &ParcelInfoInput) -> msgs::ParcelInfoReply {
    let mut reply = msgs::ParcelInfoReply::default();
    reply.agent_data.agent_id = input.agent_id;
    reply.data.parcel_id = input.parcel_id;
    reply.data.owner_id = input.land.owner;
    reply.data.name = name_field(&input.land.name);
    reply.data.desc = desc_field(&input.land.description);
    reply.data.actual_area = input.land.area;
    reply.data.billable_area = input.land.area; // TODO: what is this? (the pin's comment)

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
fn text_field(text: &str, max_with_nul: usize) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    let room = max_with_nul - 1;
    let mut out = Vec::new();
    let mut cut = false;
    for ch in text.chars() {
        if ch == '\0' {
            break;
        }
        let mut buf = [0u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        if out.len() + encoded.len() > room {
            cut = true;
            break;
        }
        out.extend_from_slice(encoded.as_bytes());
    }
    if cut {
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
    if out.is_empty() {
        return Vec::new();
    }
    out.push(0);
    out
}

/// `Utils.StringToBytes(info.RegionName)` (3858) — the one-argument overload,
/// which the probe recorded without a cap: a zero-filled array of the UTF-8
/// length plus one, the text's UTF-8 bytes up to the first U+0000 character
/// (the bytes after it stay zero-filled), and the empty text writes nothing.
/// A 5000-character name came back as 5001 bytes. The wire's one-byte length
/// still cuts the field at 255 in the encoder.
fn sim_name_field(text: &str) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut out = vec![0u8; text.len() + 1];
    let mut pos = 0;
    for ch in text.chars() {
        if ch == '\0' {
            break;
        }
        let mut buf = [0u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        out[pos..pos + encoded.len()].copy_from_slice(encoded.as_bytes());
        pos += encoded.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
            (0u32, false, 1u8),            // base only, maturity 1
            (PARCEL_FOR_SALE, false, 0x81), // ForSale bit
            (0, true, 0x05),               // group-owned bit
            (PARCEL_FOR_SALE, true, 0x85), // both
        ] {
            let mut land = land();
            land.flags = flags;
            land.group_owned = group_owned;
            let reply = reply_packet(&input(&land, maturity_to_access(1)));
            assert_eq!(reply.data.flags, expected, "flags {flags:#x} group {group_owned}");
        }
        // Maturity 3 with both bits: the base is 0, the bits still ride.
        let mut land = land();
        land.flags = PARCEL_FOR_SALE;
        land.group_owned = true;
        let reply = reply_packet(&input(&land, maturity_to_access(3)));
        assert_eq!(reply.data.flags, 0x84);
    }

    /// The name cut at 62 bytes and the description cut at 254, on character
    /// boundaries, stopping at the first NUL and appending one — the probe's
    /// recorded shapes.
    #[test]
    fn the_name_and_desc_cuts_match_the_probe() {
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
        // A character that would cross the boundary stays out whole: 31 two-byte
        // characters fill the 62-byte room, the 32nd would need two more.
        land.name = "é".repeat(200);
        let reply = reply_packet(&input(&land, 13));
        let mut expected = Vec::new();
        for _ in 0..31 {
            expected.extend_from_slice(&[0xc3, 0xa9]);
        }
        expected.push(0);
        assert_eq!(reply.data.name, expected);
    }

    /// The one-argument `StringToBytes` the sim name uses: no cap, zero-filled
    /// to the UTF-8 length plus one, stopped at the first NUL character, and
    /// the empty text writes nothing — the probe's recorded shapes.
    #[test]
    fn the_sim_name_field_zero_pads() {
        assert_eq!(sim_name_field("abc"), vec![b'a', b'b', b'c', 0]);
        assert_eq!(sim_name_field("ab\0cd"), vec![b'a', b'b', 0, 0, 0, 0]);
        assert_eq!(sim_name_field("\0abc"), vec![0; 5]);
        assert!(sim_name_field("").is_empty());
        let long = sim_name_field(&"d".repeat(300));
        assert_eq!(long.len(), 301);
        assert!(long.iter().take(300).all(|b| *b == b'd'));
        assert_eq!(long[300], 0);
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
            local_id: 1,
            map: Arc::new(crate::parcels::test_parcel_cover(Uuid::from_bytes([1; 16]), 0)),
            region_handle: 0x0400_0000_0800,
            x: 300,
            y: 64,
            region_access: maturity_to_access(id as i32),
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
        assert!(cache.get(Uuid::from_bytes([6; 16]), t0).expect("present").data.is_none());
    }
}