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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The estate write's frame half (Q723): the base row the region installs, the
//! queue the frame thread admits into, and the admit itself.
//!
//! `frame.rs` carries the `mod` line, the [`Request`] variants, the
//! `estate_write_rx` and `estate_base` fields and the two dispatch arms; this
//! file carries the three doors. The shape is Q803's settings save exactly —
//! sender on [`Scene`], receiver on the handle and handed out once, one bounded
//! queue, one region-side task — and for the same reason: the admit runs on the
//! frame loop thread, which owns the scene (D6) and must not make a database
//! round trip.
//!
//! What differs is what the job carries. Q803's job carries one column of
//! `RegionSettings` and the region's worker reads the row to assign it onto;
//! this one carries the **whole** [`StoredEstate`], because the pin stores the
//! one live `EstateSettings` object and not a patch
//! (`EstateManagementModule.cs` 2268, 2300 and 871 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`). Building it is
//! [`estate_row_for_write`]'s overlay, and the reason the base row has to be
//! installed at all is in that function's document: three columns and three
//! lists of the row have no field on [`EstateInfo`], so the model cannot be the
//! whole answer.

use super::*;

use crate::estate_store::StoredEstate;
use crate::estate_write::{EstateWriteJob, estate_row_for_write};

impl TerrainFrame {
    /// Install the estate row the region loaded at startup (Q723). Call it
    /// beside [`Self::set_region_info_model`], before logins: the first estate
    /// write this frame admits overlays the live model onto this row, and a
    /// frame that installed nothing admits nothing.
    ///
    /// The pin has no equivalent call and needs none — `Scene.RegionInfo.
    /// EstateSettings` *is* the row it loaded (`Scene.cs` 940-947) — and this is
    /// Ferroan paying for the split between [`crate::region_info::EstateInfo`],
    /// which the `RegionInfo` packet and the estate floater read, and
    /// [`StoredEstate`], which the store writes.
    pub fn set_estate_base(&self, row: Option<StoredEstate>) -> Result<Pending<()>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::EstateStoreBase { row, reply })?;
        Ok(answer)
    }

    /// The region's estate writer takes this once and stores each admitted row.
    /// The queue is the frame's own and bounded by
    /// [`ESTATE_WRITE_JOBS`](crate::estate_write::ESTATE_WRITE_JOBS); the writer
    /// is the region's, so no two rows interleave a list replacement.
    ///
    /// [`ESTATE_WRITE_JOBS`]: crate::estate_write::ESTATE_WRITE_JOBS
    pub fn estate_write_inbox(&self) -> Option<crate::estate_write::EstateWriteInbox> {
        self.estate_write_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }
}

impl Scene {
    /// The row one estate write stores, or `None` when the region loaded no
    /// estate row and there is nothing to overlay onto.
    ///
    /// A fresh grid is the `None` case and the only one: the pin's
    /// `Scene.LoadEstateSettings` (`Scene.cs` 940-947 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) leaves a fresh
    /// `EstateSettings` with `EstateID` 0 on the model when the store has no row
    /// for the region, and a viewer's flag change then stores that 0 — an `UPDATE`
    /// matching nothing on SQLite and PostgreSQL and a `REPLACE` inserting a row
    /// keyed 0 on MySQL. [`write_estate`](crate::estate_store) refuses `EstateID`
    /// 0 before it writes, so Ferroan stores nothing here and the
    /// divergence is [docs/found/Q723.md](../../../../../docs/found/Q723.md)'s.
    pub(super) fn estate_base_row(&self) -> Option<StoredEstate> {
        let base = self.estate_base.as_ref()?;
        Some(estate_row_for_write(base, &self.region_info.estate))
    }

    /// Admit one estate write (Q723) on the frame thread, after the caller has
    /// committed the change to the live model. A full queue refuses the write and
    /// reports `estate.write-queue` before returning, so a manager clicking
    /// through a list cannot grow the queue and the refusal leaves a readout. A
    /// closed queue is not a bound and reports nothing: it means the writer task
    /// has already ended and dropped the receiver, after a drain or an `abort`,
    /// and that arm logs the loss instead.
    ///
    /// `notify` is the pin's `TriggerEstateInfoChange` (Q720): `true` asks the
    /// region's writer to raise it once this row is stored, which is what
    /// `execExpDeltaRequests`'s flush does at `EstateManagementModule.cs` 1341
    /// and what keeps a second region serving the same estate from holding the
    /// old lists and writing them back on its next estate edit. `false` is the
    /// other three admits, whose raiser is the caller's or does not exist yet.
    ///
    /// The refusal leaves the live model carrying the change and the store
    /// without it, which is the pin's own split seen from the other side: the
    /// pin's object and its row are one, and a `StoreEstateSettings` that throws
    /// leaves the object changed and the row not. Nothing retries either, and a
    /// refused write raises nothing — as the pin's does not, its exception
    /// leaving the flush before 1341.
    pub(super) fn admit_estate_write(&mut self, notify: bool) {
        // `None` is the fresh-grid case and the only one: the region loaded no
        // estate row, there is nothing to overlay onto, and the pin's store of an
        // `EstateID` 0 matches nothing on two of the three backends. Nothing to
        // admit and nothing to report — a region with no estate is not a bound
        // hit — so the queue is not touched and `estate.write-queue` stays quiet.
        if let Some(row) = self.estate_base_row() {
            self.push_estate_row(row, notify);
        }
    }

