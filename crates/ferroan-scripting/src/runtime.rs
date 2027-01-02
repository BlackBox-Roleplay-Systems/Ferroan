// From HalcyonGrid/phlox (Source/Halcyon.Phlox/VM/RuntimeState.cs, commit e805a56).
// Licence: Apache License 2.0, see ThirdPartyLicenses/Phlox.txt and licenses/Phlox.txt.
// Modified 2026 by Legion Builds. This file was changed: it keeps TotalRuntime's
// formula in the pin's own float order and ResetRuntime's two assignments, and
// carries them as per-session marks that the script thread publishes and the
// region frame answers from, because the frame answers a run-time call while
// the thread that owns the session is blocked inside it. It is not the VM's
// state. Q841 widened it once more: the let-go marks the region frame sets and
// the script thread reads before a timeslice are kept here too, on the same
// pattern as the HTTP release hook below, though the pin keeps them in
// `PhloxEngine.m_LetGo` and they are still not the VM's state.
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite PhloxExecutionScheduler.cs 1-2 and 4-28. The full Halcyon terms are
// also in licenses/Halcyon.txt.
//
// This file is drawn from two sources and lists both. The Apache-2.0 provenance
// above is the one the marks are ported under. The BSD-3-Clause notice is for
// the one passage of C# text the file reproduces, the scheduler's own
// `m_PendingEnable` comment at PhloxExecutionScheduler.cs 135-137, quoted on
// `SharedRuntime::publish_pending_running`; Q509a added that quote and nothing
// else from that source, and the two licences are not interchangeable.
//
// Ported to Rust for Ferroan from
//   Source/InWorldz.Phlox/VM/RuntimeState.cs 139-151 (ProfilingMemory,
//     PeakMemoryUsed, SampleMemoryPeak), 284-302 (StartTimeOnSimulator,
//     OtherRuntime, TotalRuntime), 403 (Reset) and 565-569 (ResetRuntime)
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs 134-138 (the
//     `m_PendingEnable` comment `publish_pending_running` quotes)
//   Source/Phlox.ScriptEngine/PhloxEngine.cs 2291-2328 (GetTopObjectStats) and
//     Source/OpenSim.Region.ScriptEngine.YEngine/XMREngine.cs 2066-2100
//     (GetTopObjectStats), the two engine halves of
//     Source/OpenSim.Region.Framework/Interfaces/IScriptModule.cs 135 over
//     ScriptTopStatsData 36-41, which `object_script_stats` ports as the
//     report's per-root figures
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The script-time state behind the Time row's three script functions
//! (Q510, P4.G12.13): the per-session run-time marks the frame answers
//! `llGetTime`, `llResetTime` and `llGetAndResetTime` from, and the clock
//! they are measured on.
//!
//! The pin keeps each script's run time in its `RuntimeState`, on the
//! engine's one tick source (`RuntimeState.cs` 284-302 and 565-569 at
//! Pin10 7dbaf74dd6): `TotalRuntime` is `OtherRuntime +
//! ((Clock.GetLongTickCount() - StartTimeOnSimulator) / 1000.0f)`, and
//! `ResetRuntime` sets `OtherRuntime` to 0 and `StartTimeOnSimulator` to
//! the clock's reading now. A fresh script's state is built with the
//! start reading (`RuntimeState.cs` 403's `Reset()` in the constructor),
//! so the first read is exactly 0 on a clock that has not moved.
//!
//! The marks live here, in state both the script thread and the region
//! frame reach, because a scene call is answered by the frame while the
//! script thread that owns the session is blocked inside it (D181): the
//! frame cannot ask the thread for its state during the answer, so the
//! thread publishes the marks and the frame computes the answer from
//! them. The clock basis is shared for the same reason — the frame reads
//! the same frozen cell `ScriptThread::set_region_clock` writes (the pin's
//! `Clock.SetSourceForTesting`, the seam the recording freezes) and the
//! same epoch the thread's monotonic readings use, so a frozen recording
//! reads exactly and a live region reads the thread's own clock.
//!
//! Q494 (P4.G11.2, detected pose and touch geometry) publishes a second
//! per-session map through the same door, and for the same reason: the ten
//! `llDetected*` pose and touch-surface reads answer from the running
//! event's detect array (`LSLSystemAPI.cs` 5198's
//! `m_thisScript?.ScriptState?.RunningEvent?.DetectVars`), which lives on
//! the script thread with the posted queue and not with the scene. The
//! thread publishes the array where a drive hands an object event's head to
//! its handler and the frame answers the ten reads from it. The two maps
//! differ in one rule that matters: a mark's absence is the internal
//! mismatch [`SharedRuntime::runtime_s`] documents and the frame refuses,
//! while a detect array's absence is the pin's own `RunningEvent == null`
//! and the frame answers the invalid record
//! (`DetectVars`' out-of-range defaults, `detect.rs`).
//!
//! Q372's review FIX adds the one cell here that runs the other way: the
//! HTTP release hook the frame writes when it installs or removes the
//! request door, and the script thread's reset reads in `apply_reset`. The
//! pin's `OnScriptReset` releases the item's HTTP requests on its own
//! thread (`LSLSystemAPI.cs` 693, 807-838 at Pin10 `7dbaf74dd6`), and the
//! release has to run before the fresh `state_entry` can start a new
//! request — a queued note or a polled drain would both let a request the
//! reset did not see slip past, and the pin's `RemoveEvents` snapshots the
//! outstanding set at the reset itself.
//!
//! The map is bounded by the session bounds it mirrors: a mark goes in
//! where a session is admitted and comes out where the session comes out,
//! so it holds no more entries than the thread holds sessions, and those
//! are what `script.region-held` and `script.rezzed` bound
//! (docs/LIMITS.md). The map carries no bound of its own and adds no
//! limit id. The detect map is bounded the same way and by the post's own
//! record cap beside it: [`SharedRuntime::publish_detect`] runs only for a
//! live session's drive, [`SharedRuntime::forget`] and
//! [`SharedRuntime::clear`] retire its entries, and each entry holds at most
//! the `POST_DETECT_RECORDS` records one post admitted, the cap
//! `ScriptThread::post_object` checks before it copies.
//!
//! The retiring paths, named, because the claim above is only as good as
//! the list and "the derez" is not on it. A held (`SessionId::Item`) mark
//! is published at the region start's admission (`thread.rs` 3355) and
//! retired on every path that drops the session: the start's lane fault
//! (3412) and its first-drive fault (3478), a held drive's lane fault
//! (1482) and fault or kill (1520), a timer restart's fault (1664), and the
//! two clears that end the thread: `Command::Stop`'s own (3276) and the one
//! past the loop's closing brace (4161), which covers every other route the
//! loop leaves by breaking — the three breaks in the command select where the
//! channel ends. A frame therefore reads no stale session however the thread
//! ended, a panic unwinding through a drive being the one exception; what
//! such a thread leaves is bounded by the session bounds above, and the frame
//! reads a runtime only for a session that runtime's own thread published, so
//! no live script can read what a dead one left. The three in the held-drive
//! helpers each sit beside the `started.remove` that drops the session, and
//! the two in the start handler retire a mark published before the session
//! was kept (3457's insert comes after them), so there is no path that drops
//! a held session and leaves its mark.
//!
//! The list is complete, and Q841's review FIX is what made it so. Every path
//! that admits a script publishes the item's mark: the region start, the
//! document start and the restore alike, and the restore with no routing
//! included, which seats no host but still holds a session. A load the poster
//! has posted and the thread has not taken yet is recorded by the poster before
//! the command queue takes it, and a refused or failed load takes the record
//! back, so the mark is visible before the frame can let the item go rather
//! than only once the thread has run the load. [`Self::let_go`] reads this
//! record and keeps an id only when the item is admitted, which is what bounds
//! the retained set by the sessions the thread holds instead of by the
//! departures the frame has seen.
//!
//! A rezzed (`SessionId::Rez`) mark's whole life is the rez run that
//! publishes it: it goes in before the `state_entry` drive (3815) and comes
//! out when that drive returns, whatever it returned (3824), so a rezzed
//! script is never in the map while it is held. `Command::Derez` removes
//! the id from the rezzed set and nothing else (3853-3856), which is why it
//! retires no mark — there is none left to retire, and a region that rezzes
//! and derez's a thousand scripts leaves the map as empty as it started.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Instant;

use uuid::Uuid;

use crate::detect::DetectVars;
// The record the tests below build to publish; the production side of this
// module moves the array and never names one of its records.
#[cfg(test)]
use crate::detect::DetectRecord;
use crate::scene::SessionId;
use crate::thread::ScriptLifecycle;
// The frame's end of the pin's `PhloxUnloadRequest`: one item's end and the
// marking decision `SharedRuntime::let_go` answered for it, which both carriers
// of an end read — the batch's `finally` and the sweep's owed figure
// (`PhloxScriptLoader.cs` 277-279 and 437-441 at Pin10 `7dbaf74dd6`).
use crate::thread::ScriptUnload;

/// The frozen clock's "not frozen" value. [`SharedClock::now_ms`] reads
/// the cell's `u64::MAX` as no freeze; a freeze reading of exactly
/// `u64::MAX` is therefore not expressible, a millisecond count no test
/// or region reaches (the pin's own clock is milliseconds since boot).
const NOT_FROZEN: u64 = u64::MAX;

/// One session's run-time mark: the clock reading its run time started
/// at (`RuntimeState.StartTimeOnSimulator`), the seconds carried in
/// from earlier sessions (`RuntimeState.OtherRuntime`, which only a
/// state restore sets — Q802's restore publishes a fresh mark with these at
/// zero, and carrying the earlier sessions' seconds is P4.27b's host state,
/// D181), and the two per-script
/// figures Q772's four object-detail codes read behind it (the pin keeps
/// both on the same `ScriptState` the run time lives on,
/// `RuntimeState.cs` 347-352 and `MemInfo` beside it).
///
/// The two ride the mark's one lifecycle — the admission publishes them
/// with it and the session's end retires them with it — because the
/// accounting codes read exactly the sessions the run-time calls read: a
/// held session's script, keyed by the same [`SessionId`]. Splitting them
/// into a second map would publish and retire the same keys twice over
/// and let the two drift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RuntimeMark {
    start_ms: u64,
    other_s: f32,
    /// The pin's decaying per-slice execution time in milliseconds
    /// (`Interpreter._execMs`, `Interpreter.cs` 143-150): every completed
    /// drive folds its wall-clock elapsed in as `exec_ms * 0.9 + ms * 0.1`,
    /// the scheduler's slice-end write (`PhloxExecutionScheduler.cs`
    /// 1467-1471, the `m_SliceWatch` reading at the timeslice's close).
    /// Zero until a drive completes, so a script mid its first drive —
    /// the recording's solo asker, inside its own `state_entry` — reads
    /// the zero the pin's mid-slice read answers, and a script whose slice
    /// completed reads its decaying average (`Interpreter.GetExecutionTime`,
    /// 153).
    exec_ms: f64,
    /// The VM memory the script holds, the counter `ll.GetUsedMemory`
    /// reads (`executor.cpp` 12946-12951, `Script::getUsedMemory`), sampled
    /// live at every scene call the way the pin's `ScriptTotal` reads
    /// `ScriptState.MemInfo.MemoryUsed` at the call
    /// (`PhloxEngine.cs` 2278-2290). Zero until the session's first scene
    /// call samples it; a session that never makes a scene call keeps the
    /// zero, as an idle pin script's frame-charged memory reads once its
    /// `state_entry` frame has popped.
    memory_used: i32,
    /// `llScriptProfiler` with `PROFILE_SCRIPT_MEMORY` on
    /// (`RuntimeState.ProfilingMemory`, `RuntimeState.cs` 139-140 at Pin10
    /// `7dbaf74dd6`, serialized as tag 24). False on a fresh session, and
    /// the pin's `Reset` (410-447) and `StateChangePrep` (520-538) neither
    /// read nor write it, so a reset and a state change both leave a script
    /// profiling exactly as it left itself.
    profiling: bool,
    /// The high-water mark of the session's VM memory since profiling last
    /// started (`RuntimeState.PeakMemoryUsed`, `RuntimeState.cs` 142-144,
    /// tag 25): the pin's answer to `llGetSPMaxMemory`
    /// (`LSLSystemAPI.cs` 16974-16980). It only rises — `SampleMemoryPeak`
    /// (146-151) writes it when the reading above it is higher — except when
    /// `llScriptProfiler` turns profiling on from off, which resets it to
    /// the usage at that moment (`LSLSystemAPI.cs` 3151-3162). Zero until a
    /// script asks for profiling, so `llGetSPMaxMemory` before the first
    /// request answers 0.
    peak_memory: i32,
    /// The subscription mask the session's current state advertises (Q859):
    /// the engine's own current-state handler bits, narrowed by
    /// `executor::session_subscription_mask`'s one implication. The pin keeps
    /// the same figure per item on the part — `m_scriptEvents`, written by
    /// `SetScriptEvents(m_ItemID, GetStateEventFlags(stateCode))` at the reset
    /// (`XMRInstRun.cs` 888, state 0 before `state_entry` posts) and at every
    /// state change (`XMRInstBackend.cs` 609) — and ORs the values into the
    /// part's `AggregatedScriptEvents` (`SceneObjectPart.cs` 5451-5465).
    ///
    /// Zero on a fresh mark, so a session admitted and not yet driven reads as
    /// subscribing to nothing; the thread publishes the real mask where a
    /// session is kept, at every drive's start, and at every state change
    /// inside a drive — the last at the pin's own point, `StateChange` writing
    /// the new state's flags as it runs (`XMRInstBackend.cs` 609), so a script
    /// that changes state and then goes idle leaves the frame on the new word
    /// and not on the event's. The engine's mask moves
    /// inside a drive and its handle is not `Send`, so the frame never reads it
    /// itself — it reads what the thread published, as it does the queue depth.
    subscription: u64,
}

impl RuntimeMark {
    /// Fold one reading into the peak, the pin's `SampleMemoryPeak`
    /// (`RuntimeState.cs` 146-151): only while profiling, and only when the
    /// reading is higher than what is held, so the peak never falls.
    fn fold_peak(&mut self, used: i32) {
        if self.profiling && used > self.peak_memory {
            self.peak_memory = used;
        }
    }
    /// The pin's `TotalRuntime`: `OtherRuntime + ((now - start) / 1000.0f)`
    /// (`RuntimeState.cs` 296-301), in the pin's own float order — the
    /// millisecond difference converted to `f32`, divided by 1000.0f,
    /// added to `OtherRuntime`. A `now` behind the start wraps the way
    /// C#'s unchecked `UInt64` subtraction wraps, which is what the pin
    /// does with a clock moved backwards.
    fn total_runtime_s(&self, now_ms: u64) -> f32 {
        let delta_ms = now_ms.wrapping_sub(self.start_ms);
        self.other_s + (delta_ms as f32) / 1000.0
    }
}

/// The engine-side reading behind three of the four object-detail
/// accounting codes (Q772), summed over one group's LSL items: the held
/// sessions' count, their decaying execution time in seconds, and their
/// VM memory in use. The frame answers code 9 with [`ScriptTotals::running`],
/// code 12 with [`ScriptTotals::time_s`] and code 10001 with
/// [`ScriptTotals::memory_used`]; code 11's allowance is deliberately not
/// here — the pin reads it from the inventory loop, not from what the
/// engine holds, and [`SharedRuntime::script_totals`] records why.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScriptTotals {
    /// The items whose region-start session is held — Ferroan's reading
    /// of the pin's `RunningScriptCount` (`SceneObjectPartInventory.cs`
    /// 1875-1899: per LSL item, per engine that holds it and answers it
    /// running), one engine and one held session per item here.
    pub running: i32,
    /// The held sessions' execution time in seconds: each one's decaying
    /// average cast to the pin's float and accumulated into a float
    /// (`PhloxEngine.cs` 2221-2233), then divided by 1000.0f as the pin's
    /// `ScriptTotal` divides the group's sum (`LSLSystemAPI.cs` 11402).
    pub time_s: f32,
    /// The held sessions' VM memory in use, summed as the pin sums it
    /// (`PhloxEngine.cs` 2278-2290 over `MemInfo.MemoryUsed`).
    pub memory_used: i32,
}

/// One root's engine-side script figures, as the land-stat report's script
/// section reads them (Q742, P5.21): the pin's `ScriptTopStatsData`
/// (`Source/OpenSim.Region.Framework/Interfaces/IScriptModule.cs` 36-41 at
/// Pin10 `7dbaf74dd6`, whose three fields are `localID`, `time` and `memory`).
///
/// The two figures are the engine's own and not the object-detail codes'
/// reading, and the difference between them is the **unit**.
/// [`ScriptTotals::time_s`] is seconds because `LSLSystemAPI`'s `ScriptTotal`
/// divides the group's sum by 1000.0f (`LSLSystemAPI.cs` 11402); the land-stat
/// report writes the sum **undivided**, because
/// `EstateManagementModule.HandleLandStatRequest` passes the engine's own
/// figure straight to `LandStatReportItem.Score`
/// (`Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs`
/// 2072 at Pin10) and the engine's figure is already milliseconds —
/// `PhloxEngine.GetTopObjectStats` casts `st.ExecMs`
/// (`Source/Phlox.ScriptEngine/PhloxEngine.cs` 2304, over 2291-2328) and
/// `XMREngine.GetTopObjectStats` casts `instance.m_CPUTime`
/// (`Source/OpenSim.Region.ScriptEngine.YEngine/XMREngine.cs` 2076, over
/// 2066-2100), which the same file's own doc calls "a representative execution
/// time in milliseconds of all scripts in the link set" (2102-2107).
///
/// So one held session reads as seconds to the object-detail codes and as
/// milliseconds to this report, and [`Self::time_ms`] is the second. The two
/// servers' `Score` figures are therefore not equal by any arithmetic one side
/// can perform on the other's, and a comparison between them has to carry this
/// rule under a name rather than compare the numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectScriptStats {
    /// The group's root local id, the pin's `ScriptTopStatsData.localID`, which
    /// `ResolveRootLocalId` (`PhloxEngine.cs` 2331-2338) reads off a script's
    /// host part and which answers zero for a missing or deleted group.
    /// Ferroan's caller walks roots and offers no entry for one it does not
    /// hold, so no zero id is ever produced here.
    pub local_id: u32,
    /// The admitted scripts' execution time in **milliseconds**, summed in the
    /// pin's float order: each session's decaying average cast to `f32`
    /// (`PhloxEngine.cs` 2304, `XMREngine.cs` 2076) and accumulated into a
    /// `float`. This is the figure the report writes as `Score`.
    pub time_ms: f32,
    /// The admitted scripts' VM memory in use in bytes, summed with the
    /// unchecked `int` wrap the pin's accumulation carries
    /// (`PhloxEngine.cs` 2305 over `MemInfo.MemoryUsed`, an `int` at
    /// `MemoryInfo.cs` 29). This is the figure the report writes as `Bytes`.
    pub memory: i32,
}

/// The clock every run-time mark is measured on: the script thread's own
/// monotonic milliseconds since its epoch, or the frozen reading
/// [`ScriptThread::set_region_clock`](crate::ScriptThread::set_region_clock)
/// wrote — the pin's one tick source (`InWorldz.Phlox.Util.Clock`) and
/// its `SetSourceForTesting` seam, shared here so the frame answers a
/// run-time call on the same reading the thread's scheduler uses.
pub struct SharedClock {
    epoch: Instant,
    frozen: AtomicU64,
}

impl SharedClock {
    pub(crate) fn new(epoch: Instant) -> Self {
        Self {
            epoch,
            frozen: AtomicU64::new(NOT_FROZEN),
        }
    }

    /// The epoch the thread's monotonic readings count from. The lane's
    /// own clock shares it (`LaneClock::Monotonic`), as before the split.
    pub fn epoch(&self) -> Instant {
        self.epoch
    }

    /// The reading now: the frozen value when the cell holds one, else
    /// the thread's monotonic milliseconds since the epoch, saturated
    /// the way `region_clock` saturates.
    pub fn now_ms(&self) -> u64 {
        let frozen = self.frozen.load(Ordering::Acquire);
        if frozen == NOT_FROZEN {
            u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
        } else {
            frozen
        }
    }

    /// Freeze the clock at `now`, or lift the freeze with `None`.
    pub(crate) fn freeze(&self, now: Option<u64>) {
        self.frozen
            .store(now.unwrap_or(NOT_FROZEN), Ordering::Release);
    }
}

/// The HTTP release hook (Q372's review FIX): the region frame installs it
/// when it installs the request door, and the script thread's reset calls
/// it with the part's local id and the script's item — the pin's
/// `HttpRequestPlugin.RemoveEvents(m_localID, m_itemID, stopInCore: false)`
/// plus `StopHttpRequestsInCore` (`LSLSystemAPI.cs` 826, 829-836 at Pin10
/// `7dbaf74dd6`), which the pin runs on its scheduler thread inside
/// `OnScriptReset`. The two identities are the pin's core call's own.
pub type HttpReleaseHook = Arc<dyn Fn(u32, Uuid) + Send + Sync>;

