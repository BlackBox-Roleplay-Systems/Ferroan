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
// Ported to Rust for Ferroan from:
//   Source/OpenSim.Data.SQLite/SQLiteSimulationData.cs
//   Source/OpenSim.Framework/{LandData,ViewerDaycycle,ViewerEnvironment,ViewerSky,ViewerWater}.cs
//   Source/OpenSim.Region.CoreModules/World/Land/{LandChannel,LandObject,LandManagementModule}.cs
//     (LandChannel.ClearAllEnvironments 216-221 and LandObject.StoreEnvironment
//       2152-2168 are Q716's parcel-environment clear, with the store's own
//       environment column at SQLiteSimulationData.cs 1528 and its load at
//       2077-2096)
//   Source/OpenSim.Data.MySQL/MySQLSimulationData.cs (LoadLandObjects, BuildLandData)
//   Source/OpenSim.Data.PGSQL/PGSQLSimulationData.cs (LoadLandObjects, BuildLandData)
//   KanikaBreed/OpenSim-Tranquillity @ c401bceecd1684832ae8ba86a31b5ee01a4ded7b
//   MySQL and PostgreSQL land load: OpenSim-NGC/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Land rows and the immutable region parcel map, in four-metre cells.
//!
//! SQLite reads `Desc`. MySQL and PostgreSQL read `Description`
//! (`MySQLSimulationData.BuildLandData`, `PGSQLSimulationData.BuildLandData`).
//! Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4`.

pub mod access;
pub mod buy;
pub mod buy_pass;
pub mod cap_body;
pub mod clear;
pub mod divide;
pub mod edit;
pub mod god;
pub mod info;
pub mod join;
pub mod oar;
mod overlay;
mod owners;
pub mod ownership;
mod properties;
pub mod returning;
pub mod set_home;
pub(crate) mod vector_text;

pub(crate) use oar::installed_oar;
pub use oar::{OarParcel, OarParcelError, ParcelLoad, ParcelOptions, load_parcels};
pub use overlay::OverlayPacket;
pub(crate) use owners::object_owners;
pub use owners::{OwnerEntry, ParcelOwners, object_owner_reply};
pub(crate) use properties::{
    LivePrim, PosedRoot, TEXT_BYTES, forced_select_ids, format_single, prim_counts, select_over,
};
pub use properties::{ParcelPropertiesSend, ParcelRegion, PrimCounts, PropertiesRequest};

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ferroan_db::{Backend, Pool};
use ferroan_diag::{Kind, REGION_PARCEL_ACCESS, REGION_PARCEL_BYTES, REGION_PARCELS};
use ferroan_llsd::Llsd;

use crate::objects::ObjectStoreKind;
use crate::row_cell::{Cell, CellRow};
use crate::viewer_environment::ViewerEnvironment;
use futures_util::TryStreamExt;
use serde_json::Value;
use sqlx::{Row, SqliteConnection, SqlitePool, sqlite::SqliteRow};
use uuid::Uuid;

const MAX_PARCELS: i64 = 65_536;
const MAX_ACCESS: i64 = 65_536;
const MAX_BYTES: i64 = 64 * 1024 * 1024;

/// `LandData.EnvironmentVersion` with no environment: `LandObject.StoreEnvironment`
/// (`LandObject.cs` 2156-2157) sets it to `-1` for a null `ViewerEnvironment`,
/// the store load writes the same `-1` for a null or empty `environment` cell
/// (`SQLiteSimulationData.cs` 2077-2089, the column at 1528) and this crate's own
/// load writes it at 1433-1434 and 1628-1629. It is also the value a fresh
/// parcel starts at
/// (`LandData.cs` 741, 753-754), so a parcel that never held an environment is
/// the one [`ParcelMap::clear_environments`] does not count.
const NO_ENVIRONMENT_VERSION: i32 = -1;

#[derive(Debug, thiserror::Error)]
pub enum ParcelError {
    #[error("parcel store: {0}")]
    Store(#[from] ferroan_db::DbError),
    #[error("parcel query: {0}")]
    Query(#[from] sqlx::Error),
    #[error("invalid parcel column {0}")]
    Column(&'static str),
    #[error("parcel store exceeds {0}")]
    Limit(&'static str),
    #[error(transparent)]
    Size(#[from] crate::TerrainError),
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub struct LandAccess {
    pub agent: Uuid,
    pub flags: u32,
    pub expires: i32,
}

/// The `music_url` field's test-only reader: the JSON text into one shared
/// allocation, the type the field carries.
#[cfg(test)]
fn music_url_from_json<'de, D>(deserializer: D) -> Result<Arc<str>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Arc::from(
        <String as serde::Deserialize>::deserialize(deserializer)?.as_str(),
    ))
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub struct Parcel {
    pub id: Uuid,
    pub local_id: i32,
    pub owner: Uuid,
    pub group: Uuid,
    pub group_owned: bool,
    pub name: String,
    pub description: String,
    pub area: i32,
    #[cfg_attr(test, serde(default))]
    pub simwide_area: i32,
    pub auction: u32,
    pub category: i32,
    pub claim_date: i32,
    pub claim_price: i32,
    pub sale_price: i32,
    pub status: i32,
    pub flags: u32,
    pub landing_type: u8,
    pub media_auto_scale: u8,
    pub media_id: Uuid,
    pub media_url: String,
    /// The music URL. A reset writes one shared allocation to every parcel of
    /// the region, the way the pin assigns one `string` reference to every
    /// `LandData` (`RemoteAdminPlugin.cs` 2276-2281, 2296-2297;
    /// docs/found/Q696.md), so the stored text does not scale with the parcel
    /// count the way a per-parcel copy would.
    #[cfg_attr(test, serde(deserialize_with = "music_url_from_json"))]
    pub music_url: Arc<str>,
    pub pass_hours: f32,
    pub pass_price: i32,
    pub snapshot: Uuid,
    pub dwell: f32,
    pub media_type: String,
    pub media_description: String,
    pub media_size: [i32; 2],
    pub media_loop: bool,
    pub obscure_media: bool,
    pub obscure_music: bool,
    pub see_avs: bool,
    pub any_av_sounds: bool,
    pub group_av_sounds: bool,
    pub location: [f32; 3],
    pub look_at: [f32; 3],
    /// Bounding box from `LandObject.UpdateGeometryValues`, stored when the
    /// land is loaded. A later encode reads these samples.
    #[cfg_attr(test, serde(default))]
    pub aabb_min: [f32; 3],
    #[cfg_attr(test, serde(default))]
    pub aabb_max: [f32; 3],
    pub auth_buyer: Uuid,
    pub other_clean_time: i32,
    #[cfg_attr(test, serde(skip))]
    /// The persisted LLSD text of the loaded viewer environment.
    pub environment: Option<String>,
    pub environment_version: i32,
    pub access: Vec<LandAccess>,
    /// The `Bitmap` column bytes this parcel's land row arrived with
    /// (Q648). The bytes ride the parcel itself, so no second vector in
    /// [`ParcelMap`] can fall out of index alignment with the parcels: an
    /// edit clones the parcel and keeps them, a reconstruction clones them
    /// with it, and the one site that must not carry them — the divide's
    /// created parcel, which has no land row of its own — clears them where
    /// it builds it. The pin's `StoreLandObject` (1073-1127) writes
    /// `land.Bitmap` back whatever an edit changed through `fillLandRow`'s
    /// `row["Bitmap"] = land.Bitmap` (`SQLiteSimulationData.cs` 2446), and
    /// an edit never moves a parcel, so a store write returns the bytes the
    /// load read rather than rebuilding them from the cell grid — the grid's
    /// legacy 512-byte stride and the load's clip are not invertible past a
    /// 256 m region. A generated parcel (`fill_unclaimed`) has no row and
    /// answers `None`; the writer falls back to the 256 m whole-region
    /// bitmap for it. The load's clip bounds these bytes at the region
    /// grid's byte count.
    #[cfg_attr(test, serde(default))]
    pub stored_bitmap: Option<Arc<[u8]>>,
}

impl Parcel {
    /// LandData constructor, then CreateDefaultParcel's estate owner and claim time.
    fn estate_land(owner: Uuid, claim_date: i32) -> Self {
        Self {
            id: Uuid::new_v4(),
            owner,
            claim_date,
            name: "Your Parcel".into(),
            landing_type: 2,
            flags: 1 | 2 | 8 | 64 | (1 << 13) | (1 << 27) | (1 << 29),
            media_type: "none/none".into(),
            see_avs: true,
            any_av_sounds: true,
            group_av_sounds: true,
            environment_version: -1,
            local_id: 0,
            group: Uuid::nil(),
            group_owned: false,
            description: String::new(),
            area: 0,
            simwide_area: 0,
            auction: 0,
            category: 0,
            claim_price: 0,
            sale_price: 0,
            status: 0,
            media_auto_scale: 0,
            media_id: Uuid::nil(),
            media_url: String::new(),
            music_url: Arc::from(""),
            pass_hours: 0.0,
            pass_price: 0,
            snapshot: Uuid::nil(),
            dwell: 0.0,
            media_description: String::new(),
            media_size: [0; 2],
            media_loop: false,
            obscure_media: false,
            obscure_music: false,
            location: [0.0; 3],
            look_at: [0.0; 3],
            aabb_min: [0.0; 3],
            aabb_max: [0.0; 3],
            auth_buyer: Uuid::nil(),
            other_clean_time: 0,
            environment: None,
            access: Vec::new(),
            stored_bitmap: None,
        }
    }

    /// `LandObject.StoreEnvironment` (`LandObject.cs` 2152-2168) on this one
    /// `LandData`, the two halves of the pin's method sharing it.
    ///
    /// 2154 reads the version the parcel is about to be stored under, 2155
    /// assigns the cell, 2156-2157 assigns `-1` for a null one while 2160-2161
    /// increment the version and write it back into the environment's own
    /// `version`, and 2163 compares the two to decide whether `UpdateLandObject`
    /// (2165) and `SendLandUpdateToAvatarsOverMe` (2166) run.
    /// [`ParcelMap::clear_environment`] is the null half —
    /// `DeleteExtEnvironmentSettings` 434's `land.StoreEnvironment(null)` — and
    /// [`ParcelMap::store_environment`] the value half, `SetExtEnvironmentSettings`
    /// 625's `lchannel.StoreEnvironment(VEnv)`, so 2163's comparison is written
    /// here once and neither caller restates the arithmetic it decides on.
    ///
    /// The answer is the stored parcel and whether the version moved. The cell
    /// is stored as the LLSD text the `environment` column holds, which is
    /// `ViewerEnvironment.ToOSDString` at the pin
    /// (`SQLiteSimulationData.cs` 2494, the null branch writing the empty string
    /// at 2489) and [`ViewerEnvironment::to_osd_string`] here. 2161's write-back
    /// has to run before that encoding, because the version is not a second
    /// column: this crate's own load reads it back out of the text — the
    /// `environment_version` parser at the `env_version` key `to_osd` writes —
    /// and the pin's load reads `VEnv.version` into `LandData.EnvironmentVersion`
    /// (`SQLiteSimulationData.cs` 2094-2096), so the two agree on what a stored
    /// cell carries.
    fn stored_environment(self, environment: Option<&ViewerEnvironment>) -> (Self, bool) {
        // 2154: `int lastVersion = LandData.EnvironmentVersion`.
        let last = self.environment_version;
        let (cell, version) = match environment {
            // 2155-2157: the null cell, and `-1` with it — the value
            // [`NO_ENVIRONMENT_VERSION`] names, which the store load writes for a
            // null or empty column (2077-2089) and a fresh parcel starts at.
            None => (None, NO_ENVIRONMENT_VERSION),
            Some(environment) => {
                // 2160-2161: `++LandData.EnvironmentVersion`, then
                // `VEnv.version = LandData.EnvironmentVersion`. The pin's `++` is
                // unchecked — C# `int` arithmetic wraps by default — so this wraps
                // too and answers a version rather than refusing one: the column
                // came from outside, 2163 still compares unequal at the wrap, and
                // a checked add here would invent a failure the pin cannot
                // produce and no caller could answer.
                let version = self.environment_version.wrapping_add(1);
                let mut stored = environment.clone();
                stored.version = version;
                (Some(stored.to_osd_string()), version)
            }
        };
        // 2163: `if (lastVersion != LandData.EnvironmentVersion)`.
        (
            Self {
                environment: cell,
                environment_version: version,
                ..self
            },
            last != version,
        )
    }
}

struct StoredParcel {
    data: Parcel,
    bitmap: Vec<u8>,
}

/// `PermissionsModule.IsAdministrator`, supplied by the region: the force
/// owner's gate (`LandManagementModule.cs` 1731). The default answers false.
/// The region installs `StaffGate`'s god rule.
pub type Administrator = Arc<dyn Fn(Uuid) -> bool + Send + Sync>;

/// The settings rule behind `ScenePresence.IsGod`, supplied by the region from
/// `StaffGate::is_god_mode` (`ferroan-region`'s `staff.rs` 966–969): the
/// constructor's value folded from `implicit_gods` and `automatic_gods` and the
/// rights level, which is not the rule above — the pin reads the two through
/// different objects and they disagree for a grid god who has not turned god
/// mode on. It is **not** what the frame's god gates read any more. The pin's
/// `sp.IsGod` is a field on the presence, written when its `GodController` is
/// built and moved by every later `UpdateGodLevels`, and the frame carries that
/// controller on the viewer's link, the one field all three read: `derez_objects`'
/// trash decision and the god mark's gate (2398) go through `Scene::presence_is_god`;
/// the door reads it inline. What is left on this rule is the object-owner
/// walk (`scene_object_owner.rs` 197, the pin's 1214) and the return context
/// (`PermissionsModule.cs` 1692), and `docs/found/Q858.md` and
/// `docs/found/Q876.md` each name them. The default answers false, which is the
/// pin's starting `IsGod` on the shipped `[Permissions]` section, where neither
/// mode key is on.
pub type GodMode = Arc<dyn Fn(Uuid) -> bool + Send + Sync>;

/// `GodController.UserLevel` (`GodController.cs` 66 and 258-262), supplied by
/// the region: the account level the presence was built with, which login
/// copies from the account and stores as 0 when the account is missing
/// (`ScenePresence.cs` 1208-1218). It is neither rule above — 2562 reads this
/// number on its own, with no config fold, so a grid god on the shipped
/// `[Permissions]` section is not frozen and an estate owner whose account
/// level is 0 is. The default answers `None`, which the gate folds to the 0 a
/// missing account stores.
pub type UserLevel = Arc<dyn Fn(Uuid) -> Option<i32> + Send + Sync>;

/// The three estate flags a parcel edit reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EstateFlags {
    /// `EstateSettings.TaxFree`: the pass and access flags stay out of the
    /// delta when it is set (`LandObject.cs` 661).
    pub tax_free: bool,
    /// `EstateSettings.DenyMinors`, forced onto the parcel's flags (688-693).
    pub deny_minors: bool,
    /// `EstateSettings.DenyAnonymous`, forced onto the parcel's flags (694-699).
    pub deny_anonymous: bool,
}

struct EstateBan {
    /// `EstateSettings.EstateOwner`. Absent from the row keeps the INI owner.
    owner: Uuid,
    /// `EstateSettings.l_EstateManagers`.
    managers: Vec<Uuid>,
    /// `EstateSettings.TaxFree`. Region access control is the only check then.
    tax_free: bool,
    /// `EstateSettings.DenyMinors`, whose getter is `DoDenyMinors &&
    /// m_DenyMinors` and `DoDenyMinors` is a public field defaulting to true
    /// (`EstateSettings.cs` 236-239, 307). `LandObject.UpdateLandProperties`
    /// forces it onto the parcel's flags (688-693).
    deny_minors: bool,
    /// `EstateSettings.DenyAnonymous`, the same shape (156-159, 308). Forced
    /// onto the parcel's flags at 694-699.
    deny_anonymous: bool,
    administrator: Administrator,
    /// `ScenePresence.IsGod`, the god mark's gate (2398), and not the rule
    /// above: see [`GodMode`].
    god_mode: GodMode,
    /// `GodController.UserLevel`, the freeze's gate (2562), and not either
    /// rule above: see [`UserLevel`].
    user_level: UserLevel,
}

impl EstateBan {
    fn fresh(owner: Uuid) -> Self {
        Self {
            owner,
            managers: Vec::new(),
            tax_free: false,
            deny_minors: false,
            deny_anonymous: false,
            administrator: Arc::new(|_| false),
            god_mode: Arc::new(|_| false),
            user_level: Arc::new(|_| None),
        }
    }
}

/// One `XmlRpcResetLand` request's three optional writes
/// (`RemoteAdminPlugin.cs` 2265-2309, Pin10 `7dbaf74dd6`), each parsed by the
/// remote-admin listener before it reaches the frame. A field is `Some` only
/// when the request carried the member and its text parsed: `group` is the
/// `UUID.TryParse` result (2274-2275), `music` the member's text however it
/// came (2276-2281 — an empty or all-whitespace member's text never arrives:
/// the reader captures none for it, the deserializer boxes the null the guard
/// skips, which `reset-land.json` records; `Some("")` stays representable
/// because the pin's setter stores the text any caller hands it), and `flags`
/// the `UInt32.TryParse` result (2283-2284).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetLand {
    /// `LandData.GroupID` (LandData.cs 350-360), which the pin writes whether
    /// or not the parcel is group-owned.
    pub group: Option<Uuid>,
    /// `LandData.MusicURL` (LandData.cs 543-553).
    pub music: Option<String>,
    /// `LandData.Flags` (LandData.cs 410-420), with no masking: the pin's
    /// setter stores the `uint` as it arrives.
    pub flags: Option<u32>,
}

impl ResetLand {
    /// Whether the request asked for any write at all. The pin still calls
    /// `UpdateLandObject` for every parcel when it asked for none (2302), but
    /// that swaps each `LandData` for an identical copy and fires the event a
    /// production region's subscriptions hold — re-storing the same row, which
    /// no caller of this map can read apart — so a request with all three
    /// fields `None` changes nothing a caller can read here
    /// (docs/found/Q696.md records the difference).
    pub fn is_empty(&self) -> bool {
        self.group.is_none() && self.music.is_none() && self.flags.is_none()
    }
}

/// The voice decision one `enable_voice` member carries
/// (`RemoteAdminPlugin.cs` 1098-1117, Q690): the pin reads the member as a bool
/// at 1100 and then, for every parcel of `LandChannel.AllParcels()` (1101),
/// either ORs [`ALLOW_VOICE_CHAT`] and [`USE_ESTATE_VOICE_CHAN`] onto the
/// parcel's `Flags` (1107-1108) or AND-NOTs the same two off (1112-1113), and
/// calls `UpdateLandObject` (1115) whichever branch ran.
///
/// The gate around the loop — `requestData.ContainsKey("enable_voice")` at
/// 1098 — is the parsing body's, not this type's: a request that carried no
/// member leaves every parcel's flags where they stood and never reaches the
/// frame, so [`ParcelVoice`] carries the decision and not its absence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParcelVoice {
    /// `enable_voice` (1100), read by the body's own `GetBoolean` with the
    /// pin's `true` default: `true` sets both bits, `false` clears both.
    pub on: bool,
}

/// `ParcelFlags.AllowVoiceChat`, the first of the two bits
/// `XmlRpcModifyRegionMethod`'s voice half writes
/// (`RemoteAdminPlugin.cs` 1107, 1112; Q690).
///
/// `1 << 29`. The enum is OpenMetaverse's, not the pin's — `enum ParcelFlags`
/// is declared nowhere under the checkout's `Source/` tree — so the number is
/// [`edit::flags::ALLOW_VOICE_CHAT`]'s, which the tree reads out of the shipped
/// `UtopiaSkye.OpenMetaverse 1.2.9` assembly; this alias exists so the voice
/// door's caller names the bit beside the type that carries the decision, and
/// one number stays the source of both.
pub const ALLOW_VOICE_CHAT: u32 = edit::flags::ALLOW_VOICE_CHAT;

/// `ParcelFlags.UseEstateVoiceChan`, the second of the two bits
/// `XmlRpcModifyRegionMethod`'s voice half writes
/// (`RemoteAdminPlugin.cs` 1108, 1113; Q690).
///
/// `1 << 30`, and [`edit::flags::USE_ESTATE_VOICE_CHAN`] for the same reason
/// [`ALLOW_VOICE_CHAT`] is. The two together are `0x6000_0000`
/// (1610612736), the word a parcel's `Flags` carries once voice is on.
pub const USE_ESTATE_VOICE_CHAN: u32 = edit::flags::USE_ESTATE_VOICE_CHAN;

pub struct ParcelMap {
    width: usize,
    /// Shared between a map and every copy [`Self::replaced`] hands out, which
    /// is why an edit costs a parcel vector and not the grid: no edit moves a
    /// parcel's cells, and [`Self::insert`] — the only writer — runs while the
    /// map is under construction and holds the grid alone.
    cells: Arc<[u32]>,
    parcels: Vec<Parcel>,
    /// Shared so a later estate read updates every holder of this map.
    ban: Arc<Mutex<EstateBan>>,
    /// Empty element for this region plus 8192 bytes. Fixed with the map size.
    text_limit: u64,
}

impl ParcelMap {
    pub fn parcels(&self) -> &[Parcel] {
        &self.parcels
    }

