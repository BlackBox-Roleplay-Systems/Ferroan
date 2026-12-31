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
//   Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveReadRequest.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandChannel.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The frame half of an OAR load's parcels (Q221, row P2.0e4.6b): the install
//! behind [`TerrainFrame::oar_parcels_install`], and the store drain the pin's
//! two land events need.
//!
//! [`crate::parcels::load_parcels`] is the pin's `LoadParcels`
//! (`ArchiveReadRequest.cs` 884-1030 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and runs off the frame thread,
//! because it reads an archive and asks the owner services; it answers a
//! [`crate::parcels::ParcelLoad`]. This file is what the pin runs after it on
//! the console thread — `LandChannel.Clear` (`LandManagementModule.cs`
//! 874-897) and the handler `TriggerIncomingLandDataFromStorage` raises there,
//! `EventManagerOnIncomingLandDataFromStorage` (1905-1984) — on the frame
//! thread, over that answer. The grid itself is
//! [`crate::parcels::installed_oar`], the map's own half; what is left here is
//! the three things a map cannot do: the removal events for the parcels `Clear`
//! dropped, the store events `TriggerLandObjectAdded` fires for the ones it
//! added, and the viewer sends.
//!
//! The order is the pin's. `Clear` resets the grid (885), stores the default
//! parcel it sets up (887-888, through `AddLandObject`'s
//! `TriggerLandObjectAdded` at 825) and then fires every old parcel's removal
//! (890-895); the handler adds the archive's parcels and the merge's kept
//! ones, runs its auto-extend and auto-create loop over whatever cells are
//! left, fires each added parcel (1974-1978) and ends with the simwide recount
//! (1980). Ferroan's parcel map is immutable and replaced wholesale, so there
//! is no per-parcel event to hang on: the removals go out as one list read
//! from the map the load replaces, and the stores are queued from the map it
//! is replaced with, in local id order — which is the order `AddLandObject`
//! assigned them in and therefore the pin's. `write_land` runs a message's
//! removals before its store, so a merge-kept parcel, whose `GlobalID` is both
//! removed and stored, reaches the table in that order whether the two
//! flushes stay apart or a full channel collapses them onto one message.
//!
//! The stores are offered to [`crate::persist::LandQueue`] a bounded number at a
//! time. `region.land-stores` bounds the pending list at
//! [`crate::persist::MAX_PENDING_LAND_STORES`] and the backup channel itself is
//! four deep, so a load offering every store in one frame would have its tail
//! refused and lose rows: [`Scene::oar_parcels_tick`] tops the list up each
//! frame with only the room the bound leaves, which is why this path adds no
//! limit id of its own. The tick runs beside the object load's, in the frame
//! loop. Its list holds local ids and the `GlobalID` each named when the load
//! installed them, because a join renumbers
//! (`parcels/join.rs` 493): one whose slot has moved on is skipped rather than
//! storing a different parcel's row under this parcel's key, and the mutation
//! that moved it is the one that stores it. A parcel that moved past the end of
//! the list would then wait for its next edit; docs/found/Q221.md records the
//! window.
//!
//! Viewers get `SendLandUpdateToAvatarsOverMe` for every parcel in the new map,
//! as 1982-1983 does, and no `ParcelOverrides`: the pin's storage path sends no
//! overlay — of its twelve live `SendParcelOverlay` sites, eleven in
//! `LandManagementModule.cs` and the forwarding one at `LandChannel.cs` 171,
//! none is in this path, and the nearest is the agent-arrival send at 507 behind
//! its `if (overlay)` — and its only other trigger, `TriggerRegionInfoChange`
//! (`EstateManagementModule.cs` 220-226), pushes an estate covenant and nothing
//! to a client. docs/found/Q221.md records the stale overlay that leaves.

use super::*;

use std::collections::VecDeque;

/// What an OAR parcel install did (Q221).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OarParcelApplied {
    /// Parcels the region's map holds after the install: the archive's, the
    /// merge's kept ones and any the auto-create loop generated. A
    /// [`crate::parcels::ParcelLoad::Unchanged`] load answers zero, because it
    /// changes nothing.
    pub installed: usize,
    /// Parcels the map held before the install: `LandChannel.Clear` fired a
    /// removal for each (894) and the store was queued for each.
    pub removed: usize,
}

impl TerrainFrame {
    /// Install a resolved OAR parcel load (Q221).
    ///
    /// The archive is read and resolved before this:
    /// [`crate::parcels::load_parcels`] is the pin's `LoadParcels` and runs off
    /// the frame thread, so the region owns the order the pin's tail gives —
    /// parcels before objects (`ArchiveReadRequest.cs` 561-562) and both before
    /// the region settings' change trigger (568).
    ///
    /// The answer carries what the install did, and arrives once the frame has
    /// applied it. [`TerrainError::Stopped`] is the region's own stop and means
    /// nothing about the load happened; the stores themselves reach the
    /// database over the following frames and are not part of this answer.
    pub fn oar_parcels_install(
        &self,
        load: crate::parcels::ParcelLoad,
    ) -> Result<Pending<OarParcelApplied>, TerrainError> {
        let (reply, done) = pending();
        self.request(Request::OarParcelsInstall { load, reply })?;
        Ok(done)
    }
}

