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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (HandleEstateChangeInfo 2216-2277 and handleEstateChangeInfoCap
//       2280-2306, both bodies in the order this file runs them)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (ClearAllParcelEnvironments 6334-6342)
//   Source/OpenSim.Region.CoreModules/World/Land/LandChannel.cs
//     (ClearAllEnvironments 216-221)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (StoreEnvironment 2152-2168, SendLandUpdateToAvatarsOverMe 1002-1026)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q716's estate flag write: the frame half of
//! `HandleEstateChangeInfo` (`EstateManagementModule.cs` 2216-2277) and of
//! `handleEstateChangeInfoCap` (2280-2306).
//!
//! Q795c moved this group out of `crate::frame` before it had a body, so the
//! row's two methods land here and not in `frame.rs`, and `frame.rs` carries
//! only the module declaration, the [`Request`] variant and its one arm. The
//! measurement behind the split is in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).
//!
//! Both handlers run in the pin's order and this is their shape:
//!
//! 1. read `AllowEnvironmentOverride` **before** anything is assigned (2218,
//!    2287) — the guard's first half, and the only read either body makes of
//!    the state it is about to change;
//! 2. assign the settings ([`EstateFlagWrite::apply`], the nine at 2220-2266
//!    and the seven at 2289-2298);
//! 3. `Scene.EstateDataService.StoreEstateSettings` (2268, 2300) — Q723 gives
//!    this its writer. The store is still not *here*, because the frame loop
//!    thread makes no database round trip (D39):
//!    [`Scene::admit_estate_write`] queues the whole row the live model now
//!    holds, over the base the region loaded, and the region's estate writer
//!    stores it. Admission and storage are therefore two moments, and a queue
//!    that is full leaves the model changed and the row not, reported under
//!    `estate.write-queue`;
//! 4. the parcel environments clear when the override went from allowed to
//!    disallowed (2270-2273, 2301-2302);
//! 5. `TriggerEstateInfoChange` (2275, 2304) — no arm, see below;
//! 6. the UDP path alone sends `SendDetailedEstateData` (2277), the one
//!    `estateupdateinfo` packet and none of the four `setaccess` lists.
//!
//! Three parts of steps 4 and 5 have no Ferroan counterpart, and all three
//! are recorded in [docs/found/Q716.md](../../../../docs/found/Q716.md)
//! rather than papered over:
//!
//! - `Scene.ClearAllParcelEnvironments` (`Scene.cs` 6334-6342) is
//!   `LandChannel.ClearAllEnvironments()` **and** `envM.WindlightRefresh(1,
//!   false)`, behind `if(LandChannel is not null && envM is not null)`. The
//!   first half is the parcel rows and is ported; the second is the viewer
//!   signal — per root presence, `HandleRegionInfoRequest`, a
//!   `WindlightRefreshEvent` or a light-share send, on the viewer's own caps
//!   bits (`EnvironmentModule.cs` 259-288) — and `WindlightRefresh` is Q5.80d's,
//!   which `environment_module.rs`'s own document lists as not ported. The OAR
//!   settings walk already treats it the same way: a signal on its outcome
//!   that a later row turns into packets (`oar/settings.rs` 123-124 and 220-221).
//!   The `envM is not null` term has no arm either, the environment module
//!   being a value the region holds and not a registered module interface this
//!   crate can ask for.
//! - `StoreEnvironment`'s per-parcel pair (2163-2167) is `UpdateLandObject`
//!   and `SendLandUpdateToAvatarsOverMe`, run only where the version moved.
//!   The send is `send_land_update_over_me`, the port of that walk —
//!   roots only, only the avatars over the parcel, sequence 0 and no snap —
//!   and where the pin runs it uncapped for every moved parcel, the frame
//!   budgets it at [`MAX_ESTATE_CLEAR_WALKS`] (`region.estate-clear-walks`)
//!   and drops the remainder with a readout. `UpdateLandObject`'s in-memory
//!   half — `LandManagementModule.UpdateLandObject` (`LandManagementModule.cs`
//!   252-275) swapping `land.LandData` (265) — is the `ParcelMap`
//!   replacement the clear returns. Its event half has no arm:
//!   `TriggerLandObjectUpdated` (274) forwards to `TriggerLandObjectAdded`
//!   (`EventManager.cs` 2057-2060), and the scene binds that event to
//!   `simDataService.StoreLandObject` (`Scene.cs` 953), which writes the
//!   `land` row with the `environment` column — a null environment as the
//!   empty string (`SQLiteSimulationData.cs` `fillLandRow` 2439) — so the
//!   pin persists the clear and this port drops it in memory only. The
//!   event's other subscribers are unwired with it: `PrimCountModule`'s
//!   prim-count taint (`PrimCountModule.cs` 90) and the script engine's
//!   `OnLandObjectChanged` (`PhloxEngine.cs` 479). The writer row is
//!   P2.0e4.w1 (Q224), which owns the event-to-store wiring, and the
//!   parcel-store reopens are P5.1c (Q648) and P5.4d (Q702).
//! - `TriggerEstateInfoChange` (210-213) raises `OnEstateInfoChange`, whose
//!   one subscriber in the pin is `EstateModule.OnEstateInfoChange`
//!   (`EstateModule.cs` 206-214) handing the estate to
//!   `m_EstateConnector.SendUpdateEstate` — the estate connector, P5.17c
//!   (Q725). Nothing else listens, so the trigger has no observable effect
//!   inside this crate; the region layer's estate change cap runs it after the
//!   write completes, and this row adds no seam for one.
//!
//! [`Request`]: crate::frame::Request

use super::*;

use crate::estate_flag_write::{EstateFlagInput, EstateFlagWriteOutcome};

/// The walks of `SendLandUpdateToAvatarsOverMe` one environment clear runs,
/// reported as `region.estate-clear-walks`. The pin caps none:
/// `LandChannel.ClearAllEnvironments` (`LandChannel.cs` 216-221) calls
/// `StoreEnvironment` on every parcel of `AllParcels()`, and 2163-2167 runs
/// the walk for every parcel whose version moved, so at the `region.parcels`
/// bound (65,536 parcels) a single `estatechangeinfo` or `EstateChangeInfo`
/// write could start that many walks on this thread, each over every attached
/// viewer. The budget is a 1024 m region's parcel count — the largest region
/// whose every parcel could hold a windlight and the clear still finish whole
/// — and past it the remaining walks are dropped with a readout, not queued.
const MAX_ESTATE_CLEAR_WALKS: usize = 4_096;

impl TerrainFrame {
    /// One estate flag write (Q716): the nine `EstateSettings` assignments
    /// `HandleEstateChangeInfo` (`EstateManagementModule.cs` 2216-2277) makes
    /// on the UDP path and `handleEstateChangeInfoCap` (2280-2306) makes on the
    /// `EstateChangeInfo` cap path, then the environment clear both guard, and
    /// on the UDP path alone the `estateupdateinfo` packet to the requester.
    ///
    /// The write is the in-place mutation of the live model, as Q616's
    /// [`Self::write_region_info`] and Q724's [`Self::write_covenant`] are: the
    /// pin's two handlers assign `Scene.RegionInfo.EstateSettings` and nothing
    /// else they hold. Q723 adds the store beside it — the pin's
    /// `StoreEstateSettings` at 2268 and 2300 — as an admission onto the
    /// region's estate writer, because the frame thread cannot make the round
    /// trip itself.
    ///
    /// The answer carries what ran and not the nine settings: the live model is
    /// the record of them and [`Self::region_info_state`] reads it back.
    pub fn estate_flag_write(
        &self,
        input: EstateFlagInput,
    ) -> Result<Pending<EstateFlagWriteOutcome>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::EstateFlagWrite { input, reply })?;
        Ok(answer)
    }
}