    /// The cell grid's side and height, the two `LandBitmap.GetLength` bounds
    /// the geometry walks read (`LandObject.cs` 1219-1223's loop and 197's
    /// index). An empty map answers (0, 0).
    pub fn extents(&self) -> (i32, i32) {
        if self.width == 0 {
            return (0, 0);
        }
        (self.width as i32, (self.cells.len() / self.width) as i32)
    }

    /// Parcel at a four-metre cell, with (0, 0) in the southwest.
    pub fn at_cell(&self, x: usize, y: usize) -> Option<&Parcel> {
        if x >= self.width || y >= self.cells.len() / self.width {
            return None;
        }
        let id = self.cells[y * self.width + x];
        self.parcels.get(id.checked_sub(1)? as usize)
    }

    /// `GetLandObject(float, float)`: truncate to an integer metre, return
    /// nothing outside the region, then index the 4 m cell. An empty land
    /// list is nothing, including inside the region.
    pub fn at_metres(&self, x: f32, y: f32) -> Option<&Parcel> {
        if self.width == 0 || !x.is_finite() || !y.is_finite() {
            return None;
        }
        let x = x as i32;
        let y = y as i32;
        let height = self.cells.len() / self.width;
        let size_x = (self.width * 4) as i32;
        let size_y = (height * 4) as i32;
        if x < 0 || y < 0 || x >= size_x || y >= size_y {
            return None;
        }
        self.at_cell((x / 4) as usize, (y / 4) as usize)
    }

    /// `GetLandObjectClippedXY`, `LandManagementModule.cs` 985-1018 at Pin10:
    /// round each axis to a whole metre, clamp it into the region, then index
    /// the four-metre cell. This is the round-and-clamp form the
    /// `RemoteParcelRequest` cap uses; [`Self::at_metres`] is the truncating
    /// `GetLandObject` and refuses a point outside the region, so a point just
    /// past a border or between cells resolves differently here.
    pub fn at_metres_clipped(&self, x: f32, y: f32) -> Option<&Parcel> {
        if self.width == 0 {
            return None;
        }
        let height = self.cells.len() / self.width;
        let (cx, cy) =
            crate::land_id::clipped_cell(x, y, (self.width * 4) as i32, (height * 4) as i32);
        self.at_cell(cx, cy)
    }

    /// A parcel's `LandData.FakeID`. `LandObject.UpdateGeometryValues`
    /// (`LandObject.cs` 1203-1292 at Pin10) walks the parcel's cells x outer,
    /// y inner, keeps the last marked cell and packs `lastX * LandUnit`,
    /// `lastY * LandUnit` with the region handle. Nothing for a parcel with no
    /// cell, which a lookup-reached parcel never is.
    pub fn parcel_fake_id(&self, region_handle: u64, local_id: i32) -> Option<Uuid> {
        if self.width == 0 {
            return None;
        }
        let height = self.cells.len() / self.width;
        let (lx, ly) = crate::land_id::last_cell(&self.cells, self.width, height, local_id)?;
        Some(crate::land_id::build_fake_parcel_id(
            region_handle,
            (lx * 4) as u32,
            (ly * 4) as u32,
        ))
    }

    /// Every parcel's `LandObject.StartPoint` and `EndPoint`, in this map's own
    /// vector order, so a reader can zip the two (Q703).
    ///
    /// `UpdateGeometryValues` (`LandObject.cs` 1203-1275 at Pin10) walks the
    /// parcel's bitmap x outer and y inner, takes the **first** marked cell as
    /// `m_startPoint` (1236-1239, `needFirst`) and the **last** as `m_endPoint`
    /// (1274-1275, `lastX`/`lastY`), each `cell * Constants.LandUnit`. The two
    /// are the bounding box's corners only on a parcel whose cells form a
    /// rectangle: the first marked cell is the smallest x and, at that x, the
    /// smallest y, and the last is the largest x and, at that x, the largest y.
    /// An L-shaped parcel therefore answers a start and an end the box does not
    /// carry, which is why the summary's two columns are read off the walk and
    /// not off [`Parcel::aabb_min`] and [`Parcel::aabb_max`].
    ///
    /// One pass over the grid collects both ends of every parcel at once. A
    /// per-parcel walk would be `parcels × cells` reads — the shape
    /// [`Self::update_geometry`] replaced for the same reason (Q828) — and
    /// `land show`'s summary asks for every parcel's pair in one call. The grid
    /// is at most 1,048,576 cells under `terrain.edge` and the parcel count at
    /// most 65,536 under `region.parcels`, so this pass adds no bound of its own.
    ///
    /// A parcel with no cell, and the slot a join leaves with its local id
    /// zeroed, answers the origin pair: `UpdateGeometryValues`'s `tempArea == 0`
    /// branch (1256-1272) leaves `m_endPoint` at `Vector2.Zero` and never moves
    /// `m_startPoint`, and a zeroed local id marks no cell of its own because
    /// unclaimed cells carry 0 and 0 is not a parcel.
    pub fn parcel_endpoints(&self) -> Vec<crate::land_console::ParcelEndpoints> {
        let mut first: HashMap<u32, (usize, usize)> = HashMap::new();
        let mut last: HashMap<u32, (usize, usize)> = HashMap::new();
        // The checked shape `cell_size` gives: `terrain.edge` refuses a zero
        // width, and a map that somehow holds one answers no cell rather than
        // trapping on the division.
        let height = self.cells.len().checked_div(self.width).unwrap_or(0);
        // x outer, y inner: the pin's `LandBitmap.GetLength(0)` then
        // `GetLength(1)` (1221-1223), over the grid's `y * width + x`.
        for x in 0..self.width {
            for y in 0..height {
                let id = self.cells[y * self.width + x];
                if id == 0 {
                    continue;
                }
                last.insert(id, (x, y));
                first.entry(id).or_insert((x, y));
            }
        }
        self.parcels
            .iter()
            .map(|parcel| {
                let id = u32::try_from(parcel.local_id).ok();
                let end = id.and_then(|id| last.get(&id).copied());
                let start = id.and_then(|id| first.get(&id).copied());
                crate::land_console::ParcelEndpoints {
                    start: start.map_or([0.0, 0.0], |(x, y)| [4.0 * x as f32, 4.0 * y as f32]),
                    end: end.map_or([0.0, 0.0], |(x, y)| {
                        [4.0 * x as f32 + 4.0, 4.0 * y as f32 + 4.0]
                    }),
                }
            })
            .collect()
    }

    /// `m_landList.TryGetValue(localID)`: the stored parcel by its local id.
    /// The UDP parcel packets address the map by this id
    /// (`LandManagementModule.cs` 1687, 2379). An id below 1 answers nothing:
    /// the pin's dictionary never holds one (`AddLandObject` 755 assigns from
    /// `m_lastLandLocalID + 1`, so the first parcel is 1), and a parcel a join
    /// removed keeps its slot with its local id zeroed (`parcels::join`), which
    /// this refusal is what makes unanswerable.
    pub fn by_local_id(&self, local_id: i32) -> Option<&Parcel> {
        if local_id < 1 {
            return None;
        }
        self.parcels
            .iter()
            .find(|parcel| parcel.local_id == local_id)
    }

    /// The only constructor: an empty map over `size` metres, with no parcel
    /// and the estate's default ban list. Crate-visible because a frame test
    /// outside this module builds one to install an administrator rule.
    pub(crate) fn empty(size: [u32; 2]) -> Result<Self, ParcelError> {
        for side in size {
            crate::height::check_edge(i32::try_from(side).unwrap_or(i32::MAX))?;
        }
        let width = size[0] as usize / 4;
        let count = width * (size[1] as usize / 4);
        let cells_y = count.checked_div(width).unwrap_or(0);
        Ok(Self {
            width,
            cells: Arc::from(vec![0; count]),
            parcels: Vec::new(),
            ban: Arc::new(Mutex::new(EstateBan::fresh(Uuid::nil()))),
            text_limit: properties::empty_text_limit(width, cells_y),
        })
    }

    /// The region's default parcel: local id 1 when the map holds it, and the
    /// first parcel otherwise. This is the rule `default_parcel_identity` reads
    /// at startup and D39's ordinary-path write covers — the default
    /// whole-region parcel — so the frame's store-write gate (Q648) and the
    /// region's initial write name the same parcel.
    pub fn default_parcel(&self) -> Option<&Parcel> {
        self.parcels
            .iter()
            .find(|parcel| parcel.local_id == 1)
            .or_else(|| self.parcels.first())
    }

    /// [`Self::default_parcel`]'s local id.
    pub fn default_local_id(&self) -> Option<i32> {
        self.default_parcel().map(|parcel| parcel.local_id)
    }

    /// The `Bitmap` column bytes this parcel's land row arrived with (Q648),
    /// or `None` for a parcel [`Self::fill_unclaimed`] generated, which has no
    /// row. A store write returns these bytes the way the pin's `fillLandRow`
    /// returns `land.Bitmap`, and answers [`Self::cells_bitmap`] for a
    /// generated parcel rather than leaving the payload `None`. The bytes ride
    /// the parcel itself, so this answers what the found parcel carries
    /// whatever a reconstruction did to the vector around it.
    pub fn stored_bitmap(&self, local_id: i32) -> Option<&[u8]> {
        self.parcels
            .iter()
            .find(|parcel| parcel.local_id == local_id)?
            .stored_bitmap
            .as_deref()
    }

    /// The `Bitmap` bytes this parcel's own cells encode, whether or not a row
    /// arrived for it (Q224).
    ///
    /// The same encoding the divide and the join carry — `properties::land_bitmap`
    /// over the grid, which is the pin's `ConvertLandBitmapToBytes` (`LandObject.cs`
    /// 1621) reached from `SetLandBitmap` at 1284 and 1295 and from the join's
    /// master at `LandManagementModule.cs` 1400 — and the bytes are `cells.len() / 8`
    /// long, the region's whole grid.
    ///
    /// A generated parcel needs it because [`Self::fill_unclaimed`] gives it no
    /// row: Q224 opened the store to every parcel, so an edit landing on the
    /// generated remainder queues a write, and a write whose payload is `None`
    /// goes out as the writer's 512-byte whole-region `0xFF` claim — the bytes
    /// Q74's initial write uses for the default parcel, which owns the whole
    /// region and so is right there. A remainder owns only the cells no row
    /// claimed, so the fallback would write a row over its neighbours' cells and
    /// the next load's [`Self::insert`] would keep the first and drop the second
    /// with `ignoring overlapping parcel`. For a parcel that does own the whole
    /// region these bytes are the fallback's, bit for bit.
    pub fn cells_bitmap(&self, local_id: i32) -> Vec<u8> {
        properties::land_bitmap(&self.cells, self.width, local_id.max(0) as u32)
    }

    #[cfg(test)]
    pub(crate) fn set_description(&mut self, local_id: i32, description: String) {
        if let Some(parcel) = self
            .parcels
            .iter_mut()
            .find(|parcel| parcel.local_id == local_id)
        {
            parcel.description = description;
        }
    }

    /// The stored estate row. `owner` of `None` keeps the owner already stored,
    /// which is `[Estates] DefaultEstateOwnerUUID` until this runs.
    pub fn set_estate(&self, owner: Option<Uuid>, managers: Vec<Uuid>, tax_free: bool) {
        let mut ban = self.ban.lock().unwrap_or_else(|poison| poison.into_inner());
        if let Some(owner) = owner {
            ban.owner = owner;
        }
        ban.managers = managers;
        ban.tax_free = tax_free;
    }

    /// `EstateSettings.AddEstateManager` / `RemoveEstateManager` (Q617): the
    /// estate manager delta replaces the list this mirror reads. The region
    /// decides the list — the cap, the duplicate and the zero rules are the
    /// gate's, in `StaffGate::estate_access_delta` — and this carries it to
    /// the parcel edits' `IsEstateManagerOrOwner` read. The row stays shared
    /// through [`Self::replaced`], as [`Self::set_estate`] requires.
    pub fn set_managers(&self, managers: Vec<Uuid>) {
        let mut ban = self.ban.lock().unwrap_or_else(|poison| poison.into_inner());
        ban.managers = managers;
    }

    /// `IsAdministrator`. The region passes the permissions god rule.
    pub fn set_administrator(&self, administrator: Administrator) {
        self.ban
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .administrator = administrator;
    }

    /// The installed administrator rule. The lock is released before the call.
    pub fn is_administrator(&self, agent: Uuid) -> bool {
        let administrator = {
            let ban = self.ban.lock().unwrap_or_else(|poison| poison.into_inner());
            Arc::clone(&ban.administrator)
        };
        administrator(agent)
    }

    /// The settings rule behind `ScenePresence.IsGod` (`GodController.cs` 128).
    /// The region passes `StaffGate::is_god_mode`; the default answers false.
    /// The god mark's gate (`LandManagementModule.cs` 2398) has not read this
    /// since Q858 FIX 3 moved it onto the viewer's own `GodController`, and
    /// neither has the object-permission door or `derez_objects`' trash
    /// decision since Q876's review regression. The type's own doc names all
    /// three readers, and which of the three goes through the helper.
    pub fn set_god_mode(&self, god_mode: GodMode) {
        self.ban
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .god_mode = god_mode;
    }

    /// The installed `IsGod` rule. The lock is released before the call.
    pub fn is_god_mode(&self, agent: Uuid) -> bool {
        let god_mode = {
            let ban = self.ban.lock().unwrap_or_else(|poison| poison.into_inner());
            Arc::clone(&ban.god_mode)
        };
        god_mode(agent)
    }

    /// `GodController.UserLevel`. The region passes the account level it
    /// fetched for the agent; the default answers `None`.
    pub fn set_user_level(&self, user_level: UserLevel) {
        self.ban
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .user_level = user_level;
    }

    /// The installed account-level rule. The lock is released before the call.
    pub fn user_level(&self, agent: Uuid) -> Option<i32> {
        let user_level = {
            let ban = self.ban.lock().unwrap_or_else(|poison| poison.into_inner());
            Arc::clone(&ban.user_level)
        };
        user_level(agent)
    }

    #[cfg(test)]
    pub(crate) fn set_tax_free(&self, tax_free: bool) {
        self.ban
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .tax_free = tax_free;
    }

    /// `EstateSettings.DenyMinors` and `EstateSettings.DenyAnonymous`. The
    /// region installs them from the estate row, as it installs the owner, the
    /// managers and `TaxFree`.
    pub fn set_estate_deny(&self, deny_minors: bool, deny_anonymous: bool) {
        let mut ban = self.ban.lock().unwrap_or_else(|poison| poison.into_inner());
        ban.deny_minors = deny_minors;
        ban.deny_anonymous = deny_anonymous;
    }

    /// `EstateSettings.TaxFree`, `DenyMinors` and `DenyAnonymous`, the three
    /// estate flags `LandObject.UpdateLandProperties` reads (661, 688-699).
    pub fn estate_flags(&self) -> EstateFlags {
        let ban = self.ban.lock().unwrap_or_else(|poison| poison.into_inner());
        EstateFlags {
            tax_free: ban.tax_free,
            deny_minors: ban.deny_minors,
            deny_anonymous: ban.deny_anonymous,
        }
    }

    /// `EstateSettings.IsEstateManagerOrOwner` (`EstateSettings.cs` 376-379):
    /// the estate owner or one of its managers. `PermissionsModule.IsEstateManager`
    /// (674-681) and `LandObject.CanResell` (738-743) read it. `TaxFree` and
    /// the parcel owner are not part of it; [`Self::exempts`] is the wider ban
    /// exemption that includes them.
    pub fn is_estate_staff(&self, agent: Uuid) -> bool {
        let (owner, managers) = {
            let ban = self.ban.lock().unwrap_or_else(|poison| poison.into_inner());
            (ban.owner, ban.managers.clone())
        };
        agent == owner || managers.contains(&agent)
    }

    /// `RegionInfo.EstateSettings.EstateOwner`: the owner an abandoned or
    /// reclaimed parcel returns to (`LandManagementModule.ClientOnParcelAbandonRequest`
    /// 1761 and `ClientOnParcelReclaim` 1785 at Pin10). [`Self::set_estate`]
    /// with `None` keeps this, as the INI owner stands until the estate row
    /// lands.
    pub fn estate_owner(&self) -> Uuid {
        let ban = self.ban.lock().unwrap_or_else(|poison| poison.into_inner());
        ban.owner
    }

    /// `LandObject.ContainsPoint` (399-409): the region bounds first, then the
    /// 4 m cell. A cell another parcel holds is not this parcel's, which is
    /// what the parcel's own bitmap says on a multi-parcel region.
    pub fn contains_point(&self, local_id: i32, x: i32, y: i32) -> bool {
        if self.width == 0 {
            return false;
        }
        let height = self.cells.len() / self.width;
        let size_x = (self.width * 4) as i32;
        let size_y = (height * 4) as i32;
        if x < 0 || y < 0 || x >= size_x || y >= size_y {
            return false;
        }
        // The bounds above keep both coordinates non-negative, so neither
        // conversion can fail; the fallible form is what the lints allow.
        let (Ok(row), Ok(col)) = (usize::try_from(y / 4), usize::try_from(x / 4)) else {
            return false;
        };
        let cell = row * self.width + col;
        self.cells
            .get(cell)
            .is_some_and(|id| *id == u32::try_from(local_id).unwrap_or(u32::MAX))
    }

    /// `LandChannel.UpdateLandObject` (`LandObject.cs` 714), the one stored
    /// parcel replaced.
    ///
    /// The frame holds the map behind an `Arc` and the region holds a reference
    /// into it, so an edit is applied to a copy and the caller swaps the copy
    /// in. The estate row stays shared, as [`Self::set_estate`] requires, and
    /// the cell grid, the width and the text bound carry over unchanged: an
    /// edit stores fields, it never moves a parcel, and the grid is therefore
    /// shared with the copy rather than copied — a whole-region grid is 4 MiB
    /// at the 4096 m edge [`crate::height::check_edge`] allows, and the pin's
    /// `UpdateLandObject` replaces one dictionary entry. Nothing is stored for
    /// an unknown local id.
    ///
    /// The lookup is by value, the way the pin's dictionary is keyed and the
    /// way [`Self::by_local_id`] reads it, and not by position: the caller
    /// found this parcel through that accessor and gated the edit on it, so a
    /// positional index here could answer `None` for a parcel it had just
    /// changed and drop both the edit and the send fan-out without a word.
    /// The load path builds the vector in local-id order — `insert` and
    /// `fill_unclaimed` each assign `parcels.len() + 1` and push — so the two
    /// agree today; this is what keeps them from being able to disagree.
    pub fn replaced(&self, local_id: i32, parcel: Parcel) -> Option<ParcelMap> {
        if parcel.local_id != local_id {
            return None;
        }
        let index = self
            .parcels
            .iter()
            .position(|stored| stored.local_id == local_id)?;
        let mut parcels = self.parcels.clone();
        parcels[index] = parcel;
        Some(Self {
            width: self.width,
            cells: Arc::clone(&self.cells),
            parcels,
            ban: Arc::clone(&self.ban),
            text_limit: self.text_limit,
        })
    }

