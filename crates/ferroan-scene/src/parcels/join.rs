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
//     (Join 1347-1414, JoinDivideAllowed 1331-1336,
//      ClientOnParcelJoinRequest 1700-1703, performFinalLandJoin 899-918,
//      removeLandObject 834-869 with its still-in-use walk at 838-853,
//      UpdateLandObject 252-275, GetLandObject 1023-1055,
//      FinalizeLandPrimCountUpdate 1157-1193)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (SetLandBitmap 1342-1346, GetLandBitmap 1353-1356, MergeLandBitmaps
//      1415-1434, ForceUpdateLandInfo 1188-1192, UpdateGeometryValues
//      1203-1331, SendLandUpdateToClient 995-999, SendLandUpdateToAvatarsOverMe
//      1002-1005 and 1007-1026)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanEditParcelProperties 1405-1411, GenericParcelOwnerPermission
//      1138-1152, IsEstateManager 674-681, IsAdministrator 617-631,
//      IsGridAdministrator 641-660)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleParcelJoin 10892-10899)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `LandManagementModule.Join` (1347-1414): merge every parcel a selection
//! samples into the largest of them.
//!
//! The UDP `ParcelJoin` reaches this through `HandleParcelJoin`
//! (`LLClientView.cs` 10892-10899) and `ClientOnParcelJoinRequest`
//! (1700-1703). Nothing here sends: the caller reads [`Join`] and makes the
//! `SendLandUpdateToAvatarsOverMe` call (1412) and the
//! `ForEachClient(SendParcelOverlay)` (1413) the pin makes.
//!
//! The pin samples the selection every four metres (1357-1360) and collects
//! the distinct parcels the samples land on, first-appearance order; the
//! largest by `LandData.Area` is the master, a tie keeping the earlier sample
//! (1367's strict `>` over a `maxArea` that starts at zero). Fewer than two
//! distinct parcels return with no alert (1378-1380), as do the parcel-power
//! refusal on the master (1384-1389) and any slave whose owner differs from
//! the master's (1389-1394). The store then moves every slave cell to the
//! master's local id (903-914), sums the dwell in slave-list order (915),
//! removes the slaves (916) and stores the master (917).
//!
//! A removed parcel keeps its slot in the map's vector with its local id
//! zeroed: the pin's `m_landList` is a dictionary whose other keys a removal
//! does not renumber, and the map's cell grid resolves a parcel from its
//! position, so compacting the vector would hand every later parcel a new
//! local id the pin never gave it. The zeroed slot answers no id
//! ([`ParcelMap::by_local_id`] skips it, as `TryGetValue` skips a removed
//! key) and no cell reads it (the remap above moved them all), and the
//! recount leaves its area at zero.
//!
//! The observations behind each branch are in
//! [fixtures/parcel-join](../../../../fixtures/parcel-join/README.md),
//! recorded by `tools/parcel-join-oracle` from the pinned method.

use std::collections::HashSet;
use std::sync::Arc;

use ferroan_diag::{Kind, PARCEL_JOIN_WALK};

use super::{Parcel, ParcelMap, divide, edit, properties};

/// What one `Join` stored, and the map that holds it.
///
/// No `Debug` or `PartialEq`: [`ParcelMap`] carries neither, and the parcels
/// this holds are what a test and a fixture compare.
pub struct Join {
    /// The master as `UpdateLandObject` (917) stored it: its own fields with
    /// the dwell summed over the slaves (915) and the area and box recounted
    /// over the union (`SetLandBitmap` 1400-1401 into `ForceUpdateLandInfo`
    /// 1188-1192). Its `GlobalID` and local id are its own — the join creates
    /// nothing, unlike the divide's fresh `UUID.Random()` (1275).
    pub master: Parcel,
    /// The local ids `removeLandObject` (916) dropped, in the slave-list order
    /// `performFinalLandJoin` ran them (1407-1409). Each keeps its slot,
    /// zeroed as the module doc records.
    pub removed: Vec<i32>,
    /// The map after the join: the slaves' cells moved to the master's local
    /// id, every area and `SimwideArea` recounted, the estate row still shared
    /// as [`ParcelMap::replaced`] leaves it.
    pub map: ParcelMap,
}

