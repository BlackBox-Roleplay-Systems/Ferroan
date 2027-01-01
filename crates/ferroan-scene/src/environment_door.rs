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
//   Source/OpenSim.Framework/RegionSettings.cs
//   Source/OpenSim.Data.SQLite/SQLiteSimulationData.cs
//   Source/OpenSim.Data.MySQL/MySQLSimulationData.cs
//   Source/OpenSim.Data.PGSQL/PGSQLSimulationData.cs
//   Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveReadRequest.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The environment module's door and the script-driven settings save (Q803).
//!
//! Two pieces of groundwork the environment family's own rows read, and no
//! script-visible function of either: the day-cycle, sun and moon getters stay
//! with Q461, Q462, Q520 and Q547, and `osSetRegionSunSettings` stays with
//! Q520. What is here is the path they will call.
//!
//! **The door.** The pin's LSL code reaches the module through
//! `World?.RequestModuleInterface<IEnvironmentModule>()` — the twelve
//! day-cycle, sun and moon getters at `LSLSystemAPI.cs` 19668-19752,
//! `llGetSunDirection` at 10157-10159, the `os` sun family at 13563 and
//! 13573 and `OsslDayFraction` at 14116, all at Pin10 `7dbaf74dd6`. Ferroan's
//! scripts do not reach a module registry: a scene read is a post to the frame
//! thread (D6), so the module has to be *in* the frame for a getter to be read
//! through it. Q569c built the module and Q569d gave the region its shared
//! owner (`SimulationState::environment`, an `Arc` of tokio's mutex, switched
//! from std's so the store completions can await the row write under it), and
//! this is the other half of that ownership: [`SharedEnvironment`] is the same
//! `Arc` the region holds, installed once at startup through
//! [`TerrainFrame::set_environment_module`](crate::TerrainFrame::set_environment_module)
//! and read on the frame thread. There is no second module instance and no
//! second copy of its state — the pin's `m_DefaultEnv` is a process static
//! that one load serves for every region
//! ([`EnvironmentModule`](crate::EnvironmentModule)'s own note), and Ferroan
//! runs one region per process, so a second instance would be a second
//! default environment the two halves of one region could disagree about.
//!
//! The read takes the guard with `blocking_lock`, not `lock`: the frame loop is
//! a plain `std::thread` (D6, and `TerrainFrame::thread` is a
//! `std::thread::JoinHandle`), so there is no runtime context for
//! `blocking_lock` to refuse, and the frame thread must not yield to an async
//! scheduler it does not live in. The hazard that shape would otherwise carry
//! is a guard held across an await that waits on the frame thread, and there
//! is none: the three region-side completions in
//! `ferroan_region::light_share_push` hold the guard across their store's pool
//! await and drop it *before* they post the refresh —
//! `windlight_refresh`'s own comment states the rule ("the lock is dropped
//! before the frame posts") and `reset_environment` and `from_light_share`
//! scope their guard to the store block — so a frame-thread wait is bounded by
//! a database write and never by the frame itself.
//!
//! **The save.** The pin's `RegionSettings.Save()` (`RegionSettings.cs`
//! 120-123) invokes `OnSave`, and every simulation store subscribes it to
//! `StoreRegionSettings` on both paths through `LoadRegionSettings`
//! (`SQLiteSimulationData.cs` 493 and 502, `MySQLSimulationData.cs` 860 and
//! 866, `PGSQLSimulationData.cs` 972 and 985), so the write runs inline on
//! whatever thread the call is on. Ferroan cannot: a script-driven save on the
//! frame thread would stall the frame loop on a database round trip, and the
//! region's own write worker already owns the stored row's read-modify-write
//! ([`crate::region_info::RegionInfoSettings::apply_row`]'s five callers all
//! serialise through it). So the frame *admits* a save and the region's writer
//! *runs* it: [`SettingsSaveJob`] rides the frame's own bounded queue to the
//! worker, which calls the same `save_settings_row` the viewer-driven writes
//! call. One worker keeps the read-modify-write of the row from interleaving,
//! and one FIFO queue keeps two saves in a row in the order they were admitted.
//!
//! The queue is bounded by [`SETTINGS_SAVE_JOBS`] and reports
//! `region.settings-saves` when it is full, which is a different pressure from
//! the six caller-bound `region.info-writes` covers: those are estate writes
//! behind a cap POST, a (260) packet and the console, all human-driven, while
//! this one is a *script* call, and a script in a loop can fill a queue no
//! human would. The pin bounds neither — `Save()` is a synchronous event
//! invoke with no queue at all — so both bounds are Ferroan's own.
//!
//! Two paths ride it (Q219b): the script-driven sun save above, and an OAR
//! load's telehub fix-up, which assigns `RegionSettings.TelehubObject` and
//! calls `Save()` in the same breath (`ArchiveReadRequest.cs` 764-777 at
//! Pin10) and whose frame driver admits the write from the load's queue rather
//! than opening a second one. One queue keeps one worker owning the row's
//! read-modify-write, which is the reason this queue exists; a second queue for
//! the same row and the same operation would put two bounds and two refusal
//! paths in front of one write, and an OAR load produces at most one such save
//! per scene, so it does not crowd the four out.

