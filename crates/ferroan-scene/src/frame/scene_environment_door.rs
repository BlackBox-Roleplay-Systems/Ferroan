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
//   Source/OpenSim.Framework/RegionSettings.cs
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveReadRequest.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The environment module's door and the script-driven settings save's frame
//! half (Q803), in its own file per the row's busy-file rule as Q569d's
//! capability-light-share half is. `frame.rs` carries only the `mod` line, the
//! `settings_save_rx` field, the three dispatch arms and the three [`Request`]
//! variants; everything that reads the module, admits a save or hands the
//! region its queue lives here.
//!
//! The two halves are one ownership, not two. The region built the module and
//! owns it behind an `Arc` of tokio's mutex
//! (`SimulationState::environment`, `ferroan-region`); Q569d reads it
//! region-side for the light-share block and drops the guard before it posts.
//! This is the other end of that same `Arc`: installed once at startup, before
//! logins, and read on the frame thread through
//! [`TerrainFrame::environment_region_day_length`]. See
//! [`crate::environment_door`] for why the read takes the guard with
//! `blocking_lock` and why no guard is ever held across an await that waits on
//! this thread.
//!
//! The save is the frame's other half of the region's writer. The pin invokes
//! `OnSave` inline (`RegionSettings.cs` 120-123); Ferroan admits the job here
//! and the region's write worker runs it, so the frame thread never waits on a
//! database round trip and the row's read-modify-write stays on the one task
//! the five viewer-driven paths already serialise on.

use super::*;

use ferroan_diag::{Kind, refuse};

use crate::environment_door::{
    ENVIRONMENT_STORE_JOBS, EnvironmentStoreJob, SETTINGS_SAVE_JOBS, SettingsSave, SettingsSaveJob,
    SharedEnvironment,
};

impl TerrainFrame {
    /// Install the region's environment module (Q803). The region calls this
    /// once at startup, before logins, as the pin's `World.RequestModuleInterface`
    /// resolves only after `EnvironmentModule.AddRegion` (108-116) has
    /// registered it. The default until then is `None`, and a getter read
    /// answers `None` — the pin's pre-`RegionLoaded` state, which its
    /// `GetRegionEnvironment` (1007-1010) reaches as a throw on `m_scene` and
    /// this port answers as no environment.
    ///
    /// The argument is the region's own `Arc`, cloned from
    /// `SimulationState::environment`: the frame reads the module the cap
    /// handlers, the stores and the light-share push write, and a second
    /// instance would be a second `m_DefaultEnv` for one region.
    pub fn set_environment_module(
        &self,
        module: SharedEnvironment,
    ) -> Result<Pending<()>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::EnvironmentModule { module, reply })?;
        Ok(answer)
    }

    /// One getter read through the installed module, end to end (Q803): the
    /// post, the frame thread, the guard and the answer.
    ///
    /// `GetRegionDayLength` (`EnvironmentModule.cs` 1063-1066) is the getter
    /// this row reads, because it is one of the twelve the row names and it is
    /// the one of them with no clock in it — `GetDayFractionTime` (1013-1018)
    /// reads `Util.UnixTimeSinceEpochSecs` inside the method and has no seam,
    /// so a fixed clock is the oracle's problem and not the frame's. Q461 owns
    /// the fifteen LSL names this serves; the path is what was missing.
    ///
    /// The answer is `None` before the module's `RegionLoaded` ran, or before
    /// the region installed the module at all.
    pub fn environment_region_day_length(&self) -> Result<Pending<Option<i32>>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::EnvironmentRegionDayLength { reply })?;
        Ok(answer)
    }

    /// Admit one script-driven `RegionSettings.Save()` on the frame thread
    /// (Q803). The job goes to the region's write worker, which runs the same
    /// read-modify-write the five viewer-driven paths run; the frame thread
    /// does not wait for it.
    ///
    /// `use_estate_sun` is the value the caller supplies and not a read of the
    /// scene's model, for the reason [`SettingsSave::Sun`] gives:
    /// the pin assigns the model in `osSetRegionSunSettings`
    /// (`LSLSystemAPI.cs` 13546) and `Save()` at 13549 persists whatever the
    /// model holds, so the assignment and the save belong to the same caller,
    /// and that caller is Q520's. This arm does not assign the model either,
    /// and the measured reason is that nothing reads it: the field is filled by
    /// the load, no packet sends it — the estate-menu packet sends the literal
    /// `false` — and no write path copies it onto a row, so an assignment here
    /// would move a field no path can observe.
    ///
    /// `done` is the caller's answer: `Ok(())` once the row is stored, `Err`
    /// with the store's own words when the read or the write failed, `Err` when
    /// the queue is full or closed and the save was never admitted, and `Ok`
    /// for a save the store skipped — no store configured, or no row for this
    /// region — which is what the five viewer-driven paths answer too. `None`
    /// admits the job with nobody waiting.
    ///
    /// A refused post is [`TerrainError::Stopped`], like every other request on
    /// a frame that has stopped. A refused *queue* is the `Err` above, and only
    /// the full one also reports `region.settings-saves`: that arm meets the
    /// bound and says so, while the closed one has no bound to report — a queue
    /// with no receiver is not a queue at [`SETTINGS_SAVE_JOBS`] — so it warns
    /// on the `tracing` registry and answers, and the caller's `Err` is the
    /// readout while the line is the operator's. The facade is `tracing` and
    /// not `log` for the reason the comment at the arm gives.
    pub fn save_region_settings(
        &self,
        use_estate_sun: bool,
        done: Option<oneshot::Sender<Result<(), String>>>,
    ) -> Result<(), TerrainError> {
        self.request(Request::SaveRegionSettings {
            use_estate_sun,
            done,
        })
    }

    /// The region's write worker takes this once and runs each admitted save.
    /// The queue is the frame's own and bounded by
    /// [`SETTINGS_SAVE_JOBS`]; the worker it feeds is the region's, so a save
    /// and a viewer write cannot interleave a read-modify-write of the row.
    pub fn settings_save_inbox(&self) -> Option<crate::environment_door::SettingsSaveInbox> {
        self.settings_save_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// The region's environment worker takes this once and runs each admitted
    /// store (Q462). The queue is the frame's own and bounded by
    /// [`ENVIRONMENT_STORE_JOBS`]; the worker it feeds holds the environment's
    /// `Pool` and the region's `CapsRegistry`, which the settings-save worker
    /// does not, so the two are separate queues and separate tasks and a store
    /// never queues behind a viewer's estate write.
    pub fn environment_store_inbox(
        &self,
    ) -> Option<crate::environment_door::EnvironmentStoreInbox> {
        self.environment_store_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }
}

