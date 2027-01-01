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
//   Source/OpenSim.Data.MySQL/MySQLEstateData.cs
//   Source/OpenSim.Data.PGSQL/PGSQLEstateData.cs
//   Source/OpenSim.Data.SQLite/SQLiteEstateData.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateModule.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateConnector.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's estate writer (Q723): the one task that stores the estate rows
//! the frame thread admits, and the bound a region stop gives that drain.
//!
//! The pin has no writer. `Scene.EstateDataService.StoreEstateSettings` runs
//! synchronously on whichever thread calls it — three of its call sites, the
//! two flag handlers (`EstateManagementModule.cs` 2268 on the UDP path and
//! 2300 on the `EstateChangeInfo` cap at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and the access delta worker's
//! idle flush (871) — and no backend wraps the whole store
//! in one transaction: MySQL and PostgreSQL open a connection of their own for
//! the settings row and again for every list (`MySQLEstateData.cs` 249-288,
//! `PGSQLEstateData.cs` 249-283), while SQLite holds one connection for the life
//! of the store (`SQLiteEstateData.cs` 71-72) and runs the same statements on it
//! (230-270). Ferroan cannot: the two flag handlers arrive at
//! `TerrainFrame::estate_flag_write` and the flush at the frame's
//! `EstateAccessDelta` arm, so all three are answered from the frame loop
//! thread, which runs on its own thread and not as an async task (D6), owns the
//! scene while circuits do the I/O (D39) and makes no database round trip. The
//! pin's own delta worker already takes its flush off the thread that received
//! the request (`EstateManagementModule.cs` 834, 839). So the frame admits a
//! **whole** [`StoredEstate`] row into a queue bounded by `estate.write-queue`
//! and this task stores it.
//!
//! One task and not one per path, for the reason the sibling write worker's
//! document gives for its own (`region_info_write.rs`), applied to this row's
//! lists: the pin stores the one live `EstateSettings` object, and
//! `StoreEstateSettings` replaces each of the seven with a delete followed by
//! inserts — one transaction per list on SQLite (`SQLiteEstateData.cs`
//! 303-360, whose comment at 333 reads "One transaction per list, as in
//! SaveBanList") and no transaction at all on MySQL and PostgreSQL
//! (`MySQLEstateData.cs` 321-381, `PGSQLEstateData.cs` 347-397, each list opening
//! its own connection) — so two tasks could interleave one estate's list
//! replacement and leave a half-replaced list. The queue keeps the order the
//! frame admitted the rows in, and this task keeps one from running inside
//! another.
//!
//! # The raiser
//!
//! A job can ask this task to raise the estate's info change once its row is
//! stored (Q720). The pin's experience-delta flush does: it stores every changed
//! row (1338–1339) and then calls `TriggerEstateInfoChange` (1341), which posts
//! `update_estate` to the estate's other regions (`EstateModule.cs` 206–214 →
//! `EstateConnector.cs` 109–128), and a region that does not hear of the change
//! keeps the experience lists it loaded at startup and writes them back over
//! everyone else's on its next estate edit.
//!
//! The raiser is the job's and not the task's because the pin's is the flush's:
//! the flag writes raise from their own handlers (`EstateManagementModule.cs`
//! 2275 and 2304, already wired in `estate_change_info.rs`) and the access delta
//! flush raises at 873, which no Ferroan path does yet. A task that raised for
//! every row would post `update_estate` twice for a flag write, so
//! [`EstateWriteJob::notify`](ferroan_scene::estate_write::EstateWriteJob) says
//! per row which raiser this is.
//!
//! The order is the pin's: a store that fails raises nothing, its exception
//! leaving the flush before 1341. What that leaves is a live model carrying the
//! change and a store without it, which is the split the writer already inherits
//! and the reason a refusal here is logged rather than retried.
//!
//! # The drain
//!
//! A region stop waits for the queue with a limit, which is the one thing the
//! pin's synchronous invoke needs no equivalent of: it has no queue to drain.
//! [`ESTATE_DRAIN_BOUND`] is that limit and `estate.stop-bound` its readout. The
//! close is a signal and not the frame's sender dropping, and the signal is what
//! ends the wait: the task latches it, serves the rows still in the queue and
//! leaves on the queue's emptiness. A sender-wait cannot end it instead — the
//! frame's own sender lives on `Scene` and drops with the frame thread's scene,
//! but the process still holds `Arc<TerrainFrame>` clones past `stage_shutdown`,
//! the cap set's and the remote-admin mounts', so the sender drops only after
//! the drain has answered, and a wait on it would park every region stop's drain
//! on its full bound. The signal alone is safe to end on: the two flag doors and
//! the access-delta flush admit only as frame requests sent by the circuit
//! dispatch or by the region's servers, and `stage_circuits` drains or aborts
//! the dispatch and `stage_shutdown` stops the servers before the drain runs, so
//! the queue the signal finds is the queue's last. A crossing aborts the task,
//! reports the bound in milliseconds on both sides and answers `false`; the rows
//! left in the queue are dropped with their jobs, the estate can be left
//! half-written — the pin's own store is not transactional across its statements
//! either, and its shutdown never reaches that state only because its write is
//! inline and finished before the shutdown proceeds — and the live model keeps
//! the change the store does not, which is the same split a full
//! `estate.write-queue` leaves and for the same reason.
//!
//! The stop that drains is `stage_shutdown`'s (`startup.rs`), the process
//! shutdown, immediately after the final backup and before `finish_region`.
//! [`crate::region_stop::RegionStop`] does not drain and cannot without a slot
//! on its `Parts`, which Q805's stop owns; that path has no production caller
//! yet, since the attachment belongs to Q690, and docs/found/Q723.md records the
//! deferral rather than claiming a bound no code waits under.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use ferroan_db::Pool;
use ferroan_scene::estate_write::{EstateWriteInbox, EstateWriteJob};
use ferroan_scene::{EstateError, write_estate};

