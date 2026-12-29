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
//     (Clear 874-897 with its id collection at 876-881, ResetSimLandObjects
//      291-306, CreateDefaultParcel 312-325, AddLandObject 739-828 with its
//      overlap test at 769-793 and TriggerLandObjectAdded at 825)
//   Source/OpenSim.Region.CoreModules/World/Land/LandChannel.cs
//     (START_LAND_LOCAL_ID 72)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (ForceUpdateLandInfo 1188-1192, UpdateGeometryValues 1203-1331 with its
//      box samples at 1309 and 1327)
//   Source/OpenSim.Framework/LandData.cs (the constructor's UUID.Random() 748)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The parcel reset `land clear` runs (Q703): the in-memory half of
//! `LandManagementModule.Clear` (`LandManagementModule.cs` 874-897).
//!
//! [`ParcelMap::cleared`] is `ResetSimLandObjects` (291-306) followed by
//! `CreateDefaultParcel` (312-325), which is what `Clear(true)` leaves the
//! region holding: every parcel gone, the cell grid new, the last local id back
//! at its floor so the one parcel the region keeps is local id 1 again, and
//! that parcel the estate's own, spanning the region, claimed now.
//!
//! This file exists while `frame.rs` is being split (Q795c) and beside
//! [`super::divide`] and [`super::join`] for the same reason: the region's
//! console command is `crates/ferroan-region/src/land_console.rs`, the frame's
//! half is `frame/scene_land_console.rs`, and the map the reset leaves is
//! resolved here, where [`ParcelMap::insert`] and [`ParcelMap::fill_unclaimed`]
//! — the two writers that build a map under construction — are reachable.

use super::ParcelMap;
use crate::height::Heightmap;
use std::sync::Arc;
use uuid::Uuid;

/// What [`ParcelMap::cleared`] answers.
pub struct Cleared {
    /// The map the reset leaves: one parcel, the estate's, over every cell.
    pub map: ParcelMap,
    /// The global id of every parcel the map held before the reset, in vector
    /// order. `Clear` collects them at 876-881 from `m_landList.Values` under
    /// the lock, before `ResetSimLandObjects` empties it, and fires
    /// `TriggerLandObjectRemoved` for each at 890-895 — which `Scene.cs` 954
    /// wires to `RemoveLandObject`, the `land` and `landaccesslist` deletes.
    ///
    /// The pin walks a dictionary and this walks a vector, so the order is the
    /// local-id order and not the dictionary's; the two agree while no parcel
    /// has been removed, and a removal only ever deletes a row that is already
    /// gone, so no row depends on the order the ids arrive in.
    pub removed: Vec<Uuid>,
}

