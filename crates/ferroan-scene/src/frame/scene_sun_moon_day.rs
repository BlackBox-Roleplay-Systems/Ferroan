// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite LSLSystemAPI.cs 1–7 and 9–37. The full Halcyon terms are also in
// licenses/Halcyon.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (llGetTimeOfDay 1915-1919, llGetRegionTimeOfDay 1921-1926,
//      llGetSunDirection 10157-10168 and the twelve EEP names 19666-19756:
//      llGetDayLength 19668-19673, llGetDayOffset 19675-19680,
//      llGetRegionDayLength 19682-19687, llGetRegionDayOffset 19689-19694,
//      llGetMoonDirection 19696-19701, llGetMoonRotation 19703-19708,
//      llGetSunRotation 19710-19715, llGetRegionSunDirection 19717-19723,
//      llGetRegionSunRotation 19725-19731, llGetRegionMoonDirection
//      19733-19739, llGetRegionMoonRotation 19741-19747 and
//      llGetRegionLightDir 19749-19756)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the fifteen bodies keep the pin's order — the module first,
// then the host, then the parcel map — and its no-module answers, its
// unnormalised sun angle and its three refusals, with the pin's lines cited at
// every step. The three things they reach are this repository's other ports
// and keep their own origins in their own files, so no second origin enters
// this header: the environment module (Q803's port of EnvironmentModule.cs
// 987-1132), the part's world position (the stored scene's pose, the pin's
// GetWorldPosition(), SceneObjectPart.cs 2747-2752) and the epoch read
// (ferroan_scripting::wallclock's port of Util.cs 1136-1140).
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q461's sun, moon and day bindings: the fifteen LSL names the day cycle
//! serves, in their own file per the row's busy-file rule, beside Q803's door
//! and Q569d's light-share half. `frame.rs` carries only the `mod` line and
//! the fifteen dispatch arms; everything that reads the module, the host's
//! position or the wall clock lives here.
//!
//! The door is Q803's and not a second one. The region owns the
//! [`EnvironmentModule`](crate::environment_module::EnvironmentModule) behind
//! an `Arc` of tokio's mutex
//! ([`SharedEnvironment`](crate::environment_door::SharedEnvironment)),
//! installs it here before logins, and this file is the first row to read it
//! from a **scene call**: Q803 exposed one getter through
//! [`TerrainFrame::environment_region_day_length`], a region-side API, and
//! these fifteen go through the frame thread's own dispatch. The guard is
//! taken with `blocking_lock` and dropped before the answer is built, for the
//! reason [`crate::environment_door`] gives — the frame loop is a plain
//! thread, so blocking on it is the honest wait and not a yield to a
//! scheduler this thread does not live in.
//!
//! Every answer below a fallback is the pin's module arithmetic and not this
//! file's: the position and direction getters run the module's own
//! `GetSunDir`, `GetRegionMoonRot` and the rest
//! (`EnvironmentModule.cs` 1013-1132 at Pin10 7dbaf74dd6), and the two clock
//! getters run the two helpers in [`ferroan_scripting::wallclock`] that carry
//! the pin's tick arithmetic. What this file decides is only the shape of the
//! three refusals and which of the pin's five fallbacks each name answers.

use super::*;

use ferroan_scripting::time_of_day_hours;
use ferroan_scripting::time_of_day_seconds;
use ferroan_scripting::unix_time_since_epoch_secs;

use crate::environment_module::EnvironmentModule;

impl Scene {
    // ── The Q461 sun, moon and day bindings ────────────────────────────────
    //
    // The pin's bodies are `LSLSystemAPI.cs` 1915-1926, 10157-10168 and
    // 19666-19756 at Pin10 7dbaf74dd6, the module they reach is
    // `EnvironmentModule.cs` 987-1132, and the position they read is the
    // stored scene's own (`StoredScene::part_pose`), whose `world_position` is
    // the pin's `GetWorldPosition()` (`SceneObjectPart.cs` 2747-2752) term for
    // term: a root's group position, a child's offset turned by the root's
    // rotation and added to it. There is no attachment branch to lose here,
    // which is the one gap Q497's position row had to record.
    //
    // The pin asks for the module **first** in the thirteen module-reading
    // bodies and answers its own fallback when there is none, so the no-module
    // path never reaches `m_host` and a gone host is only ever met with a
    // module installed. The other two of the fifteen, `llGetTimeOfDay`
    // (1915-1919) and `llGetRegionTimeOfDay` (1921-1926), never ask for one and
    // read the clock alone. The three refusals are therefore ordered the way
    // the pin's branches are, and which one a state reaches is decided by the
    // module, the host and the parcel map in that order: `m_host` is read as
    // the argument to `GetSunDir` or `GetDayLength` (10167, 19672) before either
    // reaches `GetEnvironment(pos)`, which reads the land channel at 989 before
    // the environment at 993.