impl ParcelMap {
    /// `LandManagementModule.Join` (1347-1414).
    ///
    /// `west`, `south`, `east` and `north` are the packet's four bounds in
    /// whole metres, as `HandleParcelJoin` (10892-10899) rounds them. The
    /// selection is sampled at every point `[west, east) x [south, north)`
    /// whose coordinates are congruent to the bounds modulo the four-metre
    /// land unit — the pin's `x += 4` / `y += 4` walk (1357-1360), which
    /// samples `west + 4k`, not every cell in range: a bound two metres inside
    /// its cell samples that cell (1047 reads `m_landIDList[x / 4, y / 4]`).
    ///
    /// `None` is every return the pin makes before it stores anything, and the
    /// pin sends no alert on any of them: the first gate (1349-1350), a sample
    /// the region does not hold — the pin throws there, out of the method
    /// (`GetLandObject` 1031-1038 past the edge, the dictionary indexer's
    /// `KeyNotFoundException` 1048 on a cell no parcel holds, and `Join` has
    /// no `catch` of its own to take either) — fewer than two distinct parcels
    /// (1378-1380), the parcel power on the master (1384-1389), and a slave
    /// whose owner differs from the master's (1389-1394).
    pub fn joined(
        &self,
        west: i32,
        south: i32,
        east: i32,
        north: i32,
        ctx: &divide::DivideContext<'_>,
    ) -> Option<Join> {
        // 1349-1350: JoinDivideAllowed (1331-1336), the same first gate the
        // divide reads: with the region's AllowLandJoinDivide on every caller
        // passes; with it off only an estate manager or an administrator does.
        if !divide::join_divide_allowed(ctx) {
            return None;
        }

        // 1378-1380 taken before the loops: a selection whose x or y span is
        // empty samples nothing, and the pin answers that class by returning
        // with no alert at 1378-1380, storing nothing — the fixture records it
        // as `empty_selection_returns` (west 64, east 32: `stored` false,
        // `threw` null). The early return is that same observable, and it is
        // what bounds the walk: without it the outer loop still counts for a
        // span the inner loop never samples, so an east bound no sample can
        // reach (`divide_bound` saturates a packet's +Inf at `i32::MAX`) would
        // spin the frame thread over an empty inner range: with the guard
        // removed one call took 19.167 s in a debug test build, and the same
        // loop shape standalone at `rustc -O` on this host took 162.7 ms for
        // west 0 / east `i32::MAX` / south == north and 326.4 ms for the full
        // range, before reaching the same answer. The divide resolves the
        // region's shape once for this reason (Q649); this guard stays
        // narrower on purpose, because the rectangle check would be wrong
        // here: the pin samples only `west + 4k < east` by `south + 4k <
        // north` (1357-1360), so a selection whose bounds run past the edge
        // but whose samples do not (west 2, east 257 in a 256 m region
        // samples 2..254) joins like an in-range selection does, and
        // `off_grid_bounds_still_join` pins that admission.
        if west >= east || south >= north {
            return None;
        }

        // 1352-1376: sample every four metres, x outer and y inner as the pin's
        // loops run, collecting the distinct parcels in first-appearance order
        // and the largest by area with ties to the earlier sample. Past the
        // guard above every outer step takes an inner sample, so the walk is
        // bounded by the region's own shape: the first sample outside the
        // region or on a cell no parcel holds refuses here at once, and a
        // sample inside can only be one of the region's cells — 1,048,576 of
        // them at the 4096 m `terrain.edge` allows, the bound
        // `parcel.divide-walk` records for the metre walk this four-metre walk
        // is a sixteenth of. The refusal reports `parcel.join-walk` under the
        // rule convention — the four bounds measured, the one sample that
        // broke the rule — so a refused join leaves a readout where the pin's
        // throw leaves the packet handler's log.
        let mut selected: Vec<usize> = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();
        let mut index: i64 = 0;
        let mut max_index: i64 = -1;
        let mut max_area: i32 = 0;
        for x in (west..east).step_by(divide::LAND_UNIT as usize) {
            #[cfg(test)]
            walk_steps::record();
            for y in (south..north).step_by(divide::LAND_UNIT as usize) {
                let Some(position) = sample(self, x, y) else {
                    ferroan_diag::refuse(PARCEL_JOIN_WALK, Kind::Hard, 4, 1, "parcel-join");
                    return None;
                };
                if seen.insert(position) {
                    selected.push(position);
                    let parcel = &self.parcels[position];
                    if parcel.area > max_area {
                        max_area = parcel.area;
                        max_index = index;
                    }
                    index += 1;
                }
            }
        }

        // 1378-1380: a selection that sampled one parcel, or none, returns.
        if max_index < 0 || selected.len() < 2 {
            return None;
        }
        let master_index = usize::try_from(max_index).ok()?;
        let master_position = *selected.get(master_index)?;
        // 1381-1382: the master leaves the list; what remains are the slaves in
        // first-appearance order, the order performFinalLandJoin runs them
        // (1407-1409).
        selected.remove(master_index);

        // 1384-1389: the parcel power, on the master this time — the divide's
        // second gate reads its start parcel (1241). CanEditParcelProperties
        // drops its allowManager argument (PermissionsModule.cs 1410, TB233),
        // so an estate manager who neither owns the master nor is an
        // administrator is refused here even after the first gate admitted
        // them. The LandDivideJoin bit's own closing evidence is P5.30 (Q752);
        // the call is the pin's.
        let master = &self.parcels[master_position];
        if !edit::parcel_owner_permission(
            ctx.agent,
            master,
            edit::powers::LAND_DIVIDE_JOIN,
            ctx.administrator,
            ctx.permissions,
            ctx.memberships,
            // The true the pin passes at 1384, which 1410 drops (TB233).
            true,
        ) {
            return None;
        }

        // 1389-1394: every slave carries the master's owner, or the join
        // returns. The pin compares each slave against masterOwner inside the
        // loop, so a refusal here has stored nothing either — the store is
        // below, and the walk above reads only.
        let master_owner = master.owner;
        for &position in &selected {
            if self.parcels[position].owner != master_owner {
                return None;
            }
        }

        // 1396-1409: the store. The pin merges the bitmaps under the land
        // list's lock (1400-1401: MergeLandBitmaps 1415-1434 ORs the slave's
        // cells into the master's and SetLandBitmap recounts), then runs
        // performFinalLandJoin per slave outside it: the slave's cells to the
        // master's local id (903-914), the dwell summed (915), the slave
        // removed (916), the master stored (917).
        //
        // Ferroan holds one grid rather than per-parcel bitmaps, so the merge
        // is the remap: one pass moves every slave cell to the master's local
        // id. The pin reaches the same grid by scanning per slave — its
        // performFinalLandJoin walks the slave's region-sized bitmap (904-914)
        // and removeLandObject's still-in-use guard walks the whole cell map
        // (838-853) before the removal — and the guard never fires on this
        // path, the remap having just moved the cells it would have found. One
        // pass keeps a join of many parcels off the frame thread's critical
        // path at the same observable; the dwell sum below keeps the pin's
        // per-slave order, which f32 addition makes observable.
        let mut parcels = self.parcels.clone();
        // 916's removals, read before the slots go to zero.
        let removed: Vec<i32> = selected
            .iter()
            .map(|&position| parcels[position].local_id)
            .collect();
        // sample() admitted only parcels whose local id is one or more, so the
        // conversions cannot fail; the fallible forms are what the lints allow,
        // and a failure refuses rather than remaps a part of the grid.
        let master_local_id = parcels[master_position].local_id;
        let Ok(master_id) = u32::try_from(master_local_id) else {
            return None;
        };
        let mut slave_ids: HashSet<u32> = HashSet::with_capacity(removed.len());
        for &local_id in &removed {
            let Ok(id) = u32::try_from(local_id) else {
                return None;
            };
            slave_ids.insert(id);
        }
        let mut cells = Arc::clone(&self.cells);
        let grid = Arc::make_mut(&mut cells);
        for cell in grid.iter_mut() {
            if slave_ids.contains(cell) {
                *cell = master_id;
            }
        }

        // 1400-1401: `SetLandBitmap(MergeLandBitmaps(...))` on the master, run
        // before `performFinalLandJoin` and inside the land list's lock, and
        // `SetLandBitmap` ends in `ForceUpdateLandInfo` (LandObject.cs
        // 1188-1192), which re-encodes `LandData.Bitmap` through
        // `ConvertLandBitmapToBytes`. 917's `UpdateLandObject` then stores the
        // master with the union on it.
        //
        // Q224: those are the bytes the store write carries. Q648's "the bytes
        // ride the parcel" rule answers the load's for an edit, and an edit
        // moves no cell; a join moves cells and the pin re-encodes there. Left
        // at the load's, the master's row would claim only its own cells while
        // the slaves' rows were deleted at 916, so the next load would find the
        // joined-over cells unclaimed and `fill_unclaimed` would generate a new
        // parcel for them — the join lost on restart.
        let merged_bytes = properties::land_bitmap(grid, self.width, master_id);

        // 915: the dwell sums in the slave-list order, master first — f32
        // addition is not associative, and the fixture records the bits.
        let mut master = parcels[master_position].clone();
        for &position in &selected {
            master.dwell += parcels[position].dwell;
        }
        master.stored_bitmap = Some(Arc::from(merged_bytes));
        // 916: removeLandObject dropped the slave. The slot keeps its position
        // so no later parcel moves, and its local id goes to zero — the id no
        // cell reads as a parcel and by_local_id refuses. 917's
        // UpdateLandObject stored the master after every slave; the net
        // stored master is the final one, and the recount below is what
        // ForceUpdateLandInfo (1188-1192) left it with.
        parcels[master_position] = master;
        for position in &selected {
            parcels[*position].local_id = 0;
        }

        // ForceUpdateLandInfo over the moved grid: every parcel's area is its
        // own cells times sixteen square metres (the master's now the union's),
        // and FinalizeLandPrimCountUpdate (1157-1193) — reached through the
        // SendLandUpdateToAvatarsOverMe trigger at 1009, which 1412 fires —
        // sums each owner's areas into SimwideArea. A removed parcel's slot
        // recounts to area zero and contributes nothing, so the owner's total
        // is the pin's.
        divide::recount_areas(grid, &mut parcels);
        divide::recount_simwide_areas(&mut parcels);

        // The master's box is UpdateGeometryValues' over the merged bitmap
        // (1400-1401 into 1203-1331): X and Y from the grid, Z a Heightmap
        // sample the frame thread holds and Scene cannot reach from a join —
        // the same split the divide records (docs/found/Q649.md), closed by
        // `refresh_box` taking the grid's X and Y and keeping the Z the load
        // stored. A removed parcel's box goes with its slot; nothing reads it.
        // Q648's bitmap bytes ride the parcel itself: a removed
        // parcel's slot keeps its position (its local id goes to zero)
        // and its bytes with it. The master's are the re-encode above, not the
        // bytes its load read, because 1400 re-encodes them before 917 stores.
        let mut map = Self {
            width: self.width,
            cells,
            parcels,
            ban: Arc::clone(&self.ban),
            text_limit: self.text_limit,
        };
        map.refresh_box(master_local_id);
        let master = map.parcels[master_position].clone();
        Some(Join {
            master,
            removed,
            map,
        })
    }
}

/// `GetLandObject(x, y)` (1023-1055) read as the join's sample reads it: the
/// region bounds in metres first (1031-1038), then the four-metre cell, then
/// the dictionary the cell's local id indexes (1047). `None` is every class
/// the pin answers by throwing — a point outside the region, a cell no parcel
/// holds (`KeyNotFoundException` at 1048, which the catch at 1050-1053,
/// IndexOutOfRangeException only, does not take), and a cell whose id names no
/// live parcel — and `Join` has no `catch` of its own, so each leaves the
/// method with nothing stored. The position is the parcel's slot in the map's
/// vector, which the pin's dictionary has no equivalent of and the grid needs.
fn sample(map: &ParcelMap, x: i32, y: i32) -> Option<usize> {
    let cell = divide::cell_of(map, x, y)?;
    let id = *map.cells.get(cell)?;
    let position = usize::try_from(id.checked_sub(1)?).ok()?;
    let parcel = map.parcels.get(position)?;
    // A slot a former join removed answers no id, exactly as the dictionary
    // the pin removed its key from answers no lookup; no cell of a live
    // region reads it, and the check keeps a hand-built map from resolving
    // one.
    if parcel.local_id < 1 {
        return None;
    }
    Some(position)
}

/// The walk's outer-step count, compiled only into test builds. The empty-span
/// guard returns before the loop, so a guarded walk takes no step for a span
/// the inner range never samples, and removing the guard lets the count run to
/// the east bound. The test that holds the guard reads this count instead of a
/// clock: the witness is then structural in every profile — a descheduled
/// thread no longer reddens it with no behaviour change, and an optimiser's
/// possible hoist of the loop-invariant inner test at `-O` no longer matters.
/// Thread-local because the walk runs on the calling thread and libtest reuses
/// its threads: `take` clears whatever a previous test on the same thread left.
#[cfg(test)]
mod walk_steps {
    use std::cell::Cell;

    thread_local! {
        static STEPS: Cell<u64> = const { Cell::new(0) };
    }

    /// Records one outer step of the walk.
    pub(super) fn record() {
        STEPS.with(|steps| steps.set(steps.get() + 1));
    }