use crate::config::RegionConfig;
use crate::estate_connector::EstateConnector;

/// The bound one wait in a region stop's estate drain takes
/// ([`EstateWriter::drain`]).
///
/// Five seconds, the figure [`crate::region_stop::STOP_BOUND`] gives the runtime
/// stop's six waits and `stage_shutdown` gives each of the three servers before
/// it aborts them, for the same reason: the pin's close is unbounded, so any
/// bound here is Ferroan's, and a half-run write is worse than a slow one. It is
/// its own id rather than a row added to `region.stop-bound` because that entry
/// says the process shutdown passes no bound and one file per entry
/// ([D-Q790](../../../docs/decisions/D-Q790-docs-one-file-per-entry.md)) forbids
/// editing another entry:
/// [docs/limits/estate.stop-bound.md](../../../docs/limits/estate.stop-bound.md).
pub const ESTATE_DRAIN_BOUND: Duration = Duration::from_secs(5);

/// The route the drain reports under `estate.stop-bound`.
const DRAIN_ROUTE: &str = "estate-drain";

/// One region's estate writer: the task that stores the admitted rows, and the
/// signal that ends the task's wait.
///
/// The signal is taken by [`Self::drain`], so a second drain finds a closed
/// writer and answers `true` without waiting: the shape of the guard
/// [`crate::region_stop::RegionStop`] already holds, where a second stop answers
/// [`crate::region_stop::StopAnswer::AlreadyClosing`] and runs nothing, and of
/// the pin's own `m_shuttingDown` flag (`Scene.cs` 1561-1565 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), which logs that it is already
/// closing and returns.
pub struct EstateWriter {
    task: JoinHandle<()>,
    close: Option<oneshot::Sender<()>>,
}

