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
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//   Source/OpenSim.Region.CoreModules/World/Region/RestartModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Server.RegionServer/OpenSimBase.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The delayed end of a region or of the process (Q692).
//!
//! P5.75c's two remote-admin methods are the only callers that ask a Ferroan
//! region to end before a viewer or an operator does. The pin answers both
//! immediately and performs the end later, out of a timer the request built:
//! `XmlRpcShutdownMethod` (`Source/OpenSim.ApplicationPlugins.RemoteController/
//! RemoteAdminPlugin.cs` 558–625 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`)
//! arms `new System.Timers.Timer(timeout)` at 614 with `AutoReset = false` and
//! an `Elapsed` handler that is one line, `m_application.Shutdown()` (627–630),
//! and sets `responseData["success"] = true` at 622 before it fires; the restart
//! path is the same shape one module further out, because
//! `RestartModule.ScheduleRestart` (`Source/OpenSim.Region.CoreModules/World/
//! Region/RestartModule.cs` 119–176) stops any countdown it holds and calls
//! `SetTimer`, whose `Elapsed` handler is what reaches `Scene.RestartNow()`
//! (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 1498–1515).
//! [`crate::region_restart`] records why the caller's answer has to go out
//! first: the region's own listeners carry the reply.
//!
//! This module is that later half, and it is three things.
//!
//! # One pending action, refused while one stands
//!
//! [`schedule`] holds at most one [`Lifecycle`] at a time and answers
//! [`Refusal::Busy`] when another stands, and it bounds the wait itself at
//! [`MAX_DELAY`] and answers [`Refusal::TooLong`] past it; each report goes
//! through [`ferroan_diag`] under its own limit id. The pin holds neither bound
//! and the two methods differ on the first: `ScheduleRestart` 121–125 stops the
//! countdown it already has and reschedules, so a second restart request
//! replaces the first, while the shutdown method builds a **second** timer
//! without stopping the first (614–620), so two delayed shutdowns fire and the
//! process gets two `Shutdown()` calls. A bound of one is what a row with a
//! deadline asks of the work that runs it — one long-lived bounded worker, and
//! a structured refusal rather than a second task per call — and both bounds
//! are recorded as divergences in
//! [docs/found/Q692.md](../../../docs/found/Q692.md).
//!
//! # One long-lived worker, not one task per call
//!
//! [`run`] is the worker's body. The binary spawns it once, for the life of the
//! process, and aborts it when the loop ends; nothing on a request's path
//! starts a task or a thread. It parks on the slot's own [`watch`] channel, so
//! an idle process holds one parked task and no timer, and it wakes on the
//! deadline it read out of the slot rather than on a permit that could be
//! spent.
//!
//! # The process-end door
//!
//! [`arm`], [`request`], [`requested`] and [`disarm`] are the door a delayed
//! process end reaches: [`Lifecycle::ShutDown`], and [`Lifecycle::RestartShutsDown`]
//! as well, which is the same end reached from the restart's own countdown. They
//! are [`crate::region_restart`]'s door in the same shape for the same reason:
//! level-triggered, armed by the start now running, and answered by state rather
//! than by a permit. The pin's
//! equivalent is `m_application.Shutdown()`, which
//! `OpenSimBase.Shutdown` (`Source/OpenSim.Server.RegionServer/OpenSimBase.cs`)
//! runs from the console's `shutdown` command and from `Scene.RestartNow`'s
//! `InworldRestartShutsDown` branch (Scene.cs 1503–1505). Ferroan's region has
//! no such call: `fn main` and `fn run` only return, and the loop's only way
//! out is the [`crate::region_restart::RegionEnd`] `serve` answers. So the door
//! is a second receiver for the one `select!` in `startup.rs` that waits for an
//! end, and `RegionEnd::ShutDown` is what the process leaves on.
//!
//! A restart that starts the region again is not here. `Lifecycle::Restart` fires
//! [`crate::region_restart::request`], the one door Q819 built, and this module
//! adds no second way to start a region again.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use ferroan_diag::{self, Kind, REGION_END_DELAY, REGION_LIFECYCLE_PENDING};
use tokio::sync::watch;
use tokio::time::Instant;

/// The longest wait either method may ask the process for.
///
/// One hour. The pin bounds nothing: `XmlRpcShutdownMethod` 575 hands whatever
/// `Int32.Parse` returns to `new System.Timers.Timer(timeout)` at 614, so the
/// largest wait it will arm is `Int32.MaxValue` milliseconds, a little under
/// twenty-five days, and `XmlRpcRestartMethod` 305–312 sums `alerts` entries
/// into a second count with no ceiling at all. A ceiling here refuses requests
/// the pin serves, which is a divergence and is recorded as one in
/// [docs/found/Q692.md](../../../docs/found/Q692.md); an hour is above the
/// restart's own default of thirty seconds (294) and the shutdown's two (568)
/// by two orders of magnitude, so the waits a viewer is told about still fit.
///
/// Both methods are bounded here and not in their bodies because the bodies
/// hold the request's own unit — seconds for the restart, milliseconds for the
/// shutdown — and one interval is the thing the process actually waits.
pub const MAX_DELAY: Duration = Duration::from_secs(3600);

/// The number of lifecycle actions the slot holds at once.
///
/// One, and not a queue: a second request while one stands is refused rather
/// than stacked behind the first, because the two the pin can hold are a
/// replacement and a duplicate and neither is a queue.
pub const PENDING_ACTIONS: u64 = 1;

