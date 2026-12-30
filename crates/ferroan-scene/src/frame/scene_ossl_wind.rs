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
// Source/OpenSim.Region.Framework/Interfaces/WindVolumeRules.cs 1-6 carries
// (c) 2026 Legion Builds under the Mozilla Public License, v. 2.0:
//
// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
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
// From HalcyonGrid/phlox (Source/Halcyon.Phlox/Glue/SyscallShim.cs, commit
// e805a56), modified 2026 by Legion Builds. Licence: Apache License 2.0, see
// licenses/Phlox.txt. This file was changed: it cites the pin's three inline
// shims and their routing, and holds no VM, no glue layer and no syscall
// dispatch of its own.
//
// This port remains available under the three licences above and forms part of
// Ferroan's MIT-licensed work.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (the three bodies 13604-13608 `osWindActiveModelPluginName`,
//      13611-13620 `osSetWindParam` and 13623-13629 `osGetWindParam`, and the
//      two-argument `OsslCheck` they open with, 11748-11749)
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs
//     (the three shims 8584-8588, 8589-8595 and 8596-8602, all three inline:
//      none of the row defers its body off the script thread, so a gate
//      refusal stops the script with the gate's thrown text)
//   Source/Phlox.ScriptEngine/OsslGate.cs
//     (`Check` and `Test`: the master switch 123-124, the threat text
//      211 and the caller's owner and role tokens 216-246)
//   Source/OpenSim.Region.CoreModules/World/Wind/WindModule.cs
//     (`WindParamSet` 600-618, `WindParamGet` 621-632, the
//      `WindActiveModelPluginName` property 639-651, the module's early return
//      for a region ini with no `[Wind]` section 106-109, the plugin discovery
//      and selection 111-158 and the default `wind_plugin` name 57)
//   Source/OpenSim.Region.CoreModules/World/Wind/Plugins/SimpleRandomWind.cs
//     (the pin's default model and its one parameter: `Name` 52-55, the
//      `m_strength` default of 1.0 43, `WindParamSet` 147-155 and
//      `WindParamGet` 157-166)
//   Source/OpenSim.Region.Framework/Interfaces/WindVolumeRules.cs
//     (`WindVolumeAccess.MayChangeWind` 144-148, the weather's own door)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//     (`CanIssueEstateCommand` 867-880 and `IsGod` 883-895, the handler loops
//      the door reads)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (the handler subscriptions 256-262 the two events above carry)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q534 (P4.G18.5), the wind parameters for scripts: the three `os*` wind
//! calls the plan's wind row names — the active model's name, the parameter
//! write and the parameter read.
//!
//! The state is Q463's and Q570's and this row adds none: the region's
//! [`crate::wind::WindModule`] is the pin's module ported, with Q570's
//! `SimpleRandomWind` — the pin's default model, whose one parameter is
//! `strength` and whose default is `1.0` — as its only discovered plugin, and
//! the three handlers here are the script faces of `IWindModule`'s
//! `WindActiveModelPluginName`, `WindParamSet` and `WindParamGet`. The pin's
//! bodies are the Phlox faces in `LSLSystemAPI.cs` — the recording this row's
//! oracle makes is the Phlox harness's — with the `OsslCheck` they open with
//! resolved through `Scene::scene_ossl_check_world`, the pin's `OsslGate.Check`
//! against the calling part's owner and script item and [`WindEstateWorld`],
//! which answers the two estate tokens from the region's own estate mirror and
//! leaves the parcel and god tokens failing closed as D229 records, and each at
//! the level the pin names: `TlNone` for the name and `TlVeryLow` for the two
//! parameter calls.
//!
//! # The write's weather door
//!
//! `osSetWindParam` is the row's one call with a second door. With the
//! weather store switched on, `WindVolumeAccess.MayChangeWind`
//! (`WindVolumeRules.cs` 144-148) admits the estate command holder or a god —
//! `Scene.Permissions.CanIssueEstateCommand(owner, false)` (867-880) or
//! `IsGod(owner)` (883-895), the two handler loops `PermissionsModule`
//! subscribes (256-262) — and refuses every other script silently: the body
//! returns, the write never happens and the script goes on. With the store off
//! the door is skipped and the call is open to every script that passes the
//! `[OSSL]` gate, as before. [`Scene::may_change_wind`] folds the rule the way
//! this frame answers both events elsewhere: [`Scene::is_god`] for `IsGod` —
//! true with no permissions module subscribed, the bypass arm under
//! `serverside_object_permissions = false` and the folded `is_administrator`
//! rule under enforcement — and the installed estate rule,
//! [`crate::parcels::ParcelMap::is_estate_staff`], for the estate command.
//!
//! The handler-less arm is this door's and not a deferral. Both facades answer
//! **true** when their event has no subscriber, so a region with no
//! `DefaultPermissionsModule` admits every caller here; [`Scene::is_god`] is
//! that facade and [`Scene::permissions_is_god`] — which keeps `NoModule` on
//! the folded rule as Q386 records
//! ([docs/found/Q386.md](../../../../docs/found/Q386.md)) — is not, and reading
//! it refused a write the pin stored (`docs/found/Q534.md` FIX 2: `9.0` at the
//! pin, `1.0` kept here). The recording witnesses it in its `unsubscribed`
//! section, which subscribes neither handler and runs the default gate; the
//! four sections whose script survives the gate and reaches the door —
//! `params`, `refused`, `god` and `estate-manager` — subscribe the pin's two
//! handlers and install the frame's two rules for the same callers, so both
//! sides answer from a subscribed rule there. A fifth, `weather-off`, survives
//! the gate with its handlers subscribed and skips the door with the store off,
//! which is the one section where the handler stance and the door never meet.
//! `no-wind-module` reads no handler at all — the pin's module is null there,
//! the set requiring
//! `RequestModuleInterface` to answer null for an ini with no `[Wind]`
//! section, and the body returns before the door, while the frame's disabled
//! module reads the door with no rule installed and refuses there. Neither
//! side writes, which is what the recording carries.
//!
//! # The pin's null module and this frame's disabled one
//!
//! The three bodies open with `World?.RequestModuleInterface<IWindModule>()`
//! and each carries the null arm: the name answers `string.Empty`, the write
//! returns and the read answers `0f`. The frame owns its wind module for the
//! region's whole life — there is no state where the request answers null —
//! and the disabled module converges on the same three answers through the
//! empty plugin map: no active plugin reads the empty name, `wind_param_get`
//! answers `Err` and the handler folds it to `0f` as the body's catch does,
//! and `wind_param_set` answers `Err` — `Could not find plugin {0}`,
//! `WindModule.cs` 600-606 — which the swallowed result drops as the pin's
//! catch drops the throw. Q463's no-wind-section recorded the module's absence
//! from the other side; this row's `no-wind-module` section records all three
//! null arms in one script.
//!
//! # What a recording cannot spell
//!
//! A non-finite value reaches [`crate::wind::WindModule::wind_param_set`] and
//! is refused with the pin's own warning, the value unchanged
//! (`WindModule.cs` 604-610); an LSL script has no literal that spells a NaN
//! through the float the bridge carries, so the row's handler tests pass one
//! directly. An unknown parameter or an unknown plugin is recorded on both
//! sides: the write is a no-op — the plugin's `switch` has no default
//! (`SimpleRandomWind.cs` 147-155) — and the read answers `0`, the module's
//! `Unknown {0} parameter {1}` throw (157-166) folded by the handler as the
//! body's catch folds it.
//!
//! [`docs/found/Q534.md`](../../../../docs/found/Q534.md) records the row.