    /// The instant the day fraction reads (Q461): `Util.UnixTimeSinceEpochSecs`
    /// (`Util.cs` 1136-1140) over the frame's wall instant, the one
    /// [`Scene::wall_now`] serves. The pin reads the clock inside
    /// `GetDayFractionTime` (1013-1018) and has no seam, so this is the read a
    /// recording's instants are injected through, as Q510's four unseamable
    /// "now" getters are (docs/found/Q510.md); under an injected instant the
    /// eleven of the fifteen that read one all read through
    /// [`Scene::wall_now`] — nine of them by this read and the two time-of-day
    /// names by `time_of_day_seconds(self.wall_now())` on their own — and the
    /// four day length and day offset names read none, so the replay's answers
    /// are exact.
    fn day_cycle_now(&self) -> f64 {
        unix_time_since_epoch_secs(self.wall_now())
    }

    /// The calling part's world position, the pin's
    /// `m_host.GetWorldPosition()`. `None` is the gone or hidden part, which
    /// the pin meets as a null host and throws on.
    fn day_cycle_host_position(&self, call: &SceneCall) -> Option<[f32; 3]> {
        let local_id = self.scene_owner_local(&call.owner)?;
        self.objects
            .part_pose(local_id)
            .map(|pose| pose.world_position)
    }

    /// The region's parcel map, the pin's `m_landChannel` (Q461): the thing
    /// `GetLandObject(x, y)` is called on at `EnvironmentModule.cs` 989 and
    /// 999. `None` is the state before `RegionLoaded` assigned it (144), which
    /// the pin meets as a null reference; the frame holds no parcel map until
    /// the region joins one, and every assignment is a `Some`, so this is the
    /// startup window and not a per-call question.
    fn day_cycle_parcels(&self) -> Option<&crate::parcels::ParcelMap> {
        self.parcels.as_deref()
    }

    /// One read through the region's installed environment module (Q803's
    /// door), on the frame thread. `None` is the pin's
    /// `World?.RequestModuleInterface<IEnvironmentModule>()` answering null,
    /// and the caller answers its own LSL fallback for it — a different
    /// question from the module's getters answering `None`, which is the
    /// pin's throw.
    ///
    /// The closure returns an owned value: every getter the thirteen
    /// module-reading names reach copies an `i32`, a `[f32; 3]` or a `[f32; 4]`
    /// out of the module, and the looked-up environment itself is a `Cow` that
    /// borrows the guard, so no read here can hand one back across the lock.
    fn day_cycle_module<T>(&self, read: impl FnOnce(&EnvironmentModule) -> T) -> Option<T> {
        let module = self.environment.as_ref()?;
        let module = module.blocking_lock();
        Some(read(&module))
    }