impl Scene {
    /// The frame-thread read behind
    /// [`TerrainFrame::environment_region_day_length`] (Q803).
    ///
    /// The guard is taken with `blocking_lock` and dropped before the answer is
    /// built: `get_region_day_length` copies an `i32` out of the environment
    /// and nothing here holds the module while the frame goes on to the next
    /// request. The frame loop is a plain thread, so blocking on it is the
    /// honest wait and not a yield to a scheduler this thread does not live in.
    pub(super) fn environment_region_day_length(&self) -> Option<i32> {
        let module = self.environment.as_ref()?;
        let module = module.blocking_lock();
        module.get_region_day_length()
    }

    /// The admit behind [`TerrainFrame::save_region_settings`] (Q803) and
    /// behind an OAR load's telehub fix-up (Q219b), on the frame thread. A full
    /// or closed queue refuses the save and reports `region.settings-saves`
    /// before the answer goes back, so a script loop cannot grow the queue and a
    /// refused save leaves a readout.
    ///
    /// `done` is `None` on the OAR path: the load's driver admits the write and
    /// moves on, so a refusal there reaches the operator through the
    /// `region.settings-saves` readout and the line below and not through a
    /// caller. That is the pin's own shape for this save — `Save()` is an event
    /// invoke at `ArchiveReadRequest.cs` 775 with no answer channel — and the
    /// divergence it leaves is recorded in [docs/found/Q219b.md](../../../../docs/found/Q219b.md).
    ///
    /// The return is the admission's own verdict, in the same words the `done`
    /// channel would have carried: `Ok(())` when the job is on the queue, `Err`
    /// when the queue is full or closed and the job was dropped. The two callers
    /// that pass `None` ignore it, because their refusal reaches the operator
    /// through the readout and the line; Q520's write does not, because that call
    /// answers a script and the script is entitled to know its setting did not
    /// land. The pin has no such verdict to return — `rs.Save()` is an event
    /// invoke and `osSetRegionSunSettings` answers void whatever the store does
    /// with the row (`LSLSystemAPI.cs` 13549, `RegionSettings.cs` 120-123) — so
    /// this is Ferroan's own bound showing itself, and the divergence is recorded
    /// in [docs/found/Q520.md](../../../../docs/found/Q520.md).
    pub(super) fn admit_settings_save(
        &mut self,
        what: SettingsSave,
        done: Option<oneshot::Sender<Result<(), String>>>,
    ) -> Result<(), String> {
        let job = SettingsSaveJob { what, done };
        match self.settings_save_tx.try_send(job) {
            Ok(()) => Ok(()),
            Err(tokio::sync::mpsc::error::TrySendError::Full(job)) => {
                refuse(
                    ferroan_diag::REGION_SETTINGS_SAVES,
                    Kind::Hard,
                    SETTINGS_SAVE_JOBS as u64,
                    SETTINGS_SAVE_JOBS as u64 + 1,
                    "settings save",
                );
                let text = "the settings-save queue is full".to_owned();
                let _ = job.done.map(|done| done.send(Err(text.clone())));
                Err(text)
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(job)) => {
                // The `tracing` facade and not `log`: `ferroan_log::install`
                // builds a tracing registry and nothing else, `ferroan-log`
                // depends on neither `log` nor `tracing-log`, and no `log`
                // logger is installed anywhere in the workspace, so a `log::`
                // record is emitted to nobody — the note `frame.rs` carries at
                // the closed give queue's own drop (Q625), and the reason that
                // drop's line is pinned by a capturing test rather than left in
                // a document. This one cannot be pinned that way: the arm runs
                // on the frame thread, and the frame thread's emission is the
                // wall Q665's note describes, which no test-thread subscriber
                // reaches. The region half of this same row warns on `tracing`
                // throughout, 253 lines against none on `log`.
                tracing::warn!(
                    "ferroan-scene: no settings-save worker; the region's settings were not saved"
                );
                let text = "the settings-save queue is closed".to_owned();
                let _ = job.done.map(|done| done.send(Err(text.clone())));
                Err(text)
            }
        }
    }

