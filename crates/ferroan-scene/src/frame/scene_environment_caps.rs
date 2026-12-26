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
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//     (DeleteExtEnvironmentSettings 412-447: the query read 414-422, the
//       region arm 424-428 and the parcel arm 429-437; GetExtEnvironmentSettings
//       449-506: the presence test 460-466, the estate gate 475 and the parcel
//       lookup 477-479; GetEnvironmentSettings 676-719: the presence test
//       682-688, the estate gate 694 and the positional lookup 696-698)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (StoreEnvironment 2152-2168: the last-version read 2153, the null cell
//       and the `-1` 2154-2157, `UpdateLandObject` 2165 and
//       `SendLandUpdateToAvatarsOverMe` 2166)
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (UpdateLandObject 252-275: the in-memory swap at 265 and the
//       `TriggerLandObjectUpdated` at 274)
//   Source/OpenSim.Region.Framework/Scenes/EventManager.cs
//     (TriggerLandObjectUpdated 2057-2060)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (the `OnLandObjectAdded` to `simDataService.StoreLandObject` wiring 953)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The frame half of the two environment capabilities (Q569f, P5.80f): the
//! reads their two get handlers make and the parcel clear their delete runs.
//!
//! [`Request`]: crate::frame::Request

use super::*;

use crate::environment_caps::{
    EnvironmentCapsDeleteOutcome, EnvironmentCapsParcel, EnvironmentCapsRead,
};
use crate::viewer_environment::ViewerEnvironment;

impl TerrainFrame {
    /// What the two get handlers read off the scene, end to end (Q569f): the
    /// post, the frame thread, the parcel lookup and the answer.
    ///
    /// One post carries both handlers' reads because the two take the same
    /// three steps in the same order — resolve the presence, read the estate
    /// flag, look the parcel up behind it — and differ only in the key the
    /// third step uses ([`EnvironmentCapsParcel`]). The region environment is
    /// not here: the region's cap layer holds the module's handle and reads
    /// `GetRegionEnvironment()` (1007-1010) itself, as the light-share push
    /// does, so a get costs one frame round trip and one guard and not two.
    ///
    /// A region that has no frame, or whose frame has closed, answers
    /// [`TerrainError`]: the pin's handlers run on the HTTP thread and read
    /// `m_scene` directly, so there is no state in which the pin cannot answer
    /// and a caller here meets is a region that is not serving.
    pub fn environment_caps_read(
        &self,
        agent: Uuid,
        parcel: EnvironmentCapsParcel,
    ) -> Result<Pending<EnvironmentCapsRead>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::EnvironmentCapsRead {
            agent,
            parcel,
            reply,
        })?;
        Ok(answer)
    }

    /// `LandObject.StoreEnvironment(null)` on one parcel, end to end (Q569f):
    /// the cell, the version, the persist and the walk, in the pin's order.
    ///
    /// `parcel` is the local id `GetLandObject` was called with (431) — the
    /// query's `parcelid`, already parsed — and the region's `-1` never
    /// reaches here: `DeleteExtEnvironmentSettings` 424-428 takes the other
    /// arm and the region's cap layer runs `StoreOnRegion(null)` for it,
    /// because that store is a database row the frame thread cannot write.
    pub fn environment_caps_delete(
        &self,
        parcel: i32,
    ) -> Result<Pending<EnvironmentCapsDeleteOutcome>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::EnvironmentCapsDelete { parcel, reply })?;
        Ok(answer)
    }
}

