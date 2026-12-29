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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//     (Initialise, Name, AddRegion, RegionLoaded, StoreOnRegion,
//      ResetEnvironmentSettings, GetEnvironment, the three lookup forms
//      and the day-cycle getters 987-1133)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The environment module's gates, the stored row, the lookup and the
//! getters — `EnvironmentModule` (P5.80c, Q569c), the members the split
//! queued here and none of the consumers the later parts own.
//!
//! Ported: `Initialise` 76-92 (the cap gate), `Name` 98-101, `AddRegion`
//! 108-116 (folded — see below), `RegionLoaded` 118-205 (the four disable
//! gates recorded, the default day asset 151-170, the stored-row load and the
//! WindLight-array migration 172-203, and the clock reset at 205),
//! `StoreOnRegion` 222-248, the store half of `ResetEnvironmentSettings`
//! 250-257, the three lookup overloads 987-994, 997-1004 and 1007-1010, the
//! getters 1013-1132 and the light-share members Q569d lands —
//! `FromLightShare` 318-328, `ToLightShare` 330-348, `GetDefaultAssetData`
//! 809-844, `GetDefaultAsset` 846-855 and `MakeLightShareData` 857-906, the
//! block writer in [`crate::light_share`].
//!
//! Not ported, and why: `Close` 94-96 is empty; `ReplaceableInterface`
//! 103-106 answers null and is a C# reflection concept with no Rust
//! counterpart; `RemoveRegion` 212-218 does one thing — the `OnRegisterCaps`
//! removal at 217 — which is Q569f's with the attachment at 207;
//! `WindlightRefresh` 259-288 and `WindlightRefreshForced` 290-316 are
//! Q569d's and run in the frame's walk
//! (`frame/scene_capability_light_share.rs`), not here; `SendLightShare`
//! 908-914 rides that walk's packet; `UpdateEnvTime` 931-939,
//! `UpdateClientsSunTime` 941-984 and the parcel-entry handler
//! `OnAvatarEnteringNewParcel` 916-929 are Q569e's and run on the frame
//! thread (`frame/scene_viewer_time.rs`), the gate half of `UpdateEnvTime`
//! living here on the field it reads; `OnRegisterCaps` 352 and the cap
//! handlers 358-807 are Q569f's. Of the `RegionLoaded` tail's four, Q569e
//! wires 208 and 209: 208 as the frame tick's own call to
//! `Scene::update_env_time` — 206's inline `UpdateEnvTime()` needs no second
//! caller for the walk, because at region load `GetNumberOfClients()` is 0 and
//! the walk returns at 943-944, and the 205 reset above is what makes the first
//! tick's gate fire; what 206 does besides the walk is leave the clock at the
//! load instant rather than 0, and `docs/found/Q569e.md` records what that
//! costs in both directions — and 209 from the parcel crossing
//! `note_parcel_crossings` detects.
//! 207 is Q569f's with the registration it binds, and an attachment whose
//! handler a later or parallel part supplies can only compile here against a
//! stub reply the pin does not have.
//!
//! `AddRegion` 108-116 registers the module interface and attaches the scene
//! and the region id; Ferroan has no module registry to register into and the
//! module is built per region with the id and the name it would have read, so
//! the registration half is structural — like the four disable gates — and
//! the attachment half is the constructor. `Enabled` 54 gates the entry
//! points the pin guards: `RegionLoaded` 120 and `ResetEnvironmentSettings`
//! 252. `StoreOnRegion` 222 guards on nothing — its cap-handler callers are
//! reachable only through the registration `RegionLoaded` wired — so this
//! port guards on nothing either.
//!
//! `m_DefaultEnv` 60 is `static` in C#: one load serves every region of the
//! process, and a second region's `RegionLoaded` reuses the first's default
//! without asking the asset service again. Ferroan runs one region per
//! process, so the field is an instance field; the oracle's `load-static-reuse`
//! case runs `RegionLoaded` twice and records that the second run asks the
//! asset service nothing.
//!
//! The lookups read the parcel cell at lookup time. The pin parses each
//! parcel's `environment` column once, when the land loads
//! (`SQLiteSimulationData.cs` 2094, `MySQLSimulationData.cs` 1545 and
//! `PGSQLSimulationData.cs` 1246, each through `FromOSDString` with a
//! catch-all to null), and `LandData.Environment` keeps the parsed object;
//! Ferroan's `Parcel` keeps the cell's text, so [`Self::get_environment_at`]
//! parses with the same `FromOSDString` the pin's load used and the same
//! answer follows — a cell the pin's load could not parse left
//! `LandData.Environment` null and falls through here exactly as the parse's
//! `None` does. The cost is the parse per lookup instead of per land load;
//! the cell is bounded by `region.parcel-bytes` before it is stored, and the
//! 2.5 s delivery (Q569e) and the stage-2 sun rows (Q461) are the callers
//! that may want a retained parse. The delivery is one of them now: it parses
//! the cell of every root presence it reaches, once per 2.5 s, so the walk's
//! cost is the viewer count — bounded by the region's agent capacity, the same
//! number the `RegionInfo` packet answers as `HardMaxAgents` — times one parse
//! of a cell `region.parcel-bytes` already bounds. `docs/found/Q569c.md`
//! records this.
//!
//! The log lines keep the pin's text except where the pin interpolates a
//! .NET exception message (194, 246): the port's failures carry no message,
//! and 246's store failure logs the [`EnvironmentError`]'s own text. The
//! decode warning's trailing space at 166 is the pin's.

use std::borrow::Cow;
use std::future::Future;

use ferroan_db::Pool;
use uuid::Uuid;

use crate::environment::{
    EnvironmentError, Osd, deserialize_asset, deserialize_document, load_region_environment,
    osd_to_llsd,
};
use crate::light_share::{RegionLightShareData, light_share_block};
use crate::parcels::ParcelMap;
use crate::sky::SkyData;
use crate::viewer_environment::{DayCycle, TrackEntry, ViewerEnvironment};
use crate::water::WaterData;

/// `m_defaultDayAssetID` and `m_defaultDayAssetUUID` (64-65): the default
/// day cycle, "More Daylight", the 3/1 day-to-night ratio. The commented-out
/// id at 62 (`...a91`) is the 1/1 ratio and is not read.
pub const DEFAULT_DAY_ASSET: Uuid = Uuid::from_bytes([
    0x56, 0x46, 0xd3, 0x9e, 0xd3, 0xd7, 0x6a, 0xff, 0xed, 0x71, 0x30, 0xfc, 0x87, 0xd6, 0x4a, 0x92,
]);

/// `m_defaultSkyAssetUUID` (67). Read at 850 by `GetDefaultAsset` (846-855),
/// whose caller is `InventoryAccessModule.cs` 232; the light-share block
/// 809-915 that owns both is Q569d's. Ported here because the field
/// inventory (64-69) is this part's and the constant belongs beside the day
/// asset it stands with; the oracle's head carries the pin's value read
/// through reflection, and the replay compares this transcription against it.
pub const DEFAULT_SKY_ASSET: Uuid = Uuid::from_bytes([
    0x3a, 0xe2, 0x39, 0x78, 0xac, 0x82, 0xbc, 0xf3, 0xa9, 0xcb, 0xba, 0x6e, 0x52, 0xdc, 0xb9, 0xad,
]);

/// `m_defaultWaterAssetUUID` (69). Read at 851 by the same `GetDefaultAsset`,
/// and pinned the same way.
pub const DEFAULT_WATER_ASSET: Uuid = Uuid::from_bytes([
    0x59, 0xd1, 0xa8, 0x51, 0x47, 0xe7, 0x0e, 0x5f, 0x1e, 0xd7, 0x6b, 0x71, 0x51, 0x54, 0xf4, 0x1a,
]);

/// `Name` (98-101): the module's name, which the log lines interpolate.
pub const NAME: &str = "EnvironmentModule";

/// `EnvironmentModule` (48): one region's environment module state.
///
/// The four dependency fields 55-58 (`m_estateModule`, `m_eventQueue`,
/// `m_assetService`, `m_landChannel`) have no counterpart: Ferroan has no
/// module registry for them to come from and compiles the event queue, the
/// asset backend, the parcel lookup and the estate row in, so
/// [`EnvironmentModule::region_loaded`] records the four disable gates as
/// structurally satisfied rather than checking them. The asset the default
/// day asset is fetched through is the caller's — the region's asset client,
/// bounded by `asset.remote-body` — handed to [`Self::region_loaded`].
#[derive(Clone, Debug)]
pub struct EnvironmentModule {
    /// `m_scene.Name`, kept for the log lines 166, 183, 194 and 246.
    name: String,
    /// `regionID` (53), from `AddRegion` 115.
    region: Uuid,
    /// `Enabled` (54), set by `Initialise` 89.
    enabled: bool,
    /// `m_DefaultEnv` (60) after the `??=` at 170: `None` before
    /// `RegionLoaded` resolves it, never `None` after.
    default_env: Option<ViewerEnvironment>,
    /// `scene.RegionEnvironment` (Scene.cs 2298-2307): the stored row.
    region_env: Option<ViewerEnvironment>,
    /// `m_regionEnvVersion` (71).
    region_env_version: i32,
    /// `m_framets` (73): the clock the 2.5 s gate reads at 934 and writes at
    /// 937, through [`EnvironmentModule::advance_framets`]. Reset by
    /// `RegionLoaded` 205 and by a `StoreOnRegion` that completed (241).
    framets: f64,
}