    /// Admit one estate write carrying the three Experience lists a queued delta
    /// **retained**, instead of the ones the live model holds now (Q720).
    ///
    /// The pin's flush stores the settings object its `changed` dictionary holds,
    /// and each branch gave that dictionary the live object
    /// (`EstateManagementModule.cs` 1433, 1454, 1486, 1507, 1542, 1563 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and the flush stores it at
    /// 1339. What is stored is therefore the object the delta edited, and not
    /// whatever `Scene.RegionInfo.EstateSettings` points at when the flush runs:
    /// an incoming estate update replaces that model, and with it the object the
    /// scene holds, while the dictionary keeps the one it was given. Ferroan
    /// builds its row from the live model at admit time, so without the retained
    /// lists a reload landing between an accepted delta and the flush stores the
    /// reloaded row and the accepted edit is gone where the pin keeps it.
    ///
    /// Only the three lists this worker owns are retained. Every other column,
    /// and the three the model does not carry at all, keep coming from the live
    /// model and the base row, because the pin's one retained object has no
    /// Ferroan counterpart: `EstateInfo` and [`StoredEstate`] are two shapes and
    /// the row is an overlay of both, as [`estate_row_for_write`]'s own document
    /// says. A reload that moves a column this worker never touches therefore
    /// still reaches the store here where the pin's would not, and that is
    /// recorded in the entry rather than fixed.
    ///
    /// `retained` is `(key, allowed, blocked)`. Each list is bounded where it
    /// comes from, at a stated figure: the add branches refuse past
    /// [`ESTATE_EXPERIENCE_LIMIT`](crate::estate::ESTATE_EXPERIENCE_LIMIT) (the
    /// pin's 1409, 1462, 1518), so one run's own additions cannot grow them, and
    /// the only path that puts more than those 8 into a list is the store's,
    /// which [`estate.list-rows`](../../../../docs/limits/estate.list-rows.md)
    /// bounds at **4096 ids a list** and refuses rather than truncating - on
    /// every read and on every write, in `crates/ferroan-scene/src/estate_store.rs`
    /// for SQLite, MySQL and PostgreSQL alike. So 4096 is the figure these three
    /// lists inherit, enforced there and not by argument about where a list came
    /// from. The copy here is bounded by that same figure because it is a copy
    /// and not a new length: one batch holds one triple, assigned and never
    /// appended, so the row this admits cannot be longer than the row the model
    /// was loaded from. `push_estate_row` does **not** run that test - it builds
    /// the `EstateWriteJob` and `try_send`s it - so the row's lengths reach the
    /// test through the region's writer, which calls `ferroan_scene::write_estate`
    /// (`crates/ferroan-region/src/estate_write.rs` 278) and that runs
    /// `within_write` over all seven lists (`crates/ferroan-scene/src/estate_store.rs`
    /// 366-384, called at 177) before it dispatches to any backend.
    pub(super) fn admit_estate_experience_write(
        &mut self,
        notify: bool,
        retained: (Vec<Uuid>, Vec<Uuid>, Vec<Uuid>),
    ) {
        let Some(mut row) = self.estate_base_row() else {
            // The same fresh-grid case as `admit_estate_write`, and the same
            // answer: there is no row to carry the retained lists onto.
            return;
        };
        row.key_experiences = retained.0;
        row.allowed_experiences = retained.1;
        row.blocked_experiences = retained.2;
        self.push_estate_row(row, notify);
    }

    /// The one queue: report a refusal under `estate.write-queue` when it is
    /// full, and hand the row to the region's writer when it is not.
    fn push_estate_row(&mut self, row: StoredEstate, notify: bool) {
        let job = EstateWriteJob { row, notify };
        match self.estate_write_tx.try_send(job) {
            Ok(()) => {}
            Err(tokio::sync::mpsc::error::TrySendError::Full(job)) => {
                refuse(
                    ferroan_diag::ESTATE_WRITE_QUEUE,
                    Kind::Hard,
                    crate::estate_write::ESTATE_WRITE_JOBS as u64,
                    crate::estate_write::ESTATE_WRITE_JOBS as u64 + 1,
                    "estate write",
                );
                let _ = job;
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(job)) => {
                // The `tracing` facade and not `log`, for the reason
                // `admit_settings_save`'s comment gives: no `log` logger is
                // installed anywhere in the workspace. The arm runs on the frame
                // thread, whose emission no test-thread subscriber reaches, so
                // this line is not pinnable and the readout above is.
                tracing::warn!("ferroan-scene: no estate writer; the estate row was not stored");
                let _ = job;
            }
        }
    }
}