    /// `LandChannel.ClearAllEnvironments` (`LandChannel.cs` 216-221): every
    /// parcel's stored environment set to null, which
    /// `LandObject.StoreEnvironment` (2152-2168) does by assigning
    /// `LandData.Environment = null` and `LandData.EnvironmentVersion = -1`.
    ///
    /// The answer is the cleared map and the local ids whose version **moved**,
    /// because 2163-2167 runs `UpdateLandObject` and
    /// `SendLandUpdateToAvatarsOverMe` only when
    /// `lastVersion != LandData.EnvironmentVersion`. The returned map is
    /// `UpdateLandObject`'s in-memory half —
    /// `LandManagementModule.UpdateLandObject` (252-275) swapping
    /// `land.LandData` (265) — and the ids drive the frame's send walk,
    /// `send_land_update_over_me`, budgeted at `region.estate-clear-walks`
    /// walks per write; the
    /// event half, `TriggerLandObjectUpdated` (274), which at the pin
    /// persists the cleared environment through
    /// `simDataService.StoreLandObject` (`Scene.cs` 953), has no arm here and
    /// is recorded in docs/found/Q716.md. A parcel that held no environment
    /// already carries `-1` — the store load writes `-1` with a null cell
    /// (`SQLiteSimulationData.cs` 2077-2081) — so it is stored like every
    /// other and counted in neither list. The cell grid, the width, the text
    /// bound and the shared estate row
    /// carry over as [`Self::replaced`] carries them: an environment is a stored
    /// field, and nothing here moves a parcel.
    pub fn clear_environments(&self) -> (ParcelMap, Vec<i32>) {
        let mut parcels = self.parcels.clone();
        let mut moved = Vec::new();
        for parcel in &mut parcels {
            if parcel.environment_version != NO_ENVIRONMENT_VERSION {
                moved.push(parcel.local_id);
            }
            parcel.environment = None;
            parcel.environment_version = NO_ENVIRONMENT_VERSION;
        }
        (
            Self {
                width: self.width,
                cells: Arc::clone(&self.cells),
                parcels,
                ban: Arc::clone(&self.ban),
                text_limit: self.text_limit,
            },
            moved,
        )
    }

    /// `LandObject.StoreEnvironment(null)` (2152-2168) for **one** parcel: the
    /// cell and the version of the parcel `local_id` names, and the id back
    /// when the version moved.
    ///
    /// [`Self::clear_environments`] is the same method run over every parcel by
    /// `LandChannel.ClearAllEnvironments` (`LandChannel.cs` 216-221); this is
    /// the one `DeleteExtEnvironmentSettings` (`EnvironmentModule.cs` 434) runs,
    /// on the single land object `GetLandObject(parcel)` answered. Both assign
    /// the null cell and then `-1` to the version — 2155-2157 — and both run
    /// `UpdateLandObject` (2165) and `SendLandUpdateToAvatarsOverMe` (2166)
    /// only where `lastVersion != LandData.EnvironmentVersion` (2163), so the
    /// `bool` here is that comparison and not a test for a cell having been
    /// there: a parcel that already carried `-1` with a null cell is stored
    /// like every other and moves nothing, which is why the delete of a parcel
    /// with no environment walks no viewer.
    ///
    /// `None` is the pin's `GetLandObject` answering null, or answering a land
    /// object whose `LandData` is null (431-432): nothing is stored, no walk
    /// runs, and the handler still answers its success body (439-446).
    ///
    /// [`Self::store_environment`] is the same method's value half, and both go
    /// through [`Parcel::stored_environment`] so the version arithmetic and 2163's
    /// comparison are one piece of it and not two.
    pub fn clear_environment(&self, local_id: i32) -> Option<(ParcelMap, bool)> {
        let parcel = self.by_local_id(local_id)?.clone();
        let (cleared, moved) = parcel.stored_environment(None);
        let map = self.replaced(local_id, cleared)?;
        Some((map, moved))
    }

    /// `LandObject.StoreEnvironment(VEnv)` (2152-2168) for **one** parcel: the
    /// cell and the version of the parcel `local_id` names, and whether the
    /// version moved.
    ///
    /// [`Self::clear_environment`] is the same method's null half. This is the
    /// value half `SetExtEnvironmentSettings` (`EnvironmentModule.cs` 625) runs
    /// on the land object `GetLandObject(parcel)` answered at 564, behind the
    /// permission gate at 571, and the region's `-1` arm never reaches it: 552
    /// takes the other arm and 619's `StoreOnRegion` is a database row the frame
    /// thread cannot write. Both halves go through
    /// [`Parcel::stored_environment`], so 2160's increment, 2161's write-back
    /// into the environment's own `version` and 2163's comparison are one
    /// arithmetic and not two — and a value cell therefore always moves, because
    /// 2160 writes a version 2154 did not hold, which is why the setter's walk
    /// runs on every store and the delete's runs only where the parcel had
    /// something to clear.
    ///
    /// The environment is borrowed and cloned into the cell. The pin shares the
    /// object between the caller and `LandData.Environment` (2155) and 2161
    /// writes the version into it, and this map stores the encoded text rather
    /// than the object, so the clone is what carries 2161's write into the row.
    /// A caller that mutates its own environment after this returns diverges from
    /// the pin's aliasing and none does — the same note
    /// [`crate::EnvironmentModule::store_on_region`] carries for 239.
    ///
    /// `None` is the pin's `GetLandObject` answering null or answering a land
    /// object whose `LandData` is null (565), which the gate at 565-568 already
    /// refused as
    /// [`EnvironmentCapsWrite::Parcel`](crate::environment_caps::EnvironmentCapsWrite::Parcel);
    /// nothing is stored and no walk runs.
    pub fn store_environment(
        &self,
        local_id: i32,
        environment: &ViewerEnvironment,
    ) -> Option<(ParcelMap, bool)> {
        let parcel = self.by_local_id(local_id)?.clone();
        let (stored, moved) = parcel.stored_environment(Some(environment));
        let map = self.replaced(local_id, stored)?;
        Some((map, moved))
    }

    /// `XmlRpcResetLand`'s parcel loop (`RemoteAdminPlugin.cs` 2291-2305):
    /// every parcel of the region takes the request's writes, in the pin's
    /// field order — music, then group, then flags — and none of the three is
    /// gated on a permission, an estate or the parcel's owner. The result is
    /// the map the frame then holds, the way the pin's `UpdateLandObject`
    /// (LandManagementModule.cs 252-275) leaves each land object holding the
    /// written `LandData`; the pin swaps each `LandData` for a copy of itself
    /// here, which reads the same to every caller but this map.
    pub fn reset_land(&self, reset: &ResetLand) -> ParcelMap {
        // One allocation for the whole region's write, the way the pin assigns
        // one `string` reference to every `LandData` (2296-2297): the stored
        // text is not multiplied by the parcel count (docs/found/Q696.md).
        let music = reset.music.as_deref().map(Arc::from);
        let mut parcels = self.parcels.clone();
        for parcel in &mut parcels {
            if let Some(shared) = &music {
                parcel.music_url = Arc::clone(shared);
            }
            if let Some(group) = reset.group {
                parcel.group = group;
            }
            if let Some(flags) = reset.flags {
                parcel.flags = flags;
            }
        }
        ParcelMap {
            width: self.width,
            cells: Arc::clone(&self.cells),
            parcels,
            ban: Arc::clone(&self.ban),
            text_limit: self.text_limit,
        }
    }

    /// `XmlRpcModifyRegionMethod`'s voice loop
    /// (`RemoteAdminPlugin.cs` 1098-1117, Q690): every parcel of the region
    /// takes both `ParcelFlags` voice bits — ORed on when [`ParcelVoice::on`]
    /// is true, AND-NOTed off when it is false — and the answer is the map the
    /// frame then holds, the way [`Self::reset_land`] answers and the way the
    /// pin's `UpdateLandObject` (LandManagementModule.cs 252-275) leaves each
    /// land object holding the written `LandData`.
    ///
    /// Neither branch is gated on what the parcel already holds: the pin runs
    /// over `LandChannel.AllParcels()` (1101-1103) and writes every one, so a
    /// parcel that already carries both bits answers the same word and one that
    /// carries neither loses nothing to the clear. The pin's `UpdateLandObject`
    /// swaps each `LandData` for a copy of itself here, which reads the same to
    /// every caller but this map. The cell grid, the width, the text bound and
    /// the shared estate row carry over as [`Self::reset_land`] carries them: a
    /// flags write stores a field, and nothing here moves a parcel.
    pub fn set_voice(&self, voice: &ParcelVoice) -> ParcelMap {
        let bits = ALLOW_VOICE_CHAT | USE_ESTATE_VOICE_CHAN;
        let mut parcels = self.parcels.clone();
        for parcel in &mut parcels {
            if voice.on {
                parcel.flags |= bits;
            } else {
                parcel.flags &= !bits;
            }
        }
        ParcelMap {
            width: self.width,
            cells: Arc::clone(&self.cells),
            parcels,
            ban: Arc::clone(&self.ban),
            text_limit: self.text_limit,
        }
    }

    /// `IsBannedFromLand`'s exemptions (`LandObject.cs` 873–885): `TaxFree`,
    /// `IsAdministrator`, `IsEstateManagerOrOwner`, then the parcel owner.
    pub(crate) fn exempts(&self, agent: Uuid, parcel_owner: Uuid) -> bool {
        let (tax_free, owner, managers, administrator) = {
            let ban = self.ban.lock().unwrap_or_else(|poison| poison.into_inner());
            (
                ban.tax_free,
                ban.owner,
                ban.managers.clone(),
                Arc::clone(&ban.administrator),
            )
        };
        tax_free
            || administrator(agent)
            || agent == owner
            || managers.contains(&agent)
            || agent == parcel_owner
    }

    fn insert(&mut self, StoredParcel { mut data, bitmap }: StoredParcel) {
        let indices = bitmap_cells(&bitmap, self.width, self.cells.len());
        if indices.clone().any(|i| self.cells[i] != 0) {
            log::warn!("ignoring overlapping parcel {}", data.id);
            return;
        }
        data.local_id = self.parcels.len() as i32 + 1;
        if data.group_owned {
            data.group = data.owner;
        }
        data.area = 0;
        // The map is under construction here and no replaced copy holds the
        // grid, so `make_mut` writes in place; were one to hold it, the grid
        // would be cloned once rather than written through under it.
        let cells = Arc::make_mut(&mut self.cells);
        for i in indices {
            cells[i] = data.local_id as u32;
            data.area += 16;
        }
        // The row's bitmap bytes ride the parcel itself, so a later store
        // write returns them the way `fillLandRow` returns `land.Bitmap`
        // (Q648), and no second vector can fall out of index alignment with
        // the parcels.
        data.stored_bitmap = Some(Arc::from(bitmap));
        self.parcels.push(data);
    }

    fn fill_unclaimed(&mut self, estate: Uuid, now: i32) {
        let unclaimed = self.cells.iter().filter(|id| **id == 0).count();
        if unclaimed > 0 {
            let id = if self.parcels.len() == 1 {
                // D80: the area and the final live cell map agree. The pin's
                // auto-extend branch (`LandManagementModule.cs` 1923-1945) grows
                // the live grid and the stored bytes alike are left alone: 1944
                // sets `LandObject.LandBitmap` and not `LandData.Bitmap`, and
                // `ForceUpdateLandInfo`, the only thing that syncs the two
                // (`LandObject.cs` 1188-1192), is not called on this branch. So
                // the parcel it grows keeps the bitmap its row or its archive
                // arrived with, and a store write returns those bytes (Q221).
                self.parcels[0].area = (self.cells.len() * 16) as i32;
                1
            } else {
                let mut parcel = Parcel::estate_land(estate, now);
                parcel.local_id = self.parcels.len() as i32 + 1;
                parcel.area = (16 * unclaimed) as i32;
                let id = parcel.local_id as u32;
                // A generated parcel has no land row and so no stored bitmap;
                // its store write answers [`Self::cells_bitmap`] instead of the
                // writer's whole-region fallback, which would claim the cells
                // the rows beside it own (Q224). The pin's auto-create branch
                // (1953-1958) reaches the same bytes the other way:
                // `SetLandBitmap` syncs `LandData.Bitmap` from the live grid
                // (`LandObject.cs` 1342-1346) before `AddLandObject` fires the
                // add that stores it.
                self.parcels.push(parcel);
                id
            };
            for cell in Arc::make_mut(&mut self.cells) {
                if *cell == 0 {
                    *cell = id;
                }
            }
        }
        let mut owned_area = HashMap::new();
        for parcel in &self.parcels {
            *owned_area.entry(parcel.owner).or_insert(0) += parcel.area;
        }
        for parcel in &mut self.parcels {
            parcel.simwide_area = owned_area[&parcel.owner];
        }
    }
}

/// One parcel covering a 256 m region, whose owner may rez on it: `flags`
/// replaces the estate defaults. Region tests compile this crate as a
/// dependency and build frames with it, so `cfg(test)` would hide the
/// constructor — the reason [`TerrainFrame::reprioritize_settings`] is
/// exported the same way. This is a test fixture builder, not a region
/// input: the live parcel map comes from the parcel store at startup.
#[doc(hidden)]
pub fn test_parcel_cover(owner: Uuid, flags: u32) -> ParcelMap {
    let mut parcel = Parcel::estate_land(owner, 1);
    parcel.flags = flags;
    parcel.local_id = 1;
    parcel.area = 256 * 256;
    parcel.simwide_area = parcel.area;
    test_parcel_cover_with(parcel)
}

/// A [`Parcel`] at the estate defaults, exported the way [`test_parcel_cover`] is
/// so a test outside this crate can build one field by field. Every field of the
/// struct is public and its own constructor (`estate_land`, the `LandData`
/// constructor plus `CreateDefaultParcel`'s estate owner and claim time) is not,
/// so this is the door a region test has; [`test_parcel_cover_with`] then takes
/// the parcel it returns.
#[doc(hidden)]
pub fn test_parcel_blank() -> Parcel {
    Parcel::estate_land(Uuid::nil(), 0)
}

/// One parcel covering a 256 m region, carried by the caller instead of built
/// here, so a test that needs a parcel holding the fields some code reads holds
/// the parcel and not a builder's guess at it. The cell grid takes the parcel's
/// own local id and the estate row names its owner, exactly as
/// [`test_parcel_cover`] does, which is what makes
/// [`ParcelMap::parcel_fake_id`] answer the same cell for both: a whole-region
/// parcel's last cell is (63, 63) either way.
///
/// Exported the way [`test_parcel_cover`] is, for the same reason: a region test
/// compiles this crate as a dependency and builds its frame with it, so
/// `cfg(test)` would hide the constructor. This is a test fixture builder, not a
/// region input: the live parcel map comes from the parcel store at startup.
#[doc(hidden)]
pub fn test_parcel_cover_with(parcel: Parcel) -> ParcelMap {
    // INFALLIBLE: 256 is inside the edge range `check_edge` accepts.
    #[allow(clippy::expect_used)]
    let mut map = ParcelMap::empty([256, 256]).expect("region");
    let owner = parcel.owner;
    // INFALLIBLE: a fixture parcel's local id names its cells, and the grid holds
    // it as a `u32`; the id a store read answers is never negative, and a fixture
    // builder sets it.
    #[allow(clippy::expect_used)]
    let local_id = u32::try_from(parcel.local_id).expect("a fixture parcel's local id");
    map.parcels.push(parcel);
    Arc::make_mut(&mut map.cells).fill(local_id);
    map.set_estate(Some(owner), Vec::new(), false);
    map
}

/// One parcel covering a 256 m region at a `LandData.Dwell`, exported the
/// way [`test_parcel_cover`] is: the Q654 dwell wire replay (ferroan-client's
/// circuit test) compiles this crate as a dependency and builds its frame
/// with it, so `cfg(test)` would hide the constructor. This is a test fixture
/// builder, not a region input: the live parcel map comes from the parcel
/// store at startup, and no viewer edit moves `Dwell`.
#[doc(hidden)]
pub fn test_parcel_dwell(owner: Uuid, dwell: f32) -> ParcelMap {
    // INFALLIBLE: 256 is inside the edge range `check_edge` accepts.
    #[allow(clippy::expect_used)]
    let mut map = ParcelMap::empty([256, 256]).expect("region");
    let mut parcel = Parcel::estate_land(owner, 1);
    parcel.local_id = 1;
    parcel.area = 256 * 256;
    parcel.simwide_area = parcel.area;
    parcel.dwell = dwell;
    map.parcels.push(parcel);
    Arc::make_mut(&mut map.cells).fill(1);
    map.set_estate(Some(owner), Vec::new(), false);
    map
}

/// One parcel of the Q654 dwell replay: its local id, its `LandData.Dwell`
/// and the cell rectangles its bitmap marks, in cell coordinates
/// (inclusive `(x0, y0, x1, y1)` pairs over the 4 m grid).
#[cfg(test)]
pub struct DwellCase {
    /// The parcel's `LocalID`, which the map's cell grid stores.
    pub local_id: i32,
    /// The parcel's `LandData.Dwell`, sent in the reply as the packet's
    /// float.
    pub dwell: f32,
    /// The marked cells, as inclusive cell-coordinate rectangles.
    pub rects: Vec<(i32, i32, i32, i32)>,
}

/// The Q654 dwell replay's region map: the fixture's case parcels over a
/// 256 m region, each marking its rectangles and carrying its dwell.
/// `cfg(test)` like [`test_parcel_bands`]: the replay lives in this crate's
/// frame tests, and a fixture builder that writes into `map.cells` stays out
/// of the production library.
#[cfg(test)]
pub fn test_dwell_map(parcels: &[DwellCase]) -> ParcelMap {
    // INFALLIBLE: 256 is inside the edge range `check_edge` accepts.
    #[allow(clippy::expect_used)]
    let mut map = ParcelMap::empty([256, 256]).expect("region");
    for case in parcels {
        let mut parcel = Parcel::estate_land(Uuid::nil(), 1);
        parcel.local_id = case.local_id;
        parcel.dwell = case.dwell;
        map.parcels.push(parcel);
        let width = map.width as i32;
        let cells = Arc::make_mut(&mut map.cells);
        for &(x0, y0, x1, y1) in &case.rects {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let index = (y * width + x) as usize;
                    cells[index] = case.local_id as u32;
                }
            }
        }
    }
    map.set_estate(Some(Uuid::nil()), Vec::new(), false);
    map
}