impl EnvironmentModule {
    /// The field initializers (52-54, 60, 71, 73): disabled, no row, the
    /// version at -1, the clock at 0. `AddRegion` 108-116's attachment half
    /// is this constructor — the region id and name the pin would have read
    /// from the scene — and its registration half is structural, like the
    /// four disable gates.
    pub fn new(region: Uuid, name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            region,
            enabled: false,
            default_env: None,
            region_env: None,
            region_env_version: -1,
            framets: 0.0,
        }
    }

    /// `Initialise` (76-92): the cap gate. `cap` is `[ClientStack.LindenCaps]`
    /// `Cap_EnvironmentSettings` as the region's config resolved it — `None`
    /// for an absent section, the key's value (the empty string when the key
    /// is absent, the pin's `GetString` default at 83) for a present section.
    ///
    /// An absent section returns without a log line; a value other than
    /// `localhost` logs that the module is disabled and returns; `localhost`
    /// enables the module and logs that it is enabled. The shipped
    /// `RegionServerDefaults.ini` 926 sets the key to `localhost`, so a stock
    /// region runs enabled.
    pub fn initialise(&mut self, cap: Option<&str>) {
        let Some(value) = cap else {
            // 80-81: no section, no log.
            return;
        };
        if value != "localhost" {
            // 85: the pin's template "[{0}]: Module is disabled." with Name.
            tracing::info!("[{NAME}]: Module is disabled.");
            return;
        }
        self.enabled = true;
        // 91: "[{0}]: Module is enabled."
        tracing::info!("[{NAME}]: Module is enabled.");
    }

    /// `Enabled` (54) after `initialise`.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// `regionID` (53), from `AddRegion` 115 — `scene.RegionInfo.RegionID`.
    ///
    /// The cap handlers name it on every reply: `DeleteExtEnvironmentSettings`
    /// 442, `GetExtEnvironmentSettings` 483, 490 and 497 and
    /// `GetEnvironmentSettings` 703 and 710 all read the module's own field,
    /// and `StoreOnRegion` 228 and 238 key the stored row by it. A disabled
    /// module never reaches `AddRegion`'s assignment (108-116 returns on
    /// `!Enabled`), so the uuid is the one `RegionConfig` read for the region —
    /// the same value `AddRegion` would have been given — and the grant that
    /// admits these handlers is made under the same `Enabled` gate
    /// (`crates/ferroan-region/src/caps_policy.rs`), so no reply can name a
    /// region the module never joined.
    pub fn region_id(&self) -> Uuid {
        self.region
    }

    /// `scene.RegionEnvironment`: the stored row, `None` when the store held
    /// no usable document (201, 195).
    pub fn region_environment(&self) -> Option<&ViewerEnvironment> {
        self.region_env.as_ref()
    }

    /// `m_regionEnvVersion` (71).
    pub fn region_environment_version(&self) -> i32 {
        self.region_env_version
    }

    /// `m_DefaultEnv` (60): `None` before `region_loaded` resolves it, the
    /// loaded or fresh default after.
    pub fn default_environment(&self) -> Option<&ViewerEnvironment> {
        self.default_env.as_ref()
    }

    /// `m_framets` (73): the gate's clock, as [`Self::advance_framets`] leaves
    /// it and as the two resets (205, 241) write 0 to.
    pub fn framets(&self) -> f64 {
        self.framets
    }

    /// `UpdateEnvTime`'s gate (931-939), the half that lives on the field: the
    /// comparison at 934 and the write at 937, answered as whether the
    /// delivery runs.
    ///
    /// `now` is the caller's reading of `Util.GetTimeStamp()`
    /// ([`crate::viewer_time::gate_clock`]), taken before the call: the pin
    /// reads it at 933 and both 934 and 937 use the one value, and a reader
    /// taken inside would let the write land on a different instant than the
    /// comparison did. `false` answers 935's `return` and leaves the clock
    /// where it was, so the next call compares against the same value and the
    /// delivery runs at the first call past 2.5 s — the pin's behaviour, and
    /// why a reset to 0 (205, 241) fires on the very next call whatever the
    /// clock reads.
    ///
    /// The caller is the frame thread's `update_env_time`, which holds the
    /// guard; this method takes `&mut self` because 937 writes.
    pub fn advance_framets(&mut self, now: f64) -> bool {
        if now - self.framets < crate::viewer_time::GATE_SECONDS {
            // 934-935.
            return false;
        }
        self.framets = now;
        true
    }

    /// A test-only seam for the clock: the preset the recording writes before a
    /// phase (`preset_framets`, 1e12) and the reading its
    /// `framets_end_equals_start` compares against. Every completed operation
    /// writes `m_framets` to 0 (205, 241), so a preset is the only way to
    /// record `false` there; [`Self::advance_framets`] is the production
    /// reader and writer of the same field (Q569e).
    #[cfg(test)]
    pub(crate) fn set_framets(&mut self, framets: f64) {
        self.framets = framets;
    }

    /// `RegionLoaded` (118-205), minus the tail the later parts own.
    ///
    /// `pool` is the region store the row loads from and the migration writes
    /// back to; `None` stands for the pin's `NullSimulationData`, which
    /// answers the empty string for a missing row
    /// (`NullSimulationData.cs` 82-86), so no row loads and the clock still
    /// resets. `asset_get` is the default day asset's fetch — the region's
    /// asset client, whose body bound `asset.remote-body`
    /// (`crates/ferroan-region/src/remote_asset.rs`) is the one this part
    /// names; a client that is absent or whose read fails answers `None`,
    /// the null-asset branch, and `docs/found/Q569c.md` records that the
    /// pin instead ends a missing asset service as a throw out of
    /// `Scene.AssetService` (609-619).
    ///
    /// The `Err` is the row load's own failure, which the pin lets escape
    /// `RegionLoaded` too (172 sits outside the `try`); everything the pin's
    /// `try`/`catch` (175-197) covers is caught here and recorded as the
    /// null-row state the catch leaves (region environment null, version -1).
    pub async fn region_loaded<A, FA>(
        &mut self,
        pool: Option<&Pool>,
        asset_get: A,
    ) -> Result<(), EnvironmentError>
    where
        A: FnOnce(Uuid) -> FA,
        FA: Future<Output = Option<Vec<u8>>>,
    {
        if !self.enabled {
            // 120-121.
            return Ok(());
        }
        // The four disable gates (123-149) are wiring checks on pluggable
        // dependencies, and this port records all four as structurally
        // satisfied rather than closing them as tested: Ferroan has no module
        // registry for any of them to fail against, and compiles each
        // dependency in — the event queue
        // (`crates/ferroan-client/src/event_queue.rs` 82), the asset backend
        // (`crates/ferroan-services/src/asset/http.rs` 76-80), the parcel
        // lookup (`crate::parcels`, `at_cell` and `at_metres`, 246 and 257)
        // and the estate row (`crate::estate`, `allow_environment_override`
        // at 66, read with `is_some_and` at the region's `parcel_region`).
        // In the pin the first two ask `RequestModuleInterface`, the third
        // reads `Scene.AssetService` — which throws "No IAssetService
        // available." when no module is registered, so that gate's null check
        // is unreachable and an absent asset service ends as a throw out of
        // `RegionLoaded`, not a clean disable — and the fourth reads the
        // `SceneBase.LandChannel` field (156). The estate gate passes in
        // every configuration the pin ships: `RegionModulesControllerPlugin.cs`
        // 95 takes every `/OpenSim/RegionModules` node,
        // `PluginRegistration.cs` 135 registers `EstateManagementModule` and
        // :141 registers `EnvironmentModule`, neither name is in any shipped
        // `.ini`, and the gate fires only where an operator disables the
        // estates module and leaves the environment one enabled — a
        // configuration neither server runs. The estate-row case —
        // `EstateSettings.AllowEnvironmentOverride` gating a parcel
        // environment — is Q569e's, whose frame half reads the same column
        // off `RegionInfo.EstateSettings` at the pin's 921. This part closes
        // the gates without exercising them; `docs/found/Q569c.md` records it.

        // 151-170: the default day asset. The `if` at 151 is the static's
        // null test — the first load asks the asset service, every later one
        // reuses the loaded default.
        if self.default_env.is_none() {
            // 153: m_assetService.Get(m_defaultDayAssetID).
            if let Some(data) = asset_get(DEFAULT_DAY_ASSET).await {
                // 156-167: one try — deserialize the asset's bytes, a fresh
                // environment, the day cycle read — and a catch that nulls
                // the default and logs the decode warning.
                match default_environment(&data) {
                    Ok(environment) => self.default_env = Some(environment),
                    Err(()) => {
                        self.default_env = None;
                        // 166: the warning's trailing space is the pin's.
                        tracing::warn!(
                            "[Environment {}] failed to decode default environment asset ",
                            self.name
                        );
                    }
                }
            }
        }
        // 170: m_DefaultEnv ??= new ViewerEnvironment();
        if self.default_env.is_none() {
            self.default_env = Some(ViewerEnvironment::new());
        }

        // 172-203: the stored row, the WindLight-array migration and the
        // catch that leaves the region environment null with version -1.
        let settings = match pool {
            Some(pool) => load_region_environment(pool, self.region).await?,
            None => String::new(),
        };
        if settings.is_empty() {
            // 199-203: an empty cell is the null row.
            self.region_env = None;
            self.region_env_version = -1;
        } else {
            match stored_environment(&settings) {
                Ok((mut environment, true)) => {
                    // 181-182: the array went through FromWLOSD inside
                    // stored_environment; StoreOnRegion writes the migrated
                    // cell back. Its own catch (244-247) logs a store failure
                    // and moves past, so 183's line runs either way.
                    if let Some(pool) = pool {
                        // A stored cell implies a store: the None pool above
                        // answers the empty cell and never reaches here.
                        self.store_on_region(pool, Some(&mut environment)).await;
                    }
                    // 183.
                    tracing::info!(
                        "[Environment {}] migrated WindLight environment settings to EEP",
                        self.name
                    );
                    // 189-190 run whether or not the write-back succeeded:
                    // the counter reached its increment before the write and
                    // the version went into the environment with it (234-235).
                    self.region_env_version = environment.version;
                    self.region_env = Some(environment);
                }
                Ok((environment, false)) => {
                    // 187, 189-190: the map branch, no write-back.
                    self.region_env_version = environment.version;
                    self.region_env = Some(environment);
                }
                Err(()) => {
                    // 192-197. The pin's line interpolates the exception
                    // message; the port's failure carries none, and
                    // docs/found/Q569c.md records the gap.
                    tracing::error!(
                        "[Environment {}] failed to load initial Environment",
                        self.name
                    );
                    self.region_env = None;
                    self.region_env_version = -1;
                }
            }
        }

        // 205: the clock reset. 206's UpdateEnvTime() call is not wired here
        // either: Q569e's delivery runs from the frame tick and this reset is
        // what makes the next tick's gate fire. The pin's 206 leaves the clock
        // at the load instant instead of 0, and that is the divergence
        // `docs/found/Q569e.md` records; repairing it would change the rule
        // `the_pin_recorded_observations_replay` asserts. The attachments at
        // 207-209 are Q569e's and Q569f's; this part wires none of them,
        // because an attachment whose handler a later or parallel part supplies
        // can only compile against a stub reply the pin does not have.
        self.framets = 0.0;
        Ok(())
    }

    /// `StoreOnRegion` (222-248): the whole body runs inside one `try`, and
    /// every failure is caught, logged and moved past — the counter keeps
    /// whatever it reached before the throw, the region environment keeps its
    /// old value and the clock reset at 241 is not reached. A null environment
    /// removes the row and resets the counter to -1, but only once the removal
    /// succeeded; a stored environment increments the counter first, writes
    /// the environment's version into it and stores the notation cell, and
    /// becomes the region environment.
    ///
    /// The environment is borrowed, not taken: the pin shares the object
    /// between the caller and `scene.RegionEnvironment` (239), and the state
    /// keeps a copy on success — a caller that mutates the environment after
    /// this returns diverges from the pin, and no caller does.
    pub async fn store_on_region(
        &mut self,
        pool: &Pool,
        mut environment: Option<&mut ViewerEnvironment>,
    ) {
        let outcome = crate::environment::store_on_region(
            pool,
            self.region,
            environment.as_deref_mut(),
            self.region_env_version,
        )
        .await;
        // 234-235 and 230: the counter, reached before the write, kept when
        // the write failed.
        self.region_env_version = outcome.version;
        if let Some(error) = outcome.error {
            // 244-247: caught, logged, moved past. The pin's line
            // interpolates the exception message; this logs the store
            // failure's own text.
            tracing::error!(
                "[Environment {}] failed to store Environment {error}",
                self.name
            );
            return;
        }
        // 239, 229: the stored environment becomes the region's; the null
        // environment removes it.
        self.region_env = environment.map(|environment| environment.clone());
        // 241: the clock reset. 242's UpdateEnvTime() call is not wired here:
        // Q569e's delivery runs from the frame tick and this reset is what
        // makes the next tick's gate fire.
        self.framets = 0.0;
    }

    /// The store Q462's two script setters ask for: `StoreOnRegion(env)` where
    /// `env` is the object [`Self::get_region_environment`] answers
    /// (`LSLSystemAPI.cs` 20951 and 20988, the `env` each took at 20910 and
    /// 20970).
    ///
    /// It is a method of the module and not a [`Self::store_on_region`] call a
    /// caller makes, because the two borrows collide: `store_on_region` takes
    /// `&mut self` and the object it must be handed is a field of that same
    /// `self`. The region's environment worker is the only caller, and
    /// [`Self::get_region_environment_mut`] is what the frame's setters reach
    /// for their writes.
    ///
    /// The object is cloned and the clone is what the store borrows, so
    /// neither slot is empty for the length of the write: 222-248 removes
    /// nothing, and a throw at 238 lands in the catch at 244-247 with both
    /// of the pin's fields still naming what they named. 234-235 ran
    /// before the write, so the version the store reached goes back into
    /// the slot that named the object even when 238 threw. The giving-back
    /// on the success path is 239's aliasing written out: after a store of
    /// the default both of the pin's fields answer the new row, and a
    /// `default_env` left on its pre-store value would answer the old one
    /// once `ResetEnvironmentSettings` nulled the row at 229-230.
    pub async fn store_region_environment(&mut self, pool: &Pool) {
        // Neither slot is the `-1` state both setters answered on (20911,
        // 20971) before admitting anything, so this never arrives with
        // `None`; the pin's null branch (226-231) would *remove* the
        // region's row and neither setter asks for a removal.
        let Some(mut stored) = self.get_region_environment().cloned() else {
            return;
        };
        let from_default = self.region_env.is_none();
        self.store_on_region(pool, Some(&mut stored)).await;
        if from_default {
            if let Some(slot) = self.default_env.as_mut() {
                slot.version = stored.version;
            }
            if self.region_env.is_some() {
                // 239: the region's stored object, and the default names it.
                self.default_env = self.region_env.clone();
            }
        } else if let Some(slot) = self.region_env.as_mut() {
            slot.version = stored.version;
        }
    }

    /// The store half of `ResetEnvironmentSettings` (250-257): the `Enabled`
    /// check, then `StoreOnRegion(null)`. The parameter is the pin's unused
    /// one — 228 removes the row of `regionID`, the module's own region, not
    /// the argument's. The `WindlightRefresh(0)` at 256 is Q569d's: the region's
    /// light-share push runs it after this answers, so the reset is completed
    /// there and not here.
    pub async fn reset_environment_settings(&mut self, pool: &Pool, region_uuid: Uuid) {
        let _ = region_uuid;
        // 252-253.
        if !self.enabled {
            return;
        }
        self.store_on_region(pool, None).await;
    }

    /// `FromLightShare` (318-328): the legacy word into a fresh environment,
    /// stored. A disabled module does nothing (320-321). The
    /// `WindlightRefresh(0)` at 327 is the region's light-share push, which
    /// runs the refresh after this answers, as it does for
    /// [`reset_environment_settings`](Self::reset_environment_settings)'s 256.
    pub async fn from_light_share(&mut self, pool: &Pool, light_share: &RegionLightShareData) {
        if !self.enabled {
            return;
        }
        let mut environment = ViewerEnvironment::new();
        environment.from_light_share(light_share);
        self.store_on_region(pool, Some(&mut environment)).await;
    }

    /// `ToLightShare` (330-348): the stored environment back to the legacy
    /// word. A disabled module answers the fresh word (332-333); with no
    /// stored row the conversion is skipped and the fresh word answers
    /// anyway (338-341 and 347's `??`) — `m_scene.RegionEnvironment` null
    /// leaves `ls` null. The pin's `try`/`catch` (336-346) logs a conversion
    /// that threw and answers the fresh word; the port's conversion is total,
    /// so nothing catches and the log line has no reader.
    pub fn to_light_share(&self) -> RegionLightShareData {
        if !self.enabled {
            return RegionLightShareData::default();
        }
        match self.region_env.as_ref() {
            Some(environment) => environment.to_light_share(),
            None => RegionLightShareData::default(),
        }
    }

    /// `GetDefaultAssetData` (809-844): the three default asset bodies in LLSD
    /// notation with the header — 843's
    /// `SerializeLLSDNotationToBytes(osddata, true)`, measured against
    /// `OpenMetaverse.StructuredData` 1.2.9: `true` writes the
    /// `<? llsd/notation ?>` header and `false` the body alone. The type
    /// selects: 0 the `DefaultSky`, 1 the `DefaultWater`, 2 the `New
    /// Daycycle` with its two frames and the two track entries at 0 — the
    /// pin reassigns one `TrackEntry` between the two adds, and the struct's
    /// value copy makes them separate; any other type is the pin's null
    /// (841). The bytes are produced here and bounded where they are served:
    /// the asset client's `asset.remote-body` (16 MiB), the bound under which
    /// P5.80b and P5.80c fetch the default day asset, and the serving path is
    /// P5.80f's with the inventory caps.
    pub fn get_default_asset_data(&self, kind: i32) -> Option<Vec<u8>> {
        let osd = match kind {
            0 => SkyData {
                name: "DefaultSky".to_owned(),
                ..Default::default()
            }
            .to_osd(),
            1 => WaterData {
                name: Some("DefaultWater".to_owned()),
                ..Default::default()
            }
            .to_osd(),
            2 => {
                let mut day = DayCycle::new();
                day.name = Some("New Daycycle".to_owned());
                let water = WaterData {
                    name: Some("DefaultWater".to_owned()),
                    ..Default::default()
                };
                day.water_frames.push(("DefaultWater".to_owned(), water));
                day.water_track.push(TrackEntry {
                    time: 0.0,
                    frame_name: "DefaultWater".to_owned(),
                });
                let sky = SkyData {
                    name: "DefaultSky".to_owned(),
                    ..Default::default()
                };
                day.sky_frames.push(("DefaultSky".to_owned(), sky));
                day.sky_track0.push(TrackEntry {
                    time: 0.0,
                    frame_name: "DefaultSky".to_owned(),
                });
                day.to_osd()
            }
            _ => return None,
        };
        Some(ferroan_llsd::to_notation_full(&osd).into_bytes())
    }

    /// `GetDefaultAsset` (846-855): the three default asset UUIDs, or the
    /// zero UUID for any other type. The constants were ported with the field
    /// inventory (P5.80c) and pinned against the oracle's head; the caller is
    /// `InventoryAccessModule.cs` 232, whose serving path is P5.80f's.
    pub fn get_default_asset(&self, kind: i32) -> Uuid {
        match kind {
            0 => DEFAULT_SKY_ASSET,
            1 => DEFAULT_WATER_ASSET,
            2 => DEFAULT_DAY_ASSET,
            _ => Uuid::nil(),
        }
    }

    /// `MakeLightShareData` (857-906): the light-share parameter list — one
    /// 249-byte block — or `None`, the pin's null (859-860), when the region
    /// environment is null; [`SendLightShare`]'s null arm answers that with
    /// `WindlightReset` (908-914), which the frame's walk sends. The word the
    /// block writes is [`to_light_share`](Self::to_light_share)'s, so a
    /// disabled module's block carries the fresh defaults even with a stored
    /// row, as 862's `ToLightShare()` does.
    pub fn make_light_share_data(&self) -> Option<Vec<Vec<u8>>> {
        self.region_environment()?;
        let ls = self.to_light_share();
        Some(vec![light_share_block(&ls).to_vec()])
    }

    /// `GetEnvironment` (987-994, 997-1004): the two overloads are one here —
    /// the `Vector3` form passes `pos.X` and `pos.Y`, this one takes them —
    /// parcel land data first, then the region environment, then the default.
    ///
    /// The parcel answer is parsed from the cell the parcel keeps (the module
    /// doc records the pin's load-time parse and why this parses per lookup);
    /// the region and default answers borrow the state. `None` is the pin's
    /// null: before `region_loaded` the default is `None` too and the pin
    /// would throw on `m_scene`, which this state never represents — a module
    /// that has not loaded does not serve lookups.
    pub fn get_environment_at(
        &self,
        parcels: &ParcelMap,
        x: f32,
        y: f32,
    ) -> Option<Cow<'_, ViewerEnvironment>> {
        let parcel = parcels
            .at_metres(x, y)
            .and_then(|parcel| parcel.environment.as_deref())
            .and_then(ViewerEnvironment::from_osd_string);
        Some(match parcel {
            Some(environment) => Cow::Owned(environment),
            None => Cow::Borrowed(self.region_env.as_ref().or(self.default_env.as_ref())?),
        })
    }

    /// `GetRegionEnvironment` (1007-1010): the region environment, then the
    /// default. `None` is the pre-load state the pin answers with a throw on
    /// `m_scene`.
    pub fn get_region_environment(&self) -> Option<&ViewerEnvironment> {
        self.region_env.as_ref().or(self.default_env.as_ref())
    }

    /// [`Self::get_region_environment`] mutably, and on the same two slots in
    /// the same order: the stored row when the region has one and `m_DefaultEnv`
    /// when it does not.
    ///
    /// The pin's two setters do not copy the environment, assign it back and
    /// store the copy. `llSetEnvironment` takes `var env =
    /// envModule.GetRegionEnvironment()` (`LSLSystemAPI.cs` 20910), assigns
    /// `env.DayLength` and `env.DayOffset` on it in place (20928, 20938) and
    /// hands the same object to `StoreOnRegion(env)` (20951);
    /// `llReplaceEnvironment` does the same at 20970, 20977, 20982 and 20988.
    /// Two consequences follow and this accessor carries both, the first only
    /// until a store has run: a write reaches the stored row and the default
    /// together while they are the one object the getter answers, so a region
    /// with no stored row mutates `m_DefaultEnv` — Q569c's process static — and
    /// a region with one does not. And nothing between the two writes and the
    /// store observes the old value, so the store sees the assignment and not a
    /// copy of the row before it. After a store from the default they are equal
    /// copies, not one object — `docs/found/Q462.md`'s sixteenth bullet.
    ///
    /// `None` is the state [`Self::get_region_environment`] answers `None` for,
    /// and the pin's body answers -1 on it (20911, 20971) before any write, so
    /// a caller that has taken that refusal never reaches here with `None`.
    pub fn get_region_environment_mut(&mut self) -> Option<&mut ViewerEnvironment> {
        self.region_env.as_mut().or(self.default_env.as_mut())
    }

    /// `GetDayFractionTime` (1013-1018): `((now + DayOffset) % DayLength) /
    /// DayLength`, clamped to 0..1 and cast to `float`. `now` is
    /// `Util.UnixTimeSinceEpochSecs` in seconds — the pin reads the wall
    /// clock inside the method (1016) and has no seam; the callers pass it so
    /// a fixed clock records a fixed answer.
    ///
    /// The clamp is OpenMetaverse's `Utils.Clamp(double, double, double)`
    /// (`Utils.cs` 100-103): `(value < max) ? (value > min ? value : min) :
    /// max`. NaN answers the max — `NaN < 1` is false — and a zero
    /// `DayLength` is the route there: `x % 0.0` is NaN in both languages, so
    /// the method answers `1.0f` for a zero day length rather than refusing.
    pub fn get_day_fraction_time(&self, environment: &ViewerEnvironment, now: f64) -> f32 {
        let day_length = f64::from(environment.day_length);
        let dayfrac = ((now + f64::from(environment.day_offset)) % day_length) / day_length;
        clamp_unit(dayfrac) as f32
    }

    /// `GetRegionDayFractionTime` (1021-1024).
    pub fn get_region_day_fraction_time(&self, now: f64) -> Option<f32> {
        self.get_region_environment()
            .map(|environment| self.get_day_fraction_time(environment, now))
    }

    /// `GetDayLength` (1027-1030).
    pub fn get_day_length(&self, environment: &ViewerEnvironment) -> i32 {
        environment.day_length
    }

    /// `GetDayOffset` (1033-1036).
    pub fn get_day_offset(&self, environment: &ViewerEnvironment) -> i32 {
        environment.day_offset
    }

    /// `GetSunDir` (1038-1042): the day fraction at `now`, then the pin's
    /// `getPositions_sundir`. The pin discards the flag and returns the `out`
    /// parameter, so a refusal answers `Vector3.Zero` — the value
    /// `getPositions_sundir` 700-720 sets before it looks for a track. The
    /// port's `None` stands for that refusal; where the pin throws instead
    /// (a `FindSkies` read Q569b's fixture records), the guard at 706-708
    /// answers the refusal first, so no throw reaches this method through
    /// the guarded path.
    pub fn get_sun_dir(
        &self,
        environment: &ViewerEnvironment,
        altitude: f32,
        now: f64,
    ) -> [f32; 3] {
        let dayfrac = self.get_day_fraction_time(environment, now);
        environment
            .get_positions_sundir(altitude, dayfrac)
            .unwrap_or([0.0; 3])
    }

    /// `GetSunRot` (1044-1048), the `Quaternion.Identity` refusal as above.
    pub fn get_sun_rot(
        &self,
        environment: &ViewerEnvironment,
        altitude: f32,
        now: f64,
    ) -> [f32; 4] {
        let dayfrac = self.get_day_fraction_time(environment, now);
        environment
            .get_positions_sunrot(altitude, dayfrac)
            .unwrap_or([0.0, 0.0, 0.0, 1.0])
    }

    /// `GetMoonDir` (1050-1054).
    pub fn get_moon_dir(
        &self,
        environment: &ViewerEnvironment,
        altitude: f32,
        now: f64,
    ) -> [f32; 3] {
        let dayfrac = self.get_day_fraction_time(environment, now);
        environment
            .get_positions_moondir(altitude, dayfrac)
            .unwrap_or([0.0; 3])
    }

    /// `GetMoonRot` (1056-1060).
    pub fn get_moon_rot(
        &self,
        environment: &ViewerEnvironment,
        altitude: f32,
        now: f64,
    ) -> [f32; 4] {
        let dayfrac = self.get_day_fraction_time(environment, now);
        environment
            .get_positions_moonrot(altitude, dayfrac)
            .unwrap_or([0.0, 0.0, 0.0, 1.0])
    }

    /// `GetRegionDayLength` (1063-1066).
    pub fn get_region_day_length(&self) -> Option<i32> {
        self.get_region_environment()
            .map(|environment| environment.day_length)
    }

    /// `GetRegionDayOffset` (1069-1072).
    pub fn get_region_day_offset(&self) -> Option<i32> {
        self.get_region_environment()
            .map(|environment| environment.day_offset)
    }

    /// `GetRegionSunDir` (1075-1078).
    pub fn get_region_sun_dir(&self, altitude: f32, now: f64) -> Option<[f32; 3]> {
        self.get_region_environment()
            .map(|environment| self.get_sun_dir(environment, altitude, now))
    }

    /// `GetRegionSunRot` (1081-1084).
    pub fn get_region_sun_rot(&self, altitude: f32, now: f64) -> Option<[f32; 4]> {
        self.get_region_environment()
            .map(|environment| self.get_sun_rot(environment, altitude, now))
    }

    /// `GetRegionMoonDir` (1087-1090).
    pub fn get_region_moon_dir(&self, altitude: f32, now: f64) -> Option<[f32; 3]> {
        self.get_region_environment()
            .map(|environment| self.get_moon_dir(environment, altitude, now))
    }

    /// `GetRegionMoonRot` (1093-1096).
    pub fn get_region_moon_rot(&self, altitude: f32, now: f64) -> Option<[f32; 4]> {
        self.get_region_environment()
            .map(|environment| self.get_moon_rot(environment, altitude, now))
    }

    /// `GetDayLength(Vector3)` (1099-1102): the looked-up environment's, at
    /// the position's X and Y.
    pub fn get_day_length_at(&self, parcels: &ParcelMap, pos: [f32; 3]) -> Option<i32> {
        self.get_environment_at(parcels, pos[0], pos[1])
            .map(|environment| environment.day_length)
    }

    /// `GetDayOffset(Vector3)` (1105-1108).
    pub fn get_day_offset_at(&self, parcels: &ParcelMap, pos: [f32; 3]) -> Option<i32> {
        self.get_environment_at(parcels, pos[0], pos[1])
            .map(|environment| environment.day_offset)
    }

    /// `GetSunDir(Vector3)` (1111-1114): the looked-up environment, with the
    /// position's Z as the altitude.
    pub fn get_sun_dir_at(&self, parcels: &ParcelMap, pos: [f32; 3], now: f64) -> Option<[f32; 3]> {
        self.get_environment_at(parcels, pos[0], pos[1])
            .map(|environment| self.get_sun_dir(&environment, pos[2], now))
    }

    /// `GetSunRot(Vector3)` (1117-1120).
    pub fn get_sun_rot_at(&self, parcels: &ParcelMap, pos: [f32; 3], now: f64) -> Option<[f32; 4]> {
        self.get_environment_at(parcels, pos[0], pos[1])
            .map(|environment| self.get_sun_rot(&environment, pos[2], now))
    }

    /// `GetMoonDir(Vector3)` (1123-1126).
    pub fn get_moon_dir_at(
        &self,
        parcels: &ParcelMap,
        pos: [f32; 3],
        now: f64,
    ) -> Option<[f32; 3]> {
        self.get_environment_at(parcels, pos[0], pos[1])
            .map(|environment| self.get_moon_dir(&environment, pos[2], now))
    }

    /// `GetMoonRot(Vector3)` (1129-1132).
    pub fn get_moon_rot_at(
        &self,
        parcels: &ParcelMap,
        pos: [f32; 3],
        now: f64,
    ) -> Option<[f32; 4]> {
        self.get_environment_at(parcels, pos[0], pos[1])
            .map(|environment| self.get_moon_rot(&environment, pos[2], now))
    }
}