    /// The six **position-form** names' shared shape (Q461): the module first,
    /// the host second, the parcel map third, the read fourth.
    ///
    /// The module is asked for first because the pin's bodies do, so the
    /// no-module fallback is answered without the host and a gone part is
    /// refused only where a module is installed. The parcel map is asked for
    /// third because the pin's `GetEnvironment(pos)` reaches
    /// `m_landChannel.GetLandObject(x, y)` at `EnvironmentModule.cs` 989 and
    /// 999 with no null check, and that null is a different throw from the one
    /// at the end of the same method: a frame holding no parcel map answers
    /// [`DayCyclePosition::NoLand`], and a map that holds no environment
    /// answers [`DayCyclePosition::NoEnvironment`]. A map that holds no parcel
    /// *at the position* is a different question and not a refusal at all — the
    /// pin's `GetLandObject` answers null there and `GetEnvironment` falls
    /// through to `m_scene.RegionEnvironment ?? m_DefaultEnv`, which the
    /// module's `get_environment_at` reproduces as the region's or default
    /// environment.
    ///
    /// The map is read once and handed to the closure, so the two questions
    /// cannot be answered from two different reads of the same field. The
    /// module's own absence at the lock — [`Scene::day_cycle_module`] answering
    /// `None` after the check above passed it — folds into
    /// [`DayCyclePosition::NoEnvironment`]: `set_environment_module` writes
    /// `Scene::environment` once at startup and nothing clears it, so the
    /// window is unreachable, and the pin has no state either side of it.
    fn day_cycle_position<T>(
        &self,
        call: &SceneCall,
        read: impl FnOnce(&EnvironmentModule, &crate::parcels::ParcelMap, [f32; 3]) -> Option<T>,
    ) -> DayCyclePosition<T> {
        if self.environment.is_none() {
            return DayCyclePosition::Fallback;
        }
        let Some(position) = self.day_cycle_host_position(call) else {
            return DayCyclePosition::Gone;
        };
        let Some(parcels) = self.day_cycle_parcels() else {
            return DayCyclePosition::NoLand;
        };
        match self.day_cycle_module(|module| read(module, parcels, position)) {
            Some(Some(answered)) => DayCyclePosition::Answered(answered),
            Some(None) | None => DayCyclePosition::NoEnvironment,
        }
    }

    /// The five **region-form direction and rotation names'** shared shape
    /// (Q461), the same three steps and the same order as the position forms',
    /// with the parcel map out of the picture: the region forms read
    /// `GetRegionEnvironment` (1007-1010) and never `GetEnvironment(x, y)`, so
    /// only the position's Z reaches the module and a part standing on a parcel
    /// with its own environment answers the **region's** sun and moon here and
    /// that parcel's from the position form, in the same script, at the same
    /// instant.
    ///
    /// `Refused` and the read's own `None` are one question here and the
    /// callers fold them together: the pin's region getters dereference a null
    /// environment rather than answering a default — the four direction and
    /// rotation forms (1075-1096) pass `GetRegionEnvironment()` into `GetSunDir`
    /// and friends, whose `GetDayFractionTime` (1013-1018) reads `DayOffset`
    /// off it — so a `None` out of `get_region_environment` is the same
    /// `NullReferenceException` as the module's absence of one. The window it
    /// reaches is `AddRegion` (108-116) having registered the module and
    /// `RegionLoaded` (118-210) not having run yet, so `default_env` is still
    /// `None`; production closes that window before logins, the region
    /// installing the module at startup and the region loading before anyone
    /// can run a script, so no live script reaches this arm and the
    /// recording's rig is what holds the module un-loaded to pin the answer.
    fn day_cycle_region<T>(
        &self,
        call: &SceneCall,
        read: impl FnOnce(&EnvironmentModule, f32) -> Option<T>,
    ) -> DayCycleRegion<T> {
        if self.environment.is_none() {
            return DayCycleRegion::Fallback;
        }
        let Some(position) = self.day_cycle_host_position(call) else {
            return DayCycleRegion::Gone;
        };
        let altitude = position[2];
        match self.day_cycle_module(|module| read(module, altitude)) {
            Some(Some(answered)) => DayCycleRegion::Answered(answered),
            Some(None) | None => DayCycleRegion::Refused,
        }
    }

    /// The two **region-form names that read no host** (Q461):
    /// `llGetRegionDayLength` (19682-19687) and `llGetRegionDayOffset`
    /// (19689-19694) answer `envModule.GetRegionDayLength()` and
    /// `GetRegionDayOffset()` with no `m_host` anywhere in the body, so a gone
    /// or hidden part is not refused here and gets the region's day length and
    /// offset like any other caller. They are the only two of the thirteen
    /// module-reading names that are, and the only two of the six region forms
    /// that take no position at all.
    ///
    /// The refusal is the same one [`Scene::day_cycle_region`] states: the
    /// module installed and holding no environment is the pin's
    /// `NullReferenceException` on `.DayLength` at 1063-1066 and 1069-1072.
    fn day_cycle_regionless<T>(
        &self,
        read: impl FnOnce(&EnvironmentModule) -> Option<T>,
    ) -> DayCycleRegionless<T> {
        if self.environment.is_none() {
            return DayCycleRegionless::Fallback;
        }
        match self.day_cycle_module(read) {
            Some(Some(answered)) => DayCycleRegionless::Answered(answered),
            Some(None) | None => DayCycleRegionless::Refused,
        }
    }

