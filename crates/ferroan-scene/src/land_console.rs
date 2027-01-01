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
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandChannel.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The land console's seam types (Q703): what a `land clear` answers back from
//! the frame to the region's console handler, the way
//! [`crate::estate_console::ConsoleRegion`] answers an `estate show`, and what
//! [`TerrainFrame::land_snapshot`] answers a `land show` with.
//!
//! [`TerrainFrame::land_clear`] (`frame.rs`) is the door and
//! `frame/scene_land_console.rs` the apply behind it; the commands themselves
//! are `crates/ferroan-region/src/land_console.rs`. The map the reset leaves is
//! [`crate::parcels::clear`].
//!
//! [`LandSnapshot`] exists because [`TerrainFrame::parcels`] is the **load-time**
//! map: a parcel edit replaces the scene's own copy and that handle never moves,
//! so a report built from it answers with the parcels the region started with
//! (`LandManagementModule.cs` 2755 and 2783 read `m_landList`, the live one, at
//! Pin10). The snapshot is one post to the frame thread and carries everything
//! both report legs read off the live scene: the map, the two capacity inputs,
//! [`PrimCountModule`]'s per-parcel counts and every parcel's bitmap-derived
//! endpoints.

use std::collections::HashMap;
use std::sync::Arc;

use uuid::Uuid;

use crate::parcels::{Parcel, ParcelMap, PrimCounts};

/// What `land clear` (Q703) answers once the frame has run the reset.
///
/// [`Default`] is the empty form the refusal legs build over and not an answer
/// any of them sends: all four of the frame's returns fill in what the default
/// leaves out, the no-map leg with [`LandClearRefusal::NoParcelMap`] and the
/// full-writer leg with [`LandClearRefusal::WriterFull`] over
/// `..Default::default()` (`frame/scene_land_console.rs` 119-123, 154-158 and
/// 180-184 — the writer's two bounds, the store's and the removals'), and the
/// reset's own return naming every field with `refusal: None` (202-209). The pin
/// has neither refusal leg — its module always holds a land list and its `Clear`
/// stores and deletes synchronously (874-897) — so both are Ferroan's own, and
/// the handler answers each with the line that names it the way `estate console`
/// answers a read that cannot reach the scene.
#[derive(Debug, Default, PartialEq)]
pub struct LandCleared {
    /// The region's name, `m_scene.Name` (`LandManagementModule.cs` 2729,
    /// 2733), read off the live scene the handler's two answers name.
    pub region: String,
    /// Whether the reset ran. False on both refusal legs, which is why the
    /// handler matches on [`Self::refusal`] and not on this: the two reasons are
    /// different news and each names itself.
    pub reset: bool,
    /// How many parcels the map holds after the reset. One: `Clear(true)`
    /// (874-897) leaves the region the single parcel `CreateDefaultParcel`
    /// (312-325) makes.
    pub parcels: usize,
    /// The local id that parcel carries. `ResetSimLandObjects` (302) puts
    /// `m_lastLandLocalID` back at `LandChannel.START_LAND_LOCAL_ID - 1`
    /// (`LandChannel.cs` 72), so `AddLandObject` (755) assigns 1 again.
    pub local_id: i32,
    /// The global id of every parcel the map held before the reset — the pin's
    /// `landworkList` (876-881), which `Clear` fires `TriggerLandObjectRemoved`
    /// for at 890-895 and which the frame queues for the database.
    pub removed: Vec<Uuid>,
    /// Why the reset did not run, when it did not.
    ///
    /// The pin has no leg where `Clear` fails: `ResetSimLandObjects` empties
    /// three dictionaries and `AddLandObject`'s overlap test then finds no cell
    /// taken, so the parcel it adds always goes in (874-897). Ferroan's reset
    /// also writes a row, and a row the region's persistence writer cannot take
    /// is a parcel a restart loses — the old rows deleted and the new one never
    /// stored — so [`LandClearRefusal::WriterFull`] refuses the whole reset
    /// **before** the new map is published, which is the one point at which
    /// refusing costs nothing.
    pub refusal: Option<LandClearRefusal>,
}