use super::*;

/// The estate facts the pin's `Test` reads through
/// `world.RegionInfo.EstateSettings` (`OsslGate.cs` 229-232) for the three
/// wind calls' grant, and nothing else.
///
/// The three bodies open with the same `OsslCheck`, and the shipped ini
/// gives the write the estate forms — `Allow_osSetWindParam =
/// ${OSSL|osslParcelOG}ESTATE_MANAGER,ESTATE_OWNER`
/// (`osslDefaultEnable.ini` 111, which expands to the two tokens because
/// `osslParcelOG` is empty at 63) — so the write's grant reads
/// `EstateSettings.EstateOwner.Equals(ownerId)` and
/// `IsEstateManagerOrOwner(ownerId)` against the caller's owner, the script
/// item's owner where there is one (`OsslGate.cs` 216). [`NoWorld`]
/// answers neither, so the shipped grant refused an estate manager's write
/// the pin served; this reads the two off the region's own estate mirror,
/// [`crate::parcels::ParcelMap::estate_owner`] and
/// [`ParcelMap::is_estate_staff`] (`EstateSettings.cs` 376-379: the owner
/// or a manager), and a region with no parcel map answers as [`NoWorld`]
/// did.
///
/// The other four reads stay [`NoWorld`]'s, and D229 records why: the land
/// at the host position needs the `[0.0; 3]` stub replaced, and the three
/// god tokens need the scene's presence and permissions. A grant line
/// carrying `PARCEL_OWNER`, `PARCEL_GROUP_MEMBER`, `GOD`, `GRID_GOD` or
/// `ACTIVE_GOD` still fails closed for every caller. The shipped ini's two
/// other wind lines do not reach them — `Allow_osGetWindParam = true`
/// (100) is the `ALL` control the gate answers at 214 before it reads the
/// world, and `osWindActiveModelPluginName` carries no line at all — but
/// all three calls read this world, so a region that grants the read or
/// the name an estate form is served the same facts the write reads.
struct WindEstateWorld {
    parcels: Option<Arc<crate::parcels::ParcelMap>>,
}