/// What a scheduled action does, and which of the pin's two waits armed it.
///
/// Three variants and not two doors with an origin beside them, because the pin
/// holds two waits and the startup key moves only one of them. A restart's
/// countdown is `RestartModule`'s `m_CountdownTimer` (46), armed by
/// `ScheduleRestart` 119–176 and stopped by `AbortRestart` 285–298; the shutdown's
/// is built inside its own method at 614–620 and nothing else can reach it.
/// `[Startup] InworldRestartShutsDown` changes what the restart's countdown
/// *reaches* when it fires — `Scene.RestartNow` 1503–1505 runs the console's
/// `shutdown` instead of closing and rebuilding — and leaves whose countdown it
/// is alone. A slot keyed on the door alone therefore loses the operator's two
/// requests as one thing, and 331–337's cancel can no longer tell a restart it
/// may abort from an end it must not. The fourth combination, a shutdown request
/// reaching the region's own restart, the pin does not have and so is not a
/// variant here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    /// The region starts again in this process, through
    /// [`crate::region_restart`]'s door. `XmlRpcRestartMethod` 375–387's
    /// `ScheduleRestart` with `[Startup] InworldRestartShutsDown` unset, which is
    /// the shipped `RegionServerDefaults.ini` 185's own value.
    Restart,
    /// A restart that ends the process: the same countdown and the same request,
    /// with the startup key set, so `Scene.RestartNow` answers at 1503–1505 by
    /// running the console's `shutdown`. The wait is still the restart module's,
    /// which is why 331–337's cancel stops it and answers the pin's three members.
    RestartShutsDown,
    /// The process ends, armed by `XmlRpcShutdownMethod`'s own timer:
    /// `shutdownTimer_Elapsed`'s one line, `m_application.Shutdown()` (627–630).
    /// Built inside the method at 614–620, so the pin has no cancel for it at
    /// all and a restart's cancel must not drop one.
    ShutDown,
}

/// Why a scheduled action was refused.
///
/// Three reasons and not one message: the caller writes the method's own members
/// into the reply and the diagnostics carry the bound and the value that crossed
/// it, so what is left for the caller is which of the three it is answering. The
/// first two texts are not the pin's — the pin serves both requests — and the
/// third answers a state the pin's own code never reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The delay is longer than [`MAX_DELAY`].
    TooLong,
    /// A lifecycle action already stands, so this one would be a second.
    Busy,
    /// No worker holds a receiver on the slot, so nothing would ever fire this.
    ///
    /// A `watch` send answers `Err` only when every receiver has gone, and in
    /// production the one long-lived worker holds one for the process's life:
    /// `main` spawns it before `run_starts` and aborts it after. A failed send
    /// therefore means the process is already winding down, and answering the
    /// pin's `success` true for an action nothing holds would be a reply about
    /// a restart that cannot happen.
    NoWorker,
}

impl core::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooLong => write!(formatter, "the requested delay is too long"),
            Self::Busy => write!(formatter, "a region lifecycle action is already scheduled"),
            Self::NoWorker => write!(formatter, "no region lifecycle worker is waiting"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pending {
    kind: Lifecycle,
    /// The deadline, on the **runtime's** clock and not on `std`'s.
    ///
    /// [`run`] arms its wait with `tokio::time::timeout`, so the deadline and the
    /// wait have to be readings of one clock. A deadline taken from `std`'s and
    /// enforced by a timer on the runtime's is an interval measured against one
    /// monotonic clock and spent against another; on an unpaused runtime the two
    /// are the same reading and nothing changes, but under `tokio::time::pause`
    /// — which this module's own tests run under — `std`'s keeps going while the
    /// runtime's is moved by hand, and a deadline held on `std`'s is one no
    /// `advance` can reach.
    deadline: Instant,
}

/// The slot's write end, built on first use.
///
/// A `watch` and not a `Notify` or a `tokio::sync::Mutex` plus a condition: the
/// worker reads the state out of it, the slot is what [`schedule`] and
/// [`cancel`] refuse against, and one primitive carries the state for all
/// three. There is no `Option<Sender>` layer as [`crate::region_restart::arm`]
/// has, because this slot is not armed per start — the worker outlives every
/// start and the next start reads whatever stands in it.
///
/// The `watch` carries the state and not the test of it: [`SLOT_LOCK`] is what
/// makes a refuse-against-then-write one step, because `borrow` and `send` are
/// two calls and two threads.
fn scheduled() -> &'static watch::Sender<Option<Pending>> {
    static SCHEDULED: OnceLock<watch::Sender<Option<Pending>>> = OnceLock::new();
    SCHEDULED.get_or_init(|| watch::channel(None).0)
}

/// The critical section over the slot: held across a test of the slot and the
/// write that follows it, and across nothing else.
///
/// The listener serves every request on its own task over the binary's
/// multi-thread runtime, so two requests reach [`schedule`] on two threads at
/// once. `Sender::borrow` and `Sender::send` are separate calls with a window
/// between them: both threads read an empty slot, both write, and each is
/// answered `success` true while the second overwrites the first — so
/// `region.lifecycle-pending`, registered as one pending action, would not hold
/// under the concurrency the listener actually serves. The same window loses an
/// action the other way round: a [`cancel`] and a [`schedule`] interleaved
/// through it can leave the worker's own clear emptying the action that arrived
/// after the one it fired.
///
/// A lock and not `Sender::send_if_modified`, which does take the value's write
/// lock across its closure: that publishes the action before anything has asked
/// whether a receiver stands to fire it, and trading a bound this module
/// reports through a limit id for a [`Refusal::NoWorker`] answer that can no
/// longer be trusted would be the wrong trade. `send` keeps its own check.
///
/// Never held across an await: [`schedule`] and [`cancel`] are not async, and
/// the worker's arm below holds it across [`fire`], whose two callees are
/// unbounded sends that never block — the reason [`crate::region_restart::request`]
/// holds its own lock the same way. A poisoned lock is read rather than skipped,
/// for the reason [`END`] gives.
static SLOT_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn slot_lock() -> &'static Mutex<()> {
    SLOT_LOCK.get_or_init(|| Mutex::new(()))
}