/// OpenMetaverse's `Utils.Clamp(double, double, double)`
/// (`OpenMetaverse.Types/Utils.cs` 100-103):
/// `(value < max) ? (value > min ? value : min) : max`. Written out rather
/// than `f64::clamp` because the two part company on NaN: the pin's nested
/// comparison answers the max, Rust's `clamp` answers the NaN.
fn clamp_unit(value: f64) -> f64 {
    if value < 1.0 {
        if value > 0.0 { value } else { 0.0 }
    } else {
        1.0
    }
}

/// 157-161's try body for the default asset: deserialize the asset's bytes
/// with the `byte[]` entry, a fresh environment, the day cycle read. The
/// `CycleFromOSD` flag is the pin's ignored one (161): a `false` answer
/// leaves the fresh environment and only a `true` answer's cycle is
/// observable, so both answers are the same `Ok` here and only the throw —
/// the `Err`, which 163-167 catches into the decode warning — is not.
fn default_environment(data: &[u8]) -> Result<ViewerEnvironment, ()> {
    let osd = deserialize_asset(data)?;
    let mut environment = ViewerEnvironment::new();
    environment.cycle_from_osd(&osd)?;
    Ok(environment)
}

/// 177-188: the cell's deserialize, then the array branch's `FromWLOSD` or
/// the map branch's `FromOSD`, each on a fresh environment (178). The `bool`
/// is the array branch — the caller's migration write-back (182) — and the
/// `Err` is any throw the `try` (175) catches into the null-row state
/// (192-197), the port's failures carrying no message.
fn stored_environment(text: &str) -> Result<(ViewerEnvironment, bool), ()> {
    let body = deserialize_document(text).map_err(|_| ())?;
    if let Osd::Array(_) = &body {
        let mut environment = ViewerEnvironment::new();
        environment
            .from_wlosd(&osd_to_llsd(&body))
            .map_err(|_| ())?;
        return Ok((environment, true));
    }
    Ok((ViewerEnvironment::from_osd(&body)?, false))
}

#[cfg(test)]
mod tests {
    use super::pin_replay::capture_async;
    use super::{
        DEFAULT_DAY_ASSET, DEFAULT_SKY_ASSET, DEFAULT_WATER_ASSET, EnvironmentModule, NAME,
    };
    use crate::environment::{
        deserialize_asset, load_region_environment, store_region_environment,
    };
    use crate::light_share::{RegionLightShareData, light_share_block};
    use crate::objects::ObjectStoreKind;
    use crate::parcels::{ParcelMap, open_stored_parcels_at};
    use crate::test_store::CopiedStore;
    use crate::viewer_environment::ViewerEnvironment;
    use ferroan_db::{Backend, Pool};
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    const REGION: Uuid = Uuid::from_u128(0x7e45_0000_0000_4000_8000_0000_0000_0001);
    const OTHER: Uuid = Uuid::from_u128(0x7e45_0000_0000_4000_8000_0000_0000_0002);
    /// The region `fixtures/regionstore/parcels.sql` seeds West and East in.
    const PARCEL_REGION: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
    const PARCEL_SEED: &str = include_str!("../../../fixtures/regionstore/parcels.sql");

    /// An enabled module: `Initialise` on the stock config's cap value.
    fn module() -> EnvironmentModule {
        let mut module = EnvironmentModule::new(REGION, NAME);
        module.initialise(Some("localhost"));
        assert!(module.enabled());
        module
    }

    fn no_asset(_id: Uuid) -> std::future::Ready<Option<Vec<u8>>> {
        std::future::ready(None)
    }

    /// A scoped subscriber that discards everything, installed first by every
    /// test that calls port code carrying a logging callsite.
    ///
    /// The race this used to guard against is fixed once, in
    /// `ferroan_testkit::log_capture` (Q817): `tracing` cached a callsite's
    /// first `Interest` answer from whichever thread registered it, so a first
    /// fire on a thread holding no scoped default cached `Interest::never()`
    /// and the pin replay — which captures the same callsites under scoped
    /// subscribers and asserts their lines — lost an event to a parallel unit
    /// test's unguarded fire. That dropped the WindLight migration line
    /// intermittently under load. This guard is the scoped discard that stood
    /// in front of the race; what it costs now is the formatting of these
    /// tests' own lines, which no assertion reads.
    fn sink_guard() -> tracing::dispatcher::DefaultGuard {
        ferroan_testkit::log_capture::set_default(
            tracing_subscriber::fmt()
                .with_writer(std::io::sink)
                .finish(),
        )
    }

    /// The cap gate (76-92): an absent section, a value other than
    /// `localhost` and the absent key's empty string all leave the module
    /// disabled; only `localhost` enables it, and the comparison is ordinal.
    #[test]
    fn the_cap_gate_enables_only_on_localhost() {
        let _sink = sink_guard();
        let mut module = EnvironmentModule::new(REGION, NAME);
        module.initialise(None);
        assert!(!module.enabled(), "no section: Initialise returns");
        module.initialise(Some("someother"));
        assert!(!module.enabled(), "a value other than localhost");
        module.initialise(Some(""));
        assert!(
            !module.enabled(),
            "the absent key reads as the empty string"
        );
        module.initialise(Some("Localhost"));
        assert!(!module.enabled(), "the comparison is case-sensitive");
        module.initialise(Some("localhost"));
        assert!(module.enabled());
    }

