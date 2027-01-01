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
//   Source/OpenSim.Region.Framework/Scenes/SceneBase.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneManager.cs
//   Source/OpenSim.Server.RegionServer/OpenSimBase.cs
//   Source/OpenSim.Region.CoreModules/World/Region/RestartModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Starting a region again in the same process (Q819).
//!
//! `ferroan-region`'s `serve` is one linear pipeline of ten stages called once,
//! and the process leaves when it returns. This module is the groundwork that
//! lets the binary call it a second time: [`RegionEnd`] says why a start ended,
//! [`run_starts`] is the loop, [`arm`] and [`request`] are the door a restart
//! caller reaches, and [`prepare`] clears what the process keeps between the two
//! starts.
//!
//! The design is the pin's, with one difference recorded below. At Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` a restart is
//! `Scene.RestartNow()` (`Source/OpenSim.Region.Framework/Scenes/Scene.cs`
//! 1498–1515), which honours `[Startup] InworldRestartShutsDown` by running the
//! console's `shutdown` command instead, and otherwise logs
//! `"[REGION]: Restarting region {Name}"`, calls `Close()` (1512) and then
//! `base.Restart()` (1514). `SceneBase.Restart()` (`SceneBase.cs` 609–612)
//! raises `OnRestart`, `SceneManager.HandleRestart` (`SceneManager.cs` 168–184)
//! drops the scene from `m_localScenes` and raises `OnRestartSim`, and
//! `OpenSimBase.HandleRestartRegion` (`Source/OpenSim.Server.RegionServer/`
//! `OpenSimBase.cs` 837–847) — wired at 377 — logs the signal and calls
//! `CreateRegion(whichRegion, true, out scene)` followed by `scene.Start()`
//! (845–846). So the pin stops the old scene completely and builds a new one in
//! the same process, which is the shape this module copies.
//!
//! The difference is where the answer to the caller goes. The pin's restart is
//! asynchronous: `RestartModule.SetTimer` (`Source/OpenSim.Region.CoreModules/
//! World/Region/RestartModule.cs` 222–258) arms a `System.Timers.Timer` with
//! `AutoReset = false`, and it is the timer's `Elapsed` handler that calls
//! `RestartNow()`, so a delayed restart answers first and closes later. The
//! console's `restart <abort|delta seconds>` command (300–330, registered at
//! 78–88) works the same way. [`request`] keeps that shape: it answers at once,
//! returns whether the request reached the start now running, and the loop acts
//! afterwards. It has to. `Scene.Close()` deregisters from the grid and kicks
//! every root with `"The simulator is going down."` (Scene.cs 1581–1599), and
//! the region's three listeners are what carry a remote-admin reply, so a
//! request that stopped the region on the spot would drop its own answer.
//!
//! The pin does not re-read its configuration on a restart:
//! `OpenSimBase.SetupScene` (816–826) passes the process-level `Config` to
//! `CreateScene` (834), and `regionInfo.HttpPort` is the process's
//! `m_httpServerPort`, set once at 369 or 374 and copied per region at 429. This
//! module's loop re-reads the ini instead, because the row asks for it and
//! because a restart is the moment an operator expects an edit to take effect.
//! The divergence is recorded in [docs/found/Q819.md](../../../docs/found/Q819.md).
//!
//! # What a start leaves behind, and why each piece is right on a second one
//!
//! The row asks for each process-wide cell to be named with the reason it is
//! right on the second start. Every `static`, `OnceLock`, `LazyLock` and
//! `thread_local!` on the region's path is below; the ~60 `static X: Mutex<()>`
//! serialisation locks in the test modules are not, because they hold no region
//! state and are never reached in production. `ferroan-http`,
//! `ferroan-outbound`, `ferroan-db`, `ferroan-types`, `ferroan-protocol`,
//! `ferroan-format`, `ferroan-capture` and `ferroan-robust` have none. There is
//! no `#[global_allocator]`, no `static mut`, no `OnceCell` and no signal-handler
//! registration anywhere in the workspace, and no `std::process::exit` on the
//! region's path.
//!
//! Cleared between the two starts by [`prepare`]:
//!
//! - `crates/ferroan-diag/src/lib.rs` 109, `static STATE: OnceLock<Mutex<State>>`
//!   — the limit counters, the per-limit slots (their `last_log` rate-limit
//!   instants and their `high_water` marks), the 1000-line event ring and the
//!   snapshot closure. Nothing in the crate released it: the only `reset` was
//!   the test helper at 747. Left alone it would report both starts merged under
//!   one process with no boundary, keep a limit that was rate-limited at the end
//!   of the first start suppressed for the rest of `RATE_INTERVAL` (60 s) into
//!   the second, and render the first start's meters through its own snapshot
//!   closure for the whole of the restart window. `ferroan_diag::reset_run`
//!   clears all of it and keeps the identity's server, region, version and pin
//!   and the redactor, which belong to the process.
//!
//! Re-pointed by `ferroan_log::install`, which a second start calls again:
//!
//! - `crates/ferroan-log/src/lib.rs` — the one tracing registry. `tracing_core`
//!   has a single global default dispatcher slot and nothing can release it, so
//!   a second `install` opens its own hub and points the registry's slot at it
//!   instead of refusing. Everything per run travels with the hub — the daily
//!   file, the format, the level and its categories, the remote console and its
//!   command table, the OTLP exporter — so the console commands a start
//!   registers do not duplicate, because the second start's console state is a
//!   new one. The replaced hub's own `Guard` stops its console and takes its
//!   exporter when that start ends, and the hub goes when the swap takes the
//!   slot's reference off it — a step later than the guard, and load-bearing:
//!   every console-command registration site a configured region registers keeps
//!   an `Arc<TerrainFrame>` alive, six holding the clone itself and the five
//!   estate commands holding an `EstateConsole` clone that carries one, so the
//!   slot's reference is what keeps that frame alive past the `serve` that made
//!   it, and the swap is what releases it.
//!   [docs/found/Q819.md](../../../docs/found/Q819.md) carries that and the join
//!   it moves into the next start's `stage_config`, and the deadlock that join
//!   first ran under and the release of the lock that took it out of it.
//! - `crates/ferroan-log/src/otlp.rs` 531, `static WORKER: OnceLock<Sender>` —
//!   the one `ferroan-otlp-dns` resolver thread, and 46, `static LOOKUP_HELD:
//!   AtomicBool` — the one-lookup-at-a-time flag. Both exist only with
//!   `[Monitoring] OtlpEndpoint`. The flag is always `false` between runs,
//!   because the lookup guard clears it on drop, and the resolver thread is
//!   reused rather than duplicated: it is keyed by host name and holds no
//!   region state.
//!
//! Once per process by design, and right on a second start because they are
//! immutable, cached-success-only, or both:
//!
//! - `crates/ferroan-physics/src/native.rs` 349–368, `static INIT: OnceLock<bool>`
//!   — `JPH_Init`, deliberately never shut down so a later system can be created
//!   without racing the init flag. Right on a second start, with one trap named
//!   below.
//! - `crates/ferroan-physics/src/native.rs` 12170 and 12184 (`QUERY_PROCS`),
//!   12846 and 12896 (`CONTACT_PROCS`, `ACTIVATION_PROCS`), 14701 and 14696
//!   (`STEP_PROCS`), and `native/avatar.rs` 514 and 539
//!   (`CHARACTER_CONTACT_PROCS`) — joltc's five callback tables. joltc keeps one
//!   procs table for the whole process and each is installed under a `Once` with
//!   a `'static` address, so re-installing is a no-op and not a hazard. The
//!   per-scene state travels in each listener's `user_data`, not in the table.
//! - `crates/ferroan-physics/src/native.rs`, `static SYSTEMS: Mutex<()>`
//!   — serialises `JPH_PhysicsSystem_Create`, `_Destroy` and any `Update2` that
//!   can run a step listener, against joltc's unsynchronised system map: that
//!   map's listener dispatch reads through `UnorderedMap::operator[]`, which
//!   inserts a missing key. Load-bearing for a restart, because the physics
//!   thread is detached rather than joined (see the leak below).
//! - `crates/ferroan-scripting/src/zlib_deflate.rs` 249, `static TABLES` — the
//!   deflate Huffman tables, built once and immutable after.
//! - `crates/ferroan-scripting/src/executor.cpp` 530, `g_limit_report` — the
//!   shim's one limit-reporter code pointer, stored by
//!   `ferroan_executor_set_limit_report` from `executor.rs` 802 on every
//!   `Executor::open`. An idempotent store of a process-lifetime code pointer,
//!   so the second start stores the same value.
//! - `crates/ferroan-scene/src/llraw.rs` 214 and `wind_volumes.rs` 741,
//!   `crates/ferroan-region/src/experience_caps.rs` 1671 and
//!   `object_in.rs` 459, `crates/ferroan-llsd/src/lib.rs` 342 — cached parses
//!   and frozen nil values, all immutable after the first build. The one
//!   consequence is that `object_in.rs` 461's parse-failure error line fires on
//!   the first start only, because the `OnceLock` caches `None`.
//!
//! Per thread, so a second start's own threads start clean:
//!
//! - `crates/ferroan-physics/src/thread.rs` 90, `static OWNER: Cell<bool>` — the
//!   physics-thread flag. A new physics thread is a new thread with the flag
//!   clear until `enter_owner` runs.
//! - `crates/ferroan-scripting/src/scene.rs` 631 and 719,
//!   `executor.rs` 1767, 1771, 1773, 1777, 1784, 7722, 7740, `halcyon.rs` 2416
//!   and 2459, `executor.cpp` 2794 — the script bridge's
//!   context, accounting, OSSL gate and facts, the two throttle flags, the
//!   injectable clock, the in-flight count, the pause carried from
//!   `scene_arm` to `ferroan_scene_call`, the codec sleep and shout, and D181's
//!   scene-arena registry. Every one is a `thread_local!` or a C++
//!   `thread_local` installed per drive or per thread start, and a second
//!   start's script thread installs its own. The crate's one other candidate,
//!   `crates/ferroan-scripting/src/thread.rs` 6488's `COUNT_SOURCE`, is not
//!   listed because it is behind `#[cfg(test)]` and no production build has it.
//!
//! Counters that continue rather than restart, recorded because the ids are
//! observable and nothing depends on their value:
//!
//! - `crates/ferroan-scene/src/payloads.rs` 127, `OBJECT_ANIMATION_SEQUENCE` —
//!   `SceneObjectPart.m_animationSequenceNumber`; the second start keeps
//!   counting, which is what a monotonic id is for.
//! - `crates/ferroan-physics/src/native/avatar.rs` 4646, `NEXT_CHARACTER_ID` —
//!   Jolt's `CharacterID` counter; the second start's characters continue from
//!   the first start's last id instead of restarting at 1. The ids are opaque
//!   handles into the per-scene table, so nothing breaks, and the only value a
//!   restart can skip is `INVALID_CHARACTER_ID`.
//!
//! Clocks whose epoch is the process's first, so the second start reads them as
//! though the process had been up since the first start began:
//!
//! - `crates/ferroan-scene/src/motion.rs` 191, `static EPOCH: OnceLock<Instant>`,
//!   first set at `frame/scene_open.rs` 485. Every `clock_ms` reading of the
//!   second start is offset by the whole of the first. Most consumers compare
//!   two readings inside one run, so this is benign there; the values that cross
//!   a run boundary are the access-list transaction stamps
//!   (`frame.rs` 17795 into `parcels/access.rs` 349) and the frame-health stamps
//!   whose non-zero property `frame.rs` 45755–45759 reasons about. **Not
//!   cleared by [`prepare`]**: releasing it needs a cell `OnceLock` is not, and
//!   the change belongs with the measurement of what reads it. Recorded here so
//!   the next reader does not take it for covered.
//! - `crates/ferroan-scene/src/map_refresh.rs` 254 — the map-regen cooldown. A
//!   cooldown compares two readings' difference, so after a restart every map
//!   looks already cooled and a viewer can regen at once.
//! - `crates/ferroan-scripting/src/functions/formatstrings.rs` 557 — the
//!   `iwFormatString` throttle, which only compares differences, so the second
//!   start's first calls are unthrottled.
//!
//! The script runtime's clock is the exception and is right:
//! `crates/ferroan-scripting/src/runtime.rs` 213's `SharedClock` holds its epoch
//! per instance, so the second start's `llGetStartTime` and `llGetTime` restart
//! from their own instant, matching the pin's `Scene.Start()` stamping
//! `m_unixStartTime` (Scene.cs 1657) on the new scene.
//!
//! # What is not cleared, and what a restart cannot undo
//!
//! - **The physics thread is detached, not joined.** `Physics::drop`
//!   (`crates/ferroan-physics/src/thread.rs` 2245–2252) sets the stop flag,
//!   pokes and drops the handle without joining; the joining `Physics::stop`
//!   (733–739) has no production caller. `frame/run.rs` 301–303 says so at the
//!   one place that starts it. The worker ends on its own — the flag it watches
//!   is set — but not before, so a thread count taken immediately after a stop
//!   can still see it. The leak test at
//!   `crates/ferroan-region/tests/restart_loop.rs` waits for the count
//!   to settle within a bound rather than asserting it is already at baseline,
//!   and the bound is the claim.
//! - **A first start whose `JPH_Init` returned false can never recover.**
//!   `native.rs` 347–348 and 363–367 cache the false and state that a second
//!   call is not a retry, so every frame of every later start in the process
//!   answers `NativeError::Init`. Restarting in-process does not repair a broken
//!   native foundation; the process has to leave.
//! - **A panic inside a Jolt contact callback ends the process.**
//!   `native.rs` 13059 and 13087 call `std::process::abort` when the
//!   `catch_unwind` around the scene report fails, because unwinding through a
//!   Jolt callback is undefined. No restart design can catch and continue
//!   through those.
//! - **The redaction list is bounded and a stranded secret stays stranded.**
//!   `crates/ferroan-log/src/redact.rs` 53, `static SECRETS: Mutex<Vec<Entry>>`,
//!   capped at 488 (30) and refcounted by `holders`; a login session's four
//!   secrets are released when its `SessionSecrets` drops (96). A stop whose
//!   logout drain did not complete leaves its sessions' secrets in the list for
//!   the process's life, and a second start that then logs in enough agents hits
//!   `refuse(REDACT_SECRETS, …)` at 116–125, after which new session ids,
//!   circuit codes and capability seed paths stop being redacted from log lines.
//!   That is a credentials leak on restart and not a cosmetic one, so the loop
//!   does not restart after a stop whose drain did not complete: a restart is
//!   only signalled where `stage_circuits` answered `Ok`. `ferroan_log::secret_count`
//!   reads the list, which is what makes the claim checkable.
//! - **Two production aborts and no clean exit path.** `fn main` and `fn run`
//!   only return; there is no `std::process::exit` and no `libc::exit` on the
//!   region's path, so the loop's only way out is a return.
//!
//! # What this module does not do
//!
//! It does not decide when a restart happens and it carries no body of its own:
//! the two rows that ask are P5.75c (Q692) and P4.G15.2 (Q518), and the delays,
//! the notices and the script function are theirs. Q692's has landed — the
//! binary spawns one lifecycle worker, an admin restart schedules into it, and
//! the worker's deadline arm calls [`request`] here — so
//! [`RegionEnd::Restart`] is reached from a production path and not only from a
//! test. Q518's has not, and this door has one caller and not two.

