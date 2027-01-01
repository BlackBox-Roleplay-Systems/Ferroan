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
// Also cited, and carrying no notice of its own:
//   Source/OpenSim.Framework.Console/ConsoleBase.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//   Source/OpenSim.Framework.Console/ConsoleBase.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Framework/LandData.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//   Source/OpenSim.Region.CoreModules/World/Land/PrimCountModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The land console's doors (Q703): the region's posts into the frame for a
//! `land clear` and a `land show`, and what the frame answers each —
//! `Scene::apply_land_clear`'s reset and `Scene::land_snapshot`'s live read.
//!
//! This file exists while `frame.rs` is being split (Q795c moves the
//! `impl Scene` banner groups into `frame/scene_<area>.rs`): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line, the
//! `Request` variants, the doors and the dispatch arms, per the busy-file rule
//! the dispatcher set for this item. The map the reset leaves is
//! [`crate::parcels::clear`], and the commands are
//! `crates/ferroan-region/src/land_console.rs`.
//!
//! `land show` reads the region through [`TerrainFrame::land_snapshot`] and not
//! through [`TerrainFrame::parcels`]: that handle is the **load-time** map, an
//! edit replaces the scene's own copy and leaves it alone, so a report built from
//! it answers with the parcels the region started with. The region handle rides
//! that same read as [`crate::land_console::LandSnapshot::region_handle`], filled
//! from `Scene.region_handle` — the field [`TerrainFrame::region_handle`] answers —
//! because both of the report legs' fake ids need it and the summary prints one
//! per parcel, so a report that posted it per row would block on the frame loop
//! once for every parcel the region holds. That door stays for the callers that
//! are not building a report; it is no longer what the fake id reads. The builders
//! and the four OpenMetaverse name tables are
//! `crates/ferroan-region/src/land_console.rs`, and the recording that measures
//! them is `fixtures/god-land/observations.json`'s `landConsole` group
//! (docs/found/Q703.md).

use super::*;

impl TerrainFrame {
    /// `land clear` (Q703). One door with an answer, because the pin's handler
    /// runs `Clear(true)` (874-897) on the console thread and only then prints
    /// what it did (`LandManagementModule.cs` 2726-2729): the region's console
    /// handler blocks on this and answers with the pin's own line once the
    /// reset has run and its two queues have been offered.
    ///
    /// The question the pin asks before this (`ConsoleBase.Prompt`,
    /// `ConsoleBase.cs` 142-151) is asked by the handler, not here, because it
    /// belongs to the console session and not to the region.
    pub fn land_clear(&self) -> Result<Pending<crate::land_console::LandCleared>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::LandClear { reply })?;
        Ok(answer)
    }

    /// `land show`'s one live read (Q703). One door per report call, because
    /// both of the pin's legs read the region as it is: `HandleShowCommand`
    /// (`LandManagementModule.cs` 2755 and 2783 at Pin10) takes `m_landList`
    /// under its lock and builds the whole report from what it holds, while
    /// [`TerrainFrame::parcels`] is the **load-time** copy an edit never moves.
    /// A reset followed by `land show` therefore has to answer through here or
    /// it prints the parcel the region started with and refuses the id the
    /// reset just gave it.
    ///
    /// `None` is the scene holding no parcel map — the window `open_scene` has
    /// not finished, or a shutdown — and the handler serves it as a region with
    /// no parcels, the answer [`TerrainFrame::parcels`] already gave.
    pub fn land_snapshot(
        &self,
    ) -> Result<Pending<Option<crate::land_console::LandSnapshot>>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::LandSnapshot { reply })?;
        Ok(answer)
    }
}