    /// A disabled module runs no `RegionLoaded` (120-121): no default, no
    /// row, no clock reset — and the stored row stays in the store.
    #[tokio::test]
    async fn a_disabled_module_loads_nothing() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        let cell = r#"{"day_length":333,"env_version":8}"#;
        store_region_environment(&pool, REGION, cell).await.unwrap();
        let mut module = EnvironmentModule::new(REGION, NAME);
        module.set_framets(999.0);
        module.region_loaded(Some(&pool), no_asset).await.unwrap();
        assert!(module.default_environment().is_none());
        assert!(module.region_environment().is_none());
        assert_eq!(module.region_environment_version(), -1);
        assert_eq!(module.framets(), 999.0, "205 is inside RegionLoaded");
        assert_eq!(
            load_region_environment(&pool, REGION).await.unwrap(),
            cell,
            "the row stays"
        );
        pool.close().await;
    }

    /// No store and no asset: the default resolves through the null-asset
    /// branch to the fresh environment (170), the row is null at -1
    /// (199-203) and the clock resets (205).
    #[tokio::test]
    async fn region_loaded_resolves_a_fresh_default_and_an_absent_row() {
        let _sink = sink_guard();
        let mut module = module();
        module.set_framets(999.0);
        module.region_loaded(None, no_asset).await.unwrap();
        let default = module.default_environment().expect("the default resolved");
        assert_eq!(default.day_length, 14400);
        assert_eq!(default.day_offset, 57600);
        assert_eq!(default.version, 0);
        assert!(
            default.cycle.name.is_none(),
            "the fresh cycle is null-named"
        );
        assert!(module.region_environment().is_none());
        assert_eq!(module.region_environment_version(), -1);
        assert_eq!(module.framets(), 0.0);
    }

    /// The stored map branch (187, 189-190): the scalars, the version and
    /// the sorted altitudes come from the cell, and the map branch writes
    /// nothing back.
    #[tokio::test]
    async fn region_loaded_applies_a_stored_map_cell() {
        let _sink = sink_guard();
        let cell = r#"{"day_length":333,"day_offset":444,"flags":7,"env_version":9,"track_altitudes":[3000.0,1000.0,2000.0]}"#;
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        store_region_environment(&pool, REGION, cell).await.unwrap();
        let mut module = module();
        module.set_framets(999.0);
        module.region_loaded(Some(&pool), no_asset).await.unwrap();
        let applied = module.region_environment().expect("the cell applied");
        assert_eq!(applied.day_length, 333);
        assert_eq!(applied.day_offset, 444);
        assert_eq!(applied.flags, 7);
        assert_eq!(applied.version, 9);
        assert_eq!(module.region_environment_version(), 9);
        assert_eq!(applied.altitudes, [1000.0, 2000.0, 3000.0]);
        assert_eq!(
            load_region_environment(&pool, REGION).await.unwrap(),
            cell,
            "the map branch does not rewrite the cell"
        );
        assert_eq!(module.framets(), 0.0, "205 reset the clock");
        pool.close().await;
    }

    /// The array branch (179-184): `FromWLOSD`, then `StoreOnRegion` writes
    /// the migrated cell back with an information log, and 189-190 install
    /// the environment at the counter's version even when the write-back
    /// fails. The cycle is the WindLight one: the track's frame, the
    /// `WLWater` water frame and track, and the `WLDaycycle` name.
    #[tokio::test]
    async fn region_loaded_migrates_a_windlight_array_and_rewrites_the_cell() {
        let _sink = sink_guard();
        let array = r#"[{},[[0.0,"sky0"]],{"sky0":{"sun_angle":1.0}},{"waterFogDensity":2.0}]"#;
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        store_region_environment(&pool, REGION, array)
            .await
            .unwrap();
        let mut module = module();
        module.set_framets(999.0);
        module.region_loaded(Some(&pool), no_asset).await.unwrap();
        let applied = module.region_environment().expect("the array applied");
        // 234-235: the counter -1 to 0, and the version into the cell.
        assert_eq!(applied.version, 0);
        assert_eq!(module.region_environment_version(), 0);
        assert_eq!(applied.cycle.name.as_deref(), Some("WLDaycycle"));
        assert_eq!(applied.cycle.sky_track0.len(), 1);
        assert_eq!(applied.cycle.sky_track0[0].time, 0.0);
        assert_eq!(applied.cycle.sky_track0[0].frame_name, "sky0");
        assert!(
            applied
                .cycle
                .sky_frames
                .iter()
                .any(|(name, _)| name == "sky0"),
            "the frame the track names is in the dictionary"
        );
        assert!(
            applied
                .cycle
                .water_frames
                .iter()
                .any(|(name, _)| name == "WLWater"),
            "FromWLOSD always adds the WLWater frame and track"
        );
        assert_eq!(applied.cycle.water_track.len(), 1);
        assert_eq!(applied.cycle.water_track[0].time, -1.0);
        assert_eq!(applied.cycle.water_track[0].frame_name, "WLWater");
        // 182: the cell was rewritten — the array is gone and the notation
        // is the migrated environment's ToOSD, which parses back to the
        // same cycle, name and version.
        let text = load_region_environment(&pool, REGION).await.unwrap();
        assert_ne!(text, array);
        assert!(
            text.starts_with("<? llsd/notation ?>"),
            "the write-back is the notation form, got {text:.40}"
        );
        let parsed = ViewerEnvironment::from_osd_string(&text).expect("it parses");
        assert_eq!(parsed.cycle.name.as_deref(), Some("WLDaycycle"));
        assert_eq!(parsed.cycle.sky_track0.len(), 1);
        assert_eq!(parsed.cycle.sky_track0[0].frame_name, "sky0");
        assert_eq!(parsed.version, 0);
        // 241 ran inside the write-back.
        assert_eq!(module.framets(), 0.0);
        pool.close().await;
    }

    /// A cell that does not deserialize (192-197): the region environment
    /// stays null at -1, and the default still resolves.
    #[tokio::test]
    async fn region_loaded_leaves_a_bad_cell_null_at_minus_one() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        store_region_environment(&pool, REGION, r#"{"unclosed""#)
            .await
            .unwrap();
        let mut module = module();
        module.set_framets(999.0);
        module.region_loaded(Some(&pool), no_asset).await.unwrap();
        assert!(module.region_environment().is_none());
        assert_eq!(module.region_environment_version(), -1);
        assert!(module.default_environment().is_some());
        assert_eq!(module.framets(), 0.0);
        pool.close().await;
    }

    /// The default day asset (151-170): the asset service is asked for
    /// `m_defaultDayAssetID`, the bytes deserialize through the `byte[]`
    /// entry and `CycleFromOSD` replaces the cycle — the scalars stay at the
    /// field initializers, which is what makes the flag at 161 unobservable.
    /// A second load with the default resolved asks nothing (151's gate).
    #[tokio::test]
    async fn the_default_asset_day_cycle_replaces_the_fresh_cycle() {
        let _sink = sink_guard();
        let asset = r#"{"type":"daycycle","name":"AssetCycle","frames":{},"tracks":[]}"#;
        let requested = Arc::new(Mutex::new(None));
        let record = Arc::clone(&requested);
        let bytes = asset.as_bytes().to_vec();
        let mut module = module();
        module
            .region_loaded(None, move |id| {
                let record = Arc::clone(&record);
                let bytes = bytes.clone();
                async move {
                    *record.lock().unwrap() = Some(id);
                    Some(bytes)
                }
            })
            .await
            .unwrap();
        assert_eq!(
            *requested.lock().unwrap(),
            Some(super::DEFAULT_DAY_ASSET),
            "the asset service is asked for the pin's default day asset"
        );
        let default = module.default_environment().expect("the default resolved");
        assert_eq!(default.cycle.name.as_deref(), Some("AssetCycle"));
        assert_eq!(default.day_length, 14400);
        assert_eq!(default.day_offset, 57600);
        let asked = Arc::new(Mutex::new(0u32));
        let count = Arc::clone(&asked);
        module
            .region_loaded(None, move |id| {
                let count = Arc::clone(&count);
                let _ = id;
                async move {
                    *count.lock().unwrap() += 1;
                    None
                }
            })
            .await
            .unwrap();
        assert_eq!(
            *asked.lock().unwrap(),
            0,
            "the resolved default is not re-fetched"
        );
    }

    /// The default asset's other branches (154-170): a body that is not a
    /// day-cycle map leaves the fresh cycle in place — as do the two type
    /// reads that never reach the comparison, a map with no `type` key and
    /// one whose `type` is not a string (`ViewerEnvironment.cs` 390-405),
    /// both recorded — a body that does not deserialize takes the catch
    /// (163-167) to the same fresh default, and the empty body is the pin's
    /// undefined OSD — no throw, no warning. An asset that is absent answers
    /// the null-asset branch (154).
    #[tokio::test]
    async fn the_default_asset_branches_answer_the_fresh_default() {
        let _sink = sink_guard();
        for (name, data) in [
            ("water-map", r#"{"type":"water","name":"W"}"#.to_string()),
            ("no-type", r#"{"name":"W"}"#.to_string()),
            (
                "type-not-string",
                r#"{"type":42,"name":"IntType"}"#.to_string(),
            ),
            ("junk", "{".to_string()),
            ("empty", String::new()),
        ] {
            let bytes = data.into_bytes();
            let mut module = module();
            module
                .region_loaded(None, move |_| {
                    let bytes = bytes.clone();
                    async move { Some(bytes) }
                })
                .await
                .unwrap();
            let default = module.default_environment().expect("the default resolved");
            assert!(
                default.cycle.name.is_none(),
                "{name}: the fresh cycle is null-named"
            );
            assert_eq!(default.day_length, 14400, "{name}");
            assert_eq!(default.day_offset, 57600, "{name}");
        }
        // A null asset (154): no data at all.
        let mut module = module();
        module.region_loaded(None, no_asset).await.unwrap();
        assert!(module.default_environment().is_some());
    }

    /// The `byte[]` deserialize entry (StructuredData.cs 2395-2415): the
    /// JSON arm answers a headerless body, the notation arm its own, and the
    /// empty body is the JSON arm's failed parse. Invalid UTF-8 becomes
    /// U+FFFD before the parse, as `Encoding.UTF8.GetString` does.
    #[test]
    fn the_asset_entry_dispatches_like_the_pins_byte_array_deserializer() {
        // No LLSD header: the JSON arm, the pin's final dispatch.
        assert!(deserialize_asset(b"{\"type\":\"daycycle\"}").is_ok());
        // The empty body is LitJSON's None — an undefined OSD, not a throw:
        // the pin's DeserializeJson answers undefined and FromOSD leaves the
        // fresh defaults, so no decode warning runs (OSDJson.cs 20-23).
        assert!(matches!(
            deserialize_asset(b""),
            Ok(crate::environment::Osd::Undef)
        ));
        assert!(deserialize_asset(b"{").is_err(), "broken JSON throws");
        // Inside a string the U+FFFD substitution keeps the body parseable —
        // the pin answers the same document.
        assert!(deserialize_asset(b"{\"\xff\":1}").is_ok());
        // The notation header dispatches to the notation reader, which a
        // JSON dispatch would refuse.
        assert!(deserialize_asset(b"<? llsd/notation ?>{\"type\":\"daycycle\"}").is_ok());
        assert!(deserialize_asset(b"<? llsd/notation ?>garbage").is_err());
        // The XML and binary arms carry no assertion here: a header alone is
        // refused by the JSON reader too, so the refusal proves nothing about
        // the dispatch. The recorded cases — `load-default-asset-xml`,
        // `load-default-asset-notation`, `load-default-asset-binary` and
        // `load-default-asset-empty` in
        // `fixtures/environment-module/module.json` — pin every non-JSON arm
        // against bytes the pin's own writers produced, the binary arm's body
        // arriving through the spec's hex field because its bytes are not
        // text.
    }

    /// `StoreOnRegion` (222-248): the counter increments before the write,
    /// the cell is the environment's notation at the counter's version, the
    /// environment becomes the region's and the clock resets (241). A second
    /// store increments again.
    #[tokio::test]
    async fn store_on_region_increments_the_counter_and_writes_the_notation_cell() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        let mut module = module();
        module.set_framets(999.0);
        let mut environment = ViewerEnvironment::new();
        environment.day_length = 111;
        module.store_on_region(&pool, Some(&mut environment)).await;
        assert_eq!(module.region_environment_version(), 0);
        assert_eq!(module.framets(), 0.0, "241 reset the clock");
        let applied = module.region_environment().expect("the stored environment");
        assert_eq!(applied.day_length, 111);
        assert_eq!(applied.version, 0);
        let text = load_region_environment(&pool, REGION).await.unwrap();
        assert!(
            text.starts_with("<? llsd/notation ?>"),
            "the cell is the notation form, got {text:.60}"
        );
        let parsed = ViewerEnvironment::from_osd_string(&text).expect("the cell parses");
        assert_eq!(parsed.day_length, 111);
        assert_eq!(
            parsed.version, 0,
            "235 wrote the counter's version into the cell"
        );
        // The second store increments.
        let mut second = ViewerEnvironment::new();
        second.day_offset = 222;
        module.store_on_region(&pool, Some(&mut second)).await;
        assert_eq!(module.region_environment_version(), 1);
        assert_eq!(module.region_environment().expect("stored").version, 1);
        assert_eq!(module.framets(), 0.0);
        pool.close().await;
    }

    /// The null branch (226-231): the row is removed, the region environment
    /// goes null, the counter resets to -1 and the clock resets — but only
    /// once the removal succeeded.
    #[tokio::test]
    async fn store_on_region_removes_the_row_for_null() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        let mut module = module();
        let mut environment = ViewerEnvironment::new();
        module.store_on_region(&pool, Some(&mut environment)).await;
        assert_eq!(module.region_environment_version(), 0);
        module.set_framets(999.0);
        module.store_on_region(&pool, None).await;
        assert_eq!(
            load_region_environment(&pool, REGION).await.unwrap(),
            "",
            "the row is gone"
        );
        assert!(module.region_environment().is_none());
        assert_eq!(module.region_environment_version(), -1);
        assert_eq!(module.framets(), 0.0);
        pool.close().await;
    }

    /// A store that fails (244-247): the counter keeps what it reached, the
    /// region environment keeps its old value and the clock reset at 241 is
    /// not reached — the failure skipped it. The failure is the write itself,
    /// as the recording's store-throws case throws the service's: a SQLite
    /// trigger aborts the INSERT and the transaction rolls back, leaving the
    /// old row readable. A bound refusal fails the store the same way, but
    /// the frame bound reports to the diagnostics counter the environment
    /// tests read process-wide, and a second reporter in the same suite
    /// breaks the delta those tests measure.
    #[tokio::test]
    async fn a_failed_store_keeps_the_counter_the_clock_and_the_old_row() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        let mut module = module();
        let mut first = ViewerEnvironment::new();
        first.day_length = 111;
        module.store_on_region(&pool, Some(&mut first)).await;
        assert_eq!(module.region_environment_version(), 0);
        module.set_framets(999.0);
        sqlx::query(
            "CREATE TRIGGER fail_store BEFORE INSERT ON regionenvironment \
             BEGIN SELECT RAISE(ABORT, 'fixture store failure'); END",
        )
        .execute(pool.sqlite().unwrap())
        .await
        .unwrap();
        let mut second = ViewerEnvironment::new();
        second.day_length = 222;
        let ((), logs) = capture_async(module.store_on_region(&pool, Some(&mut second))).await;
        // 245: the catch logged the failure, the pin's line's own prefix.
        assert!(
            logs.contains("ERROR") && logs.contains("failed to store Environment"),
            "the catch logged the failure, got {logs:?}"
        );
        // 234-235 ran before the write: the counter reached 1.
        assert_eq!(module.region_environment_version(), 1);
        // 239 did not: the old environment is still the region's.
        assert_eq!(module.region_environment().expect("old").day_length, 111);
        // 241 did not run.
        assert_eq!(module.framets(), 999.0);
        // The failed write stored nothing: the rollback left the old cell.
        let text = load_region_environment(&pool, REGION).await.unwrap();
        let parsed = ViewerEnvironment::from_osd_string(&text).expect("the old cell stands");
        assert_eq!(parsed.day_length, 111);
        assert_eq!(parsed.version, 0);
        pool.close().await;
    }

    /// `ResetEnvironmentSettings` (250-257), the store half: disabled does
    /// nothing; enabled removes the module's own row — the parameter is the
    /// pin's unused one — and resets the version and the clock.
    #[tokio::test]
    async fn reset_environment_settings_removes_the_row_only_when_enabled() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        let mut module = module();
        let mut environment = ViewerEnvironment::new();
        module.store_on_region(&pool, Some(&mut environment)).await;
        assert_eq!(module.region_environment_version(), 0);
        module.set_framets(999.0);
        // The parameter names another region; the pin removes its own (228).
        module.reset_environment_settings(&pool, OTHER).await;
        assert_eq!(
            load_region_environment(&pool, REGION).await.unwrap(),
            "",
            "the module's own row is the one removed"
        );
        assert!(module.region_environment().is_none());
        assert_eq!(module.region_environment_version(), -1);
        assert_eq!(module.framets(), 0.0);
        // Disabled: the reset returns at 252-253. StoreOnRegion itself has
        // no Enabled check, so the disabled module can still hold a row.
        let mut disabled = EnvironmentModule::new(REGION, NAME);
        let mut stored = ViewerEnvironment::new();
        disabled.store_on_region(&pool, Some(&mut stored)).await;
        let version = disabled.region_environment_version();
        disabled.reset_environment_settings(&pool, REGION).await;
        assert_eq!(disabled.region_environment_version(), version);
        assert!(disabled.region_environment().is_some());
        assert!(
            !load_region_environment(&pool, REGION)
                .await
                .unwrap()
                .is_empty(),
            "the disabled reset left the row"
        );
        pool.close().await;
    }

    /// The store's aliasing step and the only observable it has, witnessed over
    /// **one** store. After a store of the **default** the pin's two fields name
    /// the same object (239), so a later reset — which nulls the region row at
    /// 229-230 — still answers it, where a port that restored only the region
    /// slot answers none. This reddens when the assignment at
    /// `store_region_environment`'s tail is deleted and every other test in
    /// either crate stays green without it, because `store_on_region` fills the
    /// region slot at 442 and `get_region_environment` answers
    /// `region_env.or(default_env)`. `docs/found/Q462.md`'s ninth bullet records
    /// that; the sixteenth the residual: 239 assigns a reference and this port
    /// clones a value, so a second set after a store reaches the region copy
    /// alone, and no test asserts that answer because it is the wrong one.
    #[tokio::test]
    async fn a_store_of_the_default_leaves_both_slots_answering_it_after_a_reset() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        // The state a region with no stored row is in when a script calls
        // `llSetEnvironment`: the default resolved through the null-asset branch
        // (170) and the region slot empty, so the store below takes the default
        // half and `from_default` at 477 is true.
        let mut module = module();
        module.region_loaded(None, no_asset).await.unwrap();
        assert!(module.region_environment().is_none());
        assert!(module.default_environment().is_some());

        // The setter's own write, through the mutable slot the frame's two
        // handlers reach (20910, 20970), and off the fresh initialisers at
        // `ViewerEnvironment.cs` 79-80 so the words below cannot pass by accident.
        let written = (33_000, -1_500);
        {
            let environment = module
                .get_region_environment_mut()
                .expect("the default answered the mutable slot");
            environment.day_length = written.0;
            environment.day_offset = written.1;
        }

        module.store_region_environment(&pool).await;
        assert!(module.region_environment().is_some(), "239 stored the row");

        // 250-257's store half: the null environment removes the region row at
        // 229 and the counter goes to -1 at 230.
        module.reset_environment_settings(&pool, REGION).await;
        assert!(
            module.region_environment().is_none(),
            "the reset removed the row"
        );
        assert_eq!(module.region_environment_version(), -1);

        // The pin answers the stored row here, because m_DefaultEnv still names
        // it (1007-1010). A port that restored only the region slot answers none.
        // This is the assertion the assignment below exists for, and it is placed
        // ahead of the slot's own so that deleting the assignment reddens here and
        // not on a state a reader would have to trace back to a divergence.
        let after = module
            .get_region_environment()
            .expect("the pin answers the stored environment after the reset");
        assert_eq!(
            (after.day_length, after.day_offset),
            written,
            "the environment the reset left does not answer the words the store wrote"
        );

        // The slot behind that answer, asserted last: 442 filled the region slot
        // on its own, so this is the one that says 239 also gave the default the
        // object it stored back.
        assert!(
            module.default_environment().is_some(),
            "239 left m_DefaultEnv naming the object it stored"
        );
        pool.close().await;
    }

    /// The write itself fails, the way
    /// [`a_failed_store_keeps_the_counter_the_clock_and_the_old_row`] makes it
    /// fail: a SQLite trigger aborts the INSERT, the `?` at
    /// `crates/ferroan-scene/src/environment.rs` 631 returns before the
    /// commit, and the dropped transaction rolls the DELETE back with it. The
    /// pool stays live, so the row can still be read afterwards, and no bound
    /// reports, so no counter this binary reads as a delta moves.
    async fn fail_the_write(pool: &Pool) {
        sqlx::query(
            "CREATE TRIGGER fail_store BEFORE INSERT ON regionenvironment \
             BEGIN SELECT RAISE(ABORT, 'fixture store failure'); END",
        )
        .execute(pool.sqlite().unwrap())
        .await
        .unwrap();
    }

    /// The failed store on the half `from_default` takes, and the one a
    /// take-then-give-back cannot answer: 238 throws, the catch at 244-247
    /// logs and moves past, so 229-230 never runs and the pin answers
    /// `m_scene.RegionEnvironment ?? m_DefaultEnv` (1007-1010) out of the
    /// default it still names. A slot the store emptied and nothing filled
    /// answers none, which makes the frame's `llGetEnvironment` throw and
    /// `llSetEnvironment` answer -1 on the next call.
    ///
    /// [`a_failed_store_keeps_the_counter_the_clock_and_the_old_row`] witnesses
    /// the same failure on `store_on_region` itself and was green through the
    /// shape this replaces, because the script setters never call that method:
    /// they reach `store_region_environment`, which chooses the object, and the
    /// emptying was in the choice and not in the store.
    #[tokio::test]
    async fn a_failed_store_of_the_default_leaves_the_default_answering_it() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        // The state a region with no stored row is in when a script calls
        // `llSetEnvironment`: the default resolved through the null-asset
        // branch (170) and the region slot empty, so `from_default` at 477 is
        // true.
        let mut module = module();
        module.region_loaded(None, no_asset).await.unwrap();
        assert!(module.region_environment().is_none());
        assert!(module.default_environment().is_some());

        // The setter's own write, through the mutable slot the frame's two
        // handlers reach (20910, 20970), and off the fresh initialisers at
        // `ViewerEnvironment.cs` 79-80 so the words below cannot pass by
        // accident: the default answers 14400/57600.
        let written = (33_000, -1_500);
        {
            let environment = module
                .get_region_environment_mut()
                .expect("the default answered the mutable slot");
            environment.day_length = written.0;
            environment.day_offset = written.1;
        }
        let before = module.region_environment_version();
        module.set_framets(999.0);
        fail_the_write(&pool).await;

        let ((), logs) = capture_async(module.store_region_environment(&pool)).await;
        // 245: the catch logged the failure, so the store ran and failed rather
        // than being skipped, and 241 sits inside the try at 224 so a throw at
        // 238 never reaches it.
        assert!(
            logs.contains("failed to store Environment"),
            "the catch logged the failure, got {logs:?}"
        );
        assert_eq!(module.framets(), 999.0, "241 was reached");

        // 239 was never reached, so the region slot is still the empty one it
        // was and the answer is still the default the setter wrote into.
        assert!(
            module.region_environment().is_none(),
            "a failed store must not fill the region slot"
        );
        let after = module
            .get_region_environment()
            .expect("a failed store leaves the default answering");
        assert_eq!(
            (after.day_length, after.day_offset),
            written,
            "the failed store emptied the slot the setter wrote into"
        );
        assert!(
            module.default_environment().is_some(),
            "m_DefaultEnv still names the object it named before the store"
        );

        // 234-235 ran before 238 threw, and at the pin 235 wrote the version
        // into the very object the slot names, so the slot carries the counter
        // the module reached rather than the one it started on.
        assert_eq!(module.region_environment_version(), before + 1);
        assert_eq!(
            module
                .default_environment()
                .expect("the default still answers")
                .version,
            before + 1
        );
        pool.close().await;
    }

    /// The same failure on the half that is not the default. A region with a
    /// stored row has `region_env` filled, and a failed store must leave it
    /// answering its own words: emptying the slot makes
    /// `get_region_environment`'s `region_env.or(default_env)` answer the
    /// **default**, a different object with different words, where the pin's
    /// `m_scene.RegionEnvironment` still names the one 235 wrote the version
    /// into.
    #[tokio::test]
    async fn a_failed_store_of_the_region_leaves_the_region_answering_it() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        // A stored map cell, so `region_loaded` fills the region slot at 377
        // and `from_default` at 477 is false.
        let cell = r#"{"day_length":333,"day_offset":444,"env_version":9}"#;
        store_region_environment(&pool, REGION, cell).await.unwrap();
        let mut module = module();
        module.region_loaded(Some(&pool), no_asset).await.unwrap();
        assert!(module.region_environment().is_some());

        // The setter's write over the cell's own words, so the three answers a
        // reader might expect - the words just written, the cell's, and the
        // default's - are three different pairs and none passes for another.
        let written = (77_000, -88_000);
        {
            let environment = module
                .get_region_environment_mut()
                .expect("the region slot answered the mutable slot");
            environment.day_length = written.0;
            environment.day_offset = written.1;
        }
        let before = module.region_environment_version();
        assert_eq!(before, 9, "189-190 installed the cell's version");
        module.set_framets(999.0);
        fail_the_write(&pool).await;

        let ((), logs) = capture_async(module.store_region_environment(&pool)).await;
        assert!(
            logs.contains("failed to store Environment"),
            "the catch logged the failure, got {logs:?}"
        );
        assert_eq!(module.framets(), 999.0, "241 was reached");

        // The region slot still answers the words the setter wrote, not the
        // cell's and not the default's. This is the assertion the clone exists
        // for, so it is ahead of the version's: a slot emptied here falls
        // through to the default and reddens on the words, not on a counter.
        let after = module
            .get_region_environment()
            .expect("the region slot still answers after a failed store");
        assert_eq!(
            (after.day_length, after.day_offset),
            written,
            "a failed store emptied the region slot and answered the default"
        );
        assert_eq!(module.region_environment_version(), before + 1);
        assert_eq!(
            module
                .region_environment()
                .expect("the region slot still answers")
                .version,
            before + 1,
            "235 wrote the version before 238 threw"
        );
        // The rollback: the DELETE ran before the INSERT aborted, and the
        // dropped transaction took it back, so the cell the store could not
        // replace is still the region's.
        assert_eq!(load_region_environment(&pool, REGION).await.unwrap(), cell);
        pool.close().await;
    }

    /// The lookup (987-1010): parcel land data first, then the region
    /// environment, then the default. West carries the 111/222 cell, East
    /// none, and the stored row is 333/444.
    #[tokio::test]
    async fn the_lookup_reads_parcel_then_region_then_default() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        let sqlite = pool.sqlite().unwrap();
        sqlx::raw_sql(PARCEL_SEED).execute(sqlite).await.unwrap();
        sqlx::query("UPDATE land SET environment=? WHERE Name='West'")
            .bind(r#"{"day_length":111,"day_offset":222,"env_version":5}"#)
            .execute(sqlite)
            .await
            .unwrap();
        sqlx::query("INSERT INTO regionenvironment (region_id, llsd_settings) VALUES (?1, ?2)")
            .bind(PARCEL_REGION.as_hyphenated().to_string())
            .bind(r#"{"day_length":333,"day_offset":444,"env_version":6}"#)
            .execute(sqlite)
            .await
            .unwrap();
        let mut module = EnvironmentModule::new(PARCEL_REGION, NAME);
        module.initialise(Some("localhost"));
        module.region_loaded(Some(&pool), no_asset).await.unwrap();
        assert_eq!(
            module.region_environment().expect("the row").day_length,
            333
        );
        let map = open_stored_parcels_at(
            Some(&store.connection()),
            ObjectStoreKind::Sqlite,
            PARCEL_REGION,
            [256, 256],
            Uuid::nil(),
            1_700_000_100,
        )
        .await
        .unwrap();
        // West is at cell (1, 0) — metre 5 — with its own environment.
        let west = module.get_environment_at(&map, 5.0, 0.0).expect("a parcel");
        assert_eq!(west.day_length, 111);
        assert_eq!(west.day_offset, 222);
        // East (metre 9) holds no environment of its own: the region answers.
        let east = module
            .get_environment_at(&map, 9.0, 0.0)
            .expect("the region");
        assert_eq!(east.day_length, 333);
        assert_eq!(module.get_region_day_length(), Some(333));
        assert_eq!(module.get_region_day_offset(), Some(444));
        // A module whose region holds no row falls to the default, and the
        // parcel still wins over both.
        let mut bare = EnvironmentModule::new(OTHER, NAME);
        bare.initialise(Some("localhost"));
        bare.region_loaded(Some(&pool), no_asset).await.unwrap();
        assert!(bare.region_environment().is_none());
        let default = bare
            .get_environment_at(&map, 9.0, 0.0)
            .expect("the default");
        assert_eq!(default.day_length, 14400);
        assert_eq!(default.day_offset, 57600);
        let west_default = bare.get_environment_at(&map, 5.0, 0.0).expect("the parcel");
        assert_eq!(
            west_default.day_length, 111,
            "the parcel wins over the default"
        );
        assert_eq!(bare.get_day_length_at(&map, [5.0, 0.0, 0.0]), Some(111));
        assert_eq!(bare.get_day_offset_at(&map, [5.0, 0.0, 0.0]), Some(222));
        // The region forms fall to the default too (1007-1010).
        assert_eq!(bare.get_region_day_length(), Some(14400));
        pool.close().await;
    }

    /// `GetDayFractionTime` (1013-1018) at fixed clocks: the formula, and
    /// the two arms `Utils.Clamp`'s nested comparison takes that
    /// `f64::clamp` would answer differently — the negative quotient at the
    /// floor, and the NaN a zero day length routes to the max.
    #[test]
    fn the_day_fraction_is_the_pins_formula_with_its_clamp() {
        let _sink = sink_guard();
        let module = module();
        let environment = ViewerEnvironment::new();
        // (3600 + 57600) % 14400 / 14400 = 3600 / 14400.
        assert_eq!(module.get_day_fraction_time(&environment, 3600.0), 0.25);
        // The double arithmetic end to end at an unrepresentable clock is
        // the replay's: the fixture's getter cases record the pin's day
        // fraction inside recorded unix windows, and a port that rounded the
        // sum to f32 would answer outside every one of them — the sum's
        // rounding alone moves it by up to 64/14400 of a day. An expected
        // value restating the implementation's own expression grounds
        // nothing but the implementation.
        // A negative sum takes the remainder's sign and the clamp's floor:
        // the pin answers +0.0, not the negative quotient.
        let mut negative = ViewerEnvironment::new();
        negative.day_offset = -1_800_000_000;
        assert_eq!(
            module.get_day_fraction_time(&negative, 1_700_000_000.0),
            0.0
        );
        // A zero day length is the NaN route: x % 0.0 is NaN, and the
        // pin's clamp answers the max for NaN, so 1.0 — not a refusal.
        let mut zero = ViewerEnvironment::new();
        zero.day_length = 0;
        assert_eq!(module.get_day_fraction_time(&zero, 3600.0), 1.0);
        // A negative day length flips the quotient's sign; the clamp floors
        // the negative at +0.0.
        let mut negative_length = ViewerEnvironment::new();
        negative_length.day_length = -14_400;
        assert_eq!(module.get_day_fraction_time(&negative_length, 3600.0), 0.0);
        // Two negatives: the remainder and the length are both negative,
        // the quotient positive and inside the clamp.
        let mut negative_both = ViewerEnvironment::new();
        negative_both.day_length = -14_400;
        negative_both.day_offset = -1_800_000_000;
        let value = module.get_day_fraction_time(&negative_both, 1_700_000_000.0);
        assert!(value > 0.0 && value < 1.0, "got {value}");
    }

    /// The geometry getters (1038-1060) answer the pin's `out` defaults on
    /// a refusal: `Vector3.Zero` for the directions, `Quaternion.Identity`
    /// for the rotations — a fresh environment's empty cycle refuses.
    #[test]
    fn the_geometry_getters_answer_the_pins_out_defaults_on_refusal() {
        let _sink = sink_guard();
        let module = module();
        let fresh = ViewerEnvironment::new();
        assert_eq!(module.get_sun_dir(&fresh, 1000.0, 3600.0), [0.0; 3]);
        assert_eq!(
            module.get_sun_rot(&fresh, 1000.0, 3600.0),
            [0.0, 0.0, 0.0, 1.0]
        );
        assert_eq!(module.get_moon_dir(&fresh, 1000.0, 3600.0), [0.0; 3]);
        assert_eq!(
            module.get_moon_rot(&fresh, 1000.0, 3600.0),
            [0.0, 0.0, 0.0, 1.0]
        );
    }

    /// The region and position forms compose the lookup with the geometry:
    /// a stored cell whose one-entry sky track names one sky frame answers
    /// that frame's rotations exactly (the single-frame arm, so no blend)
    /// and a direction that is not zero. The cell's two rotations differ,
    /// so every round trip names its own path. The track format is the
    /// pin's: slot 0 the water track, slot 1 the sky track
    /// (`ViewerDaycycle.cs` 227-275).
    #[tokio::test]
    async fn the_region_and_position_forms_compose_the_lookup() {
        let _sink = sink_guard();
        // The sun turns 90 degrees about Z and the moon 90 degrees about X,
        // and both sit away from the refusal default's identity: a moon
        // getter reaching for the sun's field, or for the default, answers
        // a rotation this test never wrote to it and reddens below.
        let sun_rotation = [
            0.0,
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
            std::f32::consts::FRAC_1_SQRT_2,
        ];
        let moon_rotation = [
            std::f32::consts::FRAC_1_SQRT_2,
            0.0,
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
        ];
        let cell = format!(
            r#"{{"day_cycle":{{"name":"T","frames":{{"dawn":{{"type":"sky","sun_rotation":[{},{},{},{}],"moon_rotation":[{},{},{},{}]}}}},"tracks":[[],[{{"key_keyframe":0.0,"key_name":"dawn"}}]]}},"day_length":14400,"day_offset":0,"env_version":3}}"#,
            sun_rotation[0],
            sun_rotation[1],
            sun_rotation[2],
            sun_rotation[3],
            moon_rotation[0],
            moon_rotation[1],
            moon_rotation[2],
            moon_rotation[3],
        );
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        store_region_environment(&pool, REGION, &cell)
            .await
            .unwrap();
        let mut module = module();
        module.region_loaded(Some(&pool), no_asset).await.unwrap();
        let applied = module.region_environment().expect("the cell applied");
        assert_eq!(applied.cycle.name.as_deref(), Some("T"));
        assert_eq!(applied.version, 3);
        // day_offset 0 at clock 0: the day fraction is 0.0, the track's one
        // keyframe is at 0.0, and the single-frame arm answers the frame.
        let sun_rot = module
            .get_region_sun_rot(500.0, 0.0)
            .expect("the region environment");
        assert_eq!(sun_rot, sun_rotation);
        let sun_dir = module
            .get_region_sun_dir(500.0, 0.0)
            .expect("the region environment");
        assert_ne!(sun_dir, [0.0; 3], "the frame's rotation gives a direction");
        let moon_rot = module
            .get_region_moon_rot(500.0, 0.0)
            .expect("the region environment");
        assert_eq!(moon_rot, moon_rotation);
        let moon_dir = module
            .get_region_moon_dir(500.0, 0.0)
            .expect("the region environment");
        // The directions' values are the recordings': the moon rows on a
        // cell whose sun and moon rotations differ — region-moondir,
        // pos-moondir and pos-moonrot in the getter-region-forms case —
        // pin the moon paths against the pin. This cell's job is the
        // composition: the round trips above name each path with the
        // rotation written to it, and the equivalences below tie the
        // position forms to the region forms they delegate to.
        // The position forms: an empty map has no parcel, so the lookup
        // falls to the region environment, and Z is the altitude.
        let map = ParcelMap::empty([256, 256]).unwrap();
        assert_eq!(
            module.get_sun_rot_at(&map, [5.0, 0.0, 500.0], 0.0),
            Some(sun_rotation)
        );
        assert_eq!(
            module.get_moon_rot_at(&map, [5.0, 0.0, 500.0], 0.0),
            Some(moon_rotation)
        );
        assert_eq!(module.get_day_length_at(&map, [5.0, 0.0, 0.0]), Some(14400));
        assert_eq!(module.get_day_offset_at(&map, [5.0, 0.0, 0.0]), Some(0));
        assert_eq!(
            module.get_sun_dir_at(&map, [5.0, 0.0, 500.0], 0.0),
            Some(sun_dir)
        );
        assert_eq!(
            module.get_moon_dir_at(&map, [5.0, 0.0, 500.0], 0.0),
            Some(moon_dir)
        );
        // Above the last altitude no track answers, and the getters answer
        // the refusal defaults.
        let high = module
            .get_region_sun_rot(5000.0, 0.0)
            .expect("the region environment");
        assert_eq!(high, [0.0, 0.0, 0.0, 1.0], "no track answers 5000 m");
        pool.close().await;
    }

    /// The pre-load state: the region forms answer `None` where the pin
    /// would throw on `m_scene`, and the lookups answer `None` too.
    #[test]
    fn an_unloaded_module_answers_none_where_the_pin_would_throw() {
        let module = EnvironmentModule::new(REGION, NAME);
        assert!(module.get_region_environment().is_none());
        assert_eq!(module.get_region_day_fraction_time(0.0), None);
        assert_eq!(module.get_region_day_length(), None);
        assert_eq!(module.get_region_day_offset(), None);
        assert_eq!(module.get_region_sun_dir(500.0, 0.0), None);
        assert_eq!(module.get_region_sun_rot(500.0, 0.0), None);
        assert_eq!(module.get_region_moon_dir(500.0, 0.0), None);
        assert_eq!(module.get_region_moon_rot(500.0, 0.0), None);
        let map = ParcelMap::empty([256, 256]).unwrap();
        assert!(module.get_environment_at(&map, 5.0, 0.0).is_none());
        assert_eq!(module.get_day_length_at(&map, [5.0, 0.0, 0.0]), None);
        assert_eq!(module.get_day_offset_at(&map, [5.0, 0.0, 0.0]), None);
        assert_eq!(module.get_sun_dir_at(&map, [5.0, 0.0, 500.0], 0.0), None);
        assert_eq!(module.get_sun_rot_at(&map, [5.0, 0.0, 500.0], 0.0), None);
        assert_eq!(module.get_moon_dir_at(&map, [5.0, 0.0, 500.0], 0.0), None);
        assert_eq!(module.get_moon_rot_at(&map, [5.0, 0.0, 500.0], 0.0), None);
    }

    /// The light-share word the module answers (330-348, 857-906): the fresh
    /// default with no stored row — and `MakeLightShareData`'s null beside
    /// it, which `SendLightShare`'s null arm answers with `WindlightReset` —
    /// and the stored row's conversion with one, the block the row's own word
    /// writes. The stored environment is a `from_light_share` build, so the
    /// word it answers is the round trip's `ls2` with the module's own
    /// structure in front.
    #[tokio::test]
    async fn to_light_share_answers_the_stored_row_and_the_null_without_one() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        let mut module = module();
        // 338-341 and 347: no row, the fresh word; 859-860: its null block.
        assert_eq!(module.to_light_share(), RegionLightShareData::default());
        assert!(module.make_light_share_data().is_none());

        // A stored row: the conversion reads it and the block writes it.
        let original = RegionLightShareData {
            sun_moon_position: 0.25,
            ..RegionLightShareData::default()
        };
        let mut environment = ViewerEnvironment::new();
        environment.from_light_share(&original);
        module.store_on_region(&pool, Some(&mut environment)).await;
        assert!(module.region_environment().is_some());
        let back = module.to_light_share();
        let mut expected = original;
        expected.ambient[3] = 1.0;
        expected.horizon[3] = 1.0;
        expected.blue_density[3] = 1.0;
        expected.cloud_color[3] = 1.0;
        expected.sun_glow_size = -0.15;
        assert_eq!(back, expected);
        let data = module.make_light_share_data().expect("the block");
        assert_eq!(data.len(), 1);
        assert_eq!(data[0].len(), 249);
        assert_eq!(data[0], light_share_block(&back));
        pool.close().await;
    }

    /// `FromLightShare` (318-328): the conversion stored, the cell carrying
    /// it, and the disabled module's nothing (320-321). The
    /// `WindlightRefresh(0)` at 327 is the region's light-share push, which
    /// runs it after this answers; the seam's test reads that half.
    #[tokio::test]
    async fn from_light_share_stores_the_conversion_and_a_disabled_module_stores_nothing() {
        let _sink = sink_guard();
        let store = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
            .await
            .unwrap();
        let word = RegionLightShareData::default();
        let mut module = module();
        module.from_light_share(&pool, &word).await;
        let environment = module.region_environment().expect("the row stored");
        assert_eq!(environment.cycle.name.as_deref(), Some("Lightshare"));
        let cell = load_region_environment(&pool, REGION).await.unwrap();
        assert!(cell.contains("Lightshare"), "the cell carries the name");
        let mut disabled = EnvironmentModule::new(REGION, NAME);
        disabled.initialise(None);
        disabled.from_light_share(&pool, &word).await;
        assert!(disabled.region_environment().is_none());
        pool.close().await;
    }

    /// `GetDefaultAssetData` (809-844) and `GetDefaultAsset` (846-855): the
    /// three bodies in the notation with the header — 843's
    /// `SerializeLLSDNotationToBytes(…, true)`, measured against
    /// `OpenMetaverse.StructuredData` 1.2.9 — and the pin's null for any
    /// other type; the three default UUIDs and the zero UUID beside them.
    /// The replay against the pin's own bytes is the fixture's, and the
    /// water body's missing `name` key is the ported `ToOSD`'s (`ViewerWater.cs` 124-143)
    /// answer, which the fixture compares against the pin's.
    #[test]
    fn the_default_asset_branches_build_the_pins_bodies() {
        let module = module();
        // 0: the DefaultSky, named.
        let sky = module.get_default_asset_data(0).expect("type 0");
        let text = String::from_utf8(sky.clone()).expect("utf8");
        assert!(
            text.starts_with("<? llsd/notation ?>"),
            "the header the measured `true` writes"
        );
        let parsed = ferroan_llsd::from_notation(&sky).expect("the sky body");
        // The ported `ToOSD` (ViewerSky.cs) writes no `name` key — the
        // initializer's `Name` the record does not carry, as the fixture
        // replay compares against the pin's own bytes — and the `type` key
        // is its marker.
        assert_eq!(parsed.get("type").as_str(), "sky");
        assert!(parsed.get("name").is_undef());
        // 1: the DefaultWater. The ported `ToOSD` writes no `name` key; the
        // `type` key is its marker.
        let water = module.get_default_asset_data(1).expect("type 1");
        let parsed = ferroan_llsd::from_notation(&water).expect("the water body");
        assert_eq!(parsed.get("type").as_str(), "water");
        // 2: the New Daycycle with its two frames and the two track entries.
        let day = module.get_default_asset_data(2).expect("type 2");
        let parsed = ferroan_llsd::from_notation(&day).expect("the day body");
        assert_eq!(parsed.get("name").as_str(), "New Daycycle");
        assert_eq!(parsed.get("type").as_str(), "daycycle");
        let frames = parsed.get("frames").as_map().expect("the frames");
        assert_eq!(frames.len(), 2, "DefaultWater and DefaultSky");
        // 3 and the types below zero: the pin's null (841).
        assert!(module.get_default_asset_data(3).is_none());
        assert!(module.get_default_asset_data(-1).is_none());
        // 846-855: the three UUIDs and the zero.
        assert_eq!(module.get_default_asset(0), DEFAULT_SKY_ASSET);
        assert_eq!(module.get_default_asset(1), DEFAULT_WATER_ASSET);
        assert_eq!(module.get_default_asset(2), DEFAULT_DAY_ASSET);
        assert_eq!(module.get_default_asset(7), Uuid::nil());
    }
}