use std::future::Future;
use std::sync::{Mutex, OnceLock};

use tokio::sync::watch;

/// Why a start of the region ended.
///
/// The two answers are the pin's two: `Scene.RestartNow()` either runs the
/// console's `shutdown` command when `[Startup] InworldRestartShutsDown` is set
/// (Scene.cs 1500–1508) or closes the scene and builds another one (1512–1514).
/// The binary loops on [`RegionEnd::Restart`] and leaves on
/// [`RegionEnd::ShutDown`], on an error from any start, and on an error from a
/// stop — a stop that did not complete is not a region that ended cleanly, and
/// starting again over one is how a leak becomes two leaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionEnd {
    /// The region ended and the process leaves with it.
    ShutDown,
    /// The region ended and the binary must start it again. The stop this start
    /// ran completed, so nothing of it is left.
    Restart,
}

/// The region binary's restart loop.
///
/// `start` is one whole start: it reads the configuration, runs the ten stages
/// and runs the stop. The loop runs a start and runs it again when that start
/// answered [`RegionEnd::Restart`], and leaves on anything else — the first
/// `ShutDown`, or the first error, from whichever start produced it. An error on
/// the second start therefore ends the process the way an error on the first
/// does: the same message and the same exit code, because the loop returns it
/// unchanged and `main` prints it and returns `ExitCode::FAILURE`.
///
/// The start is a parameter and not a call to `serve` so that a test can drive
/// the loop with a start of its own: the loop's own body is what this function
/// owns, and the leak test drives twenty of these generations over real
/// per-start resources.
///
/// The loop clears nothing, and [`prepare`] is the start's and not the loop's.
/// What [`prepare`] clears is one process-global cell, so a loop that cleared it
/// would wipe a readout another start in the same process was measuring: a grep
/// for `ferroan_diag::metrics()` under `crates/ferroan-region/src` finds 80
/// reads across 25 files, and a clear landing between one of those reads and
/// the operation it counts turns the count level. The binary's start calls
/// [`prepare`] as its first statement instead, which is the same point in the
/// sequence — after the start that ended and before the one that begins — and
/// `the_loop_leaves_the_readout_alone` is the witness.
pub async fn run_starts<F, Fut, E>(mut start: F) -> Result<RegionEnd, E>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<RegionEnd, E>>,
{
    loop {
        match start().await? {
            RegionEnd::ShutDown => return Ok(RegionEnd::ShutDown),
            RegionEnd::Restart => {}
        }
    }
}