impl Scene {
    /// `Clear(setup_default)` and `TriggerIncomingLandDataFromStorage` over one
    /// resolved load: the swap, the two queues and the pin's sends.
    pub(super) fn oar_parcels_install(
        &mut self,
        load: crate::parcels::ParcelLoad,
        reply: oneshot::Sender<OarParcelApplied>,
    ) {
        let Some(current) = self.parcels.clone() else {
            // A scene with no parcel map holds no parcels and cannot install
            // any. `open_scene` always gives one, so this is the shutdown
            // window and not a load that failed halfway.
            log::warn!(
                "ferroan-scene: an OAR parcel load arrived at a scene holding no parcel map; nothing was installed"
            );
            let _ = reply.send(OarParcelApplied::default());
            return;
        };
        let Some(installed) = crate::parcels::installed_oar(&current, &load, parcel_claim_now())
        else {
            // `ParcelLoad::Unchanged`: no parcel file reached `LoadParcels`, so
            // the pin never ran its `Clear` and never ran its adds either.
            let _ = reply.send(OarParcelApplied::default());
            return;
        };
        // `Clear`'s removals (894), read from the map the load replaces. The
        // list is bounded by `region.land-removals`, whose ceiling is
        // `region.parcels`, so one load's old parcels always fit in a single
        // call and no top-up is needed here.
        let removed: Vec<Uuid> = current.parcels().iter().map(|parcel| parcel.id).collect();
        let applied = OarParcelApplied {
            installed: installed.parcels().len(),
            removed: removed.len(),
        };
        // The adds' stores (1977), in the order `AddLandObject` gave them.
        let stores: VecDeque<(i32, Uuid)> = installed
            .parcels()
            .iter()
            .map(|parcel| (parcel.local_id, parcel.id))
            .collect();
        let next = Arc::new(installed);
        self.parcels = Some(Arc::clone(&next));
        self.oar_parcels = stores;
        // `Clear`'s own order, which is not the join's. `CreateDefaultParcel`
        // (888) ends in `AddLandObject`'s `TriggerLandObjectAdded` (825), so
        // the default parcel `Clear` sets up is **stored before** the removal
        // loop at 890-895 runs, and the parcels the handler adds are stored
        // after it (1974-1978). A map `Clear` set up holds that parcel and
        // nothing else: no archive parcel was loaded, so the leading fill
        // covers every cell and `AddLandObject` refuses each kept parcel as an
        // overlap (769-793) — the refusal the fixture's `merge-no-land`
        // records. So the tick's first offer is the default parcel's store and
        // the removals follow it; for every other load the removals lead, as
        // they do here.
        let setup_default = matches!(
            &load,
            crate::parcels::ParcelLoad::Replace {
                setup_default: true,
                ..
            }
        );
        if setup_default {
            self.oar_parcels_tick();
            self.queue_land_removals(removed);
        } else {
            self.queue_land_removals(removed);
            // Fill what the bound leaves now rather than a frame later: the
            // pin's adds and their stores are one run, and a load that fits
            // should not wait a tick to reach the database.
            self.oar_parcels_tick();
        }
        // `foreach (ILandObject lo in AllParcels())
        //     lo.SendLandUpdateToAvatarsOverMe();` (1982-1983). Every parcel in
        // the new map, not only the archive's: the auto-create remainder is a
        // parcel of the new map too and its avatars get its properties. Each
        // send carries the parcel's own id, name, description, flags, media and
        // area, so a standing avatar reads the new About Land without logging in
        // again. No overlay follows — see the module doc.
        for parcel in next.parcels() {
            self.send_land_update_over(parcel.local_id);
        }
        let _ = reply.send(applied);
    }

    /// One frame's share of a load's stores (Q221), beside
    /// `Scene::oar_objects_tick` in the frame loop.
    ///
    /// Offers only the room [`crate::persist::MAX_PENDING_LAND_STORES`] leaves,
    /// so `region.land-stores` never refuses on this path and the bound reports
    /// nothing it did not have to.
    pub(super) fn oar_parcels_tick(&mut self) {
        if self.oar_parcels.is_empty() {
            return;
        }
        let Some(map) = self.parcels.clone() else {
            // The map went with the scene and nothing is left to store from.
            self.oar_parcels.clear();
            return;
        };
        while !self.oar_parcels.is_empty() {
            // The room the bound leaves, read the way
            // `crate::persist::land_stores_accepted` reads it but without
            // calling it: that helper reports the excess it refuses, and this
            // loop never offers one, so a full list ends the tick quietly and
            // the rest of the load waits for the next frame.
            let pending = u64::try_from(self.land_queue.pending.len()).unwrap_or(u64::MAX);
            if pending >= crate::persist::MAX_PENDING_LAND_STORES {
                return;
            }
            let Some((local_id, want)) = self.oar_parcels.pop_front() else {
                break;
            };
            // The slot still holds the parcel the load installed it for. A join
            // renumbers the vector, and storing under this key what is now
            // there would write another parcel's row over this one's.
            if !map
                .by_local_id(local_id)
                .is_some_and(|parcel| parcel.id == want)
            {
                continue;
            }
            if let Some(land) = Self::stored_land_write(&map, local_id) {
                self.queue_land_write(land);
            }
        }
    }
}

/// The claim time the pin's `Util.UnixTimeSinceEpoch` would give the parcels
/// `TriggerIncomingLandDataFromStorage` generates, read the way
/// [`crate::parcels::open_stored_parcels`] reads the one its generated default
/// gets, so a parcel a load creates and a parcel a startup creates carry the
/// same field from the same clock.
fn parcel_claim_now() -> i32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32
}