impl EstateWriter {
    /// Start the writer over `inbox`, storing each admitted row through `pool`
    /// and raising the estate's info change for the rows that ask for it.
    ///
    /// `connector` is the estate connector (Q725) a job's `notify` flag posts
    /// through (Q720). It is an `Option` because the writer runs for a region
    /// with an estate store and not necessarily for one with an estate
    /// connection, and the flag is advisory on this path: with no connector
    /// there is nobody to post to, and the pin's own raiser reaches a
    /// `null` event.
    ///
    /// The task ends when [`Self::drain`] signals it — after it has served the
    /// rows still in the queue — or when every sender for `inbox` is gone on its
    /// own. A row the store refused is logged and dropped, and its raiser does
    /// not run: the pin's flush has the same shape, `StoreEstateSettings`
    /// throwing out of the store loop at `EstateManagementModule.cs` 1338–1339
    /// and leaving the raiser at 1341 unsaid, and the synchronous invoke has no
    /// retry either. What that leaves is the live object changed and the row
    /// not, which is the split this writer inherits.
    #[must_use]
    pub fn spawn(
        pool: Arc<Pool>,
        mut inbox: EstateWriteInbox,
        connector: Option<Arc<EstateConnector>>,
    ) -> Self {
        let (close, mut signaled) = oneshot::channel();
        let task = tokio::spawn(async move {
            let mut closing = false;
            loop {
                if closing {
                    // The signal fired: admissions are over and the wait the
                    // drain owes ends here. Serve the rows still in the queue,
                    // in order, and leave on the queue's emptiness — not on the
                    // sender's drop: the process holds `Arc<TerrainFrame>`
                    // clones past `stage_shutdown`, the cap set's and the
                    // remote-admin mounts', so the frame's sender drops only
                    // after the drain has answered, and a `recv` here would
                    // park every region stop's drain on its full bound.
                    loop {
                        match inbox.try_recv() {
                            Ok(job) => store(&pool, &job, connector.as_deref()).await,
                            Err(
                                tokio::sync::mpsc::error::TryRecvError::Empty
                                | tokio::sync::mpsc::error::TryRecvError::Disconnected,
                            ) => return,
                        }
                    }
                }
                tokio::select! {
                    job = inbox.recv() => match job {
                        Some(job) => store(&pool, &job, connector.as_deref()).await,
                        None => return,
                    },
                    _ = &mut signaled => closing = true,
                }
            }
        });
        Self {
            task,
            close: Some(close),
        }
    }

    /// Abandon the writer without waiting for the queue, the way every other
    /// worker in a start-up failure's cascade is abandoned
    /// (`startup.rs`'s `stage_register`).
    ///
    /// This is the *no* region's drain: a start that failed to register serves no
    /// viewer, so no estate change was ever announced to one and the rows still
    /// queued go with every other worker's. The bound is for a stop that has a
    /// region behind it, and [`Self::drain`] is that wait.
    pub async fn abort(&mut self) {
        self.close = None;
        self.task.abort();
        let _ = (&mut self.task).await;
    }

    /// Signal that admissions are over and wait for the writer to store
    /// everything still admitted, under `bound`. `true` when the task exited
    /// inside the bound.
    ///
    /// A crossing reports `estate.stop-bound` with the bound in milliseconds on
    /// both sides — `configured` and `observed` are both the bound, because the
    /// bound is the only value this id can record — aborts the task and answers
    /// `false`. What the abort can leave is an estate half-written, and that is
    /// the pin's own window and not a wider one: `write_estate` mirrors
    /// `StoreEstateSettings` statement for statement, the settings row outside
    /// any transaction on all three backends and the seven list saves one
    /// transaction each on SQLite and none on MySQL and PostgreSQL, so an abort
    /// rolls back at most one SQLite list and leaves the row and every list
    /// behind it as the store found them. The pin's own shutdown cannot reach
    /// that state, its write being inline and finished before the shutdown
    /// proceeds; this bound trades the wait for it, and
    /// [docs/found/Q723.md](../../../docs/found/Q723.md) records the trade.
    pub async fn drain(&mut self, bound: Duration) -> bool {
        let Some(close) = self.close.take() else {
            return true;
        };
        // INFALLIBLE: the receiver errs only when the task has exited, which is
        // the answer this returns anyway.
        let _ = close.send(());
        match tokio::time::timeout(bound, &mut self.task).await {
            Ok(_) => true,
            Err(_) => {
                let millis = u64::try_from(bound.as_millis()).unwrap_or(u64::MAX);
                ferroan_diag::drop_bound(
                    ferroan_diag::ESTATE_STOP_BOUND,
                    ferroan_diag::Kind::Hard,
                    millis,
                    millis,
                    DRAIN_ROUTE,
                );
                tracing::warn!(
                    "ferroan-region: the estate writer did not exit inside its {millis} ms \
                     bound; it is aborted with the rows still queued"
                );
                self.task.abort();
                let _ = (&mut self.task).await;
                false
            }
        }
    }
}