/// Clear what the process keeps from the start that just ended.
///
/// The region binary's start calls this as its first statement, and the loop
/// does not: [`run_starts`] records why the clear is not the loop's to make.
/// Clearing at the top of the first start costs nothing, because nothing before
/// the loop installs any of what this clears, and `serve` writes the identity,
/// the configuration line and the snapshot again right after.
pub fn prepare() {
    ferroan_diag::reset_run();
}

/// The restart request the process holds, armed by the start now running.
///
/// A `watch` and not a `Notify`: the request is level-triggered, so a caller
/// that asks while no start is armed and a caller that asks twice are both
/// answered by the state and not by a permit that may or may not still stand.
static REQUEST: OnceLock<Mutex<Option<watch::Sender<bool>>>> = OnceLock::new();

fn request_sender() -> &'static Mutex<Option<watch::Sender<bool>>> {
    REQUEST.get_or_init(|| Mutex::new(None))
}

/// Arm the restart request for the start now running, and hand back its read end.
///
/// `serve` calls this at its top and hands the receiver to the stage that waits
/// on the region, so every start watches a channel no earlier start could
/// have written to: a request that arrived while no start was armed is not
/// answered by the next one, because the next one arms a channel at `false`.
///
/// The read end is the receiver the waiting stage selects on. `changed` answers
/// when the sender sends, and an `Err` from it means the sender is gone, which
/// is a start that ended and not a request.
///
/// The waiting stage takes the receiver **by value**, so the read end is gone the
/// moment the wait returns and nothing has to remember to close it: from that
/// statement on [`request`] answers `false` because there is no receiver left to
/// send into, whatever the slot holds. [`disarm`] is then the readout's close and
/// not the answer's.
pub fn arm() -> watch::Receiver<bool> {
    let (sender, receiver) = watch::channel(false);
    // `into_inner` and not `if let Ok`, the shape `request`, `requested` and
    // `disarm` take beside it. An `arm` that skipped a poisoned lock would leave
    // the slot holding whatever the start before it left — nothing after a
    // `disarm`, or a sender whose own read end is gone — while `serve` went on to
    // wait on the receiver it was handed, so every later `request` would answer
    // `false` for the life of that start with nothing reported: a start with no
    // door at all. The install either happens or it is visible.
    let mut slot = request_sender()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    *slot = Some(sender);
    receiver
}

