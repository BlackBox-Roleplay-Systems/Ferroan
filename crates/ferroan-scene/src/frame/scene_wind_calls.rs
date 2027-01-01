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
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/PhloxExperienceAdapter.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxExperienceAdapter.cs
//   Source/OpenSim.Region.CoreModules/World/Wind/WindModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The two feasible names of Q463's row (P4.G7.11, wind, cloud and the agent
//! environment), in their own file under the row's busy-file rule as Q461's sun
//! and moon module and Q462's environment calls are: `frame.rs` carries the
//! `mod` line and the two dispatch arms below and adds no import. `llCloud` and
//! `llWind` are `LSLSystemAPI.cs` 10137-10141 and 10143-10155 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
//!
//! **The row's other two names are not here and cannot be answered on main.**
//! `llSetAgentEnvironment` (21057-21067) and `llReplaceAgentEnvironment`
//! (21069-21093) both begin at `CheckAgentEnvironmentCall` (21100-21110), and
//! its five legs are a host and a world that are both there, the script's own
//! experience, a parsed agent id, a scene presence that is not a child agent,
//! and `HasExperiencePermission` (21829-21844). The last needs an experience
//! adapter, and the pin's adapter is available only
//! when the region registered an `IExperienceService` or an
//! `IExperienceModule` (`PhloxExperienceAdapter.cs`, `IsAvailable`). On main
//! the region carries the experience *data* — `ExperienceClient::permission`
//! and `allowed_experiences` in `crates/ferroan-region/src/experience.rs`, from
//! the merged Q641 and Q644 — but nothing puts an experience behind a script
//! call: `SceneCall` carries no experience state, and `ferroan-scene` sits
//! below `ferroan-region`, so a handler here cannot reach the client without a
//! seam no row has built. Two merged rows recorded the same wall for the same
//! reason — `frame/scene_animation.rs` on the override permission and
//! `frame/scene_permissions.rs` on a script's permission request — and the
//! queued row that owns the machinery is P4.G5.2 (Q444). The brief for this row
//! forbids a stand-in for experiences, so the two agent names are left to it
//! and this file carries the two that are reachable;
//! [docs/found/Q463.md](../../../../docs/found/Q463.md) records the reach.
//!
//! **`llCloud` reads nothing.** Its whole body is `return 0f;` under the
//! comment "Cloud density not tracked in OpenSim — return 0 (clear sky)". It
//! tests neither `World` nor `m_host` and never reads its offset, so the answer
//! is the constant for a gone part, past every edge and at every position
//! alike, and there is no refusal to make.
//!
//! **`llWind`'s four facts are the pin's.** The sample point is the host's own
//! absolute position *plus* the offset, so an offset that leaves the region
//! samples outside it; the three coordinates go to the module as `(int)` casts,
//! which on the pinned runtime truncate toward zero, saturate at both ends and
//! give 0 for a NaN — [`crate::wind::cast_int`] is that cast, measured on
//! .NET 10.0.15 and recorded at `wind.rs` 263-278; the vertical part is
//! dropped *after* the module answers, so a weather volume's Z never reaches a
//! script even though `WithVolumes` passes it through; and a host that is gone
//! answers the zero vector rather than a refusal, the pin's
//! `m_host == null` arm at 10145. The module's own null arm (10147-10148) has
//! no counterpart here and needs none: the frame owns its `WindModule` for the
//! region's whole life, so there is no state in which the request returns null.
//! A frame whose `[Wind]` section is absent or whose named model plugin is not
//! one Ferroan ships answers through the same zero the pin's unregistered
//! module and its "Defaulting to no wind" arm answer (`wind.rs` 497-548,
//! `WindModule.cs` 106-158 at Pin10), and the weather volumes are the wind
//! either way.

use super::*;

impl Scene {
    /// `llCloud`: `return 0f;` (`LSLSystemAPI.cs` 10137-10141 at Pin10), with
    /// no `World` test, no host test and no read of the offset. The call carries
    /// its vector because the LSL signature takes one; nothing here reads it, as
    /// `llWater`'s handler reads nothing of the offset it is given.
    pub(super) fn scene_cloud(&self) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Float(0.0))
    }

    /// `llWind`: the pin's body at 10143-10155 in the order it runs — the gone
    /// host answers zero, the host's absolute position takes the offset, the
    /// three coordinates are cast and asked of the wind module, and the vertical
    /// part is dropped last. The host's position resolves through `part_pose`,
    /// which reaches `part_pose_of` — the port of `AbsolutePosition`
    /// (`stored_scene.rs` 1620-1636) — and answers `None` for a hidden part as
    /// well as a gone one; a script's host is never hidden while it runs, and
    /// the pin meets a hidden part as a null one.
    pub(super) fn scene_wind(&mut self, call: &SceneCall) -> SceneAnswer {
        // 10145: `if (World == null || m_host == null) return Vector3.Zero;`.
        // The pin answers a vector here and throws nowhere, so a gone host is a
        // zero wind and not a refusal — the opposite of Q462's environment
        // names, whose null host throws on `.OwnerID`.
        let gone = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(pose) = self.objects.part_pose(local_id) else {
            return gone;
        };
        let Some([ox, oy, oz]) = call.args.vectors.first().copied() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its vector is the shape that check cannot
            // produce.
            return SceneAnswer::Failed("llWind arrived without its vector".into());
        };
        // 10146: `Vector3 pos = m_host.AbsolutePosition + offset;`
        let position = [
            pose.world_position[0] + ox,
            pose.world_position[1] + oy,
            pose.world_position[2] + oz,
        ];
        // 10152: `windMod.WindSpeed((int)pos.X, (int)pos.Y, (int)pos.Z)`. The
        // module takes the region's integers and adds the weather volumes' wind
        // at that point (`WindModule.cs` 556-561 and 579-590 at Pin10, ported
        // at `wind.rs` 581-591 and 619-629), so the cast is what puts an
        // outside-the-region offset outside the region for the volumes too.
        let mut wind = self.wind.wind_speed(
            crate::wind::cast_int(position[0]),
            crate::wind::cast_int(position[1]),
            crate::wind::cast_int(position[2]),
        );
        // 10153: `wind.Z = 0f;` — after the module answered, so the volumes'
        // vertical part is dropped here and nowhere else. The pin assigns the
        // positive zero, and the recording's exact text carries its sign.
        wind[2] = 0.0;
        SceneAnswer::Value(SceneValue::Vector(wind))
    }
}
