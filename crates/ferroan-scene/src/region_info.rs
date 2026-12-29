/*
 * Copyright (c) Contributors, http://opensimulator.org/
 * See CONTRIBUTORS.TXT for a full list of copyright holders.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *     * Redistributions of source code must retain the above copyright
 *       notice, this list of conditions and the following disclaimer.
 *     * Redistributions in binary form must reproduce the above copyright
 *       notice, this list of conditions and the following disclaimer in the
 *       documentation and/or other materials provided with the distribution.
 *     * Neither the name of the OpenSimulator Project nor the
 *       names of its contributors may be used to endorse or promote products
 *       derived from this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
 * EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
 * DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

/*
 * Copyright (c) 2006-2016, openmetaverse.co
 * All rights reserved.
 *
 * - Redistribution and use in source and binary forms, with or without
 *   modification, are permitted provided that the following conditions are met:
 *
 * - Redistributions of source code must retain the above copyright notice, this
 *   list of conditions and the following disclaimer.
 * - Neither the name of the openmetaverse.co nor the names
 *   of its contributors may be used to endorse or promote products derived from
 *   this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
 * AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
 * IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
 * ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
 * LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
 * CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
 * SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
 * INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
 * CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
 * ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
 * POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (GetRegionFlags 134-191, HandleRegionInfoRequest 1894-1920,
//      SendRegionInfoPacketToAll 2202-2209, HandleChangeEstateCovenantRequest
//      787-796, HandleEstateCovenantRequest 1922-1924)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendRegionInfoToEstateMenu 6635-6677, SendEstateCovenantInformation
//      6679-6689)
//   Source/OpenSim.Framework/RegionInfo.cs (AgentCapacity 698, AccessLevel
//     295-298, RegionType 300-303, RegionName 351)
//   Source/OpenSim.Framework/RegionSettings.cs (Covenant 409-414,
//     CovenantChangedDateTime 417-422), EstateSettings.cs (EstateOwner
//     228-233), RegionInfoForEstateMenuArgs.cs, Util.cs
//     (ConvertMaturityToAccessLevel 2669-2687, StringToBytes256 2880-2883,
//     UnixTimeSinceEpoch 1143-1147)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenMetaverse/Simulator.cs (RegionFlags), OpenMetaverse.Types/
//     UtilsConversions.cs (StringToBytes 1976-2001)
//   at OpenSim-NGC/libopenmetaverse
//    a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's live estate and region-settings state, the flags word
//! `EstateManagementModule.GetRegionFlags` returns, the `RegionInfo` (142)
//! packet `SendRegionInfoToEstateMenu` writes, and the `EstateCovenantReply`
//! (204) `SendEstateCovenantInformation` writes for the (203) request
//! (Q724).
//!
//! `HandleRegionInfoRequest` (`EstateManagementModule.cs` 1894-1920) assembles
//! one `RegionInfoForEstateMenuArgs` from `Scene.RegionInfo`, its
//! `RegionSettings` and its `EstateSettings`, and hands it to the client.
//! `SendRegionInfoPacketToAll` (2202-2209) does that for every client through
//! `Scene.ForEachClient`. [`RegionInfoModel`] is that state, kept once for the
//! region instead of per client, and [`RegionInfoModel::packet`] is the
//! packet one client would get.
//!
//! The flags word is a *different* function from the one the handshake
//! carries. `HandshakeConfig.region_flags` ports
//! `LLClientView.GetRegionFlags` (`LLClientView.cs` 842-…), which sets
//! `SunFixed`, derives `AllowParcelAccessOverride` from `!TaxFree` and
//! `ExternallyVisible` from `PublicAccess`. [`region_flags`] ports
//! `EstateManagementModule.GetRegionFlags`, which sets neither of those,
//! reads `AllowEnvironmentOverride` from the estate, and comments `SunFixed`
//! out (165-166). The two words share bits but not rules, and
//! `HandshakeConfig`'s `SETTINGS_FLAG_MASK` is the handshake's mask over them
//! and does not apply here.

use ferroan_diag::{Action, Hit, Kind, REGION_INFO_TEXT, hit};
use ferroan_protocol::msgs::{self, estate_covenant_reply, region_info};
use uuid::Uuid;

use crate::estate_store::{EstateBan, StoredEstate};
use crate::settings::{
    MAX_TERRAIN_RAISE, MAX_WATER, MIN_TERRAIN_LOWER, MIN_TERRAIN_RAISE, MIN_WATER, RegionSettings,
    clamp_utils,
};

/// `OpenMetaverse.RegionFlags` (`OpenMetaverse/Simulator.cs` 41-111), the bits
/// [`region_flags`] sets. Bits 10 and 11 are the enum's `SkipAgentAction` and
/// `SkipUpdateInterestList`; `GetRegionFlags` reuses them for `Casino` and
/// `GodBlockSearch` by casting the literal (160-163), which is what this
/// reproduces.
mod bit {
    pub(super) const ALLOW_DAMAGE: u32 = 1 << 0;
    pub(super) const ALLOW_LANDMARK: u32 = 1 << 1;
    pub(super) const ALLOW_SET_HOME: u32 = 1 << 2;
    pub(super) const RESET_HOME_ON_TELEPORT: u32 = 1 << 3;
    pub(super) const ALLOW_ENVIRONMENT_OVERRIDE: u32 = 1 << 9;
    pub(super) const CASINO: u32 = 1 << 10;
    pub(super) const GOD_BLOCK_SEARCH: u32 = 1 << 11;
    pub(super) const SKIP_COLLISIONS: u32 = 1 << 12;
    pub(super) const SKIP_SCRIPTS: u32 = 1 << 13;
    pub(super) const SKIP_PHYSICS: u32 = 1 << 14;
    pub(super) const BLOCK_DWELL: u32 = 1 << 18;
    pub(super) const NO_FLY: u32 = 1 << 19;
    pub(super) const RESTRICT_PUSH_OBJECT: u32 = 1 << 22;
    pub(super) const ALLOW_PARCEL_CHANGES: u32 = 1 << 26;
    pub(super) const ALLOW_VOICE: u32 = 1 << 28;
    pub(super) const BLOCK_PARCEL_SEARCH: u32 = 1 << 29;
    /// `RegionSettings.BlockTerraform`'s bit.
    pub(super) const BLOCK_TERRAFORM: u32 = 1 << 6;
    /// Set when `AllowLandResell` is *false* (144-145).
    pub(super) const BLOCK_LAND_RESELL: u32 = 1 << 7;
    pub(super) const SANDBOX: u32 = 1 << 8;
    // The bits [`RegionInfoModel::estate_flags`] reads and no other method here
    // sets. `OpenMetaverse.RegionFlags` is not readable from this host, so every
    // one of these is measured: `fixtures/region-write/cases/estateflags.txt`'s
    // `estateflags` rows flip each `EstateSettings` bool the method tests and
    // record the bits the flip moves (Q715).
    /// Set when `EstateSettings.TaxFree` is *false* (2372-2373).
    pub(super) const ALLOW_PARCEL_ACCESS_OVERRIDE: u32 = 1 << 5;
    /// `RegionFlags.ExternallyVisible`, half of what `PublicAccess` sets
    /// (2375-2376). The other half is `PUBLIC_ALLOWED`.
    pub(super) const EXTERNALLY_VISIBLE: u32 = 1 << 15;
    /// `RegionFlags.PublicAllowed`, the other half of `PublicAccess`
    /// (2375-2376). Bit 17 is the one bit the estate word carries that the
    /// handshake word does not.
    pub(super) const PUBLIC_ALLOWED: u32 = 1 << 17;
    pub(super) const ALLOW_DIRECT_TELEPORT: u32 = 1 << 20;
    pub(super) const ESTATE_SKIP_SCRIPTS: u32 = 1 << 21;
    pub(super) const DENY_ANONYMOUS: u32 = 1 << 23;
    pub(super) const DENY_IDENTIFIED: u32 = 1 << 24;
    pub(super) const DENY_TRANSACTED: u32 = 1 << 25;
    /// The bit `EstateSettings.AbuseEmailToEstateOwner` sets (2393-2394), under
    /// the pin's comment "now is block fly".
    pub(super) const ABUSE_EMAIL_TO_ESTATE_OWNER: u32 = 1 << 27;
    /// The bit `EstateSettings.DenyMinors` sets (2398-2399); the enum name is
    /// not the field's.
    pub(super) const DENY_AGE_UNVERIFIED: u32 = 1 << 30;
}

/// Bytes of text one `RegionInfo` text field carries. The template gives both
/// `RegionInfo.SimName` and `RegionInfo2.ProductName` a one-byte length
/// (`message_template.msg` 2983 and 3002-3003), so 254 text bytes and the NUL
/// is all the field holds.
pub(super) const TEXT_MAX_WITH_NUL: usize = 255;

/// `RegionSettings` fields [`region_flags`] and the packet read, each with the
/// C# field initializer it starts from (`RegionSettings.cs` 135-467). A
/// region whose store gave no row keeps these, as `Scene.RegionInfo`
/// keeps a fresh `RegionSettings`.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionInfoSettings {
    /// `AllowDamage` (149), default false.
    pub allow_damage: bool,
    /// `BlockTerraform` (135), default false.
    pub block_terraform: bool,
    /// `AllowLandResell` (163), default true. The flags word sets
    /// `BlockLandResell` when this is false.
    pub allow_land_resell: bool,
    /// `DisableCollisions` (212), default false.
    pub disable_collisions: bool,
    /// `DisableScripts` (205), default false.
    pub disable_scripts: bool,
    /// `DisablePhysics` (219), default false.
    pub disable_physics: bool,
    /// `BlockFly` (142), default false.
    pub block_fly: bool,
    /// `RestrictPushing` (156), default false.
    pub restrict_pushing: bool,
    /// `AllowLandJoinDivide` (170), default true.
    pub allow_land_join_divide: bool,
    /// `BlockShowInSearch` (177), default false.
    pub block_show_in_search: bool,
    /// `GodBlockSearch` (460), default false. Sets bit 11 (160-161).
    pub god_block_search: bool,
    /// `Casino` (467), default false. Sets bit 10 (162-163).
    pub casino: bool,
    /// `Sandbox` (371), default false.
    pub sandbox: bool,
    /// `AgentLimit` (184), default 40. The packet's `MaxAgents` byte and
    /// `MaxAgents32`.
    pub agent_limit: i32,
    /// `ObjectBonus` (191), default 1.0.
    pub object_bonus: f64,
    /// `Maturity` (198), default 0. `Scene.RegionInfo.AccessLevel` derives
    /// from it.
    pub maturity: i32,
    /// `WaterHeight` (343), default 20.
    pub water_height: f64,
    /// `TerrainRaiseLimit` (350), default 100.
    pub terrain_raise_limit: f64,
    /// `TerrainLowerLimit` (357), default -100.
    pub terrain_lower_limit: f64,
    /// `UseEstateSun` (`RegionSettings.cs` 363-368), default true: the one sun
    /// member of the pin's in-memory object that carries state. Q803's
    /// scene-side home for the region's sun settings, and the only one of the
    /// four the script-driven `Save()` has to persist — the other three are
    /// inert properties whose getters are constants and whose setters are
    /// empty ([`Self::fixed_sun`], [`Self::sun_position`],
    /// [`Self::sun_vector`]), so `RegionSettings.cs` 377-407 has nothing to
    /// store behind them and [`crate::settings::prepared`] writes their
    /// constants whatever a legacy row kept.
    ///
    /// No packet reads it: `HandleRegionInfoRequest`
    /// (`EstateManagementModule.cs` 1911) puts the literal `false` in the
    /// `RegionInfo` args — `useEstateSun = false` — which `LLClientView.cs`
    /// 6654 copies into the estate menu's reply block and [`Self::packet`]
    /// reproduces at its `use_estate_sun`. The estate's own sun settings are a
    /// different object and a different field: `EstateSettings.FixedSun`
    /// (`EstateSettings.cs` 126-131) hard-codes its setter to false, and it has
    /// no `UseEstateSun` at all. What reads `use_estate_sun` is the stored
    /// column, and the writer that carries it is the script-driven save Q803
    /// adds.
    pub use_estate_sun: bool,
    /// `Covenant` (`RegionSettings.cs` 409-415), default the nil UUID: the
    /// estate's covenant asset id. The estate floater's `estateupdateinfo`
    /// parameter 6 (`LLClientView.cs` 6717), the (260)
    /// `estatechangecovenantid` write (Q724) that stores it and the (203)
    /// request that answers with it.
    pub covenant: Uuid,
    /// `CovenantChangedDateTime` (417-423), default 0: Unix seconds
    /// (`Util.UnixTimeSinceEpoch()`, `Util.cs` 1143-1147). The floater's
    /// `estateupdateinfo` parameter 7 (6718), cast `(uint)` at the call site
    /// (`EstateManagementModule.cs` 513), and the covenant write's own stamp,
    /// sent as the reply's `CovenantTimestamp` through the pin's `(uint)` cast
    /// (6685, Q724).
    pub covenant_changed: i32,
    /// `LoadedCreationDateTime` (425-430), default 0. The stamp the two
    /// creation-stamp script calls format; MySQL and PostgreSQL carry it in
    /// the row and the SQLite table has no column, so a SQLite load keeps 0
    /// ([`crate::settings`]). No packet reads it.
    pub loaded_creation_datetime: i32,
    /// `LoadedCreationID` (452-457), default the empty string: a fresh
    /// `RegionSettings` holds null and the pin's call answers
    /// `?? string.Empty`, and a NULL cell loads as the empty string
    /// (`BuildRegionSettings`). No packet reads it.
    pub loaded_creation_id: String,
}

impl Default for RegionInfoSettings {
    fn default() -> Self {
        Self {
            allow_damage: false,
            block_terraform: false,
            allow_land_resell: true,
            disable_collisions: false,
            disable_scripts: false,
            disable_physics: false,
            block_fly: false,
            restrict_pushing: false,
            allow_land_join_divide: true,
            block_show_in_search: false,
            god_block_search: false,
            casino: false,
            sandbox: false,
            agent_limit: 40,
            object_bonus: 1.0,
            maturity: 0,
            water_height: 20.0,
            terrain_raise_limit: 100.0,
            terrain_lower_limit: -100.0,
            use_estate_sun: true,
            covenant: Uuid::nil(),
            covenant_changed: 0,
            loaded_creation_datetime: 0,
            loaded_creation_id: String::new(),
        }
    }
}

impl RegionInfoSettings {
    /// The stored row's values, with the C# fresh defaults for the fields this
    /// module reads.
    fn from_stored(settings: &RegionSettings) -> Self {
        Self {
            allow_damage: settings.allow_damage,
            block_terraform: settings.block_terraform,
            allow_land_resell: settings.allow_land_resell,
            disable_collisions: settings.disable_collisions,
            disable_scripts: settings.disable_scripts,
            disable_physics: settings.disable_physics,
            block_fly: settings.block_fly,
            restrict_pushing: settings.restrict_pushing,
            allow_land_join_divide: settings.allow_land_join_divide,
            block_show_in_search: settings.block_show_in_search,
            god_block_search: settings.god_block_search,
            casino: settings.casino,
            sandbox: settings.sandbox,
            agent_limit: settings.agent_limit,
            object_bonus: settings.object_bonus,
            maturity: settings.maturity,
            water_height: settings.water_height,
            terrain_raise_limit: settings.terrain_raise_limit,
            terrain_lower_limit: settings.terrain_lower_limit,
            use_estate_sun: settings.use_estate_sun,
            covenant: settings.covenant,
            covenant_changed: settings.covenant_datetime,
            loaded_creation_datetime: settings.loaded_creation_datetime,
            loaded_creation_id: settings.loaded_creation_id.clone(),
        }
    }

    /// `RegionSettings.LoadedCreationDate` (`RegionSettings.cs` 432-440 at
    /// Pin10 `7dbaf74dd6`): the stored stamp as the epoch plus that many
    /// seconds, rendered with the server culture's long date. The pin builds
    /// `new DateTime(1970, 1, 1) + new TimeSpan(0, 0, LoadedCreationDateTime)`,
    /// and the three-int `TimeSpan` constructor that binds takes hours, minutes
    /// and **seconds** — so the field named `...DateTime` is Unix seconds, which
    /// a probe of the pin's own expression confirmed (`0, 0, 1440` is `00:24:00`,
    /// and docs/found/Q546.md records it). The pin's `DateTime` is
    /// `Kind.Unspecified`, so `ToLongDateString` renders its own fields with no
    /// zone conversion, and the UTC rendering of the same instant is the same
    /// text; the en-US engine is Q567's port of `DateTime.ToString`.
    ///
    /// `osLoadedCreationDate` answers this (Q546).
    pub fn loaded_creation_date(&self) -> Vec<u8> {
        ferroan_scripting::dotnet_long_date(i64::from(self.loaded_creation_datetime))
    }

    /// `RegionSettings.LoadedCreationTime` (`RegionSettings.cs` 442-450): the
    /// same instant rendered with the long time, which `osLoadedCreationTime`
    /// answers (Q546). The en-US pattern carries the narrow no-break space
    /// before the designator, as ICU 72+ spells it.
    pub fn loaded_creation_time(&self) -> Vec<u8> {
        ferroan_scripting::dotnet_long_time(i64::from(self.loaded_creation_datetime))
    }

    /// `RegionSettings.SunVector` (`RegionSettings.cs` 377-381): the pin's
    /// getter is the constant `Vector3.Zero` and its setter is empty, so the
    /// property has no state and `osSetRegionSunSettings`'s
    /// `rs.SunPosition = sunHour + 6` (Q520) computes a value nothing reads.
    /// Ferroan keeps the getter and drops the setter: there is nothing to
    /// assign to, and a model field here would be a second source of truth the
    /// stored row could contradict. [`crate::settings::prepared`] writes these
    /// three constants whatever a legacy row kept, which is what the pin's
    /// `StoreRegionSettings` does with the same three properties
    /// (`PGSQLSimulationData.cs` 1673-1678).
    pub fn sun_vector(&self) -> [f64; 3] {
        [0.0; 3]
    }

    /// `RegionSettings.FixedSun` (`RegionSettings.cs` 397-401): the constant
    /// `false` over an empty setter, for the reason
    /// [`Self::sun_vector`] gives. The estate flag word's sun bit is vacuous
    /// for the same reason — the condition at `EstateManagementModule.cs`
    /// 165-166 reads this always-false getter (Q714's `request` rows record
    /// it).
    pub fn fixed_sun(&self) -> bool {
        false
    }

    /// `RegionSettings.SunPosition` (`RegionSettings.cs` 403-407): the
    /// constant `0` over an empty setter, for the reason [`Self::sun_vector`]
    /// gives.
    pub fn sun_position(&self) -> f64 {
        0.0
    }

    /// The twelve fields the viewer write paths carry, onto the stored row:
    /// the pin's `RegionSettings.Save()` (`EstateManagementModule.cs` 565,
    /// 628 and 795) persists the whole in-memory object, so the row takes the
    /// model's values — including the keys an earlier throwing write assigned
    /// before its exception escaped and this write never named — and not the
    /// job's own. The model starts from the row at startup
    /// ([`Self::from_stored`]), so a field no write touched carries the row's
    /// value back unchanged. The other row columns are not this module's and
    /// the write paths never move them.
    pub fn apply_row(&self, row: &mut RegionSettings) {
        row.block_terraform = self.block_terraform;
        row.block_fly = self.block_fly;
        row.allow_damage = self.allow_damage;
        row.allow_land_resell = self.allow_land_resell;
        row.restrict_pushing = self.restrict_pushing;
        row.allow_land_join_divide = self.allow_land_join_divide;
        row.block_show_in_search = self.block_show_in_search;
        row.agent_limit = self.agent_limit;
        row.object_bonus = self.object_bonus;
        row.maturity = self.maturity;
        row.covenant = self.covenant;
        row.covenant_datetime = self.covenant_changed;
    }
}

/// `EstateSettings` fields the flags word, the `RegionInfo` packet and the
/// estate floater's `getinfo` reply read, each with the C# field initializer
/// it starts from (`EstateSettings.cs` 45-278). A region with no estate row
/// keeps these, as `Scene.RegionInfo` keeps a fresh `EstateSettings`
/// (`RegionInfo.cs` 213-219).
#[derive(Clone, Debug, PartialEq)]
pub struct EstateInfo {
    /// `EstateID` (45), default 0.
    pub estate_id: u32,
    /// `EstateName` (52-56), default "My Estate" — the fresh settings' name,
    /// which `llGetEnv`'s `estate_name` answers (LSLSystemAPI.cs 16926,
    /// Q460) and the floater's `estateupdateinfo` parameter 0 (`LLClientView.cs` 6710). A stored row replaces it with the row's name.
    pub estate_name: String,
    /// `EstateOwner` (228-232), default the nil UUID. The floater's
    /// `estateupdateinfo` parameter 1 (6711) and the `EstateCovenantReply`
    /// (204)'s `EstateOwnerID` (6686, Q724). A stored row replaces it with the
    /// row's owner.
    pub owner: Uuid,
    /// `AbuseEmail` (220-225), default the empty string. The floater's
    /// `estateupdateinfo` parameter 9 (6720).
    pub abuse_email: String,
    /// `EstateManagers` (251-256), the `estate_managers` rows in the order the
    /// store returned. The floater's first `setaccess` list, code 8
    /// (`EstateManagementModule.cs` 520-523).
    pub managers: Vec<Uuid>,
    /// `EstateAccess` (267-271), the allowed agents. The floater's second
    /// `setaccess` list, code 1 (525-528).
    pub allowed: Vec<Uuid>,
    /// `EstateGroups` (274-278), the allowed groups. The floater's third
    /// `setaccess` list, code 2 (530-533).
    pub groups: Vec<Uuid>,
    /// `EstateBans` (259-263), the `estateban` rows in the order the store
    /// returned. `LLClientView.SendBannedUserList` (6621-6633) drops a null
    /// row and a zero `BannedUserID` and sends the rest as code 4; a Rust row
    /// is never null, so the zero test is the whole of what is left and
    /// [`crate::estate_floater`] applies it.
    pub bans: Vec<EstateBan>,
    /// `AllowedExperiences` (`EstateSettings.cs` 281-287), the estate's
    /// allowed Experience ids in the order the store returned. The
    /// `estateexperiencedelta` worker's allow arms write it (Q720) and
    /// `SendEstateExperienceLists` (`EstateManagementModule.cs` 1305-1309)
    /// sends it as the third of the three lists the `setexperience` reply
    /// carries. The cap is `Constants.EstateAccessLimits.AllowedExperiences`
    /// 8 (`Constants.cs` 105), the same constant the block list reuses.
    pub allowed_experiences: Vec<Uuid>,
    /// `KeyExperiences` (289-295), the estate's trusted ("key") Experience
    /// ids. Capped by `Constants.EstateAccessLimits.KeyExperiences` 8
    /// (`Constants.cs` 106), its own constant.
    pub key_experiences: Vec<Uuid>,
    /// `BlockedExperiences` (297-305), the estate's blocked Experience ids.
    /// The pin's comment there calls it "A third list next to
    /// AllowedExperiences + KeyExperiences, same shape/persistence", and its
    /// cap reuses `AllowedExperiences` 8 with no constant of its own
    /// (`EstateSettings.cs` 526-529).
    pub blocked_experiences: Vec<Uuid>,
    /// `ParentEstateID` (80), default 1.
    pub parent_estate_id: u32,
    /// `PricePerMeter` (94), default 1.
    pub price_per_meter: i32,
    /// `RedirectGridX` (101), default 0.
    pub redirect_grid_x: i32,
    /// `RedirectGridY` (108), default 0.
    pub redirect_grid_y: i32,
    /// `BillableFactor` (87), default 0.0.
    pub billable_factor: f32,
    /// `AllowVoice` (141), default true.
    pub allow_voice: bool,
    /// `AllowLandmark` (59), default true.
    pub allow_landmark: bool,
    /// `AllowSetHome` (73), default true.
    pub allow_set_home: bool,
    /// `BlockDwell` (185), default false.
    pub block_dwell: bool,
    /// `ResetHomeOnTeleport` (199), default false.
    pub reset_home_on_teleport: bool,
    /// `AllowEnviromentOverride` (242), default false. The column's spelling.
    pub allow_environment_override: bool,
    /// `AllowParcelChanges` (66), default true.
    /// [`RegionInfoModel::estate_flags`] reads it;
    /// [`RegionInfoModel::region_flags`] sets the same bit from
    /// `RegionSettings.AllowLandJoinDivide` instead, because the two methods
    /// read different objects (Q715).
    pub allow_parcel_changes: bool,
    /// `AllowDirectTeleport` (148), default true.
    pub allow_direct_teleport: bool,
    /// `DenyAnonymous` (155), default false.
    pub deny_anonymous: bool,
    /// `DenyIdentified` (163), default false.
    pub deny_identified: bool,
    /// `DenyTransacted` (171), default false.
    pub deny_transacted: bool,
    /// `AbuseEmailToEstateOwner` (178), default false.
    pub abuse_email_to_estate_owner: bool,
    /// `TaxFree` (206), default false.
    /// [`RegionInfoModel::estate_flags`] sets
    /// `AllowParcelAccessOverride` from its negation, as the pin's comment at
    /// 2372 says ("this is now wrong means !ALLOW_ACCESS_OVERRIDE").
    pub tax_free: bool,
    /// `PublicAccess` (213), default true. Sets two bits (2375-2376).
    pub public_access: bool,
    /// `DenyMinors` (235), default false. Sets `DenyAgeUnverified` (2398-2399).
    pub deny_minors: bool,
    /// `DoDenyAnonymous` (EstateSettings.cs 308), the factor the
    /// `DenyAnonymous` getter (156-159) folds into the stored bit: the
    /// property answers `DoDenyAnonymous && m_DenyAnonymous`, and
    /// `GetEstateFlags` (2385-2386) reads the property. The field starts at
    /// its `true` initialiser and `EstateManagementModule.RegionLoaded`
    /// (122-123) replaces it with the negation of the `[EstateManagement]`
    /// `IgnoreEstatePaymentAccessControl` key at region load, so a stock
    /// region — the shipped ini carries the key commented out (636-645) —
    /// stores the bit and does not answer it. [`RegionInfoModel::estate_flags`]
    /// applies the factor, and the region's `region_info_model_for` installs
    /// the negation of `config.estate_ignore_anonymous`.
    pub do_deny_anonymous: bool,
    /// `DoDenyMinors` (EstateSettings.cs 307), the same factor for
    /// `DenyMinors` (236-239), from `IgnoreEstateMinorAccessControl`.
    pub do_deny_minors: bool,
    /// `EstateSkipScripts` (192), default false.
    pub estate_skip_scripts: bool,
}

impl Default for EstateInfo {
    fn default() -> Self {
        Self {
            estate_id: 0,
            // `m_EstateName = "My Estate"` (EstateSettings.cs 52).
            estate_name: "My Estate".to_owned(),
            // `m_EstateOwner = UUID.Zero` (228).
            owner: Uuid::nil(),
            // `m_AbuseEmail = String.Empty` (220).
            abuse_email: String::new(),
            managers: Vec::new(),
            allowed: Vec::new(),
            groups: Vec::new(),
            bans: Vec::new(),
            // The three Experience lists start empty (`EstateSettings.cs`
            // 281, 289 and 299), the store's rows being the only source.
            allowed_experiences: Vec::new(),
            key_experiences: Vec::new(),
            blocked_experiences: Vec::new(),
            parent_estate_id: 1,
            price_per_meter: 1,
            redirect_grid_x: 0,
            redirect_grid_y: 0,
            billable_factor: 0.0,
            allow_voice: true,
            allow_landmark: true,
            allow_set_home: true,
            block_dwell: false,
            reset_home_on_teleport: false,
            allow_environment_override: false,
            // `m_AllowParcelChanges = true` (EstateSettings.cs 66).
            allow_parcel_changes: true,
            // `m_AllowDirectTeleport = true` (148).
            allow_direct_teleport: true,
            deny_anonymous: false,
            deny_identified: false,
            deny_transacted: false,
            abuse_email_to_estate_owner: false,
            tax_free: false,
            // `m_PublicAccess = true` (213).
            public_access: true,
            deny_minors: false,
            // `DoDenyMinors = true` / `DoDenyAnonymous = true` (307-308),
            // the state the fixture's `estateflags` rows measure in until
            // `RegionLoaded` folds the config's ignores over them.
            do_deny_anonymous: true,
            do_deny_minors: true,
            estate_skip_scripts: false,
        }
    }
}

impl EstateInfo {
    /// The stored estate row's values. Public for the estate handler's
    /// `update_estate` (Q663): `Scene.ReloadEstateData`
    /// (`Scene.cs` 6319-6332 at Pin10 `7dbaf74dd6`) replaces
    /// `RegionInfo.EstateSettings` with the row the store answers, and the
    /// region's transport builds that half from the row it read.
    pub fn from_stored(estate: &StoredEstate) -> Self {
        Self {
            estate_id: estate.estate_id,
            estate_name: estate.name.clone(),
            owner: estate.owner,
            abuse_email: estate.abuse_email.clone(),
            managers: estate.managers.clone(),
            allowed: estate.users.clone(),
            groups: estate.groups.clone(),
            bans: estate.bans.clone(),
            allowed_experiences: estate.allowed_experiences.clone(),
            key_experiences: estate.key_experiences.clone(),
            blocked_experiences: estate.blocked_experiences.clone(),
            parent_estate_id: estate.parent_estate_id,
            price_per_meter: estate.price_per_meter,
            redirect_grid_x: estate.redirect_grid_x,
            redirect_grid_y: estate.redirect_grid_y,
            billable_factor: estate.billable_factor,
            allow_voice: estate.allow_voice,
            allow_landmark: estate.allow_landmark,
            allow_set_home: estate.allow_set_home,
            block_dwell: estate.block_dwell,
            reset_home_on_teleport: estate.reset_home_on_teleport,
            allow_environment_override: estate.allow_environment_override,
            allow_parcel_changes: estate.allow_parcel_changes,
            allow_direct_teleport: estate.allow_direct_teleport,
            deny_anonymous: estate.deny_anonymous,
            deny_identified: estate.deny_identified,
            deny_transacted: estate.deny_transacted,
            abuse_email_to_estate_owner: estate.abuse_email_to_estate_owner,
            tax_free: estate.tax_free,
            public_access: estate.public_access,
            deny_minors: estate.deny_minors,
            // The stored row carries no `DoDeny*`: the pin's object keeps its
            // `true` initialisers (EstateSettings.cs 307-308) until
            // `RegionLoaded` folds the config's ignores in, which is the
            // region's install step (`region_info_model_for`), not the row's.
            do_deny_anonymous: true,
            do_deny_minors: true,
            estate_skip_scripts: estate.estate_skip_scripts,
        }
    }
}

/// The region's live estate and region-settings state: `Scene.RegionInfo`
/// with its two settings objects, which the `RegionInfo` packet reads.
///
/// The frame holds one, installed before logins and replaced when a write
/// lands. [`Self::packet`] is what `SendRegionInfoToEstateMenu` writes for one
/// client; the client's own agent and session id are the only per-client
/// values.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionInfoModel {
    /// `Scene.RegionInfo.RegionName` (`RegionInfo.cs` 351), the config
    /// section's name.
    pub sim_name: String,
    /// `Scene.RegionInfo.RegionType` (`RegionInfo.cs` 300-303, 634), the
    /// region section's `RegionType`, empty when absent. The packet sends it
    /// as `RegionInfo2.ProductName`.
    pub region_type: String,
    /// `Scene.RegionInfo.AgentCapacity` (`RegionInfo.cs` 293, 698): the
    /// region section's `MaxAgents`, default 100. The packet sends it as
    /// `RegionInfo2.HardMaxAgents`.
    pub agent_capacity: i32,
    /// `Scene.RegionInfo.ObjectCapacity` (`RegionInfo.cs` 278-281, 677): the
    /// region section's `MaxPrims`, default 15,000. The packet sends it as
    /// `RegionInfo2.HardMaxObjects`.
    pub object_capacity: i32,
    /// `Scene.RegionInfo.RegionSettings`.
    pub settings: RegionInfoSettings,
    /// `Scene.RegionInfo.EstateSettings`.
    pub estate: EstateInfo,
}

impl Default for RegionInfoModel {
    /// A region whose store gave nothing: the C# fresh `RegionSettings`, a
    /// fresh `EstateSettings`, and the two config defaults.
    fn default() -> Self {
        Self {
            sim_name: String::new(),
            region_type: String::new(),
            agent_capacity: 100,
            object_capacity: 15_000,
            settings: RegionInfoSettings::default(),
            estate: EstateInfo::default(),
        }
    }
}

impl RegionInfoModel {
    /// Build the model from what startup loaded: the region's own config
    /// values, the stored settings row when there is one, and the stored
    /// estate row when there is one.
    pub fn new(
        sim_name: &str,
        region_type: &str,
        agent_capacity: i32,
        object_capacity: i32,
        settings: Option<&RegionSettings>,
        estate: Option<&StoredEstate>,
    ) -> Self {
        Self {
            sim_name: sim_name.to_owned(),
            region_type: region_type.to_owned(),
            agent_capacity,
            object_capacity,
            settings: settings
                .map(RegionInfoSettings::from_stored)
                .unwrap_or_default(),
            estate: estate.map(EstateInfo::from_stored).unwrap_or_default(),
        }
    }

    /// `EstateManagementModule.GetRegionFlags` (134-191).
    ///
    /// Nineteen conditions in the source's order, the commented-out
    /// `FixedSun` at 165-166 excluded. `BlockLandResell` is set
    /// when `AllowLandResell` is false (144-145), the only inverted test.
    /// `FixedSun` is commented out at 165-166 and is not set here, so
    /// `RegionSettings.FixedSun` stays out of this module. Bits 10 and 11
    /// come from the `Casino` and `GodBlockSearch` casts at 160-163.
    pub fn region_flags(&self) -> u32 {
        let settings = &self.settings;
        let estate = &self.estate;
        let mut flags = 0_u32;
        if settings.allow_damage {
            flags |= bit::ALLOW_DAMAGE;
        }
        if settings.block_terraform {
            flags |= bit::BLOCK_TERRAFORM;
        }
        if !settings.allow_land_resell {
            flags |= bit::BLOCK_LAND_RESELL;
        }
        if settings.disable_collisions {
            flags |= bit::SKIP_COLLISIONS;
        }
        if settings.disable_scripts {
            flags |= bit::SKIP_SCRIPTS;
        }
        if settings.disable_physics {
            flags |= bit::SKIP_PHYSICS;
        }
        if settings.block_fly {
            flags |= bit::NO_FLY;
        }
        if settings.restrict_pushing {
            flags |= bit::RESTRICT_PUSH_OBJECT;
        }
        if settings.allow_land_join_divide {
            flags |= bit::ALLOW_PARCEL_CHANGES;
        }
        if settings.block_show_in_search {
            flags |= bit::BLOCK_PARCEL_SEARCH;
        }
        if settings.god_block_search {
            flags |= bit::GOD_BLOCK_SEARCH;
        }
        if settings.casino {
            flags |= bit::CASINO;
        }
        if settings.sandbox {
            flags |= bit::SANDBOX;
        }
        if estate.allow_voice {
            flags |= bit::ALLOW_VOICE;
        }
        if estate.allow_landmark {
            flags |= bit::ALLOW_LANDMARK;
        }
        if estate.allow_set_home {
            flags |= bit::ALLOW_SET_HOME;
        }
        if estate.block_dwell {
            flags |= bit::BLOCK_DWELL;
        }
        if estate.reset_home_on_teleport {
            flags |= bit::RESET_HOME_ON_TELEPORT;
        }
        if estate.allow_environment_override {
            flags |= bit::ALLOW_ENVIRONMENT_OVERRIDE;
        }
        flags
    }

    /// `EstateManagementModule.GetEstateFlags` (2360-2405 at Pin10
    /// `7dbaf74dd6`): the word the estate floater's `estateupdateinfo` carries
    /// as parameter 3 (`EstateManagementModule.cs` 510 through
    /// `LLClientView.cs` 6713).
    ///
    /// It is **not** [`Self::region_flags`], which is the same module's
    /// `GetRegionFlags` (134-191) and the word the `RegionInfo` packet sends.
    /// The two read different objects and set different bits: this one reads
    /// `EstateSettings` alone, takes `AllowParcelChanges` from the estate and
    /// not from `RegionSettings.AllowLandJoinDivide`, sets `AllowParcelAccessOverride`
    /// from `!TaxFree` and both halves of `PublicAccess`, and sets none of the
    /// thirteen `RegionSettings` bits. The fixture's `estateflags` rows measure
    /// every bit of it, and a port that reused [`Self::region_flags`] here
    /// would send that other word: the two differ on a fresh estate, 336756774
    /// against 335544326, which
    /// `the_estate_word_is_the_measured_one_and_not_the_region_word` pins.
    pub fn estate_flags(&self) -> u32 {
        let estate = &self.estate;
        let mut flags = 0_u32;
        if estate.allow_landmark {
            flags |= bit::ALLOW_LANDMARK;
        }
        if estate.allow_set_home {
            flags |= bit::ALLOW_SET_HOME;
        }
        if estate.reset_home_on_teleport {
            flags |= bit::RESET_HOME_ON_TELEPORT;
        }
        // 2372: `!TaxFree`, under the pin's comment "this is now wrong means
        // !ALLOW_ACCESS_OVERRIDE".
        if !estate.tax_free {
            flags |= bit::ALLOW_PARCEL_ACCESS_OVERRIDE;
        }
        // 2375-2376: one condition, two bits.
        if estate.public_access {
            flags |= bit::PUBLIC_ALLOWED | bit::EXTERNALLY_VISIBLE;
        }
        if estate.block_dwell {
            flags |= bit::BLOCK_DWELL;
        }
        if estate.allow_direct_teleport {
            flags |= bit::ALLOW_DIRECT_TELEPORT;
        }
        if estate.estate_skip_scripts {
            flags |= bit::ESTATE_SKIP_SCRIPTS;
        }
        // 2385-2386: the `DenyAnonymous` property, not the field — the
        // getter (156-159) folds `DoDenyAnonymous` (308, replaced by
        // `RegionLoaded` 122-123) into the stored bit.
        if estate.deny_anonymous && estate.do_deny_anonymous {
            flags |= bit::DENY_ANONYMOUS;
        }
        if estate.deny_identified {
            flags |= bit::DENY_IDENTIFIED;
        }
        if estate.deny_transacted {
            flags |= bit::DENY_TRANSACTED;
        }
        // 2391: the estate's own bit, not `RegionSettings.AllowLandJoinDivide`.
        if estate.allow_parcel_changes {
            flags |= bit::ALLOW_PARCEL_CHANGES;
        }
        if estate.abuse_email_to_estate_owner {
            flags |= bit::ABUSE_EMAIL_TO_ESTATE_OWNER;
        }
        if estate.allow_voice {
            flags |= bit::ALLOW_VOICE;
        }
        // 2398-2399: `DenyMinors` sets `DenyAgeUnverified`, under the
        // property (236-239) that folds `DoDenyMinors` (307) in.
        if estate.deny_minors && estate.do_deny_minors {
            flags |= bit::DENY_AGE_UNVERIFIED;
        }
        if estate.allow_environment_override {
            flags |= bit::ALLOW_ENVIRONMENT_OVERRIDE;
        }
        flags
    }

    /// `Scene.RegionInfo.AccessLevel` (`RegionInfo.cs` 295-298), which is
    /// `Util.ConvertMaturityToAccessLevel((uint)RegionSettings.Maturity)`
    /// (`Util.cs` 2669-2687): 0 is 13, 1 is 21, 2 is 42 and every other value
    /// is 0. A negative maturity casts to a huge `uint` in C# and so lands on
    /// the same 0. The single port lives in [`crate::parcels::info`], which
    /// the `ParcelInfoReply` chain reads as well (Q701b).
    pub fn sim_access(&self) -> u8 {
        crate::parcels::info::maturity_to_access(self.settings.maturity)
    }

    /// `LLClientView.SendRegionInfoToEstateMenu` (6635-6677) fed by
    /// `HandleRegionInfoRequest` (1894-1920), for one client.
    ///
    /// `RegionInfo3` is the empty variable block C# assigns at 6674 with
    /// `HasVariableBlocks = true`, and `SunHour` is the literal 0 that
    /// 1908 puts in the args. `UseEstateSun` is the literal `false` at
    /// 1911, **not** `RegionSettings.UseEstateSun`, which defaults to true:
    /// reading the settings field here would send the opposite of the pin.
    pub fn packet(&self, agent: Uuid, session: Uuid) -> msgs::RegionInfo {
        msgs::RegionInfo {
            agent_data: region_info::AgentData {
                agent_id: agent,
                session_id: session,
            },
            region_info: region_info::RegionInfo {
                sim_name: text_field(&self.sim_name),
                estate_id: self.estate.estate_id,
                parent_estate_id: self.estate.parent_estate_id,
                region_flags: self.region_flags(),
                sim_access: self.sim_access(),
                // `(byte)args.maxAgents` (6643) truncates: C#'s unchecked
                // int-to-byte cast keeps the low eight bits, so 300 sends 44.
                max_agents: self.settings.agent_limit as u8,
                billable_factor: self.estate.billable_factor,
                object_bonus_factor: self.settings.object_bonus as f32,
                water_height: self.settings.water_height as f32,
                terrain_raise_limit: self.settings.terrain_raise_limit as f32,
                terrain_lower_limit: self.settings.terrain_lower_limit as f32,
                price_per_meter: self.estate.price_per_meter,
                redirect_grid_x: self.estate.redirect_grid_x,
                redirect_grid_y: self.estate.redirect_grid_y,
                use_estate_sun: false,
                sun_hour: 0.0,
            },
            region_info2: region_info::RegionInfo2 {
                // `Utils.EmptyBytes` (6664).
                product_sku: Vec::new(),
                product_name: text_field(&self.region_type),
                max_agents32: self.settings.agent_limit as u32,
                // `(uint)args.AgentCapacity` (6660) and
                // `(uint)args.ObjectsCapacity` (6661): unchecked, so a
                // negative capacity sends its two's-complement word.
                hard_max_agents: self.agent_capacity as u32,
                hard_max_objects: self.object_capacity as u32,
            },
            region_info3: Vec::new(),
            // Zero writes every block, and the empty `RegionInfo3` as a zero
            // count, which is what `Array.Empty` at 6675 sends.
            omitted_trailing_blocks: 0,
        }
    }

    /// `LLClientView.SendEstateCovenantInformation` (6679-6689), the reply
    /// `HandleEstateCovenantRequest` (EstateManagementModule.cs 1922-1924)
    /// sends to any client that asks with the (203) `EstateCovenantRequest`
    /// (Q724). The four fields are the model's, in the packet's own order:
    /// the stored covenant id (6684), its change time through the pin's
    /// `(uint)` cast of the `int` field (6685, so a negative stamp sends its
    /// two's-complement word), the estate owner (6686) and the estate name
    /// through `Utils.StringToBytes` (6687), which [`text_field`] cuts to the
    /// one-byte length the template gives the field (TB298's rule, at this
    /// packet's call site).
    pub fn estate_covenant_reply(&self) -> msgs::EstateCovenantReply {
        msgs::EstateCovenantReply {
            data: estate_covenant_reply::Data {
                covenant_id: self.settings.covenant,
                covenant_timestamp: self.settings.covenant_changed as u32,
                estate_name: text_field(&self.estate.estate_name),
                estate_owner_id: self.estate.owner,
            },
        }
    }
}

/// One viewer write to the region's `RegionSettings` (Q616): the fields the
/// two write paths touch, each already at its final value, and `None` for a
/// field the write does not touch.
///
/// The cap path is `EstateManagementModule.SetRegionInfobyCap`
/// (`EstateManagementModule.cs` 571-631): one optional key per field, the
/// `agent_limit` clamp at 598-601 and the `sim_access` bucket at 610-617
/// applied before the value lands here. The (260) path is
/// `EstateSetRegionInfoHandler` (540-568), reached from the
/// `setregioninfo` case of `HandleEstateOwnerMessage`
/// (`LLClientView.cs` 11030-11039): every field it names is `Some`, the clamp
/// at 551-554 and the bucket at 558-563 applied, `blockLandResell` negated
/// twice (11034 and 546) so `allow_land_resell` is the parameter's own value,
/// and `block_show_in_search` untouched.
///
/// Both paths end in `Save()`, `TriggerRegionInfoChange()` and
/// `SendRegionInfoPacketToAll()` (565-568 and 629-631). The frame applies the
/// write to the installed model and the region's worker persists the stored
/// row and runs the fan-out; the trigger is the covenant-change check of
/// `EstateModule.OnRegionInfoChange` (`EstateModule.cs` 164-185), which a
/// write that never touches `Covenant` leaves inert.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionInfoWrite {
    /// `RegionSettings.BlockTerraform` (`RegionSettings.cs` 135), from the
    /// cap's `block_terraform` key or parameter 0.
    pub block_terraform: Option<bool>,
    /// `RegionSettings.BlockFly` (142), from `block_fly` or `noFly`.
    pub block_fly: Option<bool>,
    /// `RegionSettings.AllowDamage` (149), from `allow_damage` or
    /// parameter 2.
    pub allow_damage: Option<bool>,
    /// `RegionSettings.AllowLandResell` (163), from `allow_land_resell` or
    /// parameter 3. The (260) path negates the parameter twice
    /// (`LLClientView.cs` 11034 passes `!convertParamStringToBool(param[3])`
    /// as `blockLandResell`, and 546 stores `!blockLandResell`), so the value
    /// here is the parameter's own conversion. The cap path stores the key
    /// directly (592-593).
    pub allow_land_resell: Option<bool>,
    /// `RegionSettings.RestrictPushing` (156), from `restrict_pushobject` or
    /// parameter 7.
    pub restrict_pushing: Option<bool>,
    /// `RegionSettings.AllowLandJoinDivide` (170), from
    /// `allow_parcel_changes` or `allowParcelChanges` (parameter 8).
    pub allow_land_join_divide: Option<bool>,
    /// `RegionSettings.BlockShowInSearch` (177), from the cap's
    /// `block_parcel_search` key only (620-621). The (260) path has no
    /// parameter for it and leaves it `None`.
    pub block_show_in_search: Option<bool>,
    /// `RegionSettings.AgentLimit` (184), already clamped: kept only when
    /// above 1 and at most `Scene.RegionInfo.AgentCapacity`, otherwise the
    /// capacity itself (551-554 and 598-601).
    pub agent_limit: Option<i32>,
    /// `RegionSettings.ObjectBonus` (191). The cap path stores `AsReal`'s
    /// double unchanged (604-605); the (260) path narrows the decimal to
    /// `(float)` at `LLClientView.cs` 11036 before the store widens it back.
    pub object_bonus: Option<f64>,
    /// `RegionSettings.Maturity` (198), already bucketed: 13 and below is 0,
    /// 21 and below is 1, above that 2 (558-563 and 610-617).
    pub maturity: Option<i32>,
}

impl RegionInfoWrite {
    /// The write's fields onto the frame's live model settings. Every field
    /// here is one the model carries, so a `None` leaves the model as it is.
    pub fn apply(&self, settings: &mut RegionInfoSettings) {
        if let Some(value) = self.block_terraform {
            settings.block_terraform = value;
        }
        if let Some(value) = self.block_fly {
            settings.block_fly = value;
        }
        if let Some(value) = self.allow_damage {
            settings.allow_damage = value;
        }
        if let Some(value) = self.allow_land_resell {
            settings.allow_land_resell = value;
        }
        if let Some(value) = self.restrict_pushing {
            settings.restrict_pushing = value;
        }
        if let Some(value) = self.allow_land_join_divide {
            settings.allow_land_join_divide = value;
        }
        if let Some(value) = self.block_show_in_search {
            settings.block_show_in_search = value;
        }
        if let Some(value) = self.agent_limit {
            settings.agent_limit = value;
        }
        if let Some(value) = self.object_bonus {
            settings.object_bonus = value;
        }
        if let Some(value) = self.maturity {
            settings.maturity = value;
        }
    }
}

/// The three arguments `EstateManagementModule.SetRegionTerrainSettings`
/// (720-723) writes, as the caller has them and before the method's own
/// clamps (Q622).
///
/// The method's other six arguments are the sun settings, and 743-745 leave
/// their assignments commented out, so [`WaterWrite`] does not carry them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterWrite {
    /// The `WaterHeight` argument (721): the (260) `setregionterrain` packet's
    /// parameter 0 (`LLClientView.cs` 11106), or `ChangeWaterHeight`'s `height`
    /// (2313-2314).
    pub water_height: f32,
    /// The `TerrainRaiseLimit` argument (721): parameter 1 (11107), or the
    /// stored property cast `(float)` at 2316.
    pub terrain_raise_limit: f32,
    /// The `TerrainLowerLimit` argument (722): parameter 2 (11108), or the
    /// stored property cast `(float)` at 2317.
    pub terrain_lower_limit: f32,
}

/// What `SetRegionTerrainSettings` (720-756) left behind (Q622).
#[derive(Clone, Debug, PartialEq)]
pub enum WaterApplied {
    /// 728-729: a value was not finite, so the method returned before the
    /// first assignment. Nothing was stored, `SetWaterLevel` did not run and
    /// no packet went out, so the region's worker runs none of the three tail
    /// steps (753-755).
    Refused,
    /// The write ran. The frame has already applied it to the model and, when
    /// [`WaterDone::water_level`] is set, stored the level for the physics
    /// hand-off; the worker persists the model and fans the packet out.
    Done(WaterDone),
}

/// One water write that ran (Q622).
#[derive(Clone, Debug, PartialEq)]
pub struct WaterDone {
    /// The post-write model, which the region's worker persists. The pin's
    /// `Save()` (754) writes the whole in-memory object, so this is the model's
    /// three fields and not the job's own.
    pub settings: RegionInfoSettings,
    /// The method-clamped `WaterHeight` (730): the value 736 assigned and 748
    /// passes to `SetWaterLevel`.
    pub water_height: f32,
    /// `Scene.PhysicsScene.SetWaterLevel(WaterHeight)` ran (747-748): physics
    /// is on and the stored height changed.
    pub water_level: bool,
    /// The stored height before the write — `lastwaterlevel` (734), the value
    /// 747 compared.
    pub last_water_height: f64,
}

/// `EstateManagementModule.MaxWaterHeight` (`EstateManagementModule.cs` 67),
/// the viewer's region-terrain panel maximum in metres. It is **not**
/// `Constants.MaxWaterHeight` (`Constants.cs` 63), the 8000 m the
/// `WaterHeight` property clamps to; 730 applies this one before the property
/// ever sees the value.
const ESTATE_MAX_WATER_HEIGHT: f32 = 100.0;
/// `EstateManagementModule.MaxTerrainLimit` (68), the same panel's limit on
/// how far the ground may be raised or lowered from its baked height.
const ESTATE_MAX_TERRAIN_LIMIT: f32 = 100.0;

impl WaterWrite {
    /// 728-748, in the pin's order: the finite test, the three `Math.Clamp`s,
    /// the three assignments through the properties' own setter clamps, and
    /// the `SetWaterLevel` decision.
    ///
    /// `physics_enabled` is `Scene.PhysicsEnabled` (747), which the frame
    /// holds. The condition's other half, `Scene.PhysicsScene != null`, is
    /// always true here: the frame owns one physics worker for the life of the
    /// region and never nulls it, so a region that reached this line has a
    /// scene to push to.
    ///
    /// The method's clamps run in the argument's own `float` and the
    /// properties' in `double`, as the pin does: 730-732 are `Math.Clamp` on
    /// `float`s and 736, 739 and 740 assign through `Utils.Clamp<double>`
    /// (`RegionSettings.cs` 346, 353, 360).
    pub fn apply(self, settings: &mut RegionInfoSettings, physics_enabled: bool) -> WaterApplied {
        // 728-729: `!float.IsFinite(WaterHeight) || !float.IsFinite(...) || …`
        if !self.water_height.is_finite()
            || !self.terrain_raise_limit.is_finite()
            || !self.terrain_lower_limit.is_finite()
        {
            return WaterApplied::Refused;
        }
        // 730-732. `Math.Clamp` compares with the operators, so a −0.0 stays
        // −0.0 and a NaN would come back unchanged; 728 has refused the second.
        let water = math_clamp(self.water_height, 0.0, ESTATE_MAX_WATER_HEIGHT);
        let raise = math_clamp(self.terrain_raise_limit, 0.0, ESTATE_MAX_TERRAIN_LIMIT);
        let lower = math_clamp(self.terrain_lower_limit, -ESTATE_MAX_TERRAIN_LIMIT, 0.0);
        // 734: `lastwaterlevel`, the stored property read before the write.
        let last = settings.water_height;
        // 736, 739, 740: the assignments, each through its setter's clamp. The
        // lower limit's maximum is the literal `0` of `RegionSettings.cs` 360,
        // not a constant. `clamp_utils` is the `Utils.Clamp` those setters
        // call, so a −0.0 that survived 730-732 lands on the bound the
        // comparison rejects — the minimum for the water and raise limits, the
        // maximum for the lower one — and never on itself.
        settings.water_height = clamp_utils(f64::from(water), MIN_WATER, MAX_WATER);
        settings.terrain_raise_limit =
            clamp_utils(f64::from(raise), MIN_TERRAIN_RAISE, MAX_TERRAIN_RAISE);
        settings.terrain_lower_limit = clamp_utils(f64::from(lower), MIN_TERRAIN_LOWER, 0.0);
        WaterApplied::Done(WaterDone {
            settings: settings.clone(),
            water_height: water,
            // 747-748. The comparison is the pin's: a stored `double` against
            // the method's `float` widened, and `!=` on doubles calls −0.0 and
            // +0.0 equal, so a seed of +0.0 written as −0.0 changes nothing.
            water_level: physics_enabled && last != f64::from(water),
            last_water_height: last,
        })
    }
}

/// `Math.Clamp` at 730-732: below the minimum the minimum, above the maximum
/// the maximum, otherwise the value. Written with the operators, which is what
/// the measurement asks for — the fixture's `negative_zero_water` row records
/// `setwater=[-0]`, so the sign survives 730 and only [`clamp_utils`] at 736,
/// 739 and 740 removes it. A NaN would come back unchanged; 728 has refused
/// every NaN before this line runs.
fn math_clamp(value: f32, min: f32, max: f32) -> f32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// The scene state one `setregiondebug` request leaves behind (Q741): the
/// three stored disable flags of `HandleEstateDebugRegionRequest`
/// (`EstateManagementModule.cs` 1637-1639) and `Scene.ScriptsEnabled` after
/// 1644 ran. This is what [`crate::TerrainFrame::write_region_debug`] answers
/// with, and it is the value alone — Ferroan holds no script suspension, so
/// nothing pauses or resumes when `scripts_enabled` moves.
///
/// The physics worker is not in here: `ISceneCommandsModule.SetSceneDebugOptions`
/// (1646-1656) runs after this and reaches it through
/// [`crate::TerrainFrame::estate_debug`], which changes the worker only when
/// the commands module is present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegionDebugState {
    /// `RegionSettings.DisableScripts` (205) after the assignment.
    pub disable_scripts: bool,
    /// `RegionSettings.DisableCollisions` (212) after the assignment.
    pub disable_collisions: bool,
    /// `RegionSettings.DisablePhysics` (219) after the assignment.
    pub disable_physics: bool,
    /// `Scene.ScriptsEnabled` after `!disableScripts` (1644).
    pub scripts_enabled: bool,
}

/// `Utils.StringToBytes` with the template's one-byte length: the UTF-8 text
/// cut on a character boundary at 254 bytes, a U+0000 ending the text before
/// it is encoded, one NUL appended, and nothing written for an empty field.
///
/// `RegionInfo2.ProductName` reaches this through `Util.StringToBytes256`
/// (`Util.cs` 2880-2883), which is exactly `Utils.StringToBytes(str, 255)`
/// (`UtilsConversions.cs` 1990-2001), so the cut is the pin's.
/// `RegionInfo.SimName` reaches it through the one-argument overload
/// (`UtilsConversions.cs` 1976-2001), which has **no** length limit and would
/// write a count past the one byte the template gives the field. Ferroan cuts
/// at the same 255 here and reports the cut through `region.info-text`, so a
/// long region name leaves a readout instead of a packet whose length byte
/// cannot hold it.
/// `EstateCovenantReply.EstateName` (Q724) reaches it through the same
/// one-argument overload at `LLClientView.cs` 6687, for the same reason: the
/// field's one length byte cannot hold the uncapped text, and the estate name
/// is the third call site of TB298's shape (TB354 recorded the second).
///
/// This module is stricter than the pin in **two** places, and TB298 records
/// both. The second is the U+0000 stop below. The one-argument overload counts
/// the whole UTF-8 text and allocates `nbytes + 1`, but the copy that fills it
/// breaks at the first NUL and leaves the rest of the allocation at its own
/// zeroes, so the two agree on `"ab\0"` at three bytes and differ on `"ab\0cd"`,
/// where the pin answers `61 62 00 00 00 00` and Ferroan three
/// (`fixtures/region-write/cases/stringtobytes.txt`, `stringtobytes trailing-nul` and
/// `embedded-nul`). Ferroan stops both of its fields at the first U+0000 and
/// reports that under the same limit id, because a region name carrying a NUL
/// is an operator's typo rather than text a viewer depends on, and what the pin
/// emits after one is zero padding no viewer reads. A field with no U+0000 and
/// no more than 254 bytes of UTF-8 is the only case that encodes exactly as the
/// pin does.
fn text_field(text: &str) -> Vec<u8> {
    string_to_bytes(text, REGION_INFO_TEXT, "region-info")
}

/// One `Utils.StringToBytes` field of a packet field whose template length is
/// a single byte: the empty text is empty, and otherwise the UTF-8 bytes
/// stopped at the first U+0000 and at [`TEXT_MAX_WITH_NUL`] − 1 bytes, with
/// one NUL appended. A cut or a stop reports `id` on `route`.
///
/// [`RegionInfoModel::packet`] cuts its two text fields through this with
/// `REGION_INFO_TEXT`; [`crate::estate_floater`] cuts the estate name and the
/// abuse email the same way, under its own id, because both packets give the
/// field a one-byte length (`message_template.msg` 2983, 3002-3003 and the
/// (260) `ParamList`'s `Variable 1`).
pub(crate) fn string_to_bytes(text: &str, id: &'static str, route: &'static str) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    let room = TEXT_MAX_WITH_NUL - 1;
    let mut out = Vec::new();
    let mut cut = false;
    let mut stopped_at_nul = false;
    for ch in text.chars() {
        if ch == '\0' {
            stopped_at_nul = true;
            break;
        }
        let mut buf = [0_u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        if out.len() + encoded.len() > room {
            cut = true;
            break;
        }
        out.extend_from_slice(encoded.as_bytes());
    }
    if cut || stopped_at_nul {
        hit(&Hit {
            id,
            kind: Kind::Hard,
            configured: TEXT_MAX_WITH_NUL as u64,
            observed: u64::try_from(text.len()).unwrap_or(u64::MAX),
            action: Action::Truncate,
            route,
            agent_id: None,
        });
    }
    if out.is_empty() {
        return Vec::new();
    }
    out.push(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model with every flag-bearing field off and every estate default, so
    /// a test that sets one field knows what moved.
    fn plain() -> RegionInfoModel {
        RegionInfoModel {
            sim_name: "Ferroan Test".to_owned(),
            region_type: "Basic".to_owned(),
            ..Default::default()
        }
    }

    /// One row of a per-bit table: the field's name, the change that turns it
    /// on, and the bit that must appear.
    type SettingCase = (&'static str, fn(&mut RegionInfoSettings), u32);
    /// The same table for the estate fields.
    type EstateCase = (&'static str, fn(&mut EstateInfo), u32);
    /// The same table again, for the bools a stored row carries.
    type StoredCase = (&'static str, fn(&mut StoredEstate), u32);

    /// Every bit constant in [`bit`] against the literal read off
    /// `OpenMetaverse.RegionFlags` (`OpenMetaverse/Simulator.cs` 41–111 at
    /// libopenmetaverse `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, the
    /// revision `fixtures/oracle/manifest.json` names).
    ///
    /// This exists because the per-bit tables below take their expected value
    /// from these same constants: on their own they would pass with a
    /// mis-shifted or swapped one, because the implementation and the
    /// expectation would move together. Pinning the constants here makes every
    /// table traceable to a literal, and the four handshake-only bits are
    /// pinned beside them because [`the_word_never_sets_sun_fixed`] asserts
    /// they stay clear.
    #[test]
    fn the_bit_constants_are_the_enums_own() {
        // The nineteen `GetRegionFlags` sets.
        assert_eq!(bit::ALLOW_DAMAGE, 1 << 0);
        assert_eq!(bit::ALLOW_LANDMARK, 1 << 1);
        assert_eq!(bit::ALLOW_SET_HOME, 1 << 2);
        assert_eq!(bit::RESET_HOME_ON_TELEPORT, 1 << 3);
        assert_eq!(bit::BLOCK_TERRAFORM, 1 << 6);
        assert_eq!(bit::BLOCK_LAND_RESELL, 1 << 7);
        assert_eq!(bit::SANDBOX, 1 << 8);
        assert_eq!(bit::ALLOW_ENVIRONMENT_OVERRIDE, 1 << 9);
        // `Casino` and `GodBlockSearch` reuse the enum's SkipAgentAction and
        // SkipUpdateInterestList by casting the literal (162–163, 160–161).
        assert_eq!(bit::CASINO, 1 << 10);
        assert_eq!(bit::GOD_BLOCK_SEARCH, 1 << 11);
        assert_eq!(bit::SKIP_COLLISIONS, 1 << 12);
        assert_eq!(bit::SKIP_SCRIPTS, 1 << 13);
        assert_eq!(bit::SKIP_PHYSICS, 1 << 14);
        assert_eq!(bit::BLOCK_DWELL, 1 << 18);
        assert_eq!(bit::NO_FLY, 1 << 19);
        assert_eq!(bit::RESTRICT_PUSH_OBJECT, 1 << 22);
        assert_eq!(bit::ALLOW_PARCEL_CHANGES, 1 << 26);
        assert_eq!(bit::ALLOW_VOICE, 1 << 28);
        assert_eq!(bit::BLOCK_PARCEL_SEARCH, 1 << 29);
        // The four the estate module does not set, which
        // `the_word_never_sets_sun_fixed` asserts stay clear, and the deny bit
        // `parcels/properties.rs` clears. `SUN_FIXED` is commented out of both
        // estate methods (165–166 and 2370–2371) and stays a literal; the rest
        // gained a constant in Q715, when `estate_flags` needed each one
        // measured by the fixture's `estateflags` rows.
        const SUN_FIXED: u32 = 1 << 4;
        let word = plain_with_every_condition_on().region_flags();
        assert_eq!(word & SUN_FIXED, 0);
        assert_eq!(word & bit::ALLOW_PARCEL_ACCESS_OVERRIDE, 0);
        assert_eq!(word & bit::EXTERNALLY_VISIBLE, 0);
        assert_eq!(word & bit::ALLOW_DIRECT_TELEPORT, 0);
        assert_eq!(word & bit::DENY_AGE_UNVERIFIED, 0);
        // And the five the estate module leaves alone that a lookalike port
        // might reach for.
        assert_eq!(word & (1 << 16), 0, "MainlandVisible");
        assert_eq!(word & bit::PUBLIC_ALLOWED, 0, "PublicAllowed");
        assert_eq!(word & bit::ESTATE_SKIP_SCRIPTS, 0, "EstateSkipScripts");
        assert_eq!(word & bit::DENY_ANONYMOUS, 0, "DenyAnonymous");
        assert_eq!(
            word & bit::ABUSE_EMAIL_TO_ESTATE_OWNER,
            0,
            "AbuseEmailToEstateOwner"
        );
    }

    /// A model with every one of the nineteen conditions on.
    fn plain_with_every_condition_on() -> RegionInfoModel {
        let mut model = plain();
        model.settings = RegionInfoSettings {
            allow_damage: true,
            block_terraform: true,
            allow_land_resell: true,
            disable_collisions: true,
            disable_scripts: true,
            disable_physics: true,
            block_fly: true,
            restrict_pushing: true,
            allow_land_join_divide: true,
            block_show_in_search: true,
            god_block_search: true,
            casino: true,
            sandbox: true,
            ..Default::default()
        };
        model.estate = EstateInfo {
            allow_voice: true,
            allow_landmark: true,
            allow_set_home: true,
            block_dwell: true,
            reset_home_on_teleport: true,
            allow_environment_override: true,
            ..Default::default()
        };
        model
    }

    /// Every bit `GetRegionFlags` can set, one at a time, from the field that
    /// sets it. A test that only checked the combined word would pass with
    /// two conditions swapped or one dropped, because the OR hides both. Each
    /// case turns the four default-on fields off first and then compares the
    /// whole word, so a case that also set a stray bit fails as well.
    #[test]
    fn each_region_setting_bit_comes_from_its_own_field() {
        let cases: Vec<SettingCase> = vec![
            ("allow_damage", |s| s.allow_damage = true, bit::ALLOW_DAMAGE),
            (
                "block_terraform",
                |s| s.block_terraform = true,
                bit::BLOCK_TERRAFORM,
            ),
            // The one inverted test: false sets the bit.
            (
                "allow_land_resell=false",
                |s| s.allow_land_resell = false,
                bit::BLOCK_LAND_RESELL,
            ),
            (
                "disable_collisions",
                |s| s.disable_collisions = true,
                bit::SKIP_COLLISIONS,
            ),
            (
                "disable_scripts",
                |s| s.disable_scripts = true,
                bit::SKIP_SCRIPTS,
            ),
            (
                "disable_physics",
                |s| s.disable_physics = true,
                bit::SKIP_PHYSICS,
            ),
            ("block_fly", |s| s.block_fly = true, bit::NO_FLY),
            (
                "restrict_pushing",
                |s| s.restrict_pushing = true,
                bit::RESTRICT_PUSH_OBJECT,
            ),
            // The pin reads this one positively (156-157: `if
            // (AllowLandJoinDivide) flags |= RegionFlags.AllowParcelChanges`),
            // so the field sets its own bit. The loop turns it off before each
            // case, which is why this one turns it back on. It used to be an
            // `allow_land_join_divide=false` case with an expected `0`, and the
            // comparison below then read `word & 0 == 0`, which is true for
            // every word: the case could not fail, and dropping the condition
            // from `region_flags` would not have turned it red. Its default
            // direction belongs to `the_default_word_carries_the_four_default_on_bits`.
            (
                "allow_land_join_divide=true",
                |s| s.allow_land_join_divide = true,
                bit::ALLOW_PARCEL_CHANGES,
            ),
            (
                "block_show_in_search",
                |s| s.block_show_in_search = true,
                bit::BLOCK_PARCEL_SEARCH,
            ),
            // Bits 11 and 10, which the enum calls SkipUpdateInterestList
            // and SkipAgentAction.
            (
                "god_block_search",
                |s| s.god_block_search = true,
                bit::GOD_BLOCK_SEARCH,
            ),
            ("casino", |s| s.casino = true, bit::CASINO),
            ("sandbox", |s| s.sandbox = true, bit::SANDBOX),
        ];
        for (name, set, expected) in cases {
            let mut model = plain();
            // Turn the four default-on fields off first, so the case under test
            // is the only bit in the word and the comparison below is exact.
            // A subset comparison passed with any other bit also set, and was
            // vacuous outright at an `expected` of 0.
            model.estate.allow_voice = false;
            model.estate.allow_landmark = false;
            model.estate.allow_set_home = false;
            model.settings.allow_land_join_divide = false;
            set(&mut model.settings);
            let word = model.region_flags();
            assert_eq!(
                word, expected,
                "{name}: word {word:#x}, expected {expected:#x}"
            );
        }
    }

    /// The four fields whose C# default already sets a bit: `AllowLandJoinDivide`
    /// and the three estate defaults `AllowVoice`, `AllowLandmark` and
    /// `AllowSetHome` (`RegionSettings.cs` 170, `EstateSettings.cs` 141, 59
    /// and 73). Turning each off clears its bit and nothing else, which is the
    /// direction the pin reads them: three are "default on", and
    /// `AllowLandResell` is the one inverted test.
    #[test]
    fn the_default_word_carries_the_four_default_on_bits() {
        let model = plain();
        let word = model.region_flags();
        assert_eq!(
            word,
            bit::ALLOW_PARCEL_CHANGES
                | bit::ALLOW_VOICE
                | bit::ALLOW_LANDMARK
                | bit::ALLOW_SET_HOME,
            "the four default-on fields, and nothing else"
        );
        let mut off = plain();
        off.settings.allow_land_resell = false;
        off.estate.allow_voice = false;
        off.estate.allow_landmark = false;
        off.estate.allow_set_home = false;
        off.settings.allow_land_join_divide = false;
        assert_eq!(
            off.region_flags(),
            bit::BLOCK_LAND_RESELL,
            "the five default-on fields each clear their bit"
        );
    }

    /// `EstateManagementModule.GetEstateFlags` (2360–2405), the word the estate
    /// floater's `estateupdateinfo` carries as parameter 3, against the
    /// fixture's `estateflags` rows: the fresh word, and every one of the
    /// sixteen `EstateSettings` bools the method reads flipped to its other
    /// value with the `delta` the flip moves.
    ///
    /// `OpenMetaverse.RegionFlags` is not readable from this host, so these deltas
    /// are where the bit values are measured rather than assumed. The fresh row
    /// is also the check that this is not [`RegionInfoModel::region_flags`]: the
    /// two words
    /// differ on a fresh estate, and a port that reused the region word for the
    /// floater would send the four-bit word the pin's own estate method does
    /// not produce.
    #[test]
    fn the_estate_word_is_the_measured_one_and_not_the_region_word() {
        let fresh = 336_756_774;
        let model = plain();
        assert_eq!(model.estate_flags(), fresh, "the estateflags fresh row");
        assert_eq!(
            model.region_flags(),
            335_544_326,
            "the four default-on bits, which the row above pins by name"
        );
        assert_ne!(model.estate_flags(), model.region_flags());

        // (field, the flip away from its fresh default, the measured delta)
        let cases: Vec<EstateCase> = vec![
            ("m_AllowLandmark", |e| e.allow_landmark = false, 1 << 1),
            ("m_AllowSetHome", |e| e.allow_set_home = false, 1 << 2),
            (
                "m_ResetHomeOnTeleport",
                |e| e.reset_home_on_teleport = true,
                1 << 3,
            ),
            // 2372: the bit comes from `!TaxFree`, so turning the field on
            // *clears* it and the delta is the same bit.
            ("m_TaxFree", |e| e.tax_free = true, 1 << 5),
            // 2375-2376: one condition, two bits.
            (
                "m_PublicAccess",
                |e| e.public_access = false,
                (1 << 15) | (1 << 17),
            ),
            ("m_BlockDwell", |e| e.block_dwell = true, 1 << 18),
            (
                "m_AllowDirectTeleport",
                |e| e.allow_direct_teleport = false,
                1 << 20,
            ),
            (
                "m_EstateSkipScripts",
                |e| e.estate_skip_scripts = true,
                1 << 21,
            ),
            ("m_DenyAnonymous", |e| e.deny_anonymous = true, 1 << 23),
            ("m_DenyIdentified", |e| e.deny_identified = true, 1 << 24),
            ("m_DenyTransacted", |e| e.deny_transacted = true, 1 << 25),
            // 2391: the estate's own bit, not `RegionSettings`'
            // `AllowLandJoinDivide`, which is the bit `region_flags` reads.
            (
                "m_AllowParcelChanges",
                |e| e.allow_parcel_changes = false,
                1 << 26,
            ),
            (
                "m_AbuseEmailToEstateOwner",
                |e| e.abuse_email_to_estate_owner = true,
                1 << 27,
            ),
            ("m_AllowVoice", |e| e.allow_voice = false, 1 << 28),
            // 2398-2399: `DenyMinors` sets `DenyAgeUnverified`.
            ("m_DenyMinors", |e| e.deny_minors = true, 1 << 30),
            (
                "m_AllowEnviromentOverride",
                |e| e.allow_environment_override = true,
                1 << 9,
            ),
        ];
        assert_eq!(cases.len(), 16, "the sixteen the method reads");
        for (name, flip, delta) in cases {
            let mut model = plain();
            flip(&mut model.estate);
            assert_eq!(model.estate_flags() ^ fresh, delta, "{name}'s delta row");
        }

        // The two `DoDeny` factors and the fixture's last two `estateflags`
        // rows: the getters (156-159, 236-239) answer `DoDeny* && m_Deny*`,
        // and `RegionLoaded` (EstateManagementModule.cs 122-123) replaces
        // the `true` initialisers (307-308) with the negations of the two
        // ignore keys the shipped ini (636-645) comments out — so a stock
        // region stores both bits and answers neither, which is what the
        // rows measure with each factor off and its bit on. The region's
        // production path folds the same two config keys in
        // `region_info_model_for`; the main.rs test drives that mapping.
        let mut suppressed = plain();
        suppressed.estate.deny_anonymous = true;
        suppressed.estate.deny_minors = true;
        assert_eq!(
            suppressed.estate_flags() ^ fresh,
            (1 << 23) | (1 << 30),
            "with the factors at their initialisers both stored bits answer"
        );
        suppressed.estate.do_deny_anonymous = false;
        suppressed.estate.do_deny_minors = false;
        assert_eq!(
            suppressed.estate_flags() ^ fresh,
            0,
            "the two `DoDeny=false` rows: the factors suppress both stored bits"
        );

        // The thirteen `RegionSettings` conditions `GetRegionFlags` reads and
        // `GetEstateFlags` does not: turning every one of them on leaves the
        // estate word alone.
        let mut settings = plain();
        settings.settings.allow_damage = true;
        settings.settings.block_terraform = true;
        settings.settings.allow_land_resell = false;
        settings.settings.disable_collisions = true;
        settings.settings.disable_scripts = true;
        settings.settings.disable_physics = true;
        settings.settings.block_fly = true;
        settings.settings.restrict_pushing = true;
        settings.settings.allow_land_join_divide = false;
        settings.settings.block_show_in_search = true;
        settings.settings.god_block_search = true;
        settings.settings.casino = true;
        settings.settings.sandbox = true;
        assert_eq!(
            settings.estate_flags(),
            fresh,
            "no RegionSettings condition reaches the estate word"
        );
        assert_ne!(
            settings.region_flags(),
            settings.estate_flags(),
            "the same thirteen conditions do move the region word"
        );
    }

    /// Every estate bit, one at a time. The estate fields are the ones a
    /// wrong implementation is most likely to read from the settings row
    /// instead, which is why each is checked against its own bit.
    #[test]
    fn each_estate_bit_comes_from_its_own_field() {
        let cases: Vec<EstateCase> = vec![
            ("allow_voice=false", |e| e.allow_voice = false, 0),
            ("allow_landmark=false", |e| e.allow_landmark = false, 0),
            ("block_dwell", |e| e.block_dwell = true, bit::BLOCK_DWELL),
            (
                "reset_home_on_teleport",
                |e| e.reset_home_on_teleport = true,
                bit::RESET_HOME_ON_TELEPORT,
            ),
            (
                "allow_environment_override",
                |e| e.allow_environment_override = true,
                bit::ALLOW_ENVIRONMENT_OVERRIDE,
            ),
        ];
        for (name, set, expected) in cases {
            let mut model = plain();
            // Clear every estate bit first, so the case under test is the
            // only one in the word.
            model.estate.allow_voice = false;
            model.estate.allow_landmark = false;
            model.estate.allow_set_home = false;
            set(&mut model.estate);
            let word = model.region_flags() & !bit::ALLOW_PARCEL_CHANGES;
            if expected == 0 {
                assert_eq!(word, 0, "{name} set a bit it should not");
            } else {
                assert_eq!(word, expected, "{name}: word {word:#x}");
            }
        }
    }

    /// `FixedSun` is commented out at 165-166. The handshake's word sets
    /// `SunFixed`; this one must not, and `RegionInfoSettings` has no field
    /// for it at all, so a port that copied the handshake's mask would add it.
    #[test]
    fn the_word_never_sets_sun_fixed() {
        let mut model = plain();
        model.settings = RegionInfoSettings {
            allow_damage: true,
            block_terraform: true,
            allow_land_resell: false,
            disable_collisions: true,
            disable_scripts: true,
            disable_physics: true,
            block_fly: true,
            restrict_pushing: true,
            allow_land_join_divide: true,
            block_show_in_search: true,
            god_block_search: true,
            casino: true,
            sandbox: true,
            ..Default::default()
        };
        model.estate = EstateInfo {
            allow_voice: true,
            allow_landmark: true,
            allow_set_home: true,
            block_dwell: true,
            reset_home_on_teleport: true,
            allow_environment_override: true,
            ..Default::default()
        };
        let word = model.region_flags();
        assert_eq!(word & (1 << 4), 0, "SunFixed is commented out");
        // The handshake-only bits the estate module does not set.
        assert_eq!(word & (1 << 5), 0, "TaxFree/AllowParcelAccessOverride");
        assert_eq!(word & (1 << 15), 0, "ExternallyVisible");
        assert_eq!(word & (1 << 20), 0, "AllowDirectTeleport");
        // And the nineteen the estate module does set, all together.
        let all = bit::ALLOW_DAMAGE
            | bit::BLOCK_TERRAFORM
            | bit::BLOCK_LAND_RESELL
            | bit::SKIP_COLLISIONS
            | bit::SKIP_SCRIPTS
            | bit::SKIP_PHYSICS
            | bit::NO_FLY
            | bit::RESTRICT_PUSH_OBJECT
            | bit::ALLOW_PARCEL_CHANGES
            | bit::BLOCK_PARCEL_SEARCH
            | bit::GOD_BLOCK_SEARCH
            | bit::CASINO
            | bit::SANDBOX
            | bit::ALLOW_VOICE
            | bit::ALLOW_LANDMARK
            | bit::ALLOW_SET_HOME
            | bit::BLOCK_DWELL
            | bit::RESET_HOME_ON_TELEPORT
            | bit::ALLOW_ENVIRONMENT_OVERRIDE;
        assert_eq!(word, all, "every condition in source order");
    }

    /// The settings-derived half of this word, checked against a set of bits
    /// main already ships and an independent reviewer already read:
    /// `HandshakeConfig`'s `SETTINGS_FLAG_MASK`
    /// (`crates/ferroan-client/src/handshake.rs` 124–137) is documented "Bits
    /// `GetRegionFlags` takes from region settings", and it is this module's
    /// thirteen settings bits plus `SunFixed` (1 << 4) — the one condition
    /// `EstateManagementModule.cs` 165–166 comments out and this port
    /// therefore does not have. The two sets agreeing except for that one bit
    /// is evidence the *settings* half of the assignments is the enum's, not a
    /// plausible lookalike: the handshake's mask and this module were written
    /// from two different C# methods. It says nothing about the six estate
    /// bits, which the mask does not reach; those are pinned against literals
    /// by [`the_bit_constants_are_the_enums_own`].
    #[test]
    fn the_settings_bits_are_the_handshake_mask_less_sun_fixed() {
        /// `handshake.rs` 124–137, copied so this test does not depend on a
        /// private const in another crate.
        const SETTINGS_FLAG_MASK: u32 = (1 << 0)
            | (1 << 4)
            | (1 << 6)
            | (1 << 7)
            | (1 << 8)
            | (1 << 10)
            | (1 << 11)
            | (1 << 12)
            | (1 << 13)
            | (1 << 14)
            | (1 << 19)
            | (1 << 22)
            | (1 << 26)
            | (1 << 29);
        /// The bits this module's thirteen settings conditions set.
        const THIS_MODULES_SETTINGS_BITS: u32 = bit::ALLOW_DAMAGE
            | bit::BLOCK_TERRAFORM
            | bit::BLOCK_LAND_RESELL
            | bit::SKIP_COLLISIONS
            | bit::SKIP_SCRIPTS
            | bit::SKIP_PHYSICS
            | bit::NO_FLY
            | bit::RESTRICT_PUSH_OBJECT
            | bit::ALLOW_PARCEL_CHANGES
            | bit::BLOCK_PARCEL_SEARCH
            | bit::GOD_BLOCK_SEARCH
            | bit::CASINO
            | bit::SANDBOX;
        const SUN_FIXED: u32 = 1 << 4;
        assert_eq!(
            SETTINGS_FLAG_MASK,
            THIS_MODULES_SETTINGS_BITS | SUN_FIXED,
            "the handshake mask is these bits and SunFixed, and nothing else"
        );
        // And the estate half is disjoint from it, as the mask's own doc says.
        let estate_bits = bit::ALLOW_VOICE
            | bit::ALLOW_LANDMARK
            | bit::ALLOW_SET_HOME
            | bit::BLOCK_DWELL
            | bit::RESET_HOME_ON_TELEPORT
            | bit::ALLOW_ENVIRONMENT_OVERRIDE;
        assert_eq!(
            estate_bits & SETTINGS_FLAG_MASK,
            0,
            "no estate bit is inside the settings mask"
        );
        // The estate module does set AllowEnvironmentOverride (bit 9), which
        // the handshake leaves clear, and that is the one bit the two words
        // differ on from the estate side.
        assert_eq!(estate_bits & (1 << 9), 1 << 9);
    }

    /// `Util.ConvertMaturityToAccessLevel` (`Util.cs` 2669-2687). A value
    /// outside 0-2 is 0, and a negative maturity is 0 too, because C# casts
    /// it to a huge `uint` and the switch has no arm for it.
    #[test]
    fn sim_access_follows_the_maturity_switch() {
        let mut model = plain();
        for (maturity, expected) in [(0, 13), (1, 21), (2, 42), (3, 0), (99, 0), (-1, 0)] {
            model.settings.maturity = maturity;
            assert_eq!(model.sim_access(), expected, "maturity {maturity}");
        }
    }

    /// The packet's numeric fields, including the three casts that are not
    /// widening. `MaxAgents` truncates to a byte, `MaxAgents32` and the two
    /// hard maxima are unchecked `uint` casts, and `ObjectBonusFactor` and
    /// the three heights narrow from `double` to `float`.
    #[test]
    fn the_packet_casts_match_the_csharp_ones() {
        let mut model = plain();
        model.settings.agent_limit = 300;
        model.settings.object_bonus = 1.5;
        model.settings.water_height = 20.25;
        model.settings.terrain_raise_limit = 100.5;
        model.settings.terrain_lower_limit = -100.5;
        model.agent_capacity = -1;
        model.object_capacity = i32::MAX;
        let packet = model.packet(Uuid::nil(), Uuid::nil());
        assert_eq!(packet.region_info.max_agents, 44, "(byte)300 truncates");
        assert_eq!(packet.region_info2.max_agents32, 300, "(uint)300");
        assert_eq!(packet.region_info2.hard_max_agents, u32::MAX, "(uint)-1");
        assert_eq!(
            packet.region_info2.hard_max_objects,
            i32::MAX as u32,
            "(uint)i32::MAX"
        );
        assert_eq!(packet.region_info.object_bonus_factor, 1.5);
        assert_eq!(packet.region_info.water_height, 20.25);
        assert_eq!(packet.region_info.terrain_raise_limit, 100.5);
        assert_eq!(packet.region_info.terrain_lower_limit, -100.5);
    }

    /// `useEstateSun = false` is the literal at `EstateManagementModule.cs`
    /// 1911, while `RegionSettings.UseEstateSun` defaults to true
    /// (`RegionSettings.cs` 363). A port that read the settings field sends
    /// the opposite of the pin, and every other field would still match.
    #[test]
    fn use_estate_sun_is_the_literal_false_not_the_setting() {
        // The stored row says true, which is `RegionSettings.UseEstateSun`'s
        // own default, and the packet still sends false. `RegionInfoSettings`
        // has no `use_estate_sun` field at all, so a port cannot read it by
        // accident; this test pins the wire value against the stored row.
        let stored = RegionSettings {
            use_estate_sun: true,
            ..settings_fixture()
        };
        let model = RegionInfoModel::new("Sun", "", 100, 15_000, Some(&stored), None);
        assert!(
            !model
                .packet(Uuid::nil(), Uuid::nil())
                .region_info
                .use_estate_sun
        );
        // The same for the sun hour, which is the literal 0 at 1908.
        assert_eq!(
            model.packet(Uuid::nil(), Uuid::nil()).region_info.sun_hour,
            0.0
        );
    }

    /// The estate fields that reach the packet, and the two ids that do not
    /// come from the estate row.
    #[test]
    fn the_estate_fields_reach_the_packet_verbatim() {
        let mut model = plain();
        model.estate = EstateInfo {
            estate_id: 120,
            parent_estate_id: 7,
            price_per_meter: 3,
            redirect_grid_x: -2,
            redirect_grid_y: 5,
            billable_factor: 1.1,
            ..Default::default()
        };
        let packet = model.packet(Uuid::from_u128(1), Uuid::from_u128(2));
        assert_eq!(packet.agent_data.agent_id, Uuid::from_u128(1));
        assert_eq!(packet.agent_data.session_id, Uuid::from_u128(2));
        assert_eq!(packet.region_info.estate_id, 120);
        assert_eq!(packet.region_info.parent_estate_id, 7);
        assert_eq!(packet.region_info.price_per_meter, 3);
        assert_eq!(packet.region_info.redirect_grid_x, -2);
        assert_eq!(packet.region_info.redirect_grid_y, 5);
        assert_eq!(packet.region_info.billable_factor, 1.1);
        assert!(
            packet.region_info2.product_sku.is_empty(),
            "Utils.EmptyBytes"
        );
        assert!(
            packet.region_info3.is_empty(),
            "Array.Empty<RegionInfo3Block>"
        );
        assert_eq!(packet.omitted_trailing_blocks, 0);
    }

    /// The text fields: the NUL cut, the 254-byte character boundary, the
    /// appended NUL, the empty field, and the readout each cut leaves.
    /// `RegionInfo2.ProductName` goes through the pin's own 255 cap;
    /// `RegionInfo.SimName` goes through the same cut because the template
    /// gives it a one-byte length, and also stops at a U+0000 the pin's
    /// one-argument overload does not.
    #[test]
    fn the_text_fields_are_cut_like_stringtobytes() {
        // Held for the whole test: the counter below is process-global and
        // cargo runs one binary's tests in parallel.
        let _limits = crate::parcels::limits_lock();
        let mut model = plain();
        model.sim_name = String::new();
        model.region_type = String::new();
        let packet = model.packet(Uuid::nil(), Uuid::nil());
        assert!(packet.region_info.sim_name.is_empty(), "an empty field");
        assert!(packet.region_info2.product_name.is_empty());

        // The U+0000 stop reports too. The pin's one-argument overload counts
        // the whole text and appends one NUL without stopping at an embedded
        // one, so this is a departure from it and a bound has to leave a
        // readout. The name is short, so the length cut cannot be what raised
        // the counter.
        //
        // `ferroan_limit_hits_total` is process-global and cargo runs one
        // binary's tests in parallel, so the count below is only this test's
        // while the lock held at the top of the test is. The assertion is an
        // equality and not a `>` for the same reason: `region.info-text` has
        // one raiser in the crate, `text_field`, reached from `packet` and
        // from the covenant reply (Q724), and no other test here builds a
        // field past the cap or carrying a NUL without holding the same lock
        // and counting its own delta, so exactly one stop is due. A second
        // raiser added anywhere else in the binary then fails this loudly
        // instead of letting someone else's count satisfy a `>`. Deleting
        // `stopped_at_nul` from the report turns it red, and so does reporting
        // the stop twice.
        let before = crate::parcels::limit_hits(REGION_INFO_TEXT, "truncate");
        model.sim_name = "ab\0cd".to_owned();
        let packet = model.packet(Uuid::nil(), Uuid::nil());
        assert_eq!(packet.region_info.sim_name, vec![b'a', b'b', 0]);
        assert_eq!(
            crate::parcels::limit_hits(REGION_INFO_TEXT, "truncate"),
            before + 1,
            "the NUL stop reports region.info-text exactly once"
        );

        // The length cut reports the same id, once, and nothing here asserts
        // that today: only the cut field's own length is checked. The name is
        // 300 ASCII bytes and `region_type` is still empty, so the one raise
        // is due to this cut and not to the stop above or to a second field.
        let cut = crate::parcels::limit_hits(REGION_INFO_TEXT, "truncate");
        model.sim_name = "x".repeat(300);
        let packet = model.packet(Uuid::nil(), Uuid::nil());
        assert_eq!(
            packet.region_info.sim_name.len(),
            TEXT_MAX_WITH_NUL,
            "254 text bytes and the NUL"
        );
        assert_eq!(packet.region_info.sim_name[254], 0);
        assert_eq!(
            crate::parcels::limit_hits(REGION_INFO_TEXT, "truncate"),
            cut + 1,
            "the length cut reports region.info-text exactly once"
        );

        // A multi-byte character straddling the boundary is cut whole, not
        // split. The room is 254 bytes: 127 two-byte characters fill it
        // exactly and the 128th does not fit, so the cut lands at 254 plus
        // the NUL. 63 four-byte characters fill 252 and the 64th would need
        // 256, so that cut lands one byte short of the cap. An implementation
        // that cut at a byte offset instead would split a character and give
        // 255 bytes of invalid UTF-8 in both cases.
        model.sim_name = "ß".repeat(200);
        let packet = model.packet(Uuid::nil(), Uuid::nil());
        assert_eq!(packet.region_info.sim_name.len(), TEXT_MAX_WITH_NUL);
        assert!(
            std::str::from_utf8(&packet.region_info.sim_name[..254]).is_ok(),
            "the two-byte cut stays on a character boundary"
        );
        model.sim_name = "🦊".repeat(200);
        let packet = model.packet(Uuid::nil(), Uuid::nil());
        assert_eq!(packet.region_info.sim_name.len(), 253);
        assert!(std::str::from_utf8(&packet.region_info.sim_name[..252]).is_ok());
        // The same cut on the product name, which the pin caps at 255 itself.
        model.sim_name = "Ferroan Test".to_owned();
        model.region_type = "ß".repeat(200);
        let packet = model.packet(Uuid::nil(), Uuid::nil());
        assert_eq!(
            packet.region_info2.product_name.len(),
            TEXT_MAX_WITH_NUL,
            "Util.StringToBytes256 cuts the product name the same way"
        );
    }

    /// The model keeps the stored row's values rather than re-deriving them.
    #[test]
    fn the_stored_rows_replace_the_defaults() {
        let settings = RegionSettings {
            agent_limit: 77,
            object_bonus: 2.5,
            maturity: 2,
            allow_land_resell: false,
            casino: true,
            ..settings_fixture()
        };
        let estate = StoredEstate {
            estate_id: 9,
            parent_estate_id: 4,
            price_per_meter: 6,
            billable_factor: 0.75,
            allow_voice: false,
            ..estate_fixture()
        };
        let model = RegionInfoModel::new(
            "Stored",
            "Full",
            250,
            30_000,
            Some(&settings),
            Some(&estate),
        );
        assert_eq!(model.sim_name, "Stored");
        assert_eq!(model.region_type, "Full");
        assert_eq!(model.agent_capacity, 250);
        assert_eq!(model.object_capacity, 30_000);
        assert_eq!(model.settings.agent_limit, 77);
        assert_eq!(model.settings.object_bonus, 2.5);
        assert_eq!(model.settings.maturity, 2);
        assert_eq!(model.estate.estate_id, 9);
        assert_eq!(model.estate.parent_estate_id, 4);
        assert_eq!(model.estate.price_per_meter, 6);
        assert_eq!(model.estate.billable_factor, 0.75);
        assert!(!model.estate.allow_voice);
        let packet = model.packet(Uuid::nil(), Uuid::nil());
        assert_eq!(packet.region_info.max_agents, 77);
        assert_eq!(packet.region_info2.hard_max_agents, 250);
        assert_eq!(packet.region_info2.hard_max_objects, 30_000);
        assert_eq!(packet.region_info.sim_access, 42);
        assert_eq!(
            packet.region_info.region_flags & bit::BLOCK_LAND_RESELL,
            bit::BLOCK_LAND_RESELL
        );
        assert_eq!(
            packet.region_info.region_flags & bit::ALLOW_VOICE,
            0,
            "the stored estate row turned AllowVoice off"
        );
    }

    /// The estate half of [`EstateInfo::from_stored`], which this row added:
    /// the two text fields, the owner, the four lists and the ten bools the
    /// estate word reads.
    ///
    /// Every other test in this file builds its model by hand — [`plain`], or a
    /// row for the six fields Q616a already carried — so a source swapped
    /// inside `from_stored` would ship the wrong word and the wrong lists with
    /// all of them green: `allowed` reading `estate.managers`, or a bool taken
    /// from the neighbouring `StoredEstate` field. This one hands the row to
    /// [`RegionInfoModel::new`] and turns one of the ten on at a time against a
    /// row whose other nine are clear, which catches a swap between any two of
    /// them because each moves a different bit the fixture measured; then it
    /// carries the four lists as four distinct ids and the two text fields as
    /// two distinct strings, which catches a swap between those.
    #[test]
    fn the_estate_half_of_from_stored_carries_the_row() {
        // (field, the bit its own value sets, the delta the `estateflags` rows
        // measured for it)
        let cases: [StoredCase; 10] = [
            (
                "allow_parcel_changes",
                |estate| estate.allow_parcel_changes = true,
                bit::ALLOW_PARCEL_CHANGES,
            ),
            (
                "allow_direct_teleport",
                |estate| estate.allow_direct_teleport = true,
                bit::ALLOW_DIRECT_TELEPORT,
            ),
            (
                "deny_anonymous",
                |estate| estate.deny_anonymous = true,
                bit::DENY_ANONYMOUS,
            ),
            (
                "deny_identified",
                |estate| estate.deny_identified = true,
                bit::DENY_IDENTIFIED,
            ),
            (
                "deny_transacted",
                |estate| estate.deny_transacted = true,
                bit::DENY_TRANSACTED,
            ),
            (
                "abuse_email_to_estate_owner",
                |estate| estate.abuse_email_to_estate_owner = true,
                bit::ABUSE_EMAIL_TO_ESTATE_OWNER,
            ),
            (
                "deny_minors",
                |estate| estate.deny_minors = true,
                bit::DENY_AGE_UNVERIFIED,
            ),
            (
                "estate_skip_scripts",
                |estate| estate.estate_skip_scripts = true,
                bit::ESTATE_SKIP_SCRIPTS,
            ),
            // 2372-2373: the bit is `!TaxFree`, so turning the field on clears
            // it, and the delta is the same bit either way.
            (
                "tax_free",
                |estate| estate.tax_free = true,
                bit::ALLOW_PARCEL_ACCESS_OVERRIDE,
            ),
            // 2375-2376: one condition, two bits.
            (
                "public_access",
                |estate| estate.public_access = true,
                bit::EXTERNALLY_VISIBLE | bit::PUBLIC_ALLOWED,
            ),
        ];

        let mut row = estate_fixture();
        clear_the_ten_estate_bools(&mut row);
        let baseline = model_from(&row).estate_flags();
        for (name, set, delta) in cases {
            let mut turned = row.clone();
            set(&mut turned);
            assert_eq!(
                model_from(&turned).estate_flags(),
                baseline ^ delta,
                "{name} did not reach the word through from_stored"
            );
        }

        // The six fields the word does not read, each from its own column.
        row.name = "Stored Estate".to_owned();
        row.abuse_email = "stored@example.test".to_owned();
        row.owner = Uuid::from_u128(0xA1);
        row.managers = vec![Uuid::from_u128(0xA2)];
        row.users = vec![Uuid::from_u128(0xA3), Uuid::from_u128(0xA4)];
        row.groups = vec![Uuid::from_u128(0xA5)];
        row.bans = vec![EstateBan {
            banned: Uuid::from_u128(0xA6),
            banner: Uuid::nil(),
            time: 7,
        }];
        let estate = model_from(&row).estate;
        assert_eq!(estate.estate_name, "Stored Estate");
        assert_eq!(estate.abuse_email, "stored@example.test");
        assert_eq!(estate.owner, Uuid::from_u128(0xA1));
        assert_eq!(estate.managers, vec![Uuid::from_u128(0xA2)]);
        assert_eq!(
            estate.allowed,
            vec![Uuid::from_u128(0xA3), Uuid::from_u128(0xA4)],
            "allowed is the row's users column, not its managers"
        );
        assert_eq!(estate.groups, vec![Uuid::from_u128(0xA5)]);
        assert_eq!(estate.bans.len(), 1);
        assert_eq!(estate.bans[0].banned, Uuid::from_u128(0xA6));
        assert_eq!(estate.bans[0].time, 7);
    }

    /// The model the production startup path builds from one stored row.
    fn model_from(row: &StoredEstate) -> RegionInfoModel {
        RegionInfoModel::new("Stored", "Full", 100, 15_000, None, Some(row))
    }

    /// The ten bools this row added, all off, so a case under test is the only
    /// one of them in the word. `estate_fixture` leaves two of them on.
    fn clear_the_ten_estate_bools(estate: &mut StoredEstate) {
        estate.allow_parcel_changes = false;
        estate.allow_direct_teleport = false;
        estate.deny_anonymous = false;
        estate.deny_identified = false;
        estate.deny_transacted = false;
        estate.abuse_email_to_estate_owner = false;
        estate.tax_free = false;
        estate.public_access = false;
        estate.deny_minors = false;
        estate.estate_skip_scripts = false;
    }

    /// With no stored rows the model keeps the C# fresh defaults, including
    /// the two config defaults and the estate ids.
    #[test]
    fn no_rows_keep_the_csharp_fresh_defaults() {
        let model = RegionInfoModel::new("Bare", "", 100, 15_000, None, None);
        assert_eq!(model.agent_capacity, 100, "RegionInfo.cs 698");
        assert_eq!(model.object_capacity, 15_000, "RegionInfo.cs 677");
        assert_eq!(model.settings.agent_limit, 40, "RegionSettings.cs 184");
        assert_eq!(model.settings.object_bonus, 1.0);
        assert_eq!(model.settings.water_height, 20.0);
        assert_eq!(model.settings.terrain_raise_limit, 100.0);
        assert_eq!(model.settings.terrain_lower_limit, -100.0);
        assert!(model.settings.allow_land_resell);
        assert!(model.settings.allow_land_join_divide);
        assert_eq!(model.estate.estate_id, 0);
        assert_eq!(model.estate.parent_estate_id, 1, "EstateSettings.cs 80");
        assert_eq!(model.estate.price_per_meter, 1, "EstateSettings.cs 94");
        assert!(model.estate.allow_voice);
        assert!(model.estate.allow_landmark);
        assert!(model.estate.allow_set_home);
        let packet = model.packet(Uuid::nil(), Uuid::nil());
        assert_eq!(packet.region_info2.product_name, b"");
        assert_eq!(packet.region_info.sim_name, b"Bare\0");
        assert_eq!(
            model.settings.covenant,
            Uuid::nil(),
            "RegionSettings.cs 409-414"
        );
        assert_eq!(
            model.settings.covenant_changed, 0,
            "RegionSettings.cs 417-422"
        );
        assert_eq!(model.estate.owner, Uuid::nil(), "EstateSettings.cs 228-233");
    }

    /// Q724's three stored fields: the covenant id and its change time on the
    /// settings row, the owner on the estate row, each read into the model by
    /// `from_stored`, carried onto a fresh row by `apply_row`, and answered by
    /// [`RegionInfoModel::estate_covenant_reply`] the way
    /// `SendEstateCovenantInformation` (`LLClientView.cs` 6679-6689) builds
    /// the (204): the stored covenant, the stored time through the pin's
    /// `(uint)` cast, the estate's name through the same `text_field` cut the
    /// region name takes, and the stored owner. The figures are the oracle's
    /// `covenantreply default` row's (`fixtures/region-write/cases/covenantreply.txt`):
    /// covenant `...d2`, stamp 1234567, owner `...2a`, name "My Estate".
    #[test]
    fn the_covenant_fields_round_trip_the_stored_row() {
        let settings = RegionSettings {
            covenant: Uuid::from_u128(0xd2),
            covenant_datetime: 1_234_567,
            ..settings_fixture()
        };
        let estate = StoredEstate {
            name: "My Estate".to_owned(),
            owner: Uuid::from_u128(0x2a),
            ..estate_fixture()
        };
        let model = RegionInfoModel::new(
            "Stored",
            "Full",
            250,
            30_000,
            Some(&settings),
            Some(&estate),
        );
        assert_eq!(model.settings.covenant, Uuid::from_u128(0xd2));
        assert_eq!(model.settings.covenant_changed, 1_234_567);
        assert_eq!(model.estate.owner, Uuid::from_u128(0x2a));

        let reply = model.estate_covenant_reply();
        assert_eq!(reply.data.covenant_id, Uuid::from_u128(0xd2));
        assert_eq!(reply.data.covenant_timestamp, 1_234_567);
        assert_eq!(reply.data.estate_name, b"My Estate\0");
        assert_eq!(reply.data.estate_owner_id, Uuid::from_u128(0x2a));

        // The write worker stores the post-write model back onto the row, so
        // the three fields must ride `apply_row` like the other ten.
        let mut row = settings_fixture();
        model.settings.apply_row(&mut row);
        assert_eq!(row.covenant, Uuid::from_u128(0xd2));
        assert_eq!(row.covenant_datetime, 1_234_567);
    }

    /// The reply builder off a fresh model, and the pin's `(uint)` cast on a
    /// negative time: `SendEstateCovenantInformation` casts
    /// `CovenantChangedDateTime` to `uint` at `LLClientView.cs` 6685, and the
    /// oracle's `covenantreply negative_stamp` row records `-1` going out as
    /// `ffffffff`. The fresh model answers the empty covenant and the epoch
    /// the C# defaults hold (`RegionSettings.cs` 409-422) with the estate's
    /// fresh name and owner.
    #[test]
    fn the_reply_off_a_fresh_model_carries_the_csharp_defaults() {
        let reply = plain().estate_covenant_reply();
        assert_eq!(reply.data.covenant_id, Uuid::nil());
        assert_eq!(reply.data.covenant_timestamp, 0);
        assert_eq!(reply.data.estate_name, b"My Estate\0");
        assert_eq!(reply.data.estate_owner_id, Uuid::nil());

        let mut model = plain();
        model.settings.covenant_changed = -1;
        assert_eq!(
            model.estate_covenant_reply().data.covenant_timestamp,
            u32::MAX,
            "(uint)(-1) wraps the way the oracle recorded"
        );
    }

    /// The estate name rides the same cut as the region name — TB298's shape
    /// at its third call site, TB391: the pin's uncapped `Utils.StringToBytes`
    /// is recorded as it runs in the fixture's `name_255`, `name_300` and
    /// `nul_name` rows, and Ferroan's (204) never produces a datagram whose
    /// length byte disagrees with its own data. The length cut and the
    /// U+0000 stop each report `region.info-text` once, under the same lock
    /// the packet fields' test holds, because the counter is process-global.
    #[test]
    fn the_estate_name_carries_the_text_cut() {
        let _limits = crate::parcels::limits_lock();
        let mut model = plain();
        model.estate.estate_name = "n".repeat(300);
        let before = crate::parcels::limit_hits(REGION_INFO_TEXT, "truncate");
        let reply = model.estate_covenant_reply();
        assert_eq!(
            reply.data.estate_name.len(),
            TEXT_MAX_WITH_NUL,
            "254 text bytes and the NUL"
        );
        assert_eq!(reply.data.estate_name[254], 0);
        assert!(
            reply.data.estate_name[..254]
                .iter()
                .all(|byte| *byte == b'n'),
            "the cut keeps the text's own prefix"
        );
        assert_eq!(
            crate::parcels::limit_hits(REGION_INFO_TEXT, "truncate"),
            before + 1,
            "the length cut reports region.info-text exactly once"
        );

        let cut = crate::parcels::limit_hits(REGION_INFO_TEXT, "truncate");
        model.estate.estate_name = "ab\0cd".to_owned();
        let reply = model.estate_covenant_reply();
        assert_eq!(
            reply.data.estate_name,
            vec![b'a', b'b', 0],
            "the U+0000 stop ends the text before it is encoded"
        );
        assert_eq!(
            crate::parcels::limit_hits(REGION_INFO_TEXT, "truncate"),
            cut + 1,
            "the NUL stop reports region.info-text exactly once"
        );
    }

    /// The stamp and id the pin's `stamps` section installs, the same two
    /// figures `creation_replay.rs` carries as `CREATION_STAMP_SECONDS` and
    /// `CREATION_STAMP_ID` from `Creation.cs`: 2026-01-01T13:05:09Z.
    const STORED_STAMP_SECONDS: i32 = 1_767_272_709;
    const STORED_STAMP_ID: &str = "00000000-0000-0000-0000-000005460546";

    /// The stored row's stamp and id reach the three creation calls through
    /// [`RegionInfoSettings::from_stored`], and a region with no row keeps the
    /// epoch and the empty string.
    ///
    /// This is the half of the row's oracle the replay cannot carry. Its
    /// `install_settings` writes the two fields on the model directly, so
    /// deleting either copy in `from_stored` leaves every other test in the
    /// workspace green while `osLoadedCreationDate`, `osLoadedCreationTime` and
    /// `osLoadedCreationID` answer the epoch and the empty id on a region
    /// loaded from MySQL or PostgreSQL — and both copies and both accessors are
    /// this row's own, added by the commit that bound the four calls.
    ///
    /// The figures are literals and not `dotnet_long_date`'s own output, so the
    /// assertion is not the implementation restated: `creation_replay.rs` 1002
    /// and 1103 pin "Thursday, January 1, 2026" for this stamp and 1053 pins
    /// the epoch's, and 1005 and 1056 pin the two times as a prefix, a
    /// designator and one separator character between them. That separator is
    /// U+202F, which `local_time.rs` 166 spells as `DESIGNATOR_SEP` and 1166
    /// pins the byte for; a byte string literal cannot carry a unicode escape,
    /// so the two times are compared as `&[u8]` against a `str`'s bytes.
    #[test]
    fn the_stored_row_carries_the_stamps_and_no_row_keeps_the_epoch() {
        let settings = RegionSettings {
            loaded_creation_datetime: STORED_STAMP_SECONDS,
            loaded_creation_id: STORED_STAMP_ID.to_owned(),
            ..settings_fixture()
        };
        let model = RegionInfoModel::new("Stored", "Basic", 40, 15_000, Some(&settings), None);
        assert_eq!(
            model.settings.loaded_creation_datetime, STORED_STAMP_SECONDS,
            "the stored stamp does not reach the model through from_stored"
        );
        assert_eq!(
            model.settings.loaded_creation_id, STORED_STAMP_ID,
            "the stored id does not reach the model through from_stored"
        );
        assert_eq!(
            model.settings.loaded_creation_date(),
            "Thursday, January 1, 2026".as_bytes(),
            "osLoadedCreationDate is not the stored stamp's long date"
        );
        assert_eq!(
            model.settings.loaded_creation_time(),
            "1:05:09\u{202F}PM".as_bytes(),
            "osLoadedCreationTime is not the stored stamp's long time"
        );
        // The row's other half, and the reading the pin gives a region with no
        // stamp: the epoch in both renderings and the empty id, which is what
        // the replay's 1970 case reads through the script.
        let bare = RegionInfoModel::new("Bare", "Basic", 40, 15_000, None, None);
        assert_eq!(bare.settings.loaded_creation_datetime, 0);
        assert!(bare.settings.loaded_creation_id.is_empty());
        assert_eq!(
            bare.settings.loaded_creation_date(),
            "Thursday, January 1, 1970".as_bytes()
        );
        assert_eq!(
            bare.settings.loaded_creation_time(),
            "12:00:00\u{202F}AM".as_bytes()
        );
    }

    /// `RegionInfoSettings::from_stored` is the production mapping —
    /// `RegionInfoModel::new` runs it over the loaded row at region_info.rs:568 —
    /// that feeds the floater's covenant parameter (`estate_floater.rs:241`) and
    /// covenant-changed stamp (`:243`, the pin's `(uint)
    /// RegionSettings.CovenantChangedDateTime`). `settings_fixture`'s covenant is
    /// nil and its stamp 0, the fresh defaults, and the floater tests set
    /// `model.settings.covenant` by hand, so nothing else drives these two fields
    /// through the mapping: one that read a wrong source field would answer nil or
    /// 0 on every `getinfo` with the suite green. This drives it with values
    /// distinct from every other field the fixture holds and reads the two back,
    /// the way `the_stored_row_carries_the_stamps` does for the creation stamps.
    #[test]
    fn the_covenant_and_its_stamp_cross_from_stored() {
        let covenant = Uuid::from_u128(0xC0FF_EE00_0000_0000_0000_0000_0000_0000);
        let settings = RegionSettings {
            covenant,
            covenant_datetime: 1_234_567_890,
            ..settings_fixture()
        };
        let model = RegionInfoModel::new("Covenant", "Basic", 40, 15_000, Some(&settings), None);
        assert_eq!(
            model.settings.covenant, covenant,
            "the covenant UUID does not reach the model through from_stored"
        );
        assert_eq!(
            model.settings.covenant_changed, settings.covenant_datetime,
            "CovenantChangedDateTime does not reach the model as covenant_changed through from_stored"
        );
    }

    fn settings_fixture() -> RegionSettings {
        use uuid::Uuid;
        RegionSettings {
            region_id: Uuid::nil(),
            block_terraform: false,
            block_fly: false,
            allow_damage: false,
            restrict_pushing: false,
            allow_land_resell: true,
            allow_land_join_divide: true,
            block_show_in_search: false,
            agent_limit: 40,
            object_bonus: 1.0,
            maturity: 0,
            disable_scripts: false,
            disable_collisions: false,
            disable_physics: false,
            terrain_textures: [Uuid::nil(); 4],
            terrain_pbr: [Uuid::nil(); 4],
            terrain_start_heights: [0.0; 4],
            terrain_height_ranges: [0.0; 4],
            water_height: 20.0,
            terrain_raise_limit: 100.0,
            terrain_lower_limit: -100.0,
            use_estate_sun: true,
            sandbox: false,
            sun_vector: [0.0; 3],
            fixed_sun: false,
            sun_position: 0.0,
            covenant: Uuid::nil(),
            covenant_datetime: 0,
            map_tile_id: Uuid::nil(),
            telehub_object: Uuid::nil(),
            parcel_tile_id: Uuid::nil(),
            god_block_search: false,
            casino: false,
            cache_id: None,
            loaded_creation_datetime: 0,
            loaded_creation_id: String::new(),
            spawn_points: Vec::new(),
        }
    }

    fn estate_fixture() -> StoredEstate {
        StoredEstate {
            estate_id: 0,
            regions: Vec::new(),
            name: String::new(),
            owner: Uuid::nil(),
            abuse_email: String::new(),
            parent_estate_id: 1,
            price_per_meter: 1,
            redirect_grid_x: 0,
            redirect_grid_y: 0,
            billable_factor: 0.0,
            sun_position: 0.0,
            allow_landmark: true,
            allow_parcel_changes: true,
            allow_set_home: true,
            use_global_time: false,
            fixed_sun: false,
            allow_voice: true,
            allow_direct_teleport: false,
            deny_anonymous: false,
            deny_identified: false,
            deny_transacted: false,
            abuse_email_to_estate_owner: false,
            block_dwell: false,
            estate_skip_scripts: false,
            reset_home_on_teleport: false,
            tax_free: false,
            public_access: false,
            deny_minors: false,
            allow_environment_override: false,
            managers: Vec::new(),
            users: Vec::new(),
            groups: Vec::new(),
            allowed_experiences: Vec::new(),
            key_experiences: Vec::new(),
            blocked_experiences: Vec::new(),
            bans: Vec::new(),
        }
    }

    /// The typed `RegionInfo` encoder against the pin's own bytes.
    ///
    /// `fixtures/oracle/packet/RegionInfo.bin` was written by
    /// `cargo xtask oracle generate` from the libopenmetaverse revision named
    /// in `fixtures/oracle/manifest.json`, and
    /// `crates/ferroan-protocol/tests/oracle_fixtures.rs`
    /// `every_packet_matches_openmetaverse` already re-encodes it byte for
    /// byte through the generic body writer. That test cannot see the typed
    /// struct this row's builder produces, so this one decodes the capture
    /// into `msgs::RegionInfo`, encodes it again through the typed
    /// `encode_body`, and requires the same body bytes: the generated field
    /// order, the one-byte length prefixes and the empty `RegionInfo3`
    /// variable block all have to agree with the serializer the pin links.
    ///
    /// What it does not prove is which value goes in which field. That is the
    /// mapping `RegionInfoModel::packet` writes, and the tests above pin it
    /// per field against the C# lines in this file's header.
    /// [`the_packet_carries_the_args_the_pin_hands_the_client`] is the oracle
    /// half: it runs the pin's own `HandleRegionInfoRequest` over the recorded
    /// args and compares this builder's packet to them, which is what
    /// [docs/found/Q616a.md](../../../docs/found/Q616a.md) asked for.
    #[test]
    fn the_typed_encoder_reproduces_the_pin_built_packet() {
        use ferroan_protocol::{Msg, MsgId, parse_packet};
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/oracle/packet/RegionInfo.bin"
        );
        let bytes = std::fs::read(path).unwrap();
        let packet = parse_packet(&bytes).unwrap();
        // The template's own facts, read back off the capture.
        assert_eq!(packet.id, <msgs::RegionInfo as Msg>::ID);
        assert_eq!(packet.id, MsgId::Low(142));
        assert_ne!(
            packet.flags & ferroan_protocol::PacketFlags::RELIABLE,
            0,
            "OutPacket on the task category is reliable"
        );
        // The capture is plain-coded although the template marks 142
        // `Zerocoded`. The fixture generator zero-codes only "when the
        // template says so and the coded form is not larger"
        // (`fixtures/oracle/README.md`), and this datagram's flags are 64,
        // `RELIABLE` alone, exactly as `fixtures/oracle/manifest.json`
        // records. Ferroan codes from the template through `encode_payload`,
        // as it does for every message, and
        // `crates/ferroan-protocol/tests/oracle_fixtures.rs`
        // `every_packet_matches_openmetaverse` is what proves the datagram
        // byte for byte with the capture's own coding kept. This test
        // therefore compares the body, which the coding does not touch.
        assert_eq!(
            packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
            0,
            "the generator left this capture plain-coded"
        );
        assert_eq!(bytes.len(), 126, "the manifest's recorded length");
        // The typed decode, then the typed encode of the same message.
        let decoded = msgs::RegionInfo::decode(&packet.body).unwrap();
        let mut writer = ferroan_protocol::Writer::new();
        decoded.encode_body(&mut writer);
        assert_eq!(writer.buf, packet.body, "the typed body is the capture's");
        // The capture samples the variable block, so it carries entries; the
        // builder must not. `SendRegionInfoToEstateMenu` sets
        // `HasVariableBlocks = true` and `RegionInfo3 =
        // Array.Empty<RegionInfo3Block>()` (6667, 6674), which the generated
        // encoder writes as a zero count, and `ProductSKU` is
        // `Utils.EmptyBytes` (6664).
        let built = RegionInfoModel::default().packet(Uuid::nil(), Uuid::nil());
        assert!(
            built.region_info3.is_empty(),
            "Array.Empty<RegionInfo3Block>"
        );
        assert!(
            built.region_info2.product_sku.is_empty(),
            "Utils.EmptyBytes"
        );
        assert_eq!(built.omitted_trailing_blocks, 0);
        let mut built_writer = ferroan_protocol::Writer::new();
        built.encode_body(&mut built_writer);
        // Not merely non-empty: the built body reads back as the same message,
        // and `RegionInfo3` is the trailing block, so the zero count
        // `Array.Empty` writes is the body's last byte. A builder that left
        // the field unwritten, or that set `omitted_trailing_blocks`, would
        // drop that byte and fail here.
        let reread = msgs::RegionInfo::decode(&built_writer.buf).unwrap();
        assert_eq!(reread, built, "the built body round-trips");
        assert!(reread.region_info3.is_empty());
        assert_eq!(
            built_writer.buf.last().copied(),
            Some(0),
            "the empty variable block writes its zero count last"
        );
    }

    /// The args the pin's own `HandleRegionInfoRequest` handed the client, as
    /// `fixtures/region-write/cases/request.txt` records them (Q714).
    #[derive(Debug, PartialEq)]
    struct RecordedArgs {
        calls: i32,
        other: String,
        billable_factor: f32,
        estate_id: u32,
        max_agents: i32,
        object_bonus_factor: f32,
        parent_estate_id: u32,
        price_per_meter: i32,
        redirect_grid_x: i32,
        redirect_grid_y: i32,
        region_flags: u32,
        sim_access: u8,
        sun_hour: f32,
        terrain_lower_limit: f32,
        terrain_raise_limit: f32,
        use_estate_sun: bool,
        water_height: f32,
        sim_name: String,
        region_type: String,
        agent_capacity: i32,
        objects_capacity: i32,
        sim_bytes: String,
        product_bytes: String,
    }

    /// Every `request` row of the fixture, keyed by its name.
    ///
    /// The row's right half is space-separated `key=value` tokens, which holds
    /// because the oracle's two strings carry none: `simName` is the test
    /// scene's region name and `regionType` is empty on every row. A seed that
    /// put a space in either would split here, and the parse below would fail
    /// on the missing key rather than read the wrong value.
    fn recorded_request_args() -> Vec<(String, RecordedArgs)> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/region-write/cases/request.txt"
        );
        let text = std::fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("cannot read {path}: {error}"));
        text.lines()
            .filter_map(|line| {
                let rest = line.strip_prefix("request ")?;
                let (name, tail) = rest.split_once(" -> ")?;
                let mut args = RecordedArgs {
                    calls: 0,
                    other: String::new(),
                    billable_factor: 0.0,
                    estate_id: 0,
                    max_agents: 0,
                    object_bonus_factor: 0.0,
                    parent_estate_id: 0,
                    price_per_meter: 0,
                    redirect_grid_x: 0,
                    redirect_grid_y: 0,
                    region_flags: 0,
                    sim_access: 0,
                    sun_hour: 0.0,
                    terrain_lower_limit: 0.0,
                    terrain_raise_limit: 0.0,
                    use_estate_sun: false,
                    water_height: 0.0,
                    sim_name: String::new(),
                    region_type: String::new(),
                    agent_capacity: 0,
                    objects_capacity: 0,
                    sim_bytes: String::new(),
                    product_bytes: String::new(),
                };
                for token in tail.split(' ') {
                    let (key, value) = token.split_once('=')?;
                    match key {
                        "calls" => args.calls = value.parse().ok()?,
                        "other" => args.other = value.to_owned(),
                        "billable_factor" => args.billable_factor = value.parse().ok()?,
                        "estate_id" => args.estate_id = value.parse().ok()?,
                        "max_agents" => args.max_agents = value.parse().ok()?,
                        "object_bonus_factor" => args.object_bonus_factor = value.parse().ok()?,
                        "parent_estate_id" => args.parent_estate_id = value.parse().ok()?,
                        "price_per_meter" => args.price_per_meter = value.parse().ok()?,
                        "redirect_grid_x" => args.redirect_grid_x = value.parse().ok()?,
                        "redirect_grid_y" => args.redirect_grid_y = value.parse().ok()?,
                        "region_flags" => args.region_flags = value.parse().ok()?,
                        "sim_access" => args.sim_access = value.parse().ok()?,
                        "sun_hour" => args.sun_hour = value.parse().ok()?,
                        "terrain_lower_limit" => args.terrain_lower_limit = value.parse().ok()?,
                        "terrain_raise_limit" => args.terrain_raise_limit = value.parse().ok()?,
                        "use_estate_sun" => args.use_estate_sun = value == "True",
                        "water_height" => args.water_height = value.parse().ok()?,
                        "sim_name" => args.sim_name = value.to_owned(),
                        "region_type" => args.region_type = value.to_owned(),
                        "agent_capacity" => args.agent_capacity = value.parse().ok()?,
                        "objects_capacity" => args.objects_capacity = value.parse().ok()?,
                        "sim_bytes" => args.sim_bytes = value.to_owned(),
                        "product_bytes" => args.product_bytes = value.to_owned(),
                        other => panic!("the fixture row {name} carries an unknown key {other}"),
                    };
                }
                Some((name.to_owned(), args))
            })
            .collect()
    }

    /// The model Ferroan holds for the scene the oracle seeded under `row`.
    ///
    /// Every row but the two combined ones and `estate-fixed_sun` flips
    /// exactly one field from the C# fresh defaults, which is what
    /// [`RegionInfoModel::default`] already is apart from the test scene's
    /// region name. `estate-fixed_sun` is vacuous by the pin's own
    /// construction: `EstateSettings.FixedSun`'s setter hard-codes
    /// `m_FixedSun = false` (`EstateSettings.cs` 126-131), so the seed cannot
    /// make the field true, and the condition commented out of
    /// `GetRegionFlags` at 165-166 reads
    /// `Scene.RegionInfo.RegionSettings.FixedSun` (`RegionSettings.cs`
    /// 397-401), whose getter always answers false. Its word therefore
    /// carries no `SunFixed` bit exactly as `fresh`'s does, and the default
    /// model is the right one.
    fn seeded_model(row: &str) -> RegionInfoModel {
        let mut model = RegionInfoModel {
            sim_name: "WriteFixture".to_owned(),
            ..Default::default()
        };
        let settings = &mut model.settings;
        let estate = &mut model.estate;
        match row {
            "fresh" | "estate-fixed_sun" => {}
            "settings-allow_damage" => settings.allow_damage = true,
            "settings-block_terraform" => settings.block_terraform = true,
            "settings-allow_land_resell_false" => settings.allow_land_resell = false,
            "settings-disable_collisions" => settings.disable_collisions = true,
            "settings-disable_scripts" => settings.disable_scripts = true,
            "settings-disable_physics" => settings.disable_physics = true,
            "settings-block_fly" => settings.block_fly = true,
            "settings-restrict_pushing" => settings.restrict_pushing = true,
            "settings-allow_land_join_divide_false" => settings.allow_land_join_divide = false,
            "settings-block_show_in_search" => settings.block_show_in_search = true,
            "settings-god_block_search" => settings.god_block_search = true,
            "settings-casino" => settings.casino = true,
            "settings-sandbox" => settings.sandbox = true,
            "settings-agent_limit_77" => settings.agent_limit = 77,
            "settings-object_bonus_2.5" => settings.object_bonus = 2.5,
            "settings-maturity_2" => settings.maturity = 2,
            "settings-water_height_33.5" => settings.water_height = 33.5,
            "settings-terrain_raise_limit_55" => settings.terrain_raise_limit = 55.0,
            "settings-terrain_lower_limit_-40" => settings.terrain_lower_limit = -40.0,
            "estate-estate_id_120" => estate.estate_id = 120,
            "estate-parent_estate_id_7" => estate.parent_estate_id = 7,
            "estate-price_per_meter_3" => estate.price_per_meter = 3,
            "estate-redirect_grid_x_5" => estate.redirect_grid_x = 5,
            "estate-redirect_grid_y_-6" => estate.redirect_grid_y = -6,
            "estate-billable_factor_1.25" => estate.billable_factor = 1.25,
            "estate-allow_voice_false" => estate.allow_voice = false,
            "estate-allow_landmark_false" => estate.allow_landmark = false,
            "estate-allow_set_home_false" => estate.allow_set_home = false,
            "estate-block_dwell" => estate.block_dwell = true,
            "estate-reset_home_on_teleport" => estate.reset_home_on_teleport = true,
            "estate-allow_environment_override" => estate.allow_environment_override = true,
            "boundary-agent_limit_300" => settings.agent_limit = 300,
            "boundary-agent_limit_negative" => settings.agent_limit = -5,
            "boundary-agent_limit_255" => settings.agent_limit = 255,
            "boundary-maturity_-1" => settings.maturity = -1,
            "boundary-maturity_0" => settings.maturity = 0,
            "boundary-maturity_13" => settings.maturity = 13,
            "boundary-maturity_14" => settings.maturity = 14,
            "boundary-maturity_21" => settings.maturity = 21,
            "boundary-maturity_22" => settings.maturity = 22,
            "boundary-maturity_100" => settings.maturity = 100,
            "boundary-object_bonus_negative" => settings.object_bonus = -1.5,
            "boundary-water_height_zero" => settings.water_height = 0.0,
            "capacity-agent_capacity_250" => model.agent_capacity = 250,
            "capacity-agent_capacity_negative" => model.agent_capacity = -1,
            "flags-all_nineteen_set" => {
                settings.allow_damage = true;
                settings.block_terraform = true;
                settings.allow_land_resell = false;
                settings.disable_collisions = true;
                settings.disable_scripts = true;
                settings.disable_physics = true;
                settings.block_fly = true;
                settings.restrict_pushing = true;
                settings.allow_land_join_divide = true;
                settings.block_show_in_search = true;
                settings.god_block_search = true;
                settings.casino = true;
                settings.sandbox = true;
                estate.block_dwell = true;
                estate.reset_home_on_teleport = true;
                estate.allow_environment_override = true;
            }
            "every_field_distinct" => {
                settings.allow_damage = true;
                settings.block_terraform = true;
                settings.disable_collisions = true;
                settings.disable_scripts = true;
                settings.disable_physics = true;
                settings.block_fly = true;
                settings.restrict_pushing = true;
                settings.block_show_in_search = true;
                settings.god_block_search = true;
                settings.casino = true;
                settings.sandbox = true;
                settings.agent_limit = 77;
                settings.object_bonus = 2.5;
                settings.maturity = 2;
                settings.water_height = 33.5;
                settings.terrain_raise_limit = 55.0;
                settings.terrain_lower_limit = -40.0;
                estate.estate_id = 120;
                estate.parent_estate_id = 7;
                estate.price_per_meter = 3;
                estate.redirect_grid_x = 5;
                estate.redirect_grid_y = -6;
                estate.billable_factor = 1.25;
            }
            other => panic!("the fixture names a row {other} this table does not seed"),
        }
        model
    }

    /// The Region tab's read against the pin's own arguments (Q714).
    ///
    /// Every `request` row of `fixtures/region-write/cases/request.txt` is
    /// the pinned `EstateManagementModule.HandleRegionInfoRequest`
    /// (`EstateManagementModule.cs` 1894-1920) run over a scene the oracle
    /// seeds, with a dispatch proxy standing in for the viewer so the
    /// `RegionInfoForEstateMenuArgs` the pin built are recorded rather than
    /// sent. Those args are what `LLClientView.SendRegionInfoToEstateMenu`
    /// (6635-6677) turns into the packet, so this test builds the model
    /// Ferroan holds for the same seed, calls [`RegionInfoModel::packet`], and
    /// compares every field through that mapping.
    ///
    /// This closes the gap [docs/found/Q616a.md](../../../docs/found/Q616a.md)
    /// records. The packet's *encoding* was already pinned, by
    /// `fixtures/oracle/packet/RegionInfo.bin` and the test above; what no
    /// oracle had run was the pin's code saying which setting feeds which
    /// field. The two text fields are compared against the bytes the pin's own
    /// conversions wrote — `Utils.StringToBytes` at 6656 and
    /// `Util.StringToBytes256` at 6663, recorded as hex by the oracle — and not
    /// against Ferroan's `text_field` applied to the pin's string, which would
    /// be this side's cut measuring this side's cut.
    /// [`the_text_fields_are_cut_like_stringtobytes`] still pins the cut's rule
    /// on its own; this test no longer rests on it.
    ///
    /// The bijection is the guard against a vacuous run, and it is enforced by
    /// name rather than by length: the recorded names must be unique, every row
    /// in [`seeded_model`]'s table must be recorded, and every recorded row
    /// must be in that table. Counting the two lists would not do it.
    /// `recorded_request_args` drops a line it cannot parse, and a fixture
    /// could carry two rows under one name, so equal counts could let a
    /// duplicated row stand in for a table entry that is never asserted while
    /// the test still reported a full run.
    #[test]
    fn the_packet_carries_the_args_the_pin_hands_the_client() {
        let recorded = recorded_request_args();
        assert!(!recorded.is_empty(), "the fixture recorded no request row");
        let seeded: Vec<&str> = [
            "fresh",
            "settings-allow_damage",
            "settings-block_terraform",
            "settings-allow_land_resell_false",
            "settings-disable_collisions",
            "settings-disable_scripts",
            "settings-disable_physics",
            "settings-block_fly",
            "settings-restrict_pushing",
            "settings-allow_land_join_divide_false",
            "settings-block_show_in_search",
            "settings-god_block_search",
            "settings-casino",
            "settings-sandbox",
            "settings-agent_limit_77",
            "settings-object_bonus_2.5",
            "settings-maturity_2",
            "settings-water_height_33.5",
            "settings-terrain_raise_limit_55",
            "settings-terrain_lower_limit_-40",
            "estate-estate_id_120",
            "estate-parent_estate_id_7",
            "estate-price_per_meter_3",
            "estate-redirect_grid_x_5",
            "estate-redirect_grid_y_-6",
            "estate-billable_factor_1.25",
            "estate-allow_voice_false",
            "estate-allow_landmark_false",
            "estate-allow_set_home_false",
            "estate-block_dwell",
            "estate-reset_home_on_teleport",
            "estate-allow_environment_override",
            "estate-fixed_sun",
            "boundary-agent_limit_300",
            "boundary-agent_limit_negative",
            "boundary-agent_limit_255",
            "boundary-maturity_-1",
            "boundary-maturity_0",
            "boundary-maturity_13",
            "boundary-maturity_14",
            "boundary-maturity_21",
            "boundary-maturity_22",
            "boundary-maturity_100",
            "boundary-object_bonus_negative",
            "boundary-water_height_zero",
            "capacity-agent_capacity_250",
            "capacity-agent_capacity_negative",
            "flags-all_nineteen_set",
            "every_field_distinct",
        ]
        .to_vec();
        // The bijection by name, not by length. `recorded_request_args` drops
        // any line it cannot parse, and a fixture could carry two rows under
        // one name, so equal counts alone would let a duplicated row stand in
        // for a table entry that is never asserted: the two counts could agree
        // while a seeded row went completely unasserted. Three assertions
        // close it, and together they force the two lists to hold the same
        // names once each — the recorded names are unique, every seeded name
        // is recorded, and the loop below panics on a recorded name the table
        // omits.
        let mut names: Vec<&str> = recorded.iter().map(|(name, _)| name.as_str()).collect();
        let unique = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names.len(),
            unique,
            "the fixture records one row name twice, so a count alone proves nothing"
        );
        for name in &seeded {
            assert!(
                recorded.iter().any(|(recorded, _)| recorded == name),
                "the table seeds {name}, which the fixture does not record"
            );
        }

        for (name, args) in &recorded {
            let row = seeded
                .iter()
                .find(|candidate| *candidate == name)
                .unwrap_or_else(|| panic!("the fixture records {name}, which the table omits"));
            let model = seeded_model(row);
            let packet = model.packet(Uuid::from_u128(9), Uuid::nil());
            assert_mapping(name, args, &packet);
        }
    }

    /// The pin's own bytes as the fixture records them: lowercase hex, and `-`
    /// for the empty field, which is what `Utils.StringToBytes` answers for an
    /// empty string and what `RegionInfo.SimName` and `RegionInfo2.ProductName`
    /// then carry as no bytes at all.
    fn recorded_bytes(hex: &str) -> Vec<u8> {
        if hex == "-" {
            return Vec::new();
        }
        assert!(
            hex.len().is_multiple_of(2),
            "the fixture's hex has a half byte: {hex:?}"
        );
        (0..hex.len() / 2)
            .map(|index| {
                u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap_or_else(|error| {
                    panic!("the fixture's hex {hex:?} is not bytes: {error}")
                })
            })
            .collect()
    }

    /// `SendRegionInfoToEstateMenu` (6641-6665) field by field, with the
    /// three unchecked casts the pin makes on the way.
    fn assert_mapping(name: &str, args: &RecordedArgs, packet: &msgs::RegionInfo) {
        let (info, info2) = (&packet.region_info, &packet.region_info2);
        assert_eq!(
            info.billable_factor, args.billable_factor,
            "{name}: BillableFactor"
        );
        assert_eq!(info.estate_id, args.estate_id, "{name}: EstateID");
        // 6643 `(byte)args.maxAgents` and 6662 `(uint)args.maxAgents`, both
        // unchecked: 300 sends the byte 44 and -5 sends 251, while the 32-bit
        // field keeps the two's-complement word.
        assert_eq!(info.max_agents, args.max_agents as u8, "{name}: MaxAgents");
        assert_eq!(
            info2.max_agents32, args.max_agents as u32,
            "{name}: MaxAgents32"
        );
        assert_eq!(
            info.object_bonus_factor, args.object_bonus_factor,
            "{name}: ObjectBonusFactor"
        );
        assert_eq!(
            info.parent_estate_id, args.parent_estate_id,
            "{name}: ParentEstateID"
        );
        assert_eq!(
            info.price_per_meter, args.price_per_meter,
            "{name}: PricePerMeter"
        );
        assert_eq!(
            info.redirect_grid_x, args.redirect_grid_x,
            "{name}: RedirectGridX"
        );
        assert_eq!(
            info.redirect_grid_y, args.redirect_grid_y,
            "{name}: RedirectGridY"
        );
        assert_eq!(info.region_flags, args.region_flags, "{name}: RegionFlags");
        assert_eq!(info.sim_access, args.sim_access, "{name}: SimAccess");
        assert_eq!(info.sun_hour, args.sun_hour, "{name}: SunHour");
        assert_eq!(
            info.terrain_lower_limit, args.terrain_lower_limit,
            "{name}: TerrainLowerLimit"
        );
        assert_eq!(
            info.terrain_raise_limit, args.terrain_raise_limit,
            "{name}: TerrainRaiseLimit"
        );
        // 1911 puts the literal `false` in the args and 6654 copies it, so
        // neither side ever reads `RegionSettings.UseEstateSun`, which
        // defaults to true.
        assert!(
            !args.use_estate_sun,
            "{name}: the args carry the literal at 1911"
        );
        assert!(!info.use_estate_sun, "{name}: UseEstateSun");
        assert_eq!(info.water_height, args.water_height, "{name}: WaterHeight");
        // 6656 `Utils.StringToBytes` and 6663 `Util.StringToBytes256`, as the
        // bytes the pin's own calls wrote rather than as Ferroan's cut of the
        // pin's string. `-` is the empty field, which both sides write as no
        // bytes at all.
        assert_eq!(
            info.sim_name,
            recorded_bytes(&args.sim_bytes),
            "{name}: SimName"
        );
        assert_eq!(
            info2.product_name,
            recorded_bytes(&args.product_bytes),
            "{name}: ProductName"
        );
        // 6660-6661 `(uint)args.AgentCapacity` and `(uint)args.ObjectsCapacity`.
        assert_eq!(
            info2.hard_max_agents, args.agent_capacity as u32,
            "{name}: HardMaxAgents"
        );
        assert_eq!(
            info2.hard_max_objects, args.objects_capacity as u32,
            "{name}: HardMaxObjects"
        );
        // The handler reaches exactly one member of the client, once.
        assert_eq!(args.calls, 1, "{name}: one call per request");
        assert_eq!(args.other, "-", "{name}: no other client member is touched");
    }

    /// A [`RegionInfoWrite`] lands field by field on the live model: every
    /// `Some` moves its field, fields the write does not name keep their
    /// values, and a default write moves nothing. Each field assignment in
    /// `apply` is load-bearing: dropping one line fails one assertion here.
    /// The row half, [`RegionInfoSettings::apply_row`], is covered end to
    /// end where ferroan-region stores the post-write model and reads the row
    /// back — a row cannot be built in memory; every one comes from a store
    /// read.
    #[test]
    fn a_write_moves_every_some_field_and_leaves_none_alone() {
        let full = RegionInfoWrite {
            block_terraform: Some(true),
            block_fly: Some(true),
            allow_damage: Some(true),
            allow_land_resell: Some(true),
            restrict_pushing: Some(true),
            allow_land_join_divide: Some(true),
            block_show_in_search: Some(true),
            agent_limit: Some(12),
            object_bonus: Some(2.5),
            maturity: Some(1),
        };
        let mut settings = RegionInfoSettings::default();
        full.apply(&mut settings);
        assert!(settings.block_terraform);
        assert!(settings.block_fly);
        assert!(settings.allow_damage);
        assert!(settings.allow_land_resell);
        assert!(settings.restrict_pushing);
        assert!(settings.allow_land_join_divide);
        assert!(settings.block_show_in_search);
        assert_eq!(settings.agent_limit, 12);
        assert_eq!(settings.object_bonus, 2.5);
        assert_eq!(settings.maturity, 1);
        // Fields the write does not name keep their defaults.
        assert!(!settings.disable_collisions);
        assert!(!settings.disable_scripts);
        assert!(!settings.disable_physics);

        // A default write moves nothing.
        let none = RegionInfoWrite::default();
        let mut settings = RegionInfoSettings {
            block_terraform: true,
            agent_limit: 7,
            object_bonus: 1.5,
            maturity: 2,
            ..Default::default()
        };
        let before = settings.clone();
        none.apply(&mut settings);
        assert_eq!(settings, before);
    }

    /// The oracle's water seed: `WaterSeed` in `tools/region-write-oracle`.
    /// Water 21.5, raise 111.5 and lower −111.5 — the two limits outside the
    /// method's 0-to-100 and −100-to-0 ranges (`EstateManagementModule.cs`
    /// 730–732) and inside the properties' own (`RegionSettings.cs` 346, 353,
    /// 360), so a refusal shows all three untouched and a write shows the
    /// method's clamp rather than the property's.
    fn water_seed() -> RegionInfoSettings {
        RegionInfoSettings {
            water_height: 21.5,
            terrain_raise_limit: 111.5,
            terrain_lower_limit: -111.5,
            ..Default::default()
        }
    }

    /// One `water260 set` row: the three arguments, the seed, and the three
    /// fields the write leaves. `physics` is 747's first half and every row
    /// here changes the water, so the second half is true and `SetWaterLevel`
    /// runs whenever physics is on.
    fn water_row(
        water: f32,
        raise: f32,
        lower: f32,
        physics: bool,
    ) -> (WaterApplied, RegionInfoSettings) {
        let mut settings = water_seed();
        let applied = WaterWrite {
            water_height: water,
            terrain_raise_limit: raise,
            terrain_lower_limit: lower,
        }
        .apply(&mut settings, physics);
        (applied, settings)
    }

    /// `SetRegionTerrainSettings`'s clamps and assignments (Q622,
    /// `EstateManagementModule.cs` 730–732, 736, 739, 740), against the
    /// fixture's `water260 set` rows. Every row starts from [`water_seed`], so
    /// a field the write did not move still shows the seed.
    #[test]
    fn the_water_write_clamps_and_moves_the_model() {
        let done = |applied: WaterApplied| match applied {
            WaterApplied::Done(done) => done,
            WaterApplied::Refused => panic!("the row's arguments are finite"),
        };

        // 730–732: inside every range, so all three land as given.
        let (applied, settings) = water_row(20.0, 50.0, -50.0, true);
        let done = done(applied);
        assert_eq!(settings.water_height, 20.0);
        assert_eq!(settings.terrain_raise_limit, 50.0);
        assert_eq!(settings.terrain_lower_limit, -50.0);
        assert_eq!(done.last_water_height, 21.5, "734 reads the stored height");
        assert!(done.water_level, "physics is on and the height changed");

        // The method's 100 m, not the property's 8000 m: a write past the
        // panel's maximum is clamped by 730 before the setter ever sees it, so
        // `water260 set water_past_property_max` lands on 100 and not 8000.
        for water in [100.00001f32, 250.0, 9000.0, f32::MAX] {
            let (_, settings) = water_row(water, 50.0, -50.0, true);
            assert_eq!(
                settings.water_height, 100.0,
                "{water} clamps to the panel maximum"
            );
        }
        let (_, settings) = water_row(-50.0, 50.0, -50.0, true);
        assert_eq!(settings.water_height, 0.0, "below the panel minimum");

        // 731: raise 0 to 100. 732: lower −100 to 0.
        for raise in [100.00001f32, 250.0, f32::MAX] {
            let (_, settings) = water_row(20.0, raise, -50.0, true);
            assert_eq!(settings.terrain_raise_limit, 100.0, "{raise} clamps to 100");
        }
        for raise in [-0.5f32, -50.0] {
            let (_, settings) = water_row(20.0, raise, -50.0, true);
            assert_eq!(settings.terrain_raise_limit, 0.0, "{raise} clamps to 0");
        }
        for lower in [-100.00001f32, -250.0, f32::MIN] {
            let (_, settings) = water_row(20.0, 50.0, lower, true);
            assert_eq!(
                settings.terrain_lower_limit, -100.0,
                "{lower} clamps to -100"
            );
        }
        for lower in [0.5f32, 50.0] {
            let (_, settings) = water_row(20.0, 50.0, lower, true);
            assert_eq!(settings.terrain_lower_limit, 0.0, "{lower} clamps to 0");
        }

        // The bounds themselves, and the bounds of the *properties*, which are
        // wider: 200 and −200 are reachable from a stored row but never from
        // this method, so no row here can show them.
        let (_, settings) = water_row(100.0, 100.0, -100.0, true);
        assert_eq!(settings.water_height, 100.0);
        assert_eq!(settings.terrain_raise_limit, 100.0);
        assert_eq!(settings.terrain_lower_limit, -100.0);

        // 731–732 clamp each argument on its own and nothing compares the two,
        // so a packet can ask for a raise below the lower limit. The pin has no
        // answer to it that a row can show: 731 forces the raise to 0 or above
        // and 732 forces the lower limit to 0 or below, so the two can never
        // cross on the way in. `water260 set raise_below_lower` asks for
        // (20, 10, 5) and the pin stores a raise of 10 and a lower limit of 0 —
        // 732's clamp of the 5, not a comparison with the raise.
        let (_, settings) = water_row(20.0, 10.0, 5.0, true);
        assert_eq!(settings.terrain_raise_limit, 10.0);
        assert_eq!(settings.terrain_lower_limit, 0.0, "732 clamps 5 to 0");

        // A field the write does not name keeps the seed's value: the three it
        // moves are the whole of 736, 739 and 740.
        let mut settings = water_seed();
        settings.maturity = 2;
        settings.agent_limit = 12;
        WaterWrite {
            water_height: 20.0,
            terrain_raise_limit: 50.0,
            terrain_lower_limit: -50.0,
        }
        .apply(&mut settings, true);
        assert_eq!(settings.maturity, 2);
        assert_eq!(settings.agent_limit, 12);
        assert!(!settings.allow_damage);
    }

    /// 728–729: a value that is not a number returns before the first
    /// assignment, so the model, the level and the whole tail stay as they
    /// are. The fixture's `water260 set nan_water`, `nan_raise`, `nan_lower`,
    /// `infinite_water` and `negative_infinite_lower` rows are the pin's own
    /// answers, each showing the seed's three fields and an empty tail.
    ///
    /// A packet can produce all five: `Convert.ToSingle` takes the culture's
    /// `nan` symbol word and saturates past the `float` range, which the
    /// fixture's `terrain260 single` rows measure.
    #[test]
    fn a_water_value_that_is_not_a_number_returns_before_the_assignment() {
        for (water, raise, lower) in [
            (f32::NAN, 50.0, -50.0),
            (20.0, f32::NAN, -50.0),
            (20.0, 50.0, f32::NAN),
            (f32::INFINITY, 50.0, -50.0),
            (f32::NEG_INFINITY, 50.0, -50.0),
            (20.0, f32::INFINITY, -50.0),
            (20.0, 50.0, f32::NEG_INFINITY),
        ] {
            let mut settings = water_seed();
            let applied = WaterWrite {
                water_height: water,
                terrain_raise_limit: raise,
                terrain_lower_limit: lower,
            }
            .apply(&mut settings, true);
            assert!(
                matches!(applied, WaterApplied::Refused),
                "({water}, {raise}, {lower}) is not finite"
            );
            assert_eq!(settings, water_seed(), "and nothing was assigned");
        }
    }

    /// The two clamps rank a signed zero differently, and the fixture's three
    /// `negative_zero_*` rows measure both. `Math.Clamp` (730–732) compares
    /// with the operators, which call −0.0 equal to 0.0, so the method's own
    /// value keeps the sign — `negative_zero_water` records `setwater=[-0]`.
    /// The property's `Utils.Clamp` is `(value < max) ? (value > min ? value :
    /// min) : max`, and −0.0 is strictly inside neither bound when one of them
    /// is +0.0, so it falls out on that bound: the minimum for the water and
    /// raise limits and the maximum for the lower one. All three store +0.0.
    #[test]
    fn a_signed_zero_keeps_its_sign_through_the_method_and_loses_it_at_the_property() {
        let (applied, settings) = water_row(-0.0, -0.0, -0.0, true);
        let WaterApplied::Done(done) = applied else {
            panic!("−0.0 is finite");
        };
        assert_eq!(done.water_height, 0.0, "730 keeps the value at zero");
        assert!(done.water_height.is_sign_negative(), "and keeps its sign");
        assert!(
            settings.water_height.is_sign_positive(),
            "the WaterHeight setter's minimum is +0.0 (RegionSettings.cs 346)"
        );
        assert!(
            settings.terrain_raise_limit.is_sign_positive(),
            "the TerrainRaiseLimit setter's minimum is +0.0 (353)"
        );
        assert!(
            settings.terrain_lower_limit.is_sign_positive(),
            "the TerrainLowerLimit setter's maximum is +0.0 (360), so −0.0 \
             falls out on it and not on its own sign"
        );
    }

    /// 747–748: the gate, one row per half of it, against the fixture's
    /// `water260 physics` rows. `Scene.PhysicsScene != null` is always true
    /// here — the frame owns one physics worker for the life of the region —
    /// so the rows that can differ are physics on or off, and the height
    /// changed or not.
    #[test]
    fn the_water_level_moves_only_when_physics_is_on_and_the_height_changed() {
        // Physics on and the height changed: the level is pushed.
        let (_, settings) = water_row(30.0, 50.0, -50.0, true);
        assert_eq!(settings.water_height, 30.0);

        // Physics on and the height unchanged: 747's comparison is false, so
        // no `SetWaterLevel`, and the stored height is what it was.
        let (applied, settings) = water_row(21.5, 50.0, -50.0, true);
        let WaterApplied::Done(done) = applied else {
            panic!("the arguments are finite");
        };
        assert!(!done.water_level, "21.5 is the seed's own height");
        assert_eq!(settings.water_height, 21.5);

        // Physics off and the height changed: the model and the packet still
        // move — 736 assigns whatever the gate says — but the level does not
        // reach the physics scene.
        let (applied, settings) = water_row(30.0, 50.0, -50.0, false);
        let WaterApplied::Done(done) = applied else {
            panic!("the arguments are finite");
        };
        assert!(!done.water_level);
        assert_eq!(settings.water_height, 30.0);

        // The comparison is the pin's: a stored `double` against the method's
        // `float` widened, and `!=` on doubles calls −0.0 and +0.0 equal. A
        // seed of +0.0 written as −0.0 therefore changes nothing, which is the
        // fixture's `water260 physics on_zero_to_negative_zero` row.
        let mut settings = RegionInfoSettings {
            water_height: 0.0,
            ..Default::default()
        };
        let applied = WaterWrite {
            water_height: -0.0,
            terrain_raise_limit: 50.0,
            terrain_lower_limit: -50.0,
        }
        .apply(&mut settings, true);
        let WaterApplied::Done(done) = applied else {
            panic!("−0.0 is finite");
        };
        assert!(
            !done.water_level,
            "+0.0 and −0.0 are equal to the `!=` at 747"
        );
        assert_eq!(done.last_water_height, 0.0);

        // A zero height is a change like any other: the fixture's
        // `on_changed_to_zero` row pushes it.
        let (applied, _) = water_row(0.0, 50.0, -50.0, true);
        let WaterApplied::Done(done) = applied else {
            panic!("the arguments are finite");
        };
        assert!(done.water_level);
        assert_eq!(done.water_height, 0.0);
    }
}