/// Ask the region now running to start again, and say whether it took the
/// request. Answers at once.
///
/// This is the door P5.75c (Q692)'s remote-admin method and P4.G15.2 (Q518)'s
/// `osRegionRestart` reach, and it answers before the region's listeners close,
/// which is the pin's own shape: `RestartModule.SetTimer` arms a timer whose
/// `Elapsed` handler is what calls `Scene.RestartNow()`
/// (`RestartModule.cs` 222–258), so the reply to the call goes out first.
///
/// `false` means nothing will start again: either no start was armed, which is
/// the state a region at the end of its last start is in, or the one that was
/// armed is no longer waiting for an end — its read end is gone, because the
/// wait for an end took it by value and dropped it when the wait returned, so
/// the send finds no receiver however full the slot is, and [`disarm`] has taken
/// the sender out of the slot as well. The structural half is the one that
/// matters: it does not depend on a statement somewhere in `serve` remembering to
/// run. The caller is the only place that can turn that into
/// an answer — the pin's equivalent is a console command on a process with no
/// scene, which answers "not found" — and it is why this returns rather than
/// dropping the request. A row that told a caller the region was restarting when
/// the request reached nothing would be a lie the caller cannot undo, and the two
/// states are indistinguishable from outside this slot.
pub fn request() -> bool {
    let armed = request_sender()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    match armed.as_ref() {
        // The send is unbounded and never blocks, so holding the slot across it
        // is one step against `arm` and `requested`, which take the same lock.
        Some(sender) => sender.send(true).is_ok(),
        None => false,
    }
}