    /// The steps since the last call, resetting the count to zero.
    pub(super) fn take() -> u64 {
        STEPS.with(|steps| steps.replace(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client_flags::PermissionMode;
    use serde::Deserialize;
    use uuid::Uuid;

    const fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    const OWNER: Uuid = id(0xa1);
    const OTHER: Uuid = id(0xa2);
    const MANAGER: Uuid = id(0xe2);
    const STRANGER: Uuid = id(0xb1);
    const PARCEL_GROUP: Uuid = id(0xf1);

    /// The region's answers, folded once by the caller as the frame folds them.
    struct Answers<'a> {
        /// `IsGroupMember`'s answer per group: the held powers.
        held: &'a [(Uuid, u64)],
        administrator: bool,
        estate_staff: bool,
        allow_land_join_divide: bool,
        agent: Uuid,
        permissions: PermissionMode,
    }

    /// The region's setting on and no god rule: the caller every test that is
    /// not about a gate starts from.
    const fn open(agent: Uuid) -> Answers<'static> {
        Answers {
            held: &[],
            administrator: false,
            estate_staff: false,
            allow_land_join_divide: true,
            agent,
            permissions: PermissionMode::Enforce,
        }
    }

    /// One parcel of the test region: a rectangle in whole metres, east and
    /// north exclusive, with the owner and dwell the case stores in it.
    struct Rect {
        west: i32,
        south: i32,
        east: i32,
        north: i32,
        owner: Uuid,
        dwell: f32,
        group: Option<Uuid>,
        group_owned: bool,
    }

    const fn rect(west: i32, south: i32, east: i32, north: i32, owner: Uuid) -> Rect {
        Rect {
            west,
            south,
            east,
            north,
            owner,
            dwell: 0.0,
            group: None,
            group_owned: false,
        }
    }

    /// The region's parcels before the join, built the way the oracle builds
    /// them: each rectangle's cells written to the grid and the area from the
    /// cells, the geometry through `update_geometry(None)`, which stands in
    /// for the oracle scene's absent `Heightmap`.
    fn rect_map(rects: &[Rect]) -> ParcelMap {
        // INFALLIBLE: 256 is inside the edge range `check_edge` accepts.
        #[allow(clippy::expect_used)]
        let mut map = ParcelMap::empty([256, 256]).expect("region");
        for (index, r) in rects.iter().enumerate() {
            let mut parcel = Parcel::estate_land(r.owner, 1);
            parcel.id = id(0xc1 + index as u128);
            parcel.local_id = index as i32 + 1;
            parcel.dwell = r.dwell;
            if let Some(group) = r.group {
                parcel.group = group;
                parcel.group_owned = r.group_owned;
            }
            let area = {
                let side = map.width as i32;
                let mut area = 0;
                {
                    let cells = Arc::make_mut(&mut map.cells);
                    for y in (r.south / 4)..(r.north / 4) {
                        for x in (r.west / 4)..(r.east / 4) {
                            cells[(y * side + x) as usize] = parcel.local_id as u32;
                            area += 16;
                        }
                    }
                }
                area
            };
            parcel.area = area;
            map.parcels.push(parcel);
        }
        map.update_geometry(None);
        map
    }

    /// One join, with the region's answers folded in.
    fn join(
        map: &ParcelMap,
        answers: &Answers<'_>,
        selection: (i32, i32, i32, i32),
    ) -> Option<Join> {
        let (west, south, east, north) = selection;
        let memberships = |group: Uuid| {
            answers
                .held
                .iter()
                .find(|(g, _)| *g == group)
                .map(|(_, p)| *p)
        };
        map.joined(
            west,
            south,
            east,
            north,
            &divide::DivideContext {
                agent: answers.agent,
                memberships: &memberships,
                administrator: answers.administrator,
                permissions: answers.permissions,
                estate_staff: answers.estate_staff,
                allow_land_join_divide: answers.allow_land_join_divide,
            },
        )
    }

    /// Two halves of one owner, the fixture's happy path.
    fn halves() -> ParcelMap {
        rect_map(&[rect(0, 0, 128, 256, OWNER), rect(128, 0, 256, 256, OWNER)])
    }

    /// The live parcels, tombstones skipped: what the pin's `m_landList`
    /// holds after the join.
    fn live(map: &ParcelMap) -> Vec<&Parcel> {
        map.parcels()
            .iter()
            .filter(|parcel| parcel.local_id >= 1)
            .collect()
    }

    /// 1347-1414 on two same-owner halves: the master keeps its id and gains
    /// the union, the slave's slot goes to zero, and the original map does
    /// not move.
    #[test]
    fn two_same_owner_halves_join_into_the_first_sampled() {
        let map = halves();
        let outcome = join(&map, &open(OWNER), (0, 0, 256, 256)).expect("the halves join");
        // A tie on area (32768 each) keeps the earlier sample: the x-outer
        // walk samples the west half first (1357-1372).
        assert_eq!(outcome.master.local_id, 1);
        assert_eq!(outcome.master.id, id(0xc1), "the master keeps its GlobalID");
        assert_eq!(outcome.master.area, 65536, "the union");
        assert_eq!(outcome.master.simwide_area, 65536);
        assert_eq!(outcome.removed, vec![2]);
        // The grid moved: every cell reads the master's id.
        assert!(outcome.map.contains_point(1, 4, 4));
        assert!(outcome.map.contains_point(1, 200, 4));
        assert!(!outcome.map.contains_point(2, 4, 4));
        // The slave's slot stays where it was, so no later parcel moved, and
        // it answers no id.
        assert_eq!(outcome.map.parcels().len(), 2);
        assert!(outcome.map.by_local_id(2).is_none(), "the slave is gone");
        assert!(
            outcome.map.by_local_id(0).is_none(),
            "the slot answers no id"
        );
        assert!(outcome.map.by_local_id(1).is_some());
        // The original map is untouched: the frame swaps in the new one.
        assert!(map.contains_point(2, 200, 4));
        assert!(map.by_local_id(2).is_some());
    }

    /// 1367-1371: the largest sampled parcel is the master, and a tie keeps
    /// the earlier sample. The strict `>` is the branch: a `>=` would hand
    /// the tie to the later sample, and a "first sampled" rule would hand the
    /// unequal case to the west parcel.
    #[test]
    fn the_largest_is_the_master_and_a_tie_keeps_the_earlier() {
        let unequal = rect_map(&[rect(0, 0, 64, 256, OWNER), rect(64, 0, 256, 256, OWNER)]);
        let outcome = join(&unequal, &open(OWNER), (0, 0, 256, 256)).expect("they join");
        assert_eq!(outcome.master.local_id, 2, "the east parcel is larger");
        assert_eq!(outcome.removed, vec![1]);
        assert_eq!(outcome.master.area, 65536);

        let tied = halves();
        let outcome = join(&tied, &open(OWNER), (0, 0, 256, 256)).expect("they join");
        assert_eq!(outcome.master.local_id, 1, "the tie keeps the first sample");

        // Stacked parcels: the first sample (west, south) lands on the south
        // parcel, so a tie keeps the south one.
        let stacked = rect_map(&[rect(0, 0, 256, 128, OWNER), rect(0, 128, 256, 256, OWNER)]);
        let outcome = join(&stacked, &open(OWNER), (0, 0, 256, 256)).expect("they join");
        assert_eq!(outcome.master.local_id, 1, "the south parcel samples first");
    }

    /// 1389-1394: a slave whose owner differs from the master's returns, and
    /// the pin compares every slave, inside the loop: a third parcel whose
    /// owner differs refuses the join the first two would allow.
    #[test]
    fn different_owners_return() {
        let map = rect_map(&[rect(0, 0, 128, 256, OWNER), rect(128, 0, 256, 256, OTHER)]);
        assert!(join(&map, &open(OWNER), (0, 0, 256, 256)).is_none());

        let three = rect_map(&[
            rect(0, 0, 64, 256, OWNER),
            rect(64, 0, 128, 256, OWNER),
            rect(128, 0, 256, 256, OTHER),
        ]);
        assert!(
            join(&three, &open(OWNER), (0, 0, 256, 256)).is_none(),
            "the third parcel's owner refuses the join the first two would allow"
        );
        assert_eq!(three.parcels().len(), 3, "nothing was stored");
    }

    /// 1378-1380: one parcel, or none, returns with no alert and stores
    /// nothing.
    #[test]
    fn a_single_parcel_or_no_sample_returns() {
        let map = halves();
        // Inside the west half only: one distinct parcel.
        assert!(join(&map, &open(OWNER), (0, 0, 64, 256)).is_none());
        // An empty range: no sample at all.
        assert!(join(&map, &open(OWNER), (64, 64, 32, 32)).is_none());
        assert_eq!(map.parcels().len(), 2, "nothing was stored");
    }

    /// 915: the dwell sums per slave in first-appearance order, master first.
    /// f32 addition is not associative, and these values make the orders
    /// differ: at 2^24 the spacing is 2.0, so 1.0 stops surviving an addition
    /// onto the master and the slave order decides the recorded bits. The
    /// fixture's dwell case records the pin's own output for the same shape;
    /// the `assert_ne` below is the test's own guard that its values
    /// discriminate.
    #[test]
    fn the_dwell_sums_in_the_pins_order() {
        // West (1.0, sampled first), middle (2.0), east (2^24, the largest and
        // the master).
        let map = rect_map(&[
            Rect {
                dwell: 1.0,
                ..rect(0, 0, 64, 256, OWNER)
            },
            Rect {
                dwell: 2.0,
                ..rect(64, 0, 128, 256, OWNER)
            },
            Rect {
                dwell: 16777216.0,
                ..rect(128, 0, 256, 256, OWNER)
            },
        ]);
        let master_start = 16777216.0f32;
        let pin_order = {
            let mut sum = master_start;
            sum += 1.0;
            sum += 2.0;
            sum
        };
        let wrong_order = {
            let mut sum = master_start;
            sum += 2.0;
            sum += 1.0;
            sum
        };
        let wrong_group = master_start + (1.0 + 2.0);
        assert_ne!(
            pin_order, wrong_order,
            "the test values discriminate the order"
        );
        assert_ne!(
            pin_order, wrong_group,
            "the test values discriminate the grouping"
        );
        let outcome = join(&map, &open(OWNER), (0, 0, 256, 256)).expect("they join");
        assert_eq!(outcome.master.local_id, 3, "the east parcel is the master");
        assert_eq!(outcome.master.dwell, pin_order);
        assert_eq!(outcome.removed, vec![1, 2], "in first-appearance order");
    }

    /// The fixture's 2x2 block, `the_axis_order_shows_in_the_two_by_two_block`:
    /// the layout where the pin's x-outer walk and a transposed y-outer one
    /// first-sample the parcels differently. Every other case lays its parcels
    /// out as full-height bands, where both orders sample alike, so this is
    /// the case that tells them apart: x outer walks the west column (c1 then
    /// c3) before the east column (c2 then c4), so the slaves join as c3, c2,
    /// c4, while a y-outer walk takes c2, c3, c4. The dwell sum at 915 makes
    /// the orders visible in bits — the master carries 2^24 (ulp 2.0) and the
    /// slaves 2.0, 1.0 and 4.0, where the pin's order stores 16777224 and the
    /// transposed one 16777222 — and the equal quadrants tie the master's
    /// selection: the first sample, the southwest quadrant, is the master
    /// under either order.
    #[test]
    fn the_two_axis_orders_show_in_the_block() {
        let map = rect_map(&[
            Rect {
                dwell: 16777216.0,
                ..rect(0, 0, 128, 128, OWNER)
            },
            Rect {
                dwell: 1.0,
                ..rect(128, 0, 256, 128, OWNER)
            },
            Rect {
                dwell: 2.0,
                ..rect(0, 128, 128, 256, OWNER)
            },
            Rect {
                dwell: 4.0,
                ..rect(128, 128, 256, 256, OWNER)
            },
        ]);
        // The two orders' sums, computed the way the store sums them: the
        // master first, then the slaves in first-appearance order. The guard
        // is the test's own proof that its values discriminate the axis
        // order, and the figure is the one the fixture records.
        let pin_order = {
            let mut sum = 16777216.0f32;
            sum += 2.0;
            sum += 1.0;
            sum += 4.0;
            sum
        };
        let transposed = {
            let mut sum = 16777216.0f32;
            sum += 1.0;
            sum += 2.0;
            sum += 4.0;
            sum
        };
        assert_ne!(
            pin_order, transposed,
            "the block's values discriminate the axis order"
        );
        assert_eq!(pin_order, 16777224.0, "the figure the fixture records");
        let outcome = join(&map, &open(OWNER), (0, 0, 256, 256)).expect("they join");
        // The tie on area keeps the first sample: the southwest quadrant.
        assert_eq!(outcome.master.local_id, 1);
        assert_eq!(outcome.master.dwell, pin_order);
        // The x-outer slave list: the west column's c3 before the east
        // column's c2. A y-outer walk removes 2 before 3.
        assert_eq!(outcome.removed, vec![3, 2, 4]);
    }

    /// 1349-1350 and 1384-1389: the two gates. With `AllowLandJoinDivide` off
    /// only an estate manager or an administrator passes the first; TB233
    /// drops `allowManager` at PermissionsModule.cs 1410, so the second gate
    /// then refuses an estate manager who does not own the master.
    #[test]
    fn the_two_gates_read_the_setting_the_estate_and_the_power() {
        let owned = halves();
        let off = |agent: Uuid, estate_staff: bool, administrator: bool| Answers {
            held: &[],
            administrator,
            estate_staff,
            allow_land_join_divide: false,
            agent,
            permissions: PermissionMode::Enforce,
        };
        // The first gate refuses an ordinary owner with the setting off.
        assert!(join(&owned, &off(OWNER, false, false), (0, 0, 256, 256)).is_none());
        // An administrator passes both gates whatever the owner.
        assert!(join(&owned, &off(STRANGER, false, true), (0, 0, 256, 256)).is_some());
        // The estate manager who owns the master passes both.
        let managers_own = rect_map(&[
            Rect {
                owner: MANAGER,
                ..rect(0, 0, 128, 256, OWNER)
            },
            Rect {
                owner: MANAGER,
                ..rect(128, 0, 256, 256, OWNER)
            },
        ]);
        assert!(join(&managers_own, &off(MANAGER, true, false), (0, 0, 256, 256)).is_some());
        // The estate manager who does not own the master is refused by the
        // second gate after the first admitted them (TB233).
        assert!(join(&owned, &off(MANAGER, true, false), (0, 0, 256, 256)).is_none());
        // With the setting on, a stranger is refused by the parcel power.
        assert!(join(&owned, &open(STRANGER), (0, 0, 256, 256)).is_none());
        // No permissions module answers both gates true (Scene.Permissions.cs
        // 911-923, 942-953).
        let no_module = Answers {
            permissions: PermissionMode::NoModule,
            ..open(STRANGER)
        };
        assert!(join(&owned, &no_module, (0, 0, 256, 256)).is_some());
    }

    /// The `LandDivideJoin` bit on a group-owned parcel: a member holding it
    /// passes the second gate, one holding only another power does not. P5.30
    /// (Q752) closes on the refusal; these record what the pin answers today.
    #[test]
    fn the_group_power_admits_a_member_holding_the_bit() {
        let group_owned = || {
            rect_map(&[
                Rect {
                    owner: PARCEL_GROUP,
                    group: Some(PARCEL_GROUP),
                    group_owned: true,
                    ..rect(0, 0, 128, 256, OWNER)
                },
                Rect {
                    owner: PARCEL_GROUP,
                    group: Some(PARCEL_GROUP),
                    group_owned: true,
                    ..rect(128, 0, 256, 256, OWNER)
                },
            ])
        };
        let with = &[(PARCEL_GROUP, edit::powers::LAND_DIVIDE_JOIN)];
        let map = group_owned();
        assert!(
            join(
                &map,
                &Answers {
                    held: with,
                    ..open(STRANGER)
                },
                (0, 0, 256, 256)
            )
            .is_some(),
            "a member holding the bit passes the second gate"
        );
        let without = &[(PARCEL_GROUP, 16384)];
        let map = group_owned();
        assert!(
            join(
                &map,
                &Answers {
                    held: without,
                    ..open(STRANGER)
                },
                (0, 0, 256, 256)
            )
            .is_none(),
            "a member without the bit is refused"
        );
    }

    /// A sample the region does not hold refuses the join: past the edge the
    /// pin throws out of `GetLandObject` (1031-1038), on a cell no parcel
    /// holds it throws `KeyNotFoundException` (1048), and `Join` has no catch,
    /// so neither stores. A negative start throws on the first sample too.
    /// An east bound the samples never reach does not refuse: the pin samples
    /// `west + 4k < east`, and 257 with a west bound of 2 samples 2..254, all
    /// inside a 256 m region.
    #[test]
    fn a_sample_the_region_does_not_hold_refuses() {
        // Serialises the refusals' reports against the readout test's exact
        // counter delta, as the divide's tests do.
        let _limits = crate::parcels::limits_lock();
        let map = halves();
        // Past the east edge: the x walk samples 256, which is outside.
        assert!(join(&map, &open(OWNER), (0, 0, 300, 256)).is_none());
        // A negative start: the first sample is outside.
        assert!(join(&map, &open(OWNER), (-4, 0, 64, 256)).is_none());
        // A gap: a selection over a cell no parcel holds.
        let gapped = rect_map(&[rect(0, 0, 128, 256, OWNER), rect(192, 0, 256, 256, OWNER)]);
        assert!(join(&gapped, &open(OWNER), (0, 0, 256, 256)).is_none());
        assert_eq!(gapped.parcels().len(), 2, "nothing was stored");
        // Off-grid bounds the samples stay inside: the join proceeds.
        assert!(
            join(&map, &open(OWNER), (2, 2, 257, 254)).is_some(),
            "the samples never reach the past-edge bound"
        );
    }

    /// A selection that samples nothing answers the pin's 1378-1380 return at
    /// once and never walks. The outer trip count comes from the packet's east
    /// bound and the inner range is empty whenever `south >= north`, so without
    /// the early return the frame thread counts to that bound with no sample to
    /// refuse at: with the guard removed this call took 19.167 s in a debug
    /// test build, and the same loop shape standalone at `rustc -O` on this host
    /// took 162.7 ms for west 0 / east `i32::MAX` / south == north and 326.4 ms
    /// for the full range. The witness is structural and identical in every
    /// profile: the walk counts its outer steps through the test-only probe,
    /// the guard makes that count zero for the class, and removing the guard
    /// runs it to the east bound — 536,870,912 steps for these bounds — so the
    /// test reddens on the missing guard without a clock a descheduled thread
    /// could stretch past its bound, and the optimiser's possible hoist of the
    /// loop-invariant inner test at `-O` no longer matters. The pin stores
    /// nothing and raises no alert for the class either way, which is why the
    /// guard reports nothing.
    #[test]
    fn a_selection_that_samples_nothing_returns_at_once() {
        // Serialises the counter delta against the readout test's.
        let _limits = crate::parcels::limits_lock();
        let map = halves();
        let before = crate::parcels::limit_hits("parcel.join-walk", "refuse");
        // south == north empties the inner range; east is what a packet's +Inf
        // saturates to through `divide_bound`.
        walk_steps::take(); // clears any step a reused test thread left behind
        assert!(join(&map, &open(OWNER), (0, 0, i32::MAX, 0)).is_none());
        assert_eq!(
            walk_steps::take(),
            0,
            "the guard must return before the walk counts to the east bound"
        );
        assert_eq!(
            crate::parcels::limit_hits("parcel.join-walk", "refuse"),
            before,
            "the pin returns with no alert for this class, so nothing is reported"
        );
    }

    /// The refusal reports under its own id and an admissible join does not,
    /// as the divide's readout test holds for `parcel.divide-walk`. The lock
    /// keeps the delta exact against the other tests that fire the id.
    #[test]
    fn the_walk_refusal_reports_the_limit_and_an_admissible_join_does_not() {
        let _limits = crate::parcels::limits_lock();
        let map = halves();
        let before = crate::parcels::limit_hits("parcel.join-walk", "refuse");
        assert!(join(&map, &open(OWNER), (0, 0, 300, 256)).is_none());
        assert_eq!(
            crate::parcels::limit_hits("parcel.join-walk", "refuse"),
            before + 1,
            "the refusal reports under its own id"
        );
        let outcome = join(&map, &open(OWNER), (0, 0, 256, 256)).expect("the halves join");
        assert_eq!(outcome.master.area, 65536);
        assert_eq!(
            crate::parcels::limit_hits("parcel.join-walk", "refuse"),
            before + 1,
            "an admissible join reports nothing"
        );
    }

    /// A selection over three parcels joins the two it samples and leaves the
    /// third's fields, cells and local id untouched, as the pin's dictionary
    /// leaves the unselected keys.
    #[test]
    fn the_unselected_parcel_is_untouched() {
        let map = rect_map(&[
            Rect {
                dwell: 5.0,
                ..rect(0, 0, 64, 256, OWNER)
            },
            rect(64, 0, 128, 256, OWNER),
            Rect {
                dwell: 7.5,
                ..rect(128, 0, 256, 256, OWNER)
            },
        ]);
        // The selection samples the west (5.0) and middle parcels; the east
        // parcel (the largest in the region, but not sampled) is untouched.
        let outcome = join(&map, &open(OWNER), (0, 0, 128, 256)).expect("the west two join");
        // A tie on area keeps the first sample: the master is the west parcel,
        // and the dwell sums the middle's zero onto it.
        assert_eq!(outcome.master.local_id, 1);
        assert_eq!(outcome.master.dwell, 5.0);
        assert_eq!(outcome.removed, vec![2]);
        assert_eq!(live(&outcome.map).len(), 2, "the master and the untouched");
        let untouched = outcome.map.by_local_id(3).expect("the east parcel");
        assert_eq!(untouched.dwell, 7.5, "the sum stayed on the master");
        assert_eq!(untouched.area, 32768);
        assert!(outcome.map.contains_point(3, 200, 4));
        assert!(!outcome.map.contains_point(1, 4, 4) || !outcome.map.contains_point(2, 4, 4));
        // The master's cells are the union of the two it sampled.
        assert!(outcome.map.contains_point(1, 4, 4) || outcome.map.contains_point(2, 4, 4));
    }

    /// The master's box takes the union's X and Y and keeps the Z the load
    /// stored, through `refresh_box` — the same split the divide records
    /// (docs/found/Q649.md): the pin's Z is a `m_scene.Heightmap` sample
    /// (UpdateGeometryValues 1309, 1327) the frame thread holds.
    #[test]
    fn the_master_box_takes_the_union_and_keeps_the_stored_z() {
        let map = halves();
        let mut parcel = map.by_local_id(1).expect("the west half").clone();
        parcel.aabb_min[2] = 12.5;
        parcel.aabb_max[2] = 40.0;
        let map = map.replaced(1, parcel).expect("the seeded parcel replaces");
        let outcome = join(&map, &open(OWNER), (0, 0, 256, 256)).expect("they join");
        // The union spans the whole region in X and Y; the Z is the load's.
        assert_eq!(outcome.master.aabb_min, [0.0, 0.0, 12.5]);
        assert_eq!(outcome.master.aabb_max, [256.0, 256.0, 40.0]);
    }

    /// The master's `SimwideArea` recounts over the owner's live parcels:
    /// FinalizeLandPrimCountUpdate (1157-1193) through the trigger 1412
    /// fires, and a removed slot contributes nothing.
    #[test]
    fn the_simwide_area_recounts_over_the_union() {
        let map = rect_map(&[rect(0, 0, 64, 256, OWNER), rect(64, 0, 256, 256, OWNER)]);
        let outcome = join(&map, &open(OWNER), (0, 0, 256, 256)).expect("they join");
        assert_eq!(outcome.master.area, 65536);
        assert_eq!(outcome.master.simwide_area, 65536);
    }

    // The fixture replay: the serde types and the case runner below read
    // fixtures/parcel-join/observations.json, which
    // `cargo xtask parcel-join generate` writes from the pin.

    /// `fixtures/parcel-join/observations.json`, relative to this crate: what
    /// the pinned `LandManagementModule.Join` (1347-1414) stored and answered
    /// for each input. The suite runs every case in the file, so a regenerated
    /// fixture moves these cases with it.
    fn join_fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/parcel-join/observations.json")
    }

