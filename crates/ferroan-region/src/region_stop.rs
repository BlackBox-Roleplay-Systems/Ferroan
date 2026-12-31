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
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//   Source/OpenSim.Server.RegionServer/OpenSimBase.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Stopping one region at runtime: the path Q690 wires the remote-admin
//! listener to (Q805). `serve` builds the region's handle and installs it.
//!
//! The process stops a region today in two stages of `serve` — `stage_circuits`
//! (`crates/ferroan-region/src/startup.rs` 1823–1890) flips the circuit watch and
//! drains the dispatch, and `stage_shutdown` (1897–2053) aborts the workers,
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
//!    shutdown closes at `startup.rs` 1868; then the viewers are told, and there
//!    are two ways to tell them. A handle holding the circuits-watch sender
//!    flips it (1869), which is what makes every connected viewer's dispatch task
//!    send `CircuitStop::Shutdown` (`circuit_dispatch.rs` 657): a
//!    reliable `KickUser` carrying the pin's own text `The simulator is going
//!    down.` (`crates/ferroan-client/src/circuit.rs` 2863–2874) and then
//!    `DisableSimulator` (2855–2862), the two packets `Scene.Close`'s kick loop
//!    and `SendShutdownConnectionNotice` send (`Scene.cs` 1596 and 1598,
//!    `LLClientView.cs` 698–714 and 6113–6116). That flip ends the dispatch and
//!    with it the process, so a runtime stop installs no watch and takes the
//!    pin's own loop instead: `SimulationState::kick_every_circuit`,
//!    `Scene.cs` 1584–1599's `ForEachScenePresence`, which puts the same two
//!    packets down each session's own `cancel` channel and leaves the dispatch
//!    taking logins, a root agent as `Shutdown` and a child as `DisableSimulator`
//!    alone on the pin's `IsChildAgent` split. Then the admissions the drive
//!    spawned are aborted and every staged close taken
//!    (`startup.rs` 1930–1931), the Robust-side `CloseAgent` leg.
//! 2. **listeners** — the region's chat route, `StartChat::close`
//!    (`startup.rs` 2046–2050, `region_scripts.rs` 361–374). The three servers
//!    are not the region's; see "What this path leaves out".
//! 3. **saves** — [`finish_object_backup`], the same call `startup.rs` 2051
//!    makes, which is `Backup(true)` (`Scene.cs` 1616) and the pin's synchronous
//!    persist of every dirty object. The batch it collects is written through the
//!    seat in `Parts::save`: the process shutdown owns the writer, so it sends the
//!    batch and the finish message and then joins it, while a runtime stop queues
//!    on the writer the process still holds and leaves it alone — [`BackupSink`]
//!    is the difference, and a stop with no seat at all writes nothing.
//! 4. **the frame** — the scene release and the frame's told-to-stop inside that
//!    same call, then [`TerrainFrame::stop`], the request the frame's own `Drop`
//!    sends (`crates/ferroan-scene/src/frame.rs` 8279–8291). **The handle keeps
//!    the frame.** [`finish_object_backup`] releases the simulation's clone and
//!    drops its own, but [`RegionStop`] holds one [`Arc`] for as long as the
//!    caller does, so `TerrainFrame::drop` — which sends this request and then
//!    *joins* the thread — runs when the last handle goes, not inside the stop.
//!    That is deliberate: joining is an unbounded wait, and this path bounds
//!    its waits and arranges every crossing to leave the work owned ("The
//!    bounds" below). The pin does not free its scene in `Close()` either, and
//!    it does not join its heartbeat thread: `Scene.Close()` never names
//!    `m_heartbeatThread` (`Scene.cs` 455, written only at 1685–1687) and the
//!    loop ends when `Update`'s condition sees `m_shuttingDown` (`Scene.cs`
//!    1752), so `Close()` returns while the thread may still be inside one more
//!    frame. Who owns the handle's lifetime — and
//!    with it the frame's — is Q690's, which stores the handle in the `StopSlot`
//!    `remote_admin::AdminRegion` carries.
//!
//! The guard is the pin's: `Scene.Close()` returns at once when `m_shuttingDown`
//! is already set, logging `[SCENE]: Ignoring close request because already
//! closing {Name}` (`Scene.cs` 1561–1565), and its caller cannot tell the two
//! apart because the method is `void`. [`StopAnswer`] keeps them apart for the
//! reply Q690 writes, and the warning line is the pin's.
//!
//! One thing the guard is not, and why: the pin never clears `m_shuttingDown`,
//! because its `Close()` is synchronous on the RPC worker thread and cannot be
//! abandoned. This one is `async`, so its caller's task can be, and the private
//! `StopGuard` this module holds the flag in releases it when a stop is dropped
//! before its last step, rather than leaving a region half-stopped and
//! un-stoppable forever. Every step is idempotent, which is what makes the
//! retry that follows safe; `StopGuard`'s own doc names them.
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
//! [`STOP_BOUND`]: the staged closes (`staged-closes`), the chat route's join
//! (`chat-route`), the frame's backup answer (`save-collect`), each of the two
//! queue sends (`save-queue`), each of the two answers (`save-finish`) and the
//! writer's own exit (`save-join`). A wait that runs past its bound is dropped,
//! reports [`REGION_STOP_BOUND`] through ferroan-diag with the step in the route,
//! and the stop carries on to the next step rather than abandoning the rest — a
//! half-run save is worse than a slow one.
//!
//! A bound is worth having only where a crossing leaves the work owned, and the
//! three waits whose work a drop would lose are each arranged not to. `save-join`
//! holds its handle in `WriterGuard`, which cancels the writer on drop — whether
//! the bound fired or the caller abandoned this `stop()` future inside the wait —
//! so a crossing is recorded as a failure rather than answered `Stopped` while a
//! task this stop started still holds the region's object store. `chat-route`
//! holds its handle in [`Parts::chat_join`]: `StartChat::close` runs on a
//! `spawn_blocking` task whose handle `abort()` does not cancel, so a crossing
//! there leaves that task running inside the join and holding the route's
//! mutex, and the slot is what keeps an owner for it and lets the retry an
//! abandoned stop invites wait on the task the earlier stop left instead of
//! starting a second one to block on the same mutex.
//!
//! `staged-closes` is the third, and it was the one bounded leg that rule did
//! not cover until the sends moved into a task. `child_drive::close_staged_closes`
//! drains the book before it sends anything
//! (`crates/ferroan-region/src/child_drive.rs` over `children.rs` 417–436), so a
//! leg awaited inline loses every decided close not yet sent when its wait is
//! dropped — by the bound firing, or by a caller abandoned inside it — and a
//! retry finds an empty book. The bound stays, because each `DELETE` is its own
//! `CLOSE_TIMEOUT`, ten seconds
//! (`crates/ferroan-region/src/simulation_client.rs` 75, set at 685), longer than
//! `STOP_BOUND` on its own, and this caller is a request handler; the repair is
//! an owner. [`Parts::closes_join`] keeps the handle of the task the sends run
//! in, across the wait, so a crossing leaves the closes with a task that still
//! holds them and a slot that can still join it. The process shutdown keeps
//! awaiting `close_staged_after_stop` unbounded and to completion as it always
//! has; the task is this handle's, not the function's.
//!
//! Two waits sit outside every bound, each for a reason it records where it sits.
//! The admission aborts are unbounded because
//! [`SimulationState::abort_every_admission`] drains the map of handles *before*
//! it aborts and awaits them (`crates/ferroan-region/src/simulation.rs` 791–805),
//! so a crossing would drop that future together with the only handles to the
//! admissions still running and detach them — and the leg after it takes only a
//! close that no admission task still owns
//! (`crates/ferroan-region/src/children.rs` 415–436), so the closes those tasks
//! owned would be left in a book this stop is about to drain, with no retry able
//! to recover them. `stage_shutdown` runs the same call unbounded and to
//! completion (`crates/ferroan-region/src/startup.rs` 1930), and the pin's own
//! close is unbounded, so this leg does what both do. The frame's own thread join
//! is the other: `TerrainFrame` exposes no handle to join, [`Drop`] joins inside
//! itself, and this path does not drop the last [`Arc`] (above). A caller that
//! wants the join pays for it when the handle goes.
//!
//! The bound is the five seconds the existing order already gives each of the
//! three servers (`startup.rs` 2010, 2022 and 2031).
//!
//! # What this path leaves out
//!
//! Four groups of the process order are not the region's, and one is not
//! reachable from here. Each is recorded rather than dropped silently, and each
//! is a question for the row that wires the listener (Q690), whose own answers
//! are in `docs/found/Q690.md`, or for the shutdown-and-restart row (Q692):
//!
//! - **The deregistration and the presence removal** (`startup.rs` 2002–2004).
//!   The pin deregisters inside `Scene.Close()` (`Scene.cs` 1581–1582), before
//!   the kick, and warns on a failure (1582). Ferroan's two steps are
//!   process-shutdown steps: the presence call is a free function of the region
//!   binary (`crates/ferroan-region/src/main.rs` 1198) and the grid client is
//!   built from the region config, so neither has a library-side counterpart to
//!   reuse. A runtime close here leaves the region registered.
//! - **The three servers** (metrics, remote-admin and HTTP, `startup.rs`
//!   2005–2036). They outlive one region: the remote-admin listener is what
//!   answers the call that stops it, so stopping it from inside would drop
//!   the reply. The pin's `CloseRegion` does not touch its HTTP server either
//!   (`OpenSimBase.cs` 757–769).
//! - **The region's drive tasks** (the copy, buy, appearance, terrain, notecard,
//!   crossing, rez, script-rez, region-write, remote-load and notecard-fetch
//!   workers, `startup.rs` 1925–2000). `serve` spawns them and holds them as
//!   locals (67–85); no handle carries them today, so this path leaves them
//!   running and the process shutdown aborts them.
//! - **The dispatch drain** `stage_circuits` runs after the flip
//!   (`startup.rs` 1869, drained at 1870–1888 under a 275 s bound that aborts the
//!   task when it fires). A handle holding the sender flips the watch and drains
//!   nothing: the drain task is spawned inside `stage_circuits` and awaited there
//!   as a local (1838, 1873), as the drive workers' are, so no handle carries it
//!   to a stop and a stop answers `Stopped` while the region's dispatch tasks are
//!   still sending and finishing. Q690 installs no sender for it — one would end
//!   `stage_circuits`'s task and with it the process — so the runtime stop tells
//!   each circuit down over its own `cancel` instead.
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
/// (`startup.rs` 2010, 2022 and 2031). The pin's own waits are shorter and
/// fixed: 500 ms at `Scene.cs` 1607 and 500 ms per root agent inside `Kick`
/// (`LLClientView.cs` 711–712).
pub const STOP_BOUND: Duration = Duration::from_secs(5);