/// Empty the slot for the start that is ending, so [`requested`] stops reading a
/// restart against a start that has already answered.
///
/// [`request`] does not need this any more. The wait for an end takes the
/// receiver by value, so the read end is gone before `stage_circuits` reaches
/// this call and a send answers `false` on its own, whatever the slot holds. What
/// still reads the slot is [`requested`], which reports the sender's own value
/// and would go on reporting `true` for a start that has already answered — for
/// the whole of the stop, which runs the deregistration, the three server joins
/// and the final backup and is bounded at 275 s on the drain path, and for the
/// life of the process when the answer was a shut down. The sender leaves the
/// slot here instead of standing until the next [`arm`] replaces it.
///
/// A start that fails before `stage_circuits` needs no call: `serve` drops its
/// receiver on the way out, and a send with no receiver left already answers
/// `false`.
///
/// What it gives up is a request that arrives while a start which took a request
/// is still stopping. That one answers `false` and the region does start again:
/// the first request already made the decision and a second caller cannot change
/// it, so `false` is the honest answer to "did you take this one".
pub fn disarm() {
    // `into_inner` and not `if let Ok`, the shape `request` and `requested` take
    // beside it: a disarm that skipped a poisoned lock would leave the door open
    // for the length of the stop, which is the window this closes.
    let mut slot = request_sender()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    *slot = None;
}

