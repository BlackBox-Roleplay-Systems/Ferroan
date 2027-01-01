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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Framework/Constants.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//   Source/OpenSim.Framework/RegionInfo.cs
//   Source/OpenSim.Framework/RegionSettings.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//   Source/OpenSim.Region.Framework/Scenes/SimStatsReporter.cs
//   Source/OpenSim.Framework/SimStats.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/ScriptBase/LSL_Constants.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q459's region identity and flags bindings: the region's name,
//! corner, agent count, host name, flags and the stats reads.
//!
//! Q795c moved this group out of `crate::frame`'s `impl Scene` and edited no
//! body, so a feature that edits one of these methods lands here and not in
//! `frame.rs`, and a merge that changes one lands here too. The banner and the
//! comment under it came with the group. The split command runs only against
//! an unsplit `frame.rs`: once the move has landed, main's `frame.rs` declares
//! this module and the command refuses it, so a later round resolves in the
//! child modules, or restores the `frame.rs` from before the declarations
//! landed and re-runs `banners all`. A method the move took out is
//! `pub(super)`, which is the visibility a private method of `crate::frame`
//! had before the move: the frame module and its descendants, and no one else.
//! The measurement behind the split and the rest of the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).

use super::*;

impl Scene {
    // ── The Q459 region identity and flags bindings ───────────────────────
    //
    // The pin's bodies are `LSLSystemAPI.cs` 1851, 1854-1861, 1862,
    // 1867-1881, 1882, 11099-11115 and 16955-16969 at Pin10 `7dbaf74dd6`.
    // Six of the seven read region state the frame holds and not a part's,
    // so a script the region did not start on a part is refused by the
    // bridge's entry before any of them runs; `llScriptDanger` alone reads
    // the calling part, for its owner and group against the parcel's.