/// Hold a delayed [`Lifecycle`], or report why the request was refused.
///
/// The two bounds are checked here and reported here, so a caller cannot take
/// one without the other. A delay over [`MAX_DELAY`] answers
/// [`Refusal::TooLong`] and reports `region.end-delay`; a second action while
/// one stands answers [`Refusal::Busy`] and reports `region.lifecycle-pending`.
/// The reports are the refusals' readouts and not answers of their own: the
/// caller writes the reply the pin's members ask for.
///
/// A zero delay fires on the worker's next poll, which is the pin's
/// `ScheduleRestart` 127–132 and `DoOneNotice` 180–185 path: `seconds == 0`
/// restarts at once rather than arming a timer. Only a restart reaches zero
/// here — the shutdown's own timer at an interval of zero is never armed, the
/// constructor at 614 throwing `ArgumentException` for it, and the shutdown body
/// refuses zero before it reaches this point.
pub fn schedule(kind: Lifecycle, delay: Duration) -> Result<(), Refusal> {
    let sender = scheduled();
    if delay > MAX_DELAY {
        ferroan_diag::refuse(
            REGION_END_DELAY,
            Kind::Hard,
            MAX_DELAY.as_millis() as u64,
            delay.as_millis() as u64,
            "remote-admin",
        );
        return Err(Refusal::TooLong);
    }
    // One step across the test and the write, so two requests on two threads
    // cannot both read an empty slot: see [`SLOT_LOCK`].
    let _section = slot_lock()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if sender.borrow().is_some() {
        ferroan_diag::refuse(
            REGION_LIFECYCLE_PENDING,
            Kind::Hard,
            PENDING_ACTIONS,
            PENDING_ACTIONS + 1,
            "remote-admin",
        );
        return Err(Refusal::Busy);
    }
    // The addition cannot overflow: `delay` passed the ceiling above, and
    // `Instant::now()` is the runtime clock's own monotonic reading — the one
    // [`run`]'s wait is armed from, and the one a test's `advance` moves.
    let deadline = Instant::now() + delay;
    if sender.send(Some(Pending { kind, deadline })).is_err() {
        // [`Refusal::NoWorker`]: nothing holds a receiver, so nothing would
        // fire. It carries no limit id because it is not a bound on anything
        // the request said — it is the state of the process.
        return Err(Refusal::NoWorker);
    }
    Ok(())
}

/// Drop a standing action of one kind, and say whether one stood and went.
///
/// `XmlRpcRestartMethod` 331–337's cancel path is this: `alerts` or
/// `milliseconds` of `-1` sets `cancel` at 300–303 and 319–322, and 333 calls
/// `AbortRestart` — which `RestartModule.AbortRestart` answers by stopping the
/// countdown timer (285–298) — then answers `success` true and `rebooting`
/// false and returns. The pin reaches for a module to cancel with; here the
/// slot is the module.
///
/// The kind is asked for and not read off the slot, because the pin holds two
/// waits and only one of them can be cancelled: the countdown `RestartModule`
/// keeps as `m_CountdownTimer` (46) and stops at 287, and the shutdown's own
/// `System.Timers.Timer`, which 614 builds inside the method body and no other
/// code can reach — the pin has no cancel for it at all. A cancel that dropped
/// a standing shutdown would therefore undo an end the operator asked for with
/// an unrelated restart, so the kind is half of the question and a mismatch
/// answers `false` with the slot untouched.
///
/// And the kind is the one a restart arms, not the door it reaches. The caller
/// reads `[Startup] InworldRestartShutsDown` once and names the same variant at
/// 331–337 and at 375–387, so with the key set a cancel drops the
/// [`Lifecycle::RestartShutsDown`] the restart scheduled and answers the pin's
/// three members over a process it has really stopped. A cancel that named only
/// [`Lifecycle::Restart`] would answer `success` true over an end that then
/// fired anyway, which is the reply's own lie and not a divergence in the wait.
///
/// A cancel that finds nothing answers `false` and changes nothing. The pin's
/// `AbortRestart` on a scene with no countdown does the same, its guard being
/// the timer at 287, and the method answers `success` true and `rebooting`
/// false either way (334–335) — but only where a module stands, because 331's
/// guard lets a cancel on a scene with no `IRestartModule` fall through to the
/// scheduling below it. Ferroan's door is always attached, so it answers either
/// way.
pub fn cancel(what: Lifecycle) -> bool {
    let sender = scheduled();
    // The same step as [`schedule`]'s, and for the same reason: a cancel read
    // against the slot and a schedule writing to it are two threads, and the
    // cancel's send landing after the schedule's would empty the action that
    // had just been answered `success` true. See [`SLOT_LOCK`].
    let _section = slot_lock()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if !sender.borrow().is_some_and(|pending| pending.kind == what) {
        return false;
    }
    // A send that fails means no receiver stands, so nothing was dropped and
    // the honest answer is the one a cancel with nothing to cancel gives.
    sender.send(None).is_ok()
}

/// What stands in the slot, as the kind and the time left on it.
///
/// A readout for a test and for a log line, not a gate: [`schedule`] refuses
/// against the slot's own value and does not consult this. The remaining time
/// is zero once the deadline has passed and before the worker has fired, which
/// is the window between the two.
pub fn pending() -> Option<(Lifecycle, Duration)> {
    (*scheduled().borrow()).map(|pending| {
        (
            pending.kind,
            pending.deadline.saturating_duration_since(Instant::now()),
        )
    })
}