/// The region's shutdown save: the backup writer's queue and its task.
///
/// `main.rs` builds one per region that writes its object store
/// (`start_object_backup`, `crates/ferroan-region/src/main.rs` 612–647) and this
/// module drains it, so the process shutdown and a runtime stop write through one
/// writer in one order. Q805 moved it here from `main.rs` for that reason and
/// the bodies are unchanged apart from the bound parameter.
pub struct LiveBackup {
    /// The writer's queue. The process shutdown's exit leg drops it before it
    /// joins [`Self::task`], and the full-channel shutdown test posts the
    /// message that proves the writer's order through it, so both read it.
    pub tx: tokio::sync::mpsc::Sender<ferroan_scene::QueuedBackup>,
    /// The writer's task. The exit leg joins it, and a test that drives the
    /// writer directly ends the same way.
    pub task: tokio::task::JoinHandle<()>,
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
    /// it finished through the same writer (`startup.rs` 834).
    #[must_use]
    pub fn sender(&self) -> tokio::sync::mpsc::Sender<ferroan_scene::QueuedBackup> {
        self.tx.clone()
    }
}

/// Where a stop writes the batch `Backup(true)` collected.
///
/// The two seats differ in what the stop may do to the writer afterwards, and
/// that difference is the reason the seat exists. The process shutdown owns the
/// writer, so it ends the writer after the batch and joins it, and [`WriterGuard`]
/// is what makes "joined or cancelled" a property of the type. A runtime stop
/// must not do either: the writer is the process's, the shutdown still has to
/// finish and join it, and a stop that sent the finish message would leave the
/// shutdown's own send answering "not queued" on a channel its writer has closed.
/// So a runtime stop takes the queue and leaves the writer alone.
///
/// Before this seat existed production installed [`RegionStop`] with no writer at
/// all, and [`finish_object_backup`] collected the batch, committed it — which is
/// what clears the scene's dirty bits — and then dropped it on the floor: every
/// dirty object a close or a delete collected was gone from memory with nothing
/// written. The pending land write went the same way only where the process's own
/// backup channel was full: `Request::ForcedBackup` calls `flush_pending_land`
/// before it takes the slot, and that puts the write on the channel outright, so
/// a channel with room keeps it whatever this seat is.
/// [docs/found/Q690.md](../../../docs/found/Q690.md) records the pin's own order
/// (`Scene.cs` 1616's `Backup(true)` runs inside `Close`, and
/// `OpenSimBase.RemoveRegion` 695–706 reaches the same `Close` after
/// `DeleteAllSceneObjects`).
pub enum BackupSink {
    /// The writer this caller owns: its queue and its task, which the stop ends
    /// and joins. The process shutdown's seat.
    Owned(LiveBackup),
    /// A clone of a writer somebody else owns and joins: the queue only. A
    /// runtime stop's seat, and what [`BackupSink::sender`] hands a stop whose
    /// writer the process still holds.
    Shared(tokio::sync::mpsc::Sender<ferroan_scene::QueuedBackup>),
}

impl BackupSink {
    /// A clone of the writer's queue, whichever seat holds it.
    #[must_use]
    pub fn sender(&self) -> tokio::sync::mpsc::Sender<ferroan_scene::QueuedBackup> {
        match self {
            Self::Owned(live) => live.sender(),
            Self::Shared(tx) => tx.clone(),
        }
    }
}

/// The backup writer's handle, owned for the length of the leg that joins it.
///
/// [`finish_object_backup`] takes the [`LiveBackup`] out of `parts.save` before
/// it waits on the writer, so from that point the handle has one owner — a local
/// in that function — and a `stop()` future the caller abandons anywhere inside
/// the wait would drop it without joining. Dropping a `JoinHandle` detaches the
/// task: the writer keeps running, keeps holding the region's object store and
/// keeps writing to it, with nothing able to observe or stop it, and the retry a
/// released [`StopGuard`] invites finds no writer because `take()` emptied the
/// slot. So this aborts on drop instead, which makes "whoever holds the handle
/// joins it or cancels it" a property of the type rather than of every call
/// site. The abort is a no-op once the task has exited, so the leg's own success
/// passes through it unchanged.
///
/// Only this leg gets a guard, and the difference is what the task holds when its
/// caller goes. The writer keeps the region's object store and a pool connection
/// and keeps writing to them, so ending it is the repair. The tasks
/// [`Parts::closes_join`] and [`Parts::chat_join`] keep are finite and
/// self-terminating — each staged `DELETE` is its own `CLOSE_TIMEOUT`, ten
/// seconds, and `StartChat::close` joins a delivery thread that ends when its
/// channel closes — and what they hold is work the stop has already taken out of
/// its book, so ending them would be the loss the slots exist to prevent:
/// aborting the staged-close task on drop discards exactly the closes a crossing
/// left with it, and joining both before answering `Stopped` puts the wait back
/// on a request handler, which is the unbounded leg the bound is there to refuse.
/// Both are left to finish; the detach when the last [`RegionStop`] handle goes is
/// recorded at each slot rather than repaired.
struct WriterGuard(tokio::task::JoinHandle<()>);

