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
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Glue/ISystemAPI.cs,
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//   Source/InWorldz.Phlox/Glue/ISystemAPI.cs
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//   Source/OpenSim.Framework/Util.cs
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q547's four apparent-time names' frame half, in its own file per the row's
//! busy-file rule as Q461's sun, moon and day module is and beside Q803's
//! door: `frame.rs` carries the `mod` line and the four dispatch arms, and adds
//! no import. `osGetApparentTime`, `osGetApparentTimeString`,
//! `osGetApparentRegionTime` and `osGetApparentRegionTimeString` are
//! `LSLSystemAPI.cs` 14127, 14129, 14131 and 14133 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, over `OsslDayFraction` (14116)
//! and `OsslTimeToString` (14117-14123), with the legacy engine's counterparts
//! at `Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs` —
//! `osGetApparentTime` 1559-1568, `timeToString` 1570-1589,
//! `osGetApparentTimeString` 1591-1600, `osGetApparentRegionTime` 1602-1611 and
//! `osGetApparentRegionTimeString` 1613-1623, gating on the same master switch
//! through `CheckThreatLevel()` (301-305) — and the signatures at
//! `Source/InWorldz.Phlox/Glue/ISystemAPI.cs` 722-725.
//!
//! The arithmetic is not here. [`ferroan_scripting::apparent_time_seconds`] and
//! [`ferroan_scripting::apparent_time_string`] carry the pin's two lines and the
//! rendering step for step at the C# types, and this file's whole job is the one
//! question the pin answers by asking the region's environment module: **which
//! day fraction the four names read**. The split is Q461's and Q546's — the
//! frame thread owns the scene state (D39) and the scripting crate owns the
//! bodies — and the float answer has no pure-binding route, so the scene bridge
//! carries it (D181).
//!
//! # The door is Q803's and not a second one
//!
//! The region owns the [`EnvironmentModule`](crate::environment_module::EnvironmentModule)
//! behind an `Arc` of tokio's mutex and installs it through
//! [`TerrainFrame::set_environment_module`] before logins; the read below takes
//! the guard with `blocking_lock` and drops it before the answer is built, for
//! the reason [`crate::environment_door`] gives — the frame loop is a plain
//! thread, so blocking on it is the honest wait and not a yield to a scheduler
//! this thread does not live in. This is the second row to read the module from
//! a scene call (Q461's fifteen are the first) and the first to read
//! [`EnvironmentModule::get_region_day_fraction_time`](crate::environment_module::EnvironmentModule::get_region_day_fraction_time),
//! the getter Q803's own
//! note records as unseamable because the pin reads `Util.UnixTimeSinceEpochSecs`
//! inside `GetDayFractionTime` (1013-1018) with no argument to pass.
//!
//! # Neither pair reads the calling part's parcel
//!
//! This is the row's one decision rather than the pin's, and the pin's own
//! comment makes it. All four bodies are two of two lines, and
//! `OsslDayFraction` (14116) is
//! `World?.RequestModuleInterface<IEnvironmentModule>()?.GetRegionDayFractionTime() ?? -1f`,
//! which reaches `GetRegionEnvironment` (`EnvironmentModule.cs` 1007-1010) —
//! `m_scene.RegionEnvironment ?? m_DefaultEnv` — and never
//! `GetEnvironment(Vector3)` (987-994) or `GetEnvironment(x, y)` (997-1004), the
//! two forms that read the land channel and answer a parcel's own environment.
//! The pin's doc comment at 14130 says the region pair is "The same value as
//! osGetApparentTime under EEP (one region day)", and the two pairs are the same
//! two lines character for character.
//!
//! So **a script standing on a parcel that carries its own environment is
//! answered from the region's `DayLength` and `DayOffset` by all four names**,
//! and the word "Region" in two of them marks no distinction the code makes.
//! Ferroan binds what the pin does and adds no parcel branch: no host position,
//! no parcel map and no altitude are read here, which is why this file has no
//! `Gone` arm and no `NoLand` arm among Q461's five. Q461's
//! `day_cycle_region` note in [`crate::frame::scene_sun_moon_day`] takes the
//! same stance for the five region direction and rotation names, and
//! `docs/found/Q547.md` carries the reading.
//!
//! # The gate, and the one refusal
//!
//! Every body opens with the bare `OsslCheck()` (11747,
//! `m_ScriptEngine.Ossl.Check()`), the master switch alone and no threat level.
//! That is the test the generator runs in front of a gated `ossl` scene marker
//! (Q530's shape), so the four markers carry no `gate=` key and no handler here
//! runs a `scene_gated` of its own; a refusal under `AllowOSFunctions = false`
//! never reaches this file, and the pin's own answer is the kill the gate
//! produces.
//!
//! What is left is one refusal, and it is the pin's throw: the module installed
//! and holding no environment. `GetRegionDayFractionTime` (1021-1024) is
//! `GetDayFractionTime(GetRegionEnvironment())`, and `GetDayFractionTime` reads
//! `env.DayLength` off the result with no null check, so the pin's
//! `NullReferenceException` stops the script and this answers
//! [`SceneAnswer::Failed`]. The window it reaches is `AddRegion` (108-116)
//! having registered the module and `RegionLoaded` (118-210) not having run
//! yet, so `m_DefaultEnv` is still null; production closes it before logins and
//! the rig is what holds it open, exactly as Q461's does.
//!
//! The no-module case is **not** a refusal. `?? -1f` is the pin's answer when
//! `RequestModuleInterface` returns null, and the `f < 0` test in each body
//! recognises it and answers `0f`, `"00:00:00"` or `"0:00:00 AM"` — the script
//! keeps running. [`ferroan_scripting::NO_ENVIRONMENT_DAY_FRACTION`] carries
//! the value and [`ApparentTimeFraction::Fallback`] hands `None` over, so the
//! test stays in the one place the pin puts it.