impl OsslWorld for WindEstateWorld {
    /// `world.LandChannel.GetLandObject` — D229's open half, not this row's.
    fn land(&self, _position: [f32; 3]) -> Option<LandFacts> {
        None
    }

    /// `world.RegionInfo.EstateSettings.EstateOwner` (`OsslGate.cs`
    /// 229-230), the field 230 compares against the caller's owner. The pin's
    /// estate settings are never null and an unset owner is `UUID.Zero`, which
    /// is what [`crate::parcels::ParcelMap::empty`]'s mirror holds, so the two
    /// compare the same zero and a caller whose owner is the zero UUID is
    /// admitted here as it is there. A scene holding no parcel map at all
    /// answers [`None`] and the token is refused for every caller; that is not
    /// a region — a live one installs the map at startup — and [`NoWorld`]
    /// answered [`None`] for every scene, an estate owner included.
    fn estate_owner(&self) -> Option<Uuid> {
        self.parcels
            .as_deref()
            .map(crate::parcels::ParcelMap::estate_owner)
    }

    /// `IsEstateManagerOrOwner(caller)` (`EstateSettings.cs` 376-379).
    fn is_estate_manager_or_owner(&self, caller: Uuid) -> bool {
        self.parcels
            .as_deref()
            .is_some_and(|parcels| parcels.is_estate_staff(caller))
    }

    /// `world.Permissions.IsGridGod` — D229's open half.
    fn is_grid_god(&self, _caller: Uuid) -> bool {
        false
    }

    /// `world.Permissions.IsAdministrator` — D229's open half. The weather
    /// door reads the god rule through [`Scene::is_god`], which is a
    /// different question from this token: 234 asks the world's permissions
    /// facade and 13618 asks the scene's.
    fn is_administrator(&self, _caller: Uuid) -> bool {
        false
    }

    /// `world.GetScenePresence(caller)` a god — D229's open half.
    fn active_god(&self, _caller: Uuid) -> bool {
        false
    }
}

impl Scene {
    /// The world the three wind calls read their grant through
    /// ([`WindEstateWorld`]): the region's estate mirror when it has one.
    ///
    /// The mirror is carried by `Arc` and cloned here rather than borrowed,
    /// because the write the gate opens ends at `WindModule::wind_param_set`,
    /// which takes `&mut self` (`wind.rs` 650-656) and so cannot run beside a
    /// borrow of the whole scene. One refcount bump per call is the price of
    /// the gate and the write sharing no borrow.
    fn wind_estate_world(&self) -> WindEstateWorld {
        WindEstateWorld {
            parcels: self.parcels.clone(),
        }
    }

