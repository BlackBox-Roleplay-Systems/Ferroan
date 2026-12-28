// Copyright (c) 2026 Ferroan contributors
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
        let Some(row) = self.estate_base_row() else {
            // No estate row for this region: the fresh-grid case, and the pin
            // stores an `EstateID` 0 nothing matches. Nothing to admit and
            // nothing to report — a region with no estate is not a bound hit.
            return;
        };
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