use super::*;

use ferroan_scripting::{apparent_time_seconds, apparent_time_string, unix_time_since_epoch_secs};

impl Scene {
    /// The instant the day fraction reads (Q547): `Util.UnixTimeSinceEpochSecs`
    /// (`Util.cs` 1136-1140) over the frame's wall instant, the one
    /// [`Scene::wall_now`] serves. Q461's `day_cycle_now` is this read and this
    /// read alone, and it stays a private copy for the same reason that row's
    /// three refusal helpers do: hoisting it would mean editing a row's file in
    /// a round that must not touch them.
    ///
    /// The pin reads the clock inside `GetDayFractionTime` (1016) and has no
    /// seam, so this is the instant a recording's clocks are injected through —
    /// [`TerrainFrame::set_wallclock_override`] is what fixes it, as it is for
    /// Q461's fifteen and Q510's four unseamable "now" getters.
    fn apparent_time_now(&self) -> f64 {
        unix_time_since_epoch_secs(self.wall_now())
    }

    /// The region's day fraction through the installed module (Q803's door), on
    /// the frame thread: the pin's `OsslDayFraction` (14116) end to end, and the
    /// whole of what the four handlers below differ in.
    ///
    /// The module is asked for **first** and its absence is answered by the
    /// caller's own fallback, because that is the order the pin's body runs in
    /// — `World?.RequestModuleInterface<IEnvironmentModule>()?.… ?? -1f` never
    /// reaches the module when the interface is null — so the no-module path
    /// below answers `0f` and its two literals without touching the scene state
    /// again.
    ///
    /// The second `None`, out of `EnvironmentModule::get_region_day_fraction_time`,
    /// is a different question and not the same one: the module is installed and
    /// `GetRegionEnvironment` (1007-1010) answered null, which the pin meets as
    /// the throw [`gone_environment`] states. The lock's own `None` — the field
    /// cleared between the check above and the read — folds into that arm:
    /// `set_environment_module` writes `Scene::environment` once at startup and
    /// nothing clears it, so the window is unreachable and the pin has no state
    /// either side of it.
    fn apparent_time_fraction(&self) -> ApparentTimeFraction {
        if self.environment.is_none() {
            return ApparentTimeFraction::Fallback;
        }
        let now = self.apparent_time_now();
        let Some(module) = self.environment.as_ref() else {
            return ApparentTimeFraction::Refused;
        };
        let module = module.blocking_lock();
        match module.get_region_day_fraction_time(now) {
            Some(fraction) => ApparentTimeFraction::Answered(fraction),
            None => ApparentTimeFraction::Refused,
        }
    }