    /// `llGetRegionName` (Q459): `World?.RegionInfo?.RegionName ??
    /// string.Empty` (`LSLSystemAPI.cs` 1851). The name the region installed
    /// on the [`RegionInfoModel`](crate::region_info::RegionInfoModel) from
    /// `Regions.ini`'s section name, and the empty text a region info with
    /// no name answers.
    pub(super) fn scene_get_region_name(&self, _call: &SceneCall) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Text(
            self.region_info.sim_name.as_bytes().to_vec(),
        ))
    }

    /// `llGetRegionCorner` (Q459): the region's grid position in metres
    /// (`LSLSystemAPI.cs` 1854-1861) — `RegionLocX * Constants.RegionSize`
    /// on X, `RegionLocY * Constants.RegionSize` on Y and 0 on Z, with
    /// `Vector3.Zero` for a scene that has no region info, which is what a
    /// frame whose location was never installed answers. Both multiplies are
    /// `uint * uint` in the pin (`Constants.cs` 46), so they wrap at 2^32
    /// rather than overflowing, and so do these.
    pub(super) fn scene_get_region_corner(&self, _call: &SceneCall) -> SceneAnswer {
        let [x, y] = self.script_clock.location;
        SceneAnswer::Value(SceneValue::Vector([
            (x.wrapping_mul(REGION_SIZE[0])) as f32,
            (y.wrapping_mul(REGION_SIZE[1])) as f32,
            0.0,
        ]))
    }

    /// `llGetRegionAgentCount` (Q459): `World?.GetRootAgentCount() ?? 0`
    /// (`LSLSystemAPI.cs` 1862), the count `SceneGraph.GetRootAgentCount`
    /// (`SceneGraph.cs` 862-866) reports and
    /// [`live_stats`](Self::live_stats) carries as `root_agents`.
    pub(super) fn scene_get_region_agent_count(&self, _call: &SceneCall) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Int(self.root_agent_count()))
    }

    /// `llGetSimulatorHostname` (Q459): `World?.RegionInfo?.ExternalHostName
    /// ?? string.Empty` (`LSLSystemAPI.cs` 1882), the host name on its own —
    /// not `ServerURI`, which the pin builds from it (`RegionInfo.cs`
    /// 197-206, 374-379). The empty text a region that installed none
    /// answers.
    pub(super) fn scene_get_simulator_hostname(&self, _call: &SceneCall) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Text(self.external_hostname.as_bytes().to_vec()))
    }

    /// `llGetRegionFlags` (Q459): the six `REGION_FLAG_*` bits the region
    /// settings hold (`LSLSystemAPI.cs` 1867-1881), ORed in the pin's order
    /// — AllowDamage, BlockFly, RestrictPushing, DisableCollisions,
    /// DisablePhysics, Sandbox — and 0 for a region whose settings hold none,
    /// which is what the pin's fresh `RegionSettings` defaults answer
    /// (`RegionSettings.cs` 134-218, 370).
    ///
    /// The pin answers `IEstateModule.GetRegionFlags()` instead when the
    /// region registered one (`EstateManagementModule.cs` 134-191, the wider
    /// word Ferroan ports as [`estate_region_flags`](crate::estate::estate_region_flags)
    /// and carries for the `SimStats` report). Ferroan's region registers no
    /// estate module, so this fold is the rule the binding follows; the
    /// branch and the six bit positions the two words share are recorded in
    /// `docs/found/Q459.md`.
    pub(super) fn scene_get_region_flags(&self, _call: &SceneCall) -> SceneAnswer {
        let settings = &self.region_info.settings;
        let mut flags: i32 = 0;
        if settings.allow_damage {
            flags |= REGION_FLAG_ALLOW_DAMAGE;
        }
        if settings.block_fly {
            flags |= REGION_FLAG_BLOCK_FLY;
        }
        if settings.restrict_pushing {
            flags |= REGION_FLAG_RESTRICT_PUSHOBJECT;
        }
        if settings.disable_collisions {
            flags |= REGION_FLAG_DISABLE_COLLISIONS;
        }
        if settings.disable_physics {
            flags |= REGION_FLAG_DISABLE_PHYSICS;
        }
        if settings.sandbox {
            flags |= REGION_FLAG_SANDBOX;
        }
        SceneAnswer::Value(SceneValue::Int(flags))
    }

    /// `llScriptDanger` (Q459): the parcel under `pos` and the calling part's
    /// own owner and group (`LSLSystemAPI.cs` 11099-11115). No parcel answers
    /// 0, a parcel whose flags carry `PARCEL_FLAG_ALLOW_OTHER_SCRIPTS`
    /// answers 0, a parcel that allows group scripts answers 0 when its group
    /// is the part's own non-nil group, a parcel the part's owner owns answers
    /// 0, and anything else answers 1.
    ///
    /// The stored scene holds no removed part, so a call whose part is gone
    /// or hidden has no host to compare against and answers the refusal. The
    /// pin's `m_host` there is the detached part object, whose `GroupID` and
    /// `OwnerID` it still reads (`LSLSystemAPI.cs` 199, 231), so this is a
    /// Ferroan-only state with no pin counterpart; the recording does not
    /// reach it (`docs/found/Q459.md`).
    pub(super) fn scene_script_danger(&self, call: &SceneCall) -> SceneAnswer {
        let Some([x, y, _]) = call.args.vectors.first() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its vector is the shape that check cannot
            // produce.
            return SceneAnswer::Failed("llScriptDanger arrived without its position".into());
        };
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Failed("llScriptDanger has no host part".into());
        };
        let Some(part) = self.objects.script_part(local_id) else {
            return SceneAnswer::Failed("llScriptDanger has no host part".into());
        };
        // `World.LandChannel` answers no parcel: the region installed no
        // parcel map, or the position is outside it. Both are the pin's
        // `parcel == null` answer.
        let Some(parcels) = &self.parcels else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        let Some(parcel) = parcels.at_metres(*x, *y) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        if parcel.flags & PARCEL_FLAG_ALLOW_OTHER_SCRIPTS != 0 {
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        if parcel.flags & PARCEL_FLAG_ALLOW_GROUP_SCRIPTS != 0
            && parcel.group == part.group_id
            && part.group_id != Uuid::nil()
        {
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        if parcel.owner == part.owner_id {
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        SceneAnswer::Value(SceneValue::Int(1))
    }

    /// `llGetSimStats` (Q459): one code of the array the region's stats
    /// reporter last published, under the pin's own bounds
    /// (`LSLSystemAPI.cs` 16955-16969 at Pin10 `7dbaf74dd6`) — a null
    /// reporter, a negative code and one at or past the array's own length
    /// answer 0. Ferroan's array is the pin's field: the all-zero
    /// `ViewerArraySize` (41) entries before the first beat
    /// (`SimStatsReporter.cs` 123), which `None` is, and the beat's
    /// `ArraySize` (48) entries after it (258, 403), so a code at 42 or 47
    /// reads the same internal slot the pin's array holds there —
    /// `frame_dilation_2` and the scene's NPC count — while codes 43 to 46
    /// read Ferroan's 0.0 where the pin reads counters Ferroan does not
    /// track (`docs/found/Q545.md` records that gap). A code past the stored
    /// array's length answers the out-of-range zero here exactly as it
    /// answers at the pin's bound: the recording's installed forty-one-entry
    /// array still answers 0 at 41 and past.
    pub(super) fn scene_get_sim_stats(&self, call: &SceneCall) -> SceneAnswer {
        let Some(&stat_type) = call.args.ints.first() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its code is the shape that check cannot
            // produce.
            return SceneAnswer::Failed("llGetSimStats arrived without its code".into());
        };
        let stats = crate::sim_stats::lock(&self.script_clock.stats);
        let answer = match stats.last_reported() {
            // `None` is the untouched array: every code answers its zero.
            None => 0.0,
            Some(_) if stat_type < 0 => 0.0,
            Some(array) => {
                let index = stat_type as usize;
                array.get(index).copied().unwrap_or(0.0)
            }
        };
        SceneAnswer::Value(SceneValue::Float(answer))
    }

    /// `osGetRegionStats` (Q545): `World.StatsReporter?.LastReportedSimStats`
    /// (`LSLSystemAPI.cs` 11796-11803 at Pin10 `7dbaf74dd6`), every float of
    /// the array the field holds, in the array's own order, as an `LSLList`.
    /// The pin's loop copies the field whole, so the answer's length is the
    /// field's length: the untouched array answers its forty-one zeros — the
    /// pin's field starts at `ViewerArraySize` zeros
    /// (`SimStatsReporter.cs` 123), a scene that never beats keeps them, and
    /// Ferroan's `None` is that same untouched state, the array
    /// [`Self::scene_get_sim_stats`] answers its zero from — and a region
    /// that has beaten answers the beat's forty-eight
    /// (`SIM_STATS_ARRAY_LEN`, `SimStatsReporter.cs` 258, 403;
    /// `SimStats.cs` 150-160), index 47 the NPC count `STATS_SCRIPT_NPCS`
    /// (`LSL_Constants.cs` 900) names, which a forty-one-element list would
    /// read past.
    pub(super) fn scene_get_region_stats(&self, _call: &SceneCall) -> SceneAnswer {
        let stats = crate::sim_stats::lock(&self.script_clock.stats);
        let untouched = [0.0f32; ferroan_scripting::VIEWER_STAT_IDS.len()];
        let values: &[f32] = stats.last_reported().unwrap_or(&untouched);
        SceneAnswer::Value(SceneValue::List(
            values
                .iter()
                .map(|value| ListValue::Float(*value))
                .collect(),
        ))
    }

    /// `osGetSimulatorVersion` (Q545): `World.GetSimulatorVersion()`
    /// (`LSLSystemAPI.cs` 11806-11810 at Pin10), the region's version string
    /// — `Scene.cs` 1394-1397's `m_simulatorVersion`, which the pin fills
    /// with the server name plus its CLR runtime text (964) and the harness
    /// leaves at the `Scene.cs` 328 initial. Ferroan's single source is the
    /// installed geometry's `version`: the bare `Ferroan <version>` Q460's
    /// `llGetEnv` row settled (docs/found/Q460.md), the region's own config
    /// text when it installed one and the crate version's when it installed
    /// nothing, so the recording holds the text under the `<version>` token
    /// the pin's suffix varies.
    pub(super) fn scene_get_simulator_version(&self) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Text(self.sim_geo.version.clone().into_bytes()))
    }

    /// `SceneGraph.GetRootAgentCount` (`SceneGraph.cs` 862-866 at Pin10
    /// `7dbaf74dd6`): the avatars seated on root prims. [`live_stats`]
    /// reports the same count beside the child agents and the feeds a report
    /// needs; `llGetRegionAgentCount` (Q459) reads it alone, so the two share
    /// this one rule.
    pub(super) fn root_agent_count(&self) -> i32 {
        let mut root_agents = 0_i32;
        for avatar in self.presences.values() {
            if !avatar.body.is_child() {
                root_agents = root_agents.saturating_add(1);
            }
        }
        root_agents
    }
}