/// Drop the standing action without firing it.
fn clear() {
    // [`run`] holds the slot's receiver for the life of the loop and calls this
    // from inside it, so the send cannot fail here.
    let _ = scheduled().send(None);
}

/// Fire a scheduled action against whatever the process is now holding.
///
/// A `false` from either door is honest and not an error: the start that was
/// running has left its wait for an end, so the request reaches nothing and the
/// reply the caller already wrote is the only answer anyone gets. The pin has
/// the same window — a timer fires into a process whose scene is closing — and
/// logs nothing when it does.
fn fire(kind: Lifecycle) {
    let (what, reached) = match kind {
        Lifecycle::Restart => ("region restart", crate::region_restart::request()),
        // The key set, so `Scene.RestartNow` 1503–1505 would run the console's
        // `shutdown`: the same end a shutdown request arms, reached from the
        // restart's own countdown, and the same door.
        Lifecycle::RestartShutsDown => ("region shutdown", request()),
        Lifecycle::ShutDown => ("region shutdown", request()),
    };
    if reached {
        tracing::info!("ferroan-region: the scheduled {what} reached the start now running");
    } else {
        tracing::warn!(
            "ferroan-region: the scheduled {what} reached no start; the region is ending or has ended"
        );
    }
}

/// The one long-lived worker. The binary spawns it once and aborts it when the
/// loop ends.
///
/// It never returns while the process runs, so the caller holds a join handle
/// and aborts it; [`cancel`] and [`schedule`] are what change its state, and
/// the wait below re-reads the slot rather than trusting a permit. A deadline
/// that has already passed sleeps for zero and fires, which is the pin's timer
/// firing late rather than not at all.
pub async fn run() {
    let mut receiver = scheduled().subscribe();
    loop {
        let current = *receiver.borrow_and_update();
        let Some(pending) = current else {
            // A closed channel is this process's own sender going away, which
            // nothing does; an `Err` ends the worker rather than spinning on it.
            if receiver.changed().await.is_err() {
                return;
            }
            continue;
        };
        // A `timeout` and not a `select!`, and the difference is a fix rather
        // than a taste. Both arms can be ready at one poll: the deadline
        // passes at the same moment a [`cancel`] lands, or a later [`schedule`]
        // replaces the action. `select!` picks which branch to check first at
        // random, so the deadline arm can win that window and fire an action
        // the operator cancelled out of the copy read above — and the clear
        // after it drops whatever replaced it, a request whose reply already
        // said `success` true, discarded without a word. `Timeout::poll` tries
        // the inner future first, so a change in that window wins, the loop
        // re-reads the slot, and the deadline fires only where nothing stood in
        // its way.
        //
        // The window is a production one and not a testable one. Two wakeups
        // coalesce into a single poll whenever the timer fires and the operator's
        // cancel lands in the same breath, and there a `select!` does choose at
        // random; no test in this module can build that state, because a paused
        // clock lands the sends before the jump and the elapsed timer is not
        // ready at the poll that follows. The round named for the window
        // witnesses the behaviour under this wait, and not the choice above.
        let delay = pending.deadline.saturating_duration_since(Instant::now());
        match tokio::time::timeout(delay, receiver.changed()).await {
            // The slot changed under the wait — a cancel, or a schedule that
            // replaced it. Re-read rather than assume: the loop's next pass
            // parks on whatever stands now.
            Ok(Ok(())) => {}
            // The sender went away, which nothing in the process does.
            Ok(Err(_)) => return,
            // The deadline elapsed. The slot is re-read under [`SLOT_LOCK`] and
            // not trusted from the copy above: a [`cancel`] landing in the same
            // poll as the timer has already emptied it, and firing and clearing
            // out of the copy would fire an action the operator cancelled and
            // then empty whatever a [`schedule`] put in its place. Test and
            // clear are one step, so neither can land between them.
            Err(_) => {
                let _section = slot_lock()
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                let stands: Option<Pending> = *scheduled().borrow();
                if stands == Some(pending) {
                    fire(pending.kind);
                    clear();
                }
            }
        }
    }
}

/// The process-end request the start now running holds, armed by that start.
///
/// The same `OnceLock<Mutex<Option<_>>>` shape and for the same reason
/// [`crate::region_restart::REQUEST`] has it: a request that arrives while no
/// start is armed must not be answered by the next one, and a poisoned lock has
/// to be read rather than skipped, because skipping it would leave the door
/// answering `false` for the life of the start with nothing reported.
static END: OnceLock<Mutex<Option<watch::Sender<bool>>>> = OnceLock::new();

fn end_sender() -> &'static Mutex<Option<watch::Sender<bool>>> {
    END.get_or_init(|| Mutex::new(None))
}

/// Arm the process-end request for the start now running, and hand back its
/// read end.
///
/// `serve` calls this beside [`crate::region_restart::arm`] and hands the
/// receiver to the stage that waits on the region, so the two doors are armed
/// and closed together.
pub fn arm() -> watch::Receiver<bool> {
    let (sender, receiver) = watch::channel(false);
    let mut slot = end_sender()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    *slot = Some(sender);
    receiver
}

/// Ask the process now running to end, and say whether it took the request.
///
/// This is what a scheduled [`Lifecycle::ShutDown`] reaches and what the pin's
/// `shutdownTimer_Elapsed` reaches by way of `m_application.Shutdown()` (627–
/// 630). It answers at once, before the region's listeners close, so the
/// caller's reply goes out first.
pub fn request() -> bool {
    let armed = end_sender()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    match armed.as_ref() {
        Some(sender) => sender.send(true).is_ok(),
        None => false,
    }
}