    /// `osGetApparentTime` (Q547): `OsslCheck(); float f = OsslDayFraction();
    /// return f < 0 ? 0f : 86400f * f;` (`LSLSystemAPI.cs` 14127) — the seconds
    /// into the region's day, and the same body as
    /// `osGetApparentRegionTime`'s at 14131.
    ///
    /// No arguments and no scene state beyond the module, so a gone or hidden
    /// part still gets the reading: the body holds no `m_host`, which is the one
    /// thing Q461's eleven position-reading names do not share.
    pub(super) fn scene_get_apparent_time(&self) -> SceneAnswer {
        match self.apparent_time_fraction() {
            ApparentTimeFraction::Fallback => {
                SceneAnswer::Value(SceneValue::Float(apparent_time_seconds(None)))
            }
            ApparentTimeFraction::Refused => gone_environment("osGetApparentTime"),
            ApparentTimeFraction::Answered(fraction) => {
                SceneAnswer::Value(SceneValue::Float(apparent_time_seconds(Some(fraction))))
            }
        }
    }

    /// `osGetApparentTimeString` (Q547): the same two lines with the rendering
    /// instead of the number,
    /// `return f < 0 ? (format24 != 0 ? "00:00:00" : "0:00:00 AM") : OsslTimeToString(24f * f, format24 != 0);`
    /// (`LSLSystemAPI.cs` 14129), and the same body as
    /// `osGetApparentRegionTimeString`'s at 14133.
    ///
    /// The argument is the pin's `int format24` and the body tests
    /// `format24 != 0` and not `format24 > 0`, so **any** value but zero asks
    /// for the 24-hour form and only zero asks for the 12-hour one — a negative
    /// value included on the 24-hour side, which is the one place the two
    /// readings part company.
    /// The shim pops one integer (`Shim_osGetApparentTimeString`,
    /// `SyscallShim.cs` 9002-9007, the pop at 9004) and its trampoline defaults a missing argument to
    /// zero, which the pin's own call would not reach: LSL passes an argument or
    /// the call does not compile. The comparison is resolved here and not in
    /// the scripting crate, so the two arms of the pin's ternary stay one test
    /// apart in one file.
    pub(super) fn scene_get_apparent_time_string(&self, call: &SceneCall) -> SceneAnswer {
        let format24 = call.args.ints.first().copied().unwrap_or(0) != 0;
        match self.apparent_time_fraction() {
            ApparentTimeFraction::Fallback => {
                SceneAnswer::Value(SceneValue::Text(apparent_time_string(None, format24)))
            }
            ApparentTimeFraction::Refused => gone_environment("osGetApparentTimeString"),
            ApparentTimeFraction::Answered(fraction) => SceneAnswer::Value(SceneValue::Text(
                apparent_time_string(Some(fraction), format24),
            )),
        }
    }