    /// The admit behind Q462's two setters, on the frame thread
    /// (`scene_environment_calls.rs`'s `scene_set_environment` and
    /// `scene_replace_environment`, at `LSLSystemAPI.cs` 20949-20953 and
    /// 20986-20990). A **full** queue refuses the store and reports
    /// `region.environment-stores` before the answer goes back, so a script loop
    /// cannot grow the queue and a refused store leaves a readout. A **closed**
    /// one — no worker holds the receiver — warns on the `tracing` registry and
    /// reports nothing, because a queue with no receiver is not a queue at this
    /// bound; that is the limits row's own wording for this id and the split the
    /// two arms below carry. [`Self::admit_settings_save`] holds the same two
    /// arms for the settings save, on a queue the row writer does not serve.
    ///
    /// Neither setter waits on it and neither can. The pin's `StoreOnRegion(env)`
    /// and `WindlightRefresh(0)` return nothing the LSL call carries, and
    /// `llSetEnvironment` answers `ENV_OK` whatever they do (20954), so the job
    /// carries no caller and `done` is `None` on both paths. A row that wants the
    /// answer — Q463's agent environment, or a viewer-driven store that has to
    /// report a failure — passes a channel and gets the `Err` the two arms above
    /// send, exactly as [`TerrainFrame::save_region_settings`] does.
    ///
    /// The mutation this follows is already on the module when the job is
    /// admitted, so the worker reads the stored row back under its own guard and
    /// not from the job: [`EnvironmentStoreJob`] carries no payload, for the
    /// reason its own note gives.
    pub(super) fn admit_environment_store(&mut self) {
        let job = EnvironmentStoreJob { done: None };
        match self.environment_store_tx.try_send(job) {
            Ok(()) => {}
            Err(tokio::sync::mpsc::error::TrySendError::Full(job)) => {
                refuse(
                    ferroan_diag::REGION_ENVIRONMENT_STORES,
                    Kind::Hard,
                    ENVIRONMENT_STORE_JOBS as u64,
                    ENVIRONMENT_STORE_JOBS as u64 + 1,
                    "environment store",
                );
                let _ = job
                    .done
                    .map(|done| done.send(Err("the environment-store queue is full".to_owned())));
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(job)) => {
                // The `tracing` facade and not `log`, for the reason the
                // settings save's own closed arm gives: `ferroan_log::install`
                // builds a tracing registry and nothing else, no `log` logger is
                // installed anywhere in the workspace, and a `log::` record is
                // emitted to nobody.
                tracing::warn!(
                    "ferroan-scene: no environment-store worker; the region's environment was changed but not stored"
                );
                let _ = job
                    .done
                    .map(|done| done.send(Err("the environment-store queue is closed".to_owned())));
            }
        }
    }
}
