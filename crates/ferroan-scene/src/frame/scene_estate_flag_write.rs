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
//! 3. `Scene.EstateDataService.StoreEstateSettings` (2268, 2300) — **not
//!    here**: TASKS.md P5.13f puts the store swap on P2.0e4.w4, so the write
//!    lands on the live model and nowhere else, exactly as Q741's
//!    `setregiondebug` leaves its `Save()`;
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
//!   The send is the walk the frame carries; `UpdateLandObject`'s in-memory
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
//!   `m_EstateConnector.SendUpdateEstate` — the estate connector, P5.17c,
//!   which is not merged. Nothing else listens, so the trigger has no
//!   observable effect on a region that has no connector, and this row adds
//!   no seam for one.
//!
//! [`Request`]: crate::frame::Request

use super::*;

use crate::estate_flag_write::{EstateFlagInput, EstateFlagWriteOutcome};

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
    /// else they hold, and the store swap waits on P2.0e4.w4.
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

        // 2220-2266 and 2289-2298. The store at 2268 and 2300 is not this
        // row's (P2.0e4.w4), so nothing is written to the estate row here.
        write.apply(&mut self.region_info.estate);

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
            // the loop below carries. `UpdateLandObject`'s in-memory half —
            // the `LandManagementModule.cs` 252-275 swap of `land.LandData`
            // (265) — is the `ParcelMap` replacement above, and its
            // `TriggerLandObjectUpdated` (274), the pin's persist route to
            // `simDataService.StoreLandObject` (`Scene.cs` 953), has no arm
            // here: the cleared environment is dropped in memory only, and
            // docs/found/Q716.md records the missing half.
            for local_id in moved {
                self.send_land_update_to_avatars(local_id);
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
}