/// The pin's recorded observations replayed: `fixtures/environment-module/
/// module.json`, written by `cargo xtask environment-module generate` from
/// the pinned `EnvironmentModule.cs` (the tool's README records the rig), is
/// the evidence Q569c closes against. The head's three default-asset ids are
/// the pin's own statics (64-69), read through the oracle's reflection, and
/// are compared against the port's constants before the cases run. Every
/// case runs the port through the same script the pin ran and compares the
/// recorded answers: the cap gate, the stored row and its WindLight
/// migration (down to the notation bytes the pin's own writer produced),
/// `StoreOnRegion`'s counter and cell, the resets, the lookups and the
/// getters — every region, environment and position form.
///
/// The getter probes carry the wall-clock window the pin recorded around
/// each call, because `GetDayFractionTime` reads the clock inside the method
/// with no seam: a deterministic probe (its answer cannot depend on the
/// clock) must equal the port's at both window ends; a clock-dependent one
/// must equal the port's at some f32 the port's own formula answers inside
/// the window, which is the composition and the formula in one check. The
/// four disable gates have no port counterpart to run — Ferroan compiles
/// each dependency in and has no module registry for them to fail against —
/// so their cases assert the recording the port's gate comments cite.
#[cfg(test)]
mod pin_replay {
    use crate::environment::{load_region_environment, store_region_environment};
    use crate::light_share::{RegionLightShareData, light_share_block};
    use crate::objects::ObjectStoreKind;
    use crate::parcels::open_stored_parcels_at;
    use crate::test_store::CopiedStore;
    use crate::viewer_environment::{TrackEntry, ViewerEnvironment};
    use crate::{DEFAULT_DAY_ASSET, DEFAULT_SKY_ASSET, DEFAULT_WATER_ASSET, EnvironmentModule};
    use ferroan_db::{Backend, Pool};
    use serde_json::Value;
    use std::future::Future;
    use std::io::Write;
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    const FIXTURE: &str = include_str!("../../../fixtures/environment-module/module.json");
    const PARCEL_SEED: &str = include_str!("../../../fixtures/regionstore/parcels.sql");
    /// The preset the oracle writes into `m_framets` before `RegionLoaded`.
    const PRESET_FRAMETS: f64 = 1e12;
    /// The rig's `RegionInfo.RegionName`, which the pin's log lines carry.
    const REGION_NAME: &str = "Fixture";
    /// The port's tracing target, the prefix every captured line carries
    /// between the level and the message.
    const TARGET: &str = "ferroan_scene::environment_module";