impl Scene {
    /// `HandleEstateChangeInfo`'s and `handleEstateChangeInfoCap`'s shared body,
    /// in the pin's order: the cap's two default reads and the pre-write
    /// `lastallowEnvOvr` read (178, 182, 2218, 2287), the assignments
    /// (2220-2266, 2289-2298), the store (2268, 2300 — deferred to P2.0e4.w4),
    /// the environment clear (2270-2273, 2301-2302), the trigger (2275, 2304 —
    /// no arm) and, on the UDP path alone, the detail packet (2277).
    pub(super) fn estate_flag_write(&mut self, input: EstateFlagInput) -> EstateFlagWriteOutcome {
        // 178 and 182 resolve the cap's two optional keys against the live
        // estate, and 2218 and 2287 read `AllowEnvironmentOverride` before the
        // first assignment: the guard's first half reads the value the write is
        // about to replace. Both happen before anything is stored.
        let (write, detail) = match input {
            EstateFlagInput::Udp {
                write,
                agent,
                invoice,
            } => (write, Some((agent, invoice))),
            EstateFlagInput::Cap(cap) => (cap.resolve(&self.region_info.estate), None),
        };
        let last_allow_environment_override = self.region_info.estate.allow_environment_override;

        // 2220-2266 and 2289-2298, then the store at 2268 and 2300 (Q723). The
        // assignments land on the live model and the admitted write carries the
        // whole row built from it, so the two agree by construction: the model
        // is the overlay and the base row the region loaded supplies the three
        // columns and three lists [`EstateInfo`] has no field for. The admit is
        // here and not after the clear because the pin's store is at 2268 and
        // 2300 and its clear at 2270-2273 and 2301-2302. The three columns and
        // three lists `crate::region_info::EstateInfo` has no field for ride on
        // the base row, which is why the region installs one.
        write.apply(&mut self.region_info.estate);
        // No raiser on the job: the pin's 2275 and 2304 fire from the caller's
        // side once the write has landed, and `estate_change_info.rs` already
        // raises the connector there. A second raiser on the writer would post
        // `update_estate` twice for one flag write.
        self.admit_estate_write(false);

        // 2270-2273 and 2301-2302, through `ClearAllParcelEnvironments`
        // (`Scene.cs` 6334-6342) and `ClearAllEnvironments`
        // (`LandChannel.cs` 216-221). The map's presence stands in for the
        // pin's `LandChannel is not null` and for `envM is not null`: the
        // parcel rows are the land channel's, and the frame holds no
        // environment module to ask.
        let mut environments_cleared = false;
        let mut parcels_cleared = 0;
        if last_allow_environment_override
            && !self.region_info.estate.allow_environment_override
            && let Some(map) = self.parcels.clone()
        {
            let (cleared, moved) = map.clear_environments();
            self.parcels = Some(Arc::new(cleared));
            environments_cleared = true;
            parcels_cleared = moved.len();
            // `LandObject.StoreEnvironment` 2163-2167 runs two calls, and
            // only for a parcel whose version moved: `UpdateLandObject`
            // (2165) and `SendLandUpdateToAvatarsOverMe` (2166), the walk
            // `send_land_update_over_me` below ports.
            // `UpdateLandObject`'s in-memory half — the
            // `LandManagementModule.cs` 252-275 swap of `land.LandData`
            // (265) — is the `ParcelMap` replacement above, and its
            // `TriggerLandObjectUpdated` (274), the pin's persist route to
            // `simDataService.StoreLandObject` (`Scene.cs` 953), has no arm
            // here: the cleared environment is dropped in memory only, and
            // docs/found/Q716.md records the missing half.
            //
            // The pin runs the walk for every moved parcel with no cap, and
            // at the `region.parcels` bound that is 65,536 walks on this
            // thread from one write, so the walks are budgeted at
            // `MAX_ESTATE_CLEAR_WALKS` and the drop reports under
            // `region.estate-clear-walks` with the moved count as the
            // observed value. The budget bounds the sends only: the map
            // replacement above has already stored the null environment and
            // the `-1` version on every parcel, and what the budget drops is
            // dropped, not queued for a later frame.
            for (walked, local_id) in moved.iter().copied().enumerate() {
                if walked >= MAX_ESTATE_CLEAR_WALKS {
                    ferroan_diag::drop_bound(
                        ferroan_diag::REGION_ESTATE_CLEAR_WALKS,
                        Kind::Hard,
                        MAX_ESTATE_CLEAR_WALKS as u64,
                        u64::try_from(moved.len()).unwrap_or(u64::MAX),
                        "estate-clear",
                    );
                    break;
                }
                self.send_land_update_over_me(local_id);
            }
        }

        // 2277, the UDP path alone. `SendDetailedEstateData` (501-516) is the
        // one packet and not `SendEstateLists`, so the four `setaccess` lists
        // `getinfo` sends stay on that path.
        let detail_packets = match detail {
            Some((agent, invoice)) => {
                let packet =
                    crate::estate_floater::estate_detail_packet(&self.region_info, invoice);
                self.send(&agent, AvatarPacket::EstateOwnerMessage(Box::new(packet)));
                1
            }
            None => 0,
        };

        EstateFlagWriteOutcome {
            environments_cleared,
            parcels_cleared,
            detail_packets,
        }
    }