    /// The weather's own door of `osSetWindParam`
    /// (`LSLSystemAPI.cs` 13618): with the store switched on, the estate
    /// command holder or a god, and no one else.
    ///
    /// `WindVolumeAccess.MayChangeWind` (`WindVolumeRules.cs` 144-148) is
    /// `scene?.Permissions == null` answering false and otherwise
    /// `CanIssueEstateCommand(owner, false) || IsGod(owner)` — the two handler
    /// loops `Scene.Permissions.cs` 867-880 and 883-895 run, the events
    /// `PermissionsModule` subscribes (`PermissionsModule.cs` 256-262). With
    /// the module installed the estate command folds to `IsAdministrator ||
    /// IsEstateManager` (600-700) and `IsGod` to the `IsAdministrator`
    /// handler, so the rule is the estate staff or an administrator — this
    /// frame's [`Self::is_god`] for the god half and
    /// [`crate::parcels::ParcelMap::is_estate_staff`] for the estate half.
    ///
    /// The god half reads [`Self::is_god`] and not
    /// [`Self::permissions_is_god`], and the difference is the handler-less
    /// arm this door has to carry. Both facades answer **true** when their
    /// event has no subscriber — `CanIssueEstateCommand` at 867-880 and
    /// `IsGod` at 883-895 each return `true` after finding no handler — so a
    /// region with no `DefaultPermissionsModule` subscribed admits every
    /// caller here, estate role or none. `is_god` is that facade: `NoModule`
    /// answers true, `Bypass` the non-nil arm and `Enforce` the installed
    /// administrator rule. `permissions_is_god` keeps `NoModule` on the folded
    /// rule as Q386's recorded deferral, which for this door refused a write
    /// the pin stored (`docs/found/Q534.md`'s FIX 2 measurement: 9.0 at the
    /// pin, `1.0` kept here). The estate half needs no mode arm of its own —
    /// under `NoModule` the god half already answers true and the `||` never
    /// reaches it.
    fn may_change_wind(&self, owner: Uuid) -> bool {
        self.is_god(owner)
            || self
                .parcels
                .as_ref()
                .is_some_and(|parcels| parcels.is_estate_staff(owner))
    }

    /// The calling part's owner, resolved the way [`Self::scene_ossl_check`]
    /// resolves the `host_owner` the gate's `Test` reads as `m_host.OwnerID`:
    /// the part the frame holds answers its stored owner, and a part the region
    /// no longer holds reads the nil owner — the pin's `m_host` is a live part
    /// whose script stops with it, so the two cannot be told apart from here
    /// and both refuse the door.
    fn wind_host_owner(&self, call: &SceneCall) -> Uuid {
        self.scene_owner_local(&call.owner)
            .and_then(|local_id| self.with_target(local_id, |target| target.part.owner_id))
            .unwrap_or_else(Uuid::nil)
    }

    /// `osWindActiveModelPluginName()` (`LSLSystemAPI.cs` 13604-13608): the
    /// gate at `OsslCheck(TlNone, "osWindActiveModelPluginName")`, then
    /// `World?.RequestModuleInterface<IWindModule>()?.WindActiveModelPluginName
    /// ?? string.Empty` — the property (`WindModule.cs` 639-651) is the active
    /// plugin's `Name`, or the empty string for the module the region did not
    /// take, which is this frame's disabled module and not a stop.
    ///
    /// `TlNone` is the level the default ceiling always admits; a ceiling
    /// lowered below it still refuses, with the threat text
    /// (`OsslGate.cs` 211).
    pub(super) fn scene_os_wind_active_model_plugin_name(&self, call: &SceneCall) -> SceneAnswer {
        let world = self.wind_estate_world();
        if let Err(error) = self.scene_ossl_check_world(
            ThreatLevel::None,
            "osWindActiveModelPluginName",
            call,
            &world,
        ) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        // 13607: the name, or the empty string. The frame's wind module answers
        // the empty string for the module that took no region, converging on
        // the pin's null arm.
        SceneAnswer::Value(SceneValue::Text(
            self.wind
                .wind_active_model_plugin_name()
                .as_bytes()
                .to_vec(),
        ))
    }