/// Whether a restart stands against the start now running.
///
/// A readout for a test and for a caller that wants to know before it asks, not
/// a gate: [`request`] does not consult it. It answers `false` once [`disarm`]
/// has emptied the slot, because what it reports is the state of the start now
/// running and there is no longer one waiting.
pub fn requested() -> bool {
    request_sender()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .as_ref()
        .is_some_and(|sender| *sender.borrow())
}

/// The gate every test in this crate that touches a process-global lifecycle
/// slot holds (Q692).
///
/// One gate and not one per module, because the slots are not independent: a
/// scheduled [`crate::region_lifecycle::Lifecycle::Restart`] fires
/// [`request`] below, so a test of the worker and a test of this loop read and
/// write the same two channels and either one running while the other does would
/// answer the other's assertion. Tests in different modules of one crate share a
/// process and therefore share these slots.
///
/// A `tokio` mutex and not `std`'s: the guard is held across awaits, and a `std`
/// guard across an await point blocks whichever runtime worker the executor parks
/// it on — the very thread the test's own `start` closure is about to need.
#[cfg(test)]
pub(crate) async fn test_gate() -> tokio::sync::MutexGuard<'static, ()> {
    static GATE: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    GATE.get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every test in this module reads and writes one process-global channel,
    /// and so does every test in [`crate::region_lifecycle`]; the two share
    /// [`test_gate`].
    async fn hold() -> tokio::sync::MutexGuard<'static, ()> {
        test_gate().await
    }

    /// The loop runs a start, runs it again on a restart, and leaves on a shut
    /// down. The generations it hands its start are 1, 2 and 3.
    #[tokio::test]
    async fn the_loop_runs_a_start_again_on_a_restart_and_leaves_on_a_shut_down() {
        let _hold = hold().await;
        let seen = std::sync::Arc::new(Mutex::new(0usize));
        let recorded = std::sync::Arc::clone(&seen);
        let end = run_starts(|| {
            let recorded = std::sync::Arc::clone(&recorded);
            async move {
                let generation = {
                    let mut guard = recorded.lock().unwrap_or_else(|p| p.into_inner());
                    *guard += 1;
                    *guard
                };
                if generation < 3 {
                    Ok::<RegionEnd, ()>(RegionEnd::Restart)
                } else {
                    Ok(RegionEnd::ShutDown)
                }
            }
        })
        .await
        .expect("the loop leaves on a shut down");
        assert_eq!(end, RegionEnd::ShutDown);
        assert_eq!(*seen.lock().unwrap_or_else(|p| p.into_inner()), 3);
    }

    /// One id's refusal count out of the registry, or zero while the registry
    /// holds no row for it yet. The registry is process-wide and every test in
    /// this binary shares it, so a caller compares two reads and not one value;
    /// `experience.rs`'s `limit_refusals` gives the same reason in the same words.
    fn refusal_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or(0)
    }

    /// The loop leaves the readout alone. [`prepare`] is the start's and not the
    /// loop's, and this is the witness for that: a refusal recorded before the
    /// loop is still counted after the loop has run three generations.
    ///
    /// The id is this test's own and no bound's, so it bounds nothing from
    /// outside and owes no row under `docs/limits/`, and it is unique so that no
    /// other test in the binary can move the count. This is red on the code it
    /// replaces, where the loop cleared the registry between the two generations
    /// and this crate's counter tests came back level with their own baseline:
    /// `cargo xtask check` reddened on three of them and the release profile on a
    /// different one of the same three, which is what a race on a process-global
    /// cell looks like and not a defect in any of the three.
    #[tokio::test]
    async fn the_loop_leaves_the_readout_alone() {
        let _hold = hold().await;
        const ID: &str = "test.loop-readout";
        let count = || refusal_count(&ferroan_diag::metrics(), ID);
        let before = count();
        ferroan_diag::refuse(ID, ferroan_diag::Kind::Hard, 8, 9, "the-loop-witness");
        let armed = count();
        assert_eq!(armed, before + 1, "the refusal was not counted: {ID}");

        let seen = std::sync::Arc::new(Mutex::new(0usize));
        let recorded = std::sync::Arc::clone(&seen);
        let end = run_starts(|| {
            let recorded = std::sync::Arc::clone(&recorded);
            async move {
                let generation = {
                    let mut guard = recorded.lock().unwrap_or_else(|p| p.into_inner());
                    *guard += 1;
                    *guard
                };
                if generation < 3 {
                    Ok::<RegionEnd, ()>(RegionEnd::Restart)
                } else {
                    Ok(RegionEnd::ShutDown)
                }
            }
        })
        .await
        .expect("the loop leaves on a shut down");
        assert_eq!(end, RegionEnd::ShutDown);
        assert_eq!(*seen.lock().unwrap_or_else(|p| p.into_inner()), 3);

        let after = count();
        assert_eq!(
            after, armed,
            "the loop cleared the readout: {ID} went from {armed} to {after}"
        );
    }

    /// An error from any start ends the loop, and the loop returns it
    /// unchanged: the second start's error is not swallowed by the first start's
    /// restart. This is what makes an error on the second start end the process
    /// with the second start's own message, the way the first one's does.
    #[tokio::test]
    async fn an_error_from_any_start_ends_the_loop_and_returns_unchanged() {
        let _hold = hold().await;
        let calls = std::sync::Arc::new(Mutex::new(0usize));
        let counted = std::sync::Arc::clone(&calls);
        let outcome: Result<RegionEnd, &'static str> = run_starts(|| {
            let counted = std::sync::Arc::clone(&counted);
            async move {
                {
                    let mut guard = counted.lock().unwrap_or_else(|p| p.into_inner());
                    *guard += 1;
                }
                if *counted.lock().unwrap_or_else(|p| p.into_inner()) == 1 {
                    Ok(RegionEnd::Restart)
                } else {
                    Err("the second start failed")
                }
            }
        })
        .await;
        assert_eq!(outcome, Err("the second start failed"));
        assert_eq!(*calls.lock().unwrap_or_else(|p| p.into_inner()), 2);
    }

    /// A request the start now running armed is the one its waiting stage sees,
    /// and a request made before any start was armed is not answered by the
    /// start that arms afterwards: each start watches a channel at `false`, so
    /// a restart cannot fire on a start that did not ask for it. A request that
    /// arrives after the start left its wait is told it reached nothing, while
    /// the read end is still alive and the channel still open.
    #[tokio::test]
    async fn a_request_answers_the_start_that_armed_it_and_no_other() {
        let _hold = hold().await;
        // Nothing is armed yet, so the request reaches nothing and says so. The
        // start that arms next watches a channel at `false`.
        assert!(
            !request(),
            "a request with no start armed says it reached nothing"
        );
        let mut receiver = arm();
        assert!(!requested(), "the armed channel starts at false");
        let waited =
            tokio::time::timeout(std::time::Duration::from_millis(50), receiver.changed()).await;
        assert!(
            waited.is_err(),
            "a request made before the arm was answered by the start that armed after it"
        );

        // The start now running is asked, and answers: `request` answered when
        // it sent, and the receiver sees the value.
        assert!(request(), "the start now running took the request");
        assert!(requested());
        receiver.changed().await.expect("the sender stands");
        assert!(*receiver.borrow());

        // A second request against the same start is still standing, because
        // the read end has not moved past it: the level is the request, not a
        // permit that one wait consumed.
        assert!(request());
        assert!(requested());

        // The start leaves its wait, which is where `stage_circuits` disarms, and
        // the door closes with it. The read end above is deliberately still alive
        // here: it stands in for `serve`'s own receiver, which is in scope through
        // the whole of `stage_shutdown`, and without the disarm the send below
        // succeeds on that live channel and tells the caller a start is coming
        // again when it is not. Dropping the receiver as well would prove nothing,
        // because a send with no receiver left answers `false` on its own.
        disarm();
        assert!(
            !request(),
            "a request after the start left its wait said the region was starting again"
        );
        assert!(
            !requested(),
            "the closed door still read a restart against a start that left its wait"
        );

        // The start that follows arms a channel of its own and the door is open
        // again for it, which is what makes the close above per-start and not
        // per-process.
        let mut next = arm();
        assert!(
            request(),
            "the start that armed after the disarm took the request"
        );
        next.changed().await.expect("the sender stands");
        assert!(*next.borrow());
    }

    /// A request after the start's read end is gone answers `false` on its own,
    /// with the sender still standing in the process-wide slot.
    ///
    /// This is the structural half of the close. The wait for an end takes the
    /// receiver by value, so the read end is gone the moment the wait returns and
    /// a later send fails however full the slot is: the false answer follows the
    /// start and not a statement in `serve` that has to remember to run.
    /// [`disarm`] remains for [`requested`], which reads the slot and not the
    /// channel.
    ///
    /// The sender is required to be in the slot below and not merely assumed,
    /// because without that reading this case could not tell a dropped receiver
    /// from an emptied slot: it would then pass on the very mutation it is meant
    /// to refuse, `request` answering from the slot alone.
    #[tokio::test]
    async fn a_request_after_the_read_end_is_gone_answers_false_with_the_sender_still_in_the_slot()
    {
        let _hold = hold().await;
        let receiver = arm();
        assert!(
            request(),
            "the armed start did not take the request before its read end went"
        );
        drop(receiver);
        assert!(
            request_sender()
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .is_some(),
            "the sender left the slot, so this case witnesses nothing about the \
             dropped receiver"
        );
        assert!(
            !request(),
            "a request after the start's read end was gone said the region was \
             starting again"
        );
        disarm();
    }

    /// A poisoned slot lock does not skip the install, the way `request`,
    /// `requested` and `disarm` already do not.
    ///
    /// An `arm` that dropped the lock silently would leave the slot holding
    /// whatever the start before it left — nothing after a `disarm`, or a sender
    /// whose own read end is gone — while `serve` went on to wait on the receiver
    /// it was handed, so every later `request` would answer `false` for the life
    /// of that start with nothing reported. The install either happens or it is
    /// visible; this is the witness that it happens.
    ///
    /// The poison is raised on a thread of its own under `catch_unwind`, the shape
    /// `script_http_door`'s `a_poisoned_module_lock_still_answers` takes, and the
    /// poison is then read back before the arm, so a case that failed to poison
    /// would report that instead of passing on a lock that was never poisoned.
    ///
    /// The slot is emptied first and read back empty before the arm, so the
    /// install assert cannot pass on a sender some other case left behind. That
    /// hole is not theoretical: with `arm` back to `if let Ok`, a leftover sender
    /// made `is_some()` true and the case reddened one assert later than the
    /// defect it names, which reports the install as sound while the door stays
    /// shut.
    #[tokio::test]
    async fn a_poisoned_slot_lock_does_not_skip_the_arm() {
        let _hold = hold().await;
        disarm();
        let slot: &'static Mutex<Option<watch::Sender<bool>>> = request_sender();
        let handle = std::thread::spawn(move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _guard = slot.lock().expect("the slot is fresh");
                // A panic under the guard poisons the mutex.
                panic!("poison");
            }));
        });
        let _ = handle.join();
        assert!(
            request_sender().lock().is_err(),
            "the slot was not poisoned, so this case witnesses nothing"
        );
        assert!(
            request_sender()
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .is_none(),
            "the slot was not empty before the arm, so the install assert below \
             witnesses nothing"
        );

        let mut receiver = arm();
        assert!(
            request_sender()
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .is_some(),
            "the arm skipped the install through the poisoned lock"
        );
        assert!(
            request(),
            "a start armed through a poisoned lock had no door"
        );
        receiver.changed().await.expect("the sender stands");
        assert!(
            *receiver.borrow(),
            "the request did not reach the channel the armed start waits on"
        );
        disarm();
    }
}