    /// `llGetTimeOfDay` (Q461):
    /// `(float)(DateTime.UtcNow.TimeOfDay.TotalSeconds % (3600.0 * 4.0))`
    /// (`LSLSystemAPI.cs` 1915-1919) — the seconds since midnight over the
    /// four-hour SL day the pin's own comment over the body names. It reads the
    /// wall clock and reaches no environment module and no host, so the region's
    /// day length and day offset play no part in it and a gone part still gets
    /// the day's seconds.
    ///
    /// The float cast lands **after** the modulo and not before, which is the
    /// whole difference from Q510's `gmt_seconds`, and it is observable at a
    /// fraction (`time_of_day_seconds`'s own note). The clock has no seam —
    /// `WallclockUtcNow` (1886) serves `llGetWallclock` alone — so the
    /// recording carries the instant and the replay injects it through the
    /// verification cell, as Q510's four unseamable "now" getters are.
    pub(super) fn scene_get_time_of_day(&self) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Float(time_of_day_seconds(self.wall_now())))
    }

    /// `llGetRegionTimeOfDay` (Q461): `return llGetTimeOfDay();`
    /// (`LSLSystemAPI.cs` 1921-1926) — the pin's own two comment lines over the
    /// body say it returns region-local time of day and that "In OpenSim
    /// without EEP, this is the same as llGetTimeOfDay". The body is that one
    /// call and nothing else, so the region's `DayOffset` is **not** applied
    /// here: this answers the number above and not the module's day fraction,
    /// and the two are different quantities the pin keeps apart.
    /// `GetRegionDayFractionTime` (1021-1024) is the offset-bearing one, and no
    /// LSL name in this row reaches it.
    pub(super) fn scene_get_region_time_of_day(&self) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Float(time_of_day_seconds(self.wall_now())))
    }

    /// `llGetSunDirection` (Q461): the sun's direction at the calling part,
    /// `LSLSystemAPI.cs` 10157-10168. With no environment module the pin
    /// computes its own angle from the clock —
    /// `double hours = DateTime.UtcNow.TimeOfDay.TotalHours; double angle =
    /// (hours / 24.0) * Math.PI * 2.0; return new Vector3((float)Math.Cos(angle),
    /// (float)Math.Sin(angle), 0.4f);` — and that vector's length is 1.0770,
    /// **not** normalised, because nothing in the body normalises it and the
    /// `0.4f` is the pin's own and not a clamp. With one it answers
    /// `envModule.GetSunDir(m_host.GetWorldPosition())`, the position's Z as
    /// the altitude and the parcel's own environment when the part stands on
    /// one.
    ///
    /// The fallback's angle is built from the day's ticks and not from the
    /// epoch's seconds, for the reason [`time_of_day_hours`] gives: the epoch
    /// reading's ulp is 2.4e-7 s and the day reading is one rounding of an
    /// exact numerator, so this lands on the pin's bits and the detour does
    /// not. The order of the two multiplications is the pin's too —
    /// `(hours / 24.0) * PI * 2.0` associates left, as this does.
    pub(super) fn scene_get_sun_direction(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_position(call, |module, parcels, position| {
            module.get_sun_dir_at(parcels, position, self.day_cycle_now())
        }) {
            DayCyclePosition::Fallback => {
                let hours = time_of_day_hours(self.wall_now());
                let angle = (hours / 24.0) * std::f64::consts::PI * 2.0;
                SceneAnswer::Value(SceneValue::Vector([
                    angle.cos() as f32,
                    angle.sin() as f32,
                    0.4,
                ]))
            }
            DayCyclePosition::Gone => gone_host("llGetSunDirection"),
            DayCyclePosition::NoLand => gone_land_channel("llGetSunDirection"),
            DayCyclePosition::NoEnvironment => gone_environment("llGetSunDirection"),
            DayCyclePosition::Answered(direction) => {
                SceneAnswer::Value(SceneValue::Vector(direction))
            }
        }
    }

    /// `llGetSunRotation` (Q461): `LSLSystemAPI.cs` 19710-19715 — the identity
    /// with no module and `envModule.GetSunRot(m_host.GetWorldPosition())` with
    /// one. The same parcel lookup and the same altitude as
    /// `llGetSunDirection`; the module's own refusal default is
    /// `Quaternion.Identity` (`EnvironmentModule.cs` 1044-1048), which is
    /// indistinguishable from the no-module fallback in value and part company
    /// with it in whether the script keeps running.
    pub(super) fn scene_get_sun_rotation(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_position(call, |module, parcels, position| {
            module.get_sun_rot_at(parcels, position, self.day_cycle_now())
        }) {
            DayCyclePosition::Fallback => {
                SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]))
            }
            DayCyclePosition::Gone => gone_host("llGetSunRotation"),
            DayCyclePosition::NoLand => gone_land_channel("llGetSunRotation"),
            DayCyclePosition::NoEnvironment => gone_environment("llGetSunRotation"),
            DayCyclePosition::Answered(rotation) => {
                SceneAnswer::Value(SceneValue::Rotation(rotation))
            }
        }
    }

    /// `llGetMoonDirection` (Q461): `LSLSystemAPI.cs` 19696-19701 — `Vector3.Zero`
    /// with no module and `envModule.GetMoonDir(m_host.GetWorldPosition())`
    /// with one. The zero is the pin's own fallback and not a refusal, and the
    /// module's refusal default for the same read is also `Vector3.Zero`
    /// (`EnvironmentModule.cs` 1050-1054), so the two paths agree on the value
    /// and part company on whether the script keeps running.
    pub(super) fn scene_get_moon_direction(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_position(call, |module, parcels, position| {
            module.get_moon_dir_at(parcels, position, self.day_cycle_now())
        }) {
            DayCyclePosition::Fallback => SceneAnswer::Value(SceneValue::Vector([0.0; 3])),
            DayCyclePosition::Gone => gone_host("llGetMoonDirection"),
            DayCyclePosition::NoLand => gone_land_channel("llGetMoonDirection"),
            DayCyclePosition::NoEnvironment => gone_environment("llGetMoonDirection"),
            DayCyclePosition::Answered(direction) => {
                SceneAnswer::Value(SceneValue::Vector(direction))
            }
        }
    }

    /// `llGetMoonRotation` (Q461): `LSLSystemAPI.cs` 19703-19708 —
    /// `Quaternion.Identity` with no module and
    /// `envModule.GetMoonRot(m_host.GetWorldPosition())` with one.
    pub(super) fn scene_get_moon_rotation(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_position(call, |module, parcels, position| {
            module.get_moon_rot_at(parcels, position, self.day_cycle_now())
        }) {
            DayCyclePosition::Fallback => {
                SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]))
            }
            DayCyclePosition::Gone => gone_host("llGetMoonRotation"),
            DayCyclePosition::NoLand => gone_land_channel("llGetMoonRotation"),
            DayCyclePosition::NoEnvironment => gone_environment("llGetMoonRotation"),
            DayCyclePosition::Answered(rotation) => {
                SceneAnswer::Value(SceneValue::Rotation(rotation))
            }
        }
    }

    /// `llGetDayLength` (Q461): `LSLSystemAPI.cs` 19668-19673 — `14400` with no
    /// module and `envModule.GetDayLength(m_host.GetWorldPosition())` with one.
    /// The 14400 is the pin's literal and not a default read from anywhere; the
    /// module answers the looked-up environment's own `DayLength`
    /// (`EnvironmentModule.cs` 1099-1102), which is a parcel's when the part
    /// stands on one with its own environment.
    pub(super) fn scene_get_day_length(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_position(call, |module, parcels, position| {
            module.get_day_length_at(parcels, position)
        }) {
            DayCyclePosition::Fallback => SceneAnswer::Value(SceneValue::Int(14400)),
            DayCyclePosition::Gone => gone_host("llGetDayLength"),
            DayCyclePosition::NoLand => gone_land_channel("llGetDayLength"),
            DayCyclePosition::NoEnvironment => gone_environment("llGetDayLength"),
            DayCyclePosition::Answered(length) => SceneAnswer::Value(SceneValue::Int(length)),
        }
    }

    /// `llGetDayOffset` (Q461): `LSLSystemAPI.cs` 19675-19680 — `57600` with no
    /// module and `envModule.GetDayOffset(m_host.GetWorldPosition())` with one.
    /// The offset is what the day fraction adds to the clock before its modulo
    /// (`EnvironmentModule.cs` 1013-1018), so a region whose offset is 57600 on
    /// a 14400 s day answers the fraction the pin's default sun track was
    /// authored against; the row's recording varies it to reach three times of
    /// day at one instant, the clock itself having no seam to fix.
    pub(super) fn scene_get_day_offset(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_position(call, |module, parcels, position| {
            module.get_day_offset_at(parcels, position)
        }) {
            DayCyclePosition::Fallback => SceneAnswer::Value(SceneValue::Int(57600)),
            DayCyclePosition::Gone => gone_host("llGetDayOffset"),
            DayCyclePosition::NoLand => gone_land_channel("llGetDayOffset"),
            DayCyclePosition::NoEnvironment => gone_environment("llGetDayOffset"),
            DayCyclePosition::Answered(offset) => SceneAnswer::Value(SceneValue::Int(offset)),
        }
    }

    /// `llGetRegionDayLength` (Q461): `LSLSystemAPI.cs` 19682-19687 — `14400`
    /// with no module and `envModule.GetRegionDayLength()` with one. This is
    /// Q803's getter, the one the row's door was built for, and one of the four
    /// of the fifteen whose answer depends on no instant: this and
    /// `llGetDayLength`, `llGetDayOffset` and `llGetRegionDayOffset` read a
    /// plain field and never reach `GetDayFractionTime` (1013-1018), which at
    /// 1016 is `EnvironmentModule`'s only clock read and the one every
    /// direction and rotation getter goes through. The read is the same one
    /// [`TerrainFrame::environment_region_day_length`] reaches, from the frame
    /// thread's own dispatch instead of a region-side call. The body reads no
    /// `m_host`, so a gone part still gets the answer
    /// ([`Scene::day_cycle_regionless`]).
    pub(super) fn scene_get_region_day_length(&self) -> SceneAnswer {
        match self.day_cycle_regionless(EnvironmentModule::get_region_day_length) {
            DayCycleRegionless::Fallback => SceneAnswer::Value(SceneValue::Int(14400)),
            DayCycleRegionless::Refused => gone_environment("llGetRegionDayLength"),
            DayCycleRegionless::Answered(length) => SceneAnswer::Value(SceneValue::Int(length)),
        }
    }

    /// `llGetRegionDayOffset` (Q461): `LSLSystemAPI.cs` 19689-19694 — `57600`
    /// with no module and `envModule.GetRegionDayOffset()` with one, and no
    /// `m_host` in the body either.
    pub(super) fn scene_get_region_day_offset(&self) -> SceneAnswer {
        match self.day_cycle_regionless(EnvironmentModule::get_region_day_offset) {
            DayCycleRegionless::Fallback => SceneAnswer::Value(SceneValue::Int(57600)),
            DayCycleRegionless::Refused => gone_environment("llGetRegionDayOffset"),
            DayCycleRegionless::Answered(offset) => SceneAnswer::Value(SceneValue::Int(offset)),
        }
    }

    /// `llGetRegionSunDirection` (Q461): `LSLSystemAPI.cs` 19717-19723 —
    /// `Vector3.Zero` with no module, and with one
    /// `float z = m_host.GetWorldPosition().Z; return envModule.GetRegionSunDir(z);`.
    /// The body reads the position's X and Y and throws them away, because the
    /// region form takes no parcel lookup, so only the altitude reaches the
    /// module.
    pub(super) fn scene_get_region_sun_direction(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_region(call, |module, altitude| {
            module.get_region_sun_dir(altitude, self.day_cycle_now())
        }) {
            DayCycleRegion::Fallback => SceneAnswer::Value(SceneValue::Vector([0.0; 3])),
            DayCycleRegion::Gone => gone_host("llGetRegionSunDirection"),
            DayCycleRegion::Refused => gone_environment("llGetRegionSunDirection"),
            DayCycleRegion::Answered(direction) => {
                SceneAnswer::Value(SceneValue::Vector(direction))
            }
        }
    }

    /// `llGetRegionSunRotation` (Q461): `LSLSystemAPI.cs` 19725-19731 —
    /// `Quaternion.Identity` with no module and
    /// `envModule.GetRegionSunRot(z)` with one.
    pub(super) fn scene_get_region_sun_rotation(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_region(call, |module, altitude| {
            module.get_region_sun_rot(altitude, self.day_cycle_now())
        }) {
            DayCycleRegion::Fallback => {
                SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]))
            }
            DayCycleRegion::Gone => gone_host("llGetRegionSunRotation"),
            DayCycleRegion::Refused => gone_environment("llGetRegionSunRotation"),
            DayCycleRegion::Answered(rotation) => {
                SceneAnswer::Value(SceneValue::Rotation(rotation))
            }
        }
    }

    /// `llGetRegionMoonDirection` (Q461): `LSLSystemAPI.cs` 19733-19739 —
    /// `Vector3.Zero` with no module and `envModule.GetRegionMoonDir(z)` with
    /// one.
    pub(super) fn scene_get_region_moon_direction(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_region(call, |module, altitude| {
            module.get_region_moon_dir(altitude, self.day_cycle_now())
        }) {
            DayCycleRegion::Fallback => SceneAnswer::Value(SceneValue::Vector([0.0; 3])),
            DayCycleRegion::Gone => gone_host("llGetRegionMoonDirection"),
            DayCycleRegion::Refused => gone_environment("llGetRegionMoonDirection"),
            DayCycleRegion::Answered(direction) => {
                SceneAnswer::Value(SceneValue::Vector(direction))
            }
        }
    }

    /// `llGetRegionMoonRotation` (Q461): `LSLSystemAPI.cs` 19741-19747 —
    /// `Quaternion.Identity` with no module and
    /// `envModule.GetRegionMoonRot(z)` with one.
    pub(super) fn scene_get_region_moon_rotation(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_region(call, |module, altitude| {
            module.get_region_moon_rot(altitude, self.day_cycle_now())
        }) {
            DayCycleRegion::Fallback => {
                SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]))
            }
            DayCycleRegion::Gone => gone_host("llGetRegionMoonRotation"),
            DayCycleRegion::Refused => gone_environment("llGetRegionMoonRotation"),
            DayCycleRegion::Answered(rotation) => {
                SceneAnswer::Value(SceneValue::Rotation(rotation))
            }
        }
    }

    /// `llGetRegionLightDir` (Q461): `LSLSystemAPI.cs` 19749-19756, under the
    /// pin's own comment "Dominant light direction = sun direction for the
    /// region". The body is `llGetRegionSunDirection` with a different fallback
    /// — `new Vector3(0f, 0.7071068f, 0.7071068f)`, on the 45-degree diagonal
    /// and a unit vector to within 6.8e-8 but not exactly one — and the same
    /// `envModule.GetRegionSunDir(z)`. It never reads `RegionLightShareData` or
    /// the light-share block Q569d pushes, so a region whose light share differs
    /// from its sun answers the sun here, which is the pin's behaviour and not a
    /// gap this row closes.
    ///
    /// The two `0.7071068f` literals are the pin's own truncated decimal and
    /// are **not** `f32::consts::FRAC_1_SQRT_2`: the decimal rounds to
    /// `0x3f3504f4` and the constant's nearest `f32` is one ulp below at
    /// `0x3f3504f3`, so the lint's suggestion would move the answer's bits and
    /// the row's whole claim is those bits. The allow is on the function and
    /// the reason is this paragraph.
    #[allow(clippy::approx_constant)]
    pub(super) fn scene_get_region_light_dir(&self, call: &SceneCall) -> SceneAnswer {
        match self.day_cycle_region(call, |module, altitude| {
            module.get_region_sun_dir(altitude, self.day_cycle_now())
        }) {
            DayCycleRegion::Fallback => {
                SceneAnswer::Value(SceneValue::Vector([0.0, 0.7071068, 0.7071068]))
            }
            DayCycleRegion::Gone => gone_host("llGetRegionLightDir"),
            DayCycleRegion::Refused => gone_environment("llGetRegionLightDir"),
            DayCycleRegion::Answered(direction) => {
                SceneAnswer::Value(SceneValue::Vector(direction))
            }
        }
    }
}