/// The region map at a grid of `cols × rows` sixteen-metre parcels, every one
/// carrying a stored environment at a version the loader never writes, so a
/// [`Self::clear_environments`] names all of them. The `MAX_PARCELS` bound is
/// the 256 × 256 grid — the 4096 m edge [`crate::height::check_edge`] allows —
/// and that is the map the estate clear's walk budget drives; smaller grids
/// scale the same shape down. `cfg(test)` like [`test_dwell_map`]: a fixture
/// builder that writes into `map.cells` stays out of the production library.
#[cfg(test)]
pub fn test_grid_environment_map(owner: Uuid, cols: usize, rows: usize) -> ParcelMap {
    // INFALLIBLE: the grids this builds keep `cols * 16` and `rows * 16`
    // inside the edge range `check_edge` accepts (16..=4096, a multiple of 16).
    #[allow(clippy::expect_used)]
    let side_x = u32::try_from(cols * 16).expect("grid columns");
    #[allow(clippy::expect_used)]
    let side_y = u32::try_from(rows * 16).expect("grid rows");
    #[allow(clippy::expect_used)]
    let mut map = ParcelMap::empty([side_x, side_y]).expect("region");
    let width = map.width;
    let cell_rows = map.cells.len() / width;
    let cells = Arc::make_mut(&mut map.cells);
    let mut local_id: i32 = 0;
    for py in 0..cell_rows / 4 {
        for px in 0..width / 4 {
            local_id += 1;
            let mut parcel = Parcel::estate_land(owner, 1);
            parcel.local_id = local_id;
            parcel.area = 256;
            parcel.simwide_area = (width * 4 * cell_rows * 4) as i32;
            parcel.environment = Some("a windlight".to_owned());
            parcel.environment_version = local_id;
            map.parcels.push(parcel);
            for y in py * 4..py * 4 + 4 {
                for x in px * 4..px * 4 + 4 {
                    cells[y * width + x] = local_id as u32;
                }
            }
        }
    }
    map.set_estate(Some(owner), Vec::new(), false);
    map
}

/// One band of parcels for [`test_parcel_bands`]: the integer-metre X range a
/// parcel covers across every Y, and the `LandData` values its row carries.
///
/// Exported the way [`test_parcel_cover`] is, because a region's tests compile
/// this crate as a dependency and build frames with it: Q696's reset-land
/// fixture mirror builds its three parcels through it. The band fields are the
/// ones the reset writes carry per parcel; a field they do not hold, the music
/// URL among them, a region's test sets through [`ParcelMap::replaced`] after
/// the build.
pub struct ParcelBand {
    /// Inclusive lower bound in integer metres.
    pub min_x: i32,
    /// Exclusive upper bound in integer metres.
    pub max_x: i32,
    /// `LandData.OwnerID`.
    pub owner: Uuid,
    /// `LandData.GroupID`.
    pub group: Uuid,
    /// `LandData.Flags`.
    pub flags: u32,
    /// `LandData.Name`.
    pub name: String,
}

/// A test fixture builder, not a region input: a region covered by bands of
/// parcels, each covering `[min_x, max_x)` in integer metres across every Y,
/// with nothing outside the bands — so a lookup past the last band answers no
/// parcel, which is the branch `llScriptDanger`'s `parcel == null` reads
/// (`LSLSystemAPI.cs` 11102-11103 at Pin10 `7dbaf74dd6`). The live parcel map
/// comes from the parcel store at startup. This is what the region identity
/// replay (Q459) builds its parcels from, and what Q696's reset-land fixture
/// mirror builds its three-parcel world with; it is exported the way
/// [`test_parcel_cover`] is, for the region tests that compile this crate as a
/// dependency.
pub fn test_parcel_bands(bands: &[ParcelBand]) -> ParcelMap {
    // INFALLIBLE: 256 is inside the edge range `check_edge` accepts.
    #[allow(clippy::expect_used)]
    let mut map = ParcelMap::empty([256, 256]).expect("region");
    let rows = map.cells.len() / map.width;
    for (index, band) in bands.iter().enumerate() {
        // The cell index the map stores is one past the parcel's position, and
        // zero means no parcel (`at_cell` subtracts one and refuses zero).
        let id = (index + 1) as u32;
        let mut parcel = Parcel::estate_land(Uuid::nil(), 1);
        parcel.local_id = id as i32;
        parcel.owner = band.owner;
        parcel.group = band.group;
        parcel.flags = band.flags;
        parcel.name = band.name.clone();
        map.parcels.push(parcel);
        let first = (band.min_x / 4).max(0) as usize;
        let last = ((band.max_x - 1) / 4).clamp(0, map.width as i32 - 1) as usize;
        // The cells are shared through an `Arc` since Q647's row: write them
        // through `make_mut`, the way `test_parcel_cover` does, so the builder
        // works on the unique map it just created and never on a shared copy.
        let cells = Arc::make_mut(&mut map.cells);
        for row in 0..rows {
            for column in first..=last {
                cells[row * map.width + column] = id;
            }
        }
    }
    map.set_estate(Some(Uuid::nil()), Vec::new(), false);
    map
}

/// One band of parcels for [`test_parcel_media_bands`]: the integer-metre X
/// range a parcel covers across every Y, the parcel's own id and owner, and
/// the nine `LandData` fields Q491's four calls read and write.
///
/// [`ParcelBand`] carries the five fields the region identity replay (Q459)
/// needs and no media field, and a band that added them there would re-wrap
/// every literal that replay builds; this is the row's own builder, gated the
/// same way, and its only caller is Q491's parcel media and music replay.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct ParcelMediaBand {
    /// Inclusive lower bound in integer metres.
    pub min_x: i32,
    /// Exclusive upper bound in integer metres.
    pub max_x: i32,
    /// `LandData.GlobalID` (`LandData.cs` 335), the id the pin's receiver
    /// filter compares `ScenePresence.currentParcelUUID` against
    /// (`LSLSystemAPI.cs` 11030).
    pub id: Uuid,
    /// `LandData.OwnerID`.
    pub owner: Uuid,
    /// `LandData.GroupID`.
    pub group: Uuid,
    /// `LandData.IsGroupOwned`, which `HasParcelPowers` (11154) reads.
    pub group_owned: bool,
    /// `LandData.Flags`. The oracle's two bands both carry
    /// `ParcelFlags.AllowOtherScripts` (0x2): a band the part rezzes in must
    /// allow scripts on another owner's land or `PhloxEngine.ParcelAllowsScripts`
    /// (1487-1494) starts the script paused, and the recording's region-start
    /// section reads that grant.
    pub flags: u32,
    /// `LandData.MediaURL` (516).
    pub media_url: String,
    /// `LandData.MediaID` (501).
    pub media_id: Uuid,
    /// `LandData.MediaAutoScale` (486).
    pub media_auto_scale: u8,
    /// `LandData.MediaType` (528).
    pub media_type: String,
    /// `LandData.MediaDescription` (729).
    pub media_description: String,
    /// `LandData.MediaWidth` (199).
    pub media_width: i32,
    /// `LandData.MediaHeight` (183).
    pub media_height: i32,
    /// `LandData.MediaLoop` (167).
    pub media_loop: bool,
    /// `LandData.MusicURL`, the field `llSetParcelMusicURL` writes and
    /// `llGetParcelMusicURL` reads.
    pub music_url: String,
}

/// A test fixture builder, not a region input: the same banded region
/// [`test_parcel_bands`] builds, carrying the media fields Q491's row reads
/// and writes and Q521's three `os*` setters reach through
/// `LandObject.SetMusicUrl` and `SetMediaUrl`. Two callers, so the local ids
/// start at one and not at the pin's zero: Q521's replay compares the
/// recording's `update <localID>` lines by count and not by id for that
/// reason. Each band's parcel is `LandData` at its own `id` and owner, so
/// a lookup by position answers the band the position falls in and the pin's
/// `currentParcelUUID == landData.GlobalID` filter has an id to compare.
/// Nothing outside the bands is a parcel, which is the branch
/// `HasParcelPowers`'s `parcel?.LandData` reads (`LSLSystemAPI.cs` 11151) and
/// the SIP body's `if (land?.LandData == null) return;` (13749).
#[cfg(test)]
pub fn test_parcel_media_bands(bands: &[ParcelMediaBand]) -> ParcelMap {
    // INFALLIBLE: 256 is inside the edge range `check_edge` accepts.
    #[allow(clippy::expect_used)]
    let mut map = ParcelMap::empty([256, 256]).expect("region");
    let rows = map.cells.len() / map.width;
    for (index, band) in bands.iter().enumerate() {
        // The cell index the map stores is one past the parcel's position, and
        // zero means no parcel (`at_cell` subtracts one and refuses zero).
        let id = (index + 1) as u32;
        let mut parcel = Parcel::estate_land(band.owner, 1);
        parcel.local_id = id as i32;
        parcel.id = band.id;
        parcel.group = band.group;
        parcel.group_owned = band.group_owned;
        parcel.flags = band.flags;
        parcel.media_url = band.media_url.clone();
        parcel.media_id = band.media_id;
        parcel.media_auto_scale = band.media_auto_scale;
        parcel.media_type = band.media_type.clone();
        parcel.media_description = band.media_description.clone();
        parcel.media_size = [band.media_width, band.media_height];
        parcel.media_loop = band.media_loop;
        // `Parcel::music_url` is an `Arc<str>` since Q696's retype while the
        // band's own field stays the `String` the recording's bytes decode
        // into, so the fixture shares the band's text into the field.
        parcel.music_url = Arc::from(band.music_url.as_str());
        map.parcels.push(parcel);
        let first = (band.min_x / 4).max(0) as usize;
        let last = ((band.max_x - 1) / 4).clamp(0, map.width as i32 - 1) as usize;
        let cells = Arc::make_mut(&mut map.cells);
        for row in 0..rows {
            for column in first..=last {
                cells[row * map.width + column] = id;
            }
        }
    }
    map.set_estate(Some(Uuid::nil()), Vec::new(), false);
    map
}

/// One rectangle of parcels for [`test_parcel_rects`]: the integer-metre box a
/// parcel covers and the `LandData` values its row carries.
#[cfg(test)]
pub struct ParcelRect {
    /// Inclusive lower bound in integer metres.
    pub min_x: i32,
    /// Inclusive lower bound in integer metres.
    pub min_y: i32,
    /// Exclusive upper bound in integer metres.
    pub max_x: i32,
    /// Exclusive upper bound in integer metres.
    pub max_y: i32,
    /// `LandData.OwnerID`.
    pub owner: Uuid,
    /// `LandData.GroupID`.
    pub group: Uuid,
    /// `LandData.IsGroupOwned`.
    pub group_owned: bool,
    /// `LandData.Name`.
    pub name: String,
}

/// A test fixture builder, not a region input: a 256 m region covered by
/// rectangles, each the box `[min_x, max_x) x [min_y, max_y)` in integer
/// metres, with nothing outside them, so a lookup in a gap answers no parcel —
/// the branch `LandManagementModule.GetLandObject` (1029-1055) takes when its
/// cell holds no local id. The local ids run 1 up in the order the rectangles
/// are given, the order `AddLandObject` (746-828) assigns them at the pin, and
/// the area is the box's, as `UpdateGeometryValues` (1329-1330) leaves it.
/// This is what the object-owners replay (Q655) builds its parcels from, and
/// like [`test_parcel_bands`] it is `cfg(test)`, so it is never part of the
/// library a region links.
#[cfg(test)]
pub fn test_parcel_rects(rects: &[ParcelRect]) -> ParcelMap {
    // INFALLIBLE: 256 is inside the edge range `check_edge` accepts.
    #[allow(clippy::expect_used)]
    let mut map = ParcelMap::empty([256, 256]).expect("region");
    let cells = Arc::make_mut(&mut map.cells);
    for (index, rect) in rects.iter().enumerate() {
        let id = (index + 1) as u32;
        let mut parcel = Parcel::estate_land(Uuid::nil(), 1);
        parcel.local_id = id as i32;
        parcel.owner = rect.owner;
        parcel.group = rect.group;
        parcel.group_owned = rect.group_owned;
        parcel.name = rect.name.clone();
        parcel.area = (rect.max_x - rect.min_x).max(0) * (rect.max_y - rect.min_y).max(0);
        parcel.simwide_area = parcel.area;
        map.parcels.push(parcel);
        for y in rect.min_y.clamp(0, 256)..rect.max_y.clamp(0, 256) {
            for x in rect.min_x.clamp(0, 256)..rect.max_x.clamp(0, 256) {
                cells[(y / 4) as usize * map.width + (x / 4) as usize] = id;
            }
        }
    }
    map.set_estate(Some(Uuid::nil()), Vec::new(), false);
    map
}

/// One `land` row a region held before a load met it, as a fixture records it:
/// the `GlobalID`, `LocalID`, `Name`, `OwnerID` and `Bitmap` bytes
/// `LoadParcels` reads for `LandChannel.AllParcels()`
/// (`ArchiveReadRequest.cs` 905).
#[cfg(test)]
pub struct StoredRow {
    /// `LandData.GlobalID`.
    pub id: Uuid,
    /// `LandData.LocalID`, the slot the land list holds the row in.
    pub local_id: i32,
    /// `LandData.Name`.
    pub name: String,
    /// `LandData.OwnerID`.
    pub owner: Uuid,
    /// The `Bitmap` column bytes the row arrived with.
    pub bitmap: Vec<u8>,
}

/// The fixture's rows as the `OarParcel`s `LoadParcels` takes for
/// `LandChannel.AllParcels()` (905), in the order the land list holds them —
/// the order `Clear` fires the removals in (891-895) and the order
/// `AddLandObject` gave the local ids (746-828).
#[cfg(test)]
pub fn stored_parcels(rows: &[StoredRow]) -> Vec<OarParcel> {
    rows.iter()
        .map(|row| {
            let mut data = Parcel::estate_land(row.owner, 0);
            data.id = row.id;
            data.local_id = row.local_id;
            data.name = row.name.clone();
            OarParcel {
                data,
                bitmap: row.bitmap.clone(),
            }
        })
        .collect()
}

/// The map those rows leave a region holding: the estate and then each row
/// through [`ParcelMap::insert`], and nothing else. No `fill_unclaimed` runs,
/// so a row that overlaps one already inserted is refused exactly as C#'s
/// `AddLandObject` (769-793) refuses it and the seed's holes are the seed's;
/// an empty `rows` gives the bare estate a load with no parcels to merge meets.
/// A region started this way and then loaded is the region the pin's own leg
/// records beside it (Q221).
#[cfg(test)]
pub fn seeded_region(size: [u32; 2], estate: Uuid, rows: &[StoredRow]) -> ParcelMap {
    // INFALLIBLE: the sizes a fixture names are inside check_edge.
    #[allow(clippy::expect_used)]
    let mut map = ParcelMap::empty(size).expect("region size");
    map.set_estate(Some(estate), Vec::new(), false);
    for parcel in stored_parcels(rows) {
        map.insert(StoredParcel {
            data: parcel.data,
            bitmap: parcel.bitmap,
        });
    }
    map
}

#[cfg(test)]
impl ParcelMap {
    /// One parcel covering a 256 m region. `flags` replaces the estate defaults.
    pub(crate) fn test_cover(owner: Uuid, flags: u32) -> Self {
        test_parcel_cover(owner, flags)
    }

    /// The single parcel from [`Self::test_cover`] belongs to this group.
    pub(crate) fn set_group(&mut self, group: Uuid) {
        if let Some(parcel) = self.parcels.first_mut() {
            parcel.group = group;
        }
    }

    /// A 256 m region whose east half holds no parcel: local id 1 covers
    /// x < 128 and the east cells are unmarked. The `ParcelInfoRequest`
    /// gap-cell path (Q701b) needs it: the pin's clipped lookup throws on an
    /// unmarked cell (`m_landList[0]`, a `KeyNotFoundException` its catch does
    /// not take), so a request for the east half answers nothing and caches
    /// nothing.
    pub(crate) fn test_west_only(owner: Uuid) -> Self {
        let mut map = Self::test_east_west(owner, 0);
        let width = map.width;
        let height = map.cells.len() / width;
        let cells = Arc::make_mut(&mut map.cells);
        for y in 0..height {
            for x in width / 2..width {
                cells[y * width + x] = 0;
            }
        }
        map
    }

    /// `AnyAVSounds` and `GroupAVSounds` on the single parcel from
    /// [`Self::test_cover`], which `LandData` loads as true and true
    /// (`ScenePresence.ParcelAllowThisAvatarSounds` reads both).
    pub(crate) fn set_avatar_sounds(&mut self, any: bool, group: bool) {
        if let Some(parcel) = self.parcels.first_mut() {
            parcel.any_av_sounds = any;
            parcel.group_av_sounds = group;
        }
    }

    /// The environment half of [`Self::clear_environments`]'s fixture: a stored
    /// windlight and its version. The store load writes both
    /// (`LandData.Environment` and `LandData.EnvironmentVersion`,
    /// `SQLiteSimulationData.cs` 2094-2096, the null and empty branches above
    /// it writing `-1` with a null cell at 2077-2089) and nothing on a
    /// running region writes them but [`Self::clear_environments`], so a frame
    /// test that wants a parcel with an environment needs this seam and no
    /// other. `index` is a position in the vector, the way
    /// [`Self::test_east_west`] builds it.
    pub(crate) fn set_test_environment(&mut self, index: usize, version: i32, text: Option<&str>) {
        if let Some(parcel) = self.parcels.get_mut(index) {
            parcel.environment = text.map(str::to_owned);
            parcel.environment_version = version;
        }
    }

    /// West of x=128 is local id 1. East is local id 2. Both use `flags`.
    pub(crate) fn test_east_west(owner: Uuid, flags: u32) -> Self {
        let mut map = Self::empty([256, 256]).expect("region");
        let mut west = Parcel::estate_land(owner, 1);
        west.flags = flags;
        west.local_id = 1;
        west.area = 128 * 256;
        west.simwide_area = 256 * 256;
        let mut east = Parcel::estate_land(owner, 1);
        east.id = Uuid::from_u128(2);
        east.flags = flags;
        east.local_id = 2;
        east.area = 128 * 256;
        east.simwide_area = 256 * 256;
        map.parcels.push(west);
        map.parcels.push(east);
        let width = map.width;
        let height = map.cells.len() / width;
        let cells = Arc::make_mut(&mut map.cells);
        for y in 0..height {
            for x in 0..width {
                cells[y * width + x] = if x < width / 2 { 1 } else { 2 };
            }
        }
        map.set_estate(Some(owner), Vec::new(), false);
        map
    }

    /// Three x bands across the 256 m region — west below 100, middle below
    /// 200, east to the edge — each with the `(id, owner)` pair the caller
    /// passes, so a fixture and a pin-side land channel agree by construction.
    /// Q483's `llGetAgentList` recording needs a parcel whose owner differs
    /// from its neighbour's and a pair sharing an owner, so the parcel and
    /// parcel-owner scopes answer different lists; `simwide_area` sums the
    /// areas per owner as [`Self::insert`] does.
    pub(crate) fn test_three_bands(bands: [(Uuid, Uuid); 3]) -> Self {
        let mut map = Self::empty([256, 256]).expect("region");
        let extents = [(0, 100), (100, 200), (200, 256)];
        for (index, ((id, owner), (from, to))) in bands.iter().zip(extents).enumerate() {
            let mut parcel = Parcel::estate_land(*owner, 1);
            parcel.id = *id;
            parcel.local_id = index as i32 + 1;
            parcel.area = (to - from) * 256;
            map.parcels.push(parcel);
        }
        let mut owned_area = HashMap::new();
        for parcel in &map.parcels {
            *owned_area.entry(parcel.owner).or_insert(0) += parcel.area;
        }
        for parcel in &mut map.parcels {
            parcel.simwide_area = owned_area[&parcel.owner];
        }
        let width = map.width;
        let height = map.cells.len() / width;
        let cells = Arc::make_mut(&mut map.cells);
        for y in 0..height {
            for x in 0..width {
                let metres = x as i32 * 4;
                cells[y * width + x] = if metres < 100 {
                    1
                } else if metres < 200 {
                    2
                } else {
                    3
                };
            }
        }
        map.set_estate(None, Vec::new(), false);
        map
    }
}

#[cfg(test)]
pub(crate) fn limit_hits(id: &str, action: &str) -> u64 {
    let needle = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
        .unwrap_or(0)
}