/// Empty the slot for the start that is ending, so [`requested`] stops reading
/// an end against a start that has already answered.
pub fn disarm() {
    let mut slot = end_sender()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    *slot = None;
}

/// Whether an end stands against the start now running.
pub fn requested() -> bool {
    end_sender()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .as_ref()
        .is_some_and(|sender| *sender.borrow())
}

/// The pieces of the process-global lifecycle state a round of tests has to
/// hold, and the two bounds' readouts.
///
/// `pub(crate)` and not private to `tests` because the admin bodies in
/// [`crate::remote_admin`] schedule through the same slot: their rounds spawn a
/// worker and abort it exactly as these do, and a second copy of the
/// wait-for-a-receiver loop would be a second answer to the same question.
#[cfg(test)]
pub(crate) mod support {
    use super::*;

    /// The gate a round of tests holds, and the cleanup it carries out with it.
    ///
    /// The pending-action slot, the end door, and — for a [`Lifecycle::Restart`] —
    /// the door [`crate::region_restart`] built are all process-global, and a
    /// scheduled [`Lifecycle::Restart`] fires that last one, so a round over the
    /// worker and a round over the restart loop read and write the same two
    /// channels. [`crate::region_restart::test_gate`] is the one gate the crate's
    /// tests hold, so this module, that one and the admin bodies' rounds never
    /// run at the same time and none answers another's assertion.
    ///
    /// The gate carries [`forget`] on its way out, because a round that panics
    /// between scheduling an action and [`stopped`] would otherwise leave it
    /// standing and the next round would be refused [`Refusal::Busy`] for a
    /// request it never made — a second failure hiding the first. The worker is
    /// not carried: taking one away is two awaits and `Drop` is not async, so an
    /// orphan outlives a panicked round. It finds an empty slot and parks, and
    /// [`worker`] waits for a rise in the receiver count rather than for a
    /// non-zero one, so the orphan and the round's own worker do not both read a
    /// schedule the round meant for one of them.
    pub(crate) struct Round(tokio::sync::MutexGuard<'static, ()>);

    impl Drop for Round {
        fn drop(&mut self) {
            forget();
            // Naming the guard is what releases the gate, and it happens after
            // the slot is empty so a panicked round leaves neither behind.
            let _gate = &self.0;
        }
    }

    pub(crate) async fn hold() -> Round {
        Round(crate::region_restart::test_gate().await)
    }

    /// How many times one limit id has been reported, read out of the
    /// diagnostics' own metrics text.
    ///
    /// A delta and not a total, because the counters are process-global and
    /// every test that crosses one of these ids holds the gate above: the delta
    /// is this test's crossings and nothing else's.
    pub(crate) fn reported(id: &str) -> u64 {
        let mut total = 0;
        for line in ferroan_diag::metrics().lines() {
            if !line.starts_with(&format!("ferroan_limit_hits_total{{limit=\"{id}\"")) {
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

    /// Start the one long-lived worker, as `main` does, and wait until it has
    /// taken the slot's receiver.
    ///
    /// The wait is not decoration. [`tokio::spawn`] only queues the task, and a
    /// `#[tokio::test]` runtime is current-thread, so a `schedule` on the next
    /// line runs before `run` has called `subscribe`. The channel's own initial
    /// receiver is a temporary that [`scheduled`] drops as it returns, so until
    /// the worker subscribes the receiver count is zero, `send` reports no
    /// receiver, and every round that needs a worker would read
    /// [`Refusal::NoWorker`] — the refusal this module tests separately, for the
    /// window `main` is in between its spawn and the worker's first poll.
    ///
    /// The count is read as a rise and not as a non-zero one, because a round
    /// that panicked before its [`stopped`] leaves an orphan holding a receiver:
    /// a wait for non-zero would hand back a handle whose task had not been
    /// polled yet, and the round would then schedule into a slot two workers
    /// were about to read.
    ///
    /// The bound is a wall clock and not a yield count, because a count bounds
    /// the spins and nothing bounds the wake. `yield_now` re-queues the waiter
    /// onto the thread already running it, so on a `multi_thread` runtime the
    /// loop can reach its count in microseconds while the worker sits in the
    /// global queue waiting for an idle thread to wake and steal it. Measured
    /// and not reasoned: on the yield count the barrier round
    /// `several_requests_at_once_take_one_slot_and_refuse_the_rest` went red
    /// seven times in ten under the overflow profile, every one of those runs
    /// finishing in 0.00 s, which is the spin exhausting itself and not the
    /// worker being slow. Sleeping between the readings parks the waiter, so
    /// the wake lands, and the same thousand readings then bound ten seconds as
    /// [`fired`] does beside them.
    pub(crate) async fn worker() -> tokio::task::JoinHandle<()> {
        let standing = scheduled().receiver_count();
        let handle = tokio::spawn(run());
        for _ in 0..1000 {
            if scheduled().receiver_count() > standing {
                return handle;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the worker never took a receiver on the pending-action slot");
    }

    /// Abort the worker, wait for it to be gone, and empty the slot.
    ///
    /// The witness is the join handle and not the slot's receiver count: awaiting
    /// a handle resolves once its task has been dropped, so the receiver has gone
    /// with it, while a count would never reach zero with an orphan from a
    /// panicked round still holding one. The assertion is the abort's own — a
    /// worker that had returned on its own would resolve `Ok`, and [`run`]
    /// returns only when the channel closes, which nothing in a test does.
    ///
    /// The slot is emptied afterwards and not left standing: an action scheduled
    /// and not yet fired outlives its worker, and the next round would read a
    /// busy slot rather than an empty one. [`forget`] and not [`cancel`], because
    /// the receiver this round just waited for is the one that has gone.
    pub(crate) async fn stopped(worker: tokio::task::JoinHandle<()>) {
        worker.abort();
        let outcome = worker.await;
        assert!(
            outcome.is_err(),
            "the worker returned on its own, so the slot's channel had closed"
        );
        forget();
    }

    /// Empty the slot whatever the receiver count, for a test's own cleanup.
    ///
    /// [`watch::Sender::send`] refuses when no receiver stands and leaves the
    /// stored value alone, so [`cancel`] — which answers `false` for "nothing to
    /// cancel" and is the honest answer once the worker is gone — cannot empty
    /// it. An action a test scheduled and then aborted its worker over would
    /// still stand, and the next test would be refused `Busy` for a request it
    /// never made. So the helper subscribes for the length of one call: the send
    /// then has a receiver to reach, the value is replaced with `None`, and the
    /// subscription drops with it.
    pub(crate) fn forget() {
        let keeper = scheduled().subscribe();
        let _ = scheduled().send(None);
        drop(keeper);
    }

    /// Wait for a scheduled action to reach the door it fires, bounded.
    ///
    /// Bounded and not a wait on the condition alone: an unbounded one turns a
    /// worker that never fires into a suite that hangs rather than a test that
    /// fails, and the deadline the worker reads is a wall-clock one on a host
    /// other lanes share.
    pub(crate) async fn fired(probe: impl Fn() -> bool, what: &str) {
        for _ in 0..1000 {
            if probe() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the scheduled {what} never arrived within ten seconds");
    }
}

#[cfg(test)]
mod tests {
    use super::support::*;
    use super::*;
    use crate::region_restart::{
        arm as restart_arm, disarm as restart_disarm, requested as restart_requested,
    };

    /// A delay past the ceiling is refused, reported under its own id, and
    /// leaves the slot empty.
    #[tokio::test]
    async fn a_delay_past_the_ceiling_is_refused_and_reported() {
        let _hold = hold().await;
        let before = reported(REGION_END_DELAY);
        let refused = schedule(Lifecycle::ShutDown, MAX_DELAY + Duration::from_millis(1));
        assert_eq!(
            refused,
            Err(Refusal::TooLong),
            "a delay one millisecond past the ceiling was not refused"
        );
        assert_eq!(
            reported(REGION_END_DELAY),
            before + 1,
            "the refusal left no readout behind, so a bound that cuts is invisible"
        );
        assert_eq!(
            pending(),
            None,
            "a refused delay stood in the slot, so the next request would be \
             refused as busy rather than as too long"
        );
    }

    /// The ceiling itself is not past itself, and a zero delay fires at once.
    #[tokio::test]
    async fn the_ceiling_is_accepted_and_a_zero_delay_fires_at_once() {
        let _hold = hold().await;
        let end = arm();
        let worker = worker().await;
        schedule(Lifecycle::ShutDown, MAX_DELAY)
            .expect("the ceiling is not past itself, and the worker holds a receiver");
        assert!(
            cancel(Lifecycle::ShutDown),
            "the ceiling's action did not stand, so the acceptance above was not \
             witnessed"
        );
        schedule(Lifecycle::ShutDown, Duration::ZERO).expect("a zero delay stands");
        fired(requested, "zero delay to fire").await;
        assert!(*end.borrow(), "the zero delay reached no start now running");
        stopped(worker).await;
        disarm();
    }

    /// A second action while one stands is refused under its own id and leaves
    /// the first untouched.
    #[tokio::test]
    async fn a_second_action_while_one_stands_is_refused_and_reported() {
        let _hold = hold().await;
        let worker = worker().await;
        let before = reported(REGION_LIFECYCLE_PENDING);
        schedule(Lifecycle::Restart, MAX_DELAY).expect("the first action stands");
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::Restart),
            "the first action did not stand"
        );
        assert_eq!(
            schedule(Lifecycle::ShutDown, Duration::ZERO),
            Err(Refusal::Busy),
            "a second action was stacked behind the first rather than refused"
        );
        assert_eq!(
            reported(REGION_LIFECYCLE_PENDING),
            before + 1,
            "the busy refusal left no readout behind"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::Restart),
            "the refusal moved or dropped the action that was already standing"
        );
        stopped(worker).await;
    }

    /// Several requests on several threads at once: exactly one takes the slot,
    /// and the rest are refused [`Refusal::Busy`] and reported.
    ///
    /// A sequential round cannot show that [`schedule`]'s test of the slot and
    /// its write are one step. The two threads disagree only inside the window
    /// between its `borrow` and its `send`, which is a few hundred
    /// nanoseconds, and one request after another never lands in it. So the
    /// round widens the chance and not the window: [`THREADS`] tasks released
    /// together by a barrier, over [`ROUNDS`] rounds, counting what each round
    /// admitted.
    ///
    /// What it witnesses is therefore statistical. With the critical section in
    /// place no round can admit two and the count is one by construction;
    /// without it a round admits two whenever the window is crossed, so a green
    /// here is the guard holding and not the race being absent.
    ///
    /// The delay is the ceiling and not zero, so the worker parks for an hour
    /// and fires nothing inside the round; the slot is emptied by hand between
    /// rounds, whatever kind won it, because a round that left one standing
    /// would refuse the next round's first request for a reason of its own.
    #[tokio::test(flavor = "multi_thread", worker_threads = 8)]
    async fn several_requests_at_once_take_one_slot_and_refuse_the_rest() {
        const THREADS: usize = 4;
        const ROUNDS: usize = 200;
        let _hold = hold().await;
        let worker = worker().await;
        let mut admitted = 0_usize;
        for round in 0..ROUNDS {
            let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(THREADS));
            let mut tasks = Vec::with_capacity(THREADS);
            for index in 0..THREADS {
                let barrier = std::sync::Arc::clone(&barrier);
                tasks.push(tokio::spawn(async move {
                    barrier.wait().await;
                    let kind = if index % 2 == 0 {
                        Lifecycle::Restart
                    } else {
                        Lifecycle::ShutDown
                    };
                    schedule(kind, MAX_DELAY)
                }));
            }
            let mut answers = Vec::with_capacity(THREADS);
            for task in tasks {
                answers.push(task.await.expect("a scheduling task panicked"));
            }
            let took = answers.iter().filter(|answer| answer.is_ok()).count();
            admitted += took;
            assert_eq!(
                took, 1,
                "round {round} admitted {took} of {THREADS} requests ({answers:?}): \
                 the slot's test and its write are not one step"
            );
            let stood = pending().map(|(kind, _)| kind);
            if let Some(kind) = stood {
                assert!(
                    cancel(kind),
                    "round {round} left a {kind:?} standing and the cancel did not take it"
                );
            }
        }
        assert_eq!(
            admitted, ROUNDS,
            "fewer rounds admitted an action than were run"
        );
        stopped(worker).await;
    }

    /// A cancel answers what stood and nothing else, and the kind is half of the
    /// question: the pin holds two waits and only its countdown can be stopped,
    /// so a restart cancel must not drop a pending shutdown.
    #[tokio::test]
    async fn a_cancel_answers_what_stood_and_nothing_else() {
        let _hold = hold().await;
        let worker = worker().await;
        assert!(
            !cancel(Lifecycle::ShutDown),
            "a cancel with nothing standing answered as though one had"
        );
        schedule(Lifecycle::Restart, MAX_DELAY).expect("the action stands");
        assert!(
            !cancel(Lifecycle::ShutDown),
            "a cancel for the other kind answered as though the standing action \
             were its own, so a restart cancel would drop a pending shutdown"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::Restart),
            "a cancel for the wrong kind moved or dropped what was standing"
        );
        assert!(
            cancel(Lifecycle::Restart),
            "a cancel with an action standing answered false"
        );
        assert_eq!(pending(), None, "the cancel left the action standing");
        assert!(
            !cancel(Lifecycle::Restart),
            "a second cancel answered as though one stood"
        );
        stopped(worker).await;
    }

    /// With no worker holding a receiver, a schedule refuses rather than
    /// answering the pin's `success` true for an action nothing will fire.
    ///
    /// This is the state every test that does not spawn a worker is in, and the
    /// one `main` is in for the moment between its spawn and the worker's first
    /// poll — so the assertion is reachable and not merely defensive.
    #[tokio::test]
    async fn a_schedule_with_no_worker_refuses_rather_than_claiming_an_end() {
        let _hold = hold().await;
        assert_eq!(
            schedule(Lifecycle::ShutDown, Duration::from_secs(1)),
            Err(Refusal::NoWorker),
            "a schedule with no worker to fire it answered ok"
        );
        assert_eq!(pending(), None, "the refused action stood in the slot");
        assert!(
            !cancel(Lifecycle::ShutDown),
            "a cancel after a refused schedule answered as though one stood"
        );
    }

    /// A scheduled shutdown reaches the end door the start now running holds,
    /// and the door's close is `disarm`.
    #[tokio::test]
    async fn the_worker_fires_a_shutdown_at_the_deadline() {
        let _hold = hold().await;
        let end = arm();
        let worker = worker().await;
        schedule(Lifecycle::ShutDown, Duration::from_millis(1)).expect("the action stands");
        fired(requested, "shutdown to fire").await;
        assert!(
            *end.borrow(),
            "the fired shutdown did not reach the receiver the start holds"
        );
        stopped(worker).await;
        disarm();
        assert!(
            !requested(),
            "the readout went on reporting an end against a start that has answered"
        );
    }

    /// A scheduled restart reaches the one door Q819 built, and not this
    /// module's: the row's rule is that a restart adds no second way to start a
    /// region again.
    #[tokio::test]
    async fn the_worker_fires_a_restart_at_the_door_q819_built() {
        let _hold = hold().await;
        let _restart = restart_arm();
        let worker = worker().await;
        schedule(Lifecycle::Restart, Duration::from_millis(1)).expect("the action stands");
        fired(restart_requested, "restart to fire").await;
        assert!(
            !requested(),
            "a restart also reached the process-end door, so the region would \
             end instead of starting again"
        );
        stopped(worker).await;
        restart_disarm();
        disarm();
    }

    /// A cancel before the deadline fires nothing, which is the pin's
    /// `AbortRestart` stopping the countdown timer.
    #[tokio::test]
    async fn a_cancel_before_the_deadline_fires_nothing() {
        let _hold = hold().await;
        let end = arm();
        let worker = worker().await;
        schedule(Lifecycle::ShutDown, Duration::from_secs(600)).expect("the action stands");
        assert!(
            cancel(Lifecycle::ShutDown),
            "the standing action could not be cancelled"
        );
        // Past the point a fired action would have been observable, and the
        // worker is still running: it re-read the slot and parked on an empty
        // one rather than firing what is no longer there.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!requested(), "a cancelled action fired anyway");
        assert_eq!(pending(), None, "the cancelled action stood again");
        assert!(
            !*end.borrow(),
            "the cancelled action reached the receiver the start holds"
        );
        stopped(worker).await;
        disarm();
    }

    /// A cancel and a deadline that have both landed by the time the worker next
    /// polls: the cancelled action must fire nothing, and the request that
    /// replaced it must survive.
    ///
    /// What this round witnesses is the behaviour and not the implementation
    /// behind it. It shows that under [`run`]'s wait a cancel in the window fires
    /// nothing and the replacement stands. It cannot show that the wait is the
    /// reason. The two arms of a `select!` are never ready together here: the
    /// sends land before the clock jumps, and at the worker's next poll the
    /// change arm is ready while the elapsed timer is not, so a `select!` put
    /// back where [`run`]'s wait is stayed green in every process this round ran,
    /// and the deadline arm won none of its ninety-five resolutions. The choice
    /// is argued from `Timeout::poll`'s source, which polls the inner future
    /// first.
    ///
    /// The clock is paused so the deadline is gone rather than waited for, and it
    /// has to be a reading of that same paused clock — `Pending::deadline` was a
    /// `std::time::Instant` at first, and a deadline on `std`'s is one no
    /// `advance` reaches. Each round has the worker read a minute and park on the
    /// wait, lands a cancel and a replacement with no poll between them — both
    /// sends are synchronous — and then advances the clock one second past the
    /// minute, so at the worker's next poll the deadline is a second gone and the
    /// slot has changed. One second past and not the minute exactly, because a
    /// deadline due at the instant the clock reads is a boundary and this one is
    /// not.
    ///
    /// Ten rounds and not one because one round is one pass, and the pass is
    /// where the copy is read: a worker that fired from the copy it read would
    /// empty the slot, and ten rounds are ten chances to see the slot emptied or
    /// drift between passes.
    #[tokio::test(start_paused = true)]
    async fn a_cancel_in_the_deadline_window_fires_nothing_and_keeps_the_replacement() {
        let _hold = hold().await;
        let _restart = restart_arm();
        let end = arm();
        let worker = worker().await;

        for round in 0..10 {
            // The minute stands and the worker has read it and parked: on a
            // current-thread runtime `yield_now` hands the queued task to the
            // scheduler, and `run`'s path from the wake to the park is one poll
            // with no await inside it.
            schedule(Lifecycle::Restart, Duration::from_secs(60)).expect("the minute stands");
            for _ in 0..2 {
                tokio::task::yield_now().await;
            }

            assert!(
                cancel(Lifecycle::Restart),
                "round {round}: the minute did not stand to be cancelled"
            );
            schedule(Lifecycle::ShutDown, Duration::from_secs(600))
                .expect("the slot was free once the minute was cancelled");
            // Sixty-one and not sixty: the minute's deadline is on this clock
            // now, so advancing by exactly the minute puts the deadline at the
            // instant the clock reads, and a deadline that is due rather than
            // gone is a boundary this test does not need to stand on.
            tokio::time::advance(Duration::from_secs(61)).await;
            // The advance moves the clock; these yields poll the worker against
            // it. Without them the assertions below would read a slot no worker
            // had yet touched and would pass whatever the worker did.
            for _ in 0..2 {
                tokio::task::yield_now().await;
            }

            // The cancelled restart reached no door, and the shutdown that
            // replaced it still stands with most of its ten minutes left. A
            // worker that fired from the copy it read would have cleared the
            // slot here, and `pending` would read `None`.
            assert!(
                !restart_requested(),
                "round {round}: a restart cancelled in the deadline window fired anyway"
            );
            let (kind, left) =
                pending().unwrap_or_else(|| panic!("round {round}: the window emptied the slot"));
            assert_eq!(kind, Lifecycle::ShutDown, "round {round}: the slot read");
            assert!(
                left > Duration::from_secs(500) && left <= Duration::from_secs(600),
                "round {round}: the replacement stands with {left:?} left"
            );
            assert!(
                !*end.borrow(),
                "round {round}: the cancelled action reached the receiver the start holds"
            );
            forget();
        }

        stopped(worker).await;
        restart_disarm();
        disarm();
    }

    /// `pending` reads the kind and the time left, which is what a log line and
    /// a test read and `schedule` does not gate on.
    #[tokio::test]
    async fn pending_reads_the_kind_and_the_time_left() {
        let _hold = hold().await;
        let worker = worker().await;
        schedule(Lifecycle::Restart, Duration::from_secs(60)).expect("the action stands");
        let (kind, left) = pending().expect("nothing stands in the slot");
        assert_eq!(kind, Lifecycle::Restart, "the slot read the wrong kind");
        assert!(
            left > Duration::from_secs(55) && left <= Duration::from_secs(60),
            "the time left read as {left:?}, which is not the minute asked for"
        );
        stopped(worker).await;
    }

    /// The end door is armed per start, answers a request while it is armed and
    /// nothing once it is closed.
    #[tokio::test]
    async fn the_end_door_is_armed_per_start_and_closed_by_disarm() {
        let _hold = hold().await;
        disarm();
        assert!(
            !requested(),
            "the readout reported an end before a start armed"
        );
        assert!(
            !request(),
            "a request with no start armed answered as though one had taken it"
        );
        let end = arm();
        assert!(
            request(),
            "a request against an armed start reached nothing"
        );
        assert!(requested(), "the readout did not report the request");
        assert!(*end.borrow(), "the start's own receiver did not see it");
        disarm();
        assert!(!requested(), "the readout went on reporting a closed door");
        assert!(
            !request(),
            "a request after the close reached a start that has answered"
        );
    }
}