    /// `osGetApparentRegionTime` (Q547): `LSLSystemAPI.cs` 14131, the same two
    /// lines as [`Scene::scene_get_apparent_time`] character for character, over
    /// the same `OsslDayFraction` and the same bare master-switch gate. The pin's
    /// own doc comment at 14130 says so — "The same value as osGetApparentTime
    /// under EEP (one region day)" — and this handler is that sentence: the two
    /// arms below reach one function, and the region's day fraction is the only
    /// day fraction either reads.
    ///
    /// A script standing on a parcel with its own environment reads the
    /// **region's** day here, from this name and from the non-region one alike.
    /// See the module note for the two parcel-lookup forms the pin does not
    /// reach.
    pub(super) fn scene_get_apparent_region_time(&self) -> SceneAnswer {
        match self.apparent_time_fraction() {
            ApparentTimeFraction::Fallback => {
                SceneAnswer::Value(SceneValue::Float(apparent_time_seconds(None)))
            }
            ApparentTimeFraction::Refused => gone_environment("osGetApparentRegionTime"),
            ApparentTimeFraction::Answered(fraction) => {
                SceneAnswer::Value(SceneValue::Float(apparent_time_seconds(Some(fraction))))
            }
        }
    }

    /// `osGetApparentRegionTimeString` (Q547): `LSLSystemAPI.cs` 14133, the same
    /// two lines as [`Scene::scene_get_apparent_time_string`], over the same
    /// `OsslDayFraction`, the same gate and the same one-integer shim pop
    /// (`Shim_osGetApparentRegionTimeString`, `SyscallShim.cs` 9013-9018, the pop
    /// at 9015, slot 912 of the table at 1005). The two string arms are one function apart for the
    /// same reason the two float arms are.
    pub(super) fn scene_get_apparent_region_time_string(&self, call: &SceneCall) -> SceneAnswer {
        let format24 = call.args.ints.first().copied().unwrap_or(0) != 0;
        match self.apparent_time_fraction() {
            ApparentTimeFraction::Fallback => {
                SceneAnswer::Value(SceneValue::Text(apparent_time_string(None, format24)))
            }
            ApparentTimeFraction::Refused => gone_environment("osGetApparentRegionTimeString"),
            ApparentTimeFraction::Answered(fraction) => SceneAnswer::Value(SceneValue::Text(
                apparent_time_string(Some(fraction), format24),
            )),
        }
    }
}

/// What the region's day fraction answered (Q547), the four names' shared
/// read's three outcomes. It carries no generic payload because all four names
/// read one `f32` and the rendering happens in the scripting crate: Q461's
/// `DayCycleRegionless<T>` is generic because its fifteen names read an `i32`,
/// a `[f32; 3]` and a `[f32; 4]` between them.
enum ApparentTimeFraction {
    /// The pin's `World?.RequestModuleInterface<IEnvironmentModule>()`
    /// answering null, so `?? -1f`
    /// ([`ferroan_scripting::NO_ENVIRONMENT_DAY_FRACTION`]) reaches the body's `f < 0` test and the
    /// script is answered with `0f`, `"00:00:00"` or `"0:00:00 AM"` and keeps
    /// running. `None` over the bridge is this case and not a fourth one.
    Fallback,
    /// The read ran and the module answered a day fraction, clamped to `0..=1`
    /// by `GetDayFractionTime` (1013-1018).
    Answered(f32),
    /// The module is installed and holds no environment, so the pin's
    /// `GetRegionDayFractionTime` (1021-1024) dereferences a null one and the
    /// engine stops the script.
    Refused,
}

/// The pin's null environment, the module installed and holding none (Q547):
/// `GetRegionEnvironment` (1007-1010) is `m_scene.RegionEnvironment ??
/// m_DefaultEnv` and `GetDayFractionTime` (1013-1018) reads `env.DayLength` off
/// it with no null check, so the pin throws and the engine stops the script.
///
/// This is the fourth private copy of the same helper in `frame/` — Q490's
/// `scene_prim_media.rs`, Q482's `scene_part_camera.rs` and Q461's
/// `scene_sun_moon_day.rs` each carry one — and it stays a copy for the reason
/// that row's note gives: hoisting it would mean editing three rows' files in a
/// round that must not touch them. The four share the text, so a readout names
/// the same thing whichever row reached it.
fn gone_environment(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!("{function}: the environment module holds no environment, which the pin throws on")
            .into(),
    )
}