#[cfg(test)]
pub(crate) fn limits_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// ConvertBytesToLandBitmap clips the input first. A resulting 512 bytes
/// has the legacy 64-cell stride even in a larger or rectangular region.
///
/// `width` is the map's cell width. [`ParcelMap::empty`] builds that map
/// only after `terrain.edge`, so the width is 4..=1024. The stride is then
/// never zero, and `n / stride * width` fits in `usize`. The only caller is
/// [`ParcelMap::insert`], which passes `self.width` and `self.cells.len()`.
fn bitmap_cells(
    bytes: &[u8],
    width: usize,
    count: usize,
) -> impl Iterator<Item = usize> + Clone + '_ {
    let len = bytes.len().min(count / 8);
    let stride = if len == 512 { 64 } else { width };
    debug_assert!(len == 0 || width != 0);
    bytes[..len]
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte != 0)
        .flat_map(move |(i, byte)| {
            (0..8).filter_map(move |bit| {
                let n = i * 8 + bit;
                let x = n % stride;
                let cell = n / stride * width + x;
                (byte & (1 << bit) != 0 && x < width && cell < count).then_some(cell)
            })
        })
}

/// Load just this SQLite region. A missing file or absent store has no parcels.
/// When the file has no land row, the generated default still exists only in
/// this map. `store_default_parcel_if_absent` writes that parcel once.
/// Its claim time is the unix seconds of this call.
pub async fn open_parcels(
    connection: Option<&str>,
    region: Uuid,
    size: [u32; 2],
    estate: Uuid,
) -> Result<ParcelMap, ParcelError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32;
    open_parcels_at(connection, region, size, estate, now).await
}

/// [`open_parcels`] with the default parcel's claim time supplied by the caller.
pub async fn open_parcels_at(
    connection: Option<&str>,
    region: Uuid,
    size: [u32; 2],
    estate: Uuid,
    now: i32,
) -> Result<ParcelMap, ParcelError> {
    open_stored_parcels_at(
        connection,
        ObjectStoreKind::Sqlite,
        region,
        size,
        estate,
        now,
    )
    .await
}

/// Load this region's land on SQLite, MySQL or PostgreSQL.
/// A missing file, or an absent store, has no parcels. The generated default
/// exists only in memory. MySQL and PostgreSQL do not insert a row.
pub async fn open_stored_parcels(
    connection: Option<&str>,
    kind: ObjectStoreKind,
    region: Uuid,
    size: [u32; 2],
    estate: Uuid,
) -> Result<ParcelMap, ParcelError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32;
    open_stored_parcels_at(connection, kind, region, size, estate, now).await
}

/// [`open_stored_parcels`] with the default parcel's claim time supplied by the caller.
pub async fn open_stored_parcels_at(
    connection: Option<&str>,
    kind: ObjectStoreKind,
    region: Uuid,
    size: [u32; 2],
    estate: Uuid,
    now: i32,
) -> Result<ParcelMap, ParcelError> {
    let mut map = ParcelMap::empty(size)?;
    map.set_estate(Some(estate), Vec::new(), false);
    if let Some(connection) = connection {
        match kind {
            ObjectStoreKind::Sqlite => {
                if ferroan_db::sqlite_filename(connection)?
                    .try_exists()
                    .map_err(sqlx::Error::Io)?
                {
                    let pool = Pool::open(Backend::Sqlite, connection, &["RegionStore"]).await?;
                    let result = match pool.sqlite() {
                        Some(sqlite) => {
                            load_rows(sqlite, region, map.cells.len() / 8, |row| map.insert(row))
                                .await
                        }
                        None => Err(ParcelError::Column("SQLite provider")),
                    };
                    pool.close().await;
                    result?;
                }
            }
            ObjectStoreKind::Mysql | ObjectStoreKind::Postgres => {
                let backend = match kind {
                    ObjectStoreKind::Mysql => Backend::Mysql,
                    ObjectStoreKind::Postgres => Backend::Postgres,
                    ObjectStoreKind::Sqlite => Backend::Sqlite,
                };
                let pool = Pool::open(backend, connection, &["RegionStore"]).await?;
                let result = load_remote_rows(&pool, kind, region, map.cells.len() / 8, |row| {
                    map.insert(row)
                })
                .await;
                pool.close().await;
                result?;
            }
        }
    }
    map.fill_unclaimed(estate, now);
    Ok(map)
}

const LAND_COLUMNS: &str = "UUID,LocalLandID,Name,Desc,OwnerUUID,IsGroupOwned,Area,AuctionID,Category,ClaimDate,ClaimPrice,GroupUUID,SalePrice,LandStatus,LandFlags,LandingType,MediaAutoScale,MediaTextureUUID,MediaURL,MusicURL,PassHours,PassPrice,SnapshotUUID,Dwell,MediaType,MediaDescription,MediaSize,MediaLoop,ObscureMedia,ObscureMusic,SeeAVs,AnyAVSounds,GroupAVSounds,UserLocationX,UserLocationY,UserLocationZ,UserLookAtX,UserLookAtY,UserLookAtZ,AuthbuyerID,OtherCleanTime,environment";
const REGION_LAND: &str = "FROM land WHERE RegionUUID = ? COLLATE NOCASE";
const REGION_ACCESS: &str = "FROM landaccesslist AS a JOIN land AS l ON a.LandUUID = l.UUID COLLATE NOCASE WHERE l.RegionUUID = ? COLLATE NOCASE";

fn check_limit(id: &'static str, max: i64, observed: i64) -> Result<(), ParcelError> {
    if observed > max {
        ferroan_diag::refuse(id, Kind::Hard, max as u64, observed as u64, "land");
        return Err(ParcelError::Limit(id));
    }
    Ok(())
}

/// Measure only the selected cells, before sqlx materialises their contents.
/// Both preflights and reads see the same SQLite snapshot.
async fn row_budget(
    conn: &mut SqliteConnection,
    columns: &str,
    from: &str,
    region: &str,
    id: &'static str,
    max: i64,
) -> Result<i64, ParcelError> {
    let lengths = columns
        .split(',')
        .map(|column| format!("coalesce(length(CAST({column} AS BLOB)),0)"))
        .collect::<Vec<_>>()
        .join("+");
    let query = format!(
        "SELECT count(*), coalesce(sum(bytes),0) FROM (SELECT {lengths} AS bytes {from} LIMIT {})",
        max + 1
    );
    let (count, bytes): (i64, i64) = sqlx::query_as(&query).bind(region).fetch_one(conn).await?;
    check_limit(id, max, count)?;
    Ok(bytes)
}

async fn load_rows(
    pool: &SqlitePool,
    region: Uuid,
    bitmap_bytes: usize,
    mut visit: impl FnMut(StoredParcel),
) -> Result<(), ParcelError> {
    let region = region.to_string();
    let mut tx = pool.begin().await?;
    let land_bytes = row_budget(
        &mut tx,
        LAND_COLUMNS,
        REGION_LAND,
        &region,
        REGION_PARCELS,
        MAX_PARCELS,
    )
    .await?;
    let access_bytes = row_budget(
        &mut tx,
        "a.LandUUID,a.AccessUUID,a.Flags",
        REGION_ACCESS,
        &region,
        REGION_PARCEL_ACCESS,
        MAX_ACCESS,
    )
    .await?;
    check_limit(REGION_PARCEL_BYTES, MAX_BYTES, land_bytes + access_bytes)?;

    let mut access = HashMap::<Uuid, Vec<LandAccess>>::new();
    {
        let query = format!(
            "SELECT a.LandUUID,a.AccessUUID,a.Flags {REGION_ACCESS} GROUP BY a.LandUUID,a.AccessUUID,a.Flags ORDER BY min(a.rowid)"
        );
        let mut stream = sqlx::query(&query).bind(&region).fetch(&mut *tx);
        while let Some(row) = stream.try_next().await? {
            access
                .entry(uuid(&row, "LandUUID")?)
                .or_default()
                .push(LandAccess {
                    agent: uuid(&row, "AccessUUID")?,
                    flags: integer(&row, "Flags")?,
                    expires: 0,
                });
        }
    }
    {
        // SQLite substr on an empty blob returns NULL. Preserve the empty
        // bitmap and keep a real NULL subject to the required-column check.
        let query = format!(
            "SELECT {LAND_COLUMNS}, CASE WHEN length(Bitmap)=0 THEN Bitmap ELSE substr(Bitmap,1,?) END AS Bitmap {REGION_LAND} ORDER BY rowid"
        );
        let mut stream = sqlx::query(&query)
            .bind(bitmap_bytes as i64)
            .bind(&region)
            .fetch(&mut *tx);
        while let Some(row) = stream.try_next().await? {
            let mut data = build_land_data(&row)?;
            data.access = access.remove(&data.id).unwrap_or_default();
            visit(StoredParcel {
                data,
                bitmap: required(&row, "Bitmap")?,
            });
        }
    }
    tx.commit().await?;
    Ok(())
}

fn required<'r, T: sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>>(
    row: &'r SqliteRow,
    key: &'static str,
) -> Result<T, ParcelError> {
    row.try_get::<Option<T>, _>(key)?
        .ok_or(ParcelError::Column(key))
}

fn uuid(row: &SqliteRow, key: &'static str) -> Result<Uuid, ParcelError> {
    Uuid::parse_str(required::<&str>(row, key)?.trim()).map_err(|_| ParcelError::Column(key))
}

fn integer<T: TryFrom<i64>>(row: &SqliteRow, key: &'static str) -> Result<T, ParcelError> {
    T::try_from(required::<i64>(row, key)?).map_err(|_| ParcelError::Column(key))
}

fn boolean(row: &SqliteRow, key: &'static str) -> Result<bool, ParcelError> {
    match required::<i64>(row, key) {
        Ok(i) => Ok(i != 0),
        Err(ParcelError::Query(sqlx::Error::ColumnDecode { .. })) => {
            let word: &str = required(row, key)?;
            if word.eq_ignore_ascii_case("true") {
                Ok(true)
            } else if word.eq_ignore_ascii_case("false") {
                Ok(false)
            } else {
                Err(ParcelError::Column(key))
            }
        }
        Err(e) => Err(e),
    }
}

fn media_size(text: &str) -> Result<[i32; 2], ParcelError> {
    let mut parts = text.split(',');
    let (Some(w), Some(h)) = (parts.next(), parts.next()) else {
        return Ok([0, 0]);
    };
    let parse = |s: &str| {
        s.trim()
            .parse()
            .map_err(|_| ParcelError::Column("MediaSize"))
    };
    Ok([parse(w)?, parse(h)?])
}

/// Borrow the same day-cycle containers from either stored encoding.
trait EnvironmentNode: Sized {
    fn field(&self, key: &str) -> &Self;
    fn values(&self) -> Option<impl Iterator<Item = &Self>>;
    fn elements(&self) -> &[Self];
    fn string_value(&self) -> Option<&str>;
    fn is_type(&self, name: &str) -> bool {
        self.string_value() == Some(name)
    }
}

impl EnvironmentNode for Llsd {
    fn is_type(&self, name: &str) -> bool {
        self.as_str() == name
    }
    fn field(&self, key: &str) -> &Self {
        self.get(key)
    }
    fn values(&self) -> Option<impl Iterator<Item = &Self>> {
        self.as_map().map(|m| m.values())
    }
    fn elements(&self) -> &[Self] {
        self.as_array()
    }
    fn string_value(&self) -> Option<&str> {
        if let Llsd::String(s) = self {
            Some(s)
        } else {
            None
        }
    }
}

impl EnvironmentNode for Value {
    fn field(&self, key: &str) -> &Self {
        &self[key]
    }
    fn values(&self) -> Option<impl Iterator<Item = &Self>> {
        self.as_object().map(|m| m.values())
    }
    fn elements(&self) -> &[Self] {
        self.as_array().map(Vec::as_slice).unwrap_or_default()
    }
    fn string_value(&self) -> Option<&str> {
        // Empty JSON strings deserialize as an undefined OSD.
        self.as_str().filter(|s| !s.is_empty())
    }
}

fn valid_vectors(node: &impl EnvironmentNode, fields: &[(&str, vector_text::Components)]) -> bool {
    fields.iter().all(|(key, kind)| {
        node.field(key)
            .string_value()
            .is_none_or(|s| vector_text::accepts(s, *kind))
    })
}

/// DayCycle.FromOSD reads every frame and the water track plus four sky tracks.
/// It skips missing or differently typed containers and requires map entries
/// inside the containers it reads. String values for vector and quaternion
/// fields must pass OpenMetaverse's Vector2, Vector3 or Quaternion parser.
/// An empty JSON string is undefined and skips parsing.
fn valid_day_cycle(env: &impl EnvironmentNode) -> bool {
    use vector_text::Components::{Pair, Rotation, Triple};
    let cycle = env.field("day_cycle");
    if let Some(frames) = cycle.field("frames").values() {
        for frame in frames {
            if frame.values().is_none() {
                return false;
            }
            let kind = frame.field("type");
            if kind.is_type("water")
                && !valid_vectors(
                    frame,
                    &[
                        ("normal_scale", Triple),
                        ("water_fog_color", Triple),
                        ("wave1_direction", Pair),
                        ("wave2_direction", Pair),
                    ],
                )
            {
                return false;
            }
            if kind.is_type("sky") {
                if !valid_vectors(
                    frame,
                    &[
                        ("glow", Triple),
                        ("cloud_color", Triple),
                        ("cloud_pos_density1", Triple),
                        ("cloud_pos_density2", Triple),
                        ("cloud_scroll_rate", Pair),
                        ("moon_rotation", Rotation),
                        ("sun_rotation", Rotation),
                    ],
                ) || !valid_vectors(
                    frame.field("legacy_haze"),
                    &[
                        ("ambient", Triple),
                        ("blue_density", Triple),
                        ("blue_horizon", Triple),
                    ],
                ) {
                    return false;
                }
                // SkyData reads the first two absorption layers and one layer
                // each for Mie and Rayleigh scattering, when supplied.
                for (key, count) in [
                    ("absorption_config", 2),
                    ("mie_config", 1),
                    ("rayleigh_config", 1),
                ] {
                    if frame
                        .field(key)
                        .elements()
                        .iter()
                        .take(count)
                        .any(|v| v.values().is_none())
                    {
                        return false;
                    }
                }
            }
        }
    }
    cycle
        .field("tracks")
        .elements()
        .iter()
        .take(5)
        .flat_map(|track| track.elements())
        .all(|entry| entry.values().is_some())
}

fn environment_version(text: &str) -> Option<i32> {
    if text.is_empty() {
        return None;
    }
    let prefix = text.as_bytes();
    let starts = |s: &[u8]| {
        prefix
            .get(..s.len())
            .is_some_and(|v| v.eq_ignore_ascii_case(s))
    };
    let osd = if starts(b"<? llsd/notation") {
        ferroan_llsd::from_notation(prefix).ok()?
    } else if starts(b"<? llsd/binary") {
        ferroan_llsd::from_binary(prefix).ok()?.0
    } else if starts(b"<llsd") || starts(b"<?xml") || starts(b"<? llsd/xml") {
        ferroan_llsd::from_xml(prefix).ok()?
    } else {
        let json: serde_json::Value = serde_json::from_str(text).ok()?;
        if !valid_day_cycle(&json) {
            return None;
        }
        let map = match json {
            Value::Object(map) => map,
            Value::Array(_) | Value::Number(_) => return Some(0),
            _ => return None,
        };
        return Some(match map.get("env_version") {
            None => 1,
            Some(Value::Number(n)) => n
                .as_i64()
                .map(|i| i as i32)
                .unwrap_or_else(|| n.as_f64().unwrap_or_default().round_ties_even() as i32),
            Some(Value::Bool(b)) => i32::from(*b),
            Some(Value::String(s)) => version_from_string(s),
            _ => 0,
        });
    };
    if !valid_day_cycle(&osd) {
        return None;
    }
    Some(if !osd.is_map() {
        0
    } else if osd.has("env_version") {
        match osd.get("env_version") {
            ferroan_llsd::Llsd::Real(r) => r.round_ties_even() as i32,
            ferroan_llsd::Llsd::String(s) => version_from_string(s),
            value => value.as_i32(),
        }
    } else {
        1
    })
}

fn version_from_string(text: &str) -> i32 {
    text.trim()
        .parse::<f64>()
        .map(|n| n.floor() as i32)
        .unwrap_or(0)
}

fn build_land_data(row: &SqliteRow) -> Result<Parcel, ParcelError> {
    let vector = |keys: [&str; 3]| -> Result<Option<[f32; 3]>, sqlx::Error> {
        let mut values = [0.0; 3];
        for (out, key) in values.iter_mut().zip(keys) {
            let Some(v) = row.try_get::<Option<f64>, _>(key)? else {
                return Ok(None);
            };
            *out = v as f32;
        }
        Ok(Some(values))
    };
    let (location, look_at) = vector(["UserLocationX", "UserLocationY", "UserLocationZ"])?
        .zip(vector(["UserLookAtX", "UserLookAtY", "UserLookAtZ"])?)
        .unwrap_or_default();
    let env: Option<String> = row.try_get("environment")?;
    let version = env.as_deref().and_then(environment_version);
    Ok(Parcel {
        id: uuid(row, "UUID")?,
        local_id: integer(row, "LocalLandID")?,
        name: required(row, "Name")?,
        description: required(row, "Desc")?,
        owner: uuid(row, "OwnerUUID")?,
        group_owned: boolean(row, "IsGroupOwned")?,
        area: integer(row, "Area")?,
        auction: integer(row, "AuctionID")?,
        category: i32::from(integer::<i32>(row, "Category")? as i8),
        claim_date: integer(row, "ClaimDate")?,
        claim_price: integer(row, "ClaimPrice")?,
        group: uuid(row, "GroupUUID")?,
        sale_price: integer(row, "SalePrice")?,
        status: i32::from(integer::<i32>(row, "LandStatus")? as i8),
        flags: integer(row, "LandFlags")?,
        landing_type: integer(row, "LandingType")?,
        media_auto_scale: integer(row, "MediaAutoScale")?,
        media_id: uuid(row, "MediaTextureUUID")?,
        media_url: required(row, "MediaURL")?,
        music_url: Arc::from(required::<String>(row, "MusicURL")?.as_str()),
        pass_hours: required::<f64>(row, "PassHours")? as f32,
        pass_price: integer(row, "PassPrice")?,
        snapshot: uuid(row, "SnapshotUUID")?,
        dwell: integer::<i32>(row, "Dwell")? as f32,
        media_type: required(row, "MediaType")?,
        media_description: required(row, "MediaDescription")?,
        media_size: media_size(required(row, "MediaSize")?)?,
        media_loop: boolean(row, "MediaLoop")?,
        obscure_media: boolean(row, "ObscureMedia")?,
        obscure_music: boolean(row, "ObscureMusic")?,
        see_avs: boolean(row, "SeeAVs")?,
        any_av_sounds: boolean(row, "AnyAVSounds")?,
        group_av_sounds: boolean(row, "GroupAVSounds")?,
        location,
        look_at,
        aabb_min: [0.0; 3],
        aabb_max: [0.0; 3],
        auth_buyer: Uuid::parse_str(required::<&str>(row, "AuthbuyerID")?.trim())
            .unwrap_or_default(),
        other_clean_time: integer(row, "OtherCleanTime")?,
        environment: env.filter(|_| version.is_some()),
        environment_version: version.unwrap_or(-1),
        simwide_area: 0,
        access: Vec::new(),
        // The row's bytes ride the parcel in `insert`, the load's one writer.
        stored_bitmap: None,
    })
}