/// What one position-form read answered (Q461), the six names' shared shape's
/// five outcomes. The pin reaches the land channel and the environment out of
/// two different lines and throws a `NullReferenceException` from each, so the
/// two are two arms and not one: a readout that named only the first would say
/// the region holds no parcel map when it holds one and the parcel simply
/// carries no environment of its own.
enum DayCyclePosition<T> {
    /// The pin's `envModule == null`: the LSL layer's own fallback, answered
    /// without the host.
    Fallback,
    /// The pin's null host, which none of the six position forms guards: every
    /// one of them reads `m_host.GetWorldPosition()` before any getter runs, so
    /// a gone part reaches this arm for all six and not only for the four
    /// direction and rotation names.
    Gone,
    /// The module is installed, the part is alive and the frame holds no parcel
    /// map, so the pin's `GetEnvironment` throws on `m_landChannel` at 989 or
    /// 999 — the null before `RegionLoaded` assigned it at 144.
    NoLand,
    /// The module is installed, the part is alive and the parcel map is
    /// present, and the lookup found no environment: the parcel carries none,
    /// the region holds none and the default has not resolved, so
    /// `m_scene.RegionEnvironment ?? m_DefaultEnv` (993) answers null and the
    /// caller's `.DayLength` throws on it.
    NoEnvironment,
    /// The read ran and the module answered.
    Answered(T),
}