/// The two reasons a `land clear` ran no reset (Q703).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandClearRefusal {
    /// The scene holds no parcel map: the window `open_scene` has not finished,
    /// or a shutdown. The frame builds that leg over [`LandCleared::default`]
    /// with this in `refusal` (`frame/scene_land_console.rs` 119-123), and the
    /// default on its own is not the leg: it leaves `refusal` as `None`, which
    /// is the reset's own answer.
    NoParcelMap,
    /// The region's persistence queues are behind a writer that has not moved:
    /// either the pending land stores are at
    /// [`crate::persist::MAX_PENDING_LAND_STORES`] and the reset's one store
    /// would have been refused by [`crate::persist::land_stores_accepted`] on
    /// `region.land-stores`, or the pending removals leave no room under
    /// [`crate::persist::MAX_LAND_REMOVALS`] for the parcels the reset drops and
    /// [`crate::persist::land_removals_accepted`] would have truncated them on
    /// `region.land-removals`. The map, both queues and the viewer sends all
    /// stay as they were.
    WriterFull,
}

/// One parcel's `LandObject.StartPoint` and `EndPoint` (`LandObject.cs` 1236-1239
/// and 1274-1275 at Pin10), the two cells the summary report's fourth and fifth
/// columns (2778-2779) print, each as `cell * Constants.LandUnit` in metres.
///
/// [`ParcelMap::parcel_endpoints`](crate::parcels::ParcelMap::parcel_endpoints)
/// collects the whole map's pairs in one pass over the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParcelEndpoints {
    /// `m_startPoint`: the first marked cell of the parcel's bitmap, x outer and
    /// y inner, as `<x, y>`.
    pub start: [f32; 2],
    /// `m_endPoint`: the last marked cell, plus one `LandUnit` on each axis.
    pub end: [f32; 2],
}

/// One live read of the region's parcels, what `land show`'s two report legs
/// are served from (Q703).
///
/// [`TerrainFrame::land_snapshot`] answers `None` for a scene holding no parcel
/// map — the window `open_scene` has not finished, or a shutdown — and the
/// handler serves that as the region holding no parcels: an empty table under
/// the summary's header, and 2759's not-found line for the detail leg. The pin's
/// module always holds a land list, so this is Ferroan's own leg and not one a
/// capture settles.
///
/// `HandleShowCommand` (2737-2768) reads `m_landList` — the module's own live
/// dictionary — at 2755 for the detail leg's lookup and at 2783 for the summary
/// leg's walk, and `AppendParcelReport` (2806-2878) reads `lo.StartPoint`,
/// `lo.EndPoint`, `lo.FakeID`, `lo.GetParcelMaxPrimCount()`,
/// `lo.GetSimulatorMaxPrimCount()` and `lo.PrimCounts` off the land object it
/// was handed. Every one of those is a read of the region as it is now, and
/// [`TerrainFrame::parcels`] is a read of the region as it started: a parcel
/// edit replaces the scene's copy and leaves that handle alone. So the handler
/// posts one request per report and the frame thread answers with what the two
/// legs need from the live scene.
///
/// The pin builds its report inside the lock at 2783 and 2755-2761; this answers
/// one snapshot per report call and the builder then works over it, so a parcel
/// an edit lands between the post and the build is in neither the report nor the
/// next one's predecessor. Nothing in the report is read twice.
///
/// No `Debug`: the snapshot carries the whole [`ParcelMap`], which does not
/// implement it, and nothing prints a snapshot — the report builder reads fields
/// off it and a test asserts on those.
pub struct LandSnapshot {
    /// The scene's live parcel map, the one `m_landList` holds.
    pub map: Arc<ParcelMap>,
    /// `RegionInfo.RegionHandle`, the seed `ParcelMap::parcel_fake_id` mixes with
    /// a parcel's cells to derive the fake id 2781 and 2813 print. The scene holds
    /// it as a field, so it rides the same post as everything else the two report
    /// legs read and the summary's loop posts once for the whole region and not
    /// once per row.
    pub region_handle: u64,
    /// `RegionInfo.ObjectCapacity`, the first input of both capacity formulas
    /// (`LandObject.cs` 448 and 470).
    pub object_capacity: i32,
    /// `RegionSettings.ObjectBonus`, the second (`LandObject.cs` 449 and 471).
    pub object_bonus: f64,
    /// `PrimCountModule`'s counts per parcel, keyed by the parcel's global id —
    /// the key `LandManagementModule.cs` 751 hands `GetPrimCounts` — and so the
    /// `lo.PrimCounts` the detail report's six count rows (2846-2850) print.
    /// Empty for a scene holding no map, which holds no parcel to count into.
    pub prim_counts: HashMap<Uuid, PrimCounts>,
    /// Every parcel's bitmap-derived endpoints, in [`Self::map`]'s vector order,
    /// so the summary leg zips the two.
    pub endpoints: Vec<ParcelEndpoints>,
}