    /// A `MakeWriter` collecting everything a subscriber formats, so a phase
    /// can be compared with the log lines the pin recorded for it.
    #[derive(Clone)]
    struct CapturedLines(Arc<Mutex<Vec<u8>>>);

    impl Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            self.clone()
        }
    }

    /// Runs `body` under a capturing subscriber and returns what it emitted.
    fn capture_sync(body: impl FnOnce()) -> String {
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        ferroan_testkit::log_capture::with_default(subscriber, body);
        collected(&lines)
    }

    /// [`capture_sync`] around an await: the thread-local default is set for
    /// the guard's lifetime, which spans the await because the test runtime
    /// is single-threaded and the future never moves thread. `pub(super)`:
    /// the failed-store unit test captures through it as well.
    pub(super) async fn capture_async<T>(body: impl Future<Output = T>) -> (T, String) {
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let guard = ferroan_testkit::log_capture::set_default(subscriber);
        let output = body.await;
        drop(guard);
        (output, collected(&lines))
    }

    fn collected(lines: &Arc<Mutex<Vec<u8>>>) -> String {
        String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .expect("the subscriber formats UTF-8")
    }

    fn level_word(level: &str) -> &str {
        match level {
            "Information" => "INFO",
            "Warning" => "WARN",
            "Error" => "ERROR",
            "Debug" => "DEBUG",
            other => panic!("the fixture recorded an unknown level {other}"),
        }
    }

    /// The phase's captured lines against the pin's recorded ones: same
    /// count, same levels, and each message either equal or — for the two
    /// lines whose port text is fixed — a shortfall of the pin's interpolated
    /// exception. [`EXCEPTION_ENDINGS`] names those two, and
    /// `docs/found/Q569c.md` carries the gap; every other recorded line
    /// matches exactly.
    fn assert_logs(captured: &str, recorded: &Value, what: &str) {
        let lines: Vec<&str> = captured
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        let rows = recorded
            .as_array()
            .unwrap_or_else(|| panic!("{what}: the recorded logs are not an array"));
        assert_eq!(
            lines.len(),
            rows.len(),
            "{what}: the port emitted {lines:#?}, the pin recorded {rows:#?}"
        );
        for (line, row) in lines.iter().zip(rows) {
            let (_, rest) = line
                .split_once(TARGET)
                .unwrap_or_else(|| panic!("{what}: {line:?} is not the module's line"));
            let message = rest
                .strip_prefix(": ")
                .unwrap_or_else(|| panic!("{what}: {line:?} carries no message"));
            let pin = row["message"].as_str().unwrap();
            let level = level_word(row["level"].as_str().unwrap());
            assert!(line.contains(level), "{what}: {line:?} is not at {level}");
            let shortfall = EXCEPTION_ENDINGS
                .iter()
                .any(|ending| message.ends_with(ending) && pin.starts_with(message));
            assert!(
                message == pin || shortfall,
                "{what}: the port logged {message:?}, the pin recorded {pin:?}"
            );
        }
    }

    /// The two endings of the failure lines whose port text is fixed while the
    /// pin interpolates the caught exception's message into them
    /// (`EnvironmentModule.cs` 166 and 194): the decode warning ends at its
    /// trailing space and the load failure at "Environment", and the pin's
    /// remainder is the exception the port's failures have none of. Store's
    /// line (246) interpolates the port's own write error instead, and the
    /// replay's store-throws op special-cases it, so no shortfall rule
    /// reaches it. Every other recorded line matches exactly — a port line
    /// truncated mid-sentence, the decode warning's trailing space dropped,
    /// fails.
    const EXCEPTION_ENDINGS: [&str; 2] = [
        "failed to decode default environment asset ",
        "failed to load initial Environment",
    ];

    fn assert_env(got: Option<&ViewerEnvironment>, want: &Value, what: &str) {
        if want.is_null() {
            assert!(
                got.is_none(),
                "{what}: the pin recorded no environment, the port holds one"
            );
            return;
        }
        let got = got.unwrap_or_else(|| {
            panic!("{what}: the pin recorded an environment, the port holds none")
        });
        assert_eq!(
            got.day_length,
            want["day_length"].as_i64().unwrap() as i32,
            "{what}"
        );
        assert_eq!(
            got.day_offset,
            want["day_offset"].as_i64().unwrap() as i32,
            "{what}"
        );
        assert_eq!(got.flags, want["flags"].as_i64().unwrap() as i32, "{what}");
        assert_eq!(
            got.version,
            want["version"].as_i64().unwrap() as i32,
            "{what}"
        );
        assert_eq!(
            got.cycle.name.as_deref(),
            want["cycle_name"].as_str(),
            "{what}"
        );
        // The count first: a loop over the port's own collection would not
        // see a trailing altitude the port dropped.
        let altitudes = want["altitudes"]
            .as_array()
            .unwrap_or_else(|| panic!("{what}: the recorded altitudes are not an array"));
        assert_eq!(
            got.altitudes.len(),
            altitudes.len(),
            "{what}: altitude count"
        );
        for (index, altitude) in got.altitudes.iter().enumerate() {
            assert_eq!(
                *altitude,
                altitudes[index].as_f64().unwrap() as f32,
                "{what}: altitude {index}"
            );
        }
        assert_tracks(
            &got.cycle.sky_track0,
            &want["sky_track0"],
            "{what}: sky_track0",
        );
        assert_tracks(
            &got.cycle.water_track,
            &want["water_track"],
            "{what}: water_track",
        );
        // The same count rule for the slots: the port's array is fixed at
        // three, so the count catches a recording carrying more, and the
        // loop below compares every slot it holds.
        let sky_tracks = want["sky_tracks"]
            .as_array()
            .unwrap_or_else(|| panic!("{what}: the recorded sky tracks are not an array"));
        assert_eq!(
            got.cycle.sky_tracks.len(),
            sky_tracks.len(),
            "{what}: sky track slot count"
        );
        for (index, slot) in got.cycle.sky_tracks.iter().enumerate() {
            let want_slot = &sky_tracks[index];
            match slot {
                Some(entries) => {
                    assert_tracks(entries, want_slot, &format!("{what}: sky_tracks[{index}]"))
                }
                None => assert!(
                    want_slot.is_null(),
                    "{what}: sky_tracks[{index}] — the pin recorded entries, the port holds none"
                ),
            }
        }
        assert_keys(
            &got.cycle.sky_frames,
            &want["sky_frames"],
            "{what}: sky_frames",
        );
        assert_keys(
            &got.cycle.water_frames,
            &want["water_frames"],
            "{what}: water_frames",
        );
    }

    fn assert_tracks(got: &[TrackEntry], want: &Value, what: &str) {
        let want = want
            .as_array()
            .unwrap_or_else(|| panic!("{what}: the recorded track is not an array"));
        assert_eq!(got.len(), want.len(), "{what}: entry count");
        for (entry, row) in got.iter().zip(want) {
            assert_eq!(entry.time, row[0].as_f64().unwrap() as f32, "{what}: time");
            assert_eq!(
                entry.frame_name,
                row[1].as_str().unwrap(),
                "{what}: frame name"
            );
        }
    }

    fn assert_keys<T>(got: &[(String, T)], want: &Value, what: &str) {
        let want = want
            .as_array()
            .unwrap_or_else(|| panic!("{what}: the recorded keys are not an array"));
        let got_keys: Vec<&str> = got.iter().map(|(key, _)| key.as_str()).collect();
        let want_keys: Vec<&str> = want.iter().map(|value| value.as_str().unwrap()).collect();
        assert_eq!(got_keys, want_keys, "{what}: keys in insertion order");
    }

    /// Every f32 between `low` and `high`, which for a microsecond window at
    /// a 14400 s day is one to four values: non-negative fracs order by bits.
    fn window_fracs(low: f32, high: f32) -> Vec<f32> {
        let (low_bits, high_bits) = (low.to_bits(), high.to_bits());
        (low_bits..=high_bits).map(f32::from_bits).collect()
    }

    /// Whether the probe may enumerate the window. A span wider than 1e-4 of
    /// a day is clock drift or a wrap rather than a step, and near zero the
    /// f32 ulp shrinks so that even a narrow width can span far more
    /// candidates than a membership test should walk. Both callers stand down
    /// when this says no — the day fraction to the clamp's range, the
    /// geometry probe to its composition check alone.
    fn window_enumerable(first: f32, second: f32) -> bool {
        const MAX_CANDIDATES: u32 = 1 << 20;
        let width = (f64::from(first) - f64::from(second)).abs();
        width <= 1e-4
            && second
                .max(first)
                .to_bits()
                .saturating_sub(second.min(first).to_bits())
                <= MAX_CANDIDATES
    }

    /// The recorded day fraction must be one the port's own formula answers
    /// inside the recorded window. The committed windows are microseconds
    /// wide; a window too wide to enumerate — a clock wrap, or a narrow span
    /// sitting where the f32 ulp is tiny — makes membership meaningless
    /// rather than false, so that case checks the clamp's range alone.
    fn assert_dayfrac_in_window(recorded: f32, first: f32, second: f32, what: &str) {
        if !window_enumerable(first, second) {
            assert!(
                (0.0..=1.0).contains(&recorded),
                "{what}: {recorded} is outside the clamp and the window [{first}, {second}] is not one the probe enumerates"
            );
            return;
        }
        let candidates = window_fracs(first.min(second), first.max(second));
        assert!(
            candidates.contains(&recorded),
            "{what}: the recorded {recorded} is not one of {candidates:?}, the port's formula answers in the window [{first}, {second}]"
        );
    }

    /// The asset-service fake: every `Get` is recorded by id, and the case's
    /// body answers when it has one. The body is bytes, not text: the binary
    /// arm's recording carries bytes no `String` survives.
    fn asset_get(
        requested: Arc<Mutex<Vec<String>>>,
        body: Option<Vec<u8>>,
    ) -> impl FnOnce(Uuid) -> Pin<Box<dyn Future<Output = Option<Vec<u8>>>>> {
        move |id: Uuid| {
            let requested = Arc::clone(&requested);
            let body = body.clone();
            Box::pin(async move {
                requested
                    .lock()
                    .unwrap()
                    .push(id.as_hyphenated().to_string());
                body
            })
        }
    }

    /// Decode the spec's hex encoding of the binary arm's body. The oracle
    /// writes it with `Convert.ToHexString` — even-length pairs, either case
    /// — and anything else is a fixture defect this test-only path refuses
    /// rather than mends.
    fn hex_bytes(hex: &str) -> Vec<u8> {
        let bytes = hex.as_bytes();
        assert!(
            bytes.len().is_multiple_of(2),
            "the recorded hex body has an odd length"
        );
        bytes
            .chunks(2)
            .map(|pair| {
                let digit = |byte: u8| match byte {
                    b'0'..=b'9' => byte - b'0',
                    b'a'..=b'f' => byte - b'a' + 10,
                    b'A'..=b'F' => byte - b'A' + 10,
                    other => panic!("the recorded hex body holds {other:#04x}"),
                };
                (digit(pair[0]) << 4) | digit(pair[1])
            })
            .collect()
    }

    /// The four disable gates: the port has no module registry for them to
    /// fail against, so the cases assert the recording itself — which gate
    /// the module saw missing, that the others returned before the clock
    /// reset, and that the asset gate is the throw the unreachable null test
    /// at 137-142 hides. `docs/found/Q569c.md` carries this evidence.
    fn assert_gate_recording(name: &str, observed: &Value) {
        let load = &observed["region_loaded"];
        let gates = &load["gates"];
        let (want_estate, want_queue, want_asset, want_land) = match name {
            "gate-no-estate" => (false, false, false, false),
            "gate-no-event-queue" => (true, false, false, false),
            "gate-no-asset-service" => (true, true, false, false),
            "gate-no-land-channel" => (true, true, true, false),
            other => panic!("{other} is not a gate case"),
        };
        assert_eq!(
            gates["estate"].as_bool(),
            Some(want_estate),
            "{name}: the estate gate"
        );
        assert_eq!(
            gates["queue"].as_bool(),
            Some(want_queue),
            "{name}: the event-queue gate"
        );
        assert_eq!(
            gates["asset"].as_bool(),
            Some(want_asset),
            "{name}: the asset gate"
        );
        assert_eq!(
            gates["land"].as_bool(),
            Some(want_land),
            "{name}: the land-channel gate"
        );
        if name == "gate-no-asset-service" {
            let thrown = load["thrown"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: no throw recorded"));
            assert!(
                thrown.contains("No IAssetService available"),
                "{name}: the throw is the scene's, got {thrown:?}"
            );
            assert!(
                load["enabled"].as_bool().unwrap(),
                "{name}: the throw leaves Enabled alone"
            );
        } else {
            assert!(
                load["thrown"].is_null(),
                "{name}: the disable gates return quietly"
            );
            assert!(
                !load["enabled"].as_bool().unwrap(),
                "{name}: the gate disables"
            );
        }
        assert!(
            load["framets_end_equals_start"].as_bool().unwrap(),
            "{name}: the gate returns before the 205 clock reset"
        );
        assert!(
            load["asset_calls"].as_array().unwrap().is_empty(),
            "{name}: the asset block never runs"
        );
        assert!(
            load["service_calls"].as_array().unwrap().is_empty(),
            "{name}: the row never loads"
        );
        assert_eq!(load["version"].as_i64(), Some(-1), "{name}");
        assert!(load["region_env"].is_null(), "{name}");
        assert!(load["default_env"].is_null(), "{name}");
    }

    fn strings(values: &Value) -> Vec<String> {
        values
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect()
    }

    #[tokio::test]
    async fn the_pin_recorded_observations_replay() {
        let fixture: Value = serde_json::from_str(FIXTURE).expect("the fixture parses");
        let region = Uuid::parse_str(fixture["region_id"].as_str().unwrap()).unwrap();
        let other_region = Uuid::parse_str(fixture["other_region_id"].as_str().unwrap()).unwrap();
        // The head's three default-asset ids are the pin's own statics
        // (64-69), read through the oracle's reflection: the port's
        // transcriptions must be the pin's bytes, not a hand copy of them.
        assert_eq!(
            DEFAULT_DAY_ASSET,
            Uuid::parse_str(fixture["day_asset_id"].as_str().unwrap()).unwrap(),
            "the head's day asset id is the pin's"
        );
        assert_eq!(
            DEFAULT_SKY_ASSET,
            Uuid::parse_str(fixture["sky_asset_id"].as_str().unwrap()).unwrap(),
            "the head's sky asset id is the pin's"
        );
        assert_eq!(
            DEFAULT_WATER_ASSET,
            Uuid::parse_str(fixture["water_asset_id"].as_str().unwrap()).unwrap(),
            "the head's water asset id is the pin's"
        );
        let region_text = region.as_hyphenated().to_string();
        for case in fixture["cases"].as_array().unwrap() {
            let spec = &case["spec"];
            let observed = &case["observed"];
            let name = spec["name"].as_str().unwrap();

            let gated = !spec["estate"].as_bool().unwrap_or(true)
                || !spec["queue"].as_bool().unwrap_or(true)
                || !spec["asset_service"].as_bool().unwrap_or(true)
                || !spec["land_channel"].as_bool().unwrap_or(true);
            if gated {
                assert_gate_recording(name, observed);
                continue;
            }

            // The port's state, built from the spec exactly as the rig built
            // the pin's: the store, the asset body and the preset clock.
            let store = CopiedStore::new("regionstore/objects.db");
            let pool = Pool::open(Backend::Sqlite, &store.connection(), &["RegionStore"])
                .await
                .unwrap();
            let stored = spec["stored"].as_str();
            if let Some(text) = stored {
                store_region_environment(&pool, region, text).await.unwrap();
            }
            // The spec carries the body as text, except the binary arm whose
            // bytes are not text: that one arrives hex-encoded and decodes to
            // the same bytes the oracle's fake served the pin.
            let asset_body = spec["asset_present"].as_bool().unwrap_or(false).then(|| {
                match spec["asset_body_hex"].as_str() {
                    Some(hex) => hex_bytes(hex),
                    None => spec["asset_body"].as_str().unwrap().as_bytes().to_vec(),
                }
            });
            let requested = Arc::new(Mutex::new(Vec::<String>::new()));
            let mut module = EnvironmentModule::new(region, REGION_NAME);
            let preset = spec["preset_framets"].as_bool().unwrap_or(false);
            if preset {
                module.set_framets(PRESET_FRAMETS);
            }

            // Initialise: the cap gate and its log line.
            let cap = if spec["cap_section"].as_bool().unwrap_or(true) {
                Some(spec["cap_value"].as_str().unwrap_or(""))
            } else {
                None
            };
            let initialise_logs = capture_sync(|| module.initialise(cap));
            let initialise = &observed["initialise"];
            assert_eq!(
                module.enabled(),
                initialise["enabled"].as_bool().unwrap(),
                "{name}"
            );
            assert_logs(
                &initialise_logs,
                &initialise["logs"],
                &format!("{name}: initialise"),
            );

            // RegionLoaded.
            let requested_load = Arc::clone(&requested);
            let (loaded, load_logs) = capture_async(module.region_loaded(
                Some(&pool),
                asset_get(Arc::clone(&requested_load), asset_body.clone()),
            ))
            .await;
            loaded.expect("the port's row load answered");
            let load = &observed["region_loaded"];
            assert!(
                load["thrown"].is_null(),
                "{name}: the pin threw out of RegionLoaded"
            );
            assert_eq!(
                module.enabled(),
                load["enabled"].as_bool().unwrap(),
                "{name}"
            );
            assert_eq!(
                module.region_environment_version(),
                load["version"].as_i64().unwrap() as i32,
                "{name}: the counter"
            );
            assert_env(
                module.region_environment(),
                &load["region_env"],
                "{name}: region_env",
            );
            assert_env(
                module.default_environment(),
                &load["default_env"],
                "{name}: default_env",
            );
            // The clock: the pin's reset at 205 runs with or without the
            // deferred 206; the port answers 0.0 after a load that ran and
            // keeps the preset when the module is disabled.
            if load["framets_end_equals_start"].as_bool().unwrap() {
                assert_eq!(
                    module.framets(),
                    if preset { PRESET_FRAMETS } else { 0.0 },
                    "{name}: the load did not reset the clock"
                );
            } else {
                assert_eq!(
                    module.framets(),
                    0.0,
                    "{name}: 205 reset the clock; 206 is not wired here"
                );
            }
            assert_logs(&load_logs, &load["logs"], &format!("{name}: region_loaded"));

            // The calls: the pin's slice against the port's row state.
            let pin_calls = strings(&load["service_calls"]);
            if module.enabled() {
                assert!(
                    !pin_calls.is_empty(),
                    "{name}: the pin recorded no Load call"
                );
                assert_eq!(pin_calls[0], format!("Load {region_text}"), "{name}");
                if pin_calls.len() > 1 {
                    // The migration wrote the cell back: the port's row is
                    // the pin's bytes, and the counter reached its increment.
                    assert_eq!(pin_calls.len(), 2, "{name}: unexpected calls {pin_calls:?}");
                    let store_call = pin_calls[1].strip_prefix("Store ").unwrap_or_else(|| {
                        panic!("{name}: {:?} is not a Store call", pin_calls[1])
                    });
                    let (pin_region, pin_text) = store_call
                        .split_once(' ')
                        .unwrap_or_else(|| panic!("{name}: {store_call:?} carries no text"));
                    assert_eq!(pin_region, region_text, "{name}");
                    let port_text = load_region_environment(&pool, region).await.unwrap();
                    assert_eq!(
                        port_text, pin_text,
                        "{name}: the migrated cell is not the byte the pin wrote"
                    );
                } else {
                    let port_row = load_region_environment(&pool, region).await.unwrap();
                    assert_eq!(
                        port_row,
                        stored.unwrap_or(""),
                        "{name}: the load branch wrote nothing back"
                    );
                }
            } else {
                assert!(
                    pin_calls.is_empty(),
                    "{name}: a disabled module loads nothing"
                );
            }
            assert_eq!(
                strings(&load["asset_calls"]),
                *requested.lock().unwrap(),
                "{name}: the asset service calls"
            );

            // The static's sharing: the second load asks nothing, as the
            // port's resolved default also asks nothing.
            if spec["second_load"].as_bool().unwrap_or(false) {
                // The clock goes back to its preset for this phase, as the
                // oracle does, so the recorded boolean measures the second
                // load's 205 on its own and the port answers the same way.
                if preset {
                    module.set_framets(PRESET_FRAMETS);
                }
                let framets_before = module.framets();
                let requested_second = Arc::clone(&requested);
                let (second, second_logs) =
                    capture_async(module.region_loaded(
                        Some(&pool),
                        asset_get(requested_second, asset_body.clone()),
                    ))
                    .await;
                second.expect("the port's second load answered");
                let second = &observed["second_load"];
                assert!(second["thrown"].is_null(), "{name}: the second load threw");
                assert_eq!(
                    second["framets_end_equals_start"], load["framets_end_equals_start"],
                    "{name}: the second load resets the clock the same way"
                );
                if second["framets_end_equals_start"].as_bool().unwrap() {
                    assert_eq!(
                        module.framets(),
                        framets_before,
                        "{name}: the second load kept the clock"
                    );
                } else {
                    assert_eq!(
                        module.framets(),
                        0.0,
                        "{name}: the second load's 205 reset the clock"
                    );
                }
                assert_eq!(
                    strings(&second["service_calls"]),
                    vec![format!("Load {region_text}")],
                    "{name}: the second load reads the row again"
                );
                assert!(
                    second["asset_calls"].as_array().unwrap().is_empty(),
                    "{name}: the static default is not re-fetched"
                );
                assert_eq!(
                    requested.lock().unwrap().len(),
                    1,
                    "{name}: the port's resolved default is not re-fetched either"
                );
                assert_logs(
                    &second_logs,
                    &second["logs"],
                    &format!("{name}: second_load"),
                );
            }

            // The ops.
            let store_throws = spec["store_throws"].as_bool().unwrap_or(false);
            for (index, op_spec) in spec["ops"].as_array().unwrap().iter().enumerate() {
                let op_observed = &observed["ops"][index];
                let kind = op_spec["kind"].as_str().unwrap();
                let op_name = format!("{name}: op {index} ({kind})");
                if store_throws {
                    // The pin's fake service throws where the port's writer
                    // fails the write; the port's failure path is the
                    // trigger-backed unit test, and this op records the
                    // pin's catch semantics: the counter keeps its
                    // increment, the old environment stays and the 241
                    // reset is skipped.
                    assert!(
                        op_observed["thrown"].is_null(),
                        "{op_name}: the pin caught the throw"
                    );
                    assert_eq!(
                        op_observed["version"].as_i64(),
                        Some(0),
                        "{op_name}: 234-235 ran"
                    );
                    assert!(
                        op_observed["region_env"].is_null(),
                        "{op_name}: 239 was not reached"
                    );
                    assert!(
                        op_observed["framets_end_equals_start"].as_bool().unwrap(),
                        "{op_name}: 241 was skipped"
                    );
                    let messages: Vec<&str> = op_observed["logs"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|row| row["message"].as_str().unwrap())
                        .collect();
                    assert!(
                        messages.iter().any(|message| message
                            .contains("failed to store Environment fixture store failure")),
                        "{op_name}: the catch logged the failure, got {messages:?}"
                    );
                    continue;
                }
                // The clock goes back to its preset before the op runs, as
                // the oracle does, so framets_before is the preset and
                // either recorded answer pins the port: kept means the
                // port's 241 did not run, 0.0 means it did.
                if preset {
                    module.set_framets(PRESET_FRAMETS);
                }
                let framets_before = module.framets();
                let op_logs = match kind {
                    "store" => {
                        let mut environment = ViewerEnvironment::new();
                        environment.day_length = op_spec["day_length"].as_i64().unwrap() as i32;
                        environment.day_offset = op_spec["day_offset"].as_i64().unwrap() as i32;
                        let ((), logs) =
                            capture_async(module.store_on_region(&pool, Some(&mut environment)))
                                .await;
                        logs
                    }
                    "store-null" => {
                        let ((), logs) = capture_async(module.store_on_region(&pool, None)).await;
                        logs
                    }
                    "reset" => {
                        let target = if op_spec["other_region"].as_bool().unwrap_or(false) {
                            other_region
                        } else {
                            region
                        };
                        let ((), logs) =
                            capture_async(module.reset_environment_settings(&pool, target)).await;
                        logs
                    }
                    other => panic!("{op_name}: unknown op {other}"),
                };
                assert!(
                    op_observed["thrown"].is_null(),
                    "{op_name}: the pin threw out"
                );
                assert_eq!(
                    op_observed["enabled"].as_bool().unwrap(),
                    module.enabled(),
                    "{op_name}"
                );
                assert_eq!(
                    module.region_environment_version(),
                    op_observed["version"].as_i64().unwrap() as i32,
                    "{op_name}: the counter"
                );
                assert_env(
                    module.region_environment(),
                    &op_observed["region_env"],
                    "{op_name}: region_env",
                );
                assert_env(
                    module.default_environment(),
                    &op_observed["default_env"],
                    "{op_name}: default_env",
                );
                if op_observed["framets_end_equals_start"].as_bool().unwrap() {
                    assert_eq!(
                        module.framets(),
                        framets_before,
                        "{op_name}: the clock was kept"
                    );
                } else {
                    assert_eq!(module.framets(), 0.0, "{op_name}: 241 reset the clock");
                }
                assert_logs(&op_logs, &op_observed["logs"], "{op_name}");
                // The calls: the pin's text is the port's row, byte for byte.
                let pin_calls = strings(&op_observed["service_calls"]);
                let port_row = load_region_environment(&pool, region).await.unwrap();
                match kind {
                    "store" => {
                        assert_eq!(pin_calls.len(), 1, "{op_name}: {pin_calls:?}");
                        let store_call = pin_calls[0]
                            .strip_prefix("Store ")
                            .unwrap_or_else(|| panic!("{op_name}: {:?}", pin_calls[0]));
                        let (pin_region, pin_text) = store_call.split_once(' ').unwrap();
                        assert_eq!(pin_region, region_text, "{op_name}");
                        assert_eq!(
                            port_row, pin_text,
                            "{op_name}: the cell is not the byte the pin wrote"
                        );
                    }
                    "store-null" | "reset" => {
                        if pin_calls.is_empty() {
                            // The disabled module's reset returns at
                            // 252-253: nothing runs and the row stands.
                            assert_eq!(
                                kind, "reset",
                                "{op_name}: a store always reaches the service"
                            );
                            assert!(!module.enabled(), "{op_name}");
                            assert_eq!(
                                port_row,
                                stored.unwrap_or(""),
                                "{op_name}: the row is untouched"
                            );
                        } else {
                            assert_eq!(pin_calls.len(), 1, "{op_name}: {pin_calls:?}");
                            assert_eq!(
                                pin_calls[0],
                                format!("Remove {region_text}"),
                                "{op_name}: the module's own row is the one removed"
                            );
                            assert_eq!(port_row, "", "{op_name}: the row is gone");
                        }
                    }
                    _ => unreachable!(),
                }
            }

            // The lookups, on the fixture's real parcel grid: (5, 0) is
            // West and (9, 0) is East, and the probe's cell is what the land
            // row carries.
            if !spec["lookups"].as_array().unwrap().is_empty() {
                let sqlite = pool.sqlite().unwrap();
                sqlx::raw_sql(PARCEL_SEED).execute(sqlite).await.unwrap();
                for probe in spec["lookups"].as_array().unwrap() {
                    let x = probe["x"].as_f64().unwrap() as f32;
                    let parcel = match x {
                        5.0 => "West",
                        9.0 => "East",
                        other => panic!("{name}: probe {other} is not on the fixture grid"),
                    };
                    sqlx::query("UPDATE land SET environment=? WHERE Name=?")
                        .bind(probe["cell"].as_str())
                        .bind(parcel)
                        .execute(sqlite)
                        .await
                        .unwrap();
                }
                let map = open_stored_parcels_at(
                    Some(&store.connection()),
                    ObjectStoreKind::Sqlite,
                    region,
                    [256, 256],
                    Uuid::nil(),
                    1_700_000_100,
                )
                .await
                .unwrap();
                for (index, probe) in spec["lookups"].as_array().unwrap().iter().enumerate() {
                    let x = probe["x"].as_f64().unwrap() as f32;
                    let y = probe["y"].as_f64().unwrap() as f32;
                    let recorded = &observed["lookups"][index];
                    let got = module.get_environment_at(&map, x, y);
                    assert_env(
                        got.as_deref(),
                        &recorded["environment"],
                        &format!("{name}: lookup ({x}, {y})"),
                    );
                    assert_env(
                        module.get_region_environment(),
                        &recorded["region_environment"],
                        &format!("{name}: lookup ({x}, {y}) region form"),
                    );
                }
            }

            // The getters.
            if !spec["getters"].as_array().unwrap().is_empty() {
                // The position forms look up through a parcel map; with no
                // lookups seeded, the empty map answers the region and the
                // default, which is what the pin's absent land object does.
                let map = crate::parcels::ParcelMap::empty([256, 256]).unwrap();
                for (index, probe_spec) in spec["getters"].as_array().unwrap().iter().enumerate() {
                    let probe = &observed["getters"][index];
                    let kind = probe_spec["probe"].as_str().unwrap();
                    let probe_name = format!("{name}: {kind}");
                    assert_eq!(
                        probe["probe"],
                        Value::String(kind.to_owned()),
                        "{probe_name}"
                    );
                    assert_eq!(
                        probe["deterministic"].as_bool().unwrap(),
                        probe_spec["deterministic"].as_bool().unwrap(),
                        "{probe_name}"
                    );
                    let t_before = probe["t_before"].as_f64().unwrap();
                    let t_after = probe["t_after"].as_f64().unwrap();
                    assert!(
                        t_after >= t_before,
                        "{probe_name}: the window is not ordered"
                    );
                    let deterministic = probe_spec["deterministic"].as_bool().unwrap();
                    let altitude = probe_spec["altitude"].as_f64().unwrap() as f32;
                    let cell_env = if probe_spec["env"].as_str().unwrap() == "cell" {
                        ViewerEnvironment::from_osd_string(probe_spec["cell"].as_str().unwrap())
                            .unwrap_or_else(|| panic!("{probe_name}: the case cell does not parse"))
                    } else {
                        ViewerEnvironment::new()
                    };
                    let env: &ViewerEnvironment = match probe_spec["env"].as_str().unwrap() {
                        "cell" => &cell_env,
                        "default" => module.default_environment().expect("the default resolved"),
                        "region" => module
                            .get_region_environment()
                            .expect("the region environment"),
                        other => panic!("{probe_name}: unknown env {other}"),
                    };
                    let recorded = &probe["output"];
                    match kind {
                        "dayfrac" => {
                            let first = module.get_day_fraction_time(env, t_before);
                            let second = module.get_day_fraction_time(env, t_after);
                            let got = recorded.as_f64().unwrap() as f32;
                            if deterministic {
                                assert_eq!(got, first, "{probe_name}: the recorded day fraction");
                                assert_eq!(
                                    first, second,
                                    "{probe_name}: a deterministic probe moved inside its window"
                                );
                            } else {
                                assert_dayfrac_in_window(got, first, second, &probe_name);
                            }
                        }
                        "daylength" | "dayoffset" => {
                            let got = if kind == "daylength" {
                                module.get_day_length(env)
                            } else {
                                module.get_day_offset(env)
                            };
                            assert_eq!(recorded.as_f64(), Some(f64::from(got)), "{probe_name}");
                        }
                        "sundir" | "sunrot" | "moondir" | "moonrot" => {
                            let geometry = |t: f64| -> Vec<f32> {
                                match kind {
                                    "sundir" => module.get_sun_dir(env, altitude, t).to_vec(),
                                    "sunrot" => module.get_sun_rot(env, altitude, t).to_vec(),
                                    "moondir" => module.get_moon_dir(env, altitude, t).to_vec(),
                                    _ => module.get_moon_rot(env, altitude, t).to_vec(),
                                }
                            };
                            if deterministic {
                                let first = geometry(t_before);
                                let second = geometry(t_after);
                                assert!(
                                    vec_eq(recorded, &first),
                                    "{probe_name}: the recorded {recorded}, the port answered {first:?}"
                                );
                                assert_eq!(
                                    first, second,
                                    "{probe_name}: a deterministic probe moved inside its window"
                                );
                            } else {
                                // The recorded answer must equal the port's
                                // getPositions at a fraction the port's own
                                // formula answers inside the window.
                                assert_eq!(
                                    probe["composition_ok"].as_bool(),
                                    Some(true),
                                    "{probe_name}: the pin's own composition check"
                                );
                                let first = module.get_day_fraction_time(env, t_before);
                                let second = module.get_day_fraction_time(env, t_after);
                                let positions = |frac: f32| -> Vec<f32> {
                                    match kind {
                                        "sundir" => env
                                            .get_positions_sundir(altitude, frac)
                                            .unwrap_or([0.0; 3])
                                            .to_vec(),
                                        "sunrot" => env
                                            .get_positions_sunrot(altitude, frac)
                                            .unwrap_or([0.0, 0.0, 0.0, 1.0])
                                            .to_vec(),
                                        "moondir" => env
                                            .get_positions_moondir(altitude, frac)
                                            .unwrap_or([0.0; 3])
                                            .to_vec(),
                                        _ => env
                                            .get_positions_moonrot(altitude, frac)
                                            .unwrap_or([0.0, 0.0, 0.0, 1.0])
                                            .to_vec(),
                                    }
                                };
                                // The enumeration is bounded the way the
                                // day-fraction probe's is: a window too wide
                                // to enumerate stands the membership check
                                // down rather than walk it.
                                let enumerable = window_enumerable(first, second);
                                let mut found = !enumerable;
                                if enumerable {
                                    for frac in window_fracs(first.min(second), first.max(second)) {
                                        if vec_eq(recorded, &positions(frac)) {
                                            found = true;
                                            break;
                                        }
                                    }
                                }
                                if !found {
                                    panic!(
                                        "{probe_name}: the recorded {recorded} is not the port's geometry at any fraction in [{first}, {second}]; the port answered {:?} at {first} and {:?} at {second}",
                                        positions(first),
                                        positions(second)
                                    );
                                }
                            }
                        }
                        "region-dayfrac" => {
                            let first = module
                                .get_region_day_fraction_time(t_before)
                                .expect("the region environment");
                            let second = module
                                .get_region_day_fraction_time(t_after)
                                .expect("the region environment");
                            let got = recorded.as_f64().unwrap() as f32;
                            assert_dayfrac_in_window(got, first, second, &probe_name);
                        }
                        "region-daylength" | "region-dayoffset" => {
                            let got = if kind == "region-daylength" {
                                module.get_region_day_length()
                            } else {
                                module.get_region_day_offset()
                            }
                            .expect("the region environment");
                            assert_eq!(recorded.as_f64(), Some(f64::from(got)), "{probe_name}");
                        }
                        "region-sundir" | "region-sunrot" | "region-moondir" | "region-moonrot" => {
                            let geometry = |t: f64| -> Vec<f32> {
                                match kind {
                                    "region-sundir" => module
                                        .get_region_sun_dir(altitude, t)
                                        .expect("the region environment")
                                        .to_vec(),
                                    "region-sunrot" => module
                                        .get_region_sun_rot(altitude, t)
                                        .expect("the region environment")
                                        .to_vec(),
                                    "region-moondir" => module
                                        .get_region_moon_dir(altitude, t)
                                        .expect("the region environment")
                                        .to_vec(),
                                    _ => module
                                        .get_region_moon_rot(altitude, t)
                                        .expect("the region environment")
                                        .to_vec(),
                                }
                            };
                            let first = geometry(t_before);
                            let second = geometry(t_after);
                            assert!(
                                vec_eq(recorded, &first),
                                "{probe_name}: the recorded {recorded}, the port answered {first:?}"
                            );
                            assert_eq!(
                                first, second,
                                "{probe_name}: a deterministic probe moved inside its window"
                            );
                        }
                        "pos-daylength" | "pos-dayoffset" => {
                            let position = [
                                probe_spec["x"].as_f64().unwrap() as f32,
                                probe_spec["y"].as_f64().unwrap() as f32,
                                probe_spec["z"].as_f64().unwrap() as f32,
                            ];
                            let got = if kind == "pos-daylength" {
                                module
                                    .get_day_length_at(&map, position)
                                    .expect("the looked-up environment")
                            } else {
                                module
                                    .get_day_offset_at(&map, position)
                                    .expect("the looked-up environment")
                            };
                            assert_eq!(recorded.as_f64(), Some(f64::from(got)), "{probe_name}");
                        }
                        "pos-sundir" | "pos-sunrot" | "pos-moondir" | "pos-moonrot" => {
                            let position = [
                                probe_spec["x"].as_f64().unwrap() as f32,
                                probe_spec["y"].as_f64().unwrap() as f32,
                                probe_spec["z"].as_f64().unwrap() as f32,
                            ];
                            let geometry = |t: f64| -> Vec<f32> {
                                match kind {
                                    "pos-sundir" => module
                                        .get_sun_dir_at(&map, position, t)
                                        .expect("the looked-up environment")
                                        .to_vec(),
                                    "pos-sunrot" => module
                                        .get_sun_rot_at(&map, position, t)
                                        .expect("the looked-up environment")
                                        .to_vec(),
                                    "pos-moondir" => module
                                        .get_moon_dir_at(&map, position, t)
                                        .expect("the looked-up environment")
                                        .to_vec(),
                                    _ => module
                                        .get_moon_rot_at(&map, position, t)
                                        .expect("the looked-up environment")
                                        .to_vec(),
                                }
                            };
                            let first = geometry(t_before);
                            let second = geometry(t_after);
                            assert!(
                                vec_eq(recorded, &first),
                                "{probe_name}: the recorded {recorded}, the port answered {first:?}"
                            );
                            assert_eq!(
                                first, second,
                                "{probe_name}: a deterministic probe moved inside its window"
                            );
                        }
                        other => panic!("{probe_name}: unknown probe {other}"),
                    }
                }
            }

            // The light-share surface (Q569d): the block, the two sends,
            // the round trip and the default-asset bodies, each against the
            // port's own answer and not against a restatement of the pin's.
            for (index, probe_spec) in spec["light_share"].as_array().unwrap().iter().enumerate() {
                let probe = &observed["light_share"][index];
                let probe_name = format!("{name}: light-share probe {index}");
                let kind = probe_spec["kind"].as_str().unwrap();
                match kind {
                    "store-fresh" => {
                        let mut environment = ViewerEnvironment::new();
                        capture_async(module.store_on_region(&pool, Some(&mut environment))).await;
                    }
                    "block" => {
                        let ported = module.make_light_share_data();
                        match probe["block"].as_array() {
                            None => assert!(
                                ported.is_none(),
                                "{probe_name}: the port answered a block where the pin's null was"
                            ),
                            Some(blocks) => {
                                let ported = ported.unwrap_or_else(|| {
                                    panic!("{probe_name}: the port answered no block")
                                });
                                assert_eq!(
                                    blocks.len(),
                                    ported.len(),
                                    "{probe_name}: the parameter list"
                                );
                                for (recorded, ported) in blocks.iter().zip(&ported) {
                                    assert_eq!(
                                        recorded.as_str().unwrap(),
                                        hex_upper(ported),
                                        "{probe_name}: the block is not the pin's bytes"
                                    );
                                }
                            }
                        }
                    }
                    "send" => {
                        // 908-914's choice and the bytes it carries: the
                        // port's block answers `Windlight` and its null
                        // answers `WindlightReset` with the empty list. The
                        // invoice is the pin's `UUID.Random()` per send, so
                        // the recording carries the non-zero flag and the
                        // port's own invoice is a v4 by construction.
                        let ported = module.make_light_share_data();
                        let expected = match &ported {
                            Some(blocks) => format!(
                                "Windlight invoice_nonzero=True params=[{}]",
                                blocks
                                    .iter()
                                    .map(|block| hex_upper(block))
                                    .collect::<Vec<_>>()
                                    .join(",")
                            ),
                            None => "WindlightReset invoice_nonzero=True params=[]".to_owned(),
                        };
                        assert_eq!(probe["sent"].as_str().unwrap(), expected, "{probe_name}");
                    }
                    "send-null" | "send-empty" => {
                        // The null and the empty list are the same arm: the
                        // reset send with no parameter, whatever the row
                        // holds.
                        assert_eq!(
                            probe["sent"].as_str().unwrap(),
                            "WindlightReset invoice_nonzero=True params=[]",
                            "{probe_name}"
                        );
                    }
                    "roundtrip" => {
                        // 318-328 then 330-348 on the pin's own default
                        // word: the word in is the field initialisers, the
                        // word out is the stored row read back through
                        // `ToLightShare`, and the block is the one the store
                        // left for 256's refresh to carry.
                        let default_word = RegionLightShareData::default();
                        assert_word(
                            &probe["word_in"],
                            &default_word,
                            &format!("{probe_name}: word_in"),
                        );
                        capture_async(module.from_light_share(&pool, &default_word)).await;
                        let ported = module.to_light_share();
                        assert_word(
                            &probe["word_out"],
                            &ported,
                            &format!("{probe_name}: word_out"),
                        );
                        let blocks = probe["block"].as_array().unwrap_or_else(|| {
                            panic!("{probe_name}: the block after the round trip")
                        });
                        assert_eq!(blocks.len(), 1, "{probe_name}: one block");
                        assert_eq!(
                            blocks[0].as_str().unwrap(),
                            hex_upper(&light_share_block(&ported)),
                            "{probe_name}: the block is not the stored word's"
                        );
                    }
                    "water-fog-density" => {
                        // TB406's pair, recorded off the coincidence: the
                        // word in is the default's with the recorded
                        // exponent 10, which raises the water fog density to
                        // 1024 — neither of the two densities sqrt and log2
                        // agree on (4 and 16) — and the pin's `MathF.Sqrt`
                        // at 281 answers it back as 32, where a `Log2` port
                        // answers 10. The recorded density is the pin's own
                        // `Pow` (217) answer read out of the stored water
                        // frame, so both halves of the pair are checked on
                        // the port's own path: the density through its
                        // `from_light_share`, the exponent, the word and the
                        // 249-byte block through its `to_light_share` and
                        // block writer.
                        let word = RegionLightShareData {
                            water_fog_density_exponent:
                                probe["word_in"]["water_fog_density_exponent"]
                                    .as_f64()
                                    .expect("the recorded word in carries the exponent")
                                    as f32,
                            ..RegionLightShareData::default()
                        };
                        assert_word(&probe["word_in"], &word, &format!("{probe_name}: word_in"));
                        capture_async(module.from_light_share(&pool, &word)).await;
                        let recorded_density =
                            probe["density"].as_f64().expect("the recorded density") as f32;
                        let environment = module.get_region_environment().unwrap_or_else(|| {
                            panic!("{probe_name}: the port stored no environment")
                        });
                        let frame = environment
                            .cycle
                            .water_track
                            .first()
                            .unwrap_or_else(|| panic!("{probe_name}: the water track is empty"))
                            .frame_name
                            .clone();
                        let (_, water) = environment
                            .cycle
                            .water_frames
                            .iter()
                            .find(|(name, _)| *name == frame)
                            .unwrap_or_else(|| panic!("{probe_name}: no {frame} frame"));
                        assert_eq!(
                            water.water_fog_density, recorded_density,
                            "{probe_name}: the port's density is not the pin's"
                        );
                        let ported = module.to_light_share();
                        assert_word(
                            &probe["word_out"],
                            &ported,
                            &format!("{probe_name}: word_out"),
                        );
                        let blocks = probe["block"].as_array().unwrap_or_else(|| {
                            panic!("{probe_name}: the block after the round trip")
                        });
                        assert_eq!(blocks.len(), 1, "{probe_name}: one block");
                        assert_eq!(
                            blocks[0].as_str().unwrap(),
                            hex_upper(&light_share_block(&ported)),
                            "{probe_name}: the block is not the stored word's"
                        );
                    }
                    "max-altitude-cast" => {
                        // ViewerEnvironment.cs 313's `(ushort)sky.max_y` over
                        // the sixteen recorded shapes, driven through the
                        // port's own `to_light_share` and not through the
                        // helper alone: each shape goes into the sky frame the
                        // pin's lookup at 296-299 reads, where the oracle put
                        // it, and the recorded `ushort` is the port's answer's
                        // counterpart. The `int32` step beside it is compared
                        // in `light_share`'s own test, which is where the
                        // helper lives.
                        let rows = probe["rows"]
                            .as_array()
                            .unwrap_or_else(|| panic!("{probe_name}: the cast probe's rows"));
                        assert!(!rows.is_empty(), "{probe_name}: the pin recorded no shapes");
                        for (index, row) in rows.iter().enumerate() {
                            let row_name = format!("{probe_name} row {index}");
                            let bits = u32::from_str_radix(
                                row["input_bits"].as_str().expect("the row's bits are hex"),
                                16,
                            )
                            .expect("the bits are hexadecimal");
                            let mut environment = ViewerEnvironment::new();
                            environment.from_light_share(&RegionLightShareData::default());
                            let frame = environment
                                .cycle
                                .sky_track0
                                .first()
                                .unwrap_or_else(|| panic!("{row_name}: the sky track is empty"))
                                .frame_name
                                .clone();
                            let (_, sky) = environment
                                .cycle
                                .sky_frames
                                .iter_mut()
                                .find(|(name, _)| *name == frame)
                                .unwrap_or_else(|| panic!("{row_name}: no {frame} frame"));
                            sky.max_y = f32::from_bits(bits);
                            assert_eq!(
                                environment.to_light_share().max_altitude as i64,
                                row["max_altitude"].as_i64().expect("the row's altitude"),
                                "{row_name}: the port's max_altitude is not the pin's"
                            );
                        }
                    }
                    "asset-data" => {
                        let kind = probe_spec["asset_type"].as_i64().unwrap() as i32;
                        let ported = module.get_default_asset_data(kind);
                        match probe["body"].as_str() {
                            None => assert!(
                                ported.is_none(),
                                "{probe_name}: the port answered a body where the pin's null was"
                            ),
                            Some(body) => {
                                let ported = ported.unwrap_or_else(|| {
                                    panic!("{probe_name}: the port answered no body")
                                });
                                assert_eq!(
                                    String::from_utf8(ported).expect("the notation body is text"),
                                    body,
                                    "{probe_name}: the body is not the pin's"
                                );
                            }
                        }
                    }
                    "asset-id" => {
                        let kind = probe_spec["asset_type"].as_i64().unwrap() as i32;
                        assert_eq!(
                            probe["asset"].as_str().unwrap(),
                            module.get_default_asset(kind).as_hyphenated().to_string(),
                            "{probe_name}: the asset id"
                        );
                    }
                    other => panic!("{probe_name}: unknown light-share probe {other}"),
                }
            }
            pool.close().await;
        }
    }

    /// The pin's `Convert.ToHexString`: uppercase, no separator.
    fn hex_upper(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02X}")).collect()
    }

    /// One recorded word against the port's, field by field. Every numeric
    /// field of the pin's `RegionLightShareData` is a `float`, so a recording
    /// carries the f64 widening of an f32, and the comparison happens at f32
    /// width. That is not a tolerance: serde_json's decimal parser is not
    /// always correctly rounded, and measured against this very fixture it
    /// parses `0.029999999329447746` — the exact widening of `0.03f` — to
    /// `0x3F9EB851DFFFFFFF`, one f64 ulp below, where `str::parse` and
    /// `f64::from(0.03f32)` both give `0x3F9EB851E0000000`. Rounding the
    /// recorded number back to f32 is lossless for every value the pin can
    /// produce, so the check stays exact at the width the wire carries, and
    /// the 249-byte block is still compared byte for byte on its own.
    fn assert_word(recorded: &Value, word: &RegionLightShareData, name: &str) {
        let number = |key: &str| -> f32 {
            let value = recorded[key]
                .as_f64()
                .unwrap_or_else(|| panic!("{name}: {key} is not a number"));
            value as f32
        };
        let vector = |key: &str| -> Vec<f32> {
            recorded[key]
                .as_array()
                .unwrap_or_else(|| panic!("{name}: {key} is not an array"))
                .iter()
                .map(|value| value.as_f64().unwrap() as f32)
                .collect()
        };
        let scalar = |key: &str, value: f32| {
            assert_eq!(number(key), value, "{name}: {key}");
        };
        let triple = |key: &str, value: [f32; 3]| {
            assert_eq!(vector(key), value.to_vec(), "{name}: {key}");
        };
        let pair = |key: &str, value: [f32; 2]| {
            assert_eq!(vector(key), value.to_vec(), "{name}: {key}");
        };
        let quad = |key: &str, value: [f32; 4]| {
            assert_eq!(vector(key), value.to_vec(), "{name}: {key}");
        };
        let flag = |key: &str, value: bool| {
            assert_eq!(recorded[key].as_bool(), Some(value), "{name}: {key}");
        };
        triple("water_color", word.water_color);
        scalar(
            "water_fog_density_exponent",
            word.water_fog_density_exponent,
        );
        scalar("underwater_fog_modifier", word.underwater_fog_modifier);
        triple("reflection_wavelet_scale", word.reflection_wavelet_scale);
        scalar("fresnel_scale", word.fresnel_scale);
        scalar("fresnel_offset", word.fresnel_offset);
        scalar("refract_scale_above", word.refract_scale_above);
        scalar("refract_scale_below", word.refract_scale_below);
        scalar("blur_multiplier", word.blur_multiplier);
        pair("big_wave_direction", word.big_wave_direction);
        pair("little_wave_direction", word.little_wave_direction);
        assert_eq!(
            recorded["normal_map_texture"].as_str().unwrap(),
            word.normal_map_texture.as_hyphenated().to_string(),
            "{name}: normal_map_texture"
        );
        quad("horizon", word.horizon);
        scalar("haze_horizon", word.haze_horizon);
        quad("blue_density", word.blue_density);
        scalar("haze_density", word.haze_density);
        scalar("density_multiplier", word.density_multiplier);
        scalar("distance_multiplier", word.distance_multiplier);
        assert_eq!(
            number("max_altitude") as u16,
            word.max_altitude,
            "{name}: max_altitude"
        );
        quad("sun_moon_color", word.sun_moon_color);
        scalar("sun_moon_position", word.sun_moon_position);
        quad("ambient", word.ambient);
        scalar("east_angle", word.east_angle);
        scalar("sun_glow_focus", word.sun_glow_focus);
        scalar("sun_glow_size", word.sun_glow_size);
        scalar("scene_gamma", word.scene_gamma);
        scalar("star_brightness", word.star_brightness);
        quad("cloud_color", word.cloud_color);
        triple("cloud_xy_density", word.cloud_xy_density);
        scalar("cloud_coverage", word.cloud_coverage);
        scalar("cloud_scale", word.cloud_scale);
        triple("cloud_detail_xy_density", word.cloud_detail_xy_density);
        scalar("cloud_scroll_x", word.cloud_scroll_x);
        flag("cloud_scroll_x_lock", word.cloud_scroll_x_lock);
        scalar("cloud_scroll_y", word.cloud_scroll_y);
        flag("cloud_scroll_y_lock", word.cloud_scroll_y_lock);
        flag("draw_classic_clouds", word.draw_classic_clouds);
    }

    /// The recorded geometry against the port's: the pin's writer casts each
    /// component through `double`, and a whole component lands in the JSON as
    /// an integer while the port's value is a float — serde_json compares the
    /// two Number kinds as unequal, so the comparison goes through `as_f64`.
    ///
    /// The widened value then comes back down to `f32`, the domain the pin
    /// computes in. The fixture's digits are the exact widening of the pin's
    /// float, but serde_json 1.0.154's parser misses the correctly rounded
    /// `f64` on some long widenings: measured on this fixture's
    /// `-0.47797495126724243`, which it answers one `f64` ulp below the
    /// widening — `bfde97243fffffff` against `bfde972440000000`, the bits
    /// `str::parse` answers and the pin's `f32` widens to — and an exact `f64`
    /// equality then fails a bit-exact answer. The cast back is exact for any
    /// transcription within a few `f64` ulps of the widening, and an `f32`'s
    /// rounding basin at these magnitudes (~3e-8) is orders of magnitude
    /// wider than the miss, while a formula error moves a component by far
    /// more than an `f32` ulp and still fails.
    fn vec_eq(recorded: &Value, got: &[f32]) -> bool {
        recorded.as_array().is_some_and(|row| {
            row.len() == got.len()
                && row.iter().zip(got).all(|(value, component)| {
                    value
                        .as_f64()
                        .is_some_and(|widened| widened as f32 == *component)
                })
        })
    }
}