/// What one region-form read answered (Q461), the five direction and rotation
/// names' shared shape's four outcomes: the module's absence of an environment
/// and its null one are one throw here, so they are one arm.
enum DayCycleRegion<T> {
    /// The pin's `envModule == null`: the LSL layer's own fallback, answered
    /// without the host.
    Fallback,
    /// The pin's null host, which none of the five bodies guards.
    Gone,
    /// The read ran and the module answered an environment.
    Answered(T),
    /// The module is installed and holds no environment, so the pin's region
    /// getter dereferences a null one.
    Refused,
}

/// What one of the two host-less region reads answered (Q461), the same three
/// outcomes without the host's.
enum DayCycleRegionless<T> {
    /// The pin's `envModule == null`: the LSL layer's own fallback.
    Fallback,
    /// The read ran and the module answered an environment.
    Answered(T),
    /// The module is installed and holds no environment, so the pin's getter
    /// dereferences a null one.
    Refused,
}

/// The pin's null host: the eleven bodies that read `m_host` dereference it
/// with no check, so the body throws and the engine stops the script, which is
/// [`SceneAnswer::Failed`]. The other four of the fifteen never reach it —
/// `llGetRegionDayLength` (19682-19687) and `llGetRegionDayOffset`
/// (19689-19694) hold no `m_host` in the body at all, and the two time-of-day
/// names (1915-1926) reach neither the host nor the module. This is the third
/// private copy of the same helper in `frame/` — Q490's `scene_prim_media.rs`
/// and Q482's `scene_part_camera.rs`
/// each carry one — and it stays a copy because hoisting it would mean editing
/// two rows' files in a round that must not touch them; the three share the
/// text, so a readout names the same thing whichever row reached it.
fn gone_host(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!("{function}: the calling part is gone, which the pin's null host throws on").into(),
    )
}

/// The pin's null land channel: `m_landChannel` is assigned only inside
/// `RegionLoaded` (`EnvironmentModule.cs` 144) and dereferenced with no null
/// check at 989 and 999, so a position-form read before the region loads
/// throws. The window is the same one [`gone_environment`] states and closes
/// before logins in production.
fn gone_land_channel(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!(
            "{function}: the region holds no land channel, which the pin's parcel lookup throws on"
        )
        .into(),
    )
}

/// The pin's null environment, the module installed and holding none (Q461):
/// `GetRegionEnvironment` (1007-1010) is `m_scene.RegionEnvironment ??
/// m_DefaultEnv` and every region-form getter dereferences it rather than
/// answering a default, so the pin throws and the engine stops the script. The
/// position forms reach the same null one line earlier and throw it at the
/// caller: `GetEnvironment(pos)` ends at the same `??` (993) and answers null
/// when the parcel carries no environment of its own and neither the region nor
/// the default has one, so `GetDayLength(pos).DayLength` dereferences it
/// (1099-1102). One wording for both, because the throw is the same null out of
/// the same expression and the readout names the module's state either way.
fn gone_environment(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!("{function}: the environment module holds no environment, which the pin throws on")
            .into(),
    )
}