impl Scene {
    /// `LandManagementModule.Clear(setupDefaultParcel: true)` (874-897) over
    /// this region's parcels: the swap, the two queues and the sends.
    ///
    /// The reset itself is [`crate::parcels::clear`], which is `ResetSimLandObjects`
    /// (291-306) and `CreateDefaultParcel` (312-325) and answers both the map it
    /// leaves and the global ids it dropped.
    ///
    /// The two queues run in `Clear`'s own order, which is not the join's:
    /// `CreateDefaultParcel` (888) ends in `AddLandObject`'s `TriggerLandObjectAdded`
    /// (825), which `Scene.cs` 953 wires to `StoreLandObject`, so the default
    /// parcel is **stored before** the removal loop at 890-895 runs — the order
    /// `frame/oar_parcels.rs` keeps for the same call. The two sets are disjoint
    /// parcels: the reset's parcel is a new `LandData` and so a new random global
    /// id (`LandData.cs` 748), not one of the parcels it replaced, so no row is
    /// written over another and what the order decides is only the state a crash
    /// leaves behind. `write_land` runs a message's removals before its store, so
    /// a store and a removal set that collapse onto one message reach the table
    /// removals first either way.
    ///
    /// The pin's `Clear` sends nothing to a viewer — `SendLandUpdateToAvatarsOverMe`
    /// is called at 1320-1321, 1412 and 1983 and from `LandObject.cs` 2040,
    /// 2065 and 2166, and `ForEachClient(SendParcelOverlay)` at eleven other
    /// sites, and none of them is inside `Clear`, `ResetSimLandObjects` or
    /// `CreateDefaultParcel`. The sends below are Ferroan's own addition, which
    /// the row asks for ("the parcel reset with its messages to the viewers"):
    /// a viewer here reads its parcel state on `AgentMovementComplete` alone, so
    /// an avatar standing on the region would otherwise go on showing parcels
    /// that no longer exist until it moved or logged in again. docs/found/Q703.md
    /// records the divergence.
    ///
    /// `heightmap` is the terrain this frame's run loop owns, and the reset's
    /// parcel is built over it: `UpdateGeometryValues` samples
    /// `m_scene.Heightmap` for both box corners (`LandObject.cs` 1309 and 1327
    /// at Pin10), so a region with hills whose corners stand at 22 m and 31 m
    /// answers those two numbers and not a zero, which is what the parcel
    /// properties a standing viewer is sent then carry.
    pub(super) fn apply_land_clear(
        &mut self,
        heightmap: Option<&Heightmap>,
    ) -> crate::land_console::LandCleared {
        let region = self.region_info.sim_name.clone();
        let Some(current) = self.parcels.clone() else {
            // A scene with no parcel map holds no parcels and cannot reset any.
            // `open_scene` always gives one, so this is the shutdown window and
            // not a clear that failed halfway.
            log::warn!(
                "ferroan-scene: a land clear arrived at a scene holding no parcel map; nothing was reset"
            );
            return crate::land_console::LandCleared {
                region,
                refusal: Some(crate::land_console::LandClearRefusal::NoParcelMap),
                ..Default::default()
            };
        };
        let crate::parcels::clear::Cleared { map, removed } =
            current.cleared(land_claim_now(), heightmap);
        let local_id = map.default_local_id().unwrap_or_default();
        let parcels = map.parcels().len();
        let next = Arc::new(map);
        // 888's store, then 890-895's removals. One clear's own old parcels
        // always fit the `region.land-removals` bound, whose ceiling is
        // `region.parcels` — but the list they join may already hold removals
        // the writer has not taken, and the two together are what the bound
        // covers.
        let land = Self::stored_land_write(&next, local_id);
        // **Reserve the reset's store before the map is published** (Q703). The
        // pin's `Clear` stores and deletes synchronously on its own thread, so
        // it has no leg where the row is lost; Ferroan's frame posts to a writer
        // that may be behind, and publishing the map first turns a full queue
        // into a parcel a restart loses. `queue_land_write` would refuse the
        // store on `region.land-stores` and go on, then `queue_land_removals`
        // would cancel the pending writes for the parcels this clear drops and
        // glue the deletions to whatever is left — the old rows deleted, the new
        // one never stored, and the handler answering success. The drain comes
        // first for the reason `queue_land_write` gives: a store the writer can
        // take now is not refused by the bound.
        if land.is_some() {
            self.flush_pending_land();
            if crate::persist::land_stores_accepted(self.land_queue.pending.len(), 1) == 0 {
                log::warn!(
                    "ferroan-scene: a land clear arrived behind {store} pending land stores the writer has not taken; nothing was reset",
                    store = self.land_queue.pending.len()
                );
                return crate::land_console::LandCleared {
                    region,
                    refusal: Some(crate::land_console::LandClearRefusal::WriterFull),
                    ..Default::default()
                };
            }
        }
        // **Reserve the deletions too** (Q703). The pin's `Clear` fires
        // `TriggerLandObjectRemoved` for every old id (890-895) and has no leg
        // where one is lost; Ferroan's `requeue_removals` keeps only the prefix
        // of a list that fits `region.land-removals`, so a clear behind a
        // pending list with room for none of the new ones would publish the map,
        // answer success naming every parcel it dropped, and silently truncate
        // the overflow's deletions away — the old rows surviving the drain and
        // returning on the restart. Between this check and `queue_land_removals`
        // the only flushes are the store's own above and the ones inside
        // `queue_land_write`, and a flush takes the whole list at once: it
        // either sends it, emptying the list, or hands the whole of it back, so
        // whatever fits here still fits there and no row is dropped in between.
        if crate::persist::land_removals_accepted(self.land_queue.removals.len(), removed.len())
            != removed.len()
        {
            log::warn!(
                "ferroan-scene: a land clear arrived behind {held} pending land removals the writer has not taken; nothing was reset",
                held = self.land_queue.removals.len()
            );
            return crate::land_console::LandCleared {
                region,
                refusal: Some(crate::land_console::LandClearRefusal::WriterFull),
                ..Default::default()
            };
        }
        self.parcels = Some(Arc::clone(&next));
        if let Some(land) = land {
            self.queue_land_write(land);
        }
        self.queue_land_removals(removed.clone());
        // `frame/oar_parcels.rs`'s walk over the new map, which for a cleared
        // region is the one parcel every avatar stands over, and
        // `apply_parcel_divide`'s overlay to every client, because the overlay
        // is what lists the parcels a viewer can see and every one of them just
        // changed.
        for parcel in next.parcels() {
            self.send_land_update_over(parcel.local_id);
        }
        for (agent, _local) in self.viewer_order() {
            self.send_parcel_overlay(agent);
        }
        crate::land_console::LandCleared {
            region,
            reset: true,
            parcels,
            local_id,
            removed,
            refusal: None,
        }
    }

