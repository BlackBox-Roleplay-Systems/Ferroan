// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Stopping one region at runtime: the path the remote-admin listener calls
//! (Q805).
//!
//! The process stops a region today in two stages of `serve` — `stage_circuits`
//! (`crates/ferroan-region/src/startup.rs` 1789–1861) flips the circuit watch and
//! drains the dispatch, and `stage_shutdown` (1863–2019) aborts the workers,
//! deregisters, joins the three servers, closes the chat route and runs the
//! shutdown save. That order is a *process* order: it takes the pieces `serve`
//! owns as arguments and ends the process. This module is the region-scoped
//! subset of the same order, as one handle a caller outside `serve` can hold and
//! call, and it calls the same functions at the same points — no step is written
//! twice.
//!
//! # The order
//!
//! The pin's `Scene.Close()` (`Scene.cs` 1559–1636 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) runs, in source order: the
//! re-entrancy guard (1561–1565), the etcd key purge (1567–1573), the
//! "Closing down the single simulator" log (1575), `StatsReporter.Close()`
//! (1577), the restart timer (1578–1579, inert at this pin — `m_restartTimer`
//! has no `Elapsed` handler and is never started), `GridService.DeregisterRegion`
//! (1581–1582), the kick loop (1585–1599), `m_shuttingDown = true` (1602),
//! `Thread.Sleep(500)` (1607), the `CloseAgent` loop (1610),
//! `TriggerSceneShuttingDown` (1613, which has no subscriber at this pin),
//! `Backup(true)` (1616), `m_sceneGraph.Close()` (1620), `base.Close()` (1622,
//! which is where the modules and the script engines die) and the physics
//! dispose (1627–1635).
//!
//! Ferroan's existing order puts the same groups in the same relative order —
//! the circuits' kick and drain, the workers, the deregistration and the three
//! servers, the chat route, then the save and the frame's drop — so the runtime
//! stop runs them in that order:
//!
//! 1. **agents** — `SimulationState::stop_accepting`, the admission the process
//!    shutdown closes at `startup.rs` 1834; then the circuit watch flip (1835),
//!    which is what makes every connected viewer's dispatch task send
//!    `CircuitStop::Shutdown` (`circuit_dispatch.rs` 646 and 651): a reliable
//!    `KickUser` carrying the pin's own text `The simulator is going down.`
//!    (`crates/ferroan-client/src/circuit.rs` 2704–2717) and then
//!    `DisableSimulator` (2696–2703), the two packets `Scene.Close`'s kick loop
//!    and `SendShutdownConnectionNotice` send (`Scene.cs` 1596 and 1598,
//!    `LLClientView.cs` 698–714 and 6113–6116). Then the admissions the drive
//!    spawned are aborted and every staged close taken
//!    (`startup.rs` 1896–1897), the Robust-side `CloseAgent` leg.
//! 2. **listeners** — the region's chat route, `StartChat::close`
//!    (`startup.rs` 2012–2016, `region_scripts.rs` 361–374). The three servers
//!    are not the region's; see "What this path leaves out".
//! 3. **saves** — [`finish_object_backup`], the same call `startup.rs` 2017
//!    makes, which is `Backup(true)` (`Scene.cs` 1616) and the pin's synchronous
//!    persist of every dirty object.
//! 4. **the frame** — the scene release and the frame's told-to-stop inside that
//!    same call, then [`TerrainFrame::stop`], the request the frame's own `Drop`
//!    sends (`crates/ferroan-scene/src/frame.rs` 8023–8032). **The handle keeps
//!    the frame.** [`finish_object_backup`] releases the simulation's clone and
//!    drops its own, but [`RegionStop`] holds one [`Arc`] for as long as the
//!    caller does, so `TerrainFrame::drop` — which sends this request and then
//!    *joins* the thread — runs when the last handle goes, not inside the stop.
//!    That is deliberate: joining is an unbounded wait, and this path's whole
//!    claim is that every wait in it is bounded. The pin does not free its scene
//!    in `Close()` either, and it does not join its heartbeat thread:
//!    `Scene.Close()` never names `m_heartbeatThread` (`Scene.cs` 455, written
//!    only at 1685–1687) and the loop ends when `Update`'s condition sees
//!    `m_shuttingDown` (`Scene.cs` 1752), so `Close()` returns while the thread
//!    may still be inside one more frame. Who owns the handle's lifetime — and
//!    with it the frame's — is Q690's, which stores the handle on
//!    [`crate::remote_admin::AdminRegion`].
//!
//! The guard is the pin's: `Scene.Close()` returns at once when `m_shuttingDown`
//! is already set, logging `[SCENE]: Ignoring close request because already
//! closing {Name}` (`Scene.cs` 1561–1565), and its caller cannot tell the two
//! apart because the method is `void`. [`StopAnswer`] keeps them apart for the
//! reply Q690 writes, and the warning line is the pin's.
//!
//! # The bounds
//!
//! The pin bounds nothing in this path: no timeout on `Scene.Close()`, no
//! cancellation, no deadline on the XML-RPC handler, and the whole close runs
//! synchronously on the RPC worker thread holding the static `m_requestLock`
//! (`RemoteAdminPlugin.cs` 54, taken at 974 and 1027), so a slow close blocks
//! every other region admin operation process-wide. Its only waits are the fixed
//! `Thread.Sleep(500)` at `Scene.cs` 1607 and the 500 ms inside every root's
//! `Kick` (`LLClientView.cs` 711–712, "You must sleep here or users get no
//! message!"), so the total close time grows with the number of root agents.
//!
//! Ferroan's waits are the ones the existing order already makes, and each takes
//! [`STOP_BOUND`]: the admission aborts (`admissions`), the staged closes
//! (`staged-closes`), the chat route's join (`chat-route`), the frame's backup
//! answer (`save-collect`), each of the two queue sends (`save-queue`), each of
//! the two answers (`save-finish`) and the writer's own exit (`save-join`). A
//! wait that runs past its bound is dropped, reports [`REGION_STOP_BOUND`]
//! through ferroan-diag with the step in the route, and the stop carries on to
//! the next step rather than abandoning the rest — a half-run save is worse than
//! a slow one. The bound is the five seconds the existing order already gives
//! each of the three servers (`startup.rs` 1976, 1988 and 1997).
//!
//! The one wait left outside the bound is the frame's own thread join, and it is
//! outside for a reason: `TerrainFrame` exposes no handle to join, [`Drop`] joins
//! inside itself, and this path does not drop the last [`Arc`] (above). A caller
//! that wants the join pays for it when the handle goes.
//!
//! # What this path leaves out
//!
//! Three groups of the process order are not the region's, and one is not
//! reachable from here. Each is recorded rather than dropped silently, and each
//! is a question for the row that wires the listener (Q690) or for the
//! shutdown-and-restart row (Q692):
//!
//! - **The deregistration and the presence removal** (`startup.rs` 1968–1970).
//!   The pin deregisters inside `Scene.Close()` (`Scene.cs` 1581–1582), before
//!   the kick, and warns on a failure (1582). Ferroan's two steps are
//!   process-shutdown steps: the presence call is a free function of the region
//!   binary (`crates/ferroan-region/src/main.rs` 1116) and the grid client is
//!   built from the region config, so neither has a library-side counterpart to
//!   reuse. A runtime close here leaves the region registered.
//! - **The three servers** (metrics, remote-admin and HTTP, `startup.rs`
//!   1971–2002). They outlive one region: the remote-admin listener is what
//!   answers the call that stops it, so stopping it from inside would drop the
//!   reply. The pin's `CloseRegion` does not touch its HTTP server either
//!   (`OpenSimBase.cs` 757–769).
//! - **The region's drive tasks** (the copy, buy, appearance, terrain, notecard,
//!   crossing, rez, script-rez, region-write, remote-load and notecard-fetch
//!   workers, `startup.rs` 1891–1966). `serve` spawns them and holds them as
//!   locals (67–85); no handle carries them today, so this path leaves them
//!   running and the process shutdown aborts them.
//! - **The heartbeat restart** `GetHealth` can trigger through `CheckHeartbeat`
//!   (`Scene.cs` 6062 and 6134–6141) is not ported; see
//!   [`ferroan_scene::frame_health`]'s module doc. Q692 owns a restart.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::{Mutex, oneshot, watch};
use uuid::Uuid;

