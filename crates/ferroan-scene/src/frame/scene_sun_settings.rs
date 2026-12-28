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
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (`osSetRegionSunSettings` 13539-13551: the `TlHigh` gate at 13541, the
//      null-world return at 13542, the two wrap loops at 13543-13544, the model
//      assignment at 13546, the two inert assignments at 13547-13548, `rs.Save()`
//      at 13549 and the estate-tools trigger at 13550; `osSetEstateSunSettings`
//      13554-13557, whose whole body is the `TlHigh` gate; `osGetCurrentSunHour`
//      13560-13565 with the `env == null ? 0f` at 13564 and the `24f *` at the
//      same line; the shared `OsslSunParam` 13568-13581, whose `case "day_length"`
//      at 13572 assigns the module at 13573 and answers `env == null || m_host ==
//      null ? 14400f` at 13574 while the four fixed names and the default at
//      13575-13579 answer their own constants; `osGetSunParam` 13584 and
//      `osSunGetParam` 13587, the bare and the `TlNone` gate over that one body;
//      `osSetSunParam` 13590-13594 and `osSunSetParam` 13597-13601, each the
//      `TlNone` gate and then the null-conditional over `ISunModule`; and the two
//      `OsslCheck` forms the five gated bodies open with, 11747-11749, over
//      `OsslItem` at 11746)
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//     (the legacy engine's five counterparts, read for comparison and not
//      followed where the two differ: 1501-1516, 1524-1542 — the whole method
//      inside a block comment — 1548-1555, 1626-1637 and 1660-1677)
//   Source/OpenSim.Framework/RegionSettings.cs
//     (`Save()`'s inline invoke 120-123, `UseEstateSun`'s backed field and its
//      `true` initialiser 363-368, and the three inert sun properties whose
//      getters are constants over empty setters, `SunVector` 376-380, `FixedSun`
//      396-400 and `SunPosition` 402-406)
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//     (the reads the three getters reach: `GetEnvironment` 997-1004,
//      `GetRegionEnvironment` 1007-1010, `GetDayFractionTime` 1013-1018,
//      `GetRegionDayFractionTime` 1020-1024, `GetDayLength` 1099-1103, and
//      `RegionLoaded` 118-210 with the `m_landChannel` assignment at 144 over the
//      field at 58)
//   Source/Phlox.ScriptEngine/OsslGate.cs
//     (the gate the five bodies open with: `Check` 115-128 and `Test`'s
//      threat-level arm 208-212, the disabled line 213, the `ALL` line 214, the
//      host-owner admission at 217, the estate tokens at 229-232 and the
//      creator-less refusal at 240-241)
//   Source/OpenSim.Region.Framework/Interfaces/ISunModule.cs
//     (30-37, the interface no class in the reference tree implements, which is
//      what makes the two setter forms a no-op after their gate)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q520's seven sun bindings (P4.G15.4): the legacy region sun settings, the
//! estate sun settings stub, the current sun hour and the four-plus-one sun
//! parameters under both names.
//!
//! The pin's bodies are `LSLSystemAPI.cs` 13539-13551, 13554-13557, 13560-13565,
//! 13584, 13587, 13590-13594 and 13597-13601 at Pin10 `7dbaf74dd6`, over the
//! shared `OsslSunParam` at 13568-13581, the legacy engine's counterparts at
//! `Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs` 1501-1516,
//! 1524-1542, 1548-1555, 1626-1637 and 1660-1677, and the region's settings at
//! `Source/OpenSim.Framework/RegionSettings.cs` 120-123, 362-367, 376-380,
//! 396-400 and 402-406. Q803 installed the two halves this row reads and writes
//! and left both to this one: the environment door
//! ([`crate::environment_door`], [`Scene::environment`]) and the scene-side home
//! of the setting ([`crate::region_info::RegionInfoSettings::use_estate_sun`])
//! with the script-driven save's frame half
//! ([`Scene::admit_settings_save`]).
//!
//! # All seven are scene bindings
//!
//! Three of them answer an `f32`, and the pure boundary carries an integer or a
//! text only ([D181](../../../../docs/DECISIONS.md)), which settles
//! `osGetCurrentSunHour`, `osGetSunParam` and `osSunGetParam` on their own. The
//! other four join them for the reason Q461's and Q542's groups give: one row's
//! names are one block, the gate runs in one place, and the one body that writes
//! scene state — `osSetRegionSunSettings`, which assigns the frame's own model
//! and admits the save that persists it (D39) — is in the same file as the three
//! that read it. `osSetEstateSunSettings` and the two `osSetSunParam` forms are
//! the gate alone at the pin, and a scene binding answers the gate exactly where
//! the pin's body runs it.
//!
//! # What the pin discards
//!
//! `RegionSettings.SunPosition` (402-406), `.FixedSun` (396-400) and
//! `.SunVector` (376-380) are constant getters over empty setters, so
//! `osSetRegionSunSettings`'s `while (sunHour > 24.0f) sunHour -= 24.0f;` wrap,
//! its `rs.SunPosition = sunHour + 6;` and its `rs.FixedSun = sunFixed != 0;`
//! compute and store nothing, and the call's whole state change is the one bool
//! `UseEstateSun` (362-367). This row therefore runs no wrap and stores no hour
//! and no fixed flag: Ferroan's three constant getters
//! ([`RegionInfoSettings::sun_position`], [`RegionInfoSettings::fixed_sun`],
//! [`RegionInfoSettings::sun_vector`]) answer the pin's three constants, and the
//! stored row's sun columns are forced to them on the way out
//! (`crate::settings`), so a port that took the pin's comment `// LL region sun
//! hour is 6 to 30` at face value would diverge on every read of all three.
//!
//! The body's last line, `World.EventManager.TriggerEstateToolsSunUpdate(...)`
//! (13550), is a delegate fan-out with no subscriber anywhere in the reference
//! tree, and `rs.Save()` is `OnSave?.Invoke(this)` (120-123), whose only
//! subscribers are the three simulation-data backends when they load a row. The
//! save is this row's job to admit and the region's worker to run; the trigger
//! has no counterpart and none is wanted.
//!
//! `ISunModule` (`Source/OpenSim.Region.Framework/Interfaces/ISunModule.cs`)
//! has no implementing class in the pin — the interface and the three call sites
//! are the whole of it — so both `osSetSunParam` forms are a no-op after the
//! gate, and `World?.RequestModuleInterface<ISunModule>()?.SetSunParameter(...)`
//! is the null-conditional that makes it one. Ferroan links no sun module, so
//! the two handlers are the gate and nothing else.
//!
//! [docs/found/Q520.md] records the readings behind all of this.
//!
//! [docs/found/Q520.md]: ../../../../docs/found/Q520.md

use super::*;

use ferroan_scripting::unix_time_since_epoch_secs;

use crate::environment_door::SettingsSave;

impl Scene {
    // ── The Q520 sun bindings ──────────────────────────────────────────────
    //
    // Three private helpers below are copies of reads another row already
    // carries — Q547's `apparent_time_now` and `apparent_time_fraction`, Q461's
    // `day_cycle_host_position` and `day_cycle_parcels` and its three refusal
    // helpers — and each stays a copy for the reason those two rows' notes give:
    // hoisting one would mean editing a row's file in a round that must not
    // touch it. The texts are shared, so a readout names the same thing whichever
    // row reached it.

    /// The instant the day fraction reads (Q520): `Util.UnixTimeSinceEpochSecs`
    /// (`Util.cs` 1136-1140) over the frame's wall instant, the one
    /// [`Scene::wall_now`] serves, and the read Q461's `day_cycle_now` and Q547's
    /// `apparent_time_now` are. `osGetCurrentSunHour` reaches it through
    /// `GetRegionDayFractionTime` (`EnvironmentModule.cs` 1020-1024) and
    /// `osGetSunParam("day_length")` does not: `GetDayLength(pos)`
    /// (1099-1103) reads a plain field.
    fn sun_settings_now(&self) -> f64 {
        unix_time_since_epoch_secs(self.wall_now())
    }

    /// The region's day fraction through the installed module (Q803's door), on
    /// the frame thread, and the whole of what `osGetCurrentSunHour` is.
    ///
    /// The module is asked for **first** and its absence is answered by the
    /// caller's own `0f`, because that is the order the pin's body runs in —
    /// `env == null ? 0f : …` (13564) never reaches the module when the
    /// interface is null. The second `None`, out of
    /// `EnvironmentModule::get_region_day_fraction_time`, is the pin's throw:
    /// `GetRegionEnvironment` (1007-1010) answers null before `RegionLoaded`
    /// (118-210) ran and `GetDayFractionTime` (1013-1018) reads `env.DayLength`
    /// off it with no null check. The lock's own `None` folds into that arm for
    /// the reason Q547's note gives: nothing clears `Scene::environment` after
    /// `set_environment_module` wrote it.
    fn sun_settings_fraction(&self) -> SunSettingsFraction {
        if self.environment.is_none() {
            return SunSettingsFraction::Fallback;
        }
        let now = self.sun_settings_now();
        let Some(module) = self.environment.as_ref() else {
            return SunSettingsFraction::Refused;
        };
        let module = module.blocking_lock();
        match module.get_region_day_fraction_time(now) {
            Some(fraction) => SunSettingsFraction::Answered(fraction),
            None => SunSettingsFraction::Refused,
        }
    }

    /// The calling part's world position, the pin's `m_host.AbsolutePosition`
    /// (Q461's `day_cycle_host_position`, which reads the same stored pose).
    /// `None` is the gone or hidden part, which the pin meets as a null host —
    /// and here, unlike Q461's eleven position-reading names, a null host is
    /// **not** a throw. The test that makes it one belongs to the `day_length`
    /// arm alone: `case "day_length":` (13572) assigns `env` (13573) and then
    /// answers `env == null || m_host == null ? 14400f` (13574). The switch's
    /// other five arms — the four fixed names and the default — return their own
    /// constants and never read `m_host`, so this position is reached from
    /// `day_length` and from nothing else.
    fn sun_settings_host_position(&self, call: &SceneCall) -> Option<[f32; 3]> {
        let local_id = self.scene_owner_local(&call.owner)?;
        self.objects
            .part_pose(local_id)
            .map(|pose| pose.world_position)
    }

    /// The region's parcel map, the pin's `m_landChannel` (Q461's
    /// `day_cycle_parcels`): what `GetEnvironment(x, y)` reaches
    /// `GetLandObject(x, y)` on at `EnvironmentModule.cs` 999 with no null
    /// check. `None` is the state before `RegionLoaded` assigned it (144).
    fn sun_settings_parcels(&self) -> Option<&crate::parcels::ParcelMap> {
        self.parcels.as_deref()
    }

    /// The `day_length` param's one read (Q520), in the pin's own order: the
    /// module and the host are both tested and the `14400f` answered when either
    /// is null, and only then does `GetDayLength(m_host.AbsolutePosition)`
    /// (1099-1102) run — which reaches the land channel at 999 before the
    /// environment at 1003, so a frame holding no parcel map answers
    /// [`SunSettingsDayLength::NoLand`] and a map that holds no environment
    /// answers [`SunSettingsDayLength::NoEnvironment`].
    ///
    /// The two fallbacks are one variant and not two because the pin's body is
    /// one branch — `env == null || m_host == null ? 14400f` — and no
    /// observation separates them: a script with no module and a script with a
    /// module and a gone part both read `14400`.
    fn sun_settings_day_length(&self, call: &SceneCall) -> SunSettingsDayLength {
        let Some(module) = self.environment.as_ref() else {
            return SunSettingsDayLength::Fallback;
        };
        let Some(position) = self.sun_settings_host_position(call) else {
            return SunSettingsDayLength::Fallback;
        };
        let Some(parcels) = self.sun_settings_parcels() else {
            return SunSettingsDayLength::NoLand;
        };
        let module = module.blocking_lock();
        match module.get_day_length_at(parcels, position) {
            Some(length) => SunSettingsDayLength::Answered(length),
            None => SunSettingsDayLength::NoEnvironment,
        }
    }

    /// `osGetCurrentSunHour` (Q520): `OsslCheck(); IEnvironmentModule env =
    /// World?.RequestModuleInterface<IEnvironmentModule>(); return env == null ?
    /// 0f : 24f * env.GetRegionDayFractionTime();` (`LSLSystemAPI.cs`
    /// 13560-13565) — the region's day fraction as hours into the day, on the
    /// same 0-to-24 scale as the `sunHour` argument `osSetRegionSunSettings`
    /// takes and the two the pin's `RegionSettings` sun fields discard.
    ///
    /// The bare `OsslCheck()` is the master switch alone
    /// (`OsslGate.cs` 115-119), the test the generator's gated `ossl` arm runs in
    /// front of this call, so the marker carries no `gate=` key and no handler
    /// here runs it. The scale is `24f` and not `86400f`: Q547's four names
    /// render the same fraction as seconds, and the two readings of one instant
    /// differ by that factor alone.
    pub(super) fn scene_get_current_sun_hour(&self) -> SceneAnswer {
        match self.sun_settings_fraction() {
            SunSettingsFraction::Fallback => SceneAnswer::Value(SceneValue::Float(0.0)),
            SunSettingsFraction::Refused => gone_environment("osGetCurrentSunHour"),
            SunSettingsFraction::Answered(fraction) => {
                SceneAnswer::Value(SceneValue::Float(24.0 * fraction))
            }
        }
    }

    /// The shared `OsslSunParam` (Q520): `LSLSystemAPI.cs` 13568-13581, the body
    /// behind both getter names.
    ///
    /// The name folds under the invariant culture —
    /// `(param ?? string.Empty).ToLowerInvariant()` (13570) — through
    /// [`crate::bot::dotnet_lower_invariant`], the tree's reading of that call
    /// and not `eq_ignore_ascii_case`, for the reason Q485's named scan records.
    /// A missing text is the pin's null and `?? string.Empty` makes it the empty
    /// name, which is the default arm's `0f`.
    ///
    /// The four fixed names never reach the module or the host, so a gone part
    /// and a region with no environment module both read them; only
    /// `day_length` does, and it is [`Scene::sun_settings_day_length`]'s one
    /// read. That is the shape of the switch and not of the body around it: the
    /// `14400f` null test sits inside `case "day_length":` (13572-13574), while
    /// the four fixed names and the default (13575-13579) are one-line arms that
    /// answer their own constant whatever `World`, the module and `m_host` hold.
    /// The legacy engine's copy at `OSSL_Api.cs` 1639-1657 differs in two
    /// ways this row does not follow: it folds with the culture-sensitive
    /// `param.ToLower()` and it answers a `double`, which the LSL boundary
    /// narrows to the same `float` the Phlox body answers.
    ///
    /// `function` names the caller in the two refusals, because the pin's body
    /// is one private method behind two public names and the engine's throw
    /// carries the name the script called.
    fn sun_settings_param(&self, call: &SceneCall, function: &str) -> SceneAnswer {
        let name = call.args.texts.first().map_or_else(String::new, |text| {
            crate::bot::dotnet_lower_invariant(&String::from_utf8_lossy(text))
        });
        let answer = if name == "day_length" {
            match self.sun_settings_day_length(call) {
                SunSettingsDayLength::Fallback => 14400.0,
                SunSettingsDayLength::NoLand => return gone_land_channel(function),
                SunSettingsDayLength::NoEnvironment => {
                    return gone_environment(function);
                }
                SunSettingsDayLength::Answered(length) => length as f32,
            }
        } else {
            match name.as_str() {
                "year_length" => 365.0,
                "day_night_offset" => 0.0,
                "update_interval" => 0.1,
                "day_time_sun_hour_scale" => 1.0,
                _ => 0.0,
            }
        };
        SceneAnswer::Value(SceneValue::Float(answer))
    }

    /// `osGetSunParam` (Q520): `OsslCheck(); return OsslSunParam(param);`
    /// (`LSLSystemAPI.cs` 13584) — the bare master switch, so the marker carries
    /// no `gate=` key and the generator's gated arm runs the one test the pin's
    /// body runs.
    pub(super) fn scene_get_sun_param(&self, call: &SceneCall) -> SceneAnswer {
        self.sun_settings_param(call, "osGetSunParam")
    }

    /// `osSunGetParam` (Q520): `OsslCheck(TlNone, "osSunGetParam"); return
    /// OsslSunParam(param);` (`LSLSystemAPI.cs` 13587) — the deprecated name,
    /// and the same body. The gate here is the full check at
    /// [`ThreatLevel::None`], which on a Ferroan region with no `[OSSL]` key
    /// (`ferroan_scripting`'s `ossl_gate.rs` 59-65) is the threat test alone,
    /// and which the `VeryLow` ceiling of 2 admits (`OsslGate.cs` 208-212,
    /// `None` being 0 against 2), so the name answers where the two
    /// [`ThreatLevel::High`] writes do not. The pin's `osslDefaultEnable.ini`
    /// carries no `Allow_` line for it either, so the twins agree on a region
    /// that ships that ini. The two getter names therefore part company on
    /// nothing but the gate's shape.
    ///
    /// The check runs through [`Scene::scene_ossl_check`] and not
    /// [`Scene::scene_gated`], so it reads the calling part's owner and the
    /// script's item as the pin's `OsslCheck` does through `m_host` and
    /// `OsslItem` (`LSLSystemAPI.cs` 11748-11749): an `Allow_<name>` line naming
    /// a part's owner admits that part at `OsslGate.cs` 217, where the nil-host
    /// caller [`Scene::scene_gate`] builds would refuse it.
    pub(super) fn scene_sun_get_param(&self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) = self.scene_ossl_check(ThreatLevel::None, "osSunGetParam", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        self.sun_settings_param(call, "osSunGetParam")
    }

    /// `osSetRegionSunSettings` (Q520): `LSLSystemAPI.cs` 13539-13551, the row's
    /// one write. The full check at [`ThreatLevel::High`] runs first and its
    /// refusal stops the script with the gate's text, as Q519's four terrain
    /// writes run theirs. `High` is 5 against the `VeryLow` ceiling of 2 a
    /// Ferroan region defaults to (`ferroan_scripting`'s `ossl_gate.rs` 59-65,
    /// `OsslGate.cs` 208-212), so the call is refused on a stock region.
    /// The pin's own shipped line for this name is an estate form
    /// (`osslDefaultEnable.ini` 94), which the scene's [`NoWorld`] caller cannot
    /// reach in either direction because `NoWorld` grants no role token
    /// ([D229](../../../../docs/DECISIONS.md)); an `Allow_` line naming the
    /// calling part's owner does reach it, through the owner admission at
    /// `OsslGate.cs` 217 that [`Scene::scene_ossl_check`] feeds.
    ///
    /// Then `if (World == null) return;`, which has no counterpart here: a scene
    /// call always runs on the region whose model this is. The two inert
    /// assignments and the wrap are the module note's subject and are not run.
    /// `rs.UseEstateSun = useEstateSun != 0;` (13546) assigns the frame's own
    /// model — [`RegionInfoSettings::use_estate_sun`], the field Q803 put there
    /// for this caller — and `rs.Save();` (13549) admits the job that persists
    /// it on the region's write worker, with the same bool and nobody waiting,
    /// because the pin's `Save()` is an event invoke with no answer channel
    /// (`RegionSettings.cs` 120-123) and the LSL call answers void whatever the
    /// store does with the row.
    ///
    /// # The assignment and the admission are one step
    ///
    /// At the pin the two are adjacent statements in one body and the call
    /// answers void either way, so there is no state in which the model holds one
    /// bool and the stored row another. Ferroan admits the save on the region's
    /// write worker and the frame thread does not wait for it (D39), so the
    /// admission can be refused where the pin's cannot: the queue is bounded by
    /// [`SETTINGS_SAVE_JOBS`](crate::environment_door::SETTINGS_SAVE_JOBS) and a
    /// full or closed one drops the job. Assigning the model first and admitting
    /// second would then leave the frame holding a value no job carries, and a
    /// restart would load the last admitted one — the two halves of one call
    /// parting company, with the script told the write landed. So a refused
    /// admission puts the model back where it was and the script gets the
    /// refusal, which keeps the bound and makes the frame's value and the last
    /// acknowledged one the same value. The refusal's words are Ferroan's: the
    /// pin has no such case, and
    /// [docs/found/Q520.md](../../../../docs/found/Q520.md) records the
    /// divergence.
    ///
    /// The gate runs through [`Scene::scene_ossl_check`] and not
    /// [`Scene::scene_gated`], for the same reason the other four do: the check
    /// the pin's body opens with reads `m_host` and `OsslItem`
    /// (`LSLSystemAPI.cs` 11748-11749), and `scene_gated`'s caller carries a nil
    /// host owner and no item, so an `Allow_` line naming the calling part's
    /// owner would be refused where `OsslGate.cs` 217 admits it.
    pub(super) fn scene_set_region_sun_settings(&mut self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osSetRegionSunSettings", call)
        {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let Some(&use_estate_sun) = call.args.ints.first() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its integer is the shape that check cannot
            // produce.
            return SceneAnswer::Failed(
                "osSetRegionSunSettings arrived without its integer".into(),
            );
        };
        let use_estate_sun = use_estate_sun != 0;
        let previous = self.region_info.settings.use_estate_sun;
        self.region_info.settings.use_estate_sun = use_estate_sun;
        if let Err(text) = self.admit_settings_save(SettingsSave::Sun(use_estate_sun), None) {
            self.region_info.settings.use_estate_sun = previous;
            return SceneAnswer::Failed(format!("osSetRegionSunSettings: {text}").into());
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osSetEstateSunSettings` (Q520): `OsslCheck(TlHigh,
    /// "osSetEstateSunSettings");` and nothing else (`LSLSystemAPI.cs`
    /// 13554-13557). The pin's own doc comment over the body says why: "High
    /// upstream, and its whole body is commented out since EEP: a gated no-op,
    /// kept so the call compiles." The legacy engine's copy at `OSSL_Api.cs`
    /// 1524-1542 has the whole method — the `CheckThreatLevel` included — inside
    /// a block comment, so the two engines disagree on whether the gate runs and
    /// this row follows the Phlox one, which is the engine the region runs.
    ///
    /// Both arguments are unread, and the estate row the name suggests is not
    /// touched: `Scene.RegionInfo.EstateSettings` has no sun field at the pin and
    /// none here. The gate is the whole of the call, and it reads the calling
    /// part's owner and the script's item as the pin's does
    /// (`LSLSystemAPI.cs` 11748-11749), so an `Allow_` line naming the owner
    /// admits the call at `OsslGate.cs` 217 where the estate-form lines the pin
    /// ships still refuse it under [`NoWorld`] ([D229](../../../../docs/DECISIONS.md)).
    pub(super) fn scene_set_estate_sun_settings(&self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osSetEstateSunSettings", call)
        {
            return SceneAnswer::Failed(error.to_string().into());
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osSetSunParam` (Q520): `OsslCheck(TlNone, "osSetSunParam");
    /// World?.RequestModuleInterface<ISunModule>()?.SetSunParameter(param, value);`
    /// (`LSLSystemAPI.cs` 13590-13594) — the full check at
    /// [`ThreatLevel::None`] and then a null-conditional over an interface no
    /// class in the reference tree implements, so the answer is nothing on every
    /// region and the two arguments are read by nobody. Ferroan links no sun
    /// module and this handler adds none: the gate is the whole of it, and a
    /// later row that installs an `ISunModule` gives this body its second line.
    /// The gate reads the calling part's owner and the script's item
    /// (`LSLSystemAPI.cs` 11748-11749), which is what the pin's own shipped line
    /// for this name (`osslDefaultEnable.ini` 88, an estate form) would be read
    /// against.
    pub(super) fn scene_set_sun_param(&self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) = self.scene_ossl_check(ThreatLevel::None, "osSetSunParam", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osSunSetParam` (Q520): the deprecated name of the same two lines
    /// (`LSLSystemAPI.cs` 13597-13601), over the same absent interface, and the
    /// same gate over the same calling part and item.
    pub(super) fn scene_sun_set_param(&self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) = self.scene_ossl_check(ThreatLevel::None, "osSunSetParam", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        SceneAnswer::Value(SceneValue::Void)
    }
}

/// What the region's day fraction answered (Q520), the three outcomes
/// `osGetCurrentSunHour`'s read carries. Q547's `ApparentTimeFraction` is this
/// enum and its four names share the shape; it stays a copy for the reason the
/// module note gives.
enum SunSettingsFraction {
    /// The pin's `World?.RequestModuleInterface<IEnvironmentModule>()`
    /// answering null, so `env == null ? 0f` (13564) answers the hour and the
    /// script keeps running.
    Fallback,
    /// The read ran and the module answered a day fraction, clamped to `0..=1`
    /// by `GetDayFractionTime` (1013-1018).
    Answered(f32),
    /// The module is installed and holds no environment, so the pin's
    /// `GetRegionDayFractionTime` (1021-1024) dereferences a null one and the
    /// engine stops the script.
    Refused,
}

/// What `osGetSunParam("day_length")` answered (Q520): the pin's one branch for
/// the two nulls and the two throws past it.
enum SunSettingsDayLength {
    /// No environment module, or no calling part: the `day_length` arm's own
    /// `env == null || m_host == null ? 14400f` (13574, inside the case at
    /// 13572), one branch and one answer. The switch's other arms answer their
    /// own constants and never reach this variant.
    Fallback,
    /// The module and the part are both there and the frame holds no parcel map,
    /// which the pin meets as the null `m_landChannel` at
    /// `EnvironmentModule.cs` 999.
    NoLand,
    /// The parcel map holds no environment for the position and neither the
    /// region nor the default has one, so `GetDayLength(pos).DayLength`
    /// (1101) dereferences a null.
    NoEnvironment,
    /// The looked-up environment's own `DayLength`, which is a parcel's when the
    /// part stands on one with an environment cell of its own.
    Answered(i32),
}

/// The pin's null environment, the module installed and holding none (Q520):
/// the same throw Q461's and Q547's copies state, in the same words.
fn gone_environment(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!("{function}: the environment module holds no environment, which the pin throws on")
            .into(),
    )
}

/// The pin's null land channel (Q520): `m_landChannel` is assigned only inside
/// `RegionLoaded` (`EnvironmentModule.cs` 144) and dereferenced with no null
/// check at 999, so a position-form read before the region loads throws. The
/// window closes before logins in production; this row's replay holds it open,
/// posting the call straight to the frame's dispatch where `RegionLoaded` never
/// runs.
fn gone_land_channel(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!(
            "{function}: the region holds no land channel, which the pin's parcel lookup throws on"
        )
        .into(),
    )
}