    fn join_fixture() -> Fixture {
        let text = std::fs::read_to_string(join_fixture_path()).expect("the fixture reads");
        serde_json::from_str(&text).expect("the fixture parses")
    }

    fn uuid(text: &str) -> Uuid {
        text.parse()
            .unwrap_or_else(|error| panic!("the fixture's {text} parses: {error}"))
    }

    /// The oracle's `Id(tail)`: the short parcel id a case names, expanded the
    /// way the C# pads it into a `UUID` before `LandData` takes it.
    fn parcel_id(tail: &str) -> Uuid {
        uuid(&format!("00000000-0000-4000-8000-{tail:0>12}"))
    }

    #[derive(Deserialize)]
    struct Fixture {
        #[serde(rename = "regionSize")]
        region_size: i32,
        #[serde(rename = "objectCapacity")]
        object_capacity: i32,
        /// `OpenMetaverse.GroupPowers.LandDivideJoin`, read out of the
        /// `UtopiaSkye.OpenMetaverse` assembly the oracle resolves: the bit
        /// `Join` (LandManagementModule.cs 1384) asks for, pinned by an
        /// observation rather than by the constant under test.
        #[serde(rename = "landDivideJoin")]
        land_divide_join: u64,
        users: Users,
        settings: Settings,
        cases: Vec<Row>,
    }