    /// `land show`'s one live read (Q703), the five inputs both report legs take
    /// off the scene as it is now. `None` is the shutdown window `open_scene` has
    /// not finished, and the handler serves it as a region with no parcels.
    ///
    /// The region handle is `Scene.region_handle`, the field
    /// [`TerrainFrame::region_handle`] answers, and it rides this post rather than
    /// a second one per report: both fake-id columns need it, the summary prints
    /// one per parcel, and a report that posted it per row would block on the frame
    /// loop once for every parcel the region holds.
    ///
    /// The counts are [`Scene::prim_tally`]'s, which is `PrimCountModule`'s walk
    /// over the region's objects (`PrimCountModule.cs` 229-244 and its
    /// `PrimCounts` class 483-557 at Pin10) keyed by parcel global id — the key
    /// `LandManagementModule.cs` 751 hands `GetPrimCounts`. A parcel the map holds
    /// but no prim stands on answers the zero counts `PrimCounts`' default does,
    /// which is what `GetParcelCounts` gives for a parcel with no entries.
    ///
    /// The endpoints are one pass over the map's own grid
    /// ([`crate::parcels::ParcelMap::parcel_endpoints`]) and not a walk of the
    /// parcels beside it, so the summary leg's 2783-2803 loop stays linear in the
    /// region's parcels rather than quadratic in parcels-times-cells.
    pub(super) fn land_snapshot(&self) -> Option<crate::land_console::LandSnapshot> {
        let map = Arc::clone(self.parcels.as_ref()?);
        Some(crate::land_console::LandSnapshot {
            region_handle: self.region_handle,
            object_capacity: self.parcel_region.object_capacity,
            object_bonus: self.parcel_region.object_bonus,
            prim_counts: self.prim_tally(),
            endpoints: map.parcel_endpoints(),
            map,
        })
    }
}

/// The claim time the pin's `Util.UnixTimeSinceEpoch` gives the parcel
/// `CreateDefaultParcel` (323) makes, read the way
/// [`crate::parcels::open_stored_parcels`] reads the one a startup's generated
/// default gets and the way `frame/oar_parcels.rs`'s `parcel_claim_now` reads
/// the one a load makes, so a parcel a clear creates and a parcel either of
/// those creates carries the same field from the same clock.
fn land_claim_now() -> i32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32
}