/// The run-time marks and their clock, shared between the script thread
/// (which publishes a mark where a session is admitted and retires it
/// where the session ends) and the region frame (which answers the three
/// script-time calls from it, D181's answer path).
pub struct SharedRuntime {
    clock: SharedClock,
    marks: Mutex<HashMap<SessionId, RuntimeMark>>,
    /// The held sessions' posted-event depths (Q372), published by the
    /// script thread at each drive's start and read by the frame's
    /// `llHTTPRequest` handler inside the call the drive is running — the
    /// pin's `GetEventQueueFreeSpacePercentage` reads the scheduler's queue
    /// at the call (`PhloxEngine.cs` 235-243), and the frame cannot ask the
    /// blocked script thread for the figure, so the thread publishes it
    /// ahead of the call. The lifecycle is the marks' own: a fresh start
    /// replaces, a retire forgets, a stop clears.
    depths: Mutex<HashMap<SessionId, usize>>,
    detects: Mutex<HashMap<SessionId, Arc<DetectVars>>>,
    /// The HTTP release hook (Q372's review FIX): the frame writes it when
    /// it installs or removes the request door, and the script thread's
    /// reset reads it in `apply_reset` — the one cell here the frame writes
    /// and the thread reads, the wall clock's own shape. The hook runs on
    /// the script thread, where the pin runs its reset release, and the
    /// door's locks are short — the wire runs off both threads — so the
    /// pin's synchronous shape needs no command round trip.
    http_release: Mutex<Option<HttpReleaseHook>>,
    /// The adjust handoff the session's running damage event carries (Q474),
    /// published where a drive hands an `on_damage` or `final_damage` head to
    /// its handler and read by the handler's `llAdjustDamage`.
    damage: Mutex<HashMap<SessionId, DamageHandoff>>,
    /// The held sessions' lifecycles (Q509a), published by the script thread
    /// wherever the four figures behind [`ScriptLifecycle`] change and read by
    /// the frame's `llGetScriptState` and `llResetOtherScript` handlers inside
    /// the call a *second* script's drive is running. The other three maps
    /// here are keyed by the calling session and read by the call that session
    /// is making; this one is keyed by the session a scene call *names*, which
    /// is another script's, and the pin reads all four of its figures under one
    /// lock on the calling thread (`GetScriptRunning`
    /// `PhloxExecutionScheduler.cs` 924-939, `IsTerminated` 942-946 at Pin10
    /// `7dbaf74dd6`). The frame cannot ask the blocked thread for them, so the
    /// thread publishes them the way it publishes the marks (D181).
    lifecycles: Mutex<HashMap<SessionId, ScriptLifecycle>>,
    /// The items the region has let go and whose unload has not run yet
    /// (Q841): the pin's `PhloxEngine.m_LetGo` (`PhloxEngine.cs` 874 at
    /// Pin10 `7dbaf74dd6`), the one cell here the region frame writes and the
    /// script thread reads, on the `http_release` pattern above. It holds the
    /// pin's own shape — a count per item and not a set of ids — because a set
    /// cannot tell two departures of one item apart from one, and the pin's
    /// count can: `LetGo` raises the item's number by one (881) and
    /// `LetGoUnloaded` lowers it by one and removes the entry at zero
    /// (891-893), so an old unload leaves a replacement's departure standing
    /// where a set loses it. The count is what carries both of Q841's review
    /// findings, and the fourth round's ruling is that both close with the
    /// pin's number rather than with a second special case.
    ///
    /// [`LetGo::owed`] is the one figure the pin has no counterpart for, and it
    /// exists because Ferroan's post can be refused where the pin's cannot.
    /// `PhloxScriptLoader.PostUnloadRequest` never drops one (277 at Pin10), so
    /// every `LetGo` is answered by the `PerformUnload` that runs and lowers the
    /// count; Ferroan's frame thread also never waits, but its batch can come
    /// back `StatsError::Backlog`, and an end whose batch never reached the
    /// queue is owed to the retirement debt instead. So the count says how many
    /// ends of this item are outstanding and [`LetGo::owed`] says how many of
    /// those only a pass that reads the debt can answer, `Command::EndScripts`
    /// takes one off the count per named item and `retire_owed_scripts` takes off
    /// exactly the owed number it read — never an end whose batch is still queued,
    /// which is the over-take that cleared a replacement's departure in the
    /// fourth round's first finding.
    ///
    /// Nothing else touches the count. Not [`Self::forget`], not a failed load,
    /// not a new admission and not the last posting going: an end's own unload
    /// is what takes it off, and a failed replacement therefore leaves nothing
    /// behind because the end it was posted for still has its unload to run.
    /// That is also the pin's shape — `LetGoUnloaded` has exactly one caller in
    /// the engine, the `finally` of `PhloxScriptLoader.PerformUnload`
    /// (`PhloxScriptLoader.cs` 437-441 at Pin10 `7dbaf74dd6`), so a load that
    /// failed never moved `m_LetGo` on either side, and a reclaim beside it
    /// would be a third thing touching the count that the pin has no answer
    /// for.
    ///
    /// The map carries one entry per item and no figure bounds it, and the two
    /// halves of that have to be kept apart (Q841's fifth review's FIX 2).
    /// [`Self::let_go`] keeps an id only where the item is admitted or posted
    /// for admission ([`Self::posted`]), so a departure whose item was never
    /// admitted costs one read here and no entry — which is the growth Q841's
    /// review FIX A named, and it is a bound on what **raises** an entry. It is
    /// not a bound on how many **stand**: an entry outlives both the session and
    /// the posting, because nothing but an unload lowers the count, so a load the
    /// queue refused leaves its departure standing with neither behind it, and a
    /// queue that refuses every post grows the map with each distinct item that
    /// departs with a load still queued. What answers them is the debt the frame
    /// owes beside this cell (Q841's sixth review), and the ruling is why it is a
    /// debt and not a carrier: a carrier needs a slot of the command channel the
    /// frame's batch competes with, so a producer that keeps posting wins against
    /// it, and the review measured 512 failed loads and 512 refused attempts
    /// leaving 512 distinct ids standing. The debt costs no slot, the worker
    /// reads it at the top of every pass of its own and before it takes a
    /// command, and each pass answers every debt — so the map's standing length
    /// is bounded by posted loads plus held sessions, which is the bound
    /// `docs/limits/script.exit-pending.md` states. What no figure here bounds is
    /// the number standing while a pass cannot run, and no cap on the map can
    /// bound it either — a refused cap answers `false`, the end travels unmarked,
    /// and an item whose session is held and whose batch is refused too is then
    /// owed nothing and unknown to the pass, which is a script left running with
    /// its timers, its listens and its taken controls. The bound that would hold
    /// is on admission, and it belongs to the row that owns admission rather than
    /// to this cell.
    /// The per-item count is reported against [`MAX_LET_GO_OUTSTANDING`] as
    /// `script.let-go-queue`, a readout and not a bound: no end is dropped at it,
    /// it is per item and so says nothing about the number of items, and what its
    /// rising means is that the region is recording ends of one item faster than
    /// a pass answers them.
    retired: Mutex<HashMap<Uuid, LetGo>>,
    /// How many loads each item has posted and the script thread has not taken
    /// up yet (Q841's review FIX 1 and FIX 2), keyed by the item's UUID.
    ///
    /// [`PostedAdmission`] is the poster's end of this: it counts one in
    /// [`Self::admit_posted`] before the command queue takes the load and
    /// counts it out where the load's completion runs, so the count is the
    /// number of postings whose record is still to be settled. Two readers need
    /// it. [`Self::let_go`] keeps an item here as well as under
    /// [`Self::marks`], because a posted load for an item the thread already
    /// holds takes no mark of its own and would otherwise be let go with
    /// nothing owed to end it once the held session's cleanup retired the mark
    /// (FIX 2). And [`Self::un_admit_posted`] reads it on the last count-out to
    /// decide whether the standing mark is these postings' own placeholder and
    /// so reclaimable, which is the third and fourth self-review passes'
    /// question.
    ///
    /// It no longer decides anything about the let-go record. Q841's fourth
    /// round ruled that nothing but an unload touches that count, so
    /// [`Self::forget`] stopped reading this cell and the reclaim below it
    /// stopped retiring an entry: a failed replacement leaves nothing behind
    /// because the end it was posted for still has its unload to run, which is
    /// the pin's own shape (`PhloxScriptLoader.cs` 437-441 at Pin10
    /// `7dbaf74dd6`, the one caller of `LetGoUnloaded`). The two flags beside
    /// the count stay for the run-time marks and for those only.
    ///
    /// The count is a count and not a set because two posters can stand behind
    /// one item — a re-rez racing the previous start's refusal — and the first
    /// to drop must not read the second's absence as its own. The two flags
    /// beside it are what the reclaim then reads, and each of the two readings
    /// that leaves one out is a pass this row recorded: reading *which* poster
    /// recorded the mark left [`Self::marks`] one entry richer per such event
    /// with no session and no posting behind it (the third pass), and reading
    /// the admitted latch alone retired a live session's records for the poster
    /// that stood behind it and recorded nothing (the fourth).
    ///
    /// It carries no bound of its own and adds no limit id: an entry stands
    /// only between a poster's admission and that load's completion, and a
    /// completion runs where the worker takes the command up or where the
    /// queue drops the command and its guard with it, so the map never holds
    /// more items than the command queue and the mailbox hold commands
    /// (`COMMAND_QUEUE`, `MAILBOX` — `script.command-queue` and
    /// `script.thread-mailbox` in docs/LIMITS.md).
    posted: Mutex<HashMap<Uuid, PostedLoads>>,
    /// A retirement sweep the worker owes and has not run yet (Q841's sixth
    /// review): one atomic flag beside the record it is owed for, set by the
    /// frame thread where a post came back refused and read and cleared by the
    /// script thread at the top of every pass.
    ///
    /// The flag is the debt and the record is what it owes, and keeping them
    /// beside each other is the whole of the fix. The debt used to travel as a
    /// command — a public `ScriptThread::retire_marked` posting a
    /// `Command::RetireMarked`, both now gone rather than left beside this — and
    /// a command costs a slot of the same channel the frame's departure batch
    /// competes on, so a producer that keeps posting loads wins every time and
    /// the sweep is refused for as long as the queue stays full. The review
    /// measured that: 512 failed loads and 512 refused sweep attempts left 512
    /// distinct ids standing in `retired`, each with a count of one and no
    /// session and no posting behind it. A flag the worker reads needs no slot,
    /// so a full queue guarantees passes and each pass answers every debt.
    ///
    /// The one order the command route kept for free is given back here
    /// explicitly. A sweep posted as a command ran behind the loads already on
    /// the channel; this one runs ahead of them, and an end of an item whose
    /// load is still posted would then be taken off before the load installed
    /// the session it belongs to — the count gone, `has_let_go` false, and the
    /// object's script running its first slice with the region having let it go.
    /// So [`Self::take_retirement_sweep`]'s reader skips an item
    /// [`Self::posted_load_outstanding`] and re-arms this flag for it, and the
    /// load's own command brings the next pass. No wake is sent on that
    /// re-arm: the load is on the channel, so the worker is not blocked, and a
    /// wake here would spin the pass against an item that cannot be answered
    /// until its load settles.
    ///
    /// Bounded by nothing of its own and adding no limit id: one `bool`, raised
    /// where a post is refused and lowered by the pass that answers it.
    retire_owed: AtomicBool,
    /// The coalesced rouse the debt above sends, installed once where the thread
    /// is built and `None` on a runtime no thread was started for.
    ///
    /// A flag alone does not reach a worker blocked waiting for a command, so
    /// the setter rouses it the way the service lane rouses its loop
    /// (`LaneCore::rouse`, for the pin's `m_WorkArrived` at
    /// `PhloxExecutionScheduler.cs` 1116 at Pin10 `7dbaf74dd6`): best effort,
    /// and coalesced by the flag itself to **one rouse per false-to-true
    /// transition**. That is what keeps a producer from flooding the channel the
    /// way the uncoalesced sweep before this one did, and
    /// `a_deadline_sweep_does_not_crowd_out_a_reserved_command` in `thread.rs`
    /// goes red on the flood.
    ///
    /// The coalescing bounds the rate and **not the number standing**.
    /// [`Self::take_retirement_sweep`] clears the flag at the top of every pass,
    /// so a raise that lands while an earlier wake is still queued finds the
    /// flag false and sends a second, and two wakes can be buffered. The
    /// residue is a refusal and not a lost end. A wake is refused only on a full
    /// channel, a full channel means the worker is inside a command and not
    /// blocked, and the next pass reads the flag whatever brought it; and a
    /// reserved command that finds the channel one place short takes the
    /// `ScheduleError::Backlog` every refused post takes, which its caller
    /// answers. The wake is `Command::RetireWake`, which reserves no
    /// `script.command-queue` slot and is never refused on one.
    retire_wake: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Whether a held session's subscription word has moved since the frame last
    /// took the flag (Q932). [`Self::publish_subscription`] raises it where the
    /// word it writes is **different** from the one the mark already stands,
    /// [`Self::mark`] where it replaces a mark whose word was not zero, and
    /// [`Self::forget`] where it takes away a mark whose word was not zero. A
    /// publish that writes the word the mark already stands for moves nothing,
    /// and that is most of them: the thread publishes at every drive's start
    /// (`thread.rs` 4703) whether or not the session's declared handlers
    /// changed, so a flag raised on every publish would stand for a region with
    /// one running script and would tell the frame nothing.
    ///
    /// The frame takes it with [`Self::take_subscription_change`] on every pass
    /// and re-derives the contact-event subscription of every prim it has placed
    /// when the flag was up. It is a **change signal and not a payload**: it
    /// names no session and no mask, so the frame cannot ask which prim moved
    /// and re-derives all of them, which is the cheap half — the derivation
    /// reads flags and [`Self::subscription_mask`] and cooks nothing, and
    /// `frame/run.rs`'s `sync_prim_bodies` diff answers whether anything
    /// actually changed and pushes only what moved. One atomic and no map, so
    /// there is no entry here to bound and no count for the frame to miss.
    ///
    /// The raisers are the calls that move a standing word:
    /// [`Self::publish_subscription`] where a session's own word moves — a
    /// state change inside a drive (`thread.rs` 4947 and 5670, the pin's
    /// `StateChange` writing the new state's flags at the change), a region
    /// start (10233, 10770, 11399), an enable or disable (4147) — and [`Self::forget`]
    /// and [`Self::mark`] where a mark carrying a word leaves or is replaced.
    /// A placeholder both [`Self::mark`] and [`Self::forget`] insert starts at
    /// zero, so neither fires for a session that has published nothing yet and
    /// a region with no script never raises the flag.
    ///
    /// A test module cannot reach the thread's own call sites. The ten
    /// assertions in `the_subscription_change_flag_moves_on_the_word_and_not_on_the_call`
    /// drive [`Self::mark`], [`Self::forget`] and [`Self::publish_subscription`]
    /// directly, so one of those call sites going missing is invisible to them,
    /// and none of the ten publishes a word that **shrinks**. Two tests in
    /// `thread.rs` do both:
    /// `a_stop_clears_the_published_subscription_and_a_start_restores_it` takes
    /// the flag after a start, a stop and a re-start, and
    /// `a_state_change_inside_a_drive_moves_the_published_word` takes it after a
    /// drive that parks and changes nothing — which must leave the flag down,
    /// that being 4703's republish — and after two state changes, the second of
    /// which takes the word back down to the state-entry bit alone. A raiser
    /// firing only on the way up reddens those two and none of the ten.
    subscriptions_changed: AtomicBool,
}

/// The figure `script.let-go-queue` reports one item's outstanding ends
/// against (Q841). A readout and not a bound: [`SharedRuntime::let_go`] is the
/// only thing that raises the count, every raise has a carrier that answers it,
/// and nothing is dropped for crossing this. 64 is the family's figure —
/// `MAX_PENDING_SCRIPT_ENDS` in `crates/ferroan-scene/src/stored_scene.rs` and
/// the command queue's own depth are both 64 — so one item's count reaching it
/// reads as the queue it is owed to being wedged for a frame per end.
pub(crate) const MAX_LET_GO_OUTSTANDING: u64 = 64;

/// One item's outstanding let-go ends, and the number of those the retirement
/// sweep alone can answer (Q841). The pin keeps the first half as a bare `int`
/// in `PhloxEngine.m_LetGo` (`PhloxEngine.cs` 874 at Pin10 `7dbaf74dd6`); the
/// second is Ferroan's, for the one thing the pin's post cannot do — come back
/// refused.
struct LetGo {
    /// Ends of this item recorded and not answered yet: the pin's own number,
    /// raised by [`SharedRuntime::let_go`] where `LetGo` raises at 881 and
    /// lowered by [`SharedRuntime::let_go_unloaded`] and
    /// [`SharedRuntime::let_go_unloaded_n`] where `LetGoUnloaded` lowers at
    /// 892-893. The entry is removed when it reaches zero, which is the pin's
    /// `m_LetGo.Remove(itemID)` at 892 and what makes
    /// [`SharedRuntime::has_let_go`] a question about an entry and not about a
    /// number. A `u32` raised with `saturating_add`, so the one path that could
    /// reach a figure has no panic and no wrap; the pin's `int` would overflow
    /// at 2^31 and cannot be reached from a region either.
    outstanding: u32,
    /// Of those, the ends whose itemised batch the command queue refused with a
    /// backlog and which only the retirement sweep can answer
    /// ([`SharedRuntime::let_go_unposted`] raises it). The sweep takes off
    /// exactly this many and no more, so an end whose batch is still queued is
    /// not taken off by a sweep that runs ahead of it — the over-take the
    /// fourth round's first finding is. `LetGo` has no counterpart here: the
    /// pin's post never fails, so every end it recorded is owed to the unload
    /// it queued and the number alone is the whole answer.
    ///
    /// The sweep reads it under the same lock it takes the count off under, so
    /// the pair it reads and the pair it lowers are one reading and not two. An
    /// `owed` above `outstanding` cannot be built — every raise is preceded by
    /// the `let_go` raise of the same end, and both carriers lower the two
    /// together — and the sweep takes `min(owed, outstanding)` regardless, so a
    /// miscount costs an end an answer and not an entry that stands forever.
    owed: u32,
}

/// One item's outstanding posted loads, and the two things about the mark under
/// [`SharedRuntime::marks`] that the reclaim has to know (Q841's review FIX 1 and
/// FIX 2, with the flag the third self-review pass added, the bit the fourth
/// added, the tenth's rule that a poster joining an existing entry can still
/// raise it, and the fifteenth's that both are statements about the mark
/// standing **now**). The three fields answer three questions, and none is
/// derivable from the others: the count says how many postings are still to be
/// settled, the placeholder says whether the standing mark is one these postings
/// put there, and the latch says whether one of them became a session.
///
/// The two flags are kept true of the standing mark by the two calls that change
/// what stands — [`SharedRuntime::mark`] publishing a session's record over it
/// and [`SharedRuntime::forget`] taking it back — and not by the postings'
/// history, which is what the count carries. A posting entry outlives the session
/// it admitted whenever a sibling's count still stands, so a claim read as a
/// memory of what happened reads one thing about a mark that is gone and another
/// about the one a replacement put in; [`Self::retire_mark_claims`] names both
/// halves and the probe
/// `a_failed_replacement_under_a_remembered_admission_takes_its_own_placeholder_back`
/// reddens on the latch kept past the session it was raised for.
struct PostedLoads {
    /// Loads posted and not yet counted out. Two posters can stand behind one
    /// item, so the first to leave must not read the second's absence as its
    /// own, and the entry is removed only where this reaches zero.
    outstanding: usize,
    /// A poster for this item found no mark standing under
    /// [`SharedRuntime::marks`], so the mark there is a placeholder these
    /// postings put and not a session's own record. Raised by any poster that
    /// finds the cell vacant and never lowered by another that finds it
    /// standing: only a poster that finds the cell vacant can tell a session's
    /// record from a sibling's, which is why the answer is kept on the entry
    /// rather than read off the poster that leaves last.
    ///
    /// It is **not** answered once at creation, which is what the tenth
    /// self-review pass found and the probe below reddens. The entry can be
    /// created while a live session's record stands, so the creating poster
    /// answers false and is right at that moment; the record can then leave
    /// through [`SharedRuntime::forget`], which takes the mark back and leaves
    /// the posting's count standing, and a later poster can find the cell vacant
    /// and put a mark of its own in. A bit answered once at creation then reads
    /// false of a mark this entry's own posters put, the last count-out
    /// reclaims nothing, and one entry of growth is left in
    /// [`SharedRuntime::marks`] per such event.
    ///
    /// An admitted load makes the statement false in effect, and
    /// [`Self::admitted`] is what says so. What lowers the bit outright is the
    /// mark and not the postings: [`SharedRuntime::mark`] publishes a session's
    /// record over whatever stood, so the bit is false of that mark from then
    /// on, and [`SharedRuntime::forget`] takes the mark back, so the bit is
    /// false of nothing; both hold [`SharedRuntime::marks`]'s guard across the
    /// call to [`Self::retire_mark_claims`], which also lowers
    /// [`Self::admitted`] on the second and not on the first. Without the first,
    /// a session admitted over a placeholder these postings raised reads
    /// `placeholder` for a live session's record, which is the case the fourth
    /// pass found and the latch answers too; without the second, a replacement
    /// posted behind a departed session's entry raises the bit again and the
    /// last refusal reads the remembered latch instead of it, which is the
    /// fifteenth pass's finding.
    placeholder: bool,
    /// A posting for this item was admitted, so a session stands and the mark
    /// under [`SharedRuntime::marks`] is that session's own record and not a
    /// placeholder for one. Latched rather than read off the last count-out,
    /// because the poster that admits is not always the last to leave: an
    /// admitted load counts out through [`PostedAdmission::admitted`] and a
    /// refused one through its guard's drop, and the two run in whichever order
    /// the worker took the commands up.
    ///
    /// The fifth self-review pass asked the question this latch answers, and
    /// the answer is an enumeration rather than an argument, so it is kept
    /// here for the pass after: a session admitted *after* a placeholder was
    /// recorded leaves [`SharedRuntime::mark`] having inserted over the
    /// standing mark without revising the bit, so does the reclaim still read
    /// `placeholder` for a live session, and retire its records? No, because
    /// there is no order in which the two meet. Every production
    /// `started.insert` of a session that lives is one of the three admission
    /// arms — the region start, the document start and the restore — and each
    /// holds only on its `Ok` path and settles its own posting through
    /// `guard_admission`, which runs `admitted()` before the count leaves; the
    /// fourth, a kill that keeps a terminated session, re-inserts an item
    /// whose admission settled long before. The four synchronous starts are no
    /// fourth route into the count: each hands a reply channel to one of the
    /// three async posters as the completion and waits on it, so it posts and
    /// settles exactly as its async form does, and `admit_posted` stands behind
    /// that one caller and no other. The holder therefore raises the latch on
    /// the entry it shares with every sibling poster, no count-out takes it down
    /// while the entry stands, and a count-out reading `placeholder` last reads
    /// the latch the holder raised.
    ///
    /// The enumeration answers the question for a session that stands, and the
    /// latch is lowered when the record leaves by
    /// [`SharedRuntime::forget`] and by no count-out (Q841's review FIX at
    /// `8575615eb1`). That is a different question, and the entry outlives the
    /// session wherever a sibling poster's count still stands. A latch kept
    /// past the session it was raised for reads `true` of whatever mark stands
    /// next — a replacement's placeholder, put in after
    /// [`SharedRuntime::forget`] took the session's record back — and the last
    /// refusal skips the reclaim on the strength of it, leaving that
    /// placeholder in [`SharedRuntime::marks`] with no session and no posting
    /// behind it and [`SharedRuntime::let_go`] reading the entry as an
    /// admission for an item the thread never held.
    admitted: bool,
}