    #[derive(Deserialize)]
    struct Users {
        #[serde(rename = "estateOwner")]
        estate_owner: String,
        manager: String,
        #[serde(rename = "parcelOwner")]
        parcel_owner: String,
        stranger: String,
        /// The second recording client for the cases whose actor *is* the
        /// stranger: `Scene.SeatClient` keys by agent id, so a case seated the
        /// same id twice would leave the actor's recorder hearing nothing.
        #[serde(rename = "otherViewer")]
        other_viewer: String,
    }

    /// The five permission settings every case runs under, which the fixture
    /// records from the oracle's own defaults rather than the port repeating
    /// them.
    #[derive(Deserialize)]
    struct Settings {
        #[serde(rename = "serversideObjectPermissions")]
        serverside_object_permissions: bool,
        #[serde(rename = "allowGridGods")]
        allow_grid_gods: bool,
        #[serde(rename = "regionOwnerIsGod")]
        region_owner_is_god: bool,
        #[serde(rename = "regionManagerIsGod")]
        region_manager_is_god: bool,
        #[serde(rename = "forceGridGodsOnly")]
        force_grid_gods_only: bool,
    }

    #[derive(Deserialize)]
    struct Row {
        input: Input,
        observed: Observed,
    }

    /// One parcel of the region before the join: a rectangle in whole metres,
    /// east and north exclusive, and the `LandData` the case stores in it.
    #[derive(Deserialize)]
    struct Start {
        west: i32,
        south: i32,
        east: i32,
        north: i32,
        id: String,
        #[serde(rename = "ownerId")]
        owner_id: String,
        #[serde(rename = "groupId")]
        group_id: Option<String>,
        #[serde(rename = "groupOwned")]
        group_owned: bool,
        flags: u32,
        dwell: f32,
        #[serde(rename = "landingType")]
        landing_type: u8,
        location: Option<[f32; 3]>,
        #[serde(rename = "lookAt")]
        look_at: Option<[f32; 3]>,
        name: String,
        #[serde(rename = "salePrice")]
        sale_price: i32,
        #[serde(rename = "passPrice")]
        pass_price: i32,
        #[serde(rename = "passHours")]
        pass_hours: f32,
        #[serde(rename = "musicUrl")]
        music_url: Option<String>,
        #[serde(rename = "otherCleanTime")]
        other_clean_time: i32,
    }