impl ParcelMap {
    /// `Clear(setupDefaultParcel: true)`'s map half (874-897): the whole region
    /// reset to the one default parcel `CreateDefaultParcel` (312-325) makes.
    ///
    /// `now` is the claim time, `Util.UnixTimeSinceEpoch` (322) read the way
    /// [`super::open_stored_parcels`] reads the one a startup's generated
    /// default gets, so a parcel a clear creates and a parcel a start creates
    /// carry the same field from the same clock. The estate owner is the map's
    /// own live one, as `RegionInfo.EstateSettings.EstateOwner` (321) is, and
    /// not the one a load resolved against.
    ///
    /// The reset cannot refuse. `ResetSimLandObjects` empties three
    /// dictionaries and replaces the grid, and `AddLandObject`'s overlap test
    /// (769-793) then finds no cell taken, so the parcel it adds always goes
    /// in; that is why this answers a value and not an `Option`.
    ///
    /// `heightmap` is the terrain `AddLandObject` samples for the new parcel's
    /// box (`LandObject.cs` 1309 and 1327 at Pin10), and the caller that has it
    /// is the frame's run loop, which holds the region's heightmap for the whole
    /// of its turn. `None` is the ground answer [`super::oar::installed_oar`]
    /// gives a parcel an OAR load builds, which has no scene to sample either.
    pub fn cleared(&self, now: i32, heightmap: Option<&Heightmap>) -> Cleared {
        // `Clear` 876-881, read before the map this replaces is dropped.
        let removed: Vec<Uuid> = self.parcels.iter().map(|parcel| parcel.id).collect();
        // `ResetSimLandObjects` (291-306): the three dictionaries cleared,
        // `m_lastLandLocalID` back at `LandChannel.START_LAND_LOCAL_ID - 1`
        // (`LandChannel.cs` 72, so 0) and `m_landIDList` a fresh grid. The
        // grid is new and the parcels are none, and the estate mirror and the
        // text bound ride over as [`Self::replaced`], [`Self::clear_environments`]
        // and [`super::oar::installed_oar`] carry them: `EstateSettings` is the
        // region's and not the land channel's, so the owner, the managers, the
        // ban list and the god and user levels stay installed across a clear
        // exactly as they do at the pin. A fresh grid is why the reset is not
        // `clear_environments` over the old one — every cell goes back to
        // unclaimed and the parcel vector goes back to empty.
        let mut map = Self {
            width: self.width,
            cells: Arc::from(vec![0u32; self.cells.len()]),
            parcels: Vec::new(),
            ban: Arc::clone(&self.ban),
            text_limit: self.text_limit,
        };
        // `CreateDefaultParcel` (312-325) on an empty map: the square bitmap is
        // `GetSquareLandBitmap(0, 0, m_regionSizeX, m_regionSizeY)`, every cell
        // and no cell skipped, and `fill_unclaimed`'s auto-create branch is
        // that bitmap — local id 1 from the floor `ResetSimLandObjects` put
        // `m_lastLandLocalID` back at, `area` the whole region, the estate
        // owner, this claim time, `simwide_area` the owner's total which for
        // one owner over every cell is the same area (320). The parcel has no
        // land row and so no stored bitmap, and its store write answers
        // [`ParcelMap::cells_bitmap`] as a generated remainder's does (Q224).
        map.fill_unclaimed(map.estate_owner(), now);
        // `AddLandObject`'s `ForceUpdateLandInfo` (818), which is
        // `UpdateGeometryValues` and `UpdateLandBitmapByteArray`
        // (`LandObject.cs` 1188-1192). Without it the new parcel's box is the
        // zero box `Parcel::estate_land` gives it and the ban lines, which read
        // the box's X and Y bounds, would read a degenerate parcel.
        //
        // The terrain is the frame's own, and it has to be (Q703): the pin
        // samples `m_scene.Heightmap` for both box corners (`LandObject.cs`
        // 1309 and 1327), so a clear on a hilly region answers those two heights
        // and the parcel properties every standing viewer is sent after the
        // reset carry them. Passing `None` here zeroed both corners, which is a
        // divergence from the pin's observable behavior and not a bound: the
        // ground answer is what `sample` gives an absent heightmap, and the
        // frame's run loop holds the region's heightmap for the whole of its
        // turn, so there is no window in which the sample is unavailable.
        map.update_geometry(heightmap);
        Cleared { map, removed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::height::DEFAULT_HEIGHT;

    const OWNER: Uuid = Uuid::from_u128(0x11);
    const EAST: Uuid = Uuid::from_u128(2);
    const ESTATE: Uuid = Uuid::from_u128(0x33);
    const MANAGER: Uuid = Uuid::from_u128(0x44);
    const NOW: i32 = 1_800_000_000;

    /// A 256 m region holding the two parcels `test_east_west` makes: west local
    /// id 1 and east local id 2, every cell claimed.
    fn two_parcels() -> ParcelMap {
        ParcelMap::test_east_west(OWNER, 0)
    }

    /// `Clear(true)` leaves one parcel: `ResetSimLandObjects` emptied the map
    /// and `CreateDefaultParcel` filled it, so the region holds the estate's
    /// own parcel over every cell and the local id is 1 again.
    #[test]
    fn a_reset_leaves_one_estate_parcel_over_every_cell() {
        let map = two_parcels();
        map.set_estate(Some(ESTATE), Vec::new(), false);
        let Cleared { map: cleared, .. } = map.cleared(NOW, None);

        assert_eq!(cleared.parcels().len(), 1);
        let parcel = &cleared.parcels()[0];
        assert_eq!(parcel.local_id, 1, "`m_lastLandLocalID` back at its floor");
        assert_eq!(parcel.owner, ESTATE, "`EstateSettings.EstateOwner` (321)");
        assert_eq!(parcel.claim_date, NOW, "`Util.UnixTimeSinceEpoch` (322)");
        assert_eq!(parcel.area, 256 * 256, "the square bitmap (318)");
        assert_eq!(parcel.simwide_area, 256 * 256, "`SimwideArea = Area` (320)");
        assert!(!parcel.group_owned);
        // Every cell is the new parcel's, which is what a viewer's overlay and
        // `ContainsPoint` both read.
        for y in 0..64 {
            for x in 0..64 {
                assert!(cleared.contains_point(1, x * 4, y * 4));
            }
        }
        assert_eq!(cleared.parcels()[0].id, parcel.id);
    }

    /// The reset's parcel is a new `LandData` and so a new random global id
    /// (`LandData.cs` 748), not one of the parcels it replaced: the removals at
    /// 890-895 delete rows the store at 888 has just written under another id,
    /// and the two sets are disjoint.
    #[test]
    fn the_default_parcel_takes_a_fresh_global_id() {
        let map = two_parcels();
        let old: Vec<Uuid> = map.parcels().iter().map(|parcel| parcel.id).collect();
        let Cleared { map: cleared, .. } = map.cleared(NOW, None);
        let new = cleared.parcels()[0].id;
        for id in &old {
            assert_ne!(&new, id);
        }
        assert!(!new.is_nil());
    }

    /// `Clear` 876-881 collects every global id before the reset empties the
    /// map, and those are the ids the frame queues as removals.
    #[test]
    fn the_reset_answers_every_id_it_dropped() {
        let map = two_parcels();
        let before: Vec<Uuid> = map.parcels().iter().map(|parcel| parcel.id).collect();
        let Cleared { removed, .. } = map.cleared(NOW, None);
        assert_eq!(removed, before, "every id the map held, in its own order");
        assert_eq!(removed.len(), 2);
        assert!(
            removed.contains(&EAST),
            "the east parcel keeps the id the fixture seeded it with"
        );
        assert_ne!(
            removed[0], EAST,
            "the west parcel's id is the random one `Parcel::estate_land` gave it"
        );
    }

    /// The map the frame swaps out of is untouched: the reset answers a new map
    /// and the old one still holds what it held, which is what lets a frame
    /// refuse to swap and a test read both.
    #[test]
    fn the_reset_leaves_the_map_it_replaced_alone() {
        let map = two_parcels();
        let _ = map.cleared(NOW, None);
        assert_eq!(map.parcels().len(), 2);
        assert_eq!(
            map.parcels()[1].id,
            EAST,
            "the east parcel keeps its slot and its id"
        );
        assert!(map.contains_point(2, 200, 200));
    }

    /// `EstateSettings` is the region's and not the land channel's, so the
    /// owner, the managers and the administrator rule survive a clear as they
    /// do at the pin, where `ResetSimLandObjects` touches no estate state.
    #[test]
    fn the_estate_row_survives_a_reset() {
        let map = two_parcels();
        map.set_estate(Some(ESTATE), vec![MANAGER], true);
        let cleared = map.cleared(NOW, None).map;
        assert_eq!(cleared.estate_owner(), ESTATE);
        assert!(cleared.is_estate_staff(MANAGER));
        // The estate owner is the parcel the reset makes, which is the same
        // owner the mirror holds and not the one the two seeded parcels carry.
        assert_eq!(cleared.parcels()[0].owner, ESTATE);
    }

    /// A region holding no parcel — the window `open_scene` has not finished —
    /// still resets to the one default parcel rather than answering nothing, as
    /// the pin's module always holds a map and its `Clear` always leaves one.
    #[test]
    fn a_reset_of_an_empty_map_still_makes_the_default_parcel() {
        let map = ParcelMap::empty([256, 256]).expect("region size");
        map.set_estate(Some(ESTATE), Vec::new(), false);
        let Cleared {
            map: cleared,
            removed,
        } = map.cleared(NOW, None);
        assert!(removed.is_empty());
        assert_eq!(cleared.parcels().len(), 1);
        assert_eq!(cleared.parcels()[0].local_id, 1);
        assert_eq!(cleared.parcels()[0].area, 256 * 256);
    }

    /// The reset samples the terrain for the new parcel's two box corners
    /// (`LandObject.cs` 1309 and 1327 at Pin10), so a clear on a hilly region
    /// carries those two heights and not a zero into the parcel properties every
    /// standing viewer is sent after the reset (Q703). The map is the 256 m one
    /// `two_parcels` makes, so the heightmap is 256 × 256 metres — one sample per
    /// metre, the resolution the region's own terrain channel uses — and the two
    /// corners a whole-region parcel's box samples are metre `(0, 0)` for
    /// `AABBMin` and `(255, 255)` for `AABBMax`.
    #[test]
    fn a_reset_samples_the_terrain_for_its_parcel_box() {
        let map = two_parcels();
        let mut heights = vec![DEFAULT_HEIGHT; 256 * 256];
        heights[0] = 22.0;
        heights[255 * 256 + 255] = 31.0;
        let terrain = Heightmap::from_cells(256, 256, heights);

        // The ground answer the reset used to take unconditionally: `sample`
        // gives an absent heightmap zero, which is what put a zero Z on both
        // corners of a hilly region's only parcel.
        let flat = map.cleared(NOW, None).map;
        assert_eq!(flat.parcels()[0].aabb_min, [0.0, 0.0, 0.0]);
        assert_eq!(flat.parcels()[0].aabb_max, [256.0, 256.0, 0.0]);

        let Cleared { map: hilly, .. } = map.cleared(NOW, Some(&terrain));
        assert_eq!(
            hilly.parcels()[0].aabb_min,
            [0.0, 0.0, 22.0],
            "`AABBMin`'s Z is `Heightmap[tx, ty]` (1309)"
        );
        assert_eq!(
            hilly.parcels()[0].aabb_max,
            [256.0, 256.0, 31.0],
            "`AABBMax`'s Z is `Heightmap[tx - 1, ty - 1]` (1327)"
        );
    }
}