impl Scene {
    /// 460-480 and 682-700, the two gets' scene reads.
    pub(super) fn environment_caps_read(
        &self,
        agent: Uuid,
        parcel: EnvironmentCapsParcel,
    ) -> EnvironmentCapsRead {
        // 460 and 682: `m_scene.GetScenePresence(agentID)`, and the test is
        // null and nothing else. A child agent and an NPC are both answers
        // here — the pin's `IsChildAgent` and `IsNPC` tests belong to the two
        // setters (554, 571 and 729), which are not this row's — and the three
        // presences Q569e's walk skips (`IsDeleted`, `IsInTransit`, `IsNPC`)
        // are not state this map holds, as
        // [`send_land_update_over_me`](Self::send_land_update_over_me)'s
        // document records for the same three.
        //
        // `sp.Environment` (469, 690) is the pin's first source and this port
        // has no field for it: the four writers in the tree are
        // `MakeChildAgent` (`ScenePresence.cs` 1778), which clears, and
        // `osReplaceAgentEnvironment` (`OSSL_Api.cs` 6209, 6228, 6233), three
        // of which write null and the one that writes a value is a script
        // call Ferroan does not serve yet. The test therefore always falls
        // through, exactly as Q569e's viewer-time walk records, and
        // [docs/found/Q569f.md](../../../../docs/found/Q569f.md) carries it.
        let Some(avatar) = self.presences.get(&agent) else {
            return EnvironmentCapsRead {
                absent: true,
                parcel_environment: None,
            };
        };
        // 475 and 694 gate the lookup on `AllowEnvironmentOverride`, and both
        // gates wrap the `GetLandObject` call inside the `if`. A region whose
        // estate does not allow the override therefore reads no cell at all,
        // and the parse below is not paid for one.
        if !self.region_info.estate.allow_environment_override {
            return EnvironmentCapsRead {
                absent: false,
                parcel_environment: None,
            };
        }
        let cell = match parcel {
            // 477: `m_scene.LandChannel.GetLandObject(parcel)`. The map the
            // frame holds stands in for the land channel and for the parcel
            // list behind it; a frame with no map is the pin's null channel,
            // which `EnvironmentModule.cs` 144-149 proves it can be.
            EnvironmentCapsParcel::Id(local_id) => self
                .parcels
                .as_ref()
                .and_then(|map| map.by_local_id(local_id)),
            // 696-697: `GetLandObject(sp.AbsolutePosition.X,
            // sp.AbsolutePosition.Y)`. The position is the presence's own,
            // read after the null test above, so an absent viewer never
            // reaches an `at_metres` call.
            EnvironmentCapsParcel::AtPosition => {
                let position = avatar.pose.position;
                self.parcels
                    .as_ref()
                    .and_then(|map| map.at_metres(position[0], position[1]))
            }
            // 471: `parcelid == -1` answers before 475, so no lookup runs.
            EnvironmentCapsParcel::Region => None,
        };
        // 478 and 697: `land is not null && land.LandData is not null &&
        // land.LandData.Environment is not null`. A cell that will not parse
        // reads as no cell, the way [`get_environment_at`]
        // (`crate::EnvironmentModule`) reads one: the pin parses the row at
        // load and an unparseable cell leaves `LandData.Environment` null
        // there too, so the two agree on the answer and differ only on when
        // the parse runs.
        let parcel_environment = cell
            .and_then(|land| land.environment.as_deref())
            .and_then(ViewerEnvironment::from_osd_string);
        EnvironmentCapsRead {
            absent: false,
            parcel_environment,
        }
    }

    /// 429-437, the parcel arm of `DeleteExtEnvironmentSettings`.
    pub(super) fn environment_caps_delete(&mut self, parcel: i32) -> EnvironmentCapsDeleteOutcome {
        // 431-432: `GetLandObject(parcel)`, then `land.LandData`. Either
        // null leaves the body's `if` with nothing stored and nothing run,
        // and the handler still answers its success body (439-446).
        let Some(map) = self.parcels.clone() else {
            return EnvironmentCapsDeleteOutcome {
                found: false,
                moved: false,
            };
        };
        let Some((cleared, moved)) = map.clear_environment(parcel) else {
            return EnvironmentCapsDeleteOutcome {
                found: false,
                moved: false,
            };
        };
        // `LandObject.StoreEnvironment` 2154-2157 assigns the null cell and
        // then `-1` to the version, and 2163 compares against the version it
        // read at 2153. [`clear_environment`](crate::parcels::ParcelMap::clear_environment)
        // is that method on one parcel; the replacement below is
        // `UpdateLandObject`'s in-memory half —
        // `LandManagementModule.cs` 252-275 swapping `land.LandData` at 265.
        let next = Arc::new(cleared);
        self.parcels = Some(Arc::clone(&next));
        if !moved {
            // 2163: the version did not move, so neither call at 2165 and
            // 2166 runs. A parcel that already carried `-1` with a null cell
            // is stored like every other and walks no viewer.
            return EnvironmentCapsDeleteOutcome {
                found: true,
                moved: false,
            };
        }
        // 2165: `UpdateLandObject`, whose event half is the persist route the
        // pin runs — `TriggerLandObjectUpdated` (`EventManager.cs`
        // 2057-2060) to `simDataService.StoreLandObject` (`Scene.cs` 953) —
        // and which writes the `land` row's `environment` column. Q716's
        // whole-region clear is missing that arm and
        // [docs/found/Q716.md](../../../../docs/found/Q716.md) records it;
        // this is the one parcel the delete names, so the arm is here and the
        // cleared cell survives the restart the row asks of it. The queue is
        // the frame's own and bounded by `region.land-stores`, which reports
        // the excess; the store is appended and drained front first, in the
        // order Q224 opened it for.
        if let Some(land) = Self::stored_land_write(&next, parcel) {
            self.queue_land_write(land);
        }
        // 2166: `SendLandUpdateToAvatarsOverMe` (1002-1026), the walk
        // [`send_land_update_over_me`](Self::send_land_update_over_me) ports.
        // One parcel, so no budget: Q716's `MAX_ESTATE_CLEAR_WALKS` bounds the
        // clear's up-to-65,536 walks from one write and this is one.
        self.send_land_update_over_me(parcel);
        EnvironmentCapsDeleteOutcome {
            found: true,
            moved: true,
        }
    }
}