    /// `osSetWindParam(string plugin, string param, float value)`
    /// (`LSLSystemAPI.cs` 13611-13620): the gate at `OsslCheck(TlVeryLow,
    /// "osSetWindParam")`, then the pin's null-module return, then the
    /// weather's door — `if (wind.WindVolumes?.Enabled == true &&
    /// !WindVolumeAccess.MayChangeWind(World, m_host.OwnerID)) return;` — and
    /// finally `wind.WindParamSet(plugin, param, value)` inside a try whose
    /// catch swallows everything.
    ///
    /// The refusal at the door is silent and the script goes on: no answer, no
    /// throw, nothing written. The swallowed write is the pin's catch, and it
    /// covers both the unknown plugin's `Could not find plugin {0}` throw
    /// (`WindModule.cs` 600-606) and the non-finite value's warning-and-return
    /// (604-610), the module leaving the value unchanged. The frame's disabled
    /// module converges on the pin's null arm through the same swallowed
    /// `Err`; the module doc carries the convergence.
    pub(super) fn scene_os_set_wind_param(&mut self, call: &SceneCall) -> SceneAnswer {
        // The grant reads the region's estate facts (`OsslGate.cs` 229-232),
        // which is what the shipped ini's `ESTATE_MANAGER,ESTATE_OWNER` line
        // asks for; [`NoWorld`] refused an estate manager's write the pin
        // served. D229 records the limitation for every other caller.
        let world = self.wind_estate_world();
        if let Err(error) =
            self.scene_ossl_check_world(ThreatLevel::VeryLow, "osSetWindParam", call, &world)
        {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(plugin) = call.args.texts.first() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its plugin is a shape that check cannot
            // produce.
            return SceneAnswer::Failed("osSetWindParam arrived without its plugin".into());
        };
        let Some(param) = call.args.texts.get(1) else {
            return SceneAnswer::Failed("osSetWindParam arrived without its parameter".into());
        };
        let Some(value) = call.args.floats.first() else {
            return SceneAnswer::Failed("osSetWindParam arrived without its value".into());
        };
        // 13616-13618: the weather's door, the pin's comment and all — with
        // [Weather] enabled only an estate owner, estate manager or god may
        // change the region's wind from a script, and with it off the call is
        // open to every script that passes the [OSSL] gate. The pin's
        // `WindVolumes?.Enabled` null answers the door's open side; the frame's
        // store is always there and answers the same when the weather is off.
        let host_owner = self.wind_host_owner(call);
        if self.wind.wind_volumes().enabled() && !self.may_change_wind(host_owner) {
            return gone;
        }
        // 13619: the write inside the pin's try. The unknown plugin's `Err` and
        // the non-finite value's refusal are the swallowed result.
        let _ = self.wind.wind_param_set(
            &String::from_utf8_lossy(plugin),
            &String::from_utf8_lossy(param),
            *value,
        );
        gone
    }

    /// `osGetWindParam(string plugin, string param)`
    /// (`LSLSystemAPI.cs` 13623-13629): the gate at `OsslCheck(TlVeryLow,
    /// "osGetWindParam")`, then the pin's null-module `return 0f`, then
    /// `wind.WindParamGet(plugin, param)` inside a try whose catch answers
    /// `0f`.
    ///
    /// The read carries no weather door — `osSetWindParam`'s refusal leaves the
    /// reader answering the stored value — and the catch covers both throws the
    /// module makes: the unknown plugin's `Could not find plugin {0}`
    /// (`WindModule.cs` 621-632) and the unknown parameter's `Unknown {0}
    /// parameter {1}` (`SimpleRandomWind.cs` 157-166). Both fold to the zero.
    pub(super) fn scene_os_get_wind_param(&self, call: &SceneCall) -> SceneAnswer {
        let world = self.wind_estate_world();
        if let Err(error) =
            self.scene_ossl_check_world(ThreatLevel::VeryLow, "osGetWindParam", call, &world)
        {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let Some(plugin) = call.args.texts.first() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its plugin is a shape that check cannot
            // produce.
            return SceneAnswer::Failed("osGetWindParam arrived without its plugin".into());
        };
        let Some(param) = call.args.texts.get(1) else {
            return SceneAnswer::Failed("osGetWindParam arrived without its parameter".into());
        };
        // 13628: the read inside the pin's try, whose catch answers `0f`.
        let value = self
            .wind
            .wind_param_get(
                &String::from_utf8_lossy(plugin),
                &String::from_utf8_lossy(param),
            )
            .unwrap_or(0.0);
        SceneAnswer::Value(SceneValue::Float(value))
    }
}