/// The handoff a running damage event publishes (Q474): which of the two
/// events it is and the batch write its `llAdjustDamage` performs. The pin
/// reads the same two off the running event — `RunningEvent.EventType` and
/// the detect record's `AdjustDamage` hook (`LSLSystemAPI.cs` 20143-20155 at
/// Pin10 `7dbaf74dd6`) — and this is the pair the hand-written entry reads
/// where the pin reads them there.
#[derive(Clone)]
pub struct DamageHandoff {
    /// Which of the two events the running handler is: only `OnDamage`
    /// adjusts, and any other state shouts the pin's error.
    pub kind: crate::events::DamageEventKind,
    /// The batch write the `on_damage` kind carries
    /// (`PhloxEngine.cs` 1932's adjustable hook), `None` for
    /// `final_damage` and for a post that carried no hook.
    pub hook: Option<Arc<dyn crate::events::DamageAdjust>>,
}

impl SharedRuntime {
    pub(crate) fn new(epoch: Instant) -> Arc<Self> {
        Arc::new(Self {
            clock: SharedClock::new(epoch),
            marks: Mutex::new(HashMap::new()),
            depths: Mutex::new(HashMap::new()),
            detects: Mutex::new(HashMap::new()),
            http_release: Mutex::new(None),
            damage: Mutex::new(HashMap::new()),
            lifecycles: Mutex::new(HashMap::new()),
            retired: Mutex::new(HashMap::new()),
            posted: Mutex::new(HashMap::new()),
            retire_owed: AtomicBool::new(false),
            retire_wake: Mutex::new(None),
            subscriptions_changed: AtomicBool::new(false),
        })
    }

    /// The clock the marks are measured on.
    pub fn clock(&self) -> &SharedClock {
        &self.clock
    }

    /// The clock's reading now — the frame answers a run-time call at
    /// this reading, as the pin's `TotalRuntime` reads `Clock.Now` at the
    /// call.
    pub fn now_ms(&self) -> u64 {
        self.clock.now_ms()
    }

    /// Retire what [`PostedLoads::placeholder`] and [`PostedLoads::admitted`]
    /// claim about the mark standing under `item`, the two claims the reclaim in
    /// [`Self::un_admit_posted`] reads (Q841's review FIX at `8575615eb1`).
    ///
    /// Both claims are about the mark that stands **now** and not about the
    /// history of the postings that stood behind it, and these are the two
    /// calls that change what stands, so they are where the claims are kept
    /// true:
    ///
    /// - `replaced_by_session` — [`Self::mark`] published a session's own
    ///   record over whatever stood, so the mark is no longer a placeholder a
    ///   poster put for one and [`PostedLoads::placeholder`] is lowered. The
    ///   admission's own count-out raises [`PostedLoads::admitted`] beside
    ///   this, the two together saying the standing mark is a session's record
    ///   these postings admitted; between the two the mark is claimed by
    ///   neither, which retires nothing and is the safe direction.
    /// - otherwise — [`Self::forget`] took the mark back, so no mark stands and
    ///   neither claim is about anything: both go down. This is the half the
    ///   review's finding turned on. A posting entry outlives the session it
    ///   admitted, because a sibling's count keeps it standing, and an entry
    ///   that remembers a session's admission past that session's end reads
    ///   `admitted` for a mark that is gone. A replacement posted behind it
    ///   then finds the cell vacant, puts a placeholder of its own in, and the
    ///   last refusal reads the remembered admission instead of the placeholder
    ///   and skips the reclaim — one entry of growth in [`Self::marks`] per
    ///   departed item, and [`Self::let_go`] reading the standing entry as an
    ///   admission for an item the thread never held.
    ///
    /// The caller holds [`Self::lock_marks`] across this, which is what makes
    /// each claim atomic with the mark's own change and keeps the one lock
    /// order this cell reads in: [`Self::marks`] before [`Self::posted`], the
    /// order [`Self::admit_posted`]'s two separate takes, [`Self::let_go`]'s
    /// three and [`Self::clear`]'s six already follow and no path inverts. It
    /// is **not** taken in [`Self::admit_posted`] instead, where a poster that
    /// finds the cell vacant could answer for the mark it is putting in: that
    /// call drops the marks guard before it takes this one, so a clearing there
    /// could land after a sibling admission had raised the latch and retire a
    /// live session's claim, which is the fourth self-review pass's finding
    /// wearing a different hat.
    fn retire_mark_claims(&self, item: Uuid, replaced_by_session: bool) {
        let mut posted = self.lock_posted();
        if let Some(loads) = posted.get_mut(&item) {
            loads.placeholder = false;
            if !replaced_by_session {
                loads.admitted = false;
            }
        }
    }

    /// Publish a session's mark at `start_ms`: the session started its
    /// run time now, as the pin's fresh `RuntimeState` does
    /// (`RuntimeState.cs` 403). A mark already under the id is replaced —
    /// the admission that made it stale has ended the old session. The
    /// accounting fields start at their fresh-session readings: no slice
    /// has completed and no scene call has sampled the VM (Q772), and no
    /// script has asked for profiling (Q509b).
    pub fn mark(&self, id: SessionId, start_ms: u64) {
        let mut marks = self.lock_marks();
        // Q932: read before the insert, which takes the old record with it. A
        // mark that stood under this id with a word and is replaced by one
        // whose word is zero removes that word from every group's aggregated
        // mask, so the frame re-derives; a placeholder or a session that
        // published nothing moves the figure nothing.
        let stood_with_a_word = marks.get(&id).is_some_and(|held| held.subscription != 0);
        marks.insert(
            id,
            RuntimeMark {
                start_ms,
                other_s: 0.0,
                exec_ms: 0.0,
                memory_used: 0,
                profiling: false,
                peak_memory: 0,
                subscription: 0,
            },
        );
        // The record standing under an item is now a session's own and not a
        // poster's placeholder, whatever the entry claimed while the
        // placeholder stood (Q841's review FIX at `8575615eb1`). A `Rez` id
        // has no posting behind it — the three async posters are the region
        // start, the document start and the restore, each of which names an
        // item — so only an item's entry is read.
        if let SessionId::Item(item) = id {
            self.retire_mark_claims(item, true);
        }
        if stood_with_a_word {
            self.subscriptions_changed.store(true, Ordering::Release);
        }
    }

    /// Record an admission the script thread has not taken yet (Q841's review
    /// FIX A): the poster of a load calls this before it puts the command on
    /// the queue, and the thread's own publication replaces the record when it
    /// takes the load up.
    ///
    /// It is a record and not [`Self::mark`], and the difference is the whole
    /// point. [`Self::mark`] replaces whatever is under the id, which is right
    /// at an admission — the admission that made it stale has ended the old
    /// session — and wrong for a poster that may find the item already held:
    /// the replacement would reset a live session's run time, and taking the
    /// record back on a refusal the hold itself caused would retire that
    /// session's mark. So this inserts only where no mark stands, and a poster
    /// that finds one standing leaves it alone: the mark is the held session's
    /// own record, and this poster stands behind it in [`Self::posted`] instead
    /// of replacing it.
    ///
    /// What a poster owes is therefore the item's posting count and not "the
    /// record it put", which is why this answers nothing to its caller. The
    /// answer it does give about the mark is kept on the entry instead, as
    /// [`PostedLoads::placeholder`]: the reclaim on the last count-out reads it
    /// beside [`PostedLoads::admitted`], and only a poster that finds this cell
    /// vacant can tell a session's record from a sibling poster's. The third
    /// self-review pass settled the latch and the fourth this half, the entry
    /// below naming what each one alone left standing.
    ///
    /// The posting is counted either way, and counted here rather than by the
    /// caller: a poster whose item the thread already holds still has a load
    /// the queue has not taken up, and that load is what
    /// [`Self::let_go`] and [`Self::forget`] have to see across (Q841's review
    /// FIX 2). The two cells are taken one at a time and not together, in the
    /// order the rest of the cell here reads them — [`Self::marks`] before
    /// [`Self::posted`] — so nothing inverts [`Self::forget`]'s; a departure
    /// landing between the two still finds the mark this call has just put,
    /// which is the answer the second read would have given.
    pub(crate) fn admit_posted(&self, item: Uuid, start_ms: u64) {
        let id = SessionId::Item(item);
        let mut marks = self.lock_marks();
        let mut placeholder = false;
        if let std::collections::hash_map::Entry::Vacant(slot) = marks.entry(id) {
            slot.insert(RuntimeMark {
                // The same fresh record [`Self::mark`] publishes, the two Q509b
                // profiler figures at their fresh-session zero: a posted admission
                // is a session that has not run, so it neither profiles nor has a
                // peak, and Q859's subscription mask is zero for the same reason,
                // no state having advertised one yet. The thread's own publication
                // replaces all seven fields when it takes the load up.
                start_ms,
                other_s: 0.0,
                exec_ms: 0.0,
                memory_used: 0,
                profiling: false,
                peak_memory: 0,
                subscription: 0,
            });
            // This poster put the mark in, so whatever stands under the id when
            // it leaves is its own doing and not a session's record.
            placeholder = true;
        }
        drop(marks);
        let mut posted = self.lock_posted();
        // The answer belongs to the entry and not to this call, and a poster that
        // finds the entry already there cannot answer for itself: it finds the
        // mark standing and cannot tell whose it is, a sibling's placeholder and a
        // live session's record looking the same from here. So every poster counts
        // into the entry, and the bit is raised where this call alone can answer —
        // where it found the cell vacant and put a mark of its own in.
        //
        // Raised here and never lowered, because lowering is the latch's work: an
        // admitted load makes the statement false in effect and `admitted` is what
        // says so. Raising is not the creating poster's alone, which is the case
        // the tenth self-review pass found and its probe in this module's tests
        // reddens: the entry can have been made while a live session's record
        // stood, so the creating poster answered false and was right at that
        // moment, and the record can leave through [`Self::forget`] — which takes
        // the mark back and leaves the count standing — before this poster finds
        // the cell vacant. The direction is safe for the reason the enumeration
        // under [`PostedLoads::admitted`] gives, and for one clause of it that the
        // raising depends on: the poster that raises the bit is a poster in the
        // entry it raises, so a session admitted after it latches the same entry
        // and blocks the reclaim.
        let loads = posted.entry(item).or_insert_with(|| PostedLoads {
            outstanding: 0,
            placeholder: false,
            admitted: false,
        });
        loads.placeholder |= placeholder;
        loads.outstanding += 1;
        drop(posted);
    }

    /// Take one posting's count out of [`Self::posted`] (Q841's review FIX 1
    /// and FIX 2, and the rule the third, fourth and tenth self-review passes
    /// settled),
    /// where its load's completion runs or its queued command is dropped.
    ///
    /// `admitted` is whether this posting's load ran: [`PostedAdmission::admitted`]
    /// answers true for a load the thread took up, and the guard's drop answers
    /// false for one the queue refused or the command was dropped with. It is
    /// latched into [`PostedLoads::admitted`], and the last count-out runs
    /// [`Self::forget`] only where the latch is still false **and**
    /// [`PostedLoads::placeholder`] still says the mark is these postings' own.
    ///
    /// Both readings are of the mark standing when this runs and not of the
    /// postings' history, which is why [`SharedRuntime::mark`] and
    /// [`SharedRuntime::forget`] keep them true and not the count-outs (Q841's
    /// review FIX at `8575615eb1`): a session admitted over a placeholder
    /// lowers the second, and a session's record leaving lowers both, so the
    /// last refusal of a replacement's two postings reads the placeholder that
    /// replacement put in and takes it back rather than reading the entry's
    /// memory of the session that went before it.
    ///
    /// Both halves are needed, and each pass that added one is named here
    /// because reading the other alone is what it found. The latch is the third
    /// pass's, and reading *which* poster put the mark in instead left the growth
    /// it names: two refused loads for one item, the first recording the mark and
    /// the second recording nothing, so the last count-out was the second one's
    /// and returned without reclaiming while the first poster had already left
    /// with `last` false. The mark then stood with no session and no posting
    /// behind it; a sweep could take the retirement entry but not the mark,
    /// because [`Self::let_go_unloaded`] clears the entry and
    /// [`Self::forget`] is the only call that removes the mark and nothing was
    /// left that would make it for this item, so [`Self::marks`] grew by one
    /// entry per such event — the growth FIX A bounded for [`Self::retired`] by
    /// keeping an id only where an admission stands, and not bounded here.
    ///
    /// The placeholder is the fourth pass's, and the latch alone is what it
    /// retires. A poster that finds the mark standing for a **live** session
    /// records nothing and latches nothing, so under the latch alone it is the
    /// last count-out of an entry whose latch is false and `forget` runs on a
    /// session the thread still holds — taking back its run-time mark, its sleep
    /// depth, its detect records and its damage handoff. The shape needs no race
    /// between two posters: one refused
    /// or failed load for an item the thread already holds is enough, and the
    /// hold may be one whose own posting left before the refusal was posted. The
    /// synchronous starts are no fourth route into the count — each of the four
    /// hands a reply channel to one of the three async posters as the completion
    /// and waits on it — so a hold latches the entry it shares with every
    /// sibling poster, and the mark it leaves standing is what makes a later
    /// poster's `placeholder` false rather than the absence of a count.
    ///
    /// The tenth self-review pass asked what happens when that hold's record
    /// leaves before the later poster's count-out, and the answer is that the
    /// later poster finds the cell vacant, puts a mark of its own in and raises
    /// the bit, so the last count-out takes back a mark its own entry put and
    /// not a session's. The window is between [`Self::forget`] taking the record
    /// and the first replacement's count-out, and the probe is
    /// `a_poster_that_inserts_after_the_record_it_stood_behind_left_takes_its_own_back`
    /// in this module's tests, which reddens on the bit answered once at
    /// creation.
    ///
    /// Where another posting for the same item still stands, nothing is taken
    /// back either way: that posting may be the one the mark now belongs to,
    /// and the id may have been let go behind it while the item was held
    /// (FIX 2).
    pub(crate) fn un_admit_posted(&self, item: Uuid, admitted: bool) {
        let reclaim = {
            let mut posted = self.lock_posted();
            let mut last = false;
            let mut reclaimable = false;
            // A count that is already gone is not this posting's to take back,
            // and forgetting on its account would retire an id another posting
            // still stands behind, so the `None` case runs nothing here and
            // reclaims nothing below.
            if let Some(loads) = posted.get_mut(&item) {
                loads.admitted |= admitted;
                if loads.outstanding > 1 {
                    loads.outstanding -= 1;
                } else {
                    last = true;
                    // Both halves are needed and neither implies the other: the
                    // placeholder says the mark standing is these postings' own
                    // doing, and the latch says none of them became a session.
                    // Reading either alone retires a record that stands — the
                    // placeholder alone takes back an admitted load's session,
                    // and the latch alone takes back a live session's record
                    // from the poster that stood behind it and recorded nothing.
                    reclaimable = loads.placeholder && !loads.admitted;
                }
            }
            if last {
                posted.remove(&item);
            }
            reclaimable
        };
        if !reclaim {
            return;
        }
        self.forget(SessionId::Item(item));
    }

    /// Retire a session's mark, where the thread retires the session
    /// itself. An id with no mark is not an error: the retire runs beside
    /// the session's own removal, and a refusal that never admitted the
    /// session has nothing to retire.
    ///
    /// An item's let-go record does **not** go with it (Q841's fourth round).
    /// The record is the pin's own (`PhloxEngine.m_LetGo`, `PhloxEngine.cs`
    /// 874-906 at Pin10 `7dbaf74dd6`) and the pin's one lower is
    /// `LetGoUnloaded`, whose only caller in the engine is the `finally` of
    /// `PhloxScriptLoader.PerformUnload` (`PhloxScriptLoader.cs` 437-441 at
    /// Pin10 `7dbaf74dd6`) — the unload itself. A session going is not an
    /// unload, so nothing here touches the count, and the posted-load guard
    /// that used to stand in front of this cell went with it. A failed
    /// replacement therefore leaves nothing behind on its own account: the end
    /// it was posted for still has its unload to run, and that unload is what
    /// takes the last one off. The two guards this used to read — the
    /// posted-load count here and [`PostedLoads::placeholder`] in
    /// [`Self::un_admit_posted`] — were both dead in exactly the case they were
    /// built for, which is what the fourth round's second finding read.
    ///
    /// The two claims [`PostedLoads::placeholder`] and
    /// [`PostedLoads::admitted`] make about the mark **do** go with it (Q841's
    /// review FIX at `8575615eb1`), and they are not the let-go record: the
    /// record is the pin's own and nothing but an unload lowers it, while the
    /// two claims are this crate's reading of what stands under the id and are
    /// false the moment the mark is taken back. An entry outlives the session
    /// it admitted whenever a sibling poster's count still stands, and a claim
    /// kept past the session's end is what makes the last refusal read a
    /// remembered admission instead of the placeholder a replacement put in —
    /// [`Self::retire_mark_claims`] names the shape and the probe
    /// `a_failed_replacement_under_a_remembered_admission_takes_its_own_placeholder_back`
    /// reddens on it.
    pub fn forget(&self, id: SessionId) {
        let mut marks = self.lock_marks();
        // Q932: the word a stopping session stood goes out of every group's
        // aggregated mask with the mark, which is the pin's
        // `RemoveScriptEvents` (`SceneObjectPart.cs` 3212) leaving the same
        // nothing behind and then `UpdatePhysicsSubscribedEvents` re-reading
        // the mask at 5499. A mark that stood at zero — a placeholder, or a
        // session that never published — leaves the mask where it was and
        // moves the figure nothing.
        let stood_with_a_word = marks.remove(&id).is_some_and(|held| held.subscription != 0);
        // No mark stands under the id, so neither claim is about anything and
        // both go down. The marks guard is held across this so the retirement
        // is atomic with the removal: taken after it, a replacement posted in
        // between would have its own fresh placeholder claimed away and left
        // standing with no posting behind it.
        if let SessionId::Item(item) = id {
            self.retire_mark_claims(item, false);
        }
        if stood_with_a_word {
            self.subscriptions_changed.store(true, Ordering::Release);
        }
        let mut depths = self.lock_depths();
        depths.remove(&id);
        // Q494's published detect array goes with the mark: the two maps
        // hold the same session ids and are retired by the same calls, so a
        // frame reads no dead session's records however the thread ended
        // (the entry above's list). Q474's damage handoff goes with them for
        // the same reason: the three hold the same session ids.
        self.lock_detects().remove(&id);
        self.lock_damage().remove(&id);
        // Q509a's published lifecycle goes with them for the same reason and
        // for the one of its own that matters here: `llGetScriptState` falls
        // back to the stored `ScriptRunning` flag where the thread holds no
        // session, so a lifecycle left standing past a retire would answer for
        // an item the engine no longer runs.
        self.lock_lifecycles().remove(&id);
    }

    /// Record one end of `item`: the region has ended its scripts and the
    /// unload carrying this end has not run yet (Q841). The region frame calls
    /// this where the pin's `PhloxEngine.OnRemoveScript` calls `LetGo`
    /// (`PhloxEngine.cs` 858-863 at Pin10 `7dbaf74dd6`) — under the same
    /// condition, before the core holds are released and before the unload is
    /// posted, so that from the count on the instance runs nothing from its
    /// next timeslice on ([`Self::has_let_go`]) and sets nothing up under the
    /// item's id.
    ///
    /// This is the only thing that raises the count, and it raises it by one
    /// per end and not by setting a mark: two departures of one item with one
    /// unload between them leave one standing, which is the pin's own
    /// arithmetic at 881 and 892-893 and the whole of Q841's fourth round's
    /// first finding. A set cannot tell that order apart from the one departure
    /// it looks like, and three rounds of review each found an order it could
    /// not.
    ///
    /// An item with no admission and no posted load is not recorded (Q841's
    /// review FIX A). The pin marks every row it raises `RemoveScript` for,
    /// whether or not the engine held an interpreter, and this map is the pin's
    /// own record; but the record is also what the frame's retirement sweep
    /// reads, and an id kept for a row that never had a session is an id
    /// nothing can ever retire except by a sweep that finds no session to end.
    /// Keeping those made the map grow with every departure a refusing queue
    /// could not post, which is the growth the review names. A row the thread
    /// never held has no session to guard and no end to owe, so the frame's two
    /// releases — the part's own state and its listens — still run for it
    /// above, and only the record is skipped.
    ///
    /// A posted load counts as an admission even where the thread already holds
    /// the item and the poster therefore recorded no mark (Q841's review FIX
    /// 2). The pin marks the row before it posts the unload
    /// (`PhloxEngine.OnRemoveScript` 855 at Pin10 `7dbaf74dd6`), so the row is
    /// let go whether or not an interpreter stands; here the replacement start
    /// posted behind that session has no mark of its own to be seen by, and a
    /// read of the marks alone would let the object go with the start still on
    /// the queue and then admit it with nothing owed to end it.
    ///
    /// **The answer is the marking decision, and the caller carries it into the
    /// unload (Q841's review FIX 1).** The pin computes the decision once, per
    /// removal, and passes it into the request it posts:
    /// `bool letGo = HasOrIsLoading(itemID)` (`PhloxEngine.cs` 855 at Pin10
    /// `7dbaf74dd6`), `LetGo(itemID)` raised only where it is true (858-863),
    /// and `m_ScriptLoader.PostUnloadRequest(localID, itemID, letGo)` at 866 —
    /// the request carries the decision (`PhloxUnloadRequest.LetGo`,
    /// `PhloxScriptLoader.cs` 277-279 at Pin10 `7dbaf74dd6`) and `PerformUnload`
    /// checks it in the `finally` before it lowers the count
    /// (`PhloxScriptLoader.cs` 425-441 at Pin10 `7dbaf74dd6`, `if (req.LetGo)
    /// m_Engine?.LetGoUnloaded(req.ItemID)`). So an unload answers only a count
    /// its own departure raised, and an unmarked departure's unload — the one
    /// the region posts for a row no engine holds — lowers nothing.
    ///
    /// This is the same decision as the guard above and not a second one: `true`
    /// is where the count was raised and `false` where it was not, which is the
    /// guard's refusal — no admission and no posted load stands for the item.
    /// The caller puts it beside the item in the
    /// [`ScriptUnload`](crate::thread::ScriptUnload) it posts, and the unload
    /// that runs takes the count off only where it is `true`. Without the
    /// answer the frame's batch names every item that left and the worker takes
    /// a count off for each, so an unmarked end queued behind a marked one
    /// clears the marked one's number — the replacement's only mark — and the
    /// object's script then runs its first slice with the region having let it
    /// go.
    pub fn let_go(&self, item: Uuid) -> bool {
        // The admission record is read first and released before `retired` is
        // taken, which is the order `clear` takes the two in, so no path here
        // inverts it and neither guard is held across the other's work.
        //
        // The decision is the one this read answers, and not one a later read
        // would give: an item admitted between the two reads belongs to a later
        // load and not to the object that left, so a second look — taken after
        // the `retired` guard, where it would also have to be taken under it to
        // mean anything — would carry that later load's admission into this
        // departure's record and shut a door on a session that was never ended.
        let admitted = self.lock_marks().contains_key(&SessionId::Item(item));
        let posted = self.lock_posted().contains_key(&item);
        if !admitted && !posted {
            // No count was raised, so no unload may take one off. The pin's
            // `letGo` is false over exactly this row and its request carries the
            // false (`PhloxEngine.cs` 855 and 866 at Pin10 `7dbaf74dd6`).
            return false;
        }
        let outstanding = {
            let mut retired = self.lock_retired();
            let entry = retired.entry(item).or_insert(LetGo {
                outstanding: 0,
                owed: 0,
            });
            entry.outstanding = entry.outstanding.saturating_add(1);
            entry.outstanding
        };
        // The high water is the per-item count and not the map's length: the
        // figure names a number of ends of one item outstanding, which is what
        // a wedged queue holds up, and the map's own bound is the admission
        // above rather than anything counted here (`script.let-go-queue`).
        ferroan_diag::observe(
            ferroan_diag::SCRIPT_LET_GO_QUEUE,
            MAX_LET_GO_OUTSTANDING,
            u64::from(outstanding),
            "script let-go",
        );
        true
    }