use std::sync::Arc;

use tokio::sync::oneshot;

use crate::environment_module::EnvironmentModule;

/// The environment module the region owns and the frame reads through the door
/// (Q803): the same [`Arc`] [`SimulationState::environment`]
/// (`ferroan-region`) holds, so one module serves both halves of one region.
///
/// The guard is tokio's because the region's store completions await the row
/// write under it; the frame thread reads with `blocking_lock`, which a plain
/// thread may do and an async context may not.
pub type SharedEnvironment = Arc<tokio::sync::Mutex<EnvironmentModule>>;

/// Script-driven settings saves the frame has admitted and the region's write
/// worker has not taken yet (`region.settings-saves`, Q803).
///
/// Four, against the sixteen [`WRITE_QUEUE`](ferroan_region) gives the
/// viewer-driven writes: the same worker drains both, so the count is not a
/// second capacity but the share this path may hold of one queue, and a script
/// loop that calls the save every frame gets refused here rather than crowding
/// out a viewer's estate write. The pin has no bound — `Save()` is an event
/// invoke with no queue — so the number is Ferroan's own, and it is the
/// smallest queue in the crate's frame-to-region jobs that a caller can retry:
/// `take`, `buy`, `cross`, `appearance`, `terrain`, `notecard`, `inventory-rez`
/// and `give` all take sixteen or four, and a refused save is one the script
/// can make again on its next call.
pub const SETTINGS_SAVE_JOBS: usize = 4;

/// Which column of `RegionSettings` one admitted save writes (Q219b).
///
/// The pin's `Save()` persists the whole in-memory object, and every one of
/// these paths assigns one column of it and then saves:
/// `osSetRegionSunSettings` assigns `UseEstateSun` at `LSLSystemAPI.cs` 13546
/// and saves at 13549, and an OAR load's telehub fix-up assigns `TelehubObject`
/// at `ArchiveReadRequest.cs` 774 and saves at 775. So the job carries the
/// column the caller named and not the model, and the enum is the two columns
/// this crate has paths for — a third path that assigns a third column adds a
/// third variant here and one arm in the region's leg, and the queue, the
/// worker and the read-modify-write stay as they are.
#[derive(Debug)]
pub enum SettingsSave {
    /// `RegionSettings.UseEstateSun` (`RegionSettings.cs` 363-368), the value
    /// the caller put on the door — not a read of the scene's model. The pin's
    /// division is the other way round and belongs to a row this one does not
    /// own: `osSetRegionSunSettings` (`LSLSystemAPI.cs` 13539-13551) assigns
    /// `rs.UseEstateSun` at 13546 and calls `rs.Save()` at 13549, so the model
    /// is assigned by the caller and persisted by the save, and Q520's row owns
    /// that caller. The model's field is filled by the load and read by nothing
    /// in production, so a caller that does not assign it leaves the field
    /// stale with no path that notices;
    /// [docs/found/Q803.md](../../../docs/found/Q803.md) records the
    /// measurement.
    Sun(bool),
    /// `RegionSettings.TelehubObject`, the id of the object the load placed as
    /// the region's telehub (`ArchiveReadRequest.cs` 764-777 at Pin10). The
    /// OAR load's fix-up assigns it and saves in the same breath (774-775), and
    /// Q219b's frame driver admits it from the queue's `SaveSettings` event.
    ///
    /// This is the one column the frame has no model of: `ferroan-scene`'s
    /// [`RegionSettings`](crate::settings) holds `telehub_object` and nothing
    /// reads it back, so the write goes to the row and stops there. The pin's
    /// save persists the whole object, `m_telehubObject` included, and its
    /// in-memory value then serves every later read;
    /// [docs/found/Q219b.md](../../../docs/found/Q219b.md)
    /// records the gap and the row that would close it.
    Telehub(uuid::Uuid),
}

/// One admitted `RegionSettings.Save()` the frame sent to the region's write
/// worker: Q803's script-driven sun save, and Q219b's OAR telehub save.
///
/// The job carries the one column of the pin's in-memory object the caller
/// named ([`SettingsSave`]) and not the whole model, because the model's other
/// fields belong to the viewer-driven writes and their own jobs carry them. The
/// region's leg opens the row, assigns the column and stores it, the same
/// read-modify-write `ferroan_region::region_info_write::save_settings_row`
/// runs for the five viewer-driven paths; [`crate::settings::prepared`] then
/// writes the three inert sun properties' constants whatever the row kept, as
/// the pin's `StoreRegionSettings` does with the same three properties.
#[derive(Debug)]
pub struct SettingsSaveJob {
    /// The column this save writes and the value for it ([`SettingsSave`]).
    pub what: SettingsSave,
    /// The caller's answer: `Ok(())` once the row is stored, `Err` with the
    /// store's own words when the read or the write failed, and a save the
    /// store skipped — no store configured, or no row for this region — is
    /// `Ok`, exactly as the five viewer-driven paths answer it
    /// ([`save_settings_row`](ferroan_region) documents both refusals).
    ///
    /// `None` when nobody is waiting for the answer. The frame thread cannot
    /// await this one: it admits the job and moves on, so the answer is for the
    /// caller that can — Q520's `osSetRegionSunSettings`, whose first production
    /// caller this path has until then, as Q569d's refresh dispatch had P5.80f's.
    pub done: Option<oneshot::Sender<Result<(), String>>>,
}