async fn load_remote_rows(
    pool: &Pool,
    kind: ObjectStoreKind,
    region: Uuid,
    bitmap_bytes: usize,
    mut visit: impl FnMut(StoredParcel),
) -> Result<(), ParcelError> {
    let clip = i64::try_from(bitmap_bytes).unwrap_or(i64::MAX);
    let limit = MAX_PARCELS + 1;
    let (land_count, land_bytes, access_count, access_bytes) = match kind {
        ObjectStoreKind::Mysql => {
            let mysql = pool.mysql().ok_or(ParcelError::Column("MySQL provider"))?;
            let region = region.as_hyphenated().to_string();
            let (count, bytes): (i64, i64) = sqlx::query_as(MYSQL_LAND_BUDGET)
                .bind(clip)
                .bind(&region)
                .bind(limit)
                .fetch_one(mysql)
                .await?;
            let (access_count, access_bytes): (i64, i64) = sqlx::query_as(MYSQL_ACCESS_BUDGET)
                .bind(&region)
                .bind(MAX_ACCESS + 1)
                .fetch_one(mysql)
                .await?;
            (count, bytes, access_count, access_bytes)
        }
        ObjectStoreKind::Postgres => {
            let postgres = pool
                .postgres()
                .ok_or(ParcelError::Column("PostgreSQL provider"))?;
            let (count, bytes): (i64, i64) = sqlx::query_as(POSTGRES_LAND_BUDGET)
                .bind(clip)
                .bind(region)
                .bind(limit)
                .fetch_one(postgres)
                .await?;
            let (access_count, access_bytes): (i64, i64) = sqlx::query_as(POSTGRES_ACCESS_BUDGET)
                .bind(region)
                .bind(MAX_ACCESS + 1)
                .fetch_one(postgres)
                .await?;
            (count, bytes, access_count, access_bytes)
        }
        ObjectStoreKind::Sqlite => {
            return Err(ParcelError::Column("SQLite provider"));
        }
    };
    check_limit(REGION_PARCELS, MAX_PARCELS, land_count)?;
    check_limit(REGION_PARCEL_ACCESS, MAX_ACCESS, access_count)?;
    check_limit(REGION_PARCEL_BYTES, MAX_BYTES, land_bytes + access_bytes)?;

    let mut access: HashMap<Uuid, Vec<LandAccess>> = HashMap::new();
    match kind {
        ObjectStoreKind::Mysql => {
            let mysql = pool.mysql().ok_or(ParcelError::Column("MySQL provider"))?;
            let region = region.as_hyphenated().to_string();
            let rows = sqlx::query(MYSQL_ACCESS_SQL)
                .bind(&region)
                .bind(MAX_ACCESS)
                .fetch_all(mysql)
                .await?;
            for row in &rows {
                push_access(&mut access, row)?;
            }
            let parcels = sqlx::query(MYSQL_LAND_SQL)
                .bind(clip)
                .bind(&region)
                .bind(MAX_PARCELS)
                .fetch_all(mysql)
                .await?;
            for row in &parcels {
                visit(remote_parcel(row, &mut access)?);
            }
        }
        ObjectStoreKind::Postgres => {
            let postgres = pool
                .postgres()
                .ok_or(ParcelError::Column("PostgreSQL provider"))?;
            let rows = sqlx::query(POSTGRES_ACCESS_SQL)
                .bind(region)
                .bind(MAX_ACCESS)
                .fetch_all(postgres)
                .await?;
            for row in &rows {
                push_access(&mut access, row)?;
            }
            let parcels = sqlx::query(POSTGRES_LAND_SQL)
                .bind(clip)
                .bind(region)
                .bind(MAX_PARCELS)
                .fetch_all(postgres)
                .await?;
            for row in &parcels {
                visit(remote_parcel(row, &mut access)?);
            }
        }
        ObjectStoreKind::Sqlite => return Err(ParcelError::Column("SQLite provider")),
    }
    Ok(())
}

const MYSQL_LAND_BUDGET: &str = "SELECT COUNT(*), CAST(COALESCE(SUM(bytes),0) AS SIGNED) FROM (SELECT COALESCE(LENGTH(Name),0)+COALESCE(LENGTH(Description),0)+COALESCE(LENGTH(UUID),0)+COALESCE(LENGTH(RegionUUID),0)+COALESCE(LENGTH(OwnerUUID),0)+COALESCE(LENGTH(GroupUUID),0)+COALESCE(LENGTH(MediaTextureUUID),0)+COALESCE(LENGTH(MediaURL),0)+COALESCE(LENGTH(MusicURL),0)+COALESCE(LENGTH(SnapshotUUID),0)+COALESCE(LENGTH(AuthbuyerID),0)+COALESCE(LENGTH(MediaType),0)+COALESCE(LENGTH(MediaDescription),0)+COALESCE(LENGTH(MediaSize),0)+COALESCE(LENGTH(environment),0)+LEAST(COALESCE(LENGTH(Bitmap),0), ?) AS bytes FROM land WHERE RegionUUID = ? LIMIT ?) AS sized";

const MYSQL_ACCESS_BUDGET: &str = "SELECT COUNT(*), CAST(COALESCE(SUM(bytes),0) AS SIGNED) FROM (SELECT COALESCE(LENGTH(a.LandUUID),0)+COALESCE(LENGTH(a.AccessUUID),0)+16 AS bytes FROM landaccesslist AS a JOIN land AS l ON a.LandUUID = l.UUID WHERE l.RegionUUID = ? LIMIT ?) AS sized";

const MYSQL_LAND_SQL: &str = "SELECT UUID, LocalLandID, Name, Description, OwnerUUID, IsGroupOwned, Area, AuctionID, Category, ClaimDate, ClaimPrice, GroupUUID, SalePrice, LandStatus, LandFlags, LandingType, MediaAutoScale, MediaTextureUUID, MediaURL, MusicURL, PassHours, PassPrice, SnapshotUUID, UserLocationX, UserLocationY, UserLocationZ, UserLookAtX, UserLookAtY, UserLookAtZ, AuthbuyerID, OtherCleanTime, Dwell, MediaType, MediaDescription, MediaSize, MediaLoop, ObscureMedia, ObscureMusic, SeeAVs, AnyAVSounds, GroupAVSounds, environment, SUBSTRING(Bitmap, 1, ?) AS Bitmap FROM land WHERE RegionUUID = ? LIMIT ?";

const MYSQL_ACCESS_SQL: &str = "SELECT a.LandUUID, a.AccessUUID, a.Flags, a.Expires FROM landaccesslist AS a JOIN land AS l ON a.LandUUID = l.UUID WHERE l.RegionUUID = ? LIMIT ?";

const POSTGRES_LAND_BUDGET: &str = "SELECT COUNT(*)::bigint, COALESCE(SUM(bytes),0)::bigint FROM (SELECT COALESCE(octet_length(\"Name\"),0)+COALESCE(octet_length(\"Description\"),0)+COALESCE(octet_length(\"MediaURL\"),0)+COALESCE(octet_length(\"MusicURL\"),0)+COALESCE(octet_length(\"MediaType\"),0)+COALESCE(octet_length(\"MediaDescription\"),0)+COALESCE(octet_length(\"MediaSize\"),0)+COALESCE(octet_length(environment),0)+LEAST(COALESCE(octet_length(\"Bitmap\"),0), $1)+128 AS bytes FROM land WHERE \"RegionUUID\" = $2 LIMIT $3) AS sized";

const POSTGRES_ACCESS_BUDGET: &str = "SELECT COUNT(*)::bigint, COALESCE(SUM(32),0)::bigint FROM (SELECT 1 FROM landaccesslist AS a JOIN land AS l ON a.\"LandUUID\" = l.\"UUID\" WHERE l.\"RegionUUID\" = $1 LIMIT $2) AS sized";

const POSTGRES_LAND_SQL: &str = "SELECT \"UUID\", \"LocalLandID\", \"Name\", \"Description\", \"OwnerUUID\", \"IsGroupOwned\", \"Area\", \"AuctionID\", \"Category\", \"ClaimDate\", \"ClaimPrice\", \"GroupUUID\", \"SalePrice\", \"LandStatus\", \"LandFlags\", \"LandingType\", \"MediaAutoScale\", \"MediaTextureUUID\", \"MediaURL\", \"MusicURL\", \"PassHours\", \"PassPrice\", \"SnapshotUUID\", \"UserLocationX\", \"UserLocationY\", \"UserLocationZ\", \"UserLookAtX\", \"UserLookAtY\", \"UserLookAtZ\", \"AuthbuyerID\", \"OtherCleanTime\", \"Dwell\", \"MediaType\", \"MediaDescription\", \"MediaSize\", \"MediaLoop\", \"ObscureMedia\", \"ObscureMusic\", \"SeeAVs\", \"AnyAVSounds\", \"GroupAVSounds\", environment, substring(\"Bitmap\" from 1 for CAST($1 AS integer)) AS \"Bitmap\" FROM land WHERE \"RegionUUID\" = $2 LIMIT $3";

const POSTGRES_ACCESS_SQL: &str = "SELECT a.\"LandUUID\", a.\"AccessUUID\", a.\"Flags\", a.\"Expires\" FROM landaccesslist AS a JOIN land AS l ON a.\"LandUUID\" = l.\"UUID\" WHERE l.\"RegionUUID\" = $1 LIMIT $2";

fn push_access(
    access: &mut HashMap<Uuid, Vec<LandAccess>>,
    row: &impl CellRow,
) -> Result<(), ParcelError> {
    let land = remote_uuid(row, "LandUUID")?;
    access.entry(land).or_default().push(LandAccess {
        agent: remote_uuid(row, "AccessUUID")?,
        flags: u32::try_from(remote_i64(row, "Flags")?)
            .map_err(|_| ParcelError::Column("Flags"))?,
        expires: i32::try_from(remote_i64(row, "Expires")?).unwrap_or(0),
    });
    Ok(())
}

fn remote_parcel(
    row: &impl CellRow,
    access: &mut HashMap<Uuid, Vec<LandAccess>>,
) -> Result<StoredParcel, ParcelError> {
    let id = remote_uuid(row, "UUID")?;
    let env = match row.read_cell("environment").map_err(stored_cell)? {
        Cell::Null | Cell::Missing => None,
        Cell::Text(text) => Some(text),
        _ => return Err(ParcelError::Column("environment")),
    };
    let version = env.as_deref().and_then(environment_version);
    let (location, look_at) = remote_vectors(row)?;
    Ok(StoredParcel {
        data: Parcel {
            id,
            local_id: remote_i32(row, "LocalLandID")?,
            name: remote_text(row, "Name")?,
            description: remote_text(row, "Description")?,
            owner: remote_uuid(row, "OwnerUUID")?,
            group_owned: remote_flag(row, "IsGroupOwned")?,
            area: remote_i32(row, "Area")?,
            auction: u32::try_from(remote_i64(row, "AuctionID")?)
                .map_err(|_| ParcelError::Column("AuctionID"))?,
            category: i32::from(remote_i32(row, "Category")? as i8),
            claim_date: remote_i32(row, "ClaimDate")?,
            claim_price: remote_i32(row, "ClaimPrice")?,
            group: remote_uuid(row, "GroupUUID")?,
            sale_price: remote_i32(row, "SalePrice")?,
            status: i32::from(remote_i32(row, "LandStatus")? as i8),
            flags: u32::try_from(remote_i64(row, "LandFlags")?)
                .map_err(|_| ParcelError::Column("LandFlags"))?,
            landing_type: u8::try_from(remote_i64(row, "LandingType")?)
                .map_err(|_| ParcelError::Column("LandingType"))?,
            media_auto_scale: u8::try_from(remote_i64(row, "MediaAutoScale")?)
                .map_err(|_| ParcelError::Column("MediaAutoScale"))?,
            media_id: remote_uuid(row, "MediaTextureUUID")?,
            media_url: remote_text(row, "MediaURL")?,
            music_url: Arc::from(remote_text(row, "MusicURL")?.as_str()),
            pass_hours: remote_f32(row, "PassHours")?,
            pass_price: remote_i32(row, "PassPrice")?,
            snapshot: remote_uuid(row, "SnapshotUUID")?,
            dwell: remote_f32(row, "Dwell")?,
            media_type: remote_text(row, "MediaType")?,
            media_description: remote_text(row, "MediaDescription")?,
            media_size: media_size(&remote_text(row, "MediaSize")?)?,
            media_loop: remote_flag(row, "MediaLoop")?,
            obscure_media: remote_flag(row, "ObscureMedia")?,
            obscure_music: remote_flag(row, "ObscureMusic")?,
            see_avs: remote_flag_or_false(row, "SeeAVs")?,
            any_av_sounds: remote_flag_or_false(row, "AnyAVSounds")?,
            group_av_sounds: remote_flag_or_false(row, "GroupAVSounds")?,
            location,
            look_at,
            aabb_min: [0.0; 3],
            aabb_max: [0.0; 3],
            auth_buyer: remote_uuid_or_nil(row, "AuthbuyerID")?,
            other_clean_time: remote_i32(row, "OtherCleanTime")?,
            environment: env.filter(|_| version.is_some()),
            environment_version: version.unwrap_or(-1),
            simwide_area: 0,
            access: access.remove(&id).unwrap_or_default(),
            // The row's bytes ride the parcel in `insert`, the load's one
            // writer; `bitmap` carries them until then.
            stored_bitmap: None,
        },
        bitmap: remote_bytes(row, "Bitmap")?,
    })
}

fn remote_vectors(row: &impl CellRow) -> Result<([f32; 3], [f32; 3]), ParcelError> {
    let keys = [
        "UserLocationX",
        "UserLocationY",
        "UserLocationZ",
        "UserLookAtX",
        "UserLookAtY",
        "UserLookAtZ",
    ];
    let mut values = [None; 6];
    for (out, key) in values.iter_mut().zip(keys) {
        *out = match row.read_cell(key).map_err(stored_cell)? {
            Cell::Null => None,
            Cell::Int(value) => Some(value as f32),
            Cell::Float(value) => Some(value as f32),
            Cell::Missing => return Err(ParcelError::Column("UserLocation")),
            _ => return Err(ParcelError::Column("UserLocation")),
        };
    }
    if values.iter().any(Option::is_none) {
        return Ok(([0.0; 3], [0.0; 3]));
    }
    let numbers = values.map(|value| value.unwrap_or(0.0));
    Ok((
        [numbers[0], numbers[1], numbers[2]],
        [numbers[3], numbers[4], numbers[5]],
    ))
}

fn remote_text(row: &impl CellRow, name: &'static str) -> Result<String, ParcelError> {
    match row.read_cell(name).map_err(stored_cell)? {
        Cell::Text(text) => Ok(text),
        _ => Err(ParcelError::Column(name)),
    }
}

fn remote_uuid(row: &impl CellRow, name: &'static str) -> Result<Uuid, ParcelError> {
    match row.read_cell(name).map_err(stored_cell)? {
        Cell::Text(text) => Uuid::parse_str(text.trim()).map_err(|_| ParcelError::Column(name)),
        _ => Err(ParcelError::Column(name)),
    }
}

fn remote_uuid_or_nil(row: &impl CellRow, name: &'static str) -> Result<Uuid, ParcelError> {
    match row.read_cell(name).map_err(stored_cell)? {
        Cell::Null => Ok(Uuid::nil()),
        Cell::Text(text) => Ok(text.trim().parse().unwrap_or_else(|_| Uuid::nil())),
        _ => Err(ParcelError::Column(name)),
    }
}

fn remote_i64(row: &impl CellRow, name: &'static str) -> Result<i64, ParcelError> {
    match row.read_cell(name).map_err(stored_cell)? {
        Cell::Int(value) => Ok(value),
        Cell::Float(value) if value.fract() == 0.0 => Ok(value as i64),
        Cell::Bool(value) => Ok(i64::from(value)),
        _ => Err(ParcelError::Column(name)),
    }
}

fn remote_i32(row: &impl CellRow, name: &'static str) -> Result<i32, ParcelError> {
    i32::try_from(remote_i64(row, name)?).map_err(|_| ParcelError::Column(name))
}

fn remote_f32(row: &impl CellRow, name: &'static str) -> Result<f32, ParcelError> {
    let value = match row.read_cell(name).map_err(stored_cell)? {
        Cell::Int(value) => value as f64,
        Cell::Float(value) => value,
        Cell::Bool(value) => f64::from(u8::from(value)),
        _ => return Err(ParcelError::Column(name)),
    };
    let narrow = value as f32;
    if narrow.is_finite() {
        Ok(narrow)
    } else {
        Err(ParcelError::Column(name))
    }
}

fn remote_flag(row: &impl CellRow, name: &'static str) -> Result<bool, ParcelError> {
    match row.read_cell(name).map_err(stored_cell)? {
        Cell::Int(value) => Ok(value != 0),
        Cell::Float(value) => Ok(value != 0.0),
        Cell::Bool(value) => Ok(value),
        Cell::Text(text) if text.eq_ignore_ascii_case("true") || text == "1" => Ok(true),
        Cell::Text(text) if text.eq_ignore_ascii_case("false") || text == "0" => Ok(false),
        _ => Err(ParcelError::Column(name)),
    }
}

fn remote_flag_or_false(row: &impl CellRow, name: &'static str) -> Result<bool, ParcelError> {
    match row.read_cell(name).map_err(stored_cell)? {
        Cell::Null => Ok(false),
        _ => remote_flag(row, name),
    }
}

fn stored_cell(error: String) -> ParcelError {
    ParcelError::Store(ferroan_db::DbError::Input(error))
}