/// Store one admitted row, logging a refusal once, then raise the estate's info
/// change for the row that asked for it (Q720).
///
/// The raiser is `TriggerEstateInfoChange` at `EstateManagementModule.cs` 1341,
/// which the pin's idle flush runs once after its store loop (1338–1339) and
/// only when the batch changed a row: a `StoreEstateSettings` that throws leaves
/// 1341 unsaid, and this order is why. The raise posts `update_estate` to the
/// estate's other regions (`EstateModule.cs` 206–214 → `EstateConnector.cs`
/// 125), and without it a second region serving this estate keeps the lists it
/// loaded at startup and writes them back over the change on its next estate
/// edit. A refusal there is logged and carried on from, as
/// `estate_change_info.rs`'s two raisers carry theirs on: the row is stored and
/// the only thing lost is the news of it.
async fn store(pool: &Pool, job: &EstateWriteJob, connector: Option<&EstateConnector>) {
    if let Err(error) = write_estate(pool, &job.row).await {
        // A bound refusal already reported itself under its own id at the check
        // that refused it (`estate.text-bytes`), so this line names the bound and
        // the estate and does not report the same bound twice — the reason
        // `stage_estate`'s row-read warn gives for its own `EstateError::Limit`
        // arm.
        match error {
            EstateError::Limit(id) => {
                tracing::warn!(
                    "ferroan-region: the estate write was refused by the {id} bound; estate {} \
                     keeps its live values and the store its previous row",
                    job.row.estate_id
                );
            }
            other => {
                tracing::warn!(
                    "ferroan-region: the estate write failed; estate {} keeps its live values \
                     and the store its previous row: {other}",
                    job.row.estate_id
                );
            }
        }
        return;
    }
    if !job.notify {
        return;
    }
    let Some(connector) = connector else {
        // This region stores rows and has no estate connection to post to, so
        // the news has nowhere to go. Not a refusal and not a bound: the pin's
        // raiser invokes a `null` event and returns.
        return;
    };
    if let Err(error) = connector.on_estate_info_change().await {
        tracing::warn!(
            error = %error,
            "ferroan-region: the estate write landed but the estate's other regions were not told"
        );
    }
}