use ferroan_scene::TerrainFrame;

use crate::region_scripts::StartChat;
use crate::simulation::SimulationState;

/// The bound one wait in a runtime region stop takes, and the number a wait that
/// runs past it reports as crossed.
///
/// The pin has no bound here at all — see the module doc — so this is a Ferroan
/// number, taken from the one already in the order it reuses: the five seconds
/// `stage_shutdown` gives each of the three servers before it aborts them
/// (`startup.rs` 1976, 1988 and 1997). The pin's own waits are shorter and
/// fixed: 500 ms at `Scene.cs` 1607 and 500 ms per root agent inside `Kick`
/// (`LLClientView.cs` 711–712).
pub const STOP_BOUND: Duration = Duration::from_secs(5);

/// The region's shutdown save: the backup writer's queue and its task.
///
/// `main.rs` builds one per region that writes its object store
/// (`start_object_backup`, `crates/ferroan-region/src/main.rs` 612–648) and this
/// module drains it, so the process shutdown and a runtime stop write through one
/// writer in one order. Q805 moved it here from `main.rs` for that reason and
/// the bodies are unchanged apart from the bound parameter.
pub struct LiveBackup {
    tx: tokio::sync::mpsc::Sender<ferroan_scene::QueuedBackup>,
    task: tokio::task::JoinHandle<()>,
}