    /// The fields this suite reads. The case's parcels, its actor and its
    /// selection are all the input carries; the region's answers fold from it.
    #[derive(Deserialize)]
    struct Input {
        id: String,
        actor: String,
        member: bool,
        powers: u64,
        #[serde(rename = "userLevel")]
        user_level: i32,
        #[serde(rename = "noPermissionsModule")]
        no_permissions_module: bool,
        #[serde(rename = "allowLandJoinDivide")]
        allow_land_join_divide: bool,
        #[serde(rename = "estateManagers")]
        estate_managers: bool,
        parcels: Option<Vec<Start>>,
        west: i32,
        south: i32,
        east: i32,
        north: i32,
    }

    /// One stored parcel as the oracle recorded it.
    #[derive(Deserialize)]
    struct Land {
        #[serde(rename = "localId")]
        local_id: i32,
        #[serde(rename = "globalId")]
        global_id: String,
        name: String,
        description: String,
        #[serde(rename = "ownerId")]
        owner_id: String,
        #[serde(rename = "groupId")]
        group_id: String,
        #[serde(rename = "isGroupOwned")]
        is_group_owned: bool,
        flags: u32,
        area: i32,
        #[serde(rename = "aabbMin")]
        aabb_min: [f32; 3],
        #[serde(rename = "aabbMax")]
        aabb_max: [f32; 3],
        #[serde(rename = "simwideArea")]
        simwide_area: i32,
        dwell: f32,
        #[serde(rename = "landingType")]
        landing_type: u8,
        #[serde(rename = "userLocation")]
        user_location: [f32; 3],
        #[serde(rename = "userLookAt")]
        user_look_at: [f32; 3],
        #[serde(rename = "salePrice")]
        sale_price: i32,
        #[serde(rename = "passPrice")]
        pass_price: i32,
        #[serde(rename = "passHours")]
        pass_hours: f32,
        #[serde(rename = "musicUrl")]
        music_url: String,
        #[serde(rename = "otherCleanTime")]
        other_clean_time: i32,
        #[serde(rename = "seeAvs")]
        see_avs: bool,
        #[serde(rename = "anyAvSounds")]
        any_av_sounds: bool,
        #[serde(rename = "groupAvSounds")]
        group_av_sounds: bool,
        category: i32,
    }

    #[derive(Deserialize)]
    struct Observed {
        id: String,
        selection: [i32; 4],
        /// Whether the join stored: `m_landList` shrank, so at least one
        /// parcel was removed. It is not the same as "the join succeeded":
        /// an exception raised by the sends at 1412-1413 leaves the store
        /// written, and `threw` says so.
        stored: bool,
        #[serde(rename = "lastLocalId")]
        last_local_id: i32,
        threw: Option<String>,
        #[serde(rename = "threwMessage")]
        threw_message: Option<String>,
        #[serde(rename = "localIds")]
        local_ids: Vec<i32>,
        parcels: Vec<Land>,
        /// The cell map after the join, run-length encoded in row-major order
        /// as `[local id, count]` pairs.
        #[serde(rename = "gridRuns")]
        grid_runs: Vec<[i32; 2]>,
        /// One entry per seated recording client, in seating order. A refused
        /// join reaches no send, so its entries are empty.
        overlay: Vec<Overlay>,
        /// What `SendLandProperties(0, false, 0, client)` answers for every
        /// parcel the join left in `m_landList`, in local id order. The oracle
        /// makes that call itself — the root loop it stands in for has no root
        /// to walk here — so it covers the stored parcels whether or not the
        /// join stored. The pin's own send is the master's alone (1412); the
        /// frame's test proves the send set, and the replay reads the master's
        /// element out of these.
        properties: Vec<Send>,
    }

    /// One client's overlay packets, each digest over the pin's own 1,024-byte
    /// `byteArray` (`LandManagementModule.cs` 1439, 1464).
    #[derive(Deserialize)]
    struct Overlay {
        packets: Vec<Packet>,
    }

    #[derive(Deserialize)]
    struct Packet {
        sequence: i32,
        sha256: String,
    }

    /// One `SendLandProperties` argument list (`LandObject.cs` 995-999 passes
    /// the first three; the rest are the region's and the prim count module's).
    #[derive(Deserialize)]
    struct Send {
        #[serde(rename = "sequenceId")]
        sequence_id: i32,
        #[serde(rename = "snapSelection")]
        snap_selection: bool,
        #[serde(rename = "requestResult")]
        request_result: i32,
        #[serde(rename = "localId")]
        local_id: i32,
        #[serde(rename = "objectBonus")]
        object_bonus: f32,
        #[serde(rename = "maxPrims")]
        max_prims: i32,
        #[serde(rename = "simMaxPrims")]
        sim_max_prims: i32,
        #[serde(rename = "regionFlags")]
        region_flags: u32,
    }

    /// Every fixture case: the port stores what the pin stored, leaves the
    /// same cell map behind, and refuses exactly what the pin refused.
    #[test]
    fn every_case_matches_the_pin() {
        // The refused-sample cases' reports move the parcel.join-walk counter;
        // the lock keeps the readout test's delta exact.
        let _limits = crate::parcels::limits_lock();
        let fixture = join_fixture();
        assert!(
            fixture.cases.len() >= 20,
            "the fixture carries {} cases",
            fixture.cases.len()
        );
        // The bit the powers table names, read out of the assembly it comes
        // from rather than restated here. The two group cases carry the same
        // fact — a member holding 32768 is admitted and one holding 16384 is
        // refused — but those cases were written from the constant, so this is
        // the assertion that would notice a wrong one.
        assert_eq!(
            edit::powers::LAND_DIVIDE_JOIN,
            fixture.land_divide_join,
            "the powers table's LandDivideJoin bit"
        );
        for row in &fixture.cases {
            check_case(&fixture, row);
        }
    }