    /// Record that the frame's batch for `unloads` was refused, so each end named
    /// is owed to the retirement sweep rather than to an `EndScripts` that
    /// never reached the queue (Q841).
    ///
    /// The pin has no counterpart and needs none: `PhloxScriptLoader.PostUnloadRequest`
    /// posts onto `m_PendingUnloads` and never drops one (277-284 at Pin10
    /// `7dbaf74dd6`), so every `LetGo` is answered by the `PerformUnload` the
    /// master scheduler drains and [`LetGo::owed`] would always read zero.
    /// Ferroan's post is a non-blocking send on a bounded channel, so the
    /// drain's refusal has to be recorded somewhere, and the frame keeps one
    /// flag on the store for "a sweep is owed" and no list of the ids it is
    /// owed for. This is the per-item half of that: the flag says a sweep must
    /// run, and this count says which ends it must answer and which a queued
    /// batch will answer instead.
    ///
    /// **An unmarked end is owed nothing, and the same decision reads it**
    /// (Q841's review FIX 1). [`Self::let_go`] answered `false` for it — no
    /// session, no posting — so no count stands behind it and the sweep has
    /// nothing to take off. Raising `owed` for it anyway would put a figure on
    /// the record that no end raised, and the sweep reads that figure and
    /// lowers the count: an unmarked end of an item an earlier marked end of
    /// the same item is still owed for would take off that earlier end, which
    /// is the over-take the owed number exists to prevent, arrived at from the
    /// other side. This is the refusal half of the same rule the batch obeys —
    /// the pin's request carries `LetGo` and its `finally` reads it
    /// (`PhloxScriptLoader.cs` 437-441 at Pin10 `7dbaf74dd6`) — so both
    /// carriers answer only what the departure raised.
    ///
    /// An item with no entry still gets nothing even when it is marked. That is
    /// an `EndScripts` naming the item having run in the window between the two
    /// calls, in which case the end is answered and owing it again would take
    /// off a count no end raised.
    ///
    /// The sweep clamps its take-off to the count rather than trusting this
    /// figure, so an owed number that outran the count would end the entry
    /// instead of leaving it standing with nothing owed to clear it.
    pub fn let_go_unposted(&self, unloads: &[ScriptUnload]) {
        let mut retired = self.lock_retired();
        for unload in unloads {
            if !unload.marked {
                continue;
            }
            if let Some(entry) = retired.get_mut(&unload.item) {
                entry.owed = entry.owed.saturating_add(1);
            }
        }
    }

    /// Take one end off `item` where its unload runs (Q841): the pin's
    /// `PhloxEngine.LetGoUnloaded` (`PhloxEngine.cs` 887-895), which Ferroan's
    /// `EndScripts` handler reaches through `end_session` — the handler is the
    /// unload, the instance leaving the run queue, the sleep heap, the lane and
    /// the run-time mark together. One end comes off per named item, after
    /// `end_session` and not before, which is the pin's `finally` order at
    /// `PhloxScriptLoader.cs` 437-441: the work runs whether or not the record
    /// is still standing.
    ///
    /// An item with no entry is not an error, as [`Self::forget`] is not: a
    /// batch names an item the thread does not hold and the pin's
    /// `PostScriptEvent` drops it the same way. An entry whose count reaches
    /// zero is removed, which is the pin's `m_LetGo.Remove(itemID)` at 892 and
    /// what [`Self::has_let_go`] reads.
    pub fn let_go_unloaded(&self, item: Uuid) {
        let mut retired = self.lock_retired();
        let Some(entry) = retired.get_mut(&item) else {
            return;
        };
        entry.outstanding = entry.outstanding.saturating_sub(1);
        if entry.outstanding == 0 {
            retired.remove(&item);
        }
    }

    /// Take `owed` ends off `item` in one sweep (Q841), and no more than the
    /// sweep read.
    ///
    /// The pin has no counterpart, because the pin has no refusal to answer
    /// for: this is [`Self::let_go_unloaded`] for the ends whose batch never
    /// reached the queue, and the reason it is a separate call is that the two
    /// must not take off the same ends. A sweep that took every marked item
    /// would take off the ends a queued `EndScripts` is still owed, and that
    /// batch's own take-off would then land on a count no end raised — clearing
    /// a later departure of the same item, which is the fourth round's first
    /// finding.
    ///
    /// Both fields move by the number taken, so an owed figure cannot outlive
    /// the ends it named, and the take-off is clamped to the count so a sweep
    /// reading a stale figure ends the entry rather than leaving it standing.
    pub fn let_go_unloaded_n(&self, item: Uuid, owed: u32) {
        let mut retired = self.lock_retired();
        let Some(entry) = retired.get_mut(&item) else {
            return;
        };
        let taken = owed.min(entry.outstanding);
        entry.outstanding -= taken;
        entry.owed = entry.owed.saturating_sub(taken);
        if entry.outstanding == 0 {
            retired.remove(&item);
        }
    }

    /// Whether the region has let `item` go and its unload has not run yet
    /// (Q841): the pin's `PhloxEngine.HasLetGo` (`PhloxEngine.cs` 903-906),
    /// which its scheduler reads before every timeslice
    /// (`PhloxExecutionScheduler.cs` 1417) and before every deferred event
    /// (1760), and whose `IScriptHostServices` default is `false` (73). It is
    /// "there is an entry" here exactly as `m_LetGo.ContainsKey(itemID)` is
    /// there at 906, and the entry stands exactly while an end of the item is
    /// outstanding, so the question needs no figure: the start's first slice,
    /// the speech and the take-copy checks and the frame's late-listen door all
    /// keep asking it and none of them asks how many.
    ///
    /// The pin takes the mark under the lock its set-ups take, so each set-up is
    /// made either before the mark, as by any live instance, or not at all;
    /// Ferroan's frame owns the scene state a set-up writes (D39) and reads
    /// this cell from the call it is answering, which is the same ordering.
    /// The pin reads a volatile count before the lock and takes the lock only
    /// when it is non-zero (`PhloxEngine.cs` 905), which keeps an idle engine
    /// off the lock on its hot path; this cell is one uncontended mutex on a
    /// path that holds no other lock, so the count would buy nothing here.
    pub fn has_let_go(&self, item: Uuid) -> bool {
        self.lock_retired().contains_key(&item)
    }

    /// How many ends the region has recorded for `item` and no carrier has
    /// answered yet (Q841): the pin's own figure, read out of the same cell.
    /// `PhloxEngine.m_LetGo` is a `Dictionary<UUID, int>` and `HasLetGo` answers
    /// `m_LetGo.ContainsKey(itemID)` (`PhloxEngine.cs` 903-906 at Pin10
    /// `7dbaf74dd6`), so [`Self::has_let_go`] is the pin's question and this is
    /// the number the pin holds beside it: `None` where `ContainsKey` answers
    /// false, and otherwise `m_LetGo[itemID]` as `LetGo` raised it (881) and
    /// `LetGoUnloaded` lowered it (891-893).
    ///
    /// No production caller needs the figure, and that is the point of the
    /// design: the start's first slice, the speech and the take-copy checks, the
    /// frame's late-listen door and the retirement sweep all ask "is there an
    /// entry" or "what is owed", and none asks how many. This exists so a
    /// witness can read the pin's count where the count is the answer —
    /// `thread.rs`'s order table carries the pin's number per order and reads it
    /// back after every one — rather than infer it from an entry's presence,
    /// which cannot tell two departures and one unload from one of each.
    pub fn let_go_count(&self, item: Uuid) -> Option<u32> {
        self.lock_retired()
            .get(&item)
            .map(|entry| entry.outstanding)
    }

    /// Every item the region has let go and whose unload has not run yet
    /// (Q841): a snapshot of the record, taken under the same lock
    /// [`Self::has_let_go`] takes and returned by value, so the caller holds no
    /// guard across the work it does with the list. An entry stands exactly
    /// while [`LetGo::outstanding`] is above zero, because both carriers remove
    /// it at zero, so the snapshot is of the items with an end outstanding and
    /// not of the items ever recorded.
    ///
    /// The map is the pin's own record of the same thing — `PhloxEngine.m_LetGo`,
    /// the `Dictionary<UUID, int>` behind `LetGo`, `LetGoUnloaded` and
    /// `HasLetGo` (`PhloxEngine.cs` 874-906 at Pin10 `7dbaf74dd6`) — and the pin
    /// reads it one item at a time, from the scheduler before each timeslice.
    /// Ferroan's script thread reads all of it at once for its retirement sweep,
    /// which is what lets the frame carry an outstanding end in the record alone
    /// instead of in a second list of its own.
    ///
    /// The sweep does not read this: it reads [`Self::let_go_owed_marks`], which
    /// is this snapshot narrowed to the ends only a sweep can answer. This one
    /// is the whole record and is what the witnesses read to say the record is
    /// empty.
    pub fn let_go_marks(&self) -> Vec<Uuid> {
        self.lock_retired().keys().copied().collect()
    }

    /// The items the retirement sweep owes an unload, and how many each (Q841):
    /// a snapshot of [`LetGo::owed`] for the items whose owed figure is above
    /// zero, taken under the same lock as [`Self::let_go_marks`] and returned by
    /// value, so the sweep reads one figure and lowers one figure under no guard
    /// at all.
    ///
    /// The pin has no counterpart: `m_LetGo` holds one number and the unload
    /// that lowers it is the one the removal queued, so there is no subset of
    /// the record a sweep could be owed. Ferroan's batch can be refused, and the
    /// ends whose batch was refused are the only ones this returns — an end
    /// whose batch is still queued is in [`Self::let_go_marks`] and not here,
    /// and a sweep that took it would take off an end twice.
    pub fn let_go_owed_marks(&self) -> Vec<(Uuid, u32)> {
        self.lock_retired()
            .iter()
            .filter(|(_, entry)| entry.owed > 0)
            .map(|(item, entry)| (*item, entry.owed))
            .collect()
    }