impl LiveBackup {
    /// The writer's queue and the task that drains it, as `start_object_backup`
    /// builds them.
    #[must_use]
    pub fn new(
        tx: tokio::sync::mpsc::Sender<ferroan_scene::QueuedBackup>,
        task: tokio::task::JoinHandle<()>,
    ) -> Self {
        Self { tx, task }
    }

    /// A clone of the writer's queue. The region's take worker posts the copies
    /// it finished through the same writer (`startup.rs` 804).
    #[must_use]
    pub fn sender(&self) -> tokio::sync::mpsc::Sender<ferroan_scene::QueuedBackup> {
        self.tx.clone()
    }
}

/// `Backup(true)` after the circuits have drained, then tell the writer to exit.
/// The finish message is acknowledged before this drops the frame. The circuit's
/// login callback can still hold that frame, so the writer must not wait for
/// every sender to disappear.
///
/// `bound` is `None` for the process shutdown, which has always waited on every
/// one of these without one, and [`STOP_BOUND`] for a runtime stop, whose caller
/// is a request handler. Neither side has the pin's bound: `Scene.cs` 1616's
/// `Backup(true)` runs to completion on the closing thread. A wait that runs past
/// the bound is dropped, reported, and remembered as a failure exactly as an
/// uncollected batch is. The routes it reports are `save-collect` (the frame's
/// answer), `save-queue` (either send, which waits on a writer that has stopped
/// taking), `save-finish` (either answer) and `save-join` (the writer's exit).
pub async fn finish_object_backup(
    frame: Option<Arc<TerrainFrame>>,
    backup: &mut Option<LiveBackup>,
    simulation: &mut SimulationState,
    bound: Option<Duration>,
) -> Result<(), String> {
    let mut failure: Option<String> = None;
    if let Some(frame) = frame.as_ref() {
        match frame.force_backup() {
            Ok(pending) => match within(bound, pending.wait(), "save-collect").await {
                Some(Ok(batch)) => {
                    if let Some(live) = backup.as_ref()
                        && let Err(error) = send_backup(live, batch, false, bound).await
                    {
                        tracing::error!("ferroan-region: shutdown backup failed: {error}");
                        remember(&mut failure, error);
                    }
                }
                Some(Err(error)) => {
                    let error = error.to_string();
                    tracing::warn!("ferroan-region: shutdown backup was not collected: {error}");
                    remember(&mut failure, error);
                }
                None => {
                    tracing::warn!(
                        "ferroan-region: shutdown backup was not collected: the frame ran past its bound"
                    );
                    remember(
                        &mut failure,
                        "the shutdown backup was not collected in time".to_owned(),
                    );
                }
            },
            Err(error) => {
                let error = error.to_string();
                tracing::warn!("ferroan-region: shutdown backup was not collected: {error}");
                remember(&mut failure, error);
            }
        }
    }
    if let Some(live) = backup.as_ref()
        && let Err(error) =
            send_backup(live, ferroan_scene::BackupBatch::default(), true, bound).await
    {
        tracing::error!("ferroan-region: shutdown backup did not finish: {error}");
        remember(&mut failure, error);
    }
    simulation.release_scene();
    drop(frame);
    if let Some(LiveBackup { tx, task }) = backup.take() {
        drop(tx);
        // The writer's exit is a wait like the other two: a task that never
        // returns would hold this caller past every bound the stop claims.
        if within(bound, task, "save-join").await.is_none() {
            tracing::warn!("ferroan-region: the backup writer did not exit inside its bound");
        }
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn remember(failure: &mut Option<String>, error: String) {
    *failure = Some(match failure.take() {
        Some(first) => format!("{first}; {error}"),
        None => error,
    });
}

async fn send_backup(
    live: &LiveBackup,
    batch: ferroan_scene::BackupBatch,
    finish: bool,
    bound: Option<Duration>,
) -> Result<(), String> {
    let (done_tx, done_rx) = oneshot::channel();
    let queued = ferroan_scene::QueuedBackup {
        batch,
        done: Some(done_tx),
        finish,
    };
    // The writer's queue is bounded, so this send waits on a writer that has
    // stopped taking — the same stall the answer below waits on, and a stop that
    // bounded only the answer would hang here first (Q805's self-review).
    match within(bound, live.tx.send(queued), "save-queue").await {
        Some(Ok(())) => {}
        // INFALLIBLE: the sender errs only when the channel is closed, which is
        // the answer the original code gave the same case.
        Some(Err(_closed)) => return Err("shutdown backup was not queued".to_owned()),
        None => return Err("the shutdown backup was not queued in time".to_owned()),
    }
    match within(bound, done_rx, "save-finish").await {
        Some(Ok(answered)) => answered.map_err(|_| "shutdown backup did not answer".to_owned()),
        // INFALLIBLE: the sender is dropped only when the writer task is gone,
        // which is the answer the original code gave the same case.
        Some(Err(_recv)) => Err("shutdown backup did not answer".to_owned()),
        None => Err("the shutdown backup did not finish in time".to_owned()),
    }
}

/// Await `future` under `bound`, or report the step that ran past it and answer
/// `None`. `bound` of `None` waits without one, which is what the process
/// shutdown has always done.
async fn within<T>(
    bound: Option<Duration>,
    future: impl std::future::Future<Output = T>,
    step: &'static str,
) -> Option<T> {
    let Some(bound) = bound else {
        return Some(future.await);
    };
    match tokio::time::timeout(bound, future).await {
        Ok(value) => Some(value),
        Err(_) => {
            let millis = u64::try_from(bound.as_millis()).unwrap_or(u64::MAX);
            ferroan_diag::drop_bound(
                ferroan_diag::REGION_STOP_BOUND,
                ferroan_diag::Kind::Hard,
                millis,
                millis,
                step,
            );
            None
        }
    }
}

/// One region's runtime stop: the pieces the order runs over, and the guard that
/// answers a second caller.
///
/// The handle is what the remote-admin listener holds. Q805 delivers the path and
/// its tests; the attachment — a slot on [`crate::remote_admin::AdminRegion`]
/// (149–162), built in `stage_listeners` before the workers and the save exist —
/// belongs to Q690, which ports the three method bodies that call it
/// (`RemoteAdminPlugin.cs` 967, 1020 and 1934).
#[derive(Clone)]
pub struct RegionStop {
    id: Uuid,
    name: String,
    /// The guard, shared by every clone: `Scene.cs` 1561–1565's `m_shuttingDown`.
    stopping: Arc<AtomicBool>,
    parts: Arc<Parts>,
    bound: Duration,
}

/// The pieces, behind one `Arc` so every clone of the handle stops the same
/// region once.
struct Parts {
    frame: Option<Arc<TerrainFrame>>,
    simulation: Mutex<SimulationState>,
    /// The circuit dispatch's stop watch, the sender `stage_circuits` creates
    /// (`startup.rs` 1801) and flips at 1835. `None` for a region whose dispatch
    /// was never spawned, which is what a frame built without one has.
    kick: Option<watch::Sender<bool>>,
    chat: Option<Arc<std::sync::Mutex<StartChat>>>,
    save: Mutex<Option<LiveBackup>>,
}

/// What a stop answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopAnswer {
    /// The order ran. The pin's `Scene.Close()` returns `void`, so this is the
    /// state a caller outside `Scene` cannot otherwise reach.
    Stopped,
    /// `Scene.cs` 1561–1565: the region was already closing, the warning was
    /// logged and nothing ran.
    AlreadyClosing,
}

impl RegionStop {
    /// Build the handle for one region. `bound` is [`STOP_BOUND`] unless a caller
    /// shortens it; an absent piece is one this region does not have, and each
    /// step skips what is absent exactly as `stage_shutdown` skips an absent
    /// worker.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: Uuid,
        name: impl Into<String>,
        frame: Option<Arc<TerrainFrame>>,
        simulation: SimulationState,
        kick: Option<watch::Sender<bool>>,
        chat: Option<Arc<std::sync::Mutex<StartChat>>>,
        save: Option<LiveBackup>,
        bound: Duration,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            stopping: Arc::new(AtomicBool::new(false)),
            parts: Arc::new(Parts {
                frame,
                simulation: Mutex::new(simulation),
                kick,
                chat,
                save: Mutex::new(save),
            }),
            bound,
        }
    }

    /// The region this handle stops: its id and its name, the two the pin's
    /// guard log and its `CloseRegion` reply carry.
    #[must_use]
    pub fn region(&self) -> (Uuid, String) {
        (self.id, self.name.clone())
    }

    /// Whether a stop has already been asked for, the guard's own state
    /// (`Scene.cs` 1561).
    #[must_use]
    pub fn stopping(&self) -> bool {
        self.stopping.load(Ordering::Acquire)
    }

    /// The bound every wait in this handle's stop takes.
    #[must_use]
    pub fn bound(&self) -> Duration {
        self.bound
    }

    /// Stop this region, running the order the module doc names.
    ///
    /// A second call on any clone answers [`StopAnswer::AlreadyClosing`] at once
    /// and runs nothing, which is the pin's guard and the reason a second stop
    /// cannot hang: the flag is taken before the first step that can wait, so a
    /// second caller is answered while the first is still running and neither
    /// waits on the other.
    pub async fn stop(&self) -> StopAnswer {
        // `Scene.cs` 1561–1565. Taken before anything that waits.
        if self
            .stopping
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            tracing::warn!(
                "ferroan-region: Ignoring close request because already closing {}",
                self.name
            );
            return StopAnswer::AlreadyClosing;
        }
        // `Scene.cs` 1575.
        tracing::info!(
            "ferroan-region: Closing down the single simulator: {}",
            self.name
        );
        // One lock for the whole stop: one region, one stopper, and the save at
        // the end needs the state mutably.
        let mut simulation = self.parts.simulation.lock().await;
        let mut save = self.parts.save.lock().await;
        // 1. agents. The admission closes and the watch flips, in the order
        // `stage_circuits` runs them (startup.rs 1834–1835).
        simulation.stop_accepting();
        if let Some(kick) = &self.parts.kick {
            let _ = kick.send(true);
        }
        // The admissions the drive spawned outlive the drive task, so they are
        // aborted and their staged closes taken (startup.rs 1896–1897).
        if within(
            Some(self.bound),
            simulation.abort_every_admission(),
            "admissions",
        )
        .await
        .is_none()
        {
            tracing::warn!(
                "ferroan-region: the region stop ran past its bound aborting the admissions"
            );
        }
        if within(
            Some(self.bound),
            crate::child_drive::close_staged_after_stop(&simulation),
            "staged-closes",
        )
        .await
        .is_none()
        {
            tracing::warn!(
                "ferroan-region: the region stop ran past its bound taking the staged closes"
            );
        }
        // 2. listeners. The chat route, joined after the admissions as
        // `stage_shutdown` joins it (startup.rs 2012–2016). The join runs off the
        // worker so the bound can drop it: `StartChat::close` blocks on the
        // delivery thread, and a bound that fires leaves that thread to finish on
        // its own — it has already been told to stop — rather than holding this
        // caller.
        if let Some(chat) = self.parts.chat.clone() {
            // INFALLIBLE: the lock is taken on the blocking thread, off the
            // worker, and the route's own mutex is the one `stage_listeners`
            // built (`startup.rs` 364); a poisoned guard still holds the route.
            let joined = within(
                Some(self.bound),
                tokio::task::spawn_blocking(move || {
                    let mut guard = chat.lock().unwrap_or_else(|poison| poison.into_inner());
                    guard.close()
                }),
                "chat-route",
            )
            .await;
            match joined {
                Some(Ok(())) => {}
                Some(Err(error)) => tracing::error!(
                    "ferroan-region: the chat delivery thread did not close: {error}"
                ),
                None => tracing::warn!(
                    "ferroan-region: the region stop ran past its bound closing the chat route"
                ),
            }
        }
        // 3. saves, then 4. the frame: one call, as `stage_shutdown` 2017 makes
        // it. `finish_object_backup` releases the scene and drops this handle's
        // frame; the stop then sends the request the frame's own `Drop` sends, so
        // the thread ends without anything joining it.
        let saved = finish_object_backup(
            self.parts.frame.clone(),
            &mut save,
            &mut simulation,
            Some(self.bound),
        )
        .await;
        if let Err(error) = saved {
            tracing::error!("ferroan-region: the region stop's backup failed: {error}");
        }
        if let Some(frame) = &self.parts.frame {
            frame.stop();
        }
        StopAnswer::Stopped
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::sync::{mpsc, watch};
    use uuid::Uuid;

    use ferroan_client::CapsRegistry;
    use ferroan_config::Config;
    use ferroan_scene::{Presence, TerrainFrame};

    use crate::config::RegionConfig;
    use crate::simulation::SimulationState;

    use super::{LiveBackup, RegionStop, STOP_BOUND, StopAnswer};

    /// A region config built the way `main.rs`'s shutdown-save test builds one:
    /// the ini shape [`RegionConfig::from_configs`] reads, with a listener port
    /// nothing binds and a database URI nothing opens.
    fn region_config() -> RegionConfig {
        let server = Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=\"Data Source=127.0.0.1;Version=3\"\n",
        )
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        RegionConfig::from_configs(&server, &regions).unwrap()
    }

    fn simulation() -> SimulationState {
        let config = region_config();
        // Nothing admits an agent in these tests, so the receiving end is not
        // held; `SimulationState::new` only stores the sender.
        let (agents, _accepted) = mpsc::channel(4);
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        SimulationState::new(&config, caps, agents)
    }

    fn frame() -> Arc<TerrainFrame> {
        Arc::new(TerrainFrame::start_without_map().unwrap())
    }

    /// Whether a frame's run loop is still turning, read the way the status
    /// endpoint reads it: the frame counter has to move between two requests.
    async fn ticking(handle: &TerrainFrame) -> bool {
        let Ok(pending) = handle.frames() else {
            return false;
        };
        let Ok(first) = pending.wait().await else {
            return false;
        };
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let Ok(pending) = handle.frames() else {
                return false;
            };
            let Ok(now) = pending.wait().await else {
                return false;
            };
            if now > first {
                return true;
            }
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Whether the frame refuses requests, which is what [`TerrainFrame::stop`]
    /// leaves behind: the run loop returned, so the request queued behind
    /// `Stop` is dropped without an answer and every later one is refused. The
    /// request is sent after `Stop` on the same channel, so it cannot be answered
    /// first whichever way the thread is scheduled.
    async fn door_closed(handle: &TerrainFrame) -> bool {
        match handle.frames() {
            Err(_) => true,
            Ok(pending) => pending.wait().await.is_err(),
        }
    }

    /// The `region.stop-bound` counter is process-global and three tests in this
    /// module cross the bound inside one run, so they take this lock and compare
    /// exact deltas. A total would otherwise be reachable by another test's
    /// crossing, which is not the claim these assertions make.
    static BOUND_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// The `region.stop-bound` drop count, read from the diagnostics' own metrics
    /// text, so the bound is witnessed as reporting and not only as returning.
    fn stop_bound_drops() -> u64 {
        let mut total = 0;
        for line in ferroan_diag::metrics().lines() {
            if !line.starts_with("ferroan_limit_hits_total{limit=\"region.stop-bound\"") {
                continue;
            }
            if let Some((_, count)) = line.rsplit_once(' ')
                && let Ok(value) = count.parse::<u64>()
            {
                total += value;
            }
        }
        total
    }

    /// The row's first acceptance: stopping one region leaves another in the same
    /// process running.
    #[tokio::test]
    async fn stopping_one_region_leaves_another_ticking_in_the_same_process() {
        let stopped = frame();
        let running = frame();
        assert!(ticking(&stopped).await, "the first frame never started");
        assert!(ticking(&running).await, "the second frame never started");

        let (kick, kicked) = watch::channel(false);
        let stop = RegionStop::new(
            Uuid::parse_str("00000000-0000-0000-0000-000000000074").unwrap(),
            "First Region",
            Some(Arc::clone(&stopped)),
            simulation(),
            Some(kick),
            None,
            None,
            STOP_BOUND,
        );
        assert_eq!(stop.region().1, "First Region");
        assert!(!stop.stopping(), "a handle starts unasked");

        assert_eq!(stop.stop().await, StopAnswer::Stopped);
        assert!(stop.stopping(), "the guard stayed down after the stop");
        assert!(
            door_closed(&stopped).await,
            "the stopped region's frame still answers requests"
        );
        // The circuit watch, flipped in the order `stage_circuits` runs it
        // (`startup.rs` 1834–1835): this is the step that makes every connected
        // viewer's dispatch send `CircuitStop::Shutdown`.
        assert!(
            *kicked.borrow(),
            "the stop did not flip the circuit's watch"
        );
        // The other region is in the same process and was never asked.
        assert!(
            ticking(&running).await,
            "stopping one region stopped the other's frame"
        );
        assert!(
            !door_closed(&running).await,
            "stopping one region closed the other's door"
        );
    }

    /// The row's second acceptance: a second stop of the same region is answered
    /// and does not hang. The pin answers it the same way — `Scene.Close()`
    /// returns at once when `m_shuttingDown` is set (`Scene.cs` 1561–1565) — and
    /// its caller cannot tell the two apart, because the method is `void`.
    #[tokio::test]
    async fn a_second_stop_is_answered_and_does_not_hang() {
        let region = frame();
        let stop = RegionStop::new(
            Uuid::nil(),
            "Second Region",
            Some(Arc::clone(&region)),
            simulation(),
            None,
            None,
            None,
            STOP_BOUND,
        );
        let first = tokio::spawn({
            let stop = stop.clone();
            async move { stop.stop().await }
        });
        // Wait for the guard so the second call cannot win the race and run the
        // order itself. The point is that it is answered *while* the first runs,
        // and that neither waits on the other.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while !stop.stopping() {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the first stop never took the guard"
            );
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let second = tokio::time::timeout(Duration::from_secs(5), stop.stop())
            .await
            .expect("the second stop hung");
        assert_eq!(second, StopAnswer::AlreadyClosing);
        assert_eq!(
            first.await.unwrap(),
            StopAnswer::Stopped,
            "the second stop disturbed the first"
        );
        assert!(door_closed(&region).await);
    }

    /// The row's third acceptance: a stop ends within its bound when something
    /// downstream never answers.
    ///
    /// This drives it through the save, because the save is the one step whose
    /// wait a test outside `ferroan-scene` can stall: [`TerrainFrame`] has no
    /// seam that holds its frame thread, and adding one would be a public API no
    /// production path wants. The frame's own wait — `save-collect`, the
    /// `force_backup` answer in [`super::finish_object_backup`] — goes through
    /// the same [`super::within`] with the same bound, and a stalled frame thread
    /// is what makes it the wait that fires in production. See
    /// [Q805](../../../docs/found/Q805.md) for the limitation.
    #[tokio::test]
    async fn a_stop_whose_save_never_answers_ends_within_its_bound() {
        let region = frame();
        assert!(ticking(&region).await, "the frame never started");

        // A backup writer that took the work and stalled: it holds every job,
        // `done` sender included, so the caller's answer never arrives.
        let (tx, mut rx) = mpsc::channel::<ferroan_scene::QueuedBackup>(4);
        let writer = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Some(job) = rx.recv().await {
                held.push(job);
            }
            held.clear();
        });
        let backup = LiveBackup::new(tx, writer);

        let bound = Duration::from_millis(100);
        let stop = RegionStop::new(
            Uuid::nil(),
            "Stalled Region",
            Some(Arc::clone(&region)),
            simulation(),
            None,
            None,
            Some(backup),
            bound,
        );
        let _serial = BOUND_LOCK.lock().await;
        let before = stop_bound_drops();
        let started = tokio::time::Instant::now();
        let answer = tokio::time::timeout(Duration::from_secs(10), stop.stop())
            .await
            .expect("the stop ran past ten seconds on a save that never answers");
        let elapsed = started.elapsed();
        assert_eq!(answer, StopAnswer::Stopped);
        assert!(
            elapsed >= bound,
            "the stop did not wait out its {bound:?} bound: {elapsed:?}"
        );
        // Exactly two: the writer took both batches and answered neither, so the
        // two `save-finish` waits crossed and nothing else did. The writer's exit
        // did not, because dropping the sender closed the queue and the writer's
        // loop ended — the case the next test pins.
        assert_eq!(
            stop_bound_drops() - before,
            2,
            "both save answers crossed the bound and each must report it"
        );
        // The order still ran to the frame: a dropped wait does not abandon the
        // steps after it.
        assert!(door_closed(&region).await);
    }

    /// The other three routes, on a writer that never takes anything: with a
    /// queue of one and no reader, the first send fits and its answer crosses,
    /// the second send waits on the full queue, and the writer never exits. Each
    /// of the three must report, and the stop must still answer `Stopped` — a
    /// bound that fires is a report, not an abandonment.
    #[tokio::test]
    async fn a_stop_whose_writer_never_drains_reports_every_wait_it_crosses() {
        let region = frame();
        let (tx, _rx) = mpsc::channel::<ferroan_scene::QueuedBackup>(1);
        // Parks forever: it neither takes a job nor ends when the sender closes.
        let writer = tokio::spawn(std::future::pending::<()>());
        let backup = LiveBackup::new(tx, writer);

        let bound = Duration::from_millis(100);
        let stop = RegionStop::new(
            Uuid::nil(),
            "Never Drains",
            Some(Arc::clone(&region)),
            simulation(),
            None,
            None,
            Some(backup),
            bound,
        );
        let _serial = BOUND_LOCK.lock().await;
        let before = stop_bound_drops();
        let started = tokio::time::Instant::now();
        let answer = tokio::time::timeout(Duration::from_secs(10), stop.stop())
            .await
            .expect("the stop ran past ten seconds on a writer that never drains");
        let elapsed = started.elapsed();
        assert_eq!(answer, StopAnswer::Stopped);
        assert!(
            elapsed >= 3 * bound,
            "the stop waited out fewer than its three bounds: {elapsed:?}"
        );
        assert_eq!(
            stop_bound_drops() - before,
            3,
            "save-finish, save-queue and save-join each crossed and must report"
        );
        assert!(door_closed(&region).await);
    }

    /// Frame health the query method can read from live state. The run loop
    /// stamps the frame tick and clears `m_firstHeartbeat` (`Scene.cs` 1964,
    /// 1971–1972) and an arrival stamps `m_LastLogin` (3476); all three are read
    /// outside the frame thread through the one `Arc`.
    #[tokio::test]
    async fn the_frame_publishes_its_health_from_live_state() {
        let region = frame();
        let health = region.health();
        // Only the login stamp is safe to read before the loop below. The run
        // loop starts ticking as soon as `start_without_map` returns, so the
        // first two stamps may already have moved by the time this reads them,
        // and an assert on their start state would fail on a loaded host. Their
        // start state is `FrameHealth::new`'s, which the unit tests beside the
        // module pin without a thread racing them.
        assert_eq!(health.stamps().last_login, 0, "a fresh region has no login");

        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let now = health.stamps();
            if !now.first_heartbeat && now.last_frame_tick > 0 {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the run loop never stamped the frame tick"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        assert_eq!(
            health.stamps().last_login,
            0,
            "the run loop stamped a login, which only an arrival does"
        );
        region
            .arrive(
                Uuid::from_u128(4242),
                Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                [0.0, 0.0, 0.0],
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        assert!(
            health.stamps().last_login > 0,
            "the arrival never stamped the login"
        );
        // `message` is the pin's one constant: `Scene.cs` 6060 is its only
        // assignment, and `XmlRpcRegionQueryMethod` answers it at 1958.
        assert_eq!(health.read().message, "");
    }

    /// A wait that never resolves ends at its bound and reports the step that
    /// crossed it, and an absent bound waits without one. This is the helper
    /// every bounded wait in the stop goes through.
    #[tokio::test]
    async fn a_wait_ends_at_its_bound_and_an_absent_bound_does_not() {
        let _serial = BOUND_LOCK.lock().await;
        let before = stop_bound_drops();
        let started = tokio::time::Instant::now();
        let never = std::future::pending::<()>();
        let answered = super::within(Some(Duration::from_millis(50)), never, "test-step").await;
        let elapsed = started.elapsed();
        assert!(answered.is_none(), "a wait past its bound must answer None");
        assert!(
            elapsed >= Duration::from_millis(50),
            "the bound did not wait: {elapsed:?}"
        );
        assert_eq!(
            stop_bound_drops() - before,
            1,
            "the crossed wait must report through the limit id"
        );

        let answered = super::within(None, std::future::ready(7), "test-step").await;
        assert_eq!(answered, Some(7), "an absent bound must wait and answer");
    }
}