impl LandSnapshot {
    /// The parcels the summary leg walks (2783-2803), each beside its endpoints.
    ///
    /// The pin's walk is `foreach (ILandObject lo in m_landList.Values)`, and a
    /// parcel a join removed is no longer a value in that dictionary:
    /// `removeLandObject` (916) drops its key before 917 stores the master, so
    /// the pin prints one row per surviving parcel. Ferroan's vector keeps the
    /// removed slot with its local id zeroed (`parcels/join.rs` 67-74 and
    /// 322-324), because compacting it would hand every later parcel a local id
    /// the pin never gave it. So the slot is filtered here, by the rule
    /// [`Self::row`] and [`ParcelMap::by_local_id`] already apply, and the two
    /// legs agree on what the region holds. Without the filter the summary prints
    /// a row for a parcel the join removed, carrying the id 0 and a fake id
    /// derived from no cell — a row the pin's dictionary cannot produce.
    pub fn rows(&self) -> impl Iterator<Item = (&Parcel, ParcelEndpoints)> {
        self.map
            .parcels()
            .iter()
            .zip(self.endpoints.iter().copied())
            .filter(|(parcel, _)| parcel.local_id >= 1)
    }

    /// `m_landList.TryGetValue(landLocalId)` (2757): the parcel and its
    /// endpoints, or nothing for an id the live map holds no parcel for.
    ///
    /// An id below 1 answers nothing, which is [`ParcelMap::by_local_id`]'s own
    /// rule and not a second opinion: the pin's dictionary never holds such a
    /// key (`AddLandObject` 755 assigns from `m_lastLandLocalID + 1`, so the
    /// first parcel is 1), and a parcel a join removed keeps its slot in the
    /// vector with its local id zeroed (`parcels/join.rs` 67-74). A bare scan
    /// over `parcels()` finds that slot for the id 0 and serves a whole report
    /// for a parcel the pin answers `No parcel found with local ID 0`, so the
    /// refusal comes first and the scan only ever runs on an id the map could
    /// have been given.
    pub fn row(&self, local_id: i32) -> Option<(&Parcel, ParcelEndpoints)> {
        if local_id < 1 {
            return None;
        }
        let index = self
            .map
            .parcels()
            .iter()
            .position(|parcel| parcel.local_id == local_id)?;
        Some((
            &self.map.parcels()[index],
            *self.endpoints.get(index).unwrap_or(&ParcelEndpoints {
                start: [0.0, 0.0],
                end: [0.0, 0.0],
            }),
        ))
    }

    /// `lo.PrimCounts` (2845): the counts keyed by this parcel's global id.
    pub fn prim_counts(&self, parcel: &Parcel) -> PrimCounts {
        self.prim_counts
            .get(&parcel.id)
            .copied()
            .unwrap_or_default()
    }

    /// `lo.GetParcelMaxPrimCount()` (2842) and `lo.GetSimulatorMaxPrimCount()`
    /// (2843): the two areas are the parcel's own and the two inputs are the
    /// scene's `RegionInfo.ObjectCapacity` and `RegionSettings.ObjectBonus`,
    /// which [`Self::object_capacity`] and [`Self::object_bonus`] carry.
    pub fn prim_caps(&self, parcel: &Parcel) -> (i32, i32) {
        self.map
            .prim_caps(parcel, self.object_capacity, self.object_bonus)
    }
}