    fn check_case(fixture: &Fixture, row: &Row) {
        let case = &row.input.id;
        assert_eq!(case, &row.observed.id, "the row's two halves agree");
        assert_eq!(
            row.observed.selection,
            [
                row.input.west,
                row.input.south,
                row.input.east,
                row.input.north
            ],
            "{case}: the selection"
        );
        let starts: &[Start] = row
            .input
            .parcels
            .as_deref()
            .unwrap_or_else(|| panic!("{case}: the fixture carries no parcels"));
        let actor = match row.input.actor.as_str() {
            "owner" => uuid(&fixture.users.parcel_owner),
            "estate-owner" => uuid(&fixture.users.estate_owner),
            "manager" => uuid(&fixture.users.manager),
            "stranger" | "admin" | "member" => uuid(&fixture.users.stranger),
            other => panic!("{case}: unknown actor {other}"),
        };
        let map = map_from(starts);
        let folded = fold(fixture, row, actor);
        let memberships = |group: Uuid| -> Option<u64> {
            (row.input.member && folded.groups.contains(&group)).then_some(row.input.powers)
        };
        let ctx = divide::DivideContext {
            agent: actor,
            memberships: &memberships,
            administrator: folded.administrator,
            permissions: folded.permissions,
            estate_staff: folded.estate_staff,
            allow_land_join_divide: row.input.allow_land_join_divide,
        };

        let outcome = map.joined(
            row.input.west,
            row.input.south,
            row.input.east,
            row.input.north,
            &ctx,
        );

        // The pin answers a sample it does not hold by throwing out of
        // GetLandObject (1031-1038, 1048) — Join has no catch, so the
        // exception leaves the method and the caller; the port refuses. Neither
        // stores anything, which is the whole observable the two share, and
        // the record names the exception so the difference is visible.
        if let Some(threw) = &row.observed.threw {
            assert!(
                outcome.is_none(),
                "{case}: the pin threw {threw} and stored nothing, the port stored a join"
            );
            assert!(
                row.observed.threw_message.is_some(),
                "{case}: a recorded throw names its exception"
            );
        }
        assert_eq!(outcome.is_some(), row.observed.stored, "{case}: stored");
        if let Some(outcome) = &outcome {
            // The join creates nothing: the master keeps the id it had
            // (1381-1382), so unlike the divide's fresh UUID.Random() (1275)
            // there is no unrepeatable draw to stand in for.
            assert!(
                starts
                    .iter()
                    .any(|start| parcel_id(&start.id) == outcome.master.id),
                "{case}: the master is a parcel the case started"
            );
            // Conservation: the join removed the sampled slaves and left the
            // master and every parcel it did not sample standing, so the
            // removed ids and the recorded survivors account for the started
            // parcels — a port that removed the master too, or left a slave
            // behind, breaks the sum the local-id comparison below reads.
            assert_eq!(
                outcome.removed.len() + row.observed.parcels.len(),
                starts.len(),
                "{case}: the removed and the survivors account for the started"
            );
        }

        let after = outcome.as_ref().map_or(&map, |outcome| &outcome.map);
        let mut local_ids: Vec<i32> = live(after).iter().map(|parcel| parcel.local_id).collect();
        local_ids.sort_unstable();
        assert_eq!(local_ids, row.observed.local_ids, "{case}: local ids");
        assert_eq!(
            local_ids.last().copied().unwrap_or(-1),
            row.observed.last_local_id,
            "{case}: last local id"
        );
        if let Some(outcome) = &outcome {
            // The removed ids are exactly the started ids the join did not
            // leave: the pin's dictionary keeps its other keys, and so does
            // the map's vector.
            let surviving: HashSet<i32> = row.observed.local_ids.iter().copied().collect();
            let mut removed = outcome.removed.clone();
            removed.sort_unstable();
            for id in 1..=i32::try_from(starts.len()).unwrap_or(i32::MAX) {
                if !surviving.contains(&id) {
                    assert!(removed.contains(&id), "{case}: {id} was removed");
                }
            }
        }

        let mut stored: Vec<&Parcel> = live(after).into_iter().collect();
        stored.sort_by_key(|parcel| parcel.local_id);
        assert_eq!(
            stored.len(),
            row.observed.parcels.len(),
            "{case}: the parcel count"
        );
        for (parcel, record) in stored.iter().zip(&row.observed.parcels) {
            assert_record(case, parcel, record, starts);
        }

        // The cell map: the one thing a parcel's fields do not carry, and what
        // both the wire bitmap and the viewer overlay read.
        let runs: i64 = row
            .observed
            .grid_runs
            .iter()
            .map(|run| i64::from(run[1]))
            .sum();
        assert_eq!(
            usize::try_from(runs).unwrap_or(usize::MAX),
            after.cells.len(),
            "{case}: the runs cover the grid once"
        );
        let mut cells: Vec<i32> = Vec::new();
        for run in &row.observed.grid_runs {
            assert!(run[1] >= 0, "{case}: a run of {} cells", run[1]);
            cells.extend(std::iter::repeat_n(run[0], run[1] as usize));
        }
        let expected: Vec<i32> = after.cells.iter().map(|cell| *cell as i32).collect();
        assert_eq!(cells, expected, "{case}: the cell map");

        // The sends. `SendLandUpdateToAvatarsOverMe` (1412) reaches
        // `SendLandUpdateToClient` (995-999), whose call is
        // `SendLandProperties(0, false, 0, client)`; the oracle makes that
        // call for every parcel in `m_landList`, so the elements cover the
        // stored parcels whether or not the join stored, and the three
        // arguments the call fixes are the pin's own. Which parcel the pin
        // sends for — the master's alone — is not observable in the harness
        // (its root loop has no root to walk); the frame's test proves the
        // send set, and the master's element is compared below.
        assert_eq!(
            row.observed
                .properties
                .iter()
                .map(|send| send.local_id)
                .collect::<Vec<_>>(),
            local_ids,
            "{case}: the property sends cover the parcels in the list"
        );
        for send in &row.observed.properties {
            assert_eq!(send.sequence_id, 0, "{case}: sequence id");
            assert!(!send.snap_selection, "{case}: snap selection");
            assert_eq!(send.request_result, 0, "{case}: request result");
        }
        let mut bonuses = row.observed.properties.iter().map(|send| send.object_bonus);
        let bonus = bonuses.next().unwrap_or_default();
        for other in bonuses {
            assert_eq!(other, bonus, "{case}: the region's bonus is one value");
        }
        let mut flags = row.observed.properties.iter().map(|send| send.region_flags);
        if let Some(first) = flags.next() {
            for other in flags {
                assert_eq!(other, first, "{case}: the region's flags are one value");
            }
        }

        // The two prim counts, against the pin's own arithmetic: both scale a
        // recorded area by the region's capacity and bonus over the region's
        // area, round half up and clamp to the capacity — GetParcelMaxPrimCount
        // (446-457) over the parcel's Area, GetSimulatorMaxPrimCount (472-482)
        // over its SimwideArea. The sim-wide figure is the one the join moves,
        // because SendLandUpdateToAvatarsOverMe fires FinalizeLandPrimCountUpdate
        // (1157-1193) at 1009 and a refused join fires nothing.
        let capacity = f64::from(fixture.object_capacity);
        let side = f64::from(fixture.region_size) * f64::from(fixture.region_size);
        for send in &row.observed.properties {
            let record = row
                .observed
                .parcels
                .iter()
                .find(|land| land.local_id == send.local_id)
                .unwrap_or_else(|| {
                    panic!("{case}: element {} names no stored parcel", send.local_id)
                });
            assert_eq!(
                send.max_prims,
                prim_count(record.area, bonus, capacity, side),
                "{case}: parcel {}'s max prims",
                send.local_id
            );
            assert_eq!(
                send.sim_max_prims,
                prim_count(record.simwide_area, bonus, capacity, side),
                "{case}: the sim-wide max prims"
            );
        }
        // The master's element carries the union's figures: the area the pin
        // stored is the element's max-prims input, so a port that left the
        // master's area at a stale value reddens here too.
        if let Some(outcome) = &outcome {
            let master_send = row
                .observed
                .properties
                .iter()
                .find(|send| send.local_id == outcome.master.local_id)
                .unwrap_or_else(|| panic!("{case}: the master has an element"));
            let record = row
                .observed
                .parcels
                .iter()
                .find(|land| land.local_id == outcome.master.local_id)
                .expect("{case}: the master is stored");
            assert_eq!(
                master_send.max_prims,
                prim_count(record.area, bonus, capacity, side),
                "{case}: the master's element carries the union"
            );
        }

        // The overlay: `ForEachClient(SendParcelOverlay)` (1413), which a
        // refused join never reaches and a stored one sends to every client
        // the scene holds. Each digest is over the bytes `ParcelMap::overlay`
        // encodes, so the comparison is against the pin's own packets and not
        // against a transcription of them.
        let recipients = [
            actor,
            if actor == uuid(&fixture.users.stranger) {
                uuid(&fixture.users.other_viewer)
            } else {
                uuid(&fixture.users.stranger)
            },
        ];
        assert_eq!(
            row.observed.overlay.len(),
            recipients.len(),
            "{case}: one recording per seated client"
        );
        for (index, requester) in recipients.into_iter().enumerate() {
            let computed: Vec<(i32, String)> = after
                .overlay(requester, |group| {
                    row.input.member && folded.groups.contains(&group)
                })
                .map(|packet| (packet.sequence_id, upper_hex(&packet.data)))
                .collect();
            let recorded: Vec<(i32, String)> = row.observed.overlay[index]
                .packets
                .iter()
                .map(|packet| (packet.sequence, packet.sha256.clone()))
                .collect();
            if row.observed.stored {
                assert!(
                    !computed.is_empty(),
                    "{case}: a stored join sends an overlay"
                );
                assert_eq!(recorded, computed, "{case}: client {index}'s overlay");
            } else {
                assert!(
                    recorded.is_empty(),
                    "{case}: a refused join reaches no send at 1413"
                );
            }
        }
    }