    /// `LandObject.SendLandUpdateToAvatarsOverMe` (1002-1026), the walk
    /// `StoreEnvironment` (2166) runs for every parcel whose environment
    /// version moved: root presences only (`ForEachRootScenePresence`, 1010),
    /// NPCs skipped (1012-1013 — and Ferroan's viewer walk never sees one,
    /// because an NPC (Q627) seats a presence with no viewer circuit), and a
    /// send only where the avatar stands over this parcel (the `ContainsPoint`
    /// guard at 1015). An avatar over another parcel, or over none, receives
    /// nothing from this walk — which is what tells it apart from the buy
    /// path's [`Self::send_land_update_to_avatars`], the port of
    /// `SendLandUpdateToAvatars` (1028-1053) that sends every presence.
    ///
    /// The send is `SendLandUpdateToClient` (995-999, called at 1022) at
    /// sequence 0 and no snap: the no-argument overload (1002-1005) passes
    /// `snap_selection: false`, so `SendLandProperties`'s snap branch (510-519)
    /// is not taken and the sequence the packet carries is 0 — which
    /// [`Self::land_sequence`] folds onto the land object's stored sequence
    /// exactly as the pin's `m_lastSeqId = seq_id` (518) does.
    ///
    /// The pin's writes beside the send are not here, and this walk adds no
    /// new exception to them: `Invulnerable` (1017-1020) and
    /// `currentParcelUUID` (1023, whose setter runs `ParcelCrossCheck`) are
    /// unported across Ferroan's land walks —
    /// [`Self::send_land_update_to_avatars`]'s document and
    /// docs/found/Q713.md record both — and `TriggerParcelPrimCountUpdate`
    /// (1009) is the prim-count taint docs/found/Q716.md records unwired with
    /// the clear's event half.
    ///
    /// `pub(super)` and not private: Q569f's `DeleteExtEnvironmentSettings`
    /// runs the same walk for the one parcel its delete names
    /// (`EnvironmentModule.cs` 435, through `StoreEnvironment` 2166), and a
    /// sibling module of `frame` cannot reach a method private to this one.
    /// The body is unchanged and the second caller adds no bound of its own —
    /// one parcel, one walk — which is why the budget below stays this row's.
    pub(super) fn send_land_update_over_me(&mut self, local_id: i32) {
        for (agent, _) in self.viewer_order() {
            let Some(avatar) = self.presences.get(&agent) else {
                continue;
            };
            // 1010: `ForEachRootScenePresence` — a child receives nothing.
            if avatar.body.is_child() {
                continue;
            }
            // 1015: `ContainsPoint` — only the avatars over this parcel.
            let position = avatar.pose.position;
            let at = self
                .parcels
                .as_ref()
                .and_then(|map| map.at_metres(position[0], position[1]))
                .map(|parcel| parcel.local_id);
            if at != Some(local_id) {
                continue;
            }
            // 1022: `SendLandUpdateToClient(false, …)` — sequence 0, no snap.
            let seq = self.land_sequence(local_id, 0, false);
            if let Some(element) = self.parcel_element_with(local_id, seq, false) {
                self.emit_parcel(agent, &element);
            }
        }
    }
}