fn remote_bytes(row: &impl CellRow, name: &'static str) -> Result<Vec<u8>, ParcelError> {
    match row.read_cell(name).map_err(stored_cell)? {
        Cell::Bytes(bytes) => Ok(bytes),
        Cell::Text(text) => Ok(text.into_bytes()),
        _ => Err(ParcelError::Column(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_store::CopiedStore;

    const SEED: &str = include_str!("../../../fixtures/regionstore/parcels.sql");
    const DUMP: &str = include_str!("../../../fixtures/regionstore/parcels.json");

    /// A replacement resolves the parcel by its local id and not by its
    /// position, the way [`ParcelMap::by_local_id`] reads the map and the way
    /// the pin's dictionary is keyed. The load path builds the vector in
    /// local-id order — `insert` and `fill_unclaimed` each assign
    /// `parcels.len() + 1` and push — so no reachable state has it otherwise,
    /// and reversing it is the state a positional lookup would miss: the
    /// caller found the parcel through the scan and gated the edit on it, so
    /// a `None` here drops both the edit and the send fan-out without a word.
    #[test]
    fn a_replacement_resolves_by_local_id_and_not_by_position() {
        let mut map = ParcelMap::test_east_west(Uuid::from_u128(3), 0);
        map.parcels.reverse();
        assert_ne!(map.parcels[0].local_id, 1, "the fixture's order is broken");
        let stored = map.by_local_id(1).cloned().expect("the scan finds it");
        let mut updated = stored.clone();
        updated.name = "Renamed out of order".to_string();
        let next = map
            .replaced(1, updated)
            .expect("the replacement finds what the scan found");
        assert_eq!(
            next.by_local_id(1).expect("stored").name,
            "Renamed out of order"
        );
        assert_eq!(next.parcels.len(), 2, "the other parcel is untouched");
        assert_eq!(
            next.by_local_id(2).expect("untouched").name,
            map.by_local_id(2).expect("untouched").name
        );
    }

    /// A replacement shares the cell grid with the map it came from instead of
    /// copying it: an edit stores fields and never moves a parcel's cells, and
    /// at the 4096 m edge [`crate::height::check_edge`] allows the grid is
    /// 4 MiB, which the pin's one dictionary entry does not cost.
    #[test]
    fn a_replacement_shares_the_cell_grid() {
        let map = ParcelMap::test_east_west(Uuid::from_u128(4), 0);
        let stored = map.by_local_id(1).cloned().expect("the fixture holds it");
        let mut updated = stored.clone();
        updated.name = "Renamed".to_string();
        let next = map.replaced(1, updated).expect("the replacement stores");
        assert!(Arc::ptr_eq(&map.cells, &next.cells), "the grid is shared");
        assert_eq!(next.cells.len(), map.cells.len());
        assert_eq!(next.cells[0], 1, "the west half still reads as parcel 1");
        assert_eq!(
            next.parcels[0].name, "Renamed",
            "and the edit wrote the copied vector"
        );
        assert_ne!(next.parcels[0].name, stored.name);
    }

    #[tokio::test]
    async fn regionstore_parcels_match_pin8_load_and_access_entries() {
        let oracle_db = std::env::var_os("FERROAN_PARCEL_ORACLE_DB");
        let copy = oracle_db
            .is_none()
            .then(|| CopiedStore::new("regionstore/objects.db"));
        let connection = match &copy {
            Some(copy) => copy.connection(),
            None => format!(
                "Data Source={};Version=3",
                std::path::PathBuf::from(oracle_db.unwrap()).display()
            ),
        };
        let pool = Pool::open(Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .unwrap();
        let sqlite = pool.sqlite().unwrap();
        if copy.is_some() {
            sqlx::raw_sql(SEED).execute(sqlite).await.unwrap();
        }
        let dump: serde_json::Value = serde_json::from_str(DUMP).unwrap();
        // Exercise the same row decoder as a normal load, including clearing
        // the stored text and setting version -1 after a failed parse.
        let update_env =
            format!("UPDATE land SET environment=? WHERE Name='West' RETURNING {LAND_COLUMNS}");
        let mut tx = sqlite.begin().await.unwrap();
        for probe in dump["environments"].as_array().unwrap() {
            let text = probe["text"].as_str().unwrap();
            let version: Option<i32> = serde_json::from_value(probe["version"].clone()).unwrap();
            let row = sqlx::query(&update_env)
                .bind(text)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
            let parcel = build_land_data(&row).unwrap();
            assert_eq!(
                parcel.environment.as_deref(),
                version.map(|_| text),
                "{text}"
            );
            assert_eq!(parcel.environment_version, version.unwrap_or(-1), "{text}");
        }
        tx.rollback().await.unwrap();
        let region = dump["region"].as_str().unwrap().parse().unwrap();
        let mut rows = Vec::new();
        load_rows(sqlite, region, 4, |row| rows.push(row))
            .await
            .unwrap();
        let expected = dump["parcels"].as_array().unwrap();
        assert_eq!(rows.len(), expected.len());
        for (i, (row, json)) in rows.into_iter().zip(expected).enumerate() {
            let reference: Parcel = serde_json::from_value(json.clone()).unwrap();
            let mut parcel = row.data;
            let env = parcel.environment.take();
            assert_eq!(
                env.as_deref(),
                (i == 0).then_some("<? llsd/notation ?>{\"env_version\":i7}")
            );
            assert_eq!(parcel, reference);
            let hex: String = row
                .bitmap
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(hex, json["bitmap"].as_str().unwrap());
        }

        let map = open_parcels(Some(&connection), region, [32, 16], Uuid::nil())
            .await
            .unwrap();
        assert_eq!(map.parcels().len(), 3);
        assert_eq!(map.at_cell(1, 0).unwrap().name, "West");
        assert_eq!(map.at_cell(7, 0).unwrap().name, "West");
        assert_eq!(map.at_cell(0, 1).unwrap().name, "West");
        assert_eq!(map.at_cell(2, 0).unwrap().name, "East");
        assert_eq!(map.at_cell(1, 1).unwrap().name, "Your Parcel");
        assert_eq!(map.at_cell(2, 0).unwrap().local_id, 2);
        assert_eq!(map.at_cell(0, 1).unwrap().area, 48);
        assert!(map.at_cell(8, 0).is_none());
        assert!(map.at_cell(0, 4).is_none());

        let owner = Uuid::from_u128(0xab);
        let empty = open_parcels(Some(&connection), Uuid::nil(), [32, 16], owner)
            .await
            .unwrap();
        assert_eq!(empty.parcels().len(), 1);
        let mut default = empty.parcels.into_iter().next().unwrap();
        assert_eq!(
            (
                default.local_id,
                default.owner,
                default.area,
                default.simwide_area
            ),
            (1, owner, 512, 512)
        );
        assert!(!default.id.is_nil());
        assert!(default.claim_date > 0);
        // Compare every other constructor field with an actual Pin8 LandData.
        default.id = Uuid::nil();
        default.local_id = 0;
        default.owner = Uuid::nil();
        default.area = 0;
        default.simwide_area = 0;
        default.claim_date = 0;
        assert_eq!(
            default,
            serde_json::from_value(dump["defaults"].clone()).unwrap()
        );
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM land")
            .fetch_one(sqlite)
            .await
            .unwrap();
        assert_eq!(count, 3);
        pool.close().await;
    }

    /// The Q224 leg's ids, mirrored from `tools/regionstore-oracle/ParcelLegs.cs`
    /// and from `xtask/src/regionstore.rs`.
    const Q224_REGION: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0771";
    const Q224_OWNER: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee022a";
    const Q224_CUT: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0224";
    const Q224_REMOVED: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0225";
    /// The three agents the leg's access list names, in the order it writes them.
    const Q224_ALLOWED: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0226";
    const Q224_BANNED: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0227";
    const Q224_EXPIRING: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0228";

    /// Q224's read side, on the three backends. Every expected value comes from
    /// the committed fixture, which is the pin's own `LoadLandObjects` reading of
    /// the store its `StoreLandObject` and `RemoveLandObject` wrote — not from a
    /// transcription of it and not from a Ferroan round trip.
    ///
    /// `area` is the one field not compared, and the reason is this crate's own
    /// rule rather than a gap: once the pin has removed its second parcel the
    /// region holds one stored parcel, and [`ParcelMap::fill_unclaimed`]'s D80
    /// branch rewrites a lone parcel's area to the whole region so the area and
    /// the live cell map agree. The leg's raw-cell comparison is what holds that
    /// cell — Ferroan writes the parcel back while both are still stored, where
    /// the branch does not run, and the pin's cells of the two stores must be
    /// equal. [`Parcel::stored_bitmap`] is compared here because `insert` carries
    /// the row's bytes on the parcel and no rule rewrites them.
    async fn expect_q224_leg(connection: &str, kind: ObjectStoreKind, fixture: &str) {
        let dump: serde_json::Value = serde_json::from_str(fixture).expect("the fixture is JSON");
        assert_eq!(
            dump["pin"].as_str().unwrap(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the fixture is recorded at the pin this row follows"
        );
        assert_eq!(dump["region"].as_str().unwrap(), Q224_REGION);
        // The two members the pin's `AccessList` carries. The pinned tree does
        // not declare the enum — it comes from the OpenMetaverse package — so
        // these are measured through it by the leg, and `Flags` below is the
        // column the measured value landed in.
        assert_eq!(dump["access_enum"]["access"]["value"].as_u64(), Some(1));
        assert_eq!(dump["access_enum"]["ban"]["value"].as_u64(), Some(2));
        assert_eq!(
            dump["access_enum"]["access"]["name"].as_str().unwrap(),
            "Access"
        );
        assert_eq!(dump["access_enum"]["ban"]["name"].as_str().unwrap(), "Ban");

        let map = open_stored_parcels(
            Some(connection),
            kind,
            Uuid::parse_str(Q224_REGION).unwrap(),
            [256, 256],
            Uuid::parse_str(Q224_OWNER).unwrap(),
        )
        .await
        .expect("the pin's store loads");
        let wanted = dump["parcels"]
            .as_array()
            .expect("the fixture carries the pin's parcels");
        assert_eq!(
            wanted.len(),
            1,
            "the pin stored two parcels and removed one, so one is left"
        );
        let cut_id = Uuid::parse_str(Q224_CUT).unwrap();
        assert_eq!(wanted[0]["id"].as_str().unwrap(), Q224_CUT);
        let found = map
            .parcels()
            .iter()
            .find(|parcel| parcel.id == cut_id)
            .unwrap_or_else(|| panic!("Ferroan's load has no parcel {Q224_CUT}"));
        assert_eq!(
            found.local_id,
            wanted[0]["local_id"].as_i64().unwrap() as i32,
            "the local id the pin stored"
        );
        assert_eq!(found.name, wanted[0]["name"].as_str().unwrap());
        assert_eq!(
            found.owner.to_string(),
            wanted[0]["owner"].as_str().unwrap()
        );
        assert_eq!(
            found.claim_date,
            wanted[0]["claim_date"].as_i64().unwrap() as i32
        );
        assert_eq!(
            found.dwell,
            wanted[0]["dwell"].as_f64().unwrap() as f32,
            "the float a LandData carries and an integer column stores"
        );
        let stored = found
            .stored_bitmap
            .as_deref()
            .unwrap_or_else(|| panic!("the parcel carries its row's bitmap"));
        assert_eq!(
            stored
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            wanted[0]["bitmap"].as_str().unwrap(),
            "the stored bitmap bytes, cell for cell"
        );

        // The access list, entry for entry and in the order the pin wrote it:
        // one allowed agent, one banned agent, and one allowed agent whose entry
        // carries an expiry. SQLite's `landaccesslist` has no `Expires` column,
        // so its three entries all read back 0 there and the expiry survives only
        // on the two servers — the pin's own asymmetry, not a Ferroan choice.
        let access: Vec<(String, u32, i32)> = found
            .access
            .iter()
            .map(|entry| (entry.agent.to_string(), entry.flags, entry.expires))
            .collect();
        let expected: Vec<(String, u32, i32)> = wanted[0]["access"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| {
                (
                    entry["agent"].as_str().unwrap().to_owned(),
                    entry["flags"].as_u64().unwrap() as u32,
                    entry["expires"].as_i64().unwrap() as i32,
                )
            })
            .collect();
        assert_eq!(access, expected, "the access list the pin stored");
        // What the three backends can hold is not the same, and each fixture
        // carries its own answer rather than a shared expectation. The leg asks
        // all three for the same list — one allowed agent, one banned agent and
        // one allowed agent whose entry carries an expiry.
        match kind {
            // TB98: `CreateLandAccessParameters` hands the `AccessList` enum to
            // a parameter `DbtypeFromType` declares varchar, and Npgsql refuses
            // the write, so the pin's PostgreSQL store holds no access row.
            ObjectStoreKind::Postgres => assert!(
                expected.is_empty(),
                "the pin cannot store an access list on PostgreSQL, so its load has none"
            ),
            _ => {
                assert_eq!(expected.len(), 3, "the leg's list is not empty");
                assert_eq!(access[0].1, 1, "AccessList.Access");
                assert_eq!(access[1].1, 2, "AccessList.Ban");
                assert_eq!(access[0].0, Q224_ALLOWED.to_owned(), "the allowed agent");
                assert_eq!(access[1].0, Q224_BANNED.to_owned(), "the banned agent");
                assert_eq!(
                    access[2].0,
                    Q224_EXPIRING.to_owned(),
                    "the expiring entry's agent"
                );
            }
        }
        if matches!(kind, ObjectStoreKind::Sqlite) {
            // SQLite's `landaccesslist` has no `Expires` column, so the expiry
            // the pin wrote reads back 0 there and survives only on the servers.
            assert!(
                expected.iter().all(|entry| entry.2 == 0),
                "SQLite's table cannot carry an expiry"
            );
        } else if !expected.is_empty() {
            assert_eq!(
                expected[2].2, 1700000600,
                "the expiring entry's expiry is the one the leg wrote"
            );
        }

        // The removed parcel is gone from the load on every backend. Its access
        // rows are gone with it on SQLite and PostgreSQL; MySQL's removal leaves
        // them standing, and no backend's load ever returns an orphan, because
        // each selects the region's `land` rows first and reads access rows only
        // for a parcel that is there. The dumps are where that difference shows.
        let removed_id = Uuid::parse_str(Q224_REMOVED).unwrap();
        assert!(
            map.parcels().iter().all(|parcel| parcel.id != removed_id),
            "the parcel the pin removed is not in the load"
        );
    }

    /// Q224's SQLite leg: `cargo xtask regionstore parcels-sqlite` writes the
    /// store through the pin and sets `FERROAN_PARCEL_SQLITE_DB` to it, then runs
    /// this. Like the family's other cross tests it prints a reason and returns
    /// when the variable is unset, because the store comes from the .NET oracle
    /// and no ordinary test starts it.
    #[tokio::test]
    async fn regionstore_parcels_sqlite_store_and_removal() {
        let Some(path) = std::env::var_os("FERROAN_PARCEL_SQLITE_DB") else {
            eprintln!("regionstore sqlite parcels skipped");
            return;
        };
        let connection = format!(
            "Data Source={};Version=3",
            std::path::PathBuf::from(path).display()
        );
        expect_q224_leg(
            &connection,
            ObjectStoreKind::Sqlite,
            include_str!("../../../fixtures/regionstore/parcels-sqlite.json"),
        )
        .await;
    }

    /// The same leg's two server backends. `cargo xtask regionstore cross` runs
    /// the parcel leg before these, so the pin's parcels are in the store the
    /// test is handed; outside that command each prints a reason and returns.
    ///
    /// The three fixtures differ in one field and the tests say so rather than
    /// papering over it: MySQL's `RemoveLandObject` leaves the removed parcel's
    /// access rows standing, so its dump carries a row the other two do not, and
    /// PostgreSQL's `Flags` parameter is declared varchar by the pin's
    /// `DbtypeFromType`, which has no arm for an enum. What lands in the column
    /// is recorded in each fixture and compared here through Ferroan's loader.
    #[tokio::test]
    async fn regionstore_mysql_parcels_match_the_pin() {
        let Some(connection) = q224_cross_connection("FERROAN_REGIONSTORE_MYSQL") else {
            eprintln!("regionstore mysql parcels skipped");
            return;
        };
        expect_q224_leg(
            &connection,
            ObjectStoreKind::Mysql,
            include_str!("../../../fixtures/regionstore/parcels-mysql.json"),
        )
        .await;
    }

    #[tokio::test]
    async fn regionstore_postgres_parcels_match_the_pin() {
        let Some(connection) = q224_cross_connection("FERROAN_REGIONSTORE_POSTGRES") else {
            eprintln!("regionstore postgres parcels skipped");
            return;
        };
        expect_q224_leg(
            &connection,
            ObjectStoreKind::Postgres,
            include_str!("../../../fixtures/regionstore/parcels-postgres.json"),
        )
        .await;
    }

    /// The connection a `regionstore cross` handed to this process, or `None`
    /// when no cross run is going on.
    fn q224_cross_connection(variable: &str) -> Option<String> {
        if std::env::var("FERROAN_REGIONSTORE_CROSS").ok().as_deref() != Some("1") {
            return None;
        }
        std::env::var(variable).ok()
    }

    fn assemble(
        size: [u32; 2],
        estate: Uuid,
        now: i32,
        rows: Vec<StoredParcel>,
    ) -> Result<ParcelMap, ParcelError> {
        let mut map = ParcelMap::empty(size)?;
        for row in rows {
            map.insert(row);
        }
        map.fill_unclaimed(estate, now);
        Ok(map)
    }

    fn stored(name: &str, bitmap: Vec<u8>) -> StoredParcel {
        let data = Parcel {
            name: name.into(),
            ..Parcel::estate_land(Uuid::nil(), 1)
        };
        StoredParcel { data, bitmap }
    }

    #[tokio::test]
    async fn a_malformed_owner_stops_the_load() {
        let copy = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &copy.connection(), &["RegionStore"])
            .await
            .unwrap();
        let sqlite = pool.sqlite().unwrap();
        sqlx::raw_sql(SEED).execute(sqlite).await.unwrap();
        sqlx::query("UPDATE land SET OwnerUUID = 'broken' WHERE Name = 'West'")
            .execute(sqlite)
            .await
            .unwrap();
        let region = "11111111-1111-1111-1111-111111111111".parse().unwrap();
        assert!(matches!(
            load_rows(sqlite, region, 4, |_| {}).await,
            Err(ParcelError::Column("OwnerUUID"))
        ));
        pool.close().await;
    }

    #[tokio::test]
    async fn parcel_budgets_count_only_matching_rows_and_measure_bytes_past_nul() {
        let copy = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &copy.connection(), &["RegionStore"])
            .await
            .unwrap();
        let sqlite = pool.sqlite().unwrap();
        sqlx::raw_sql(SEED).execute(sqlite).await.unwrap();
        let mut tx = sqlite.begin().await.unwrap();
        let region = "11111111-1111-1111-1111-111111111111";
        for (columns, from, limit, id) in [
            ("UUID", REGION_LAND, 1, REGION_PARCELS),
            ("a.AccessUUID", REGION_ACCESS, 2, REGION_PARCEL_ACCESS),
        ] {
            assert!(
                matches!(row_budget(&mut tx, columns, from, region, id, limit).await,
                Err(ParcelError::Limit(actual)) if actual == id)
            );
        }
        sqlx::query("UPDATE land SET Name = CAST(x'61006263' AS TEXT) WHERE Name = 'West'")
            .execute(&mut *tx)
            .await
            .unwrap();
        // Four bytes for West (including the embedded NUL), four for East.
        let bytes = row_budget(&mut tx, "Name", REGION_LAND, region, REGION_PARCELS, 2)
            .await
            .unwrap();
        assert_eq!(bytes, 8);
        assert!(matches!(
            check_limit(REGION_PARCEL_BYTES, 7, bytes),
            Err(ParcelError::Limit(REGION_PARCEL_BYTES))
        ));
        tx.rollback().await.unwrap();
        pool.close().await;
    }

    #[tokio::test]
    async fn large_region_loads_513_parcels_with_region_sized_bitmaps() {
        let copy = CopiedStore::new("regionstore/objects.db");
        let connection = copy.connection();
        let pool = Pool::open(Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .unwrap();
        let sqlite = pool.sqlite().unwrap();
        sqlx::raw_sql(SEED).execute(sqlite).await.unwrap();
        let region = Uuid::from_u128(513);
        let bitmap_bytes = 1024 * 1024 / 8;
        // Each parcel owns the first cell of a different byte. Its remaining
        // zero bits are stored too, just as in C#'s full region-sized bitmap.
        let fields = LAND_COLUMNS.strip_prefix("UUID,").unwrap();
        let insert = format!(
            "WITH RECURSIVE parcels(n) AS (VALUES(0) UNION ALL SELECT n+1 FROM parcels WHERE n<512)
             INSERT INTO land ({LAND_COLUMNS},RegionUUID,Bitmap)
             SELECT printf('00000000-0000-4000-8000-%012x',n),{fields},?,
                    CAST(zeroblob(n) || x'01' || zeroblob(?-n-1) AS BLOB)
             FROM parcels CROSS JOIN land WHERE land.Name='West'"
        );
        sqlx::query(&insert)
            .bind(region.to_string())
            .bind(bitmap_bytes)
            .execute(sqlite)
            .await
            .unwrap();
        pool.close().await;
        let map = open_parcels(Some(&connection), region, [4096, 4096], Uuid::nil())
            .await
            .unwrap();
        assert_eq!(map.parcels().len(), 514);
        for n in 0..513 {
            let parcel = map.at_cell(n * 8 % 1024, n * 8 / 1024).unwrap();
            assert_eq!(
                parcel.id,
                Uuid::from_u128(0x00000000_0000_4000_8000_000000000000 + n as u128)
            );
            assert_eq!(parcel.area, 16);
        }
        let rest = map.at_cell(1023, 1023).unwrap();
        assert_eq!(
            (rest.name.as_str(), rest.area),
            ("Your Parcel", 4096 * 4096 - 513 * 16)
        );
        // The region-sized column comes back whole (Q648 review round): the
        // load clip is the region grid's byte count, so a column the pin's
        // own writers produce is never truncated — at 4096 m as at 256 m.
        let first = map.at_cell(0, 0).unwrap();
        let expected_len: usize = bitmap_bytes.try_into().unwrap();
        let mut expected = vec![0u8; expected_len];
        expected[0] = 0x01;
        assert_eq!(
            map.stored_bitmap(first.local_id),
            Some(expected.as_slice()),
            "the region-sized column rides back whole"
        );
    }

    #[tokio::test]
    async fn sqlite_returns_only_the_bitmap_prefix_and_preserves_empty_blobs() {
        let copy = CopiedStore::new("regionstore/objects.db");
        let pool = Pool::open(Backend::Sqlite, &copy.connection(), &["RegionStore"])
            .await
            .unwrap();
        let sqlite = pool.sqlite().unwrap();
        sqlx::raw_sql(SEED).execute(sqlite).await.unwrap();
        sqlx::query(
            "UPDATE land SET Bitmap = CASE Name WHEN 'West' THEN x'820102030405' ELSE x'' END",
        )
        .execute(sqlite)
        .await
        .unwrap();
        let region = "11111111-1111-1111-1111-111111111111".parse().unwrap();
        let mut bitmaps = Vec::new();
        load_rows(sqlite, region, 4, |row| bitmaps.push(row.bitmap))
            .await
            .unwrap();
        assert_eq!(bitmaps, [vec![0x82, 1, 2, 3], vec![]]);
        pool.close().await;
    }

    /// Q648's invariant on the production path: the load carries each row's
    /// own `Bitmap` bytes on the parcel, and an edit through `replaced` —
    /// the door every stored edit goes through — keeps them, so a store
    /// write returns the bytes the row arrived with. The seeded column is
    /// not the writer's whole-region fallback (512 bytes of `0xFF`), so an
    /// attach the load dropped or bytes a reconstruction lost both redden
    /// this; the generated parcel's `None` is the fallback's own case.
    #[tokio::test]
    async fn an_edit_of_a_loaded_parcel_keeps_its_stored_bitmap() {
        let copy = CopiedStore::new("regionstore/objects.db");
        let connection = copy.connection();
        let pool = Pool::open(Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .unwrap();
        let sqlite = pool.sqlite().unwrap();
        sqlx::raw_sql(SEED).execute(sqlite).await.unwrap();
        sqlx::query(
            "UPDATE land SET Bitmap = CASE Name WHEN 'West' THEN x'820102030405' ELSE x'' END",
        )
        .execute(sqlite)
        .await
        .unwrap();
        pool.close().await;
        let region = "11111111-1111-1111-1111-111111111111".parse().unwrap();
        let map = open_parcels(Some(&connection), region, [32, 16], Uuid::nil())
            .await
            .unwrap();
        // West is local id 1, the default parcel; the load clips the column
        // to the 32-cell grid's four bytes.
        let default = map.default_parcel().cloned().expect("the seed holds one");
        assert_eq!(default.local_id, 1);
        let local_id = default.local_id;
        let loaded = [0x82u8, 1, 2, 3];
        assert_eq!(
            map.stored_bitmap(local_id),
            Some(loaded.as_slice()),
            "the load carries the row's own bytes on the parcel"
        );
        // Every stored edit is a clone with fields written and a
        // replacement; the bytes ride the clone.
        let mut edited = default;
        edited.name = "Renamed by the edit".to_string();
        let next = map
            .replaced(local_id, edited)
            .expect("the replacement finds what the default read");
        assert_eq!(
            next.by_local_id(1).expect("stored").name,
            "Renamed by the edit"
        );
        assert_eq!(
            next.stored_bitmap(1),
            Some(loaded.as_slice()),
            "the edit keeps the loaded bytes"
        );
        // The generated parcel has no row and answers None: the writer's
        // fallback case, the bytes Q74's initial write uses.
        let generated = map
            .parcels()
            .iter()
            .find(|parcel| parcel.name == "Your Parcel")
            .expect("fill_unclaimed generated the region's remainder");
        assert_eq!(map.stored_bitmap(generated.local_id), None);
    }

    #[test]
    fn clipped_512_byte_bitmap_keeps_its_legacy_stride() {
        let mut bitmap = vec![0; 512];
        bitmap[8] = 1;
        bitmap[511] = 0x80;
        let map = assemble(
            [512, 256],
            Uuid::nil(),
            42,
            vec![stored("legacy", bitmap.clone()), stored("other", vec![1])],
        )
        .unwrap();
        assert_eq!(map.at_cell(0, 1).unwrap().name, "legacy");
        assert_eq!(map.at_cell(63, 63).unwrap().name, "legacy");
        assert_eq!(map.at_cell(64, 0).unwrap().name, "Your Parcel");
        // A longer stored bitmap clipped to 512 bytes also uses the legacy width.
        bitmap.push(0xff);
        let cells: Vec<_> = bitmap_cells(&bitmap, 128, 4096).collect();
        assert_eq!(cells, [128]);
    }

    #[test]
    fn one_parcel_expands_and_multiple_parcels_leave_the_remainder_to_the_estate() {
        let owner = Uuid::from_u128(17);
        let one = assemble([16, 16], owner, 42, vec![stored("one", vec![1])]).unwrap();
        assert_eq!(one.parcels().len(), 1);
        assert_eq!(one.at_cell(3, 3).unwrap().name, "one");
        assert_eq!(
            (one.parcels()[0].area, one.parcels()[0].simwide_area),
            (256, 256)
        );
        let multi = assemble(
            [16, 16],
            owner,
            42,
            vec![
                stored("one", vec![1]),
                stored("overlaps", vec![3]),
                stored("two", vec![2]),
            ],
        )
        .unwrap();
        assert_eq!(multi.parcels().len(), 3);
        assert_eq!(multi.at_cell(1, 0).unwrap().local_id, 2);
        let estate = multi.at_cell(3, 3).unwrap();
        assert_eq!(
            (estate.owner, estate.area, estate.claim_date),
            (owner, 14 * 16, 42)
        );
    }

    /// Width 0 and a non-empty clipped bitmap. `empty` refuses that region
    /// size. A 256 m map reads the same bytes with its own width.
    #[test]
    fn f093_bitmap_cells() {
        let bytes = include_bytes!("../tests/findings/f093.bin");
        assert_eq!(bytes.len(), 4096);
        let width = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let bitmap = &bytes[12..];
        assert_eq!(width, 0);
        assert_ne!(count, 0);
        assert!(
            std::panic::catch_unwind(|| {
                bitmap_cells(bitmap, width, count).for_each(drop);
            })
            .is_err()
        );
        let _guard = limits_lock();
        assert!(ParcelMap::empty([0, 0]).is_err());
        let map = ParcelMap::empty([256, 256]).unwrap();
        assert_ne!(map.width, 0);
        let cells: Vec<_> = bitmap_cells(bitmap, map.width, map.cells.len()).collect();
        assert!(cells.iter().all(|cell| *cell < map.cells.len()));
    }

    /// A 512-byte bitmap with a width that does not fit in a region edge.
    /// The legacy stride is 64, so `n / stride * width` does not fit in `u64`
    /// for a non-zero byte. Checked arithmetic reports that in both profiles.
    /// A map from `empty` keeps the width at or below 1024, and that product
    /// fits.
    #[test]
    fn f105_bitmap_cells() {
        let bytes = include_bytes!("../tests/findings/f105.bin");
        assert_eq!(bytes.len(), 528);
        let width = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
        let count = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        let bitmap = &bytes[16..];
        assert_eq!(bitmap.len(), 512);
        assert_ne!(count, 0);
        let _guard = limits_lock();
        assert!(ParcelMap::empty([0, 0]).is_err());
        let map = ParcelMap::empty([4096, 4096]).unwrap();
        assert!(map.width <= 1024);
        let cells: Vec<_> = bitmap_cells(bitmap, map.width, map.cells.len()).collect();
        assert!(cells.iter().all(|cell| *cell < map.cells.len()));
        let stride = 64u64;
        let overflows = bitmap.iter().enumerate().any(|(i, byte)| {
            if *byte == 0 {
                return false;
            }
            (0..8).any(|bit| {
                let n = (i * 8 + bit) as u64;
                let x = n % stride;
                (n / stride)
                    .checked_mul(width)
                    .and_then(|cell| cell.checked_add(x))
                    .is_none()
            })
        });
        assert!(overflows);
    }

    /// [`ParcelMap::clear_environments`] stores every parcel and names only the
    /// ones whose version moved. The two halves are separate because the pin
    /// separates them: `LandChannel.ClearAllEnvironments` (216-221) calls
    /// `StoreEnvironment(null)` on every parcel in `AllParcels()`, and
    /// `LandObject.StoreEnvironment` (2152-2168) assigns the null and the `-1`
    /// and then runs `UpdateLandObject` and
    /// `SendLandUpdateToAvatarsOverMe` at 2163-2167 only where
    /// `lastVersion != LandData.EnvironmentVersion`. A parcel the loader gave no
    /// environment already holds `-1` with a null cell
    /// (`SQLiteSimulationData.cs` 2077-2081), so the clear stores it like every
    /// other and sends it nothing — and a port that named
    /// every parcel it stored would fan out a land update to avatars over a
    /// parcel that never had a windlight.
    #[test]
    fn clear_environments_stores_every_parcel_and_names_only_the_moved() {
        let owner = Uuid::from_u128(3);
        let mut map = ParcelMap::test_east_west(owner, 0);
        // Local id 1 holds an environment; local id 2 keeps the loader's null
        // and `-1`. The order is reversed at the end, so a positional read of
        // the moved list cannot pass on either arrangement.
        map.parcels[0].environment = Some("a windlight".to_owned());
        map.parcels[0].environment_version = 7;
        assert_eq!(map.parcels[1].environment, None);
        assert_eq!(map.parcels[1].environment_version, -1);

        let (cleared, moved) = map.clear_environments();
        assert_eq!(moved, vec![1], "only the parcel whose version moved");
        for parcel in &cleared.parcels {
            assert_eq!(
                parcel.environment, None,
                "parcel {} stored",
                parcel.local_id
            );
            assert_eq!(parcel.environment_version, -1, "parcel {}", parcel.local_id);
        }
        assert_eq!(cleared.parcels.len(), map.parcels.len());
        // The map the caller started from is untouched: the frame swaps in the
        // answer, so a clear that wrote through would leave the old parcels'
        // environments in the map the rest of the frame reads.
        assert_eq!(map.parcels[0].environment.as_deref(), Some("a windlight"));
        assert_eq!(map.parcels[0].environment_version, 7);
        // What carries over is what `replaced` carries over: the grid, the
        // width, the text bound and the shared estate row. An environment is a
        // stored field and nothing here moves a parcel.
        assert_eq!(cleared.width, map.width);
        assert_eq!(cleared.text_limit, map.text_limit);
        assert!(Arc::ptr_eq(&cleared.cells, &map.cells));
        assert!(Arc::ptr_eq(&cleared.ban, &map.ban));
        assert_eq!(cleared.cells.len(), map.cells.len());

        // Both parcels hold environments: both are named, in local-id order
        // because that is the order the loader built the vector in.
        let mut both = ParcelMap::test_east_west(owner, 0);
        both.parcels[0].environment = Some("a windlight".to_owned());
        both.parcels[0].environment_version = 7;
        both.parcels[1].environment = Some("another windlight".to_owned());
        both.parcels[1].environment_version = -3;
        let (_, moved) = both.clear_environments();
        assert_eq!(moved, vec![1, 2]);

        // Neither holds one: nothing is named and both are still stored, which
        // is the case the loader's `-1` makes reachable on every region that
        // has never had a windlight set.
        let none = ParcelMap::test_east_west(owner, 0);
        let (cleared, moved) = none.clear_environments();
        assert!(moved.is_empty());
        assert!(cleared.parcels.iter().all(|p| p.environment.is_none()));

        // The reversed vector names the same two local ids in the reversed
        // order: the list is walked in the vector's order, which is the order
        // the loader built it in and the order the frame's land updates go out
        // in. A list sorted by local id would send them the other way round on
        // a region whose vector is not in local-id order.
        let mut reversed = ParcelMap::test_east_west(owner, 0);
        reversed.parcels[0].environment = Some("a windlight".to_owned());
        reversed.parcels[0].environment_version = 7;
        reversed.parcels[1].environment = Some("another windlight".to_owned());
        reversed.parcels[1].environment_version = -3;
        reversed.parcels.reverse();
        let (_, moved) = reversed.clear_environments();
        assert_eq!(moved, vec![2, 1], "the moved list follows the vector");
    }

    /// The three X bands the Q696 reset-land fixture mirror builds, as the
    /// pin's world seeds them: West at flags `0x101`, Middle at `0x202`, East
    /// (two columns wide there, one band here) at `0x404`, each with its own
    /// owner, group and name. The music URL is not a band field, so
    /// [`test_bands_with_music`] sets it through [`ParcelMap::replaced`] after
    /// the build, the way a region edit does.
    fn test_reset_bands() -> [ParcelBand; 3] {
        [
            ParcelBand {
                min_x: 0,
                max_x: 4,
                owner: Uuid::from_u128(0xa1),
                group: Uuid::from_u128(0xb1),
                flags: 0x101,
                name: "West Band".to_owned(),
            },
            ParcelBand {
                min_x: 4,
                max_x: 8,
                owner: Uuid::from_u128(0xa2),
                group: Uuid::from_u128(0xb2),
                flags: 0x202,
                name: "Middle Band".to_owned(),
            },
            ParcelBand {
                min_x: 8,
                max_x: 16,
                owner: Uuid::from_u128(0xa3),
                group: Uuid::from_u128(0xb3),
                flags: 0x404,
                name: "East Band".to_owned(),
            },
        ]
    }

    /// The bands with the fixture's music URLs written through `replaced`.
    fn test_bands_with_music() -> ParcelMap {
        let mut map = test_parcel_bands(&test_reset_bands());
        for (index, music) in ["http://west.test/stream", "http://middle.test/stream", ""]
            .into_iter()
            .enumerate()
        {
            let mut parcel = map.parcels()[index].clone();
            parcel.music_url = Arc::from(music);
            map = map
                .replaced(parcel.local_id, parcel)
                .expect("the band parcel");
        }
        map
    }

    /// [`ParcelMap::reset_land`] (P5.76b, Q696): the pin's loop writes the
    /// request's parsed fields onto every parcel of the region
    /// (`RemoteAdminPlugin.cs` 2296-2302, through `UpdateLandObject`), so all
    /// three parcels keep them, and a field the request did not parse keeps
    /// the seed's own value. The writes carry no other field: the owners,
    /// names and local ids stand, and the cell grid and the estate ban are
    /// shared with the map the reset started from, not rewritten.
    #[test]
    fn reset_land_writes_the_parsed_fields_onto_every_parcel() {
        let map = test_bands_with_music();
        assert_eq!(map.parcels().len(), 3);

        // All three fields parsed: every parcel keeps them.
        let group = Uuid::from_u128(0xc1);
        let next = map.reset_land(&ResetLand {
            group: Some(group),
            music: Some("http://reset.test/stream".to_owned()),
            flags: Some(305419896),
        });
        for parcel in next.parcels() {
            assert_eq!(parcel.group, group);
            assert_eq!(&*parcel.music_url, "http://reset.test/stream");
            assert_eq!(parcel.flags, 305419896);
        }
        // Everything the request does not carry stands, per parcel.
        let owners: Vec<u128> = next
            .parcels()
            .iter()
            .map(|parcel| parcel.owner.as_u128())
            .collect();
        assert_eq!(owners, vec![0xa1, 0xa2, 0xa3]);
        let names: Vec<&str> = next
            .parcels()
            .iter()
            .map(|parcel| parcel.name.as_str())
            .collect();
        assert_eq!(names, ["West Band", "Middle Band", "East Band"]);
        let local_ids: Vec<i32> = next.parcels().iter().map(|p| p.local_id).collect();
        assert_eq!(local_ids, vec![1, 2, 3]);
        // The grid is shared, not rewritten: a cell reads the parcel the band
        // covers before and after the reset.
        assert!(std::sync::Arc::ptr_eq(&next.cells, &map.cells));
        assert!(std::sync::Arc::ptr_eq(&next.ban, &map.ban));
        assert_eq!(next.at_cell(0, 0).unwrap().local_id, 1);
        assert_eq!(next.at_cell(1, 0).unwrap().local_id, 2);
        assert_eq!(next.at_cell(2, 0).unwrap().local_id, 3);
        // The map the reset started from is untouched: the writes go into a
        // new parcel vector.
        assert_eq!(map.parcels()[0].group, Uuid::from_u128(0xb1));
        assert_eq!(&*map.parcels()[0].music_url, "http://west.test/stream");
        assert_eq!(map.parcels()[2].flags, 0x404);

        // One field alone: the music write lands, and the group and flags the
        // request did not parse keep each parcel's own seed. An empty write is
        // a write like any other at this level — it overwrites the URL with
        // the empty text — though the reset body never hands one out from an
        // empty member: the deserializer boxes those as null and the guard
        // skips them (docs/found/Q696.md).
        let only_music = map.reset_land(&ResetLand {
            group: None,
            music: Some(String::new()),
            flags: None,
        });
        let seeded_groups: Vec<u128> = only_music
            .parcels()
            .iter()
            .map(|parcel| parcel.group.as_u128())
            .collect();
        assert_eq!(seeded_groups, vec![0xb1, 0xb2, 0xb3]);
        let seeded_flags: Vec<u32> = only_music.parcels().iter().map(|p| p.flags).collect();
        assert_eq!(seeded_flags, vec![0x101, 0x202, 0x404]);
        for parcel in only_music.parcels() {
            assert_eq!(&*parcel.music_url, "");
        }

        // An empty reset reads the same everywhere: the pin swaps each
        // `LandData` for an identical copy here (which no caller can read),
        // and Ferroan's frame skips the rebuild; either way the map agrees.
        let none = map.reset_land(&ResetLand {
            group: None,
            music: None,
            flags: None,
        });
        assert!(
            none.parcels()
                .iter()
                .zip(map.parcels())
                .all(|(left, right)| left == right)
        );
        assert!(
            ResetLand {
                group: None,
                music: None,
                flags: None,
            }
            .is_empty()
        );
        assert!(
            !ResetLand {
                group: Some(Uuid::nil()),
                music: None,
                flags: None,
            }
            .is_empty()
        );
        assert!(
            !ResetLand {
                group: None,
                music: Some(String::new()),
                flags: None,
            }
            .is_empty()
        );
    }

    /// [`ParcelMap::parcel_endpoints`] reads the bitmap's own first and last
    /// marked cell, which for an L-shaped parcel is not the bounding box's far
    /// corner: `UpdateGeometryValues` walks x outer and y inner and keeps
    /// `lastX`/`lastY` as it goes (`LandObject.cs` 1236-1239 and 1274-1275 at
    /// Pin10), so the endpoints are the two cells the walk met first and last and
    /// the box is the extent of all of them. Q703's summary columns print the
    /// former.
    #[test]
    fn the_endpoints_are_the_bitmap_s_own_first_and_last_cell() {
        let mut map = ParcelMap::empty([256, 256]).expect("region size");
        let mut parcel = Parcel::estate_land(Uuid::from_u128(7), 1);
        parcel.local_id = 1;
        map.parcels.push(parcel);
        let grid = Arc::make_mut(&mut map.cells);
        // An L across the 64 × 64 grid: the top row and the left column, so the
        // bounding box reaches (63, 63) and the walk's last cell does not.
        grid[..64].fill(1);
        for y in 0..64 {
            grid[y * 64] = 1;
        }

        let ends = map.parcel_endpoints();
        assert_eq!(ends.len(), 1, "one parcel, one pair");
        assert_eq!(
            ends[0].start,
            [0.0, 0.0],
            "cell (0, 0), the first the x-outer walk meets"
        );
        assert_eq!(
            ends[0].end,
            [256.0, 4.0],
            "cell (63, 0) plus one `LandUnit`, not the box's (63, 63)"
        );
    }

    /// A parcel the grid marks no cell for — the pin's `tempArea == 0` branch
    /// (1256-1272), which zeroes `m_endPoint` and both boxes and returns with
    /// `m_startPoint` untouched — answers two zero pairs. A fresh `LandObject`
    /// has never had a start point either, so the pair is the zero the pin's own
    /// field holds.
    #[test]
    fn a_parcel_the_grid_marks_no_cell_for_answers_two_zero_pairs() {
        let mut map = ParcelMap::empty([256, 256]).expect("region size");
        let mut parcel = Parcel::estate_land(Uuid::from_u128(7), 1);
        parcel.local_id = 4;
        map.parcels.push(parcel);

        let ends = map.parcel_endpoints();
        assert_eq!(ends.len(), 1);
        assert_eq!(
            ends[0],
            crate::land_console::ParcelEndpoints {
                start: [0.0, 0.0],
                end: [0.0, 0.0],
            }
        );
    }
}