    /// `LandObject.cs` 446-457 and 472-482: a quantity's area scaled by the
    /// region's capacity and bonus over the region's area in square metres,
    /// rounded half up by the `+ 0.5` the pin adds before its `(int)`, and
    /// clamped to the capacity.
    fn prim_count(quantity: i32, bonus: f32, capacity: f64, side: f64) -> i32 {
        let scaled = f64::from(quantity) * capacity * f64::from(bonus) / side + 0.5;
        (scaled as i32).min(capacity as i32)
    }

    /// The recorded digest's own spelling: `Convert.ToHexString` over the pin's
    /// packet bytes, upper case and no separator.
    fn upper_hex(bytes: &[u8; 1024]) -> String {
        use sha2::{Digest, Sha256};
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let mut out = String::with_capacity(64);
        for byte in Sha256::digest(bytes) {
            out.push(HEX[usize::from(byte >> 4)] as char);
            out.push(HEX[usize::from(byte & 15)] as char);
        }
        out
    }

    /// Every recorded field, against the parcel the port stored.
    ///
    /// Two the record does not carry are not compared: `SimwidePrims`, for
    /// which Ferroan keeps no per-parcel prim count, and the media details, the
    /// claim, the auction and the access list, which the oracle leaves at their
    /// `LandData` defaults on both sides.
    fn assert_record(case: &str, parcel: &Parcel, record: &Land, starts: &[Start]) {
        assert_eq!(parcel.local_id, record.local_id, "{case}: local id");
        assert_eq!(parcel.owner, uuid(&record.owner_id), "{case}: owner");
        assert_eq!(parcel.group, uuid(&record.group_id), "{case}: group");
        assert_eq!(
            parcel.group_owned, record.is_group_owned,
            "{case}: group owned"
        );
        assert_eq!(parcel.name, record.name, "{case}: name");
        assert_eq!(
            parcel.description, record.description,
            "{case}: description"
        );
        assert_eq!(parcel.flags, record.flags, "{case}: flags");
        assert_eq!(parcel.area, record.area, "{case}: area");
        assert_eq!(parcel.aabb_min, record.aabb_min, "{case}: box minimum");
        assert_eq!(parcel.aabb_max, record.aabb_max, "{case}: box maximum");
        assert_eq!(
            parcel.simwide_area, record.simwide_area,
            "{case}: simwide area"
        );
        assert_eq!(parcel.dwell, record.dwell, "{case}: dwell");
        assert_eq!(
            parcel.landing_type, record.landing_type,
            "{case}: landing type"
        );
        assert_eq!(
            parcel.location, record.user_location,
            "{case}: landing point"
        );
        assert_eq!(parcel.look_at, record.user_look_at, "{case}: look at");
        assert_eq!(parcel.sale_price, record.sale_price, "{case}: sale price");
        assert_eq!(parcel.pass_price, record.pass_price, "{case}: pass price");
        assert_eq!(parcel.pass_hours, record.pass_hours, "{case}: pass hours");
        assert_eq!(
            &*parcel.music_url,
            record.music_url.as_str(),
            "{case}: music url"
        );
        assert_eq!(
            parcel.other_clean_time, record.other_clean_time,
            "{case}: clean time"
        );
        assert_eq!(parcel.see_avs, record.see_avs, "{case}: see avatars");
        assert_eq!(
            parcel.any_av_sounds, record.any_av_sounds,
            "{case}: any av sounds"
        );
        assert_eq!(
            parcel.group_av_sounds, record.group_av_sounds,
            "{case}: group av sounds"
        );
        assert_eq!(parcel.category, record.category, "{case}: category");

        // The GlobalID. The join creates nothing — the master keeps the id it
        // had (1381-1382, 917) — so every stored parcel carries the id the
        // case named, at the position the case's list gave it.
        let named = usize::try_from(record.local_id)
            .ok()
            .and_then(|id| id.checked_sub(1))
            .and_then(|index| starts.get(index));
        match named {
            Some(start) => {
                assert_eq!(
                    parcel_id(&start.id),
                    uuid(&record.global_id),
                    "{case}: the record's id is the case's"
                );
                assert_eq!(
                    parcel.id,
                    uuid(&record.global_id),
                    "{case}: the stored parcel keeps its global id"
                );
            }
            None => panic!("{case}: record {} names no started parcel", record.local_id),
        }
    }

    /// The region's parcels before the join, built the way the oracle builds
    /// them: `AddLandObject` (739-828) over the rectangles the case's bitmap
    /// covers, then `ForceUpdateLandInfo` (1188-1192) for the area and the box.
    /// `update_geometry(None)` stands in for the oracle scene's absent
    /// `Heightmap`, which is what makes the recorded box's Z zero on both sides.
    fn map_from(starts: &[Start]) -> ParcelMap {
        // INFALLIBLE: 256 is inside the edge range `check_edge` accepts.
        #[allow(clippy::expect_used)]
        let mut map = ParcelMap::empty([256, 256]).expect("region");
        for start in starts {
            let mut parcel = Parcel::estate_land(uuid(&start.owner_id), 1);
            parcel.id = parcel_id(&start.id);
            parcel.name = start.name.clone();
            parcel.flags = start.flags;
            parcel.dwell = start.dwell;
            parcel.landing_type = start.landing_type;
            parcel.sale_price = start.sale_price;
            parcel.pass_price = start.pass_price;
            parcel.pass_hours = start.pass_hours;
            parcel.music_url = Arc::from(start.music_url.clone().unwrap_or_default());
            parcel.other_clean_time = start.other_clean_time;
            if let Some(group) = start.group_id.as_deref() {
                parcel.group = uuid(group);
            }
            parcel.group_owned = start.group_owned;
            if let Some(location) = start.location {
                parcel.location = location;
            }
            if let Some(look_at) = start.look_at {
                parcel.look_at = look_at;
            }
            parcel.local_id = map.parcels.len() as i32 + 1;
            let id = parcel.local_id as u32;

            // The oracle's bitmap helper: each bound divided by the land unit,
            // clamped to the grid, east and north exclusive.
            let side = map.width as i32;
            let cell = |metres: i32| (metres / divide::LAND_UNIT).clamp(0, side);
            let (west, east) = (cell(start.west), cell(start.east));
            let (south, north) = (cell(start.south), cell(start.north));
            let mut area = 0;
            {
                let cells = Arc::make_mut(&mut map.cells);
                for y in south..north {
                    for x in west..east {
                        cells[(y * side + x) as usize] = id;
                        area += 16;
                    }
                }
            }
            parcel.area = area;
            map.parcels.push(parcel);
        }
        map.update_geometry(None);
        map
    }

    /// The region's folded answers and the groups the membership rule reads.
    struct Folded {
        administrator: bool,
        permissions: PermissionMode,
        estate_staff: bool,
        groups: Vec<Uuid>,
    }

    /// The region's answers, folded as the frame folds them: `IsGridAdministrator`
    /// (PermissionsModule.cs 641-660) over the case's user level, the estate rule
    /// (`IsEstateManagerOrOwner`, EstateSettings.cs 376-379), and the mode the
    /// module's absence answers (`Scene.Permissions.cs` 911-923, 942-953).
    fn fold(fixture: &Fixture, row: &Row, actor: Uuid) -> Folded {
        let settings = &fixture.settings;
        let input = &row.input;
        let allow_grid_admins = settings.force_grid_gods_only || settings.allow_grid_gods;
        let region_owner_is_admin = !settings.force_grid_gods_only && settings.region_owner_is_god;
        let region_manager_is_admin =
            !settings.force_grid_gods_only && settings.region_manager_is_god;
        let estate_staff = actor == uuid(&fixture.users.estate_owner)
            || (input.estate_managers && actor == uuid(&fixture.users.manager));
        let grid_admin = allow_grid_admins && input.user_level >= 200;
        let administrator = !input.no_permissions_module
            && !actor.is_nil()
            && ((region_owner_is_admin && actor == uuid(&fixture.users.estate_owner))
                || (region_manager_is_admin && estate_staff)
                || grid_admin);
        let permissions = if input.no_permissions_module {
            PermissionMode::NoModule
        } else if settings.serverside_object_permissions {
            PermissionMode::Enforce
        } else {
            PermissionMode::Bypass
        };
        // The groups proxy answers a membership for a group the case's parcels
        // carry (`MemberOf`), and the case's `member` flag stands in for the
        // membership row's existence, which is all `IsGroupMember`
        // (PermissionsModule.cs 530-544) reads of it.
        let groups: Vec<Uuid> = input
            .parcels
            .iter()
            .flatten()
            .filter_map(|start| start.group_id.as_deref())
            .map(uuid)
            .collect();
        Folded {
            administrator,
            permissions,
            estate_staff,
            groups,
        }
    }
}