    /// Install the rouse [`Self::owe_retirement_sweep`] sends (Q841's sixth
    /// review). Called once, where the thread is built, with a closure that
    /// posts the worker's `Command::RetireWake` best effort; a runtime no thread
    /// was started for keeps `None` and owes its sweep without rousing anything,
    /// which is correct because no worker reads it.
    ///
    /// A second call is refused and logged rather than panicking: the cell is a
    /// `Mutex<Option<_>>` and not a `OnceLock` so that a runtime built in a test
    /// needs no installer at all, and the guard below keeps the first rouse the
    /// one that stands.
    pub(crate) fn set_retire_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        let mut cell = match self.lock_retire_wake().lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        if cell.is_some() {
            log::debug!(
                "ferroan-scripting: a second retirement wake was installed and dropped; \
                 the first stays"
            );
            return;
        }
        *cell = Some(wake);
    }

    fn lock_retire_wake(&self) -> &Mutex<Option<Arc<dyn Fn() + Send + Sync>>> {
        &self.retire_wake
    }

    /// Owe the script thread a retirement sweep (Q841's sixth review): the debt
    /// the frame's drain records where an itemised post came back refused, or
    /// where the batch was past the figure the post is bounded by.
    ///
    /// This is the frame's whole act. It costs no slot of the command channel,
    /// so no producer can win against it the way the post it replaced — a public
    /// `ScriptThread::retire_marked`, gone rather than left beside this — was won
    /// against, and the worker reads it at the top of every pass: a full queue
    /// therefore guarantees passes and each pass answers every debt. Idempotent,
    /// as the store's flag it replaces was: a sweep already owed covers the ends
    /// a later refusal records too.
    ///
    /// The rouse is best effort and coalesced by the flag itself. A wake that
    /// the channel refuses is not lost work: the channel being full means the
    /// worker is inside a command and not blocked, so the next pass — which the
    /// command's own completion brings — reads the flag anyway.
    pub fn owe_retirement_sweep(&self) {
        if !self.retire_owed.swap(true, Ordering::AcqRel) {
            // The flag went from false to true, so this debt owes a wake of its
            // own and none has been sent for it. One rouse per transition is the
            // whole of the coalescing: a wake an earlier cycle left queued is
            // still queued beside it, and the number standing is bounded by
            // nothing — the field's note says why that residue is a refusal and
            // not a lost end. The guard ends with the statement below and not
            // with the call: the wake posts a command and takes no cell of this
            // one, so holding the guard across it would only widen the window
            // the frame thread keeps a lock the worker reads.
            let wake = self
                .lock_retire_wake()
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .as_ref()
                .map(Arc::clone);
            if let Some(wake) = wake {
                wake();
            }
        }
    }

    /// Read and clear the debt (Q841's sixth review), the worker's own act at
    /// the top of every pass and before it takes a command. Claiming it here
    /// rather than reading it is what makes one pass answer every debt and not
    /// one per reader: the sweep below re-arms the flag for the one item it
    /// cannot answer, and nothing else clears a debt in between.
    pub fn take_retirement_sweep(&self) -> bool {
        self.retire_owed.swap(false, Ordering::AcqRel)
    }

    /// Put the debt back without rousing the worker (Q841's sixth review), for
    /// the one case the sweep itself meets: an owed end whose item still has a
    /// load posted. That item cannot be answered until the load settles, and the
    /// load is a command on the channel, so the worker is not blocked waiting
    /// for a rouse and one sent here would spin the pass against an item that
    /// cannot move. The load's own command brings the next pass.
    pub(crate) fn rearm_retirement_sweep(&self) {
        self.retire_owed.store(true, Ordering::Release);
    }

    /// Whether a retirement sweep is outstanding (Q841's sixth review), without
    /// claiming it.
    ///
    /// A readout for the runs that witness a refusal leaving the debt behind,
    /// and for the reason the store's own flag was test-only before this one
    /// replaced it: a read that claims the flag to look at it consumes the very
    /// thing the run is watching, and the next pass would then find nothing owed
    /// and answer nothing.
    pub fn retire_sweep_owed(&self) -> bool {
        self.retire_owed.load(Ordering::Acquire)
    }

    /// Whether a load for `item` is posted and the script thread has not taken
    /// it up yet (Q841's sixth review): the `posted` cell read as one question,
    /// and the question the sweep puts to every owed item before it answers it.
    ///
    /// The answer is what keeps the order the command route gave for free. A
    /// sweep that ran as a command ran behind the loads already on the channel;
    /// one that runs at the top of a pass runs ahead of them, and an end of an
    /// item whose load is still posted would be taken off before that load
    /// installed the session it belongs to. The count would be gone, so
    /// [`Self::has_let_go`] would answer false when the load's first slice asks
    /// it, and the object's script would run with the region having let it go.
    /// Skipped here, the entry stands, the door stays shut and the load's own
    /// command brings the pass that answers it.
    ///
    /// The reading is taken beside the answer and not before it, so the window
    /// between the two is the sweep's own work on that item and no more. A load
    /// posted after it belongs to a life that began after the end was answered,
    /// and is not the end's to keep.
    pub fn posted_load_outstanding(&self, item: Uuid) -> bool {
        self.lock_posted().contains_key(&item)
    }

    /// `PhloxEngine.HasOrIsLoading` (`PhloxEngine.cs` 2112-2113 at Pin10
    /// `7dbaf74dd6`), read from the frame: whether the thread holds a session
    /// for `item`, or has a load for it posted and not taken up yet. The two
    /// halves are the pin's own — `IsLoaded` is the admission mark and
    /// `IsLoading` the posted cell — and they are the same pair [`Self::let_go`]
    /// already reads, asked as one question rather than as two halves of a
    /// count.
    ///
    /// This exists so the region frame can gate a post on it without asking
    /// (Q897 FIX 2). The pin takes the read on the scene's own thread inside
    /// `SceneObjectPartInventory.ResumeScripts` (2024), where it is a lock read
    /// and costs nothing; Ferroan's sessions belong to the script thread, and a
    /// command from the frame puts the frame's reply behind a drive that may
    /// itself be waiting for the frame — the reset's listen release, the
    /// permission end and every LSL scene call are frame round trips — so a
    /// command would deadlock the region. This is the same answer to the same
    /// shape of question that `depths` is (Q372): the thread publishes what the
    /// frame needs and the frame reads it, a lock read on both sides and no
    /// round trip.
    ///
    /// The two cells are read in this order and not under one guard, as
    /// [`Self::let_go`] reads them. `HasOrIsLoading` answers true for either
    /// half on its own, so no order turns one half's absence into a false; what
    /// the order does keep is the pair atomic with respect to neither, and an
    /// item admitted between the two reads belongs to a later load exactly as it
    /// does there.
    pub fn has_or_is_loading(&self, item: Uuid) -> bool {
        self.lock_marks().contains_key(&SessionId::Item(item))
            || self.lock_posted().contains_key(&item)
    }

    /// Publish the detect array the session's running event carries (Q494):
    /// the thread calls this where a drive hands an object event's head to
    /// its handler — and only there, because a drive that resumes a parked
    /// handler delivers no head — and the frame answers the ten `llDetected*`
    /// pose and touch-surface reads from it.
    ///
    /// The pin's own read is `m_thisScript?.ScriptState?.RunningEvent
    /// ?.DetectVars` (`LSLSystemAPI.cs` 5198), and `RunningEvent` is set
    /// when a handler starts (`RuntimeState.DoEvent` 468). It is cleared
    /// when the script goes idle to wait for its next event
    /// (`TransitionToWait`, `PhloxExecutionScheduler.cs` 1515, 1518-1519),
    /// at a reset (429) and at a restore (200) — but **not** when its handler
    /// finishes while the script still has work, and not across a sleep's
    /// park and resume: the park goes through `TrackSleep` (3424) and the
    /// resume through `CheckSleepingScripts`' plain-wake case, which puts
    /// the script back on the run queue with `RunningEvent` untouched
    /// (1588-1589), and `DoEvent` sets the next event only at the following
    /// handler's start. So this publication replaces the previous one per
    /// delivered object event and is left standing across everything else —
    /// a sleep's park and resume, a slice, an event the state has no handler
    /// for — exactly as the pin's read does. A session that has published
    /// nothing answers the invalid record, which is what the pin answers with
    /// `RunningEvent == null`.
    ///
    /// Bounded by the same session bounds the marks mirror: an entry goes in
    /// where a live session's drive publishes one and comes out where
    /// [`Self::forget`] retires it, and each entry holds at most the records
    /// one post admitted (`POST_DETECT_RECORDS`, checked at the post before
    /// the copy), so the map adds no bound and no limit id of its own.
    pub fn publish_detect(&self, id: SessionId, detect: DetectVars) {
        let mut detects = self.lock_detects();
        detects.insert(id, Arc::new(detect));
    }

    /// The detect array the session's running event carries, or `None` when
    /// it has published none — the pin's `RunningEvent == null`, which reads
    /// as the invalid record and not as a refusal.
    pub fn detect(&self, id: SessionId) -> Option<Arc<DetectVars>> {
        self.lock_detects().get(&id).cloned()
    }

    /// Publish the adjust handoff the session's running damage event carries
    /// (Q474): the thread calls this where a drive hands an `on_damage` or
    /// `final_damage` head to its handler — and only there, for the same
    /// reason the detect publication is made there — and the handler's
    /// `llAdjustDamage` reads it through the drive's own session, the way
    /// the pin's body reads `RunningEvent` and its detect record's
    /// `AdjustDamage` hook (`LSLSystemAPI.cs` 20143-20155). `None` clears
    /// the session's handoff, as every non-damage head's publication does:
    /// the pin's `RunningEvent` is the timer, the listen or the touch's by
    /// then, and `llAdjustDamage` outside `on_damage` shouts.
    ///
    /// Bounded by the same session bounds the maps mirror: an entry goes in
    /// where a live session's drive publishes one and comes out where
    /// [`Self::forget`] retires it, and each entry holds the kind, at most
    /// one hook arc and no texts, so the map adds no bound and no limit id
    /// of its own.
    pub fn publish_damage(&self, id: SessionId, handoff: Option<DamageHandoff>) {
        let mut damage = self.lock_damage();
        match handoff {
            Some(handoff) => {
                damage.insert(id, handoff);
            }
            None => {
                damage.remove(&id);
            }
        }
    }

    /// The handoff the session's running damage event carries, or `None`
    /// when it carries none — the pin's `RunningEvent == null` or an event
    /// that is not `ON_DAMAGE`, which `llAdjustDamage` answers with its
    /// shout.
    pub fn damage(&self, id: SessionId) -> Option<DamageHandoff> {
        self.lock_damage().get(&id).cloned()
    }

    /// Publish a session's lifecycle (Q509a): the thread calls this wherever
    /// one of the four figures [`ScriptLifecycle`] carries moves, and the
    /// frame's `llGetScriptState` and `llResetOtherScript` handlers read the
    /// item they name from it inside the call a *second* script's drive is
    /// running. The thread is blocked in that call and cannot be asked, so the
    /// thread publishes here the way it publishes the marks and the depths.
    ///
    /// The kinds of site are the ones that move a figure and no more, and
    /// there are seven of them over five kinds; this crate's entry file
    /// `entries/script-state-p4-g12-12b-q509a.md` names each with the
    /// function it belongs to. An admission inserts a fresh lifecycle (the
    /// region start's and the second admission's), a reset clears the
    /// termination and rewrites the owner's flag, a faulted script publishes
    /// its held-with-reason pair, a restored session publishes the row's own
    /// enable and termination, and one queued `ChangeEnabledStatus`
    /// publishes twice: the request recorded under the session's own
    /// sequence, and the applied figure once the pass has taken it up.
    /// [`Self::publish_pending_running`] is the frame's half of that last
    /// one, writing the figure the thread's apply republishes.
    /// `RegionHeld::paused` is written only where a session is constructed, so
    /// no per-drive publication is needed for it and the map holds one entry
    /// per held session however long that session runs. Bounded by
    /// `script.region-held`, the bound the held-session maps mirror.
    pub fn publish_lifecycle(&self, id: SessionId, lifecycle: ScriptLifecycle) {
        let mut lifecycles = self.lock_lifecycles();
        lifecycles.insert(id, lifecycle);
    }

    /// The lifecycle the thread published for `id`, or `None` when it holds no
    /// session for the item. That absence is the pin's own `HasScript`
    /// (`PhloxEngine.cs` 2185-2192, over `m_AllScripts.TryGetValue` at
    /// `PhloxExecutionScheduler.cs` 928-930), and `llGetScriptState` answers
    /// the item's stored `ScriptRunning` flag where it is false
    /// (`LSLSystemAPI.cs` 2934-2938), which is the fallback the frame's handler
    /// takes.
    pub fn lifecycle(&self, id: SessionId) -> Option<ScriptLifecycle> {
        self.lock_lifecycles().get(&id).cloned()
    }

    /// Record a start or stop the frame has queued for `id` and the thread has
    /// not applied yet (Q509a) — the pin's `m_PendingEnable`
    /// (`PhloxExecutionScheduler.cs` 134-138), whose own comment states the
    /// window this closes: "The latest start or stop asked for each script and
    /// not yet applied, under the m_EnableDisableQueue lock. Once
    /// llSetScriptState returns, the script is in the state it set
    /// (llGetScriptState answers it, and llResetOtherScript ignores a script it
    /// just stopped), though this thread applies the request later."
    /// `GetScriptRunning` reads it ahead of the owner's flag (931-936) and
    /// `ProcessEnableDisable` retires it in the request's `finally` once that
    /// request's own `Seq` has been applied (2030-2034).
    ///
    /// Ferroan's queued door cannot open the window on the thread's side — the
    /// command is already in the channel when the frame answers the call that
    /// queued it — so the frame writes the requested value here and the
    /// thread's apply republishes the same one, which is what retires it as the
    /// pin's `finally` does. A refusal writes nothing, so a stop the queue
    /// dropped leaves no pending value standing behind it. An id with no
    /// published lifecycle writes nothing either: the frame's stored-flag
    /// fallback answers there, as the pin's no-engine arm does.
    pub fn publish_pending_running(&self, id: SessionId, running: bool) {
        let mut lifecycles = self.lock_lifecycles();
        if let Some(lifecycle) = lifecycles.get_mut(&id) {
            lifecycle.running = running;
        }
    }

    /// Record a reset the frame has queued for `id` and the thread has not
    /// applied yet (Q509a's review FIX 2): the figures `ResetNow`
    /// (`PhloxExecutionScheduler.cs` 841-903) leaves behind, published at the
    /// moment the call that queued it is answered.
    ///
    /// The pin runs `ResetNow` inside the API call and clears the termination
    /// before returning (`LSLSystemAPI.cs` 2852 → `PhloxEngine.cs`
    /// 2401-2405 → 861-867), so a crash monitor that reads a script, resets it
    /// and reads again in the same handler sees `0/1`. Ferroan's door is queued:
    /// `Scene::scene_reset_other_script` answers as soon as the command is in
    /// the channel, and a read made there would still see the terminated
    /// session. The frame cannot wait for the apply — the reset runs the
    /// engine's listen release and permission end back through the same bridge,
    /// so a frame that blocked would wait behind its own answer — which leaves
    /// the frame writing the figures here and the thread's apply republishing
    /// the applied ones, the same shape [`Self::publish_pending_running`] takes
    /// for a start or stop.
    ///
    /// What is written is `ResetNow`'s own two arms and nothing more. A crashed
    /// script comes back fresh and running: the reason is cleared, the owner's
    /// flag is turned on and `running` answers it (861-867). A script that was
    /// not crashed keeps both figures — `RuntimeState.Reset` turns the flag back
    /// on and the `wasStopped` arm (855-858) puts it back off, so the flag and
    /// the answer over it are what they were, and a reset of a running script
    /// leaves it running. An id with no published lifecycle writes nothing: the
    /// thread holds no session for it, which is `ResetNow`'s own `false` at 844
    /// and the frame's stored-flag fallback.
    ///
    /// The two arms are disjoint, and that is why the `wasStopped` arm is not
    /// mirrored here: 857 reads `wasStopped = !wasCrashed && !GeneralEnable`,
    /// so a session carrying a reason can never take it, and the guard above is
    /// that same `wasCrashed`. Testing the owner's flag instead would be wrong
    /// and not merely redundant — `TerminateWithError` puts `GeneralEnable` off
    /// on the crash itself (3460), so the flag is not a witness of an owner's
    /// stop, and a reset gated on it would leave a crashed script stopped where
    /// 861-867 revives it.
    ///
    /// One figure the pin answers and this record cannot carry is recorded as a
    /// gap and not smoothed over. `GetScriptRunning` (924-939) answers
    /// `m_PendingEnable` ahead of the owner's flag, and `ResetNow` leaves that
    /// entry standing — `ProcessEnableDisable`'s `finally` retires it on the
    /// request's own `Seq` (2030-2034), on a later `DoWork` pass. So a caller
    /// that stops a crashed script and resets it in the same handler reads `0`
    /// at the pin where the figure written here is `1`, and the end state
    /// differs with it: the pin's request lands after the revival and leaves the
    /// script stopped, while Ferroan's usually lands before it, where a crashed
    /// session's flag is already off and there is nothing to stop. Both shapes
    /// arrive in this record as `running = false`, `general_enable = false`,
    /// `terminated = true`, so no figure written here can tell them apart; the
    /// measurement and what closing the gap would take are in
    /// `crates/ferroan-scripting/entries/script-state-p4-g12-12b-q509a.md`. No
    /// pin test covers the sequence — `StoppedScriptResetTests.cs` 291-318 stops
    /// `Target` (35-40), a script that is running — and neither does the row's
    /// recording.
    pub fn publish_reset(&self, id: SessionId) {
        let mut lifecycles = self.lock_lifecycles();
        let Some(lifecycle) = lifecycles.get_mut(&id) else {
            return;
        };
        if lifecycle.terminated {
            lifecycle.terminated = false;
            lifecycle.general_enable = true;
            lifecycle.running = true;
        }
    }

    /// Drop every mark. The thread runs it twice: on `Command::Stop`, and
    /// past the loop's closing brace, which covers every other route the loop
    /// leaves by breaking — the three breaks in the command select where the
    /// channel ends. A frame therefore reads no stale session however the
    /// thread ended; a panic unwinding through a drive is the one exception,
    /// and what it leaves is bounded by the session bounds the map mirrors.
    pub fn clear(&self) {
        let mut marks = self.lock_marks();
        marks.clear();
        let mut depths = self.lock_depths();
        depths.clear();
        self.lock_detects().clear();
        self.lock_damage().clear();
        self.lock_lifecycles().clear();
        // Q841's let-go record goes with the sessions: a thread that has stopped
        // runs no timeslice and answers no call, so nothing reads them again,
        // and the frame's own drain takes `StatsError::Closed` on a post to one.
        // The posted-load counts go with them for the same reason, and ahead of
        // the marks they are read behind: a poster whose load the closed queue
        // dropped has already taken its own count back, and the rest name a
        // thread that no longer runs.
        self.lock_posted().clear();
        self.lock_retired().clear();
    }

    /// The session's run time in seconds at the clock's reading now, or
    /// `None` when no mark is held: the pin's `m_thisScript?.ScriptState`
    /// null answers `0f` only for a script with no state at all, and a
    /// Ferroan session without a mark is the internal mismatch the frame
    /// refuses rather than answer a guess from.
    pub fn runtime_s(&self, id: SessionId) -> Option<f32> {
        let marks = self.lock_marks();
        marks
            .get(&id)
            .map(|mark| mark.total_runtime_s(self.clock.now_ms()))
    }

    /// Reset the session's run time at the reading now: `OtherRuntime` to
    /// 0 and the start to now (`RuntimeState.ResetRuntime`, 565-569).
    /// `false` when no mark is held — the caller's internal mismatch, not
    /// a silent no-op.
    ///
    /// The profiler's two fields are not the run time's and are left alone,
    /// as the pin's `RuntimeState.Reset` (410-447) leaves them: a reset keeps
    /// a script profiling and keeps its peak, so a peak read after a reset
    /// still answers the high-water mark the reset's own zeroing of the usage
    /// cannot lower.
    pub fn reset(&self, id: SessionId) -> bool {
        let mut marks = self.lock_marks();
        match marks.get_mut(&id) {
            None => false,
            Some(mark) => {
                mark.start_ms = self.clock.now_ms();
                mark.other_s = 0.0;
                true
            }
        }
    }

    /// `llGetAndResetTime`'s answer at the reading now — the run time
    /// before the reset — and the reset itself, the pin's two calls
    /// (`LSLSystemAPI.cs` 1939-1944) on one reading: under a frozen clock
    /// the pin's own two reads are the same reading, and a live region
    /// gains no more than its clock's own jitter between them.
    pub fn get_and_reset_s(&self, id: SessionId) -> Option<f32> {
        let mut marks = self.lock_marks();
        let mark = marks.get(&id)?;
        let now_ms = self.clock.now_ms();
        let elapsed = mark.total_runtime_s(now_ms);
        if let Some(mark) = marks.get_mut(&id) {
            mark.start_ms = now_ms;
            mark.other_s = 0.0;
        }
        Some(elapsed)
    }

    /// Fold one completed drive's wall-clock elapsed into the session's
    /// decaying execution time (Q772): the pin's slice-end write
    /// `AddExecutionTime(m_SliceWatch.Elapsed.TotalMilliseconds)` at
    /// `PhloxExecutionScheduler.cs` 1467-1471 — guarded there by
    /// `!terminated && m_NextScript == currentNode`, and a Ferroan drive
    /// that faulted or was replaced has no completed slice to fold in, so
    /// the caller calls this only on a drive that ran — into
    /// `_execMs = (_execMs * 0.9) + (ms * 0.1)` (`Interpreter.cs`
    /// 143-150). An id with no mark folds nothing: the drive's own caller
    /// published the mark before the drive ran, and a drive that outran
    /// its retirement has no script left to account for.
    pub fn note_drive(&self, id: SessionId, ms: f64) {
        let mut marks = self.lock_marks();
        if let Some(mark) = marks.get_mut(&id) {
            mark.exec_ms = (mark.exec_ms * 0.9) + (ms * 0.1);
        }
    }

    /// Publish one live VM memory sample for the session (Q772). The
    /// scene-call entry samples `Script::getUsedMemory` on the script
    /// thread — the counter `ll.GetUsedMemory` reads — and hands it here
    /// before the frame answers the call, the way the pin's `ScriptTotal`
    /// reads `ScriptState.MemInfo.MemoryUsed` at the call it answers
    /// (`PhloxEngine.cs` 2278-2290). An id with no mark publishes nothing:
    /// the four codes read only the region-start sessions the admission
    /// published, and an eval, quanta or rezzed call has no item-keyed
    /// mark to update.
    pub fn note_memory(&self, id: SessionId, used: i32) {
        let mut marks = self.lock_marks();
        if let Some(mark) = marks.get_mut(&id) {
            mark.memory_used = used;
        }
    }

    /// Fold the session's live VM memory into its profiler peak at one of
    /// the pin's three sample points (Q509b). The pin folds in three places
    /// and nowhere else: at the event boundary — the call commented
    /// `// Event boundary` in `PhloxExecutionScheduler.StartEvent`
    /// (`PhloxExecutionScheduler.cs` 3143 at Pin10 `7dbaf74dd6`), whose one
    /// call site is the queue's pop for a `Waiting` script (1847-1858): it
    /// runs before a delivered handler, and before none it resumes, none the
    /// two drains deliver (1545, 2204). Inside the two calls,
    /// `llScriptProfiler` and `llGetSPMaxMemory`. Sampling at every scene call
    /// would read higher, the shape Q772's code-10001 family already diverges
    /// on, so [`SharedRuntime::note_memory`] does not fold. An id with no mark
    /// folds nothing, as the pin's null `ScriptState` answers nothing.
    pub fn sample_memory_peak(&self, id: SessionId, used: i32) {
        let mut marks = self.lock_marks();
        if let Some(mark) = marks.get_mut(&id) {
            mark.fold_peak(used);
        }
    }

    /// `llScriptProfiler(flags)`'s writes for the session (Q509b), the pin's
    /// body at `LSLSystemAPI.cs` 3151-3162 in its own order: fold the usage
    /// at the moment of the call *first*, with the flag still as it was, so a
    /// `PROFILE_NONE` that cleared the flag before sampling would not lose
    /// everything allocated since the last boundary; then, turning profiling
    /// on from off, reset the peak to the usage now; then set the flag; then
    /// fold again under the new flag.
    ///
    /// `on` is the pin's `(flags & PROFILE_SCRIPT_MEMORY) != 0` — bit 0 alone
    /// — so a flag of 3, 5 or -1 turns profiling on and 2, 4 or -2 turns it
    /// off, and the caller does that test. An id with no mark writes nothing,
    /// the pin's `m_thisScript?.ScriptState` null answering with a return.
    pub fn note_profiler_call(&self, id: SessionId, on: bool, used: i32) {
        let mut marks = self.lock_marks();
        if let Some(mark) = marks.get_mut(&id) {
            mark.fold_peak(used);
            if on && !mark.profiling {
                mark.peak_memory = used;
            }
            mark.profiling = on;
            mark.fold_peak(used);
        }
    }

    /// `llGetSPMaxMemory()`'s answer for the session (Q509b): fold the
    /// session's live usage into its peak and answer the peak, the pin's body
    /// at `LSLSystemAPI.cs` 16974-16980. `None` when the thread holds no mark
    /// for the session, which is the pin's `m_thisScript?.ScriptState` null
    /// answering 0 — the caller turns that into the reading the pin gives.
    pub fn memory_peak(&self, id: SessionId, used: i32) -> Option<i32> {
        let mut marks = self.lock_marks();
        let mark = marks.get_mut(&id)?;
        mark.fold_peak(used);
        Some(mark.peak_memory)
    }

    /// Publish the session's posted-event depth at its drive's start
    /// (Q372): the count the pin's `GetEventQueueFreeSpacePercentage`
    /// divides by `MAX_EVENT_QUEUE_SIZE` when the script's own `llHTTPRequest`
    /// asks how full the queue is (`PhloxEngine.cs` 235-243, read through
    /// `HttpQueuePressureSleep`, `LSLSystemAPI.cs` 15225-15236). The thread
    /// publishes what the drive was handed less the head the drive delivers —
    /// the pin's queue has already taken the delivered event out when its
    /// handler runs (`ProcessEventQueue` pops before dispatch, and a post
    /// with no handler never queues at all, `PhloxExecutionScheduler.cs`
    /// 1810-1813) — so the figure a scene call inside the drive reads is the
    /// queue's own less that one. An id with no published depth reads
    /// `None`: the pin answers 1.0 for a script the engine does not run, and
    /// the frame's pressure sleep takes the same reading.
    pub fn note_queue_depth(&self, id: SessionId, depth: usize) {
        let mut depths = self.lock_depths();
        depths.insert(id, depth);
    }

    /// The session's last published posted-event depth, or `None` when the
    /// thread published none — the script the region does not hold, the
    /// reading the pin answers 1.0 for (`PhloxEngine.cs` 237-238).
    pub fn queue_depth(&self, id: SessionId) -> Option<usize> {
        let depths = self.lock_depths();
        depths.get(&id).copied()
    }

    /// Installs or removes the HTTP release hook (Q372's review FIX). The
    /// frame calls this when it installs or removes the request door: the
    /// hook is the door's `forget`, and a reset with no hook releases
    /// nothing, as a world that never registered the module keeps no
    /// requests (`HttpRequestModule.cs` 224-226 registers it on every
    /// region the pin loads).
    pub fn set_http_release_hook(&self, hook: Option<HttpReleaseHook>) {
        *self.lock_http_release() = hook;
    }

    /// The installed hook, for the script thread's reset to call.
    pub(crate) fn http_release_hook(&self) -> Option<HttpReleaseHook> {
        self.lock_http_release().clone()
    }

    /// The engine-side reading behind codes 9, 12 and 10001 for one
    /// group's LSL items (Q772): [`ScriptTotals`] documents the three
    /// figures and the pin's arithmetic behind each.
    ///
    /// Code 11's allowance is deliberately not answered here. The pin
    /// reads it from the inventory loop — one `MemoryInfo.MAX_MEMORY`
    /// (131072) per LSL item the engine holds, another engine's running
    /// script 16384 (`LSLSystemAPI.cs` 11403-11414) — and the engine
    /// holds a fresh script whose `Running` flag is off, loaded without a
    /// `state_entry` (`PhloxExecutionScheduler.cs` 395-405). Ferroan's
    /// region never produces that state: a stored item's `running` is true
    /// on every loaded item and the engine starts none of them stopped, so
    /// the two rules agree on every state both sides reach, and the frame
    /// answers the inventory count because the recording's stopped section
    /// — a held-not-running script beside its running asker — only matches
    /// it (docs/found/Q772.md records the pair and the load-refusal state
    /// neither side's recording reaches).
    pub fn script_totals(&self, items: &[Uuid]) -> ScriptTotals {
        let marks = self.lock_marks();
        let mut totals = ScriptTotals::default();
        let mut time: f32 = 0.0;
        for item in items {
            if let Some(mark) = marks.get(&SessionId::Item(*item)) {
                totals.running += 1;
                time += mark.exec_ms as f32;
                // The pin's sum is an unchecked C# `int` accumulation
                // (`PhloxEngine.cs` 2278-2290 over `MemInfo.MemoryUsed`, an
                // `int` at `MemoryInfo.cs` 29), so it wraps past `i32::MAX`
                // instead of trapping; the frame's code-11 arm wraps its
                // product the same way. `running` stays a plain `+= 1`: it
                // counts the loop's own iterations over the items slice, and
                // the bounds allow a group 100,000,000 of those — 10,000 prims
                // at 10,000 items each — which is short of `i32`'s 2.15e9. The
                // count cannot reach the width where the product can.
                totals.memory_used = totals.memory_used.wrapping_add(mark.memory_used);
            }
        }
        totals.time_s = time / 1000.0;
        totals
    }

    /// The land-stat report's script section, one entry per root (Q742, P5.21):
    /// the pin's `IScriptModule.GetTopObjectStats(mintime, minmemory, out _,
    /// out _)`, whose Phlox half is `PhloxEngine.GetTopObjectStats`
    /// (`Source/Phlox.ScriptEngine/PhloxEngine.cs` 2291-2328 at Pin10
    /// `7dbaf74dd6`) and whose XMR half is `XMREngine.GetTopObjectStats`
    /// (`Source/OpenSim.Region.ScriptEngine.YEngine/XMREngine.cs` 2066-2100).
    /// Ferroan runs one engine, so this is the shape the TASKS.md row means by
    /// "the pin's merge loop over one module's stats".
    ///
    /// `roots` pairs each root's local id with its LSL task-inventory item ids,
    /// the key the pin builds by `ResolveRootLocalId` (`PhloxEngine.cs` 2301)
    /// and which answers zero for a host whose group is missing or deleted; the
    /// frame offers no zero, so the pin's `if (root == 0) continue` (2302) has
    /// no Ferroan counterpart and is not here.
    ///
    /// # The admission filter
    ///
    /// `min_time_ms` and `min_memory` are the report's own two bounds — the
    /// `0.001f` and `1024` `HandleLandStatRequest` passes at 1956 — and the pin
    /// applies them **per script**, not per root: `if (time > mintime || mem >
    /// minmemory)` (2309, and 2080 in the XMR half) sits inside the per-instance
    /// loop and outside the merge, so a script that fails it contributes to
    /// neither figure and a root whose scripts all fail it produces **no entry
    /// at all** — the pin's dictionary simply has no key for it, and the report's
    /// walk never sees it. Both halves of the disjunction are strict, and
    /// `mintime`'s `0.001f` is a millisecond figure against a millisecond
    /// reading, so the bound is one microsecond and not one millisecond.
    ///
    /// The two `out` totals the pin accumulates before the filter (2306-2307)
    /// are not answered: its only call site passes `out _, out _` (1956), so
    /// nothing reads them and a figure no caller can observe is not a figure
    /// this port carries.
    pub fn object_script_stats(
        &self,
        roots: &[(u32, &[Uuid])],
        min_time_ms: f32,
        min_memory: i32,
    ) -> Vec<ObjectScriptStats> {
        let marks = self.lock_marks();
        let mut stats = Vec::new();
        for (local_id, items) in roots {
            let mut time: f32 = 0.0;
            let mut memory: i32 = 0;
            let mut admitted = false;
            for item in *items {
                let Some(mark) = marks.get(&SessionId::Item(*item)) else {
                    continue;
                };
                // The cast to the pin's float, then the filter, then the sum:
                // the same order as 2304-2311, and the same reason — a session
                // the engine holds but that ran for less than a microsecond and
                // holds less than a kilobyte is not in the report.
                let script_ms = mark.exec_ms as f32;
                let script_memory = mark.memory_used;
                if script_ms > min_time_ms || script_memory > min_memory {
                    admitted = true;
                    time += script_ms;
                    // The pin's `sd.memory += mem` (2314) is an unchecked C#
                    // `int` accumulation over a `MemInfo.MemoryUsed` `int`
                    // (`MemoryInfo.cs` 29), so it wraps past `i32::MAX` instead
                    // of trapping; [`Self::script_totals`] wraps the same way
                    // and for the same reason.
                    memory = memory.wrapping_add(script_memory);
                }
            }
            if admitted {
                stats.push(ObjectScriptStats {
                    local_id: *local_id,
                    time_ms: time,
                    memory,
                });
            }
        }
        stats
    }

    /// The pin's `scriptEvents.anytouch` (`SceneObjectGroup.cs` 155:
    /// `touch | touch_end | touch_start`), over the engine's own event indices
    /// (`LSLBuiltins.h`'s `LUAU_LSL_EVENTS`, 3 through 5 for the trio) and
    /// spelled the way `executor::session_subscription_mask` spells them. The
    /// grab path tests a part's aggregated mask against it — the root's own
    /// branch and the child's alike (`SceneObjectGroup.cs` 2975, 2983) and the
    /// non-physical drag's (`SceneObjectGroup.cs` 4930) — to decide whether a
    /// touch opened the 250 ms window a drag must not run inside.
    pub const ANYTOUCH: u64 = (1 << (crate::events::ObjectEvent::TouchStart.index() as u64 - 1))
        | (1 << (crate::events::ObjectEvent::Touch.index() as u64 - 1))
        | (1 << (crate::events::ObjectEvent::TouchEnd.index() as u64 - 1));

    /// Publishes one held session's subscription mask (Q859): the thread calls
    /// it where a session is kept, at every drive's start, at every state change
    /// inside one — that last at the pin's own point, `StateChange` writing the
    /// new state's flags as it runs (`XMRInstBackend.cs` 609), so a script that
    /// changes state and then goes idle leaves the frame on the new word and not
    /// on the event's — and at the two the pin makes at an enable-state change
    /// and at a restore (`PhloxExecutionScheduler.cs` 2074, 374). The last two
    /// carry the *effective* word and not the declared one: `LSLSystemAPI.cs`
    /// 562-569 computes the declared handlers only while the session is enabled
    /// and not paused, and sends zero otherwise, so a stopped script stops
    /// advertising the touch trio and a row restored frozen restores no
    /// subscription either. An id with no mark publishes nothing, as
    /// [`SharedRuntime::note_memory`] does — a session the admission refused or
    /// the thread retired has no subscriptions to carry, and the pin's
    /// `RemoveScriptEvents` (`SceneObjectPart.cs` 3212) leaves the same nothing
    /// behind.
    pub fn publish_subscription(&self, id: SessionId, mask: u64) {
        let mut marks = self.lock_marks();
        if let Some(mark) = marks.get_mut(&id)
            // Q932: the figure moves on the word and not on the call. The
            // thread publishes at every drive's start
            // (`thread.rs` 4703) whether or not anything changed, so a region
            // with running scripts publishes several times a frame and most of
            // those writes are the word the mark already stands. Counting the
            // call would put the figure in the hundreds every second and tell
            // the frame's refresh pass nothing; counting the change tells it
            // exactly when an aggregated mask can have moved.
            && mark.subscription != mask
        {
            mark.subscription = mask;
            self.subscriptions_changed.store(true, Ordering::Release);
        }
    }

    /// Takes the flag that says a subscription word has moved since the last
    /// take (Q932), and answers whether it had. The frame calls this once per
    /// pass and re-derives the contact subscription of every prim it has placed
    /// when the answer is `true`; see the field's entry for what raises the flag
    /// and for why the frame re-derives all of them rather than asking which
    /// moved. Taking it is what makes the signal level-triggered and not
    /// edge-triggered: a pass that takes the flag and then re-derives can be one
    /// frame behind a publish that lands between the take and the mask read —
    /// the mask read inside the derivation already carries the new word, so
    /// nothing is wrong, and the flag stands up again for the next pass, which
    /// derives again and pushes nothing. The lag is one frame on a subscription
    /// refresh and never a stale subscription.
    pub fn take_subscription_change(&self) -> bool {
        self.subscriptions_changed.swap(false, Ordering::AcqRel)
    }

    /// The aggregated subscription mask for one group's LSL items (Q859): the
    /// OR of every held session's published mask over `items`, which is the
    /// pin's `AggregatedScriptEvents` (`SceneObjectPart.cs` 5451-5465) read
    /// for the parts a caller names. An item with no held session contributes
    /// nothing, so a group whose scripts all stopped or never started answers
    /// zero and the grab path admits the drag — the two cases the inventory
    /// test this replaces could not tell apart.
    pub fn subscription_mask(&self, items: &[Uuid]) -> u64 {
        let marks = self.lock_marks();
        let mut mask = 0u64;
        for item in items {
            if let Some(mark) = marks.get(&SessionId::Item(*item)) {
                mask |= mark.subscription;
            }
        }
        mask
    }

    fn lock_marks(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, RuntimeMark>> {
        self.marks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
    fn lock_depths(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, usize>> {
        self.depths
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_detects(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, Arc<DetectVars>>> {
        self.detects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_http_release(&self) -> std::sync::MutexGuard<'_, Option<HttpReleaseHook>> {
        self.http_release
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_damage(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, DamageHandoff>> {
        self.damage
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_lifecycles(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, ScriptLifecycle>> {
        self.lifecycles
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_retired(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, LetGo>> {
        self.retired
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_posted(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, PostedLoads>> {
        self.posted
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// A frozen runtime at a base reading, for the arithmetic tests.
    fn frozen_runtime(base: u64) -> Arc<SharedRuntime> {
        let runtime = SharedRuntime::new(Instant::now());
        runtime.clock.freeze(Some(base));
        runtime
    }

    /// The pin's `TotalRuntime` float arithmetic, against the values the
    /// committed recording carries (`fixtures/time-row/measurements.txt`,
    /// `runtime` section — the first round's probe.cs, committed as
    /// `tools/time-oracle`; the pin's own engine answers the same spans
    /// as `fixtures/script-oracle/time.txt`'s `engine-read` lines): each
    /// `now` against the same `start` of 1_000_000, the bits the
    /// recording's `BitConverter.SingleToInt32Bits` printed.
    #[test]
    fn the_runtime_arithmetic_is_the_pins_float_arithmetic() {
        let runtime = frozen_runtime(1_000_000);
        let id = SessionId::Item(Uuid::nil());
        runtime.mark(id, 1_000_000);
        let cases: [(u64, u32); 6] = [
            (1_000_000, 0x0000_0000),  // 0
            (1_002_500, 0x4020_0000),  // 2.5
            (1_000_750, 0x3f40_0000),  // 0.75
            (1_090_061, 0x42b4_1f3b),  // 90.061
            (17_779_717, 0x4683_176f), // 16779.717
            (18_779_717, 0x468a_e76f), // 17779.717
        ];
        for (now, bits) in cases {
            runtime.clock.freeze(Some(now));
            let got = runtime.runtime_s(id).expect("the mark is held");
            assert_eq!(
                got.to_bits(),
                bits,
                "the runtime at {now} is {got:?}, bits {:#x}, not the pin's {bits:#x}",
                got.to_bits()
            );
        }
    }

    /// A mark whose run time was carried in (the pin's restore shape,
    /// `SerializedRuntimeState.cs` 353) adds to the live span: the
    /// recording's `runtime` section measures
    /// `100.25 + 2.5 = 102.75` at bits `42cd8000`.
    #[test]
    fn a_carried_runtime_adds_to_the_live_span() {
        let runtime = frozen_runtime(1_000_000);
        let id = SessionId::Item(Uuid::nil());
        runtime.mark(id, 1_000_000);
        // The pin's restore path sets `OtherRuntime` directly; Q802's
        // restore publishes a fresh mark with it at zero until P4.27b
        // carries the earlier sessions' seconds, so the test drives the
        // arithmetic through the mark itself.
        {
            let mut marks = runtime.lock_marks();
            marks.get_mut(&id).expect("the mark").other_s = 100.25;
        }
        runtime.clock.freeze(Some(1_002_500));
        let got = runtime.runtime_s(id).expect("the mark is held");
        assert_eq!(got.to_bits(), 0x42cd_8000, "100.25 + 2.5 lost bits");
    }

    /// A clock moved backwards wraps the subtraction the way C#'s
    /// unchecked `UInt64` does — the pin's shape for the same move.
    #[test]
    fn a_backwards_clock_wraps_like_the_pins_unchecked_subtraction() {
        let runtime = frozen_runtime(2_000_000);
        let id = SessionId::Item(Uuid::nil());
        runtime.mark(id, 1_000_000);
        runtime.clock.freeze(Some(500_000));
        let got = runtime.runtime_s(id).expect("the mark is held");
        assert!(got.is_finite() && got > 1e15, "the wrap lost: {got}");
        let wrapped = 500_000u64.wrapping_sub(1_000_000);
        assert_eq!(got, 0.0 + (wrapped as f32) / 1000.0);
    }

    /// `get_and_reset_s` answers the span before the reset and leaves the
    /// mark starting at the same reading, exactly 0 after; `reset` alone
    /// leaves it 0 too.
    #[test]
    fn the_reset_answers_the_span_and_leaves_zero() {
        let runtime = frozen_runtime(1_000_000);
        let id = SessionId::Item(Uuid::nil());
        runtime.mark(id, 1_000_000);
        runtime.clock.freeze(Some(1_002_500));
        assert_eq!(runtime.get_and_reset_s(id), Some(2.5));
        assert_eq!(runtime.runtime_s(id), Some(0.0));
        runtime.clock.freeze(Some(1_090_061));
        assert_eq!(runtime.runtime_s(id), Some(87.561f32));
        runtime.reset(id);
        assert_eq!(runtime.runtime_s(id), Some(0.0));
    }

    /// The published detect array follows its session the way the marks do
    /// (Q494), and both of its retirement paths are calls the thread's own
    /// teardown makes: [`SharedRuntime::forget`] from `close_faulted` and the
    /// derez routes, [`SharedRuntime::clear`] from the command loop's closing
    /// arm. So this asserts the removal rather than a second implementation of
    /// it, with a bystander session beside each one: a frame reading a retired
    /// session's records would answer a touch that ended, and a map that kept
    /// them would grow with every session the region ever held.
    #[test]
    fn the_detect_array_follows_its_session() {
        let runtime = frozen_runtime(1_000_000);
        let a = SessionId::Item(Uuid::from_u128(494_001));
        let b = SessionId::Rez(7);
        assert_eq!(
            runtime.detect(a),
            None,
            "a session that published nothing answers none"
        );
        runtime.publish_detect(
            a,
            DetectVars::one(DetectRecord {
                key: "00000000-0000-0000-0000-000000000494".to_owned(),
                ..DetectRecord::default()
            }),
        );
        runtime.publish_detect(b, DetectVars::empty());
        assert_eq!(runtime.detect(a).expect("the array").len(), 1);
        assert!(
            runtime.detect(b).expect("the array").is_empty(),
            "an empty publication is an entry of its own and not an absence"
        );
        runtime.forget(a);
        assert_eq!(
            runtime.detect(a),
            None,
            "forget left the retired session's records standing"
        );
        assert!(
            runtime.detect(b).expect("the array").is_empty(),
            "forget took a bystander's array out with it"
        );
        // The id comes back as a new session, and what it answers is what its
        // own drive published: the key differs from the retired session's, so
        // a stale entry would answer the old record instead of none.
        runtime.publish_detect(
            a,
            DetectVars::one(DetectRecord {
                key: "00000000-0000-0000-0000-000000000495".to_owned(),
                ..DetectRecord::default()
            }),
        );
        let admitted = runtime.detect(a).expect("the re-admitted array");
        assert_eq!(admitted.len(), 1);
        assert_eq!(
            admitted.key(0),
            "00000000-0000-0000-0000-000000000495",
            "the re-admitted id answers the retired session's record"
        );
        runtime.clear();
        assert_eq!(runtime.detect(a), None, "clear left the records standing");
        assert_eq!(runtime.detect(b), None, "clear left the records standing");
    }

    /// An id with no mark answers `None` on every read, and `forget` and
    /// `clear` retire what was published.
    #[test]
    fn the_marks_follow_the_sessions() {
        let runtime = frozen_runtime(1_000_000);
        let a = SessionId::Item(Uuid::from_u128(510_001));
        let b = SessionId::Rez(7);
        assert_eq!(runtime.runtime_s(a), None);
        runtime.mark(a, 1_000_000);
        runtime.mark(b, 1_000_000);
        runtime.clock.freeze(Some(1_001_000));
        assert_eq!(runtime.runtime_s(a), Some(1.0));
        assert_eq!(runtime.runtime_s(b), Some(1.0));
        runtime.forget(a);
        assert_eq!(runtime.runtime_s(a), None);
        assert_eq!(runtime.runtime_s(b), Some(1.0));
        runtime.clear();
        assert_eq!(runtime.runtime_s(b), None);
    }

    /// A poster that puts the mark in *after* the record it stood behind left
    /// takes its own mark back on the last count-out (Q841's tenth self-review
    /// pass).
    ///
    /// [`PostedLoads::placeholder`] answers whether the standing mark is one
    /// these postings put, and the answer is kept on the entry because only a
    /// poster that finds the cell vacant can tell a session's record from a
    /// sibling's. One case the answer was not asked about: the entry can be
    /// created while a **live session's** record stands, so the creating poster
    /// answers false and is right at that moment, and the record can then leave
    /// through [`SharedRuntime::forget`] — which takes the mark back and leaves
    /// the posting's count standing — before a second poster finds the cell
    /// vacant and puts a mark of its own in. The bit read false of a mark the
    /// entry's own posters had put, so the last count-out reclaimed nothing and
    /// one entry of growth was left in [`SharedRuntime::marks`] with no session
    /// and no posting behind it, which is the growth the third pass's bit and
    /// the fourth pass's latch were each added to take back and neither could
    /// take back in this order.
    ///
    /// The probe is at this cell and not behind a thread on purpose, and the
    /// limit of what it witnesses is stated for that reason. The arithmetic is
    /// the runtime's and the three steps are ordered here rather than left to a
    /// worker's command order; whether a frame posts the second load inside the
    /// window between a session's retirement and the first replacement's
    /// count-out is a question about the queue's ordering and not about this
    /// cell, and a thread-level probe cannot order it either — parking the
    /// worker to hold the first replacement's command open also stops the
    /// retirement that has to run in between. What the probe does witness is
    /// the reclaim's own reading, and the growth is bounded here whatever the
    /// window's width: [`SharedRuntime::marks`] mirrors the sessions the thread
    /// holds, and this is an entry that mirrors none.
    #[test]
    fn a_poster_that_inserts_after_the_record_it_stood_behind_left_takes_its_own_back() {
        let runtime = frozen_runtime(1_000_000);
        let item = Uuid::from_u128(0x841_0a14);
        let id = SessionId::Item(item);

        // The record a live session's admission published, and the poster that
        // stands behind it and puts none of its own in.
        runtime.mark(id, 1_000_000);
        runtime.admit_posted(item, 1_000_000);
        assert!(
            runtime.runtime_s(id).is_some(),
            "the session's record is standing before the poster reads it"
        );
        assert!(
            runtime.posted_load_outstanding(item),
            "the poster's load is counted behind the record"
        );

        // The session ends. `forget` takes its record, its sleep depth and its
        // published arrays back, and leaves the posting's count standing — the
        // two cells are retired by different calls, which is the whole of the
        // window this probe orders.
        runtime.forget(id);
        assert_eq!(runtime.runtime_s(id), None, "the session's record left");
        assert!(
            runtime.posted_load_outstanding(item),
            "the count outlives the record it was posted behind"
        );

        // A second poster for the same item finds the cell vacant and puts a
        // mark of its own in, behind the entry the first poster created.
        runtime.admit_posted(item, 1_000_000);
        assert!(
            runtime.runtime_s(id).is_some(),
            "the second poster's mark is standing"
        );

        // Both loads are then refused, in the order the worker took them up,
        // and neither was admitted: the latch is false and the reclaim reads the
        // bit alone.
        runtime.un_admit_posted(item, false);
        runtime.un_admit_posted(item, false);
        assert!(
            !runtime.posted_load_outstanding(item),
            "the entry the two refusals emptied is still in `posted`"
        );
        assert_eq!(
            runtime.runtime_s(id),
            None,
            "the second poster's mark stands with no session and no posting \
             behind it, and nothing is left that would call `forget` for the \
             item: a sweep clears the retirement entry and `end_session` returns \
             early with no session to end"
        );
    }

    /// The review's overlap with the probe above: a failed replacement under
    /// an admission the entry still remembers (Q841's review FIX at
    /// `8575615eb1`).
    ///
    /// The probe above leaves the record and the posting's count in the same
    /// order, and the entry it leaves behind has never been admitted, so its
    /// latch is false and the reclaim reads the bit alone. This adds the one
    /// step the review at `8575615eb1` names: an admission **did** run for the
    /// item and counted out while a sibling poster still stood, so the entry
    /// keeps standing with the latch raised — and then the session it admitted
    /// ends, a replacement finds the cell vacant and puts a placeholder of its
    /// own in, and the sibling's refusal and the replacement's refusal are the
    /// last two count-outs. The entry then reads `placeholder` for a mark its
    /// own posters put and `admitted` for a session that is gone, and the
    /// reclaim takes the second half's word over the first's: the placeholder
    /// stands with no session and no posting behind it, which is one entry of
    /// growth in [`SharedRuntime::marks`] per departed item, and
    /// [`SharedRuntime::let_go`] reads it as an admission and so records an
    /// end for an item the thread never held.
    ///
    /// The four steps are ordered here rather than left to a worker's command
    /// order, for the reason the probe above gives and for one this adds: the
    /// overlap needs a posting's count to be raised by the frame thread while
    /// a *later* command on the worker's one channel is still to be taken up,
    /// and a post's raise and its command share one submission, so no order of
    /// the channel puts a sibling's refusal after a replacement's posting. The
    /// review's own run reached the state through the thread; what it reached
    /// it in is the reading below, and this cell is where that reading is
    /// decided.
    #[test]
    fn a_failed_replacement_under_a_remembered_admission_takes_its_own_placeholder_back() {
        let runtime = frozen_runtime(1_000_000);
        let item = Uuid::from_u128(0x841_0b15);
        let id = SessionId::Item(item);

        // Two posters stand behind the item before the worker takes either up:
        // the load that is admitted, and its sibling, whose refusal is the
        // count-out that keeps the entry standing past the admission.
        runtime.admit_posted(item, 1_000_000);
        runtime.admit_posted(item, 1_000_000);
        assert!(
            runtime.posted_load_outstanding(item),
            "both posters stand behind the item"
        );

        // The worker takes the first up and admits it. The session's own record
        // replaces the placeholder, the latch goes in, and the sibling's count
        // is what leaves the entry standing.
        runtime.mark(id, 1_000_000);
        runtime.un_admit_posted(item, true);
        assert!(
            runtime.runtime_s(id).is_some(),
            "the admitted session's record is standing"
        );
        assert!(
            runtime.posted_load_outstanding(item),
            "the sibling's count keeps the entry standing past the admission"
        );

        // The object leaves and its unload runs: `end_session` retires the
        // session's record and leaves the sibling's count standing, which is
        // the window the probe above orders and this one adds the admission to.
        runtime.forget(id);
        assert_eq!(runtime.runtime_s(id), None, "the session's record left");

        // A replacement is posted while the sibling is still queued. It finds
        // the cell vacant and puts a placeholder of its own in behind an entry
        // that remembers the admission above.
        runtime.admit_posted(item, 1_000_000);
        assert!(
            runtime.runtime_s(id).is_some(),
            "the replacement's placeholder is standing"
        );

        // The sibling's load and the replacement's are both refused — the
        // held-session limit in the thread's form — and neither was admitted.
        runtime.un_admit_posted(item, false);
        runtime.un_admit_posted(item, false);
        assert!(
            !runtime.posted_load_outstanding(item),
            "the entry the admission and the two refusals emptied is still in `posted`"
        );
        assert_eq!(
            runtime.runtime_s(id),
            None,
            "the replacement's placeholder stands with no session and no posting \
             behind it: the entry still remembers the earlier session's admission, \
             and the reclaim reads that memory instead of the mark that stands"
        );
    }

    /// The posted-event depths follow the sessions the way the marks do
    /// (Q372): an id with no published depth reads `None` — the pin's 1.0
    /// for a script the engine does not run (`PhloxEngine.cs` 237-238) — a
    /// drive's publication replaces the previous one, and a retire or a stop
    /// drops it, so a frame reading a retired session's depth answers the
    /// not-run reading rather than a stale queue.
    #[test]
    fn the_queue_depths_follow_the_sessions() {
        let runtime = frozen_runtime(1_000_000);
        let a = SessionId::Item(Uuid::from_u128(372_001));
        let b = SessionId::Item(Uuid::from_u128(372_002));
        assert_eq!(runtime.queue_depth(a), None);
        runtime.note_queue_depth(a, 63);
        runtime.note_queue_depth(b, 0);
        assert_eq!(runtime.queue_depth(a), Some(63));
        assert_eq!(runtime.queue_depth(b), Some(0));
        runtime.note_queue_depth(a, 12);
        assert_eq!(runtime.queue_depth(a), Some(12));
        runtime.forget(a);
        assert_eq!(runtime.queue_depth(a), None);
        assert_eq!(runtime.queue_depth(b), Some(0));
        runtime.clear();
        assert_eq!(runtime.queue_depth(b), None);
    }

    /// The Q772 engine arithmetic against the pin's own formulas, which the
    /// recording's verdicts cannot carry: the decaying execution time the
    /// slice-end write folds in (`Interpreter.AddExecutionTime`,
    /// `_execMs = (_execMs * 0.9) + (ms * 0.1)`, `Interpreter.cs` 143-150,
    /// written at `PhloxExecutionScheduler.cs` 1467-1471), the live memory
    /// sample the scene-call funnel publishes (`PhloxEngine.cs` 2278-2290
    /// over `MemInfo.MemoryUsed`), and the group sum `ScriptTotal` answers
    /// codes 9, 12 and 10001 from (`LSLSystemAPI.cs` 11402 divides the
    /// summed milliseconds by 1000.0f). Every expected figure is the pin's
    /// formula hand-computed from a zero mark, so a fold that accumulated
    /// instead of decaying, a sample charged to the wrong group member, or a
    /// sum reading the wrong field fails here even though the positive
    /// verdicts would still hold. The faulted-drive guard is the caller's,
    /// not this function's — `note_drive` folds whatever it is handed, and
    /// the thread calls it only on a drive that ran (its doc comment and
    /// `docs/found/Q772.md` record the pin's `!terminated &&
    /// m_NextScript == currentNode` guard it mirrors).
    #[test]
    fn the_accounting_folds_the_pins_arithmetic_per_session() {
        let runtime = frozen_runtime(1_000_000);
        let item_a = Uuid::from_u128(77_200);
        let item_b = Uuid::from_u128(77_201);
        let item_unmarked = Uuid::from_u128(77_202);
        let a = SessionId::Item(item_a);
        let b = SessionId::Item(item_b);
        let unmarked = SessionId::Item(item_unmarked);
        runtime.mark(a, 1_000_000);
        runtime.mark(b, 1_000_000);

        // An id with no mark folds and publishes nothing: the drive's own
        // caller published the mark, and a session retired mid-drive has no
        // script left to account for.
        runtime.note_drive(unmarked, 500.0);
        runtime.note_memory(unmarked, 8192);

        // Two completed drives of 100 ms each. From a zero mark the first
        // folds 0.0 * 0.9 + 100 * 0.1 = 10.0 and the second 10.0 * 0.9 +
        // 100 * 0.1 = 19.0 — a decay, not the 200.0 an accumulating fold
        // leaves and not the 100.0 a non-decaying write leaves. b's drive
        // never folded, so its figure stays zero beside a's.
        runtime.note_drive(a, 100.0);
        runtime.note_drive(a, 100.0);
        // The memory sample lands on the session it was published for and
        // only there: charged to b instead of a, the group's sum would
        // still read positive and the recording's verdict could not tell.
        runtime.note_memory(a, 4096);

        {
            let marks = runtime.lock_marks();
            assert_eq!(marks[&a].exec_ms, 19.0, "the fold is not the pin's decay");
            assert_eq!(marks[&b].exec_ms, 0.0, "b's unfelt drive folded");
            assert_eq!(marks[&a].memory_used, 4096);
            assert_eq!(marks[&b].memory_used, 0, "the sample left its session");
            assert!(
                !marks.contains_key(&unmarked),
                "an id with no mark published a session"
            );
        }

        // The group sum the frame answers from: a and b held, a folded and
        // published, b neither. time_s is the summed milliseconds cast to
        // the pin's float and divided by 1000.0f.
        let totals = runtime.script_totals(&[item_a, item_b]);
        assert_eq!(totals.running, 2);
        assert_eq!(totals.memory_used, 4096);
        assert_eq!(totals.time_s, 19.0f32 / 1000.0);

        // An id with no mark contributes nothing to any of the three.
        let none = runtime.script_totals(&[item_unmarked]);
        assert_eq!(none.running, 0);
        assert_eq!(none.time_s, 0.0);
        assert_eq!(none.memory_used, 0);
    }

    /// The group's memory sum wraps the way the pin's unchecked `int`
    /// accumulation wraps (`PhloxEngine.cs` 2278-2290 over the `int
    /// MemoryUsed` at `MemoryInfo.cs` 29): two samples whose sum passes
    /// `i32::MAX` answer the wrapped figure — `-2_147_483_647`, `i32::MIN`
    /// plus one — where a plain `+=` panics in debug and in the
    /// overflow-checks release, the two profiles the pin never traps in.
    /// The expected figure is the literal, not a second `wrapping_add`, so
    /// the test pins the number and not the operation. A plain `+=` fails
    /// it in both of those profiles; plain release wraps identically and
    /// cannot tell the two apart, which is where the divergence lives.
    #[test]
    fn the_memory_sum_wraps_like_the_pins_unchecked_int() {
        let runtime = frozen_runtime(1_000_000);
        let item_a = Uuid::from_u128(77_210);
        let item_b = Uuid::from_u128(77_211);
        let a = SessionId::Item(item_a);
        let b = SessionId::Item(item_b);
        runtime.mark(a, 1_000_000);
        runtime.mark(b, 1_000_000);
        runtime.note_memory(a, i32::MAX);
        runtime.note_memory(b, 2);
        let totals = runtime.script_totals(&[item_a, item_b]);
        assert_eq!(
            totals.memory_used, -2_147_483_647,
            "the sum did not wrap the way the pin's unchecked int sum does"
        );
        assert_eq!(totals.running, 2, "the wrap lost a held session");
    }

    /// The land-stat report's script section, and the **unit rule** its rows are
    /// compared against the C# server's under (Q742, P5.21). One held session
    /// folded to 19.0 ms reads two ways: `ScriptTotals::time_s` divides it by
    /// 1000.0f as `LSLSystemAPI`'s `ScriptTotal` does (`LSLSystemAPI.cs` 11402)
    /// and answers 0.019, while [`SharedRuntime::object_script_stats`] carries it
    /// undivided as `EstateManagementModule.cs` 2072 writes it to
    /// `LandStatReportItem.Score` and answers 19.0. Both figures come from the
    /// same `RuntimeMark::exec_ms`, so the two servers' `Score` columns are the
    /// same quantity in two units and neither is a correction of the other.
    ///
    /// The test also carries the filter's strictness on the time half: a bound
    /// the mark **equals** admits nothing, because `PhloxEngine.cs` 2309 tests
    /// `time > mintime` and not `>=`.
    #[test]
    fn the_reports_figure_is_milliseconds_and_its_bounds_are_strict() {
        let runtime = frozen_runtime(1_000_000);
        let item = Uuid::from_u128(74_204);
        let session = SessionId::Item(item);
        runtime.mark(session, 1_000_000);
        runtime.note_drive(session, 100.0);
        // 0.0 * 0.9 + 100 * 0.1 = 10.0, then 10.0 * 0.9 + 100 * 0.1 = 19.0:
        // the decay's own figure, exact in binary, so the bound test below is
        // against a number and not against a rounding.
        runtime.note_drive(session, 100.0);

        let items = [item];
        // The report's own bound is `0.001f` (`EstateManagementModule.cs` 1956),
        // a millisecond figure against a millisecond reading: one microsecond.
        let admitted = runtime.object_script_stats(&[(744, &items[..])], 0.001, 1024);
        assert_eq!(admitted.len(), 1, "a 19 ms session was not admitted");
        assert_eq!(admitted[0].time_ms, 19.0, "the milliseconds reading moved");
        assert_eq!(admitted[0].local_id, 744, "the root id was not carried");

        let totals = runtime.script_totals(&items);
        assert_eq!(
            totals.time_s,
            19.0f32 / 1000.0,
            "the seconds reading moved with the milliseconds one"
        );

        // The same mark against a bound it equals: strict, so nothing is
        // admitted and the root answers no entry at all.
        let at_bound = runtime.object_script_stats(&[(744, &items[..])], 19.0, 0);
        assert!(
            at_bound.is_empty(),
            "the time bound admitted a script that only equals it"
        );
    }

    /// The admission filter is **per script** and not per root
    /// (`PhloxEngine.cs` 2309 sits inside the per-instance loop and outside the
    /// merge at 2311-2325), so a session the engine holds but that fails both
    /// halves contributes to neither figure, and a root whose scripts all fail
    /// answers **no entry** — the pin's dictionary has no key for it, which is
    /// the whole of the report's skip.
    #[test]
    fn the_reports_admission_filter_is_per_script_and_drops_a_root_that_fails() {
        let runtime = frozen_runtime(1_000_000);
        let loud_item = Uuid::from_u128(74_201);
        let quiet_item = Uuid::from_u128(74_202);
        let loud = SessionId::Item(loud_item);
        let quiet = SessionId::Item(quiet_item);
        runtime.mark(loud, 1_000_000);
        runtime.note_drive(loud, 100.0);
        runtime.note_drive(loud, 100.0);
        runtime.note_memory(loud, 4096);
        // Held, silent, and on the same root: 0.0 ms and 0 bytes.
        runtime.mark(quiet, 1_000_000);

        let items = [loud_item, quiet_item];
        let stats = runtime.object_script_stats(&[(742, &items[..])], 0.001, 1024);
        assert_eq!(stats.len(), 1, "the root did not answer one entry");
        assert_eq!(stats[0].time_ms, 19.0, "the silent script added time");
        assert_eq!(stats[0].memory, 4096, "the silent script added memory");

        // The silent session alone on a root of its own: held, and still no
        // entry. `script_totals` counts it as running; the report does not see
        // it, and the two readings are not in conflict.
        let alone = [quiet_item];
        assert!(
            runtime
                .object_script_stats(&[(746, &alone[..])], 0.001, 1024)
                .is_empty(),
            "a held silent session answered an entry"
        );
        assert_eq!(
            runtime.script_totals(&alone).running,
            1,
            "the held session was not held"
        );
    }

    /// Both bounds are strict and the memory one is the report's `1024` bytes
    /// (`EstateManagementModule.cs` 1956): a script at the bound is out and one
    /// byte over it is in, which is the only pair of figures that tells `>` from
    /// `>=` on the memory half.
    #[test]
    fn the_memory_bound_is_strict_at_the_reports_1024_bytes() {
        let runtime = frozen_runtime(1_000_000);
        let item = Uuid::from_u128(74_203);
        let session = SessionId::Item(item);
        runtime.mark(session, 1_000_000);
        runtime.note_memory(session, 1024);
        let items = [item];

        assert!(
            runtime
                .object_script_stats(&[(743, &items[..])], 0.001, 1024)
                .is_empty(),
            "a script at the memory bound was admitted"
        );
        let over = runtime.object_script_stats(&[(743, &items[..])], 0.001, 1023);
        assert_eq!(over.len(), 1, "a script over the bound was not admitted");
        assert_eq!(over[0].memory, 1024, "the admitted figure moved");
    }

    /// The report's memory sum wraps the way the pin's unchecked `int`
    /// accumulation wraps, for the reason
    /// `the_memory_sum_wraps_like_the_pins_unchecked_int` gives. The expected
    /// figure is the literal and not a second `wrapping_add`, so the test pins
    /// the number and not the operation.
    #[test]
    fn the_reports_memory_sum_wraps_like_the_pins_unchecked_int() {
        let runtime = frozen_runtime(1_000_000);
        let item_a = Uuid::from_u128(74_205);
        let item_b = Uuid::from_u128(74_206);
        let a = SessionId::Item(item_a);
        let b = SessionId::Item(item_b);
        runtime.mark(a, 1_000_000);
        runtime.mark(b, 1_000_000);
        runtime.note_memory(a, i32::MAX);
        // Over the bound, so both are admitted and the sum is the one that
        // passes `i32::MAX`.
        runtime.note_memory(b, 2048);
        let items = [item_a, item_b];
        let stats = runtime.object_script_stats(&[(745, &items[..])], 0.001, 1024);
        assert_eq!(stats.len(), 1, "the root did not answer one entry");
        assert_eq!(
            stats[0].memory, -2_147_481_601,
            "the sum did not wrap the way the pin's unchecked int sum does"
        );
    }

    /// The freeze lifts with `None`: the reading falls back to the epoch
    /// basis, small and growing, where the frozen value was large.
    #[test]
    fn the_freeze_lifts() {
        let runtime = SharedRuntime::new(Instant::now());
        runtime.clock.freeze(Some(9_000_000_000));
        assert_eq!(runtime.now_ms(), 9_000_000_000);
        runtime.clock.freeze(None);
        let live = runtime.now_ms();
        assert!(
            live < 60_000,
            "the unfrozen reading is {live} ms, not the thread's own"
        );
    }

    /// The measurement oracle's committed recording —
    /// `fixtures/time-row/measurements.txt`, written by `tools/time-oracle`
    /// at the pin its header names — matched against every literal the Time
    /// row's tests hold: each `wall`, `truncate`, `runtime` and `order`
    /// line is re-driven through the production answers and compared with
    /// the recording's own values, and the file's SHA-256 against the
    /// digest committed beside it, so neither side moves without the other
    /// failing. The test lives in this module because the carried-runtime
    /// line needs `lock_marks`, private here; `time_replay.rs` ties the
    /// getters line's four literals beside its own constants. The `winid`
    /// and `culture` sections are evidence for the deviations the crate
    /// README and this row's found doc name, and no literal cites them.
    #[test]
    fn the_time_row_measurements_match_every_literal() {
        use crate::{
            WallNow, ZoneLookup, date_text, gmt_seconds, lookup_zone, timestamp_text, unix_seconds,
            wallclock_seconds,
        };
        use chrono::Timelike;
        use sha2::Digest;
        use std::path::Path;

        let text = include_str!("../../../fixtures/time-row/measurements.txt");

        // The digest: the file moved only together with its digest.
        let digest = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/time-row/measurements.sha256"),
        )
        .expect("the measurement's digest");
        let mut hasher = sha2::Sha256::new();
        hasher.update(text.as_bytes());
        let computed: String = hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            digest,
            format!("{computed}\n"),
            "the measurement moved without its digest"
        );

        // The sections: comment lines describe, and `# section <name>`
        // opens one.
        let mut sections: Vec<(&str, Vec<&str>)> = Vec::new();
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("# section ") {
                sections.push((name, Vec::new()));
            } else if line.starts_with('#') || line.trim().is_empty() {
                continue;
            } else {
                sections
                    .last_mut()
                    .expect("a section header precedes every line")
                    .1
                    .push(line);
            }
        }
        let section = |name: &str| -> Vec<&str> {
            sections
                .iter()
                .find(|(n, _)| *n == name)
                .unwrap_or_else(|| panic!("the measurement holds no {name} section"))
                .1
                .clone()
        };
        fn value<'a>(line: &'a str, key: &str) -> &'a str {
            for word in line.split(' ') {
                if let Some(rest) = word.strip_prefix(key)
                    && let Some(found) = rest.strip_prefix('=')
                {
                    return found;
                }
            }
            panic!("the line holds no {key}=: {line}");
        }
        fn words(line: &str) -> Vec<&str> {
            line.split(' ').filter(|word| !word.is_empty()).collect()
        }
        fn bits(hex: &str) -> u32 {
            u32::from_str_radix(hex, 16).unwrap_or_else(|e| panic!("bad bits {hex}: {e}"))
        }
        fn floats(spelling: &str) -> f32 {
            spelling
                .parse()
                .unwrap_or_else(|e| panic!("bad float {spelling}: {e}"))
        }
        fn instant(spelling: &str) -> WallNow {
            let parsed = chrono::DateTime::parse_from_rfc3339(spelling)
                .unwrap_or_else(|e| panic!("the measurement's instant {spelling}: {e}"));
            let utc = parsed.with_timezone(&chrono::Utc);
            WallNow {
                secs: utc.timestamp(),
                nanos: utc.nanosecond(),
            }
        }

        let la = match lookup_zone("America/Los_Angeles") {
            ZoneLookup::Known(zone) => zone,
            other => panic!("the IANA id did not resolve: {other:?}"),
        };

        // The wall section: the ten seam instants, the GMT bit case and
        // the getters section's injected instant, each re-derived.
        let wall = section("wall");
        assert_eq!(wall.len(), 12, "the wall section's line count moved");
        for line in wall {
            if let Some(rest) = line.strip_prefix("getters ") {
                let now = instant(value(rest, "ts"));
                assert_eq!(
                    timestamp_text(now),
                    value(rest, "ts"),
                    "the timestamp at {line}"
                );
                assert_eq!(date_text(now), value(rest, "date"), "the date at {line}");
                assert_eq!(
                    gmt_seconds(now).to_bits(),
                    bits(value(rest, "gmtbits")),
                    "the GMT clock at {line}"
                );
                assert_eq!(
                    floats(value(rest, "gmt")).to_bits(),
                    bits(value(rest, "gmtbits")),
                    "the GMT value's own bits at {line}"
                );
                assert_eq!(
                    unix_seconds(now),
                    value(rest, "unix")
                        .parse::<i32>()
                        .expect("the Unix seconds"),
                    "the Unix seconds at {line}"
                );
                continue;
            }
            let line_words = words(line);
            if line_words[0] == "gmt" && line_words[1] == "ms" {
                let now = instant(line_words[2]);
                assert_eq!(
                    gmt_seconds(now).to_bits(),
                    bits(value(line, "bits")),
                    "the GMT ms case at {line}"
                );
                assert_eq!(
                    floats(value(line, "val")).to_bits(),
                    bits(value(line, "bits")),
                    "the GMT ms value's own bits at {line}"
                );
                continue;
            }
            let now = instant(line_words[0]);
            assert_eq!(
                wallclock_seconds(now, Some(&la)).to_bits(),
                floats(value(line, "la")).to_bits(),
                "the Pacific wall clock at {line}"
            );
            assert_eq!(
                wallclock_seconds(now, None).to_bits(),
                floats(value(line, "utc")).to_bits(),
                "the UTC wall clock at {line}"
            );
            assert_eq!(
                gmt_seconds(now).to_bits(),
                floats(value(line, "gmt")).to_bits(),
                "the GMT clock at {line}"
            );
            assert_eq!(
                unix_seconds(now),
                value(line, "unix")
                    .parse::<i32>()
                    .expect("the Unix seconds"),
                "the Unix seconds at {line}"
            );
            assert_eq!(
                timestamp_text(now),
                value(line, "ts"),
                "the timestamp at {line}"
            );
            assert_eq!(date_text(now), value(line, "date"), "the date at {line}");
        }

        // The truncate section: the four tick instants through the text
        // and the GMT clock, and the wall clock's own truncation at the
        // same four, paired by their tick count.
        let truncate = section("truncate");
        let tick_lines: Vec<&str> = truncate
            .iter()
            .copied()
            .filter(|line| line.starts_with("ticks="))
            .collect();
        let wall_lines: Vec<&str> = truncate
            .iter()
            .copied()
            .filter(|line| line.starts_with("wall "))
            .collect();
        assert_eq!(
            tick_lines.len(),
            4,
            "the truncate section's tick lines moved"
        );
        assert_eq!(
            wall_lines.len(),
            4,
            "the truncate section's wall lines moved"
        );
        for (tick_line, wall_line) in tick_lines.iter().zip(&wall_lines) {
            assert_eq!(
                value(wall_line, "ticks"),
                value(tick_line, "ticks"),
                "the wall line is not paired with the tick line"
            );
            let now = instant(value(tick_line, "seven"));
            assert_eq!(
                timestamp_text(now),
                value(tick_line, "six"),
                "the six digits at {tick_line}"
            );
            assert_eq!(
                gmt_seconds(now).to_bits(),
                bits(value(tick_line, "gmtbits")),
                "the GMT bits at {tick_line}"
            );
            assert_eq!(
                floats(value(tick_line, "gmt")).to_bits(),
                bits(value(tick_line, "gmtbits")),
                "the GMT value's own bits at {tick_line}"
            );
            let last = words(wall_line).pop().expect("the wall value");
            assert_eq!(
                wallclock_seconds(now, Some(&la)).to_bits(),
                floats(last).to_bits(),
                "the wall clock at {tick_line}"
            );
        }

        // The runtime section: every line re-driven through the shared
        // state the frame answers from, at the recording's own start.
        let id = SessionId::Item(Uuid::nil());
        let runtime_lines = section("runtime");
        for line in &runtime_lines {
            let line_words = words(line);
            let arrow = line_words
                .iter()
                .position(|word| *word == "->")
                .expect("the arrow");
            let want = bits(value(line, "bits"));
            assert_eq!(
                floats(line_words[arrow + 1]).to_bits(),
                want,
                "the line's own R spelling at {line}"
            );
            if let Some(rest) = line.strip_prefix("runtime other=") {
                let carried = floats(words(rest).first().copied().expect("the carried value"));
                let now: u64 = value(rest, "now").parse().expect("the reading");
                let runtime = frozen_runtime(1_000_000);
                runtime.mark(id, 1_000_000);
                {
                    let mut marks = runtime.lock_marks();
                    marks.get_mut(&id).expect("the mark").other_s = carried;
                }
                runtime.clock.freeze(Some(now));
                let got = runtime.runtime_s(id).expect("the mark is held");
                assert_eq!(got.to_bits(), want, "the carried-runtime line at {line}");
                continue;
            }
            let now: u64 = value(line, "now").parse().expect("the reading");
            let runtime = frozen_runtime(1_000_000);
            runtime.mark(id, 1_000_000);
            runtime.clock.freeze(Some(now));
            let got = runtime.runtime_s(id).expect("the mark is held");
            assert_eq!(got.to_bits(), want, "the runtime line at {line}");
        }

        // The order section: the two conversion orders agree at every line
        // — the equivalent mutant this row's found doc names — the f32
        // order equals the runtime section's own answer for the same span,
        // and the wrapped span is re-driven through the shared state.
        for line in section("order") {
            let line_words = words(line);
            let what = line_words[0];
            assert_eq!(
                value(line, "same"),
                "True",
                "the two orders diverge at {line}"
            );
            let hexes: Vec<u32> = line_words
                .iter()
                .filter_map(|word| word.strip_prefix("bits="))
                .map(bits)
                .collect();
            assert_eq!(hexes.len(), 2, "the order line's two bit fields at {line}");
            assert_eq!(hexes[0], hexes[1], "the two orders' bits at {line}");
            let f32_word = line_words
                .iter()
                .find(|word| word.starts_with("f32order="))
                .copied()
                .expect("the f32 field");
            assert_eq!(
                floats(f32_word.strip_prefix("f32order=").expect("the f32 value")).to_bits(),
                hexes[0],
                "the f32 spelling's own bits at {line}"
            );
            let delta: u64 = value(line, "delta").parse().expect("the delta");
            let now = delta.wrapping_add(1_000_000);
            if what == "wrap" {
                let runtime = frozen_runtime(2_000_000);
                runtime.mark(id, 1_000_000);
                runtime.clock.freeze(Some(now));
                let got = runtime.runtime_s(id).expect("the mark is held");
                assert_eq!(got.to_bits(), hexes[0], "the wrapped span at {line}");
                continue;
            }
            let prefix = if what == "other=100.25" {
                "runtime other="
            } else {
                "runtime now="
            };
            let found = runtime_lines
                .iter()
                .find(|line| {
                    line.starts_with(prefix)
                        && value(line, "now").parse::<u64>().expect("the reading") == now
                })
                .unwrap_or_else(|| {
                    panic!("the runtime section holds no {prefix}line at now={now}")
                });
            assert_eq!(
                value(found, "bits"),
                line_words[3]
                    .strip_prefix("bits=")
                    .expect("the first bits field"),
                "the f32 order's bits differ from the runtime section's at {line}"
            );
        }
    }

    /// A session with a mark at a base reading, for the profiler tests
    /// (Q509b): the shape a held region-start session has from its admission
    /// on, when the pin's own `RuntimeState` is fresh.
    fn marked_runtime() -> (Arc<SharedRuntime>, SessionId) {
        let runtime = frozen_runtime(1_000_000);
        let id = SessionId::Item(Uuid::nil());
        runtime.mark(id, 1_000_000);
        (runtime, id)
    }

    /// The peak answers the pin's 0 until a script asks for profiling
    /// (Q509b, the brief's first question): a fresh
    /// `RuntimeState.PeakMemoryUsed` is 0 and `SampleMemoryPeak` folds nothing
    /// while `ProfilingMemory` is false (`RuntimeState.cs` 139-151 at Pin10
    /// `7dbaf74dd6`), so neither a boundary sample nor a read before the
    /// first `llScriptProfiler` moves it.
    #[test]
    fn the_peak_answers_zero_until_a_script_asks_for_profiling() {
        let (runtime, id) = marked_runtime();
        runtime.sample_memory_peak(id, 40_000);
        assert_eq!(
            runtime.memory_peak(id, 40_000),
            Some(0),
            "a read before profiling answers the pin's 0"
        );
        runtime.note_profiler_call(id, false, 40_000);
        assert_eq!(
            runtime.memory_peak(id, 40_000),
            Some(0),
            "a call that asks for nothing folds nothing either"
        );
    }

    /// The peak only rises, and only at the pin's sample points (Q509b).
    #[test]
    fn the_peak_rises_only_while_profiling_and_only_up() {
        let (runtime, id) = marked_runtime();
        runtime.note_profiler_call(id, true, 1_000);
        assert_eq!(runtime.memory_peak(id, 1_000), Some(1_000));
        runtime.sample_memory_peak(id, 4_000);
        assert_eq!(runtime.memory_peak(id, 4_000), Some(4_000));
        // A reading below the peak folds nothing, and the boundary sample the
        // script thread takes before a drive is the same fold as the one
        // inside a call.
        runtime.sample_memory_peak(id, 500);
        assert_eq!(
            runtime.memory_peak(id, 500),
            Some(4_000),
            "the peak never falls"
        );
    }

    /// Enabling from off resets the peak to the usage at the call and
    /// disabling keeps it (Q509b, the brief's second question): the pin's
    /// `llScriptProfiler` samples with the old flag first, so a `PROFILE_NONE`
    /// does not lose everything allocated since the last boundary, then resets
    /// only when the flag turns on from off, then samples again
    /// (`LSLSystemAPI.cs` 3151-3162 at Pin10 `7dbaf74dd6`).
    #[test]
    fn turning_profiling_on_resets_the_peak_and_turning_it_off_keeps_it() {
        let (runtime, id) = marked_runtime();
        runtime.note_profiler_call(id, true, 1_000);
        runtime.sample_memory_peak(id, 9_000);
        assert_eq!(runtime.memory_peak(id, 9_000), Some(9_000));

        // Off: the peak stands, and the growth since folds into nothing. The
        // sample at the call still happens with the flag as it was, so a
        // usage that rose above the peak during the last handler is kept.
        runtime.sample_memory_peak(id, 11_000);
        runtime.note_profiler_call(id, false, 11_000);
        assert_eq!(
            runtime.memory_peak(id, 11_000),
            Some(11_000),
            "disabling keeps the peak the last handler raised"
        );
        runtime.sample_memory_peak(id, 50_000);
        assert_eq!(
            runtime.memory_peak(id, 50_000),
            Some(11_000),
            "a script not profiling keeps its peak"
        );

        // On again from off: the peak is reset to the usage now, so the 50_000
        // above is discarded and the high-water mark starts over.
        runtime.note_profiler_call(id, true, 2_000);
        assert_eq!(
            runtime.memory_peak(id, 2_000),
            Some(2_000),
            "enabling from off resets the peak to the usage at the call"
        );

        // And on while already on: no reset, the peak only rises.
        runtime.note_profiler_call(id, true, 3_000);
        assert_eq!(runtime.memory_peak(id, 3_000), Some(3_000));
    }

    /// The disabling call's own fold runs before its flag write (Q509b), and
    /// `turning_profiling_on_resets_the_peak_and_turning_it_off_keeps_it`
    /// cannot see that: its peak already stands at the reading the call
    /// carries, so an order that cleared the flag first and then folded would
    /// answer the same figure there. Here nothing raises the peak before the
    /// call, so the two orders answer differently.
    #[test]
    fn a_disabling_call_folds_its_own_reading_above_an_older_peak() {
        let (runtime, id) = marked_runtime();
        runtime.note_profiler_call(id, true, 1_000);
        assert_eq!(runtime.memory_peak(id, 1_000), Some(1_000));
        runtime.note_profiler_call(id, false, 11_000);
        // The reader folds only while the flag is set, so with the call above
        // having turned it off the figure it answers is the peak the disabling
        // call left, and the 0 raises nothing either way.
        assert_eq!(
            runtime.memory_peak(id, 0),
            Some(11_000),
            "the disabling call folds its own reading with the old flag still set"
        );
    }

    /// Q772's scene-call memory sample does not fold the peak (Q509b). The row
    /// forbids it: "sampling at every scene call would read higher, the Q772
    /// code-10001 family's shape". The sample still publishes the session's
    /// live figure for the object-detail codes.
    #[test]
    fn the_scene_call_memory_sample_does_not_fold_the_peak() {
        let (runtime, id) = marked_runtime();
        runtime.note_profiler_call(id, true, 1_000);
        runtime.note_memory(id, 60_000);
        assert_eq!(
            runtime.memory_peak(id, 1_000),
            Some(1_000),
            "the peak is folded at the three sample points and nowhere else"
        );
        assert_eq!(
            runtime.script_totals(&[Uuid::nil()]).memory_used,
            60_000,
            "the scene-call sample still answers the accounting codes"
        );
    }

    /// A reset keeps both fields (Q509b, the brief's fourth question): the
    /// pin's `RuntimeState.Reset` (410-447) zeroes the usage and touches
    /// neither profiler field, and its `ResetRuntime` (565-569) is the run
    /// time's alone — so a reset script is still profiling and still carries
    /// its high-water mark, which the reset's own zeroing cannot lower.
    /// `llGetAndResetTime`'s reset is the run time's alone here too.
    #[test]
    fn a_reset_keeps_profiling_and_the_peak() {
        let (runtime, id) = marked_runtime();
        runtime.note_profiler_call(id, true, 1_000);
        runtime.sample_memory_peak(id, 7_000);
        assert!(runtime.reset(id));
        assert_eq!(
            runtime.memory_peak(id, 0),
            Some(7_000),
            "the peak survives the reset that zeroed the usage"
        );
        runtime.sample_memory_peak(id, 0);
        assert_eq!(runtime.memory_peak(id, 0), Some(7_000));
        runtime.get_and_reset_s(id);
        assert_eq!(
            runtime.memory_peak(id, 0),
            Some(7_000),
            "llGetAndResetTime's reset leaves the profiler alone too"
        );
        // Still profiling after both: a growth folds into the surviving peak.
        runtime.sample_memory_peak(id, 9_000);
        assert_eq!(runtime.memory_peak(id, 9_000), Some(9_000));
    }

    /// A session with no mark folds and answers nothing (Q509b): the pin's
    /// `m_thisScript?.ScriptState` null returns without writing
    /// (`LSLSystemAPI.cs` 3153-3154, 16976-16978 at Pin10 `7dbaf74dd6`), and
    /// the entries turn that absence into the pin's own answers — nothing
    /// written, 0 read. A mark published afterwards starts from the pin's
    /// fresh reading, not from anything the absent session left.
    #[test]
    fn a_session_with_no_mark_folds_and_answers_nothing() {
        let (runtime, id) = marked_runtime();
        let other = SessionId::Item(Uuid::from_u128(7));
        runtime.note_profiler_call(other, true, 5_000);
        runtime.sample_memory_peak(other, 6_000);
        assert_eq!(runtime.memory_peak(other, 6_000), None);
        runtime.mark(other, 1_000_000);
        assert_eq!(
            runtime.memory_peak(other, 6_000),
            Some(0),
            "a fresh mark carries the pin's fresh reading, profiling off"
        );
        runtime.note_profiler_call(other, true, 6_000);
        assert_eq!(
            runtime.memory_peak(other, 6_000),
            Some(6_000),
            "and the mark the absent session never got answers on its own"
        );
        assert_eq!(
            runtime.memory_peak(id, 6_000),
            Some(0),
            "the absent session left nothing behind"
        );
    }

    /// The gate for the `script.let-go-queue` readout. The counter is
    /// process-global and monotonic and every test in this binary shares it, so
    /// a reading is taken as a delta across this run's own raises and never as
    /// an absolute, and the gate is what makes the delta this run's — as
    /// `stored_scene.rs`'s own `HIGH_WATER_GATE` does for `script.exit-pending`.
    static LET_GO_HIGH_WATER_GATE: Mutex<()> = Mutex::new(());

    /// Take the gate. A poisoned lock is the previous holder's panic and not
    /// this run's defect, so it is taken through the poison.
    fn hold_let_go_high_water_gate() -> std::sync::MutexGuard<'static, ()> {
        LET_GO_HIGH_WATER_GATE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The `action="high-water"` counter one limit id has earned, read out of
    /// the rendered metrics and 0 where no hit stands yet.
    fn high_water_counter(text: &str, id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"high-water\"}} ");
        text.lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The readout `script.let-go-queue` carries, witnessed as a delta
    /// (Q841's fifth review). [`Self::let_go`] is the only thing that raises the
    /// per-item count and the only thing that reports it, so the row's three
    /// claims about the readout — a warning once at four fifths of the figure,
    /// one hit counted for the crossing, and no re-opening until the count falls
    /// back below — are this run's and not the row's alone. A removed or
    /// mis-typed `observe` call reddens it here, where before this run the whole
    /// workspace stayed green on that mutation.
    ///
    /// The exposure the gate cannot close is named rather than hidden: another
    /// test in this binary that raised an item to the figure would open the same
    /// mark, and one that raised any item at all closes it. None does — every
    /// other caller of `let_go` here raises one item once, or a loop of
    /// distinct items once each — so the only crossing this binary can produce
    /// is this run's, and the direction an outside raise could push a reading is
    /// a false red and not a false green.
    #[test]
    fn the_let_go_high_water_warns_once_at_four_fifths_and_reopens_below() {
        let _gate = hold_let_go_high_water_gate();
        let runtime = SharedRuntime::new(Instant::now());
        let item = Uuid::from_u128(0x841_0411);
        let closer = Uuid::from_u128(0x841_0412);
        // `let_go` keeps an item only where an admission record or a posted load
        // stands, so both need an admission first and the mark is it.
        runtime.mark(SessionId::Item(item), 0);
        runtime.mark(SessionId::Item(closer), 0);
        // One raise of an item at one is not crossed, and it is what closes a
        // mark another test in this binary may have left open, so the reading
        // below is of a closed mark and the crossing after it is this run's.
        assert!(runtime.let_go(closer));
        let id = ferroan_diag::SCRIPT_LET_GO_QUEUE;
        let read = || high_water_counter(&ferroan_diag::metrics(), id);
        let before = read();
        assert_eq!(runtime.let_go_count(item), None, "nothing stands yet");

        // The last count under four fifths of the figure counts nothing, and the
        // raise past it counts once.
        let figure: u32 = MAX_LET_GO_OUTSTANDING
            .try_into()
            .expect("the figure is a constant of this crate");
        let under = figure * 4 / 5;
        for _ in 0..under {
            assert!(runtime.let_go(item));
        }
        assert_eq!(
            runtime.let_go_count(item),
            Some(under),
            "{under} ends of one item stand, under four fifths of {figure}"
        );
        assert_eq!(
            read(),
            before,
            "four fifths of {figure} is not crossed, so no hit is counted"
        );
        assert!(runtime.let_go(item));
        assert_eq!(
            read(),
            before + 1,
            "the raise to {} opens the `{id}` high water exactly once",
            under + 1
        );

        // Above the figure the mark stands open, so the run to the top of the
        // counter reads the same as its first crossing and counts no more.
        for _ in (under + 1)..figure {
            assert!(runtime.let_go(item));
        }
        assert_eq!(
            runtime.let_go_count(item),
            Some(figure),
            "the count reaches the figure and no further"
        );
        assert_eq!(
            read(),
            before + 1,
            "the mark does not re-open while the count stands above the figure"
        );

        // Below it again the mark closes, and it closes on a **raise** that
        // lands under the figure and not on the count falling: `let_go` is the
        // only thing that reports, so an unload lowers the count without being
        // observed, and the next raise lands above the figure while the count
        // still stands high. The run therefore takes the count down to the
        // highest figure a raise of one can still land under, and the first of
        // the two raises is the one that closes the mark.
        let below = under - 1;
        for _ in 0..(figure - below) {
            runtime.let_go_unloaded(item);
        }
        assert_eq!(
            runtime.let_go_count(item),
            Some(below),
            "the unloads take the count under four fifths of the figure"
        );
        assert_eq!(
            read(),
            before + 1,
            "an unload that lowers the count is not observed, so the mark stands"
        );
        assert!(runtime.let_go(item));
        assert_eq!(
            read(),
            before + 1,
            "the raise that lands under the figure closes the mark and counts              nothing"
        );
        assert!(runtime.let_go(item));
        assert_eq!(
            read(),
            before + 2,
            "the mark re-opens only after the count fell back below the figure"
        );
    }

    /// The subscription the frame's drag gates read (Q859): the mask a session's
    /// current state advertises, published by the script thread and OR-ed across
    /// a group's items the way the pin's `AggregatedScriptEvents` does
    /// (`SceneObjectPart.cs` 5451-5465 at Pin10 `7dbaf74dd6`).
    ///
    /// The word rides the mark, so the pin's own retirements come free and are
    /// witnessed here rather than asserted: a session with no mark subscribes to
    /// nothing, which is `RemoveScriptEvents` (`SceneObjectPart.cs` 3212) for a
    /// script that stopped; a mark published and not yet driven carries the
    /// fresh mark's zero, so a session admitted between drives subscribes to
    /// nothing rather than to what its predecessor held; a publication to a
    /// session with no mark is dropped, and `forget` takes the word with the
    /// mark. And `ANYTOUCH` is exactly the touch trio and no other bit of
    /// `ObjectEvent`, so a state declaring `timer()` — which carries no bit of
    /// that enum at all — or `collision_start` alone answers zero against it,
    /// while a state declaring `touch` answers non-zero.
    #[test]
    fn the_subscription_mask_is_the_published_word_and_nothing_else() {
        let runtime = frozen_runtime(1_000_000);
        let marked = SessionId::Item(Uuid::from_u128(1));
        let unmarked = SessionId::Item(Uuid::from_u128(2));
        let item = |n: u128| Uuid::from_u128(n);
        let items = [item(1), item(2), item(3)];

        assert_eq!(
            runtime.subscription_mask(&items),
            0,
            "a session with no mark subscribed to something"
        );

        runtime.mark(marked, 1_000_000);
        assert_eq!(
            runtime.subscription_mask(&items),
            0,
            "a mark published and not yet driven subscribed to something"
        );
        assert_eq!(
            runtime.subscription_mask(&[item(3)]),
            0,
            "an item with no session at all subscribed to something"
        );

        // A publication to a session with no mark is dropped: the word has
        // nowhere to ride, and the frame must not read a subscription for a
        // session the thread does not hold.
        runtime.publish_subscription(unmarked, SharedRuntime::ANYTOUCH);
        assert_eq!(
            runtime.subscription_mask(&[item(2)]),
            0,
            "a publication to a session with no mark was kept"
        );

        runtime.publish_subscription(marked, SharedRuntime::ANYTOUCH);
        assert_eq!(
            runtime.subscription_mask(&items),
            SharedRuntime::ANYTOUCH,
            "the published word is not the group's aggregate"
        );
        assert_eq!(
            runtime.subscription_mask(&[item(1), item(3)]),
            SharedRuntime::ANYTOUCH,
            "an item with no session contributed to the aggregate"
        );

        // Retiring the session retires its word, as the pin's stop does.
        runtime.forget(marked);
        assert_eq!(
            runtime.subscription_mask(&items),
            0,
            "a retired session kept its subscription"
        );

        // The trio and nothing else, over all nine events the enum carries.
        for event in [
            crate::events::ObjectEvent::TouchStart,
            crate::events::ObjectEvent::Touch,
            crate::events::ObjectEvent::TouchEnd,
            crate::events::ObjectEvent::CollisionStart,
            crate::events::ObjectEvent::Collision,
            crate::events::ObjectEvent::CollisionEnd,
            crate::events::ObjectEvent::LandCollisionStart,
            crate::events::ObjectEvent::LandCollision,
            crate::events::ObjectEvent::LandCollisionEnd,
        ] {
            let bit = 1u64 << (event.index() as u64 - 1);
            let subscribed = matches!(
                event,
                crate::events::ObjectEvent::TouchStart
                    | crate::events::ObjectEvent::Touch
                    | crate::events::ObjectEvent::TouchEnd
            );
            assert_eq!(
                SharedRuntime::ANYTOUCH & bit != 0,
                subscribed,
                "the event's index is {} and its membership is wrong",
                event.index()
            );
        }
    }

    /// The change signal the frame's contact-subscription refresh takes (Q932,
    /// P4.20d3d and that item's review FIX 1): one atomic and no map, raised
    /// where a part's `AggregatedScriptEvents` (`SceneObjectPart.cs`
    /// 5451-5465 at Pin10 `7dbaf74dd6`) can have moved and taken once per pass.
    ///
    /// Four ways it stands up and the six ways it must not, the ten the test
    /// below holds. The thread publishes at every drive's start whether or not
    /// the word changed (`thread.rs` 4703), so a call that writes the word the
    /// mark already stands must leave the flag down or a region with running
    /// scripts re-derives every placed root every frame; a publication that
    /// moves the word raises it. A publication to a session with no mark raises
    /// nothing, for the same reason [`Self::subscription_mask`] gives: the word
    /// has nowhere to ride. A retirement raises it where the mark stood with a
    /// word and not where it stood at zero, because only the first takes a word
    /// out of a group's aggregate — and so does a re-mark that replaces a word
    /// with the fresh mark's zero, which is what [`Self::mark`] does to a
    /// session the thread admitted twice. Taking is what makes the signal
    /// level-triggered: the second take answers false, so a pass that took and
    /// then re-derived is not told twice about one move.
    #[test]
    fn the_subscription_change_flag_moves_on_the_word_and_not_on_the_call() {
        let runtime = frozen_runtime(1_000_000);
        let marked = SessionId::Item(Uuid::from_u128(1));
        let unmarked = SessionId::Item(Uuid::from_u128(2));

        assert!(
            !runtime.take_subscription_change(),
            "a runtime nothing has published to raised the flag"
        );

        runtime.mark(marked, 1_000_000);
        assert!(
            !runtime.take_subscription_change(),
            "a mark whose word is the fresh mark's zero moved the figure"
        );

        runtime.publish_subscription(marked, SharedRuntime::ANYTOUCH);
        assert!(
            runtime.take_subscription_change(),
            "a publication that moved the word from zero did not raise the flag"
        );
        assert!(
            !runtime.take_subscription_change(),
            "taking twice told one move twice"
        );

        // The thread republishes the same word at every drive's start, and a
        // region with running scripts does that several times a frame.
        runtime.publish_subscription(marked, SharedRuntime::ANYTOUCH);
        assert!(
            !runtime.take_subscription_change(),
            "a publication that wrote the word the mark already stood moved the figure"
        );

        // A session with no mark has no word to move, whatever it publishes.
        runtime.publish_subscription(unmarked, SharedRuntime::ANYTOUCH);
        assert!(
            !runtime.take_subscription_change(),
            "a publication to a session with no mark moved the figure"
        );

        // A retirement takes the word out of every group's aggregate.
        runtime.forget(marked);
        assert!(
            runtime.take_subscription_change(),
            "retiring a session that stood with a word did not raise the flag"
        );

        // The same retirement over a mark that stood at zero moves nothing.
        runtime.mark(unmarked, 1_000_000);
        runtime.forget(unmarked);
        assert!(
            !runtime.take_subscription_change(),
            "retiring a session that never published moved the figure"
        );

        // A re-mark replaces a word with the fresh mark's zero, which takes the
        // word out of the aggregate the way a stop does.
        runtime.mark(marked, 1_000_000);
        runtime.publish_subscription(marked, SharedRuntime::ANYTOUCH);
        assert!(
            runtime.take_subscription_change(),
            "a publication that moved the word did not raise the flag"
        );
        runtime.mark(marked, 1_000_000);
        assert!(
            runtime.take_subscription_change(),
            "re-marking a session that stood with a word did not raise the flag"
        );
    }
}
