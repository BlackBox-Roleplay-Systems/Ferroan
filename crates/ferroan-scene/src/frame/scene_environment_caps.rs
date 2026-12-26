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
//       682-688, the estate gate 694 and the positional lookup 696-698;
//       SetExtEnvironmentSettings 508-674: the presence test 517-522, the query
//       block 524-547, the parcel test and the two arms 552-577, the cell 576
//       seeds from and the `try` at 579; SetEnvironmentSettings 721-807: the
//       estate gate 729-733, the presence test 735-740, the forced-environment
//       test 742-746 and the positional cell test 748-753)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (StoreEnvironment 2152-2168: the last-version read 2154, the null cell
//       and the `-1` 2155-2157, the `++` 2160 and the write-back 2161, the
//       comparison 2163, `UpdateLandObject` 2165 and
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
//! reads their two get handlers make, the gates their two setters answer, and
//! the parcel clear and the parcel store `LandObject.StoreEnvironment` (2152-
//! 2168) runs for their delete and their setter.
//!
//! A setter arrives here as a gate and not as a body. Both handlers parse a
//! request stream the cap layer holds and the frame does not read — 581 and 756
//! — so what the frame answers is whether 579's and 754's `try` runs at all and,
//! for the parcel arm, what 576 would have seeded `VEnv` from. Nothing is stored
//! on a refusal: every one of them is a `goto Error` ahead of the `try`, and the
//! region's cap layer builds the [`ViewerEnvironment`] and hands it to
//! [`TerrainFrame::environment_caps_store_parcel`] on the parcel arm or to
//! [`EnvironmentModule::store_on_region`](crate::EnvironmentModule::store_on_region)
//! on the region's, once the answer is [`EnvironmentCapsWrite::Open`].
//!
//! [`Request`]: crate::frame::Request

use super::*;