/// The queue the region's write worker drains for the script-driven saves
/// (Q803). Handed out once by
/// [`TerrainFrame::settings_save_inbox`](crate::TerrainFrame::settings_save_inbox).
pub type SettingsSaveInbox = tokio::sync::mpsc::Receiver<SettingsSaveJob>;

/// The frame's settings-save queue and the handle side of it.
pub(crate) fn settings_save_channel() -> (
    tokio::sync::mpsc::Sender<SettingsSaveJob>,
    SettingsSaveInbox,
) {
    // The guard for the one writer task, sized by [`SETTINGS_SAVE_JOBS`].
    tokio::sync::mpsc::channel(SETTINGS_SAVE_JOBS)
}

/// Script-driven environment stores the frame has admitted and the region's
/// environment worker has not taken yet (`region.environment-stores`, Q462).
///
/// The same four as [`SETTINGS_SAVE_JOBS`], for the same reason and a different
/// queue: both are a *script* call whose pin-side form is a synchronous event
/// invoke with no queue at all, so the bound is Ferroan's own in both cases, and
/// a script in a loop can fill either. They are two queues and not one because
/// the two workers hold different handles — the settings-save worker drains
/// `RegionWriteJob`s and holds an `ObjectStore` and a region uuid, while this
/// one holds the environment's own `Pool` and the region's `CapsRegistry`, which
/// the light-share walk needs and the row writer does not. Sharing one queue
/// would put a database write behind a viewer's estate write or the reverse, and
/// neither caller can be made to wait for the other.
pub const ENVIRONMENT_STORE_JOBS: usize = 4;

/// One script-driven `StoreOnRegion` and `WindlightRefresh` the frame admitted
/// (Q462).
///
/// The job carries **no payload but the caller's answer**, and that is the
/// pin's shape rather than an omission. `llSetEnvironment` and
/// `llReplaceEnvironment` mutate the object `GetRegionEnvironment()` returned
/// (`LSLSystemAPI.cs` 20910, 20928, 20938 and 20970, 20977, 20982) and then hand
/// *that same object* to `StoreOnRegion(env)` (20951, 20988). The module is the
/// one owner of it, the frame has already assigned it under the guard when it
/// admits the job, and the worker reads it back under the guard when it runs —
/// so a copy on the job would be a second value the two halves could disagree
/// about, which is the same objection [`SharedEnvironment`] carries for the
/// module itself. A job that carried the day length and day offset would also
/// have to say which of the module's two slots they landed on, and the module
/// answers that itself.
///
/// `done` is the caller's answer: `Ok(())` once the row is stored and the
/// refresh has been posted, `Err` with the store's own words when the read or
/// the write failed, `Err` when the queue is full or closed and nothing was
/// admitted, and `Ok` for a store the region skipped — the two arms
/// `store_and_refresh` answers `Ok` from at `crates/ferroan-region/src/
/// light_share_push.rs` 342-375, **no object store configured** and **a pool
/// that will not open**. A disabled module is not a third: neither
/// `StoreOnRegion` (`LSLSystemAPI.cs` 222-248) nor `WindlightRefresh` (259-288)
/// reads the pin's `Enabled` guard, so a disabled region's row is still written
/// and the region half of this row records why a guard added for consistency
/// with the module's other two stores would be a divergence and not one. The
/// settings save's skipped save answers `Ok` too, on its own two arms, which are
/// not these two. `None` admits the job with nobody waiting,
/// which is the shape both of Q462's setters use: the pin's `StoreOnRegion` and
/// `WindlightRefresh` return nothing the LSL call can carry, and
/// `llSetEnvironment` answers `ENV_OK` whatever they do (20949-20954).
#[derive(Debug)]
pub struct EnvironmentStoreJob {
    /// The caller's answer, as [`EnvironmentStoreJob`]'s own note gives.
    pub done: Option<oneshot::Sender<Result<(), String>>>,
}

/// The queue the region's environment worker drains for the script-driven
/// stores (Q462). Handed out once by
/// [`TerrainFrame::environment_store_inbox`](crate::TerrainFrame::environment_store_inbox).
pub type EnvironmentStoreInbox = tokio::sync::mpsc::Receiver<EnvironmentStoreJob>;

/// The frame's environment-store queue and the handle side of it.
pub(crate) fn environment_store_channel() -> (
    tokio::sync::mpsc::Sender<EnvironmentStoreJob>,
    EnvironmentStoreInbox,
) {
    // The guard for the one worker task, sized by [`ENVIRONMENT_STORE_JOBS`].
    tokio::sync::mpsc::channel(ENVIRONMENT_STORE_JOBS)
}