/// The pool the estate writer stores through, or `None` when this region has no
/// estate store to write to and there is no writer to start.
///
/// A second pool and not the one `build_create_context` opens for
/// `admin_create_region` (`main.rs`): that one is moved into the remote-admin
/// context and this one outlives the frame, and the pin opens its own connection
/// per `StoreEstateSettings` call anyway, so sharing would buy a lock and cost
/// the create flow's independence. The silent `None` is the pin's own — no
/// configured store, or a SQLite file that is not on disk, which is the expected
/// case on a fresh grid exactly as `stage_estate`'s row read treats it — and the
/// two refused cases warn here, because without a writer every admitted estate
/// row is dropped and these lines are the only place that is visible.
pub async fn open_writer_pool(config: &RegionConfig) -> Option<Arc<Pool>> {
    let (Some(connection), Some(kind)) = (config.estate_store.as_deref(), config.estate_kind)
    else {
        if config.estate_store.is_some() {
            tracing::warn!(
                "ferroan-region: the estate connection has no SQLite, MySQL or PostgreSQL \
                 provider; estate writes will not be stored"
            );
        }
        return None;
    };
    match ferroan_scene::open_create_pool(connection, kind).await {
        Ok(Some(pool)) => Some(Arc::new(pool)),
        Ok(None) => None,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the estate store was not opened for the estate writer: {error}; \
                 estate writes will not be stored"
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    //! The drain, which is the one thing the pin's synchronous store needs no
    //! equivalent of: a region stop waits for the rows the frame thread admitted
    //! and gives that wait a limit.
    //!
    //! None of these store a row. The estate tables are absent from the scratch
    //! file below, so [`write_estate`] answers an error and the writer logs it —
    //! and the crossing's one row never even reaches the table, its store
    //! blocked on the pool connections the test holds — so what the tests witness
    //! is the writer's own behaviour: what it serves, when it exits, and what a
    //! crossing reports. The rows' journey from the frame thread to a committed
    //! row that the pin reads back is `cargo xtask estate cross`'s, on SQLite,
    //! MySQL and PostgreSQL.

    use super::*;
    use crate::estate_connector::{SendJob, connector_with};
    use ferroan_scene::estate_write::ESTATE_WRITE_JOBS;
    use ferroan_scene::{TerrainFrame, create_new_estate, default_stored, load_estate_by_id};
    use ferroan_testkit::TempDir;
    use uuid::Uuid;

    /// This region's own id, which the connector keys its known-covenant map on
    /// and which an estate-info post carries no field for.
    const REGION: Uuid = Uuid::from_u128(0x0720_ffff_ffff_ffff_ffff_ffff_ffff_ffff);

    /// How many times `estate.stop-bound` has reported a drop in this process.
    /// The counter is process-global and [`EstateWriter::drain`] is the one call
    /// that moves it, so a delta read here is this test's only while
    /// `STOP_BOUND_SERIAL` holds: two tests below read it and libtest runs their
    /// bodies in parallel, and one's crossing landing between the other's `before`
    /// snapshot and its re-read would satisfy a delta that read never moved and
    /// fail one that expected nothing to move.
    fn stop_bound_drops() -> u64 {
        let needle = format!(
            "ferroan_limit_hits_total{{limit=\"{}\",action=\"drop\"}} ",
            ferroan_diag::ESTATE_STOP_BOUND
        );
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
            .unwrap_or(0)
    }

    /// The `estate.stop-bound` counter is process-global, so the tests below
    /// that read it take this lock and compare exact deltas rather than a total:
    /// one's crossing would otherwise be reachable from the other's assertion,
    /// which is not the claim either makes. The fix's witness holds it too,
    /// without reading: a crossing there — one only a loaded host's delay could
    /// produce — is the same contamination from the other side. Each holds it
    /// for its whole body, because the window it closes spans the drain's wait
    /// and the wait is the behaviour under test — which is why this is a `tokio`
    /// lock and not `region_info_write.rs`'s `std::sync` `TERRAIN_BLOCKS_SERIAL`,
    /// whose shape it otherwise takes: clippy's `await_holding_lock` denies a
    /// standard guard across an await point. The reason this comment gives is
    /// `region_stop.rs`'s `BOUND_LOCK`'s, and the scene crate's own bound test
    /// holds `parcels::limits_lock()` for the same reason — that guard is
    /// `pub(crate)` to its crate, so this is the one this crate can take.
    static STOP_BOUND_SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// A pool over an empty SQLite file, and the guard that owns it.
    ///
    /// The guard comes back so it outlives the pool: `TempDir` removes its
    /// folder on drop, and a test that let it go first would remove a file the
    /// pool still holds open. `Pool::connect` runs with `create_if_missing`
    /// false, so the file is the caller's to make.
    async fn scratch() -> (Arc<Pool>, TempDir) {
        let dir = TempDir::new("ferroan-estate-writer");
        let path = dir.path().join("estate.db");
        std::fs::write(&path, []).expect("the scratch file is created");
        let connection = format!("Data Source={};Version=3", path.display());
        let pool = Pool::connect(ferroan_db::Backend::Sqlite, &connection)
            .await
            .expect("the empty SQLite file connects");
        (Arc::new(pool), dir)
    }

    /// A writer over a queue whose sender the caller holds, which is what the
    /// frame's own does until its thread ends, and with no connector: the rows
    /// below are about the queue and the drain, and a raiser row builds its own.
    fn writer(pool: Arc<Pool>) -> (EstateWriter, tokio::sync::mpsc::Sender<EstateWriteJob>) {
        let (sender, inbox) = tokio::sync::mpsc::channel(ESTATE_WRITE_JOBS);
        (EstateWriter::spawn(pool, inbox, None), sender)
    }

    /// The drain over a queue whose sender is gone — the frame thread's scene
    /// already dropped — answers `true` at once. This is the disconnected half
    /// of the exit; the production stop's own shape, the sender still standing,
    /// is the test below.
    #[tokio::test]
    async fn a_drain_of_an_empty_queue_answers_true() {
        let (pool, _dir) = scratch().await;
        let (mut writer, sender) = writer(pool);
        drop(sender);
        assert!(writer.drain(ESTATE_DRAIN_BOUND).await);
    }

    /// The production shape of a clean drain: the queue is empty and the sender
    /// still stands, because the process holds its `Arc<TerrainFrame>` clones
    /// past `stage_shutdown` and the frame's sender lives on the live `Scene`.
    /// The wait ends on the queue's emptiness and not on the sender, so the
    /// drain answers `true` inside the bound. A writer that still waited for the
    /// sender would park here on the empty queue and answer `false` — this test
    /// is that fix's witness.
    ///
    /// One second and not a blink: the expectation is `true`, so the bound is
    /// headroom against a loaded host delaying the task's first poll, while the
    /// mutation it witnesses parks for the full second and answers `false`
    /// either way.
    #[tokio::test]
    async fn a_drain_answers_true_while_the_sender_still_stands() {
        let _serial = STOP_BOUND_SERIAL.lock().await;
        let (pool, _dir) = scratch().await;
        let (mut writer, sender) = writer(pool);
        assert!(writer.drain(Duration::from_secs(1)).await);
        drop(sender);
    }

    /// The bound, and the store that will not answer inside it.
    ///
    /// The production crossing is a store still running when the bound fires,
    /// and the pool exhaustion below is its witness: all
    /// [`ferroan_db::MAX_POOL_CONNECTIONS`] connections are held, so the one
    /// queued row's first statement waits for a connection the test never gives
    /// back — an acquire that times out only after ten seconds, far beyond the
    /// bound under test — and the task cannot exit. The crossing aborts the
    /// task, reports `estate.stop-bound` with the bound in milliseconds on both
    /// sides and answers `false`.
    #[tokio::test]
    async fn a_crossing_of_the_bound_aborts_the_writer_and_reports_the_bound() {
        let _serial = STOP_BOUND_SERIAL.lock().await;
        let (pool, _dir) = scratch().await;
        let held = {
            let sqlite = pool.sqlite().expect("the scratch pool is SQLite");
            let mut held = Vec::new();
            for _ in 0..ferroan_db::MAX_POOL_CONNECTIONS {
                held.push(
                    sqlite
                        .acquire()
                        .await
                        .expect("the pool hands out a connection"),
                );
            }
            held
        };
        let (mut writer, sender) = writer(Arc::clone(&pool));
        sender
            .try_send(EstateWriteJob {
                row: default_stored(120),
                notify: false,
            })
            .expect("the queue has room");
        let before = stop_bound_drops();
        // Fifty milliseconds and not the production five seconds: the crossing
        // is the behaviour under test and the figure is not.
        assert!(!writer.drain(Duration::from_millis(50)).await);
        assert_eq!(stop_bound_drops(), before + 1, "the crossing reports once");
        // The held connections go before the pool and the pool before the
        // scratch guard, so nothing waits on a pool that is going away.
        drop(held);
        drop(sender);
        drop(pool);
    }

    /// A second drain finds the writer closed and answers `true` without waiting,
    /// the shape of the pin's own `m_shuttingDown` guard, where a stop that
    /// already ran answers `AlreadyClosing` and runs nothing.
    #[tokio::test]
    async fn a_second_drain_answers_true_without_waiting() {
        let (pool, _dir) = scratch().await;
        let (mut writer, sender) = writer(pool);
        drop(sender);
        assert!(writer.drain(ESTATE_DRAIN_BOUND).await);
        assert!(writer.drain(ESTATE_DRAIN_BOUND).await);
    }

    /// `abort` is the start-failure cascade's abandon and not the drain: it
    /// waits for nothing and reports no bound, because a start that failed to
    /// register served no viewer and so no estate change was ever announced to
    /// one. A drain after it finds the writer closed and answers `true`.
    #[tokio::test]
    async fn an_abort_waits_for_nothing_and_reports_nothing() {
        let _serial = STOP_BOUND_SERIAL.lock().await;
        let (pool, _dir) = scratch().await;
        let (mut writer, sender) = writer(pool);
        let before = stop_bound_drops();
        writer.abort().await;
        assert_eq!(stop_bound_drops(), before, "an abandon reports no bound");
        assert!(writer.drain(Duration::from_millis(0)).await);
        drop(sender);
    }

    /// The rows the queue already holds are served before the wait ends, which is
    /// what makes the drain a drain and not a cancel.
    ///
    /// The witness is the answer and not a read of the store, and the sender
    /// stands as it does in the production stop: the task can only leave on the
    /// queue's emptiness after `try_recv` has returned every row ahead of it, so
    /// a `true` from a drain over a full queue says all [`ESTATE_WRITE_JOBS`]
    /// were served; an estate job carries no answer channel and the absent
    /// estate tables mean the store refuses each one, so nothing else here could
    /// witness it.
    #[tokio::test]
    async fn the_rows_already_admitted_are_served_before_the_wait_ends() {
        let (pool, _dir) = scratch().await;
        let (mut writer, sender) = writer(pool);
        for index in 0..ESTATE_WRITE_JOBS {
            sender
                .try_send(EstateWriteJob {
                    row: default_stored(120 + index as u32),
                    notify: false,
                })
                .expect("the queue has room");
        }
        assert!(writer.drain(ESTATE_DRAIN_BOUND).await);
        drop(sender);
    }

    /// The store the raiser rows write to: the migrated fixture's copy, and a
    /// row in it the writer can update.
    ///
    /// The rows above use [`scratch`], whose file has no estate tables and so
    /// refuses every write — which is all their claims need, and none of them
    /// can witness a raiser, because the pin runs `TriggerEstateInfoChange`
    /// (1341) only after its store loop (1338–1339) has returned. SQLite's
    /// `write_estate` updates and never inserts, so the row has to exist first;
    /// `create_new_estate` is the store's own creation path and carries all
    /// twenty NOT NULL columns, the way `estate_fanout.rs`'s walk row takes it.
    async fn migrated() -> (Arc<Pool>, TempDir, u32) {
        let dir = TempDir::new("ferroan-estate-writer-notify");
        let path = dir.path().join("EstateStore.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/db/sqlite/EstateStore.db"),
            &path,
        )
        .expect("the fixture store");
        let pool = Pool::open(
            ferroan_db::Backend::Sqlite,
            &format!("Data Source={};Version=3;", path.display()),
            &["EstateStore"],
        )
        .await
        .expect("the estate store");
        let estate_id = create_new_estate(&pool)
            .await
            .expect("a created estate")
            .estate_id;
        (Arc::new(pool), dir, estate_id)
    }

    /// A frame whose live estate carries `estate_id`, which is the id a post
    /// names: the pin's raiser reads `Scene.RegionInfo.EstateSettings.EstateID`
    /// (`EstateModule.cs` 213) and not the row it just stored.
    async fn frame_naming(estate_id: u32) -> Arc<TerrainFrame> {
        let frame = Arc::new(
            TerrainFrame::start_without_map()
                .expect("a region with no heightmap still starts a frame"),
        );
        let mut model = frame
            .region_info_state()
            .expect("the live model reads")
            .wait()
            .await
            .expect("the live model reads")
            .0;
        model.estate.estate_id = estate_id;
        frame
            .set_region_info_model(model)
            .expect("the model is installed")
            .wait()
            .await
            .expect("the model is installed");
        frame
    }

    /// The raiser rides the stored row (Q720): the pin's flush stores the changed
    /// settings and then calls `TriggerEstateInfoChange`
    /// (`EstateManagementModule.cs` 1338–1341), and the estate's other regions
    /// reload their row from the post that raise makes. Without it a second
    /// region serving this estate keeps the experience lists it loaded at
    /// startup and writes them back over everyone else's on its next estate
    /// edit.
    ///
    /// The witness is the post and the row it announces, read together: a peer
    /// that receives `update_estate` reloads the estate by id, and the reload
    /// here carries the entry the delta committed. The drain is what makes the
    /// order deterministic — the task leaves only on the queue's emptiness after
    /// every admitted row has been served, so a `true` says the store ran and
    /// the raiser ran with it.
    #[tokio::test]
    async fn a_notified_write_stores_the_row_and_posts_the_estates_reload() {
        let (pool, _dir, estate_id) = migrated().await;
        let frame = frame_naming(estate_id).await;
        let (connector, mut posts) = connector_with(Arc::clone(&frame), REGION);
        let (sender, inbox) = tokio::sync::mpsc::channel(ESTATE_WRITE_JOBS);
        let mut writer = EstateWriter::spawn(Arc::clone(&pool), inbox, Some(connector));
        let added = Uuid::from_u128(0xdead_beef);
        let mut row = default_stored(estate_id);
        row.key_experiences = vec![added];
        sender
            .try_send(EstateWriteJob { row, notify: true })
            .expect("the queue has room");
        assert!(writer.drain(ESTATE_DRAIN_BOUND).await);
        assert_eq!(
            posts
                .try_recv()
                .expect("the stored row raised the estate change"),
            SendJob::UpdateEstate { estate_id },
            "the post names the estate the live model carries"
        );
        assert!(posts.try_recv().is_err(), "one write, one post");
        let reloaded = load_estate_by_id(&pool, estate_id)
            .await
            .expect("the load")
            .expect("the estate has a row");
        assert!(
            reloaded.key_experiences.contains(&added),
            "the peer's reload reads the committed entry"
        );
        drop(sender);
    }

    /// The three admits that are not this raiser post nothing, and still store
    /// their row: a task that raised for every job would post `update_estate`
    /// twice for a flag write, once from here and once from the raiser already
    /// wired at `estate_change_info.rs` 265 and 388.
    #[tokio::test]
    async fn a_silent_write_stores_its_row_and_posts_nothing() {
        let (pool, _dir, estate_id) = migrated().await;
        let frame = frame_naming(estate_id).await;
        let (connector, mut posts) = connector_with(Arc::clone(&frame), REGION);
        let (sender, inbox) = tokio::sync::mpsc::channel(ESTATE_WRITE_JOBS);
        let mut writer = EstateWriter::spawn(Arc::clone(&pool), inbox, Some(connector));
        let added = Uuid::from_u128(0xfeed_dead);
        let mut row = default_stored(estate_id);
        row.key_experiences = vec![added];
        sender
            .try_send(EstateWriteJob { row, notify: false })
            .expect("the queue has room");
        assert!(writer.drain(ESTATE_DRAIN_BOUND).await);
        assert!(
            posts.try_recv().is_err(),
            "a job with no raiser posts nothing, even with a connector to post to"
        );
        let reloaded = load_estate_by_id(&pool, estate_id)
            .await
            .expect("the load")
            .expect("the estate has a row");
        assert!(
            reloaded.key_experiences.contains(&added),
            "the row was stored either way"
        );
        drop(sender);
    }

    /// A store that failed raises nothing, which is the pin's own order seen
    /// from the other side: `StoreEstateSettings` throwing out of the loop at
    /// 1338–1339 leaves 1341 unsaid, and the live model keeps the change the row
    /// does not. [`scratch`]'s file has no estate tables, so every write here is
    /// refused — the shape a refused write takes in production, a bound the row
    /// itself trips or a connection that will not answer.
    #[tokio::test]
    async fn a_write_the_store_refused_raises_nothing() {
        let (pool, _dir) = scratch().await;
        let frame = frame_naming(120).await;
        let (connector, mut posts) = connector_with(Arc::clone(&frame), REGION);
        let (sender, inbox) = tokio::sync::mpsc::channel(ESTATE_WRITE_JOBS);
        let mut writer = EstateWriter::spawn(pool, inbox, Some(connector));
        sender
            .try_send(EstateWriteJob {
                row: default_stored(120),
                notify: true,
            })
            .expect("the queue has room");
        assert!(writer.drain(ESTATE_DRAIN_BOUND).await);
        assert!(
            posts.try_recv().is_err(),
            "the raiser waits on the store, and the store refused"
        );
        drop(sender);
    }
}