use crate::environment_caps::{
    EnvironmentCapsDeleteOutcome, EnvironmentCapsParcel, EnvironmentCapsParcelStore,
    EnvironmentCapsQuery, EnvironmentCapsRead, EnvironmentCapsRegionWrite, EnvironmentCapsWrite,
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

    /// `SetExtEnvironmentSettings` 517-577's gates, end to end (Q569f): the
    /// post, the frame thread, the parcel lookup, the permission question and
    /// the answer.
    ///
    /// `query` is the region's parse of 524-547 and `estate` its answer to 554's
    /// `CanIssueEstateCommand(agentID, false)`. The frame consults `estate` only
    /// inside 552's true arm: 517-546 all run ahead of 552 and the pin answers
    /// `Could not locate your avatar` (520) and `Failed to decode request` (530,
    /// 538) before it, so a caller that folded its estate answer first has folded
    /// one a request may never have reached.
    ///
    /// The body at 579-674 is the region's, because it parses a request stream
    /// the frame does not read. Nothing is stored until this answers
    /// [`EnvironmentCapsWrite::Open`], and on that answer the region runs 619's
    /// `StoreOnRegion` for `region: true` or asks
    /// [`Self::environment_caps_store_parcel`] for `region: false`.
    ///
    /// A region that has no frame, or whose frame has closed, answers
    /// [`TerrainError`], as [`Self::environment_caps_read`] documents for the
    /// same reason.
    pub fn environment_caps_write(
        &self,
        agent: Uuid,
        query: EnvironmentCapsQuery,
        estate: bool,
    ) -> Result<Pending<EnvironmentCapsWrite>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::EnvironmentCapsWrite {
            agent,
            query,
            estate,
            reply,
        })?;
        Ok(answer)
    }

    /// `SetEnvironmentSettings` 735-753's gates, end to end (Q569f).
    ///
    /// 729-733's estate gate is the caller's and runs **before** this door is
    /// asked, which is the opposite of [`Self::environment_caps_write`]'s order
    /// and the pin's: the handler tests the estate first and the presence second.
    /// 742-746's forced-environment test has no counterpart, and
    /// [`EnvironmentCapsRegionWrite`] records why.
    ///
    /// The body at 754-786 is the region's. On [`EnvironmentCapsRegionWrite::Open`]
    /// it builds a fresh [`ViewerEnvironment`] from the request stream and stores
    /// it with 779's `StoreOnRegion`, which is the environment module's slot and
    /// not this map's, so no parcel is written here either way.
    pub fn environment_caps_region_write(
        &self,
        agent: Uuid,
    ) -> Result<Pending<EnvironmentCapsRegionWrite>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::EnvironmentCapsRegionWrite { agent, reply })?;
        Ok(answer)
    }

    /// `LandObject.StoreEnvironment(VEnv)` on one parcel, end to end (Q569f):
    /// the cell, the version, the persist and the walk, in the pin's order —
    /// the value-carrying twin of [`Self::environment_caps_delete`].
    ///
    /// `parcel` is the local id `GetLandObject` was called with at 564 — the
    /// query's `parcelid`, already parsed and already behind 571's permission
    /// gate — and the region's `-1` never reaches here: 552 takes the other arm
    /// and 619's `StoreOnRegion` is a database row the frame thread cannot write.
    ///
    /// `environment` is the object 625 stores. 2161 writes the incremented
    /// version into its own `version` before the cell is encoded, so the caller
    /// hands over the seed 576 and 587 produced and not one it has numbered.
    pub fn environment_caps_store_parcel(
        &self,
        parcel: i32,
        environment: ViewerEnvironment,
    ) -> Result<Pending<EnvironmentCapsParcelStore>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::EnvironmentCapsStoreParcel {
            parcel,
            environment,
            reply,
        })?;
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
        // here. The pin's `IsChildAgent` and `IsNPC` disjuncts belong to the
        // two setters alone (518, 736), which read them through
        // [`Self::seatable_presence`] — and read both out of this map, an NPC
        // off [`Avatar::presence`], so the split between the four handlers is
        // the pin's own and not a state the map does not hold.
        //
        // `sp.Environment` (469, 690) is the pin's first source and this port
        // has no field for it: the four writers in the tree are
        // `MakeChildAgent` (`ScenePresence.cs` 1778), which clears, and
        // `osReplaceAgentEnvironment` (`OSSL_Api.cs` 6209, 6228, 6233), three
        // of which write null and the one that writes a value is a script
        // call Ferroan does not serve yet. The test therefore always falls
        // through, exactly as Q569e's viewer-time walk records, and
        // [docs/found/Q569f.md](../../../../docs/found/Q569f.md) carries it.
        //
        // `SetEnvironmentSettings` 742-746 reads the same field as a *refusal*
        // and falls through the same way, which is why a viewer wearing a forced
        // environment is admitted to 754's body rather than refused at 744.
        // [`Self::environment_caps_region_write`] records it beside the omission
        // and no field is invented for either handler: one state, two readers,
        // and a field here would make the setter and the gets disagree about it.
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
        // `LandObject.StoreEnvironment` 2155-2157 assigns the null cell and
        // then `-1` to the version, and 2163 compares against the version it
        // read at 2154. [`clear_environment`](crate::parcels::ParcelMap::clear_environment)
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

    /// 518's and 736's `sp is null || sp.IsChildAgent || sp.IsNPC`, the whole
    /// of the test both setters run: `None` is that refusal, and the presence
    /// it answers is 748's `GetLandObject` argument's own pose.
    ///
    /// The two gets do **not** read this. 461 and 683 test the null alone, so
    /// [`Self::environment_caps_read`]'s `absent` stays the null test and a
    /// child agent and an NPC both read as present to a get, exactly as the
    /// pin reads them.
    ///
    /// `IsChildAgent` is the pin's one flag — true from the `ScenePresence`
    /// constructor (`ScenePresence.cs` 1185), cleared by `MakeRootAgent`
    /// (1484) and set again by `MakeChildAgent` (1789) — and
    /// [`Body::is_child`] (`crates/ferroan-scene/src/motion.rs` 613-618) is
    /// its window here, the child flag or an actor the arrival has not sampled
    /// yet. The bare `child_agent()` flag is not: it leaves a login that has
    /// posted its pose and not arrived looking rooted, where the pin's flag is
    /// still set, and [`Scene::presence_is_root`] (`crates/ferroan-scene/src/frame.rs`
    /// 31668-31672) is the same predicate this one is built from.
    ///
    /// `IsNPC` is `PresenceType.Npc` over the presence's own kind
    /// (`ScenePresence.cs` 137, set from the constructor's argument at 1189),
    /// which [`Avatar::presence`] carries. It is a disjunct of its own and not
    /// a consequence of the first: a created NPC is a root presence the pin
    /// refuses by `IsNPC` alone.
    fn seatable_presence(&self, agent: Uuid) -> Option<&Avatar> {
        self.presences.get(&agent).filter(|avatar| {
            !avatar.body.is_child() && avatar.presence != crate::npc::PresenceType::Npc
        })
    }

    /// 517-577, `SetExtEnvironmentSettings`'s gates, in the pin's order and
    /// returning at the first refusal.
    pub(super) fn environment_caps_write(
        &self,
        agent: Uuid,
        query: EnvironmentCapsQuery,
        estate: bool,
    ) -> EnvironmentCapsWrite {
        // 517-522: the presence test, all three of its disjuncts, and the
        // answer is 520-521's `Could not locate your avatar`. It runs ahead of
        // the query block at 524, which is the whole reason `estate` is read
        // below and not here.
        if self.seatable_presence(agent).is_none() {
            return EnvironmentCapsWrite::Absent;
        }
        // 524-547, the region's parse of the query, which the frame does not
        // re-run: [`EnvironmentCapsQuery::Parsed`] is the state 547 leaves, in
        // which 528's and 536's `Int32.TryParse` both succeeded and 542's
        // `track != -1` was false. A `Parsed` therefore always carries
        // `track: -1` and 542-546 is not paid for twice; the field is carried
        // because 512-513 initialise the pair and the region's test reads both.
        let parcel_id = match query {
            EnvironmentCapsQuery::Decode => return EnvironmentCapsWrite::Decode,
            EnvironmentCapsQuery::Track => return EnvironmentCapsWrite::Track,
            EnvironmentCapsQuery::Parsed { parcel, .. } => parcel,
        };
        // 552-577, the arm. 552's true arm is the region's: 559 seeds `VEnv` from
        // `m_scene.RegionEnvironment`, the environment module's raw slot, which
        // the cap layer reads off the handle it already holds, and 617-622 stores
        // it with 619's `StoreOnRegion` — a database row the frame thread cannot
        // write. So `cell` is `None` on that arm and not a second read, and
        // `local_id` is 512's `-1` initialiser, which 617's own test reads as
        // null.
        if parcel_id == -1 {
            // 554-557: `CanIssueEstateCommand(agentID, false)`. The answer is the
            // caller's, folded from the region's `StaffGate`, and it is read here
            // and nowhere above: the two query refusals at 530 and 538 and the
            // presence refusal at 520 all run ahead of 552.
            if !estate {
                return EnvironmentCapsWrite::Estate;
            }
            return EnvironmentCapsWrite::Open {
                region: true,
                local_id: parcel_id,
                cell: None,
            };
        }
        // 562-577, the parcel arm. 564: `m_landChannel.GetLandObject(parcel)`.
        // The map the frame holds stands in for the land channel and for the
        // parcel list behind it, and a frame with no map is the pin's null
        // channel, which `EnvironmentModule.cs` 144-149 proves it can be — both
        // answers are 565's refusal, as they are in
        // [`Self::environment_caps_read`]'s `Id` arm.
        let Some(map) = self.parcels.clone() else {
            return EnvironmentCapsWrite::Parcel;
        };
        let Some(parcel) = map.by_local_id(parcel_id) else {
            // 565-568: `Could not locate requested parcel`.
            return EnvironmentCapsWrite::Parcel;
        };
        // 571-574: `CanEditParcelProperties(agentID, lchannel,
        // GroupPowers.AllowEnvironment, true)`, and 571's own trailing `// wrong`
        // comment is recorded in [`EnvironmentCapsWrite::Right`] and not acted on:
        // what it marks is the fourth argument and not the call's shape, since the
        // order as written matches `Scene.Permissions.CanEditParcelProperties`
        // (`Scene.Permissions.cs` 942-954) exactly and the tree's other 32 call
        // sites order the same four the same way. [`Scene::parcel_power`] (Q658a)
        // is the fold of the same question:
        // `PermissionsModule.CanEditParcelProperties` (1405-1411) over
        // `GenericParcelOwnerPermission` (1138-1152), under the mode the region
        // installed and read at 1408. The `true` 571 passes is that method's own
        // fourth parameter, `allowManager`, which 1410 drops and hands down as a
        // hardcoded `false` — TB233, which the phase plan files at section 7 and
        // whose question 11 there names 571 — so 1146-1147's estate-manager arm
        // never fires from this call site at the pin and does not fire here
        // either. What 573 can answer is the owner (1140-1141), a group-owned
        // parcel's group member holding the power (1143-1144) and an
        // administrator (1149-1150).
        //
        // The port asks the gate of the parcel 564 resolved before it reads
        // 576's cell, which is the pin's own order — 571 gates and 576 reads — so
        // there is no reordering here for an observable answer to distinguish.
        // 573-574 leave `VEnv` unread either way, and 576 is a field read of a
        // parcel already resolved at 564.
        if !self.parcel_power(
            agent,
            &map,
            parcel,
            crate::parcels::edit::powers::ALLOW_ENVIRONMENT,
        ) {
            return EnvironmentCapsWrite::Right;
        }
        // 576: `VEnv = lchannel.LandData.Environment`, parsed off the cell the
        // same way 479 and 698's are read below — an unparseable cell reads as no
        // cell, because the pin parses the row at load and a throw there leaves
        // `LandData.Environment` null too (`SQLiteSimulationData.cs` 2094-2096,
        // whose catch at 2098-2101 answers null and `-1`).
        //
        // There is **no** estate gate on this read. 475 and 694 put
        // `AllowEnvironmentOverride` on the two gets only, and 564's
        // `GetLandObject` carries nothing in front of it, so a cell is answered
        // here under an estate whose read [`Self::environment_caps_read`] would
        // have refused. That divergence is the reason [`EnvironmentCapsWrite::Open`]
        // carries a `cell` at all: 587's `VEnv ??= m_DefaultEnv.Clone()` seeds
        // from it, and a gate here would store the default over a parcel the
        // caller was allowed to edit.
        let cell = parcel
            .environment
            .as_deref()
            .and_then(ViewerEnvironment::from_osd_string);
        EnvironmentCapsWrite::Open {
            region: false,
            local_id: parcel_id,
            cell: cell.map(Box::new),
        }
    }

    /// 735-753, `SetEnvironmentSettings`'s gates.
    ///
    /// 729-733's estate gate is the caller's and has already run by the time this
    /// is asked, which is the pin's own order and the opposite of
    /// [`Self::environment_caps_write`]'s.
    pub(super) fn environment_caps_region_write(&self, agent: Uuid) -> EnvironmentCapsRegionWrite {
        // 735-740: `m_scene.GetScenePresence(agentID)`, then
        // `sp is null || sp.IsChildAgent || sp.IsNPC`, and the pin answers 404
        // at 738 and `return`s at 739 — before its error block at 796 and with
        // `fail_reason` still the empty string 727 initialised — so this is the
        // one refusal of the four with no body at all.
        let Some(avatar) = self.seatable_presence(agent) else {
            return EnvironmentCapsRegionWrite::Absent;
        };
        // 742-746: `sp.Environment is not null` refuses with "The environment you
        // see is a forced one...". It has no counterpart here and none is owed.
        // `ScenePresence.Environment` is not a field this port's presence map
        // holds, and [`Self::environment_caps_read`]'s comment above records the
        // four writers in the tree — `MakeChildAgent` (`ScenePresence.cs` 1778)
        // clearing it, and `osReplaceAgentEnvironment` (`OSSL_Api.cs` 6209, 6228,
        // 6233) writing it, three of those writing null and the one value-carrying
        // writer being a script call Ferroan does not serve yet. The test
        // therefore always falls through, exactly as the gets' do, and a viewer
        // wearing a forced environment is admitted to 754's body rather than
        // refused at 744. [`EnvironmentCapsRegionWrite`] records the same
        // omission; no field is invented for it here, because inventing one would
        // make the setter and the gets disagree about a state neither can read.
        //
        // 748-753: `GetLandObject(sp.AbsolutePosition.X,
        // sp.AbsolutePosition.Y)`, resolved the way
        // [`EnvironmentCapsParcel::AtPosition`] resolves 696-697's — the
        // presence's own pose, read after the null test above, so an absent
        // viewer never reaches an `at_metres` call. 749's three disjuncts are the
        // map, the parcel and a cell that parses; a position over no parcel and a
        // cell that will not parse both read as no cell, which is what the pin's
        // load-time parse leaves behind (`SQLiteSimulationData.cs` 2094-2096,
        // whose catch at 2098-2101 answers null and `-1`).
        let position = avatar.pose.position;
        let has_cell = self
            .parcels
            .as_ref()
            .and_then(|map| map.at_metres(position[0], position[1]))
            .and_then(|parcel| parcel.environment.as_deref())
            .and_then(ViewerEnvironment::from_osd_string)
            .is_some();
        if has_cell {
            return EnvironmentCapsRegionWrite::Cell;
        }
        EnvironmentCapsRegionWrite::Open
    }

    /// 625 and `LandObject.StoreEnvironment` 2152-2168's value half: the cell,
    /// the version, the persist and the walk, in the pin's order.
    pub(super) fn environment_caps_store_parcel(
        &mut self,
        parcel: i32,
        environment: ViewerEnvironment,
    ) -> EnvironmentCapsParcelStore {
        // 565's test again, and not a second permission question: the gate that
        // admitted this store ran at 571 and answered
        // [`EnvironmentCapsWrite::Open`] before the region built the object. A
        // parcel the map does not hold is still 565's null, and 565-568 leaves
        // nothing stored and nothing run.
        let Some(map) = self.parcels.clone() else {
            return EnvironmentCapsParcelStore {
                found: false,
                moved: false,
            };
        };
        // 2154-2163 on one land object: [`ParcelMap::store_environment`] reads
        // the last version, increments it, writes it into the environment's own
        // `version` (2161) and encodes the cell, and answers whether 2163
        // compares unequal. The same method's null half is what
        // [`Self::environment_caps_delete`] runs.
        let Some((stored, moved)) = map.store_environment(parcel, &environment) else {
            return EnvironmentCapsParcelStore {
                found: false,
                moved: false,
            };
        };
        // The replacement is `UpdateLandObject`'s in-memory half, as it is in the
        // delete: `LandManagementModule.cs` 252-275 swapping `land.LandData` at
        // 265.
        let next = Arc::new(stored);
        self.parcels = Some(Arc::clone(&next));
        if !moved {
            // 2163's false branch. A value cell never reaches it — 2160's `++`
            // writes a version 2154 did not hold, the wrap at `i32::MAX`
            // included — so this is the pin's own `if` kept and not a state the
            // setter can produce. The null half is where it lives.
            return EnvironmentCapsParcelStore {
                found: true,
                moved: false,
            };
        }
        // 2165: `UpdateLandObject`, whose event half is the persist route the pin
        // runs — `TriggerLandObjectUpdated` (`EventManager.cs` 2057-2060) to
        // `simDataService.StoreLandObject` (`Scene.cs` 953) — and which writes
        // the `land` row's `environment` column through
        // `ViewerEnvironment.ToOSDString` (`SQLiteSimulationData.cs` 2494), the
        // text 2161's write-back is already inside. The queue is the frame's own
        // and bounded by `region.land-stores`, which reports the excess; no bound
        // is added for this caller, one parcel and one store.
        if let Some(land) = Self::stored_land_write(&next, parcel) {
            self.queue_land_write(land);
        }
        // 2166: `SendLandUpdateToAvatarsOverMe` (1002-1026), the walk
        // [`send_land_update_over_me`](Self::send_land_update_over_me) ports. One
        // parcel, so no budget, as in the delete.
        self.send_land_update_over_me(parcel);
        EnvironmentCapsParcelStore {
            found: true,
            moved: true,
        }
    }
}