impl Drop for WriterGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// `Backup(true)` after the circuits have drained, and then the writer's last
/// word when the caller owns it. The batch is acknowledged before this drops the
/// frame. The circuit's login callback can still hold that frame, so the writer
/// must not wait for every sender to disappear.
///
/// `backup` is the seat, borrowed and taken at the join leg and not before. An
/// owned seat gets the batch, the finish message and the join; a shared one gets
/// the batch alone, because the writer belongs to the process shutdown that joins
/// it ([`BackupSink`]); `None` is a region whose store writes no backups, and the
/// collected batch then has nowhere to go.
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
    backup: &mut Option<BackupSink>,
    simulation: &mut SimulationState,
    bound: Option<Duration>,
) -> Result<(), String> {
    let mut failure: Option<String> = None;
    // The answer is collected first and both sends made after it, so the
    // frame's flush and the writer's channel are settled before either send
    // goes out (Q648). `None` is the no-answer shape: no frame, or a flush
    // that was not collected — the finish message still goes out below.
    let mut answer = None;
    if let Some(frame) = frame.as_ref() {
        match frame.force_backup() {
            Ok(pending) => match within(bound, pending.wait(), "save-collect").await {
                Some(Ok(collected)) => answer = Some(collected),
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
    match backup.as_ref() {
        Some(BackupSink::Owned(live)) => {
            if let Err(error) = send_shutdown_backup(live, answer, bound).await {
                remember(&mut failure, error);
            }
        }
        Some(BackupSink::Shared(tx)) => {
            if let Err(error) = send_collected_backup(tx, answer, bound).await {
                remember(&mut failure, error);
            }
        }
        // No writer, so nowhere to write: this is a store that does not write
        // backups, which `start_object_backup` logs once and installs no writer
        // for. The collected batch has nowhere to go and the frame has already
        // committed it, so the loss is the store's own and not this path's.
        None => {}
    }
    simulation.release_scene();
    drop(frame);
    // The seat is taken here and here only, and only the owned one ends a
    // writer. A shared one belongs to the process shutdown, which sends the
    // finish message and joins it; a runtime stop queued the batch on it and has
    // no business ending it.
    //
    // Taking it at the join rather than at the call is what keeps the writer
    // owned across a stop that is abandoned inside the sends. Both sends are
    // bounded and a runtime stop's caller is a request handler, so a disconnect
    // drops this future between them; a seat moved in by value would go with it,
    // and dropping a `JoinHandle` detaches the task behind it, leaving the region's
    // object store held by a writer nothing can observe and no retry able to find.
    // Borrowed, the seat stays in [`Parts::save`] until the one leg that owns the
    // handle is about to start, so the retry the [`StopGuard`] release invites
    // joins or aborts the writer the abandoned stop started.
    if let Some(BackupSink::Owned(LiveBackup { tx, task })) = backup.take() {
        drop(tx);
        // The writer's exit is a wait like the other two: a task that never
        // returns would hold this caller past every bound the stop claims.
        //
        // [`WriterGuard`] owns the handle for the length of this leg and aborts
        // it on drop, because two ways for the leg to end without a join would
        // otherwise leave the task running with no owner. A bound that fires is
        // one: [`within`] drops the future it timed out on, and dropping a
        // `JoinHandle` detaches the task behind it. A caller abandoning this
        // `stop()` future anywhere inside the wait is the other, and it is the
        // worse of the two here because `take()` has already emptied
        // `parts.save` — the retry the [`StopGuard`] release invites would find no
        // writer to join or abort, and the orphan would go on holding the
        // region's object store and writing to it after the stop answered.
        //
        // The crossing is remembered as a failure for the reason this function's
        // doc gives for every other crossed wait: a stop never answers success
        // while a writer task it started is still live. Aborting is safe at the
        // writer's own await points: it holds at most one batch in hand
        // (`run_backup_writer`, `crates/ferroan-region/src/objects.rs`
        // 104–115), and that batch is one transaction — `write_backup_batch`
        // runs the saves and every remove beside them in one transaction on all
        // three backends (`crates/ferroan-scene/src/persist.rs`) — so an abort
        // rolls the whole batch back instead of leaving a half-written one. What
        // it leaves is the batch unwritten, which is the failure this records.
        //
        // The batch is not two transactions with the abort landing between them.
        // `save_groups` and `remove_group` each commit their own, and a writer
        // cancelled between them would leave the saves committed and the deletes
        // rolled back or never started — a half-written batch under a guard that
        // then seals, with nothing able to retry the missing deletes.
        let mut writer = WriterGuard(task);
        if within(bound, &mut writer.0, "save-join").await.is_none() {
            tracing::warn!(
                "ferroan-region: the backup writer did not exit inside its bound and is aborted with the leg"
            );
            remember(
                &mut failure,
                "the backup writer did not exit in time".to_owned(),
            );
        }
        // The guard drops here, at the end of the leg and wherever this future is
        // dropped inside it. Its abort is a no-op once the task has exited, so
        // this one line covers the leg's own success and both ways it is cut
        // short; the bound's crossing is reported above and remembered above.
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

/// The shutdown's sends to the writer, in order (Q648, and reordered by the
/// review FIX of Q224): **the answer's removals first**, on one message of their
/// own, then every parcel store write it carries — each on its own message, in
/// the order the frame queued them — then the answer's batch, then the finish
/// message the writer exits on. All are blocking sends on the writer's channel,
/// so the land writes are on the channel ahead of the finish message and the
/// writer stores them before it exits. `answer` is `None` when the frame
/// produced no answer, and the finish message still goes out. A first failure
/// does not stop the next: the pin's `StoreLandObject` and the object backup are
/// separate calls and one failing never stops the other, so every error is
/// remembered.
///
/// **The removals precede the stores because the stores are on separate
/// messages** (Q224's review FIX). A join behind a full channel leaves the frame
/// an answer carrying the slaves' removals and the master's store, and sending
/// the stores first commits the master's union bitmap over slave rows still
/// standing — the state the next load reads back as the older slave, the cells
/// only the master owned lost to `ParcelMap::insert` dropping the overlap. A
/// removal that failed twice therefore skips the land stores, for the reason
/// `write_land` skips its store: committing the master over a row still standing
/// *is* that state. The skip is the whole pending list and not the one parcel
/// the failed removal named, because the answer carries no pairing between them;
/// it can drop a store that had nothing to do with the removal, and losing an
/// edit at shutdown is the lesser bad of the two. The object batch still runs,
/// the pin's object backup being a separate call.
///
/// The stores are a list and not Q648's one write because a divide leaves two
/// parcels pending at once (Q224): an answer that carried one would drop the
/// other on the one path whose purpose is to lose nothing.
///
/// [`finish_object_backup`] and the full-channel shutdown test both call this,
/// so the send that reads `answer.land` is the one the test drives rather than
/// a copy of it. `bound` is [`STOP_BOUND`] for a runtime stop and `None` for
/// the process shutdown, which has never had one; each send is the same
/// `save-queue` and `save-finish` pair [`finish_object_backup`] names.
pub async fn send_shutdown_backup(
    live: &LiveBackup,
    answer: Option<ferroan_scene::ForcedBackupAnswer>,
    bound: Option<Duration>,
) -> Result<(), String> {
    let mut failure = None;
    if let Some(answer) = answer
        && let Err(error) = send_answered_backup(&live.tx, answer, "shutdown", bound).await
    {
        remember(&mut failure, error);
    }
    if let Err(error) = send_backup(
        &live.tx,
        ferroan_scene::BackupBatch::default(),
        None,
        Vec::new(),
        true,
        bound,
    )
    .await
    {
        tracing::error!("ferroan-region: shutdown backup did not finish: {error}");
        remember(&mut failure, error);
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// The answer's own messages, in the order above and on whichever seat's queue,
/// and without the finish message: the shutdown sends its own after this returns,
/// and a runtime stop sends none at all, because the pin's `Close` ends at
/// `Backup(true)` (`Scene.cs` 1616) and the process is still up.
///
/// Both seats run this one sequence, so the ordering Q224's review FIX put here
/// is the ordering a runtime stop queues and not a copy of it that could drift.
/// `seat` names the caller in the three lines below, which report on the writer
/// that refused the message.
async fn send_answered_backup(
    tx: &tokio::sync::mpsc::Sender<ferroan_scene::QueuedBackup>,
    answer: ferroan_scene::ForcedBackupAnswer,
    seat: &'static str,
    bound: Option<Duration>,
) -> Result<(), String> {
    let mut failure = None;
    // Every removal ahead of every store, the pin's order for a join and
    // the one `write_land` runs inside a message carrying both. Guard and
    // send share one condition: no removals puts no message on the channel.
    let mut removals_failed = false;
    if !answer.removals.is_empty()
        && let Err(error) = send_backup(
            tx,
            ferroan_scene::BackupBatch::default(),
            None,
            answer.removals,
            false,
            bound,
        )
        .await
    {
        tracing::error!("ferroan-region: {seat} parcel removal failed: {error}");
        remember(&mut failure, error);
        removals_failed = true;
    }
    if removals_failed {
        // Said once: the reason is one, and the list is one answer's.
        tracing::error!("ferroan-region: {seat} parcel stores skipped: a removal failed");
    } else {
        for land in answer.land {
            if let Err(error) = send_backup(
                tx,
                ferroan_scene::BackupBatch::default(),
                Some(land),
                Vec::new(),
                false,
                bound,
            )
            .await
            {
                tracing::error!("ferroan-region: {seat} parcel store failed: {error}");
                remember(&mut failure, error);
            }
        }
    }
    if let Err(error) = send_backup(tx, answer.batch, None, Vec::new(), false, bound).await {
        tracing::error!("ferroan-region: {seat} backup failed: {error}");
        remember(&mut failure, error);
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// One message on the writer's queue — the batch, one land write, the removals
/// and the finish flag — answered by the writer's ack, every wait under `bound`.
/// Shared by both seats: the process shutdown's sends go through
/// [`send_shutdown_backup`], and a runtime stop's through
/// [`send_collected_backup`], whose seat is a sender and not a writer.
///
/// Public for the reason [`send_shutdown_backup`] is: `main.rs`'s shutdown tests
/// drive it to put a message of its own past the writer's loop, so the send a
/// test exercises is the one the shutdown path calls.
pub async fn send_backup(
    tx: &tokio::sync::mpsc::Sender<ferroan_scene::QueuedBackup>,
    batch: ferroan_scene::BackupBatch,
    land: Option<ferroan_scene::StoredLand>,
    removals: Vec<Uuid>,
    finish: bool,
    bound: Option<Duration>,
) -> Result<(), String> {
    let (done_tx, done_rx) = oneshot::channel();
    let queued = ferroan_scene::QueuedBackup {
        batch,
        land,
        removals,
        done: Some(done_tx),
        finish,
    };
    // The writer's queue is bounded, so this send waits on a writer that has
    // stopped taking — the same stall the answer below waits on, and a stop that
    // bounded only the answer would hang here first (Q805's self-review).
    match within(bound, tx.send(queued), "save-queue").await {
        Some(Ok(())) => {}
        // INFALLIBLE: the sender errs only when the channel is closed, which is
        // the answer the original code gave the same case.
        Some(Err(_closed)) => return Err("the backup was not queued".to_owned()),
        None => return Err("the backup was not queued in time".to_owned()),
    }
    match within(bound, done_rx, "save-finish").await {
        // The writer's own answer, and not a stand-in for it. The ack carries the
        // reason the message failed — a refused land removal names itself and the
        // store it skipped — and the shutdown path reports that name, so mapping
        // it onto the string below would leave the caller unable to tell a
        // refused removal from a writer that never answered at all. Q805's move
        // into this module collapsed the two arms onto that one string; the base
        // this branch forked from returned the ack as it came.
        Some(Ok(answered)) => answered,
        // INFALLIBLE: the sender is dropped only when the writer task is gone,
        // which is the answer the original code gave the same case.
        Some(Err(_recv)) => Err("the backup did not answer".to_owned()),
        None => Err("the backup did not finish in time".to_owned()),
    }
}

/// A runtime stop's sends: the answer `Backup(true)` collected, queued on a
/// writer the process still owns, with **no** finish message after it.
///
/// The pin's `Close` ends at `Backup(true)` (`Scene.cs` 1616) — it never tells
/// the store to exit, because the process is still up and the scene's own
/// heartbeat backups continue until the shutdown. [`send_shutdown_backup`] sends
/// the finish message because it runs on the shutdown's exit leg, which is the
/// writer's last word; a stop that sent one here would leave the shutdown's own
/// send answering "not queued" on a channel its writer had already closed. So
/// the two differ in that one message and nothing else: the removals, the parcel
/// stores and the batch go out through [`send_answered_backup`] in the order the
/// pin's join runs them, because a stop's queue is as little lossy as the
/// shutdown's.
///
/// An uncollected answer is `Ok`: there is nothing to write, and the frame has
/// already committed what it collected — that is [`finish_object_backup`]'s own
/// order, and the reason a `None` answer is not a failure here.
async fn send_collected_backup(
    tx: &tokio::sync::mpsc::Sender<ferroan_scene::QueuedBackup>,
    answer: Option<ferroan_scene::ForcedBackupAnswer>,
    bound: Option<Duration>,
) -> Result<(), String> {
    let Some(answer) = answer else {
        return Ok(());
    };
    send_answered_backup(tx, answer, "runtime stop", bound).await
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
/// Q805 delivers the path and its tests; Q690 landed the attachment. `serve`
/// builds the handle after `stage_workers`, the stage that yields the simulation
/// the stop needs, and installs it in the `StopSlot` that
/// [`crate::remote_admin::AdminRegion`] carries, where the listener's delete and
/// close bodies (`RemoteAdminPlugin.cs` 967 and 1020) reach it.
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
    /// (`startup.rs` 1835) and flips at 1869. Flipping it ends the dispatch and
    /// with it the process, so a runtime stop that has to answer its caller
    /// installs no watch and [`RegionStop::stop`] takes the other way:
    /// [`SimulationState::kick_every_circuit`], the pin's own loop over the
    /// sessions. `None` therefore means "kick the viewers one circuit at a time"
    /// rather than "kick nobody", and the only region that skips the leg
    /// altogether is one with no sessions to kick.
    kick: Option<watch::Sender<bool>>,
    /// The task this region's staged-close leg spawned, kept here so the decided
    /// closes it owns outlive the wait for them.
    ///
    /// `child_drive::close_staged_closes` drains the book before it sends the
    /// first `DELETE`, so from its first statement on the closes exist only in
    /// that call's own local. A leg awaited inline therefore loses every close
    /// not yet sent when its wait is dropped — by its bound firing, or by a
    /// caller abandoned inside it — and a retry finds an empty book, because the
    /// drain already happened. The sends run in a task instead, and its handle is
    /// awaited by reference so it stays in this slot across the wait: a crossing
    /// leaves the task running with the closes and an owner for them, which is
    /// what [`Parts::chat_join`] arranges for the chat leg.
    ///
    /// `None` before the first stop reaches the leg, and again once the task has
    /// joined. It is empty when the last [`RegionStop`] handle goes, which drops
    /// the handle and detaches the task — still holding the closes it took, so
    /// they are still sent, with nothing left to observe them. That is the same
    /// residue the chat leg's task and the frame's own thread have, for the same
    /// reason. This slot is deliberately not wrapped in a [`WriterGuard`]:
    /// aborting on drop would discard the closes the slot exists to keep, and
    /// [`WriterGuard`]'s own doc gives the difference.
    closes_join: Mutex<Option<tokio::task::JoinHandle<()>>>,
    chat: Option<Arc<std::sync::Mutex<StartChat>>>,
    /// The `spawn_blocking` task this region's chat leg started, kept here so the
    /// task outlives the leg that started it.
    ///
    /// A `spawn_blocking` handle ignores `abort()`, so the two ways the
    /// `chat-route` wait can end without a join — a bound that fires, and a
    /// caller that abandons this `stop()` future inside it — both leave that task
    /// running, inside [`StartChat::close`]'s join of the delivery thread and
    /// holding the route's mutex. With the handle in a local either way would
    /// drop it and detach the task, and the [`StopGuard`] release invites a retry
    /// that would then start a *second* task to block on the same mutex, losing
    /// another blocking-pool thread per abandoned-then-retried stop. This slot is
    /// the owner: the leg consults it before spawning, so a retry joins what an
    /// earlier stop left instead of queueing behind it, and a crossing leaves the
    /// handle here for that retry rather than dropping it.
    ///
    /// `None` before the first stop reaches the leg, and again once a join has
    /// answered. It is empty when the last [`RegionStop`] handle goes, which
    /// drops the task's handle and detaches it — the same residue the frame's own
    /// thread has, for the same reason, and the same reason the pin's `Close()`
    /// returns while its heartbeat thread may still be inside one more frame. A
    /// `spawn_blocking` handle ignores `abort()` in any case, so a [`WriterGuard`]
    /// around this slot could not end the task even if ending it were right;
    /// [`WriterGuard`]'s own doc says why it is not.
    chat_join: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// The writer this region's stop writes through, and the only seat of it.
    /// [`finish_object_backup`] takes it at the join leg and not before, so a stop
    /// abandoned inside the sends leaves the writer here for the retry to join or
    /// abort, and one that reaches the join leaves the slot empty for good.
    ///
    /// Two kinds, and the difference is what the stop may do to the writer after
    /// the batch — see [`BackupSink`]. The process shutdown installs an owned
    /// writer and ends it; a runtime stop installs a shared queue and leaves the
    /// writer to the shutdown. Production's `serve` installs the shared seat,
    /// cloned from the [`LiveBackup`] `main.rs` built for this region's object
    /// store, which is the same writer the process shutdown owns.
    save: Mutex<Option<BackupSink>>,
}

/// The guard [`RegionStop::stop`] takes, held for the length of one call.
///
/// The pin's flag is one-way and never cleared: `Scene.cs` 1561–1565 returns at
/// once when `m_shuttingDown` is set, and 1602 is the only write. That is safe
/// there because `Scene.Close()` is synchronous on the RPC worker thread — it
/// runs to its last step or the process dies with it — and [`RegionStop::stop`]
/// is `async`, so the task its caller runs it in is not. An HTTP handler's
/// future is dropped on a client disconnect, a listener shutdown or a timeout,
/// and a stop abandoned between its guard and its last step would otherwise be
/// abandoned for good: admissions closed and circuits kicked, no save and the
/// frame still running, with every later `stop()` answered
/// [`StopAnswer::AlreadyClosing`] and running nothing, so the region could never
/// be finished.
///
/// So this releases the flag when the order has not run to its last step, which
/// makes an abandoned stop recoverable. A retry is safe rather than merely
/// possible because every step is idempotent when it runs to its end:
/// [`SimulationState::stop_accepting`] stores `false`
/// (`crates/ferroan-region/src/simulation.rs` 960–962), `abort_every_admission`
/// drains the map it aborts (791–805), `release_scene` assigns `None` (898–900),
/// [`TerrainFrame::stop`] sends a request the run loop answers once and refuses
/// the next, and `StartChat::close` takes the route out of `self.route` before
/// it touches it (`crates/ferroan-region/src/region_scripts.rs` 358–374, whose
/// own doc says closing twice does nothing), so a retry's `close()` returns at
/// once. That last one used to carry a residue worth naming rather than leaving
/// to the next reader: the delivery thread a first call left running was never
/// joined, because there was no route left to join from — the same residue the
/// frame's own thread join has, for the same reason. [`Parts::chat_join`] closes
/// it. The close runs on a `spawn_blocking` task whose handle `abort()` does not
/// cancel, so the slot keeps that task's handle for the retry, and the retry
/// waits on the task the earlier stop left rather than starting a second one to
/// block on the route's mutex.
///
/// One leg is not idempotent when it is cut short, and it is recorded here
/// rather than left to the next reader. The save: a stop abandoned after
/// [`finish_object_backup`] took the seat has already handed that writer the
/// collected batch, so a retry finds no seat and skips the leg rather than
/// writing a second copy. The staged closes were a second such leg and are not one now:
/// `child_drive::close_staged_closes` drains the book before it sends anything
/// (`crates/ferroan-region/src/child_drive.rs` over `children.rs` 417–436), so a
/// leg awaited inline lost the closes not yet sent when its wait was cut short,
/// by its bound or by an abandoned caller, and no retry recovered them. The
/// sends now run in a task [`Parts::closes_join`] owns, so a cut-short leg
/// leaves them with that task, and a crossing still reports `staged-closes`
/// through `region.stop-bound` while the closes go out.
///
/// The admissions were a second route to that loss and are no longer one. This
/// module used to bound the leg, and `abort_every_admission` drains the map of
/// handles *before* it aborts and awaits them (791–805), so a bound that fired
/// dropped the future together with the only handles to the admissions still
/// running, and `take_ready` — which takes only a close that no admission task
/// still owns (`children.rs` 415–436, whose own doc says an in-flight DELETE stays
/// with its task) — left their closes in the book this module was about to drain,
/// with no retry able to recover them. The leg now waits unbounded, as
/// `stage_shutdown` waits it (`crates/ferroan-region/src/startup.rs` 1930). What
/// is left is narrow and recorded rather than fixed: a caller abandoned *inside*
/// that wait drops the handles the same way, so a retry's `staged-closes` leg can
/// still meet an in-flight close whose task has been asked to cancel but has not
/// yet dropped. Handing those handles back would change `abort_every_admission`,
/// which origin/main's `stage_shutdown` calls, and the book another row owns, so
/// it is recorded in [docs/found/Q805.md](../../../docs/found/Q805.md) instead.
///
/// The release is a Ferroan answer to an abortable caller and not the pin's:
/// [docs/found/Q805.md](../../../docs/found/Q805.md) records it beside the
/// pin's own one-way flag.
struct StopGuard {
    stopping: Arc<AtomicBool>,
    /// Set on the last line of the order, so a `Drop` that runs before it knows
    /// the stop was abandoned and not finished.
    complete: bool,
}

impl Drop for StopGuard {
    fn drop(&mut self) {
        if !self.complete {
            self.stopping.store(false, Ordering::Release);
        }
    }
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
        save: Option<BackupSink>,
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
                closes_join: Mutex::new(None),
                chat,
                chat_join: Mutex::new(None),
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
    ///
    /// The guard is held in this module's private `StopGuard` rather than left
    /// set, because this future is abortable and the pin's flag is not: a
    /// caller whose task is dropped mid-order releases the flag, so a later call
    /// runs the order again instead of being answered `AlreadyClosing` forever.
    /// The answer a dropped caller never reads is not part of the contract;
    /// what is, is that a stop is either finished or recoverable.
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
        // Released by its `Drop` if this future is dropped before the last
        // step, which is what makes an abandoned stop recoverable.
        let mut guard = StopGuard {
            stopping: Arc::clone(&self.stopping),
            complete: false,
        };
        // `Scene.cs` 1575.
        tracing::info!(
            "ferroan-region: Closing down the single simulator: {}",
            self.name
        );
        // One lock for the whole stop: one region, one stopper, and the save at
        // the end needs the state mutably.
        let mut simulation = self.parts.simulation.lock().await;
        let mut save = self.parts.save.lock().await;
        // 1. agents. The admission closes, and then the viewers are told. Two
        // ways to tell them and `kick` decides which runs: the circuits watch,
        // which ends `stage_circuits` and with it the process
        // (startup.rs 1868–1869), or `Scene.Close`'s own kick loop over the
        // sessions (`Scene.cs` 1584–1599), which leaves the dispatch taking
        // logins so the listener can still write the reply to the call that
        // asked for this stop. A runtime stop has no watch to flip — flipping one
        // would abort the remote-admin task before that reply went out — so it
        // takes the second way and the pin's loop is the one that runs.
        simulation.stop_accepting();
        if let Some(kick) = &self.parts.kick {
            let _ = kick.send(true);
        } else {
            let told = simulation.kick_every_circuit();
            if told > 0 {
                tracing::info!(
                    "ferroan-region: the simulator is going down; {told} circuit(s) were told"
                );
            }
        }
        // The admissions the drive spawned outlive the drive task, so they are
        // aborted and their staged closes taken (startup.rs 1930–1931).
        //
        // This is the one wait in the order that carries no bound, and it is
        // unbounded on purpose rather than by omission. `abort_every_admission`
        // drains the map of handles *before* it aborts and awaits them
        // (`crates/ferroan-region/src/simulation.rs` 791–805), so a bound that
        // fired here would drop that future together with the only handles to the
        // admissions still running, and dropping a `JoinHandle` detaches its task:
        // the stop would answer `Stopped` with admissions live, and the leg after
        // it takes only a close that no admission task still owns
        // (`crates/ferroan-region/src/children.rs` 415–436, whose own doc says an
        // in-flight DELETE stays with its task), so the closes those tasks owned
        // would sit in a book this stop is about to drain and no retry could
        // recover them. A bound is worth having only where a crossing leaves the
        // work owned — which is what `save-join` arranges with `WriterGuard`, and
        // what the chat leg arranges with `Parts::chat_join` below. The leg
        // after this one is bounded anyway, and is the one exception the module
        // doc names. Here it could not: the handles belong to a function this
        // module does not own, and making them outlive the crossing would mean
        // changing `stage_shutdown`'s own call. So this leg waits as
        // `stage_shutdown` waits it (1930), unbounded and to completion, which
        // is also what the pin does — `Scene.Close()` runs to its last step on
        // the RPC worker thread.
        simulation.abort_every_admission().await;
        // The staged closes. `close_staged_closes` drains the book before it
        // sends the first `DELETE`, so every close it has not reached yet exists
        // only in the local of the future this leg would drop: a crossing, or a
        // caller abandoned inside the wait, loses them and a retry finds an empty
        // book. The bound stays — each `DELETE` is its own `CLOSE_TIMEOUT`, ten
        // seconds, and this caller is a request handler — and what makes a
        // crossing of it safe is that the sends run in a task whose handle is
        // owned rather than dropped, [`Parts::closes_join`], the arrangement the
        // chat leg below uses for its own task. A crossing therefore leaves the
        // closes with a task that still holds them and a slot that can still join
        // it, instead of leaving them nowhere.
        {
            let book = simulation.child_book();
            let mut pending = self.parts.closes_join.lock().await;
            // A close an earlier, abandoned stop left is joined rather than
            // started twice, so the slot is consulted before the task is.
            let handle = pending.get_or_insert_with(move || {
                tokio::spawn(crate::child_drive::close_staged_closes(book))
            });
            match within(Some(self.bound), handle, "staged-closes").await {
                Some(Ok(())) => *pending = None,
                Some(Err(error)) => {
                    *pending = None;
                    tracing::error!("ferroan-region: the staged closes did not finish: {error}");
                }
                None => tracing::warn!(
                    "ferroan-region: the region stop ran past its bound taking the staged \
                     closes; the sends are still running and their handle is kept"
                ),
            }
        }
        // 2. listeners. The chat route, joined after the admissions as
        // `stage_shutdown` joins it (startup.rs 2046–2050). The join runs off the
        // worker on a blocking task, because `StartChat::close` blocks on the
        // delivery thread and this caller is a request handler. The bound stays,
        // and what makes a crossing of it safe is that the task's handle is owned
        // rather than dropped — [`Parts::chat_join`].
        if let Some(chat) = self.parts.chat.clone() {
            // INFALLIBLE: the lock is taken on the blocking thread, off the
            // worker, and the route's own mutex is the one `stage_listeners`
            // built (`startup.rs` 394); a poisoned guard still holds the route.
            let mut pending = self.parts.chat_join.lock().await;
            // A close an earlier stop started may still be running on this task.
            // The slot is consulted before spawning, so the retry that follows an
            // abandoned stop joins what that stop left instead of starting a
            // second task to block on the same mutex, and the handle is awaited by
            // reference so it stays in the slot across the wait: a bound that
            // fires, or a caller dropped inside it, leaves the close owned by this
            // region rather than detached with no owner.
            let handle = pending.get_or_insert_with(move || {
                tokio::task::spawn_blocking(move || {
                    let mut guard = chat.lock().unwrap_or_else(|poison| poison.into_inner());
                    guard.close()
                })
            });
            match within(Some(self.bound), handle, "chat-route").await {
                Some(Ok(())) => *pending = None,
                Some(Err(error)) => {
                    *pending = None;
                    tracing::error!(
                        "ferroan-region: the chat delivery thread did not close: {error}"
                    );
                }
                None => tracing::warn!(
                    "ferroan-region: the region stop ran past its bound closing the chat route; \
                     the close is still running and its handle is kept for the next stop"
                ),
            }
        }
        // 3. saves, then 4. the frame: one call, as `stage_shutdown` 2051 makes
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
        // The last step ran, so the guard's `Drop` leaves the flag set: this
        // region is stopped and a later call is the pin's `AlreadyClosing`.
        guard.complete = true;
        StopAnswer::Stopped
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::{mpsc, watch};
    use uuid::Uuid;

    use ferroan_client::CapsRegistry;
    use ferroan_config::Config;
    use ferroan_scene::{Presence, TerrainFrame};

    use crate::children::Claim;
    use crate::config::RegionConfig;
    use crate::simulation::SimulationState;
    use crate::simulation_client::RegionEnd;

    use super::{
        BackupSink, LiveBackup, RegionStop, STOP_BOUND, StopAnswer, send_collected_backup,
    };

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

    /// The `region.stop-bound` counter is process-global, so every test in this
    /// module that crosses the bound inside one run takes this lock and compares
    /// exact deltas rather than a total: another test's crossing would otherwise
    /// be reachable from the assertion, which is not the claim the assertion
    /// makes. No count is written here, because this round's own five crossings
    /// proved a count goes stale the moment the next test is added.
    static BOUND_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// The `region.stop-bound` drop count, read from the diagnostics' own metrics
    /// text, so the bound is witnessed as reporting and not only as returning.
    ///
    /// What the number is and is not. `ferroan_diag`'s metrics text is
    /// `ferroan_limit_hits_total{limit="<id>",action="<action>"} <count>`
    /// (`crates/ferroan-diag/src/lib.rs` 336) and its counters are keyed by
    /// `(limit, action)` alone (474–477), so every route of one id sums into
    /// one number and no reading of that line can separate them. The route is
    /// in the log line instead (202), and `take_log` gives that line one slot
    /// per limit id per `RATE_INTERVAL`, sixty seconds (27 and 487–494),
    /// counting the rest as suppressed — so a test that crosses an id three
    /// times sees one route in the ring and two suppressed. A delta below
    /// therefore witnesses how many crossings of the id happened, and each
    /// test asserting an exact delta says what the order and the parked
    /// writer make those crossings be rather than claiming the counter
    /// measured them. A counter keyed by route would need ferroan-diag to
    /// carry the route as a dimension, which is a change to the
    /// diagnostics' surface and another row's; `docs/found/Q805.md` records it.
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

    /// A witness for a task's own drop, which is what tells an abort from a
    /// detach: the flag goes true when the future the task runs is dropped, and
    /// a task whose handle was merely dropped is still running with its witness
    /// still held.
    struct SetOnDrop(Arc<AtomicBool>);

    impl Drop for SetOnDrop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    /// A backup writer that parks forever, and the flag its drop sets. It neither
    /// takes a job nor ends when the sender closes, so every wait on it crosses
    /// its bound; the parked future is the one `finish_object_backup`'s
    /// `save-join` aborts.
    fn parked_writer() -> (tokio::task::JoinHandle<()>, Arc<AtomicBool>) {
        let dropped = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn({
            let witness = Arc::clone(&dropped);
            async move {
                let _watch = SetOnDrop(witness);
                std::future::pending::<()>().await
            }
        });
        (task, dropped)
    }

    /// Wait for a task's witness to fire. A cancellation is scheduled, not
    /// performed by the call that asks for it, so this polls on the runtime's own
    /// clock rather than reading the flag once; a detached task never sets it and
    /// the wait answers false at its deadline.
    async fn awaited_the_drop(dropped: &AtomicBool) -> bool {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            if dropped.load(Ordering::Acquire) {
                return true;
            }
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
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
        // (`startup.rs` 1868–1869): this is the step that makes every connected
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

    /// A stop whose caller's future is dropped is recoverable, and the pin's
    /// one-way flag would not be.
    ///
    /// `Scene.Close()` is synchronous on the RPC worker thread, so the pin never
    /// clears `m_shuttingDown` and cannot: its close runs to the last step or the
    /// process dies with it. `stop` is `async` and the task a caller runs it in
    /// is not — an HTTP handler's future is dropped on a client disconnect, a
    /// listener shutdown or a request timeout — so an abandoned stop has to be
    /// finishable by someone else. Left one-way it is not, and the region is lost
    /// in the middle: admissions closed and circuits kicked, no save and its
    /// frame still running, with every later call answered `AlreadyClosing` and
    /// running nothing.
    ///
    /// The abandonment is the real thing and not a race. The first stop is
    /// aborted while it sits inside its save — the first bound crossing is the
    /// `save-finish` wait on the writer that parks, and the order cannot finish
    /// before three of them — and the handle answers `is_cancelled`, so the
    /// assertion below is about a stop that was cut short and not one that
    /// completed. The bound is a second, which leaves the abort two seconds
    /// inside the order's shortest possible completion, on a host loaded enough
    /// to schedule the polling loop late.
    #[tokio::test]
    async fn an_abandoned_stop_releases_its_guard_so_a_later_stop_finishes() {
        let region = frame();
        let (tx, _rx) = mpsc::channel::<ferroan_scene::QueuedBackup>(1);
        let (writer, dropped) = parked_writer();
        let backup = LiveBackup::new(tx, writer);

        let bound = Duration::from_secs(1);
        let stop = RegionStop::new(
            Uuid::nil(),
            "Abandoned Region",
            Some(Arc::clone(&region)),
            simulation(),
            None,
            None,
            Some(BackupSink::Owned(backup)),
            bound,
        );
        let _serial = BOUND_LOCK.lock().await;
        let before = stop_bound_drops();

        let first = tokio::spawn({
            let stop = stop.clone();
            async move { stop.stop().await }
        });
        // Wait for the order to be inside its save. `save-collect` and the first
        // `save-queue` send succeed against a frame that ticks and a queue with
        // room, so the first crossing is the answer wait on the parked writer —
        // past the guard, past the admissions and the kick, and three bounds
        // before the last step.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while stop_bound_drops() == before {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the first stop never reached a bounded wait"
            );
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        assert!(stop.stopping(), "the guard was never taken");

        // Drop the caller's task mid-order, as a disconnect or a listener
        // shutdown does.
        first.abort();
        let Err(error) = first.await else {
            panic!(
                "the first stop ran to its last step instead of being cancelled, \
                 so nothing was abandoned and the test proves less than it claims"
            );
        };
        assert!(
            error.is_cancelled(),
            "the first stop's handle answered {error:?}, which is not a cancellation"
        );

        // The guard is released, so a later caller can finish the region. This
        // is the assertion the pin's one-way flag fails: `stopping()` stays true
        // and every call after it answers `AlreadyClosing` forever.
        assert!(
            !stop.stopping(),
            "an abandoned stop left the guard set, so the region can never be finished"
        );
        assert!(
            !door_closed(&region).await,
            "the abandoned stop reached the frame, so the save leg was never cut short"
        );

        let answer = tokio::time::timeout(Duration::from_secs(30), stop.stop())
            .await
            .expect("the retry hung");
        assert_eq!(
            answer,
            StopAnswer::Stopped,
            "the retry was answered as already closing, so the abandoned stop was not recoverable"
        );
        assert!(
            door_closed(&region).await,
            "the retry did not reach the frame"
        );
        assert!(
            awaited_the_drop(&dropped).await,
            "the retry answered with the backup writer it started still live"
        );
        assert!(
            stop.stopping(),
            "a finished stop leaves the guard set, as the pin's does"
        );
    }

    /// A `stop()` abandoned inside the writer's own exit leg cancels the writer
    /// instead of detaching it.
    ///
    /// This is the one window where a dropped `stop()` future can orphan the
    /// writer task, and it is the reason [`super::WriterGuard`] exists. The two
    /// save answers have crossed by the time the leg starts — on a writer that
    /// never drains the queue is full after the first send and the second send
    /// waits on it — so the second bound crossing puts the order inside
    /// `finish_object_backup`'s `save-join` wait, with the [`super::LiveBackup`]
    /// already taken out of `parts.save` and the handle in a local. Dropping the
    /// future there without the guard detaches the task: it keeps the region's
    /// object store, keeps writing, and no retry can reach it because the slot
    /// is empty.
    ///
    /// The window is one bound long and both its edges run on the runtime's own
    /// clock — the crossings are timeouts and the loop below wakes every
    /// millisecond — so a host that stalls the whole runtime past the bound shows
    /// up here as a finished handle and a message, not as a silent pass.
    #[tokio::test]
    async fn a_stop_abandoned_inside_the_writer_leg_cancels_the_writer() {
        let region = frame();
        let (tx, _rx) = mpsc::channel::<ferroan_scene::QueuedBackup>(1);
        let (writer, dropped) = parked_writer();
        let backup = LiveBackup::new(tx, writer);

        let bound = Duration::from_secs(1);
        let stop = RegionStop::new(
            Uuid::nil(),
            "Writer Leg Region",
            Some(Arc::clone(&region)),
            simulation(),
            None,
            None,
            Some(BackupSink::Owned(backup)),
            bound,
        );
        let _serial = BOUND_LOCK.lock().await;
        let before = stop_bound_drops();

        let first = tokio::spawn({
            let stop = stop.clone();
            async move { stop.stop().await }
        });
        // Two crossings: the answer wait on the parked writer, then the second
        // send into the queue that is now full. The order cannot finish before a
        // third, which is the leg's own wait.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        while stop_bound_drops() - before < 2 {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the first stop never reached the writer's exit leg"
            );
            assert!(
                !first.is_finished(),
                "the first stop ran to its last step inside its {bound:?} bound \
                 before the polling loop saw the second crossing, so the window \
                 was missed and this proves nothing about it"
            );
            tokio::time::sleep(Duration::from_millis(1)).await;
        }

        first.abort();
        let Err(error) = first.await else {
            panic!(
                "the first stop ran to its last step instead of being cancelled, \
                 so nothing was abandoned and the test proves less than it claims"
            );
        };
        assert!(
            error.is_cancelled(),
            "the first stop's handle answered {error:?}, which is not a cancellation"
        );
        assert!(
            awaited_the_drop(&dropped).await,
            "the stop was abandoned inside the writer's exit leg and left the \
             writer running with no owner"
        );
        assert!(
            !stop.stopping(),
            "an abandoned stop left the guard set, so the region can never be finished"
        );

        // The retry finishes the region. It finds no writer, because the
        // abandoned stop's `take()` already emptied the slot, so the save leg is
        // skipped and the order runs straight to the frame.
        let answer = tokio::time::timeout(Duration::from_secs(30), stop.stop())
            .await
            .expect("the retry hung");
        assert_eq!(
            answer,
            StopAnswer::Stopped,
            "the retry was answered as already closing"
        );
        assert!(
            door_closed(&region).await,
            "the retry did not reach the frame"
        );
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
            Some(BackupSink::Owned(backup)),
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
        // Exactly two, and the two are the `save-finish` waits: the writer took
        // both batches and answered neither, both sends fitted the queue, and the
        // writer's exit did not cross because dropping the sender closed the
        // queue and its loop ended — the case the next test pins. The count is
        // the crossings of the id and not their routes, which ferroan-diag does
        // not carry, so the attribution is this order and what the parked
        // writer does and does not take and not the counter. The helper's doc
        // names the two lines of ferroan-diag that settle it.
        assert_eq!(
            stop_bound_drops() - before,
            2,
            "both waits on the answers that never came must report a crossing"
        );
        // The order still ran to the frame: a dropped wait does not abandon the
        // steps after it.
        assert!(door_closed(&region).await);
    }

    /// The routes a writer that never takes anything leaves, on a queue of one
    /// and no reader: the first send fits and its answer crosses, the second
    /// send waits on the full queue — and a send that crossed returns before the
    /// answer behind it, so that answer is not a fourth crossing — and the
    /// writer never exits. Each of the three must report, and the stop must
    /// still answer `Stopped` — a bound that fires is a report, not an
    /// abandonment.
    ///
    /// The three are named by the order and by what the parked writer does and
    /// does not take, and not by the counter: a delta counts crossings of the
    /// id and ferroan-diag carries no route dimension, which the helper's doc
    /// names. Of the three, `save-join`'s is the one with a witness of its
    /// own — the writer's drop, asserted below — because dropping its handle
    /// would detach the task and the witness would still be set.
    ///
    /// And the writer must be *gone* when it answers. `save-join`'s bound drops
    /// its wait, and dropping a `JoinHandle` detaches the task behind it, so a
    /// stop that only dropped the handle would answer `Stopped` with a task still
    /// live and still holding the region's object store — the witness below is
    /// what tells the two apart, since a detached task is running and its
    /// witness has not dropped.
    #[tokio::test]
    async fn a_stop_whose_writer_never_drains_reports_every_wait_it_crosses() {
        let region = frame();
        let (tx, _rx) = mpsc::channel::<ferroan_scene::QueuedBackup>(1);
        // Parks forever: it neither takes a job nor ends when the sender closes.
        let (writer, dropped) = parked_writer();
        let backup = LiveBackup::new(tx, writer);

        let bound = Duration::from_millis(100);
        let stop = RegionStop::new(
            Uuid::nil(),
            "Never Drains",
            Some(Arc::clone(&region)),
            simulation(),
            None,
            None,
            Some(BackupSink::Owned(backup)),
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
            "the answer, the queue and the join each crossed and must report"
        );
        assert!(door_closed(&region).await);
        assert!(
            awaited_the_drop(&dropped).await,
            "the stop answered with the backup writer it started still live"
        );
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

    /// The admissions leg is the one wait in the order that carries no bound, and
    /// this is the witness for why: an admission that no abort can interrupt is
    /// joined before `stop()` answers, and not detached.
    ///
    /// A `spawn_blocking` task is the shape a task inside a synchronous call has.
    /// Tokio cancels an async task at its next await point, so an async admission
    /// is already finished by the time the leg after it runs; a `spawn_blocking`
    /// handle, whose `abort()` does not interrupt, is how a test gets an admission
    /// that is genuinely still running at that moment. With the leg bounded, the
    /// bound fires inside that call, the handles go with the dropped future, and
    /// the task is detached: the stop answers `Stopped` with the admission live,
    /// and `take_every_staged_close` takes only a close no admission task owns
    /// (`crates/ferroan-region/src/children.rs` 415–436), so the close that task
    /// held stays in a book this stop is about to drain.
    ///
    /// The witness is the flag the task sets when its call returns. Set when the
    /// stop answers means the stop waited for it; clear means it was detached.
    #[tokio::test]
    async fn a_stop_joins_the_admission_it_aborted_instead_of_detaching_it() {
        // The leg carries no bound, so this test reports nothing. It takes the
        // lock anyway because the wrong implementation it witnesses would, and a
        // crossing landing inside another test's exact-delta assertion would
        // redden that test for a reason its own comment does not name.
        let _serial = BOUND_LOCK.lock().await;
        let simulation = simulation();
        let agent = Uuid::from_u128(8051);
        let finished = Arc::new(AtomicBool::new(false));
        let witness = Arc::clone(&finished);
        let started = Arc::new(AtomicBool::new(false));
        let notice = Arc::clone(&started);
        // 400 ms inside a call no abort interrupts, against a 10 ms bound: the
        // bounded leg answered at the bound with this flag still clear.
        let admission = tokio::task::spawn_blocking(move || {
            notice.store(true, Ordering::Release);
            std::thread::sleep(Duration::from_millis(400));
            witness.store(true, Ordering::Release);
        });
        simulation.track_admission(agent, admission);
        // Wait for the task to be running before the stop asks for it. Tokio's own
        // `JoinHandle::abort` docs give one exception to "abort has no effect on a
        // `spawn_blocking` task": a task that has not started yet "may prevent the
        // task from starting", and an admission that never started is not the one
        // still running this witness is about — nor is it the one a dropped handle
        // would detach.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while !started.load(Ordering::Acquire) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the admission task never started"
            );
            tokio::time::sleep(Duration::from_millis(1)).await;
        }

        let stop = RegionStop::new(
            Uuid::nil(),
            "Joins Its Admissions",
            None,
            simulation,
            None,
            None,
            None,
            Duration::from_millis(10),
        );
        let started = tokio::time::Instant::now();
        let answer = tokio::time::timeout(Duration::from_secs(30), stop.stop())
            .await
            .expect("the stop ran past thirty seconds on one admission");
        let elapsed = started.elapsed();
        assert_eq!(answer, StopAnswer::Stopped);
        assert!(
            finished.load(Ordering::Acquire),
            "the stop answered with the admission it aborted still running, so the \
             handles were dropped with the wait and the task detached"
        );
        assert!(
            elapsed >= Duration::from_millis(300),
            "the stop did not wait out the admission it aborted: {elapsed:?}"
        );
    }

    /// A `staged-closes` bound that fires leaves the decided closes owned, and
    /// still sent.
    ///
    /// `child_drive::close_staged_closes` drains the book before it sends the
    /// first `DELETE`, so from that statement on the closes it has not reached
    /// exist only in the local of the future the leg would drop. This is the
    /// witness for the repair: three ready closes pointed at a neighbour that
    /// answers late, against a bound far shorter than one `DELETE` needs. The
    /// stop answers `Stopped` having crossed the bound — which the counter delta
    /// witnesses, since a test that never crossed would prove nothing — and all
    /// three `DELETE`s still arrive, because the sends run in a task whose handle
    /// the stop keeps rather than in a local the dropped wait takes with it.
    ///
    /// Awaited inline under the same bound, as this leg was before the repair,
    /// the same three closes give one arrival: the first `DELETE` reaches the
    /// neighbour before the bound fires and the other two go with the dropped
    /// future, the book being already empty and no retry able to find them.
    #[tokio::test]
    async fn a_crossed_staged_closes_bound_leaves_the_closes_owned_and_still_sent() {
        let _serial = BOUND_LOCK.lock().await;
        let before = stop_bound_drops();
        let simulation = simulation();
        let agent = Uuid::from_u128(8052);
        let generation = Uuid::from_u128(8);
        let replacement = Uuid::from_u128(9);
        // 150 ms per answer against a 50 ms bound: the first close is in flight
        // when the bound fires, and the three answers need 450 ms between them.
        let (addr, seen) = slow_neighbour(3, Duration::from_millis(150)).await;
        // Three open children of one generation, then a replacement session.
        // `attach` supersedes the generation and stages a close per open child
        // with the old session, which is the ready kind `take_ready` returns; a
        // close an admission task still owns stays staged instead
        // (`crates/ferroan-region/src/children.rs` 164–177).
        let book = simulation.child_book();
        book.attach(agent, generation, Uuid::from_u128(2));
        for region in 1..=3u128 {
            let end = closes_end(addr, region);
            assert!(
                matches!(
                    book.claim(agent, generation, end.clone()),
                    Claim::New { .. }
                ),
                "the child for region {region} was not claimed"
            );
            let _ = book.accepted(agent, generation, end.region_id);
        }
        book.attach(agent, replacement, Uuid::from_u128(70));

        let stop = RegionStop::new(
            Uuid::nil(),
            "Keeps Its Closes",
            None,
            simulation,
            None,
            None,
            None,
            Duration::from_millis(50),
        );
        let started = tokio::time::Instant::now();
        let answer = tokio::time::timeout(Duration::from_secs(30), stop.stop())
            .await
            .expect("the stop ran past thirty seconds on three staged closes");
        let elapsed = started.elapsed();
        assert_eq!(answer, StopAnswer::Stopped);
        assert!(
            stop_bound_drops() > before,
            "the staged-closes bound did not fire, so this witnesses no crossing"
        );
        assert!(
            elapsed < Duration::from_millis(400),
            "the stop waited out the closes instead of crossing its bound: {elapsed:?}"
        );
        // The three answers need 450 ms after the leg was dropped. Waiting them
        // out is the assertion: a leg awaited inline sent one.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while seen.load(Ordering::Acquire) < 3 && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(
            seen.load(Ordering::Acquire),
            3,
            "the crossed bound dropped the decided closes the book had already \
             given up, so they were never sent"
        );
    }

    /// A neighbour that accepts `count` `DELETE`s, records each one as it
    /// arrives and answers `delay` later.
    ///
    /// The late answer is what lets the stop's bound fire while the first close
    /// is in flight, and the returned counter is what the assertion reads. The
    /// request head is read before the count goes up so the client is not left
    /// writing into a socket the test has stopped serving.
    async fn slow_neighbour(
        count: usize,
        delay: Duration,
    ) -> (std::net::SocketAddr, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&seen);
        tokio::spawn(async move {
            for _ in 0..count {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = [0u8; 1024];
                let mut head = Vec::new();
                while let Ok(read) = stream.read(&mut buf).await {
                    if read == 0 {
                        break;
                    }
                    head.extend_from_slice(&buf[..read]);
                    if head.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                assert!(
                    head.starts_with(b"DELETE "),
                    "the staged close was not a DELETE: {:?}",
                    String::from_utf8_lossy(&head)
                );
                counted.fetch_add(1, Ordering::Release);
                tokio::time::sleep(delay).await;
                let _ = stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\
                          Connection: close\r\n\r\n",
                    )
                    .await;
            }
        });
        (addr, seen)
    }

    /// The region end [`slow_neighbour`] serves, one per claimed region.
    fn closes_end(addr: std::net::SocketAddr, region: u128) -> RegionEnd {
        RegionEnd {
            server_uri: format!("http://{addr}/"),
            region_id: Uuid::from_u128(region),
            name: "Neighbour".to_string(),
            loc_x: 256,
            loc_y: 256,
        }
    }

    /// Opens a parked delivery thread's gate when the test ends, pass or fail.
    ///
    /// The runtime `#[tokio::test]` builds does not finish dropping until every
    /// blocking task it spawned has, and a stop's chat close is one: it is parked
    /// inside `StartChat::close`'s join of the delivery thread, which waits on the
    /// gate. A test that fails before it opens the gate would therefore report its
    /// own result and then hang the process, so both chat tests hold one of these
    /// for their whole length.
    struct ReleaseGate(Arc<AtomicBool>);

    impl Drop for ReleaseGate {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    /// A `chat-route` bound that fires leaves the close owned.
    ///
    /// `StartChat::close` runs on a `spawn_blocking` task whose handle `abort()`
    /// does not cancel, so a crossing leaves that task running, inside the join of
    /// the delivery thread and holding the route's mutex. The wait that was dropped
    /// used to take its handle with it, which detached the task; the handle now
    /// lives in [`super::Parts::chat_join`], which is what makes the crossing a
    /// report rather than a loss.
    ///
    /// The delivery thread is the test's, so the join is a wait the test holds open
    /// instead of one that ends by itself.
    #[tokio::test]
    async fn a_chat_bound_that_fires_leaves_the_close_owned() {
        let _serial = BOUND_LOCK.lock().await;
        let region = frame();
        let (chat, delivery) = crate::region_scripts::start_chat_with_parked_delivery(&region);
        let _release = ReleaseGate(Arc::clone(&delivery.gate));
        let stop = RegionStop::new(
            Uuid::nil(),
            "Crossed Chat",
            Some(Arc::clone(&region)),
            simulation(),
            None,
            Some(chat),
            None,
            Duration::from_millis(50),
        );
        let answer = tokio::time::timeout(Duration::from_secs(30), stop.stop())
            .await
            .expect("the stop ran past thirty seconds on a parked delivery thread");
        assert_eq!(answer, StopAnswer::Stopped);
        assert!(
            delivery.stopped.load(Ordering::Acquire),
            "the close never reached the join, so nothing was parked to cross"
        );
        assert!(
            stop.parts.chat_join.lock().await.is_some(),
            "the crossed bound dropped the close task's handle, detaching it"
        );
        // The gate is opened by `_release` when this test ends, not here: a
        // crossing leaves the close task parked in the join, and the runtime this
        // test runs in does not finish dropping until that task has.
        assert!(
            door_closed(&region).await,
            "the stop did not carry on to the frame after the crossing"
        );
    }

    /// A `stop()` abandoned inside the chat leg leaves its close owned, and the
    /// stop that follows waits on that close rather than starting a second one.
    ///
    /// This is the retry the [`super::StopGuard`] release invites. A real route's
    /// delivery thread ends as soon as `close()` tells it to, so the join is over
    /// inside any bound a test can use; the parked delivery is what puts a stop
    /// inside the wait, and the abandonment is what releases the guard.
    ///
    /// Three things are witnessed and each has its own assertion: the abandoned
    /// stop leaves the close with an owner, the retry waits on *that* task — read
    /// off the task's id, since a retry that started one of its own would leave a
    /// different id in the slot — and the close it inherited is the one that ends
    /// the delivery thread.
    #[tokio::test]
    async fn a_chat_close_an_abandoned_stop_left_is_joined_by_the_next_stop() {
        // The retry crosses the bound, and the counter is process-global, so this
        // test takes the lock the delta-asserting tests take rather than landing a
        // crossing inside one of their measurements.
        let _serial = BOUND_LOCK.lock().await;
        let region = frame();
        let (chat, delivery) = crate::region_scripts::start_chat_with_parked_delivery(&region);
        let _release = ReleaseGate(Arc::clone(&delivery.gate));
        let stop = RegionStop::new(
            Uuid::nil(),
            "Abandoned Chat",
            Some(Arc::clone(&region)),
            simulation(),
            None,
            Some(chat),
            None,
            Duration::from_secs(30),
        );

        let first = tokio::spawn({
            let stop = stop.clone();
            async move { stop.stop().await }
        });
        // Wait for the close task to reach the join, which is the state an
        // abandonment leaves. The stop's own slot is not read here: the leg holds
        // it across the wait, so reading it would queue behind the very task this
        // test is about. The delivery thread's own flag is the observable.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while !delivery.stopped.load(Ordering::Acquire) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the first stop never reached the chat leg"
            );
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        assert!(
            !delivery.gate.load(Ordering::Acquire),
            "the test released the delivery thread before abandoning anything"
        );

        // Drop the caller's task inside the join, as a disconnect or a listener
        // shutdown does.
        first.abort();
        let Err(error) = first.await else {
            panic!(
                "the first stop ran to its last step instead of being cancelled, so \
                 nothing was abandoned and the test proves less than it claims"
            );
        };
        assert!(
            error.is_cancelled(),
            "the first stop's handle answered {error:?}, which is not a cancellation"
        );
        assert!(
            !stop.stopping(),
            "an abandoned stop left the guard set, so the retry below could not run"
        );

        // The close is still running, and this region still owns it. Its id is
        // what the retry below has to wait on.
        let slot = stop.parts.chat_join.lock().await;
        let Some(inherited) = slot.as_ref().map(tokio::task::JoinHandle::id) else {
            panic!("the abandoned stop left the chat close with no owner");
        };
        drop(slot);
        assert!(
            !door_closed(&region).await,
            "the abandoned stop reached the frame, so the chat leg was never cut short"
        );

        // The retry. The gate is still shut, so the close the first stop left
        // cannot finish and the retry's own wait crosses. What it waits on is the
        // inherited task: the handle in the slot afterwards carries the first
        // stop's id, and a retry that started a task of its own would have left a
        // second one there — which is the harm the slot exists to prevent, since
        // that second task blocks on the route's mutex the first task is still
        // holding and costs the region another blocking-pool thread per
        // abandoned-then-retried stop.
        //
        // The retry is the same handle with a shorter bound. This test needs a
        // first stop whose bound is long enough to abandon it inside the join and
        // a retry whose bound is short enough to cross, and the bound is the one
        // argument a caller picks when it builds the handle.
        let mut retry = stop.clone();
        retry.bound = Duration::from_millis(50);
        let answer = tokio::time::timeout(Duration::from_secs(30), retry.stop())
            .await
            .expect("the retry hung");
        assert_eq!(
            answer,
            StopAnswer::Stopped,
            "the retry was answered as already closing, so the abandoned stop was \
             not recoverable"
        );
        let slot = stop.parts.chat_join.lock().await;
        let joined = slot.as_ref().map(tokio::task::JoinHandle::id);
        drop(slot);
        assert_eq!(
            joined,
            Some(inherited),
            "the retry did not wait on the close the abandoned stop left"
        );
        assert!(
            door_closed(&region).await,
            "the retry did not reach the frame"
        );

        // The close the retry inherited is the one that ends the delivery thread,
        // and it is finished once that thread has.
        delivery.gate.store(true, Ordering::Release);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            let finished = stop
                .parts
                .chat_join
                .lock()
                .await
                .as_ref()
                .is_some_and(tokio::task::JoinHandle::is_finished);
            if finished {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the close the retry inherited never finished"
            );
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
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

    /// The runtime stop's seat is the process's writer and not its own, so the
    /// stop queues the batch `Backup(true)` collected and has no word in ending
    /// that writer. `Scene.Close` ends at `Backup(true)` (`Scene.cs` 1616): the
    /// process is still up and the scene's own heartbeat backups run until the
    /// shutdown, so a finish message here would close the queue the shutdown's
    /// own send is waiting on.
    ///
    /// No writer task runs. What is under test is what the stop puts on the
    /// queue and what it leaves for the shutdown, and the queue itself is the
    /// witness: one job, `finish` clear, and nothing behind it once the stop has
    /// answered — a second send would already be on the queue by then, since it
    /// runs inside `finish_object_backup` and not after it.
    #[tokio::test]
    async fn a_runtime_stop_queues_its_batch_and_leaves_the_writer_to_the_process() {
        let region = frame();
        assert!(ticking(&region).await, "the frame never started");

        // The process's queue, and the sender the process shutdown holds.
        let (tx, mut rx) = mpsc::channel::<ferroan_scene::QueuedBackup>(4);
        let stop = RegionStop::new(
            Uuid::nil(),
            "Shared Writer Region",
            Some(Arc::clone(&region)),
            simulation(),
            None,
            None,
            Some(BackupSink::Shared(tx.clone())),
            STOP_BOUND,
        );
        let running = tokio::spawn(async move { stop.stop().await });

        // The one job, answered the way `run_backup_writer` answers it so the
        // stop's own wait ends.
        let job = tokio::time::timeout(Duration::from_secs(30), rx.recv())
            .await
            .expect("the collected batch never reached the writer's queue")
            .expect("the queue closed before the batch arrived");
        if let Some(done) = job.done {
            let _ = done.send(Ok(()));
        }
        let answer = tokio::time::timeout(Duration::from_secs(30), running)
            .await
            .expect("the stop hung after its batch was queued")
            .expect("the stop's task panicked");
        assert_eq!(answer, StopAnswer::Stopped);
        assert!(
            door_closed(&region).await,
            "the stop did not reach the frame"
        );
        assert!(
            !job.finish,
            "a runtime stop sent the process's writer its finish message"
        );
        match rx.try_recv() {
            Err(mpsc::error::TryRecvError::Empty) => {}
            Err(other) => panic!("the queue refused the check: {other:?}"),
            Ok(_) => panic!("a runtime stop queued a second job on the process's writer"),
        }

        // The shutdown's seat is still live, so the message that ends the writer
        // is still accepted — which is what leaving the store running buys.
        let queued = tx
            .send(ferroan_scene::QueuedBackup {
                batch: ferroan_scene::BackupBatch::default(),
                land: None,
                removals: Vec::new(),
                done: None,
                finish: true,
            })
            .await;
        assert!(
            queued.is_ok(),
            "the runtime stop closed the process's backup queue"
        );
    }

    /// **A runtime stop queues the answer's removals ahead of its batch, and ends
    /// no writer with either.** Q224 gave the answer a removal list and opened its
    /// parcel list, so the stop's seat carries more than the one batch it used
    /// to, and the sequence it runs is [`send_answered_backup`]'s — the shutdown's
    /// own — because the queue a stop leaves behind is as little lossy as the one
    /// the shutdown writes.
    ///
    /// The witness is the queue's own order and the removals riding the first
    /// message. A stop that sent only the batch, which is what this function did
    /// while the answer carried one land slot, puts one message here and reddens
    /// it; so does one that sent the batch first, the order Q224's review FIX took
    /// out of the shutdown, because a store committed over a row its removal was
    /// refused is the state the next load reads back as the older parcel.
    ///
    /// No parcel store rides this answer: a stored parcel comes out of a land
    /// store, and the per-store loop is the shutdown's own code, shared now and
    /// witnessed by `main.rs`'s full-channel tests.
    #[tokio::test]
    async fn a_runtime_stop_queues_the_answers_removals_ahead_of_its_batch() {
        let removed = vec![Uuid::from_u128(0x2240), Uuid::from_u128(0x2241)];
        let deleted = vec![Uuid::from_u128(0x2242)];
        let (tx, rx) = mpsc::channel::<ferroan_scene::QueuedBackup>(4);
        // The queue is drained as the stop fills it and every message is answered
        // the way the writer answers it, so the stop's own acks end.
        let drained = tokio::spawn(async move {
            let mut rx = rx;
            let mut seen = Vec::new();
            while let Some(job) = rx.recv().await {
                seen.push((
                    job.removals,
                    job.batch.delete,
                    job.land.is_some(),
                    job.finish,
                ));
                if let Some(done) = job.done {
                    let _ = done.send(Ok(()));
                }
            }
            seen
        });
        let queued = send_collected_backup(
            &tx,
            Some(ferroan_scene::ForcedBackupAnswer {
                batch: ferroan_scene::BackupBatch {
                    save: Vec::new(),
                    delete: deleted.clone(),
                },
                land: Vec::new(),
                removals: removed.clone(),
            }),
            None,
        )
        .await;
        assert!(queued.is_ok(), "{queued:?}");
        drop(tx);
        assert_eq!(
            drained.await.expect("the drain task panicked"),
            vec![
                (removed, Vec::new(), false, false),
                (Vec::new(), deleted, false, false),
            ],
            "the removals ride one message ahead of the batch and neither ends the writer"
        );

        // An uncollected answer is not a failure and queues nothing: the frame has
        // already committed what it collected.
        let (tx, mut rx) = mpsc::channel::<ferroan_scene::QueuedBackup>(4);
        let queued = send_collected_backup(&tx, None, None).await;
        assert!(queued.is_ok(), "{queued:?}");
        drop(tx);
        assert!(
            rx.recv().await.is_none(),
            "an uncollected answer queued a message"
        );
    }
}
