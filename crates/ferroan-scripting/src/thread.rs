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
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/Phlox.ScriptEngine/PhloxMasterScheduler.cs
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
//   (both files identical at OpenSim-NGC/OpenSim-Tranquillity @
//   7dbaf74dd6d4c520d31875b7e37a31fade29323a)
// The wake rule follows CheckSleepingScripts, and the region-start sessions'
// loop follows DoWork, DoTimeslices and the master scheduler's WorkLoop. The
// C# sources are not copied.
// The script stats calls follow Scene.AddScriptExecutionTime,
// GetAndResetScriptExecutionTime and AddScriptEvents (Scene.cs), XMREngine's
// AddScriptEvents(1) (XMREngine.cs) and SceneGraph.AddActiveScripts
// (SceneGraph.cs) at the same revision, under the OpenSimulator BSD notice
// kept in src/stats.rs.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The script thread.
//!
//! D6 gives the SLua engine its own thread, the same shape as the region frame
//! thread: a named `std::thread` that starts, parks until it is told to stop,
//! and is joined by its owner. That thread opens [`crate::Executor`] and runs
//! its one chunk and the default script. The memory account runs on this
//! thread. It also owns the run queue and the sleep heap. A sleep leaves the run queue. When the injected clock reaches
//! that wake, `Wake::None` returns to the run queue. A timer, touch or
//! minimum-delay wake leaves the heap and stays ineligible until an event is
//! queued or a plain wake is due. One resume is one quanta window of a script
//! this thread keeps, and only once that script is not still asleep or waiting
//! after one of those other wakes. Another script can run while the first is
//! parked. A preempted script counts toward the run queue, and the next one
//! is refused before the engine opens it. A script that finishes or fails in
//! its first window leaves the run queue.
//! An eval or a memory call waits in its own one-deep mailbox and is copied
//! only after that slot accepts it. The default script and a schedule command wait on the
//! command queue, and each source is copied only after that queue accepts it.
//! `run_quanta` still runs one source to completion on this thread.
//!
//! The thread also keeps fresh region-start sessions for loaded prim items
//! ([`ScriptThread::region_start`]): the instance stays held by item id, as
//! the pin registers its interpreter by item id
//! (`PhloxExecutionScheduler.cs:372` `m_AllScripts`). The thread drives
//! those sessions itself, as the pin's master scheduler loop drives its
//! `DoWork` on its own thread (`PhloxMasterScheduler.cs` `WorkLoop`): it
//! wakes the sleepers whose time has come (`CheckSleepingScripts`), gives
//! every runnable session one drive, and goes round again while work is
//! pending; with none it waits for the next command or the earliest wake. A
//! start that sleeps parks on that loop's own sleep heap, and one that
//! leaves work after its slices goes back on its own run queue. The clock is
//! the thread's monotonic clock, apart from the injected clock
//! [`ScriptThread::tick`] serves. A parcel-paused session is never driven.
//! Every drive's says go to the session's [`RegionSink`] once, on this
//! thread. [`ScriptThread::region_state`] reads the record of the last
//! drive. The thread holds at most [`REGION_HELD`] sessions and refuses the
//! next with the `script.region-held` readout. A finished script stays held,
//! as the pin's interpreter stays registered while its script waits.
//!
//! The timers of P4.6 ride that loop: a session keeps one posted
//! queue, and a fired timer wake posts its `timer` event and makes the
//! session runnable, as `CheckSleepingScripts` posts; a drive delivers the
//! posted head at its delivery point and the `llSetTimerEvent` request the
//! drive recorded applies after it, as the pin's `SetTimer` runs inside the
//! script's call and `CheckAndResetTimer` re-arms at the delivery. The
//! clock is frozen for verification with [`ScriptThread::set_region_clock`],
//! the pin's testing clock source, and a frozen drain reports the
//! `script.region-pump-passes` or `script.region-pump-drives` cap when
//! sessions stay runnable — the passes bound the rounds, the drives bound
//! the script time they cost.
//!
//! The script stats account lives on this thread too (P4.17). Every default
//! script run is one dispatched event, `AddScriptEvents(1)` after YEngine's
//! `FINISHED` (`XMREngine.cs` 1839), and its elapsed time is measured here
//! around the native call. [`ScriptThread::end_frame`] folds that time as
//! `GetAndResetScriptExecutionTime` does once per frame (`Scene.cs`
//! 1999–2002) and stores the frame's sim FPS and dilation. A region with a
//! stats reporter uses [`ScriptThread::end_scene_frame`] instead, which
//! stores only the dilation: `llGetRegionFPS` reads the reporter's
//! `LastReportedSimFPS` (`LSL_Api.cs` 7869–7871), so only
//! [`ScriptThread::report_interval`] moves it. `ActiveScripts` is
//! the number of scripts this thread holds when the report is taken: rezzed
//! default scripts plus kept quanta sessions, as `SceneGraph.AddActiveScripts`
//! counts a script from rez to removal.

use std::collections::{HashMap, HashSet, VecDeque};
use std::error::Error;
use std::fmt;
use std::sync::mpsc::{
    self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError,
};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, ThreadId};
use std::time::{Duration, Instant};

use ferroan_diag::{
    Action, Hit, Kind, SCRIPT_CHUNK_BYTES, SCRIPT_COMMAND_QUEUE, SCRIPT_DATASERVER_POST,
    SCRIPT_HTTP_REQUEST_POST, SCRIPT_HTTP_RESPONSE_POST, SCRIPT_LINK_MESSAGE_POST,
    SCRIPT_LINKSET_DATA_POST, SCRIPT_LISTEN_TEXT_BYTES, SCRIPT_MIN_DELAY_EVENTS,
    SCRIPT_OBJECT_POST_DETECT, SCRIPT_PERMS_SESSIONS, SCRIPT_POSTED_EVENTS, SCRIPT_REGION_HELD,
    SCRIPT_REGION_PUMP_DRIVES, SCRIPT_REGION_PUMP_PASSES, SCRIPT_REGION_START_SLICES,
    SCRIPT_REMOTE_DATA_POST, SCRIPT_REZZED, SCRIPT_RUN_QUEUE, SCRIPT_SAVE_BOUND,
    SCRIPT_SCENE_KEY_BYTES, SCRIPT_SENSOR_POST_DETECT, SCRIPT_SLEEP_HEAP, SCRIPT_SNAPSHOT_BYTES,
    SCRIPT_SNAPSHOT_DEPTH, SCRIPT_SNAPSHOT_PARSE_BYTES, SCRIPT_THREAD_MAILBOX, drop_bound, hit,
    refuse,
};
use uuid::Uuid;

use crate::detect::DetectVars;
// The record the tests below build to post and to publish; the production
// side of this module moves the array and never names one of its records.
#[cfg(test)]
use crate::detect::DetectRecord;
use crate::events::{
    ControlPost, DamageEventKind, DamagePost, DataserverPost, EVENT_QUEUE_DEPTH, EventQueue,
    HttpRequestPost, HttpResponsePost, LinkMessagePost, LinksetDataPost, ListenPost, ObjectEvent,
    ObjectPost, ObjectTouchRoute, POST_DATA_BYTES, POST_DATASERVER_BYTES, POST_DETECT_KEY_BYTES,
    POST_DETECT_NAME_BYTES, POST_DETECT_RECORDS, POST_HTTP_BODY_BYTES,
    POST_HTTP_REQUEST_BODY_BYTES, POST_KEY_BYTES, POST_LINK_TEXT_BYTES, POST_LINKSET_BYTES,
    POST_LISTEN_NAME_BYTES, POST_MESSAGE_BYTES, PostRef, Posted, PostedEvent, PostedQueue,
    RemoteDataPost, SensorEvent, SensorPost, SessionPost, TargetEvent, TargetPost,
};
use crate::executor::{
    self, CHUNK_BYTES, ExecError, Executor, HeadOutcome, HostSay, HostScriptRun, MemoryFault,
    MemoryGrow, MemoryHost, MemoryPair, PermsRun, QuantaRun, QuantaSlice, RAN_CHANGED,
    RAN_TOUCH_START, REGION_START_SLICES, RanEvent, RegionDrive, RegionSession, RegionStart,
    admit_memory_grow, admit_source_len, admit_state_len, memory_fault, memory_grow, memory_host,
    memory_pair, run_script, run_script_says, run_snapshot_script, session_handler_active,
    session_handles_sensor, session_handles_target, session_handles_touch,
    session_subscription_mask,
};
#[cfg(feature = "conformance")]
use crate::executor::{ConformanceCase, ConformanceRun, admit_conformance_name, run_conformance};
use crate::lane::{
    Lane, LaneAnswer, LaneClock, LaneCore, LaneFault, LaneKind, LaneMode, LanePark,
    LaneRegistration, LaneStats, parse_request,
};
use crate::ossl_gate::{CallContext, GateFacts, NoWorld, OsslError, OsslGate, ThreatLevel};
use crate::part_facts::PartFactsAsk;
use crate::routing::{Refusal, RezRouting, StartRouting, refuse_yengine_only_if};
use crate::runtime::SharedRuntime;
use crate::scene::{SceneBridge, SceneOwner, SessionId, drive_context};
use crate::service::{
    ServiceDoorSource, ServiceHost, ServiceMail, admit_email_post, email_next_body,
    email_registrations, no_services_door,
};
use crate::slots::{assign_global_slots, state_names};
use crate::snapshot::SNAPSHOT_BYTES;
use crate::stats::{RegionClock, ScriptAccount, ScriptWire};
use crate::throttles::EngineThrottles;
use crate::tokenize::tokenize;
use crate::xstate::{
    DOCUMENT_BYTES, DocumentError, EnvelopeRefusal, PHLOX_ENVELOPE_MAX_BYTES, Plan,
    phlox_envelope_head, plan_document, refuse_document_bytes, refuse_phlox_envelope,
};

/// The name set on the script thread.
pub const THREAD_NAME: &str = "ferroan-script";

/// The names whose bodies gate on a key of their own, and the key each passes
/// to the pin's gate (Q345). `osMax` is the only one of the row's eleven:
/// `LSLSystemAPI.cs` 12406-12410 calls
/// `OsslCheck(ThreatLevel.None, "osGetRezzingObject")`, the key upstream
/// copy-pastes there and the pin honours (TB288), so `Allow_osMax` is not the
/// line that is read and the recording's `max-other-key` section proves it.
/// The threat level is `None`, which sits below every configured maximum but
/// `NoAccess` (`OsslGate.cs` 96-108 defaults to `VeryLow`), so the only denial
/// this name reaches is a key the operator turned off. A name the shim's
/// bodies do not ask about is not here, and a name here the shim does not ask
/// about is never read.
const NAMED_GATE_KEYS: [(&str, &str); 1] = [("osMax", "osGetRezzingObject")];

/// Pending wakes the script thread will hold.
///
/// Phlox's sleep heap has no cap. This bounds the heap to the 64 scripts it
/// serves, the same count as Phlox `MAX_EVENT_QUEUE_DEPTH`, counting distinct
/// scripts and not entries: a script the heap does not hold yet is refused
/// once [`SLEEP_HEAP`] are on it; each held script carries one wake per
/// kind: a plain sleep beside its timer, touch or minimum-delay wake (P4.6).
/// The non-plain wakes also reserve a waiting slot at admission, capped alike.
pub const SLEEP_HEAP: usize = 64;

/// Scripts waiting to run. Phlox does not cap this queue. Ferroan refuses
/// the 65th.
pub const RUN_QUEUE: usize = 64;

/// Default scripts the thread keeps counted after their `state_entry`.
///
/// Pin9 has no cap. Ferroan refuses the 65th, the same count as [`RUN_QUEUE`].
pub const REZZED: usize = 64;

/// Loaded prim scripts the thread keeps as fresh region-start sessions.
///
/// Pin9 registers every interpreter by item id with no cap
/// (`m_AllScripts`). Each held session is one native instance, so Ferroan
/// refuses the 65th before the engine opens it, the same count as
/// [`REZZED`]. A held script that finishes stays held, as the pin's
/// interpreter stays registered; a faulted one leaves. The count is no
/// larger than [`RUN_QUEUE`] or [`SLEEP_HEAP`], so the region sessions'
/// own run queue and sleep heap always have room for every held session.
pub const REGION_HELD: usize = 64;

const _: () = assert!(REGION_HELD <= RUN_QUEUE && REGION_HELD <= SLEEP_HEAP);

/// Trace lines one held session's minimum event delay readout keeps (P4.10).
///
/// Pin10 has no such log; the pin's harness taps the engine's events. The
/// readout is a Ferroan observation, so a line past the cap is dropped and
/// reported once on `script.min-delay-events`, the shape
/// `script.perms-events` gives a permission session's log.
pub const MIN_DELAY_EVENTS: usize = 64;

/// One event the region posts to a held region-start session (P4.10).
///
/// The pin's scene raises these through the engine's per-prim lane: a touch
/// through the grab path (`PhloxEngine.cs` `OnObjectGrab` ->
/// `PostTouchEvent`, which posts the detected count 1), a scale or position
/// change through the part's `Scale` setter and the group's
/// `AbsolutePosition` setter (`Changed.SCALE` 8, `Changed.POSITION` 32768).
/// The detect records a touch carries are the detect row's (P4.5), not this
/// one's: the handler's one integer argument is the count the pin posts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionEvent {
    /// `touch_start(integer number)`: the detected count, which the pin
    /// posts as 1 (`PostTouchEvent`'s `new object[] { 1 }`).
    TouchStart,
    /// `changed(integer mask)`: the changed mask the scene posted.
    Changed(i32),
}

impl RegionEvent {
    /// The ran-event code the shim's post entry and the drive report carry
    /// ([`RAN_TOUCH_START`] / [`RAN_CHANGED`] in the executor).
    fn kind(self) -> i32 {
        match self {
            Self::TouchStart => RAN_TOUCH_START,
            Self::Changed(_) => RAN_CHANGED,
        }
    }

    /// The handler's one integer argument.
    fn arg(self) -> i32 {
        match self {
            Self::TouchStart => 1,
            Self::Changed(mask) => mask,
        }
    }
}

/// The minimum event delay state of one held region-start session (P4.10).
///
/// The readout [`ScriptThread::region_delay`] returns: the floor the
/// script's last `llMinEventDelay` left, the armed deadline, the events the
/// window holds, the wakes on the sleep heap, the trace log and whether the
/// session is waiting, the pin's `RunState.Waiting` counterpart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionDelay {
    /// The floor in milliseconds; zero is no floor. The engine holds this
    /// after `llMinEventDelay` (`RuntimeState.MinEventDelayMs`).
    pub floor_ms: u64,
    /// The deadline the floor is armed to: no handler starts before it
    /// (`RuntimeState.NextEventAllowedOn`). Zero is not armed.
    pub next_allowed_on: u64,
    /// The events the window holds, front first, as the engine holds them.
    pub held: Vec<RegionEvent>,
    /// The minimum-delay wakes on the sleep heap for this session: zero or
    /// one (`TrackMinDelayWake` arms at most one).
    pub wakes: usize,
    /// The trace log, as `(event name, ran)` pairs in completion order. The
    /// names are the pin's tap's and the ran-event vocabulary's:
    /// `STATE_ENTRY`, `STATE_EXIT`, `CHANGED`, `TOUCH_START`, `TIMER`,
    /// `LISTEN`, `REMOTE_DATA`. The flag is the tap's `ran` and reads
    /// `true` for every kept line: the scheduler drops an event with no
    /// handler before it queues it, as the pin's `ProcessEventQueue` does,
    /// so a dropped event never reaches the trace.
    pub events: Vec<(String, bool)>,
    /// Trace lines the cap dropped, reported on `script.min-delay-events`.
    pub events_dropped: u64,
    /// The session is waiting: its start ran to its end and it is on
    /// neither the run queue nor the sleep heap, as the pin's
    /// `RunState.Waiting` reads.
    pub waiting: bool,
}

/// One event a held session's window queues, with the payload the shim
/// dispatches (kind code, argument).
///
/// The admission is [`EventQueue`]'s — the pin's `QueueEvent` gate
/// (`RuntimeState.cs` 477-485): one queue, 64 ordinary events, the four
/// overflow kinds past it, Ferroan's retention cap on top — and a touch or
/// a changed is an ordinary post, the kind the pin's `MIN_EVENT_DELAY`
/// hold queues like any other event.
struct HeldQueue {
    queue: EventQueue,
    payloads: VecDeque<(i32, i32)>,
}

impl HeldQueue {
    fn new() -> Self {
        Self {
            queue: EventQueue::new(),
            payloads: VecDeque::new(),
        }
    }

    fn len(&self) -> usize {
        self.queue.len()
    }

    fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Whether an ordinary post passes the flood pre-check the pin's
    /// delivery loop runs before its floor branch
    /// (`queueDepth >= MAX_EVENT_QUEUE_DEPTH && !OverflowsQueueLimit`):
    /// the queue holds ordinary events only, so the depth gate is the
    /// whole check. A post that fails it is dropped with the queue's own
    /// readout, as the pin's `CountQueueFullDrop` counts it.
    fn admits(&self) -> bool {
        self.len() < EVENT_QUEUE_DEPTH
    }

    /// Queue one event. False when the admission dropped it, which the
    /// queue reported.
    fn push(&mut self, kind: i32, arg: i32) -> bool {
        if self.queue.push(PostedEvent::new(Posted::Ordinary)) {
            self.payloads.push_back((kind, arg));
            true
        } else {
            false
        }
    }

    /// Take the oldest event, the delivery order the pin's queue runs.
    fn pop(&mut self) -> Option<(i32, i32)> {
        let posted = self.queue.pop()?;
        debug_assert_eq!(posted.kind(), Posted::Ordinary);
        self.payloads.pop_front()
    }

    /// The oldest event without taking it: what the drain's floor check
    /// reads before it decides, the pin's `TransitionToWait` dequeuing and
    /// putting the held event back at the front (`InsertFirst`,
    /// `PhloxExecutionScheduler.cs` 1536-1543 at Pin10 `7dbaf74dd6`) without
    /// the round trip.
    fn peek(&self) -> Option<(i32, i32)> {
        self.payloads.front().copied()
    }

    /// The held events, front first, for the readout.
    fn events(&self) -> Vec<RegionEvent> {
        self.payloads
            .iter()
            .map(|&(kind, arg)| match kind {
                RAN_CHANGED => RegionEvent::Changed(arg),
                _ => RegionEvent::TouchStart,
            })
            .collect()
    }
}

/// The minimum event delay state one held session carries (P4.10).
struct DelayState {
    /// The floor in milliseconds, mirrored from the engine after every
    /// drive (`StartRecord::min_delay_ms`).
    floor_ms: u64,
    /// The armed deadline: no handler starts before it.
    next_allowed_on: u64,
    /// The events the window holds.
    held: HeldQueue,
    /// The trace log's cap drops, reported once per line.
    events_dropped: u64,
    /// The trace log, as `(event, ran)` pairs. The names resolve at the
    /// readout from the ran-event vocabulary.
    events: Vec<(RanEvent, bool)>,
}

impl DelayState {
    fn new() -> Self {
        Self {
            floor_ms: 0,
            next_allowed_on: 0,
            held: HeldQueue::new(),
            events_dropped: 0,
            events: Vec::new(),
        }
    }

    /// The pin's `MinDelayHolds` (`PhloxExecutionScheduler.cs`
    /// 3157-3159 at Pin10 `7dbaf74dd6`): a positive floor whose deadline
    /// has not passed.
    fn holds(&self, now: u64) -> bool {
        self.floor_ms > 0 && now < self.next_allowed_on
    }

    /// One trace line, bounded by [`MIN_DELAY_EVENTS`]; a line past the cap
    /// is dropped and reported, as a permission session's event log does.
    fn trace(&mut self, event: RanEvent) {
        if self.events.len() >= MIN_DELAY_EVENTS {
            self.events_dropped = self.events_dropped.saturating_add(1);
            drop_bound(
                SCRIPT_MIN_DELAY_EVENTS,
                Kind::Hard,
                count(MIN_DELAY_EVENTS),
                count(MIN_DELAY_EVENTS).saturating_add(1),
                "script min-delay trace",
            );
            return;
        }
        self.events.push((event, true));
    }
}

/// What one drive of a held region-start session hands its sink.
#[derive(Debug, Clone, PartialEq)]
pub enum RegionNote {
    /// The `llSay` messages the drive made, in order. Each say is handed
    /// over once. The pin's kill shout rides here too, as the say it is:
    /// one chat message on [`DEBUG_CHANNEL`], not on channel 0.
    Says(Vec<HostSay>),
    /// Event completions the drive made, in the pin's order (P4.6, Q245):
    /// the recording's event trace, the pin's completion list. Each entry
    /// is the event and whether its handler ran to completion (`true`) or
    /// the pin dropped the event without running it (`false`). A state
    /// change's or a reset's cleared queues hand their dropped completions
    /// over on their own notes of this shape, before the drive's note, in
    /// the order the pin fires them. The region's delivery ignores these;
    /// a verification harness collects them.
    Ran(Vec<(RanEvent, bool)>),
    /// A drive the scheduler ran faulted or the engine refused it. The
    /// session closed with it and is no longer held.
    Fault(String),
    /// The script was killed by an unhandled error, as the pin's
    /// `TerminateWithError` kills it (`PhloxExecutionScheduler.cs`
    /// 3452-3478): the pin's shout has already gone over as a
    /// [`RegionNote::Says`] on [`DEBUG_CHANNEL`], and `message` is the
    /// engine's error message the pin carries in the shout, its
    /// `e.Message` (Q336). The session stays held with the reason recorded,
    /// as the pin's interpreter stays in `m_AllScripts`, so
    /// [`ScriptThread::region_lifecycle`] answers `terminated` and
    /// [`ScriptThread::region_reset`] starts the script again (Q799).
    Killed {
        /// The engine's error message, the pin's `e.Message`.
        message: String,
    },
}

/// The chat channel the pin routes script error shouts on
/// (`SlConst.cs` 77, `ShoutError` `LSLSystemAPI.cs` 658-662). A viewer
/// routes it to the script-error window; the region's chat delivery
/// carries it once that delivery knows the channel.
pub const DEBUG_CHANNEL: i32 = 2147483647;

/// Where a held region-start session's notes go: every drive's says, and a
/// fault the scheduler met. It runs on the script thread, including inside
/// [`ScriptThread::region_start`] while the caller waits for the reply, so
/// it must not wait on the caller or on the region frame: hand the note to
/// a bounded queue and return.
pub type RegionSink = Box<dyn FnMut(RegionNote) + Send>;

/// One held script's saved thread, as [`ScriptThread::save_scripts`] writes
/// it for a restart.
///
/// `state` is the engine's `serializeState` payload for the script's thread:
/// the executor state only — sleep, memory limit, fault, the state registers
/// and the thread blob. Host state (listens, the timer, the queue, the
/// grants, the sensor repeat and the start parameter) is P4.27b and is not
/// in it. The asset the payload restores onto is the item's own compiled
/// bytecode, which the region reads again at the restart; `asset` is the id
/// the session was held under, so the restart's walk can tell a payload that
/// still answers the stored item from one the item's change moved past
/// (Q802): the pin's row carries its asset id beside its blob and
/// `LoadState` discards the row when the two do not match
/// (`StateManager.cs` 518-530, `ScriptEngines/Phlox/state`), and Ferroan's
/// walk drops a mismatched entry and starts the script fresh instead.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedScript {
    /// The item id the session is held by.
    pub item: Uuid,
    /// The script asset id the session was held under (Q802): the restart's
    /// walk compares it against the stored item's asset and drops the entry
    /// when they differ, as the pin discards a row saved under another asset.
    pub asset: Uuid,
    /// The engine's saved-thread payload, at most
    /// [`STATE_BYTES`](crate::STATE_BYTES) bytes.
    pub state: Vec<u8>,
    /// The owner's flag and the engine's reason, the two figures the pin's
    /// saved state carries and the engine's own payload does not (Q799).
    pub lifecycle: SavedLifecycle,
    /// The time the session's plain sleep had left when this row was written,
    /// in whole milliseconds, clamped at zero once the wake had passed
    /// (Q799's review FIX). It is read off the sleep heap for a session that
    /// is asleep and off [`RegionHeld::stopped`]'s kept figure for one the
    /// owner stopped, which is the pin's one `NextWakeup` surviving
    /// `UnregisterFromNotifications`. `None` when neither holds a figure —
    /// every row but a sleeping or a stopped-with-a-sleep-kept script's: the
    /// engine's own sleep field then stands as the figure, as it always has.
    ///
    /// The engine's payload cannot carry this figure. Its sleep field is a
    /// **duration** the drive writes and nothing decrements — `Script::mSleep`
    /// is set at `Executor/src/Script.cpp` 224, 321 and 886, written into the
    /// payload at 696 and read at 923, and the slowness punishment only ever
    /// adds to it (1076, 1109) — so a payload saved 200 ms into a 300 ms sleep
    /// still answers 300 ms and a restore that adds it to the new reading
    /// repeats the 200 ms already spent. The pin does not have this problem
    /// because it saves an absolute wake: `SerializedRuntimeState` writes
    /// `NextWakeup` clamped to the capture time when the wake is in the past
    /// (`Source/InWorldz.Phlox/Serialization/SerializedRuntimeState.cs`
    /// 228-236) and rebases the remainder on restore (317-320). This is that
    /// clamped remainder, read off the sleep heap at the save.
    pub sleep_rest_ms: Option<u64>,
}

/// The two lifecycle figures a saved script carries beside the engine's
/// payload (Q799).
///
/// The pin writes them into the saved row on purpose. `StateManager`
/// serialises `RuntimeState.Enabled` and `RuntimeState.TerminatedReason`
/// with the rest of the script's state (`SerializedRuntimeState.cs` 224 and
/// 310 for the flag, tag 26 for the reason, `RuntimeState.cs` 342), and a
/// stop calls `ScriptChanged` so the row lands (`PhloxExecutionScheduler.cs`
/// 2072, "a stopped script never runs again to get itself saved"). A crash
/// saves the same way, and the comment above it names the re-run this is for:
/// the region database does not store the item's Running flag
/// (`PhloxExecutionScheduler.cs` 3457-3468, 483-489), so without the saved
/// state "the next start discards the row and runs `state_entry` again"
/// (3464-3468).
///
/// Ferroan's [`SavedScript::state`] is the engine's own `serializeState`
/// payload, which holds neither figure, so both ride beside it. They are the
/// two things the pin's restore reads back: the flag decides whether the
/// restored script runs at all (`PhloxExecutionScheduler.cs` 478-489 —
/// "restored STOPPED … no run until reset or Running is ticked"), and a
/// reason makes the script terminated, so a restore of it holds stopped until
/// a reset clears it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedLifecycle {
    /// The owner's Running flag the session was held with,
    /// [`RegionHeld::general_enable`], `RuntimeState.GeneralEnable`.
    pub general_enable: bool,
    /// The engine's reason the session was held under,
    /// [`RegionHeld::terminated`], `RuntimeState.TerminatedReason`. The
    /// engine cuts the kill message at its own 512-byte buffer
    /// (`script.regex-kill-bytes`), so this string is no longer than what
    /// [`ScriptThread::region_lifecycle`] already answers.
    pub terminated: Option<String>,
}

impl SavedLifecycle {
    /// The figure a script that was never stopped or killed carries: born
    /// enabled (`RuntimeState.cs` 392, the constructor's own assignment) and
    /// not terminated. A restore with no saved row passes this, which is what
    /// a restore before Q799 always built.
    pub fn fresh() -> Self {
        Self {
            general_enable: true,
            terminated: None,
        }
    }
}

/// The routing a region's restart hands [`ScriptThread::restore_script`]
/// (Q802): the part the item lives in, the OSSL gate's host and item facts
/// for the session, and the part's local id — the three a fresh start
/// carries beside its [`StartRouting`](crate::routing::StartRouting) (Q294,
/// Q347, Q372). The pin's restored script keeps its host for its life: the
/// interpreter comes back registered on the scheduler with the part's API
/// entry beside it, and a restored script's scene calls run on it exactly as
/// a fresh start's do. `None` rides a restore outside a region restart — the
/// thread's own tests, and any caller that holds a session without a part —
/// and the session then answers no scene call, as the routing-less restore
/// always has.
pub struct RestoreRouting {
    /// The part uuid that stores the item, the session's scene-call owner.
    pub object: Uuid,
    /// The OSSL gate's host and item facts (Q347), `None` for a rootless
    /// member whose group no layer holds.
    pub facts: Option<GateFacts>,
    /// The part's local id the scene resolved at the restart (Q372), `None`
    /// when the scene no longer holds the part.
    pub local: Option<u32>,
}

/// The region stop's bound on the script save (Q802): the pin's shutdown
/// gives its master scheduler one 5 s join before the final save takes its
/// give-up path — `m_Thread.Join(5000)` (`PhloxMasterScheduler.cs` 93-97) —
/// and a scheduler that did not stop leaves the script inside its call
/// running, "whose last saved state is kept" (`PhloxEngine.cs` 958-981). The
/// pin bounds the second wait at the same point the same way:
/// `StateManager.StopExcept` joins its flush thread under another
/// `m_Thread?.Join(5000)` (`StateManager.cs` 249-262), so no wait at region
/// stop in the pin runs past its bound and the shutdown always reaches its
/// own end.
/// Ferroan's stop has one command loop, so the whole save is one answer and
/// this is the length of the wait the frame's exit hook gives it: the crossing
/// reports as `script.save-bound`, the hook goes on with the teardown behind
/// it, and the writer [`ScriptThread::save_scripts_within`] handed the command
/// lands the payloads when the drive in flight returns and the loop comes back
/// to it. A hook that waited that drive out instead would gate the frame
/// worker's exit — and the reaping the worker owes after it — on a script that
/// may never return to its command loop.
pub const SAVE_BOUND: Duration = Duration::from_millis(5_000);

/// What [`ScriptThread::save_scripts_within`] answered at the region stop
/// (Q802).
pub enum BoundedSave {
    /// The save ran inside the bound: every held session's payload, items
    /// sorted by id, exactly what [`ScriptThread::save_scripts`] answers. The
    /// writer the caller handed the command has already taken the same
    /// payloads, so a store is written and this is the count of what went.
    Saved(Vec<SavedScript>),
    /// The bound ran out with the command loop still inside a drive, so the
    /// wait gave up and the caller went on with its own teardown. The command
    /// stays queued and its writer stays with it: when the drive returns the
    /// loop takes the save and writes the payloads, so a stop whose script was
    /// merely slow still lands its state. A drive that never returns lands
    /// nothing, and the crossing — reported as `script.save-bound` with the
    /// elapsed milliseconds — is the readout of either.
    GivenUp,
    /// The thread refused the save before its command loop ran it — closed,
    /// queue-full, an engine refusal — carrying the error
    /// [`ScriptThread::save_scripts`] would have returned. Nothing is written.
    Refused(ScheduleError),
}

/// Permission-grant sessions the thread keeps (P4.12).
///
/// Pin10 caps no per-thread session count; its scripts are region objects.
/// Each session keeps a native instance between its question and its answer,
/// so Ferroan refuses the 65th open, the same count as [`RUN_QUEUE`], and a
/// close frees the slot. The bound reports as `script.perms-sessions`.
pub const PERMS_SESSIONS: usize = 64;

/// `Stopwatch.Frequency` for the elapsed time measured on this thread. The
/// worker reads nanoseconds, and the script-stats fixture uses this frequency.
pub const TICK_FREQUENCY: i64 = 1_000_000_000;

/// Commands waiting for the script thread. The channel refuses the next
/// command once this many are already waiting. An eval uses [`MAILBOX`].
pub const COMMAND_QUEUE: usize = 64;

/// Evals the script thread holds at once. The worker may be inside another
/// command; this is only the waiting slot.
const MAILBOX: usize = 1;

/// One reserved eval plus the reserved commands.
const JOB_SLOTS: usize = MAILBOX + COMMAND_QUEUE;

/// The one slot the lane's wake holds besides [`JOB_SLOTS`]. The wake is not a
/// reserved command — it occupies no `script.command-queue` slot and is never
/// refused on one — so the channel carries one more place than the published
/// bound, and the bound itself stays what `reserve` admits. The lane rouses the
/// loop through at most one wake at a time (`LaneCore::rouse`), which is what
/// keeps that extra place enough.
const LANE_WAKE_SLOT: usize = 1;

/// Why a script was parked.
///
/// Phlox `WakeEvent`. Only [`Self::None`] returns to the run queue on its
/// own. A region session's timer wake posts the session's `timer` event
/// when the scheduler fires it and makes the session runnable (P4.6); on
/// the injected-clock lists a timer, touch or minimum-delay wake leaves the
/// heap and stays ineligible until an event is queued or a plain wake is
/// due, as those lists have no sessions to post.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    /// A plain sleep. The script returns to the run queue.
    None,
    /// A timer wake. The region sessions post the fired script's `timer`
    /// event when the scheduler fires the wake (P4.6).
    Timer,
    /// A touch repeat. A region session's fired touch wake posts the
    /// session's `touch` event when its touch sequence is active and makes
    /// the session runnable (Q272), as `CheckSleepingScripts` posts when
    /// `TouchActive` (`PhloxExecutionScheduler.cs` 1609-1620); the fire
    /// consumes the wake, as the pin consumes the touch handle with it.
    Touch,
    /// The minimum event delay. On the injected-clock lists, expiry does
    /// not run the script: an event queued afterwards, or a later plain
    /// wake, does. On the region sessions' host a [`Self::MinDelay`] wake
    /// is collected at expiry and delivered by the minimum event delay's
    /// hold (`CheckSleepingScripts`' MinDelay case, P4.10).
    MinDelay,
}

/// One script still asleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sleeping {
    /// The id the caller parked.
    pub id: u64,
    /// The injected clock value that makes this wake due.
    pub ready_on: u64,
    /// Why it was parked.
    pub wake: Wake,
}

/// The run queue and the sleep heap after one tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    /// Scripts waiting to run, in arrival order.
    pub running: Vec<u64>,
    /// Scripts still asleep.
    pub sleeping: Vec<Sleeping>,
}

/// A held session's run state, as the pin's `RuntimeState.Status` spells it
/// for the states a held session reads between drives (P4.6's recording
/// reads `Waiting` and `Sleeping`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    /// The script is idle or queued: not in a handler and not parked in a
    /// sleep (`RuntimeState.Waiting`). An armed timer wake does not make a
    /// script sleep.
    Waiting,
    /// The script is parked in a sleep it asked for
    /// (`RuntimeState.Sleeping`).
    Sleeping,
}

impl RunState {
    /// The state's name as the pin spells it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Waiting => "Waiting",
            Self::Sleeping => "Sleeping",
        }
    }
}

/// What one held session's timer state reads at an observation point
/// (P4.6): the recording's engine read-backs — the applied interval, the
/// timer handle count, the armed-at reading, the scheduler's earliest
/// sleep-heap wake, the posted queue and the run state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionState {
    /// The scheduler clock's reading at the observation: the frozen clock
    /// when the thread's clock is frozen, else the thread's monotonic
    /// milliseconds since it started.
    pub now: u64,
    /// The applied timer interval in milliseconds (`RuntimeState.TimerInterval`),
    /// raw: a stopped timer holds 0 and a negative request holds its own
    /// value.
    pub interval_ms: i64,
    /// The timer handle count (`m_TimerHandles`): 0 or 1.
    pub handles: u64,
    /// The clock reading the timer was last armed at
    /// (`RuntimeState.TimerLastScheduledOn`), when this session armed one.
    pub armed_at: Option<u64>,
    /// The scheduler's earliest sleep-heap wake (the `DoWork` wake reading,
    /// `PhloxExecutionScheduler.cs` 1372), absolute, when the heap holds one.
    pub wake: Option<u64>,
    /// The posted queue's kinds, front first, as the recording's queue
    /// phrase spells them (`TIMER`, `LISTEN`).
    pub queue: Vec<&'static str>,
    /// The script's run state.
    pub runstate: RunState,
    /// The session's active listen registrations after the last drive
    /// (Q245): `llListen` registrations, zeroed by a state change's or a
    /// reset's release (`OnStateChange` and `OnScriptReset`) and re-armed by
    /// the new state's own. The reset recording's `listens armed` and
    /// `listens after` read this.
    pub listens: u64,
    /// The reset throttle's sleep count for this session (Q245): the pin's
    /// `ResetSleepCount` (`LSLSystemAPI.cs` 894), the number of times the
    /// throttle has put the script to sleep for resetting too often. The
    /// storm recording's `reset-sleeps` reads this.
    pub reset_sleeps: u64,
}

/// The report of one frozen-clock drain (P4.6's verification seam).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionPump {
    /// The scheduler passes the drain ran.
    pub passes: u64,
    /// The drives the drain ran: one per runnable session per pass, each
    /// worth up to [`REGION_START_SLICES`] slices of interpreter work
    /// (`script.region-start-slices`, work-bounded since Q630a). This is
    /// the work the passes cost, and [`REGION_PUMP_DRIVES`] the bound on it.
    pub drives: u64,
    /// The drain stopped at [`REGION_PUMP_PASSES`] or at
    /// [`REGION_PUMP_DRIVES`] with sessions still runnable; the readout of
    /// the cap that stopped it names it.
    pub capped: bool,
}

/// The script thread did not start, or it did not finish.
#[derive(Debug)]
pub enum ThreadError {
    /// `std::thread::Builder::spawn` failed.
    Spawn,
    /// The thread ended before it reported that it had started.
    Ready,
    /// The thread panicked. The panic stays on that thread.
    Join,
}

impl fmt::Display for ThreadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Spawn => "script thread did not start",
            Self::Ready => "script thread ended before it started",
            Self::Join => "script thread panicked",
        })
    }
}

impl Error for ThreadError {}

/// The registration factory for the damage and health row's two `RunAsync`
/// calls (Q474): the region frame installs one on the script thread at
/// startup, and every region start builds `llDamage`'s and `llSetHealth`'s
/// bodies from it over the frame's request channel, per session — the pin's
/// `LSLSystemAPI` is a per-script object and reads `m_host` off itself
/// (`LSLSystemAPI.cs` 15440, 15458 at Pin10 `7dbaf74dd6`), so each body
/// carries the host the session's script runs on and the frame resolves the
/// damage source off it. `None` for a name the factory does not build: the
/// call then faults with the lane's own message, as a thread with no body
/// registered for it does.
pub type DamageLaneFactory =
    Arc<dyn Fn(&str, &ServiceHost) -> Option<LaneRegistration> + Send + Sync>;

/// One restore's body, as the caller's queue hands it to the loop: the source
/// the pin compiled, the payload the engine saved, the saved lifecycle the row
/// was written with (Q799) and the wake's remainder that row saved beside it
/// (Q799's review FIX). A name because `Command::Restore` carries a channel of
/// the four and the loop reads them apart at one `recv`.
type RestoreBody = (Vec<u8>, Vec<u8>, SavedLifecycle, Option<u64>);

/// Where one lifecycle answer goes (Q846's review FIX).
///
/// [`LifecycleAnswer::Channel`] is the blocking door's: the asker submits and
/// waits on the reply, which is what a test that owns both threads wants.
/// [`LifecycleAnswer::Sink`] is the queued door's, and it exists for one
/// reason. The
/// region frame is the thread that owns scene state and answers every script
/// scene call on its own loop (D39), and a reset runs the engine's listen
/// release and permission end through that bridge, waiting for the frame to
/// acknowledge each (`FrameBridge::deliver_release`). A frame that waited on
/// this thread for a reset therefore waited behind a reset whose own frame
/// calls waited behind it, and neither finished. The pin has no such cycle:
/// `ResetScript` (`PhloxExecutionScheduler.cs` 785-790) enqueues the id, wakes
/// the scheduler and returns void, and `GetScriptRunning` (924-939) reads
/// under `m_AllScriptsLock` on the calling thread without a hop at all. A sink
/// is what lets Ferroan keep the frame available while the command completes:
/// this thread runs it when the answer is ready, and the asker never waits.
enum LifecycleAnswer {
    Channel(Sender<Option<ScriptLifecycle>>),
    Sink(Box<dyn FnOnce(Option<ScriptLifecycle>) + Send>),
}

enum Command {
    Eval {
        chunk: Receiver<Vec<u8>>,
        reply: Sender<Result<(i32, ThreadId), ExecError>>,
    },
    Script {
        source: Receiver<Vec<u8>>,
        lsl: bool,
        reply: Sender<Result<(HostSay, ThreadId), ExecError>>,
        /// Runs on this worker after the native say, before the reply.
        deliver: Box<dyn FnOnce(&HostSay) + Send>,
    },
    /// Like `Script`, but records every say the run made.
    ScriptSays {
        source: Receiver<Vec<u8>>,
        lsl: bool,
        reply: Sender<Result<HostScriptRun, ExecError>>,
    },
    /// One fresh region start of a loaded prim's LSL item, kept by `item`.
    /// `run` false is the parcel-paused start: compiled and queued, not run.
    /// `sink` takes every drive's says. `url` is the region's URL module for
    /// the session's four URL calls (P4.F3.9, Q373); `None` is the missing
    /// module.
    RegionStart {
        item: Uuid,
        asset: Uuid,
        source: Receiver<Vec<u8>>,
        change: i32,
        /// The load's `PostOnRez` (Q450b): the rez posts `on_rez` with its
        /// `start_parameter` after `state_entry` and before the arrival
        /// changed. A region start passes false.
        post_on_rez: bool,
        /// The load's `StartParam` (Q450b): the integer `on_rez` carries and
        /// the instance keeps for `llGetStartParameter` (Q508). A region
        /// start passes 0.
        start_parameter: i32,
        run: bool,
        /// Q878's (P4.G12.12a1) loaded-and-held start: the item whose stored
        /// Running flag is off, which the pin loads and holds without starting
        /// it (`PhloxExecutionScheduler.cs` 395-405). A second figure and not
        /// `run`'s, for the reason [`ScriptThread::region_start_async`] gives.
        hold: bool,
        sink: RegionSink,
        /// The part, flags and engine layout the YEngine-only refusal names
        /// and reads when the compile refuses.
        routing: StartRouting,
        /// The host and item facts the OSSL gate reads for this session's
        /// gated calls (Q347). `None` drives with the nil host and no item.
        facts: Option<GateFacts>,
        /// The part's local id, resolved by the frame at the admission
        /// (Q372's review FIX), for the reset's HTTP release. `None` when
        /// the scene no longer holds the part.
        local: Option<u32>,
        url: Option<Arc<dyn executor::UrlHost>>,
        /// Runs on this worker with the record, after the start ran or was
        /// refused. A completion, not a reply channel (Q432c): the region
        /// frame answers its own request loop while the start runs, so a
        /// `state_entry` that makes a scene call is answered instead of
        /// deadlocking the frame that waits for this command.
        done: Box<dyn FnOnce(Result<RegionStart, ScheduleError>) + Send>,
    },
    /// One fresh region start of a loaded prim's LSL item that carries an
    /// imported state document (Q247). `body` carries the source and the
    /// document together, after the queue admits them, as `Snapshot`'s does;
    /// a document past its bound rides as the observed length, never as the
    /// bytes ([`DocumentBody`]). Everything else is `RegionStart`'s, and the
    /// completion carries the [`DocumentStart`] the plan and the engine's
    /// readouts produce.
    RegionStartDocument {
        item: Uuid,
        asset: Uuid,
        body: Receiver<(Vec<u8>, DocumentBody)>,
        change: i32,
        run: bool,
        sink: RegionSink,
        /// The part, flags and engine layout the YEngine-only refusal names
        /// and reads when the compile refuses, as `RegionStart`'s does.
        routing: StartRouting,
        /// The host and item facts the OSSL gate reads for this session's
        /// gated calls (Q347), as `RegionStart`'s does.
        facts: Option<GateFacts>,
        /// The part's local id, as `RegionStart`'s (Q372's review FIX).
        local: Option<u32>,
        url: Option<Arc<dyn executor::UrlHost>>,
        /// Runs on this worker with the record, after the start ran or was
        /// refused, as `RegionStart`'s does (Q432c).
        done: Box<dyn FnOnce(Result<DocumentStart, ScheduleError>) + Send>,
    },
    /// The record of the region-start session `item` keeps, if it is held.
    RegionState {
        item: Uuid,
        reply: Sender<Option<RegionStart>>,
    },
    /// Post one event to the region-start session `item` keeps (P4.10): the
    /// pin's delivery decision for a stimulus runs on this thread — queue,
    /// hold behind the floor's wake, or deliver now.
    RegionPost {
        item: Uuid,
        event: RegionEvent,
        reply: Sender<Result<(), ScheduleError>>,
    },
    /// Reset the region-start session `item` keeps from outside a drive
    /// (Q850): the pin's queued route, `ProcessResets` applying the viewer's
    /// reset on the scheduler thread between two slices. The command runs on
    /// this thread's command loop, which only runs between execute calls, so
    /// the reset lands where no drive is in flight and the script is resting.
    /// The reply is the pin's `ResetNow` bool — whether the script was there
    /// to reset (`PhloxExecutionScheduler.cs` 844) — and an engine refusal
    /// is the error.
    /// `None` is the queued door (Q846's review FIX): the pin's `ResetScript`
    /// (`PhloxExecutionScheduler.cs` 785-790) enqueues the id and wakes the
    /// scheduler and returns void, so a caller that must stay available to
    /// answer callbacks does not wait, and a refusal is reported on this
    /// thread instead of answered to one.
    RegionReset {
        item: Uuid,
        reply: Option<Sender<Result<bool, ScheduleError>>>,
    },
    /// What the pin's scheduler answers about the item `item`'s session
    /// (Q799): `GetScriptRunning`, `IsTerminated`, `IsParcelPaused` and
    /// `IsLoaded`, over the session's own state. `None` is the item the
    /// scheduler does not run, which answers the four `false`s
    /// (`PhloxExecutionScheduler.cs` 924-961).
    ///
    /// The answer's destination is [`LifecycleAnswer`]: a channel the asker
    /// waits on, or a sink the asker hands over and never waits for (Q846's
    /// review FIX).
    RegionLifecycle {
        item: Uuid,
        answer: LifecycleAnswer,
    },
    /// Ask for the item `item`'s session to be started or stopped from
    /// outside a drive (Q799): the pin's `ChangeEnabledStatus`
    /// (`PhloxExecutionScheduler.cs` 774-783), which records the request
    /// and wakes the scheduler rather than applying it, so a read taken
    /// before the next `DoWork` answers the request it has not applied
    /// yet (`GetScriptRunning` 924-939). The reply says whether the
    /// session was there to ask about, and `None` is the queued door
    /// (Q846's review FIX), which reports nothing at all.
    RegionSetEnabled {
        item: Uuid,
        enable: bool,
        reply: Option<Sender<bool>>,
    },
    /// Test-only injection seam (Q630a): write `seconds` as the held
    /// session's engine sleep without the host-glue mark, between drives.
    /// The command loop runs only between execute calls, so the write
    /// lands where no drive is in flight.
    InjectUnmarkedSleep {
        item: Uuid,
        seconds: f32,
        reply: Sender<Result<(), ScheduleError>>,
    },
    /// The minimum event delay state of the region-start session `item`
    /// keeps, if it is held (P4.10).
    RegionDelayState {
        item: Uuid,
        reply: Sender<Option<RegionDelay>>,
    },
    /// Save every held script's thread. The command runs on this thread's
    /// command loop, which only runs between execute calls, so the save
    /// waits behind any drive in flight and reads a resting script.
    ///
    /// `write` takes the payloads when the save answers, so the caller's
    /// store is written by the loop that holds them and not by whoever asked:
    /// a caller whose wait ran out and gave up (Q802's review round) leaves
    /// this command queued, and the store is still written when the drive in
    /// flight returns and the loop comes back to it. The reply carries the
    /// entries either way, so a caller still waiting reads them itself; the
    /// two copies are the payloads the loop just serialized, made once at a
    /// region stop.
    SaveAll {
        reply: Sender<Result<Vec<SavedScript>, ScheduleError>>,
        write: Option<Box<dyn FnOnce(Vec<SavedScript>) + Send>>,
    },
    /// Restore one saved script as a held session, driven by the scheduler
    /// from where its payload left it. `asset` is the script asset's UUID
    /// the pin's kill shout carries, as the region start's is (Q336). The
    /// body carries the source, the payload, the saved lifecycle the row was
    /// written with (Q799) and the wake's remainder that row saved beside it
    /// (Q799's review FIX); the caller copies them only after the queue admits
    /// it.
    Restore {
        item: Uuid,
        asset: Uuid,
        body: Receiver<RestoreBody>,
        sink: RegionSink,
        /// The routing a region's restart carries for the session (Q802):
        /// the part, the gate facts and the local id the session seats its
        /// scene calls and service bodies on. `None` rides a restore outside
        /// a region restart, and the session answers no scene call.
        routing: Option<RestoreRouting>,
        /// Runs on this worker with the record, after the restore ran or was
        /// refused. A completion, not a reply channel, for the reason Q432c
        /// set for the fresh start — applied to the restore by Q802: the
        /// restart's frame loop answers its own requests while the restore
        /// waits its turn, and a session another drive parked in a scene
        /// call is answered instead of deadlocking the frame that waits.
        done: Box<dyn FnOnce(Result<RegionStart, ScheduleError>) + Send>,
    },
    /// Run one LSL script with its snapshot globals written in. The source
    /// and the encoded globals arrive together, after the queue accepts them.
    Snapshot {
        body: Receiver<(Vec<u8>, Vec<u8>)>,
        reply: Sender<Result<(HostSay, ThreadId), ExecError>>,
    },
    /// Post one listen event to the held region-start session `item`
    /// (Q836's production seam: the frame's listen delivery posts the event
    /// every matching registration made, and P4.6's recording drives ride the
    /// same post). The event is the channel, the listener's name, the sender
    /// key and the message.
    ///
    /// It carries no reply and is never blocked on, as `PostRemoteData` does:
    /// the frame posts while the script thread sits inside a scene call whose
    /// answer the frame owes, so a wait for this command's admission would
    /// deadlock the call in flight (D6, D39). An item the thread does not hold
    /// is dropped, as it is at the pin, whose `PostScriptEvent` hands the event
    /// to the scheduler for whatever item it is given and whose queue then drops
    /// an event for a script that is not there, counting the drop
    /// (`PhloxExecutionScheduler.cs` 1748-1756 at Pin10).
    PostListen {
        item: Uuid,
        post: ListenPost,
    },
    /// Post one `remote_data` event to the held region-start session
    /// `item` (Q443's pump seam: the frame's XML-RPC pump posts the
    /// module's completed requests and answers, and the open's own body
    /// posts the channel event). An item the thread does not hold is dropped,
    /// as the pin's `PostScriptEvent` answers false and its pump ignores the
    /// answer (`XmlRequest.cs` 126).
    PostRemoteData {
        item: Uuid,
        post: RemoteDataPost,
    },
    /// Post one `http_response` event to the held region-start session
    /// `item` (Q372's pump seam): the frame's HTTP pump posts every completed
    /// request to the prim it belongs to, once per script of it, through
    /// here. Like `PostRemoteData` this carries no reply and is never blocked
    /// on, and an item the thread does not hold is dropped, as the pin's
    /// `PostObjectEvent` answers false and its pump moves on
    /// (`HttpRequest.cs` 102-110, the pin's own `PostScriptEvent` drop).
    PostHttpResponse {
        item: Uuid,
        post: HttpResponsePost,
    },
    /// Post one inbound `http_request` event to the held region-start session
    /// `item` (Q844a): the region's URL listener posts one to the script that
    /// asked for the URL when a client reaches it, through here, so the post
    /// rides the session's posted queue, its depth and its drop count are the
    /// posted queue's `script.event-queue`, and the next drive delivers it as
    /// the `FERROAN_HEAD_HTTP_REQUEST` head kind. The engine's URL events carry
    /// only the grant and the denial a call answers. Like `PostHttpResponse`
    /// this carries no reply and is never blocked on, and an item the thread
    /// does not hold is dropped, as the pin's `PostScriptEvent` answers false
    /// for a gone item (`UrlModule.cs` 807 at Pin10 `7dbaf74dd6` — the engine
    /// looks the item up and posts nothing when it is not there).
    PostHttpRequest {
        item: Uuid,
        post: HttpRequestPost,
    },
    /// Post one touch or collision object event to the held region-start
    /// session `item` (Q272's stimulus seam): the command runs the pin's
    /// `ProcessEventQueue` rules for the post — the grab update's fold onto
    /// the touch repeat already waiting, the touch sequence's hooks — then
    /// queues the event under the queue's own depth rules
    /// (`PhloxExecutionScheduler.cs` 1809-1813). The post is owned: its
    /// bounds were checked and its data copied before the queue admitted
    /// this command.
    PostObject {
        item: Uuid,
        post: ObjectPost,
        reply: Sender<Result<(), ScheduleError>>,
    },
    /// Route one viewer touch through the pin's pass rule (Q837): the
    /// region's grab path posts `touch_start`, `touch` and `touch_end`
    /// through here, one post per viewer packet, with the route naming the
    /// touched part and — when the pin's pass rule carries the touch to it —
    /// its root. The arm runs the pin's `ProcessObjectGrab` gate and pass
    /// rule (`Scene.PacketHandlers.cs` 315-429 at Pin10 `7dbaf74dd6`), then
    /// the pin's queue rules for every post it admits, as `PostObject` does
    /// for one item. Like the never-wait posts this carries no reply: the
    /// frame posts from inside the scene call's answer, so a wait for
    /// admission would deadlock the call in flight.
    PostObjectTouch {
        route: ObjectTouchRoute,
        post: ObjectPost,
    },
    /// The posted-object-event log of the held region-start session `item`,
    /// if it is held (Q272's observation seam): what each touch or collision
    /// event became, with the detect records it carried, since the last
    /// readout. The readout drains the log and the cut count.
    PostedEvents {
        item: Uuid,
        reply: Sender<Option<PostedEvents>>,
    },
    /// Post one `dataserver` event to the held region-start session `item`
    /// (Q375's fetch-answer seam: the region's notecard fan-out posts the
    /// answer to every script of the prim once its fetch lands). Like
    /// `PostRemoteData` this carries no reply and is never blocked on, and
    /// an item the thread does not hold is dropped, as the pin's
    /// `PostScriptEvent` answers false when the item is not registered and
    /// the fan-out moves on (`PhloxEngine.cs` 2155-2163).
    PostDataserver {
        item: Uuid,
        post: DataserverPost,
    },
    /// Post one target event to the held region-start session `item`
    /// (Q466's check seam): the frame's target check posts the `at_target`
    /// or `at_rot_target` of every reached target and one `not_at` of every
    /// script that missed, to the scripts the targets belong to. Like
    /// `PostDataserver` this carries no reply and is never blocked on, and
    /// an item the thread does not hold is dropped, as the pin's
    /// `PostScriptEvent` answers false when the item is not registered
    /// (`EventManager.TriggerAtTargetEvent`'s delegate call,
    /// `EventManager.cs` 2360-2440). The post is owned: its bounds were
    /// checked and its values copied before the queue admitted this command.
    PostTarget {
        item: Uuid,
        post: TargetPost,
    },
    /// Hand the held region-start session `item` one DEBUG_CHANNEL say the
    /// frame owes it outside a call (Q375's fetch-failure shout: the pin's
    /// `ShoutError` on the thread pool's own thread, `LSLSystemAPI.cs`
    /// 426, 437 — no pause, no event). The text arrives already cut and
    /// prefixed as the pin's `ShoutError` cuts and prefixes it. Like
    /// `PostRemoteData` this carries no reply and is never blocked on, and
    /// an item the thread does not hold is dropped, as its event was.
    PostShout {
        item: Uuid,
        text: String,
    },
    /// Post one `link_message` event to the held region-start session `item`
    /// (Q243's delivery seam). As `PostRemoteData` it carries no reply and is
    /// never blocked on, and an item the thread does not hold is dropped, as
    /// the pin's `PostScriptEvent` answers false for an item its scheduler
    /// does not run.
    PostLinkMessage {
        item: Uuid,
        post: LinkMessagePost,
    },

    /// Post one `changed` event to the held region-start session `item`
    /// (Q507's channel): the frame posts a part's changed mask when a write
    /// fires the pin's `TriggerScriptChangedEvent`. Like `PostRemoteData`
    /// this carries no reply and is never blocked on: the frame posts it
    /// while the script thread may sit inside a scene call whose answer the
    /// frame owes. An item the thread does not hold is dropped, as the pin's
    /// `PostScriptEvent` answers false and its lane ignores the answer.
    PostChanged {
        item: Uuid,
        change: i32,
    },
    /// Post one `control` event to the held region-start session `item`
    /// (Q475's channel): the viewer's control input, for the scripts holding
    /// the controls. The never-wait shape of `PostChanged`, and the one post
    /// the command loop may drop on the queue's own state: a control whose
    /// change word is zero while a control already waits (Halcyon's
    /// client-spam rule, `PhloxExecutionScheduler.cs` 1860-1865).
    PostControl {
        item: Uuid,
        post: ControlPost,
    },
    /// Post one damage event to the held region-start session `item` (Q474's
    /// delivery seam): the region's damage delivery posts `on_damage` and
    /// `final_damage` to every script on every worn attachment, as
    /// `PhloxEngine.OnAvatarDamage` and `OnAvatarDamageApplied` post them
    /// (`PhloxEngine.cs` 1871-1911 at Pin10). The never-wait shape of
    /// `PostControl`, and the one post whose drop the loop must report back
    /// to the door's counter: a post this loop does not queue — an item the
    /// thread does not hold, or one the admission rules drop — signals the
    /// post's completion here, as the pin signals a post that was not made
    /// (`PhloxEngine.cs` 1886), and a queued one signals where its delivery
    /// finishes or drops.
    PostDamage {
        item: Uuid,
        post: DamagePost,
    },
    /// Post one `object_rez` event to the held region-start session `item`
    /// (Q450c's channel): the rezzed root's key, for the scripts of the prim a
    /// rez named. The never-wait shape of `PostChanged`, and one post per item
    /// the caller's own walk makes — the pin's `DrainPrimLane` hands the one
    /// `EventParams` to every `LSLText` item of the prim it walked
    /// (`PhloxEngine.cs` 2036-2044), so the frame walks the prim's items and
    /// sends this command once per script, as `PostLinkMessage` does. An item
    /// the thread does not hold is dropped, as the pin's `PostScriptEvent`
    /// answers false and its lane ignores the answer.
    PostObjectRez {
        item: Uuid,
        root: [u8; 16],
    },
    /// Post one `attach` event to the held region-start session `item`
    /// (Q478's channel): the wearer's key, for the scripts of the prim the
    /// attach named. The never-wait shape of `PostChanged`, and one post per
    /// item the caller's own walk makes — the pin's `PhloxEngine.OnAttach`
    /// posts the avatar's key through `PostObjectEvent` and its
    /// `DrainPrimLane` hands the one `EventParams` to every `LSLText` item of
    /// the prim it walked (`PhloxEngine.cs` 1315-1323 and 2036-2044 at Pin10),
    /// so the frame walks the prim's items and sends this command once per
    /// script, as `PostObjectRez` does. An item the thread does not hold is
    /// dropped, as the pin's `PostScriptEvent` answers false and its lane
    /// ignores the answer.
    PostAttach {
        item: Uuid,
        key: [u8; 16],
    },
    /// Post one `linkset_data` event to the held region-start session `item`
    /// (Q440's channel): the frame posts the store's action, name and value to
    /// every script of the linkset when a `llLinksetData*` body changes it, as
    /// the pin's `PostObjectLinksetDataEvent` fans out to every prim of the
    /// group. The never-wait shape of `PostChanged`: an item the thread does
    /// not hold is dropped, as the pin's `PostScriptEvent` answers false and
    /// its lane ignores the answer.
    PostLinksetData {
        item: Uuid,
        post: LinksetDataPost,
    },
    /// Post one `run_time_permissions` event to the held region-start session
    /// `item` (Q809's channel): the granted mask, for the script whose
    /// `llRequestPermissions` opened the question the granter answered. The
    /// never-wait shape of `PostChanged`, and the frame posts it from inside
    /// the scene call's answer, so a wait for admission would deadlock the
    /// call in flight. An item the thread does not hold is dropped, as the
    /// pin's `PostScriptEvent` answers false and its lane ignores the answer.
    PostRunTimePermissions {
        item: Uuid,
        mask: i32,
    },
    /// Post one sensor sweep's event to the held region-start session `item`
    /// (Q845's channel): a `sensor` with the detected records and their count,
    /// or a `no_sensor` with the array its post rides. The pin posts one event
    /// to one item, not to every script of the prim — `SensorSweep` ends with
    /// `PostScriptEvent(ts.itemID, ...)` (`SensorRepeat.cs` 208, 239 and 243-246 at
    /// Pin10) and `PhloxEngine.PostScriptEvent` hands it to
    /// `m_ExeScheduler.PostEvent(itemID, evt)` (`PhloxEngine.cs` 1796), the one
    /// session that item names — so the frame sends this command once per due
    /// repeater, for the item the repeater belongs to. The never-wait shape of
    /// `PostChanged`: the sweep runs on the frame thread and the frame loop
    /// never waits for the script thread. The two refusals do not report alike:
    /// a post the queue refuses is dropped and reported through
    /// `PostedQueue::push`'s own bound ids, while an item the thread does not
    /// hold is dropped with no report at all, as the pin's `PostScriptEvent`
    /// answers false and its caller ignores the answer.
    PostSensor {
        item: Uuid,
        post: SensorPost,
    },
    /// The timer state of the held region-start session `item`, if it is
    /// held (P4.6's observation seam: the recording's engine read-backs).
    SessionState {
        item: Uuid,
        reply: Sender<Option<SessionState>>,
    },
    /// Freeze the region sessions' clock at `now`, or lift the freeze with
    /// `None`, and drain the scheduler at the reading (P4.6's verification
    /// seam, the pin's `Clock.SetSourceForTesting` with the harness's pump).
    /// The reply is the drain's report.
    SetRegionClock {
        now: Option<u64>,
        reply: Sender<Result<RegionPump, ScheduleError>>,
    },
    Grow {
        /// The grow request the boundary operation admits or refuses.
        requested: u64,
        source: Receiver<Vec<u8>>,
        reply: Sender<Result<MemoryGrow, ExecError>>,
    },
    Host {
        source: Receiver<Vec<u8>>,
        reply: Sender<Result<MemoryHost, ExecError>>,
    },
    Pair {
        source: Receiver<Vec<u8>>,
        reply: Sender<Result<MemoryPair, ExecError>>,
    },
    Fault {
        source: Receiver<Vec<u8>>,
        reply: Sender<Result<MemoryFault, ExecError>>,
    },
    #[cfg(feature = "conformance")]
    Conformance {
        source: Receiver<Vec<u8>>,
        name: String,
        case: ConformanceCase,
        reply: Sender<Result<ConformanceRun, ExecError>>,
    },
    Stop,
    Enqueue {
        id: u64,
        reply: Sender<Result<(), ScheduleError>>,
    },
    Sleep {
        id: u64,
        ready_on: u64,
        wake: Wake,
        reply: Sender<Result<(), ScheduleError>>,
    },
    Tick {
        now: u64,
        reply: Sender<Result<Schedule, ScheduleError>>,
    },
    Quanta {
        source: Receiver<Vec<u8>>,
        clock_step: f64,
        quanta: f64,
        reply: Sender<Result<QuantaRun, ScheduleError>>,
    },
    Begin {
        id: u64,
        source: Receiver<Vec<u8>>,
        clock_step: f64,
        quanta: f64,
        reply: Sender<Result<QuantaSlice, ScheduleError>>,
    },
    Resume {
        id: u64,
        reply: Sender<Result<QuantaSlice, ScheduleError>>,
    },
    /// Open one permission-grant session (P4.12): run the source's
    /// `state_entry`, keep the script, and return the run's first
    /// observations. The task and owner keys are checked before the command
    /// is sent; the source is copied only after the queue accepts the request.
    PermsOpen {
        id: u64,
        source: Receiver<Vec<u8>>,
        task: String,
        owner: String,
        reply: Sender<Result<PermsRun, ScheduleError>>,
    },
    /// The host's answer to a session's pending question, and the run's
    /// observations after it.
    PermsAnswer {
        id: u64,
        granter: String,
        answer: i32,
        reply: Sender<Result<PermsRun, ScheduleError>>,
    },
    /// Close one session. The reply is whether it was open.
    PermsClose {
        id: u64,
        reply: Sender<bool>,
    },
    /// Run the default script's `state_entry` and keep `id` counted.
    Rez {
        id: u64,
        source: Receiver<Vec<u8>>,
        lsl: bool,
        /// The object, flags and engine layout the YEngine-only refusal names
        /// and reads when the compile refuses.
        routing: RezRouting,
        /// The start parameter the rezzed script keeps for its
        /// [`Self::rez_start_param`]: a successful run records it beside the
        /// counted `id`, as the pin's engine gives the fresh instance its
        /// `StartParameter` (`PhloxExecutionScheduler.cs` 368 at Pin10). The
        /// drive does not read it — `llGetStartParameter` is a later row's —
        /// and the record retires with the count at `Derez`.
        start_param: i32,
        deliver: Box<dyn FnOnce(&HostSay) + Send>,
        done: Box<dyn FnOnce(Result<HostSay, RezError>) + Send>,
    },
    /// The start parameter a counted rez `id` keeps, if it is counted. The
    /// reply runs on this thread's command loop, behind any drive in flight.
    RezStartParam {
        id: u64,
        reply: Sender<Option<i32>>,
    },
    /// Stop counting `id`. `done` runs on this worker with whether it was
    /// counted, as [`Command::RegionStart`]'s does: the frame answers its
    /// own request loop while the command waits for a drive to end, and a
    /// drive that makes a scene call must be answerable (Q432c).
    Derez {
        id: u64,
        done: Box<dyn FnOnce(bool) + Send>,
    },
    /// One region frame: fold the measured time and store the frame's
    /// dilation, and its sim FPS when it carries one. The frame does not
    /// wait for it.
    EndFrame {
        sim_fps: Option<f32>,
        time_dilation: f32,
    },
    /// The three script stats. Time and events go back to zero. `publish`
    /// runs on this thread with the report.
    Report {
        per_frame_factor: f32,
        update_time_factor: f32,
        /// `lastReportedSimFPS` of the interval this report closes.
        sim_fps: Option<f32>,
        publish: Box<dyn FnOnce(ScriptWire) + Send>,
    },
    /// The OSSL gate for the scripts this thread runs from now on (Q418,
    /// Q345, Q348): `denial` is the master switch, `None` on and `Some` the
    /// gate's denial text, `named` the verdicts for the names whose bodies
    /// pass a key of their own to the pin's gate — Q345's `osMax`, which
    /// `LSLSystemAPI.cs` 12406-12410 gates on `osGetRezzingObject` (TB288).
    /// Each entry is the name the shim asks about and the gate's denial text
    /// for it; a name the gate allows is left out. Since Q348 the command
    /// also carries the gate itself: the bound `os*` bodies (`osFormatString`,
    /// P4.F1.13b) run the whole [`OsslGate::check_call`], master switch and
    /// per-function test, against it. The reply is whether the shim took
    /// both.
    Ossl {
        denial: Option<String>,
        named: Vec<(String, String)>,
        gate: Option<Arc<OsslGate>>,
        reply: Sender<bool>,
    },
    /// The engine's anti-abuse switches for the scripts this thread runs
    /// from now on (Q348): `[InWorldz.Phlox] FormatStringThrottle` and
    /// `ChatThrottle`. The reply is whether the thread took them; nothing in
    /// the command can fail. The struct carries `HttpInFlightThrottle` too
    /// (Q372), but that one is the frame's to read — the script thread's
    /// engine state has no third switch.
    Throttles {
        throttles: EngineThrottles,
        reply: Sender<bool>,
    },
    /// The pair `llGetRegionFPS` and `llGetRegionTimeDilation` return.
    /// `done` runs on this worker with it, as [`Command::RegionStart`]'s
    /// does (Q432c).
    Clock {
        done: Box<dyn FnOnce(RegionClock) + Send>,
    },
    /// The scene-call bridge the region frame installed at startup (Q432c):
    /// every drive of a session with an owner runs under it, and the reply
    /// is whether the shim took it. The gate's own shape
    /// ([`Command::Ossl`]), for the same reason: it must be in place before
    /// the first script runs, and commands run in order.
    SceneBridge {
        bridge: Arc<dyn SceneBridge>,
        reply: Sender<bool>,
    },
    /// The region's services behind one door per session (Q273a): every region
    /// start after this one boxes its session's door from it and registers the
    /// production lane bodies over it. The scene bridge's own shape, for the
    /// same reason: it must be in place before the first script runs, and
    /// commands run in order.
    ServiceSource {
        source: Arc<dyn ServiceDoorSource>,
        reply: Sender<bool>,
    },
    /// The damage and health row's registration factory (Q474): the region
    /// frame installs it at startup, and every region start after this one
    /// builds `llDamage`'s and `llSetHealth`'s bodies from it per session.
    /// The service source's own shape, for the same reason: it must be in
    /// place before the first script runs, and commands run in order.
    DamageLaneFactory {
        factory: DamageLaneFactory,
        reply: Sender<bool>,
    },
    /// The seat the region frame installs for the email family's lane bodies
    /// (Q370): the part-facts ask over the frame's own request channel, the
    /// scene bridge's own shape, for the same reason — it must be in place
    /// before the first script runs, and commands run in order.
    PartFactsAsk {
        ask: Arc<dyn PartFactsAsk>,
        reply: Sender<bool>,
    },
    /// Register the body an LSL function's lane call runs (P4.21).
    LaneRegister {
        function: String,
        registration: LaneRegistration,
        reply: Sender<()>,
    },
    /// Step the lane — the deadline sweep and the guarded apply — and report
    /// its readout. The test seam for the deadline, as the pin's harness
    /// steps its frozen clock by hand (`Clock.SetSourceForTesting`).
    LaneStep {
        reply: Sender<LaneStats>,
    },
    /// The lane's readout, without stepping it.
    LaneStats {
        reply: Sender<LaneStats>,
    },
    /// A posted lane return roused the loop (`PostSyscallReturn` 1116's
    /// `m_WorkArrived`). Best effort: the loop runs the lane step at the top
    /// of every pass, so a wake the command queue refuses is picked up on the
    /// next pass anyway.
    LaneWake,
    #[cfg(test)]
    Hold {
        entered: Sender<()>,
        release: Receiver<()>,
    },
}

/// The script thread refused a schedule or quanta request.
#[derive(Debug, PartialEq)]
pub enum ScheduleError {
    /// The thread has already stopped.
    Closed,
    /// The sleep heap is at [`SLEEP_HEAP`].
    Heap,
    /// The run queue is at [`RUN_QUEUE`].
    Run,
    /// The thread already holds [`REGION_HELD`] loaded prim scripts.
    Held,
    /// The thread already holds [`PERMS_SESSIONS`] permission-grant sessions.
    Perms,
    /// The command channel already holds [`COMMAND_QUEUE`] requests.
    Backlog,
    /// The script is still on the sleep heap, or it is waiting after a timer,
    /// touch or minimum-delay wake. [`ScriptThread::tick`] has not made a
    /// plain wake due, and no event has been queued.
    Parked,
    /// The chunk is longer than the executor's byte cap.
    Chunk,
    /// The restored asset or the saved state is longer than its byte cap.
    Saved,
    /// The restored payload's memory limit is above the engine default
    /// ([`executor::DEFAULT_MEMORY_LIMIT`]): the engine applies the
    /// payload's own limit, and the session is refused rather than hand one
    /// script a heap past the default.
    MemoryLimit,
    /// The clock step or the quanta is not a finite value the shim can run.
    Clock,
    /// The slice was still preempted when the resume cap stopped it.
    Resume,
    /// The engine rejected the slice. The text is the shim's message.
    Engine(String),
    /// A loaded prim's script only YEngine can compile: it is not started,
    /// and the report named the part, the item and the reason once under
    /// [`crate::routing::YENGINE_ONLY_ROUTE`] (D125).
    Refused(Refusal),
    /// A Phlox carried-state envelope: the script is not started, and the
    /// report named the item and the engine once under
    /// [`crate::xstate::PHLOX_ENVELOPE_ROUTE`] (P4.15). The script is
    /// neither reset nor started empty.
    PhloxEnvelope(EnvelopeRefusal),
}

impl fmt::Display for ScheduleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("script thread has stopped"),
            Self::Heap => write!(f, "script sleep heap is at {SLEEP_HEAP}"),
            Self::Run => write!(f, "script run queue is at {RUN_QUEUE}"),
            Self::Held => write!(
                f,
                "script thread already holds {REGION_HELD} loaded scripts"
            ),
            Self::Perms => write!(
                f,
                "script thread holds {PERMS_SESSIONS} permission sessions"
            ),
            Self::Backlog => write!(f, "script command queue is at {COMMAND_QUEUE}"),
            Self::Parked => f.write_str("script is not due"),
            Self::Chunk => f.write_str("script chunk is too long"),
            Self::Saved => f.write_str("saved script state or asset is past its byte cap"),
            Self::MemoryLimit => {
                f.write_str("the saved state carries a memory limit above the engine default")
            }
            Self::Clock => f.write_str("script clock is not finite"),
            Self::Resume => f.write_str("quanta resume did not finish"),
            Self::Engine(message) => f.write_str(message),
            Self::Refused(refusal) => f.write_str(&refusal.message),
            Self::PhloxEnvelope(refusal) => f.write_str(&refusal.message),
        }
    }
}

impl Error for ScheduleError {}

/// A rezzed default script was not run or not kept.
#[derive(Debug)]
pub enum RezError {
    /// `id` is already counted. Nothing ran.
    Rezzed,
    /// [`REZZED`] scripts are already counted. Nothing ran.
    Full,
    /// The engine refused the source, or the thread stopped.
    Exec(ExecError),
    /// A script only YEngine can compile: the script is not started, and the
    /// report named the object, the item and the reason once under
    /// [`crate::routing::YENGINE_ONLY_ROUTE`] (D125).
    Refused(Refusal),
}

impl fmt::Display for RezError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rezzed => f.write_str("script is already rezzed"),
            Self::Full => write!(f, "script thread already holds {REZZED} rezzed scripts"),
            Self::Exec(error) => error.fmt(f),
            Self::Refused(refusal) => f.write_str(&refusal.message),
        }
    }
}

impl Error for RezError {}

/// A stats command did not reach the script thread.
#[derive(Debug, PartialEq, Eq)]
pub enum StatsError {
    /// [`COMMAND_QUEUE`] commands were already waiting.
    Backlog,
    /// The thread has stopped.
    Closed,
}

impl fmt::Display for StatsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Backlog => "script command queue is full",
            Self::Closed => "script thread has stopped",
        })
    }
}

impl Error for StatsError {}

struct Entry {
    id: u64,
    ready_on: u64,
    wake: Wake,
    pending_event: bool,
}

struct Host {
    running: Vec<u64>,
    sleeping: Vec<Entry>,
    /// Non-plain wakes reserve a waiting slot at admission. Expiry can
    /// therefore always remove a due entry from the sleep heap.
    waiting: Vec<u64>,
    /// The region sessions' host collects due [`Wake::MinDelay`] entries
    /// into [`Self::fired_min_delay`] for the minimum event delay's
    /// delivery (`CheckSleepingScripts`' MinDelay case, P4.10). The
    /// injected-clock lists keep the reservation shape above: an expired
    /// non-plain wake leaves the script ineligible until an event is queued.
    collect_min_delay: bool,
    /// The minimum-delay wakes this pass's [`Self::tick`] consumed.
    fired_min_delay: Vec<u64>,
}

impl Host {
    fn enqueue(&mut self, id: u64) -> Result<(), ScheduleError> {
        // The pin's ProcessEventQueue delivers to a Waiting script at once
        // and holds the event on a script whose sleep or minimum-delay
        // window parks it, to run when that wake expires
        // (PhloxExecutionScheduler.cs 1846-1866). A timer or touch wake
        // does not park the script: its run state is Waiting beside the
        // armed handle, so a queued event runs at once and an armed timer
        // never delays a listen event (P4.6).
        let holds = self.sleeping.iter().any(|entry| {
            entry.id == id && (entry.wake == Wake::None || entry.wake == Wake::MinDelay)
        });
        if !holds {
            if self.running.contains(&id) {
                return Ok(());
            }
            if self.running.len() >= RUN_QUEUE {
                refuse(
                    SCRIPT_RUN_QUEUE,
                    Kind::Hard,
                    count(RUN_QUEUE),
                    count(self.running.len()).saturating_add(1),
                    "script run",
                );
                return Err(ScheduleError::Run);
            }
            // A queued event is what makes an expired timer, touch or minimum
            // delay runnable. Pin9 delivers the next event only when one is queued.
            self.waiting.retain(|waiting| *waiting != id);
            self.running.push(id);
            return Ok(());
        }
        // A holding wake: the pending mark rides the wake that expires —
        // the plain sleep first, so a timer fire left pending cannot make
        // the script runnable while the sleep is still due (P4.6).
        let marked = self
            .sleeping
            .iter()
            .position(|entry| entry.id == id && entry.wake == Wake::None)
            .or_else(|| {
                self.sleeping
                    .iter()
                    .position(|entry| entry.id == id && entry.wake == Wake::MinDelay)
            });
        if let Some(at) = marked {
            self.sleeping[at].pending_event = true;
            // A fired timer's waiting entry is stale here: the event rides
            // the sleep entry now and the script is Sleeping, not Waiting.
            // Clearing it keeps the id out of other scripts' heap
            // reservations while the sleep holds it (P4.6).
            self.waiting.retain(|waiting| *waiting != id);
        }
        Ok(())
    }

    fn sleep(&mut self, id: u64, ready_on: u64, wake: Wake) -> Result<(), ScheduleError> {
        if wake != Wake::None {
            // Count other reservations, since replacing a wake reuses its
            // slot. A script holds at most one entry per kind (P4.6), so a
            // plain sleep and an armed timer can sit on the heap together.
            let replacing = self
                .sleeping
                .iter()
                .any(|entry| entry.id == id && entry.wake == wake);
            let reserved = self.waiting.iter().filter(|&&other| other != id).count()
                + self
                    .sleeping
                    .iter()
                    .filter(|entry| {
                        entry.wake != Wake::None
                            && !(entry.id == id && entry.wake == wake && replacing)
                    })
                    .count();
            if reserved >= SLEEP_HEAP {
                refuse(
                    SCRIPT_SLEEP_HEAP,
                    Kind::Hard,
                    count(SLEEP_HEAP),
                    count(reserved + 1),
                    "script sleep",
                );
                return Err(ScheduleError::Heap);
            }
        }
        if let Some(entry) = self
            .sleeping
            .iter_mut()
            .find(|entry| entry.id == id && entry.wake == wake)
        {
            entry.ready_on = ready_on;
            self.running.retain(|running| *running != id);
            self.waiting.retain(|waiting| *waiting != id);
            return Ok(());
        }
        // A second wake kind for a script already on the heap joins its own
        // entries; a new script's wake grows the heap. The cap counts
        // distinct scripts, as the docs/LIMITS.md row says, not entries: a
        // held session's plain sleep beside its armed timer is two entries
        // for one script, and must not refuse a new script inside the
        // region-held bound (P4.6).
        let held = held_scripts(&self.sleeping);
        if held >= SLEEP_HEAP && !self.sleeping.iter().any(|entry| entry.id == id) {
            refuse(
                SCRIPT_SLEEP_HEAP,
                Kind::Hard,
                count(SLEEP_HEAP),
                count(held).saturating_add(1),
                "script sleep",
            );
            return Err(ScheduleError::Heap);
        }
        self.running.retain(|running| *running != id);
        self.waiting.retain(|waiting| *waiting != id);
        self.sleeping.push(Entry {
            id,
            ready_on,
            wake,
            pending_event: false,
        });
        Ok(())
    }

    /// Wake every sleep whose ready time is at or before `now`, and report
    /// the wakes that fired: the timer wakes' ids, then the touch-repeat
    /// wakes' ids, each in the order the heap gave it up (Q272). The
    /// collecting host also takes the due minimum-delay wakes' ids into
    /// [`Self::fired_min_delay`] for the pass's delivery (P4.10). A fired
    /// entry is consumed whatever the run queue did with the script — the
    /// handle is gone with it, as `CheckSleepingScripts` removes it when
    /// the wake falls due (`PhloxExecutionScheduler.cs` 1577) — except the
    /// entry the run queue's cap pushed back, which fires again next tick.
    fn tick(&mut self, now: u64) -> (Schedule, Vec<u64>, Vec<u64>, Option<ScheduleError>) {
        let mut fired = Vec::new();
        let mut fired_touch = Vec::new();
        while let Some(index) = earliest(&self.sleeping) {
            if now < self.sleeping[index].ready_on {
                break;
            }
            let entry = self.sleeping.remove(index);
            if entry.wake == Wake::MinDelay && self.collect_min_delay {
                // The pin's CheckSleepingScripts removes the entry and,
                // when the script waits with held events, delivers the next
                // one (1598-1608 at Pin10 `7dbaf74dd6`). The delivery is
                // the pass's work; the id is what it needs. The entry is
                // consumed whatever the hold's guards read, as the heap
                // removed it before its switch (1577-1579).
                self.fired_min_delay.push(entry.id);
                continue;
            }
            if entry.wake == Wake::Timer {
                fired.push(entry.id);
            }
            if entry.wake == Wake::Touch {
                fired_touch.push(entry.id);
            }
            if entry.wake != Wake::None && !entry.pending_event {
                self.waiting.push(entry.id);
                continue;
            }
            self.waiting.retain(|waiting| *waiting != entry.id);
            if self.running.contains(&entry.id) {
                continue;
            }
            if self.running.len() >= RUN_QUEUE {
                let was_timer = entry.wake == Wake::Timer;
                let was_touch = entry.wake == Wake::Touch;
                self.sleeping.push(entry);
                if was_timer || was_touch {
                    // The entry went back on the heap; its fire is not
                    // consumed either.
                    if was_timer {
                        fired.pop();
                    }
                    if was_touch {
                        fired_touch.pop();
                    }
                }
                refuse(
                    SCRIPT_RUN_QUEUE,
                    Kind::Hard,
                    count(RUN_QUEUE),
                    count(self.running.len()).saturating_add(1),
                    "script run",
                );
                return (
                    self.snapshot(),
                    fired,
                    fired_touch,
                    Some(ScheduleError::Run),
                );
            }
            self.running.push(entry.id);
        }
        (self.snapshot(), fired, fired_touch, None)
    }

    fn asleep(&self, id: u64) -> bool {
        self.sleeping.iter().any(|entry| entry.id == id)
    }

    /// Whether a [`Wake::MinDelay`] entry for `id` is on the heap: the
    /// truth [`DelayState`]'s wake arming reads (`TrackMinDelayWake`'s
    /// `m_MinDelayHandles.ContainsKey`, `PhloxExecutionScheduler.cs`
    /// 3169-3176 at Pin10 `7dbaf74dd6`).
    fn min_delay_armed(&self, id: u64) -> bool {
        self.sleeping
            .iter()
            .any(|entry| entry.id == id && entry.wake == Wake::MinDelay)
    }

    /// How many [`Wake::MinDelay`] entries for `id` the heap holds, for
    /// the readout: zero or one.
    fn min_delay_count(&self, id: u64) -> usize {
        self.sleeping
            .iter()
            .filter(|entry| entry.id == id && entry.wake == Wake::MinDelay)
            .count()
    }

    /// Take the minimum-delay wakes the last [`Self::tick`] consumed.
    fn take_fired_min_delay(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.fired_min_delay)
    }

    /// Whether a plain sleep parks the script: the pin's
    /// `RuntimeState.Sleeping` is the sleep the script asked for, not the
    /// heap's other wakes — a script with an armed timer and no sleep reads
    /// `Waiting` (P4.6's recording ends that way with a wake armed).
    fn plain_sleep(&self, id: u64) -> bool {
        self.sleeping
            .iter()
            .any(|entry| entry.id == id && entry.wake == Wake::None)
    }

    /// The deadline of one of the session's own wakes, `None` when the heap
    /// holds no entry of that kind for it: [`Wake::None`] is the pin's
    /// `m_StdSleepHandles` and [`Wake::Timer`] its `m_TimerHandles`
    /// (`PhloxExecutionScheduler.cs` 3253-3264, the two handles
    /// `UnregisterFromNotifications` takes off the heap). A stop reads both
    /// to keep the session's rest for its start (Q799), and the heap's own
    /// snapshot cannot serve that reading: it is every session's wakes at
    /// once, and the stop needs one session's two.
    fn deadline(&self, id: u64, wake: Wake) -> Option<u64> {
        self.sleeping
            .iter()
            .find(|entry| entry.id == id && entry.wake == wake)
            .map(|entry| entry.ready_on)
    }

    /// The earliest wake on the sleep heap.
    fn next_wake(&self) -> Option<u64> {
        self.sleeping.iter().map(|entry| entry.ready_on).min()
    }

    fn waiting(&self, id: u64) -> bool {
        self.waiting.contains(&id)
    }

    /// Take a script's timer wake off the heap, if one is armed
    /// (`SetTimer`'s handle removal, `PhloxExecutionScheduler.cs`
    /// 1243-1247). True when one was removed.
    fn remove_timer(&mut self, id: u64) -> bool {
        let before = self.sleeping.len();
        self.sleeping
            .retain(|entry| !(entry.id == id && entry.wake == Wake::Timer));
        self.sleeping.len() != before
    }

    /// Take a script's touch-repeat wake off the heap, if one is armed
    /// (`touch_end`'s `RemoveWake`, `PhloxExecutionScheduler.cs`
    /// 1648-1655). True when one was removed.
    fn remove_touch(&mut self, id: u64) -> bool {
        let before = self.sleeping.len();
        self.sleeping
            .retain(|entry| !(entry.id == id && entry.wake == Wake::Touch));
        self.sleeping.len() != before
    }

    /// Drop a fired wake's waiting slot without making the script runnable.
    /// A touch repeat's fire posts nothing when the touch sequence has ended
    /// (`CheckSleepingScripts`' `TouchActive` guard,
    /// `PhloxExecutionScheduler.cs` 1609-1619), and the script stays waiting
    /// with no event queued, so the slot the tick reserved for the fire has
    /// nothing riding it (Q272).
    fn unwait(&mut self, id: u64) {
        self.waiting.retain(|waiting| *waiting != id);
    }

    /// Drop a finished or failed script from the scheduler lists.
    fn forget(&mut self, id: u64) {
        self.running.retain(|running| *running != id);
        self.sleeping.retain(|entry| entry.id != id);
        self.waiting.retain(|waiting| *waiting != id);
    }

    /// Drop a *settled* script from the scheduler lists: a start that
    /// finished leaves the run queue, the waiting list and any plain sleep,
    /// but keeps its non-plain wakes — an armed timer fires and posts, and
    /// the pin's heap keeps the entry for a script whose start is done
    /// (`PhloxExecutionScheduler.cs` `TrackTimer`, 3437-3450). A failed
    /// script leaves everything ([`Self::forget`]), as the pin's kill takes
    /// the interpreter with it.
    fn settle(&mut self, id: u64) {
        self.running.retain(|running| *running != id);
        self.waiting.retain(|waiting| *waiting != id);
        self.sleeping
            .retain(|entry| entry.id != id || entry.wake != Wake::None);
    }

    fn snapshot(&self) -> Schedule {
        let mut sleeping: Vec<Sleeping> = self
            .sleeping
            .iter()
            .map(|entry| Sleeping {
                id: entry.id,
                ready_on: entry.ready_on,
                wake: entry.wake,
            })
            .collect();
        sleeping.sort_by_key(|entry| (entry.ready_on, entry.id));
        Schedule {
            running: self.running.clone(),
            sleeping,
        }
    }
}

/// One region start that carries an imported state (Q247): the record the
/// start produced, the plan the document read to, the refusal that sent the
/// start down the pin's fresh default start, and the engine's state register
/// after the import.
///
/// The pin's reader never refuses a start: `SetXMLState` refuses the
/// document's form before the `.state` file is written, and a read failure
/// inside `processXstate` deletes the file and starts the script fresh
/// (`XMRInstCtor.cs` 376-440). [`DocumentStart::failure`] carries that
/// refusal, and `start` is then the fresh start's record: `queued_state_entry`
/// true again, the state `default`, and nothing the document placed.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentStart {
    /// The record [`ScriptThread::region_start`]'s completion carries: the
    /// drive's says, ran events, sleep and finished readouts. For an applied
    /// document `queued_state_entry` is false — the import posts none — and
    /// `queued_changed` is the document's Running flag conjoined with the
    /// imported state handling `changed()`.
    pub start: RegionStart,
    /// The plan the document read to: the state index, the Running flag, the
    /// encoded globals and the per-entry outcomes. `None` when the document
    /// was refused and the start ran without it.
    pub plan: Option<Plan>,
    /// The refusal, when the document was refused or its blob crossed a
    /// bound. The pin logs the failure and starts fresh
    /// (`XMRInstCtor.cs` 377-390); this start is that fresh start.
    pub failure: Option<DocumentError>,
    /// The engine's state register after the import and the drive: the index
    /// the recording's `state` line resolves through the name table. `0` on
    /// the fresh-start fallback — the pin's reset answers stateCode 0
    /// (`XMRInstCtor.cs` 426-440), and the name table's 0 is `default`.
    pub current_state: i32,
}

/// One loaded prim script the thread keeps from a fresh region start or a
/// region restart's restore (Q802). `held_id` is its key on the region
/// sessions' run queue and sleep heap;
/// `paused` is the parcel's pause, kept for the session's whole lifetime;
/// `state` is the record the last drive reported; `posted` is the session's
/// queued events (P4.6), whose front each drive is handed to deliver;
/// `timer` is the session's timer state.
struct RegionHeld {
    session: RegionSession,
    held_id: u64,
    paused: bool,
    /// The owner's Running flag: the pin's `RuntimeState.GeneralEnable`
    /// (`RuntimeState.cs` 112). A fresh start is born enabled
    /// (`RuntimeState.cs` 392, the constructor's own assignment); a stop, a
    /// crash and a reset of a stopped script turn it off, and a reset of a
    /// crashed script turns it on (`ResetNow` 857-867). [`Self::running`]
    /// is the pin's `GetScriptRunning`, which reads it.
    ///
    /// The pin also loads an item whose stored flag is off stopped and
    /// held fresh (`PhloxExecutionScheduler.cs` 395-405, `m_HeldFresh`), and
    /// a load with the flag off answers `held_fresh` at
    /// [`ApplyEnableDisable`]'s 2043-2060. Q878 (P4.G12.12a1) landed that
    /// branch and [`Self::held_fresh`] with it. A row that restores stopped is
    /// the other way in — [`ScriptThread::restore_script`] holds it born
    /// stopped, and the pin's restore arm does not add it to `m_HeldFresh`
    /// either (440-465) — so its first enable takes [`start_after_stop`]'s arm
    /// and not the held-fresh one.
    general_enable: bool,
    /// Whether this session is one the pin's `m_HeldFresh` holds
    /// (`PhloxExecutionScheduler.cs` 80, 402): a fresh start of an item whose
    /// stored Running flag is off, which the load built with
    /// [`Self::general_enable`] off, its `state_entry` owed and nothing on any
    /// list (395-405). The owner's tick is the only way in: the held-fresh arm
    /// of [`ApplyEnableDisable`] (2049-2057) spends the member, posts the owed
    /// `state_entry` and queues the script, and a script not on any list
    /// otherwise stays there — [`drive_held`]'s own guard takes nothing while
    /// the flag is off, as the pin's `Enabled` does.
    ///
    /// A reset spends it too (`ResetNow` 858, "a reset of a held script owes
    /// it nothing more"), and so does the session leaving: the pin removes the
    /// id at `RemoveScript` (1281), and here the member rides in the session
    /// and goes with it. A row that restores stopped is never a member — the
    /// pin's restore arm does not add one (440-465) — so its first enable takes
    /// [`start_after_stop`]'s arm.
    held_fresh: bool,
    /// Why the engine ended the script, the pin's
    /// `RuntimeState.TerminatedReason` (`RuntimeState.cs` 342). `Some` is
    /// the pin's `IsTerminated` (`PhloxExecutionScheduler.cs` 942-946); a
    /// reset clears it and starts the script again (`ResetNow` 861-867).
    /// The session stays held while this holds, as the pin's interpreter
    /// stays in `m_AllScripts` — the decision Q799's brief settled.
    terminated: Option<String>,
    /// The latest start or stop asked for this item and not yet applied,
    /// with the sequence it was asked under: the pin's `m_PendingEnable`
    /// and `m_EnableSeq` (`PhloxExecutionScheduler.cs` 138-139).
    /// [`Self::running`] reads it before the flag, and
    /// [`process_enable_disable`] applies it and drops the entry.
    pending_enable: Option<(bool, u64)>,
    /// The sequence counter the pending entry carries, `m_EnableSeq`.
    enable_seq: u64,
    /// The script asset's UUID, the one the pin's kill shout carries
    /// (`ScriptAsset.AssetId`, `PhloxExecutionScheduler.cs` 3475).
    asset: Uuid,
    /// The part the session's script belongs to, the owner its scene calls
    /// name (Q432c). A region's restart carries it for the restored session
    /// (Q802), the pin's restored script keeping its host for its life;
    /// `None` is a restore outside a region restart, whose scene calls stay
    /// refused (Q432c).
    owner: Option<SceneOwner>,
    /// The part's local id, resolved by the frame at the admission (Q372's
    /// review FIX) and carried for the reset's HTTP release: the pin's API
    /// object keeps `m_localID` for the instance's life
    /// (`LSLSystemAPI.cs` at Pin10 `7dbaf74dd6`), and the reset's release
    /// hands the same identity to the door's `forget`. `None` on a restore
    /// that carries no routing and on a part the scene no longer holds: an
    /// unrouted restore holds no request — its scene calls are refused — and
    /// a part that is gone answers no scene call the request would ride in.
    local: Option<u32>,
    sink: RegionSink,
    state: RegionStart,
    /// The host and item facts the OSSL gate reads for this session's gated
    /// calls (Q347), set around every drive. A region's restart carries the
    /// facts the frame resolved for the restored session (Q802); `None` is a
    /// restore that carries no routing and a rootless member, which drive
    /// with the nil host and no item, refusing the owner and creator grants
    /// those reads would have answered.
    facts: Option<GateFacts>,
    posted: PostedQueue,
    timer: TimerState,
    /// The rest the stop kept for this session's start (Q799): the plain
    /// sleep's deadline and the timer's time left, [`StoppedRest`]. `None`
    /// is no stop with a rest to keep — a session that was never stopped, or
    /// one whose start already read the rest back — and a reset drops it, as
    /// `UnregisterFromNotifications` 3251 and `RuntimeState.Reset`'s
    /// `NextWakeup = 0` (`RuntimeState.cs` 425) do in the pin.
    ///
    /// A row that restores stopped fills it too, from the sleep its payload
    /// carries rebased onto the restoring clock: the pin keeps the rebased
    /// wake in the state for the same start
    /// (`SerializedRuntimeState.cs` 317-320, `PhloxExecutionScheduler.cs`
    /// 440-445 and 2121-2124), and the restore's own `Sleeping` arm tracks it
    /// only for an enabled row (456-462).
    stopped: Option<StoppedRest>,
    /// The reset throttle's per-script state (Q245, P4.11): the pin's
    /// `ThrottleScriptResets` counter on the engine clock's seconds, its
    /// sleep count and its warning's wall-clock gate. A reset never resets
    /// this — it is the pin's `m_resetSecond`/`m_resetCount`/
    /// `m_ResetSleepCount`, which survive the script's own state.
    throttle: ResetThrottle,
    /// The minimum event delay state the session carries (P4.10): the
    /// floor, the armed deadline, the window's held events and the trace
    /// log. The scheduler owns them, as the pin's scheduler owns
    /// `MinEventDelayMs`, `NextEventAllowedOn`, the `EventQueue` and the
    /// `m_MinDelayHandles` wake. A restored session starts with an empty
    /// state: the payload carries no queue, and the next drive's report
    /// mirrors the engine's floor back.
    delay: DelayState,
    /// Whether the next drive delivers a posted head the minimum-delay wake
    /// released (Q844a): [`min_delay_wake`] sets it when it nudges an idle
    /// session's posted queue runnable, and the drive that delivers the head
    /// takes it and exempts that head's handler start from arming the floor,
    /// as the pin's `DeliverNextQueuedEvent` does (`DoEvent`, not
    /// `StartEvent`, `PhloxExecutionScheduler.cs` 2189-2216 at Pin10
    /// `7dbaf74dd6`). The pin's one queue delivers the wake's event inside
    /// [`Host::tick`]'s switch; the posted queue is Ferroan's own split from
    /// it (P4.6) and its head is delivered by the next drive, so the
    /// exemption has to cross that gap as a mark on the session rather than
    /// as an argument. A drive that resumes a handler in flight takes nothing
    /// and leaves the mark for the drive that delivers. A drive that starts no
    /// handler spends nothing either — a head the state has no handler for is
    /// a head the pin's delivery loop skips (2196-2204 at Pin10
    /// `7dbaf74dd6`) — and puts the mark back for the drive that does; with
    /// the queue empty behind it the mark goes with the queues, as
    /// [`clear_session_queues`] retires it, so it never stands over no head.
    wake_delivery: bool,
    /// The session's touch sequence state (Q272): whether a `touch_start`
    /// opened the repeat, the detect variables the repeats carry and whether
    /// the repeat's wake is armed.
    touch: TouchState,
    /// The session's posted-object-event log (Q272): what each touch or
    /// collision event became, for the recording's readback.
    posted_log: PostedLog,
    /// The observation entry of a head event the last drive delivered and
    /// the drive did not run to completion: a sliced handler's entry waits
    /// here until a later drive's ran list carries its event, because the
    /// queue has already moved on and the head payload would be lost.
    pending_post: Option<PostedObjectEvent>,
    /// The damage completion of a head event the last drive delivered and
    /// the drive did not run to completion (Q474): a sliced `on_damage`
    /// handler's completion waits here until a later drive's ran list
    /// carries its event, the way [`Self::pending_post`] waits for the
    /// observation entry. The pin's waiter counts the handler's own
    /// completion (`PhloxEngine.cs` 1884-1888), and a handler the reset
    /// destroys never completes — its pin counterpart nulls `RunningEvent`
    /// without signalling (`RuntimeState.cs` 429) — so the reset branch
    /// drops this slot without signalling and the door's bound takes it.
    pending_damage: Option<(DamageEventKind, Arc<dyn Fn() + Send + Sync>)>,
}

impl RegionHeld {
    /// The four reads the pin's scheduler answers about an item it runs
    /// (Q799): `GetScriptRunning`, `IsTerminated`, `IsParcelPaused` and
    /// `IsLoaded` (`PhloxExecutionScheduler.cs` 924-961). `IsLoaded` is
    /// this session's own presence, so a caller that holds no
    /// [`RegionHeld`] has the four `false`s the pin answers for an item
    /// its scheduler does not run.
    fn lifecycle(&self) -> ScriptLifecycle {
        ScriptLifecycle {
            loaded: true,
            running: self.running(),
            terminated: self.terminated.is_some(),
            parcel_paused: self.paused,
            general_enable: self.general_enable,
        }
    }

    /// `GetScriptRunning` (`PhloxExecutionScheduler.cs` 924-939): a start
    /// or stop asked for and not yet applied answers first, else the
    /// owner's flag, and the answer is that value conjoined with the
    /// parcel-masked hold. The pin's comment at 927-929 gives the order
    /// its reason: this thread applies a request before it drops the
    /// entry, so a read that finds no entry sees the applied flag.
    ///
    /// The conjunction is the pin's
    /// `(LocalDisable & ~LocalDisableFlag.Parcel) == None`
    /// (`RuntimeState.cs` 305-335): a pause by the parcel is not the
    /// owner's and does not untick the box, so the parcel bit is masked
    /// out, while any other hold — the pin's `StateLoadFailed` and
    /// `CrossingWait` — does. The parcel is the only hold bit Ferroan has,
    /// so the masked hold is empty for every session this thread holds and
    /// the answer is the pending request or the flag; a hold bit that
    /// arrives joins this mask rather than the flag, and
    /// [`Self::lifecycle`]'s `parcel_paused` already answers the pin's
    /// `IsParcelPaused` beside it.
    fn running(&self) -> bool {
        self.pending_enable
            .map_or(self.general_enable, |(enable, _)| enable)
    }
}

/// What the pin's scheduler answers about one item it runs (Q799): the
/// four reads of [`ScriptThread::region_lifecycle`], over the session's
/// own state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptLifecycle {
    /// `IsLoaded` (`PhloxExecutionScheduler.cs` 957-960): the scheduler
    /// holds an interpreter for the item.
    pub loaded: bool,
    /// `GetScriptRunning` (924-939): the owner's Running box, a pending
    /// enable answering first. This is what `llGetScriptState` reads and
    /// what the viewer's checkbox reflects.
    pub running: bool,
    /// `IsTerminated` (942-946): the engine ended the script with an
    /// error. A terminated script stays stopped until a reset
    /// (`TerminateWithError` 3452-3478, `ResetNow` 861-867).
    pub terminated: bool,
    /// `IsParcelPaused` (949-954): the parcel rule pauses the script. A
    /// parcel pause does not untick the owner's box.
    pub parcel_paused: bool,
    /// The owner's flag itself, `RuntimeState.GeneralEnable`
    /// (`RuntimeState.cs` 112), with no pending request over it. The
    /// viewer's checkbox and `phlox status` read this; `running` is the
    /// answer the two name-taking calls get. The pin's `GetStatus`
    /// (1045-1080) reports it beside `Enabled`, which is the flag
    /// conjoined with the parcel rule.
    pub general_enable: bool,
}

/// One held session's timer state (P4.6), as the pin carries it: the
/// applied interval in milliseconds (`RuntimeState.TimerInterval`,
/// `RuntimeState.cs`), whether the timer handle is armed
/// (`m_TimerHandles`, `PhloxExecutionScheduler.cs`), and the clock reading
/// the last arm was made at (`RuntimeState.TimerLastScheduledOn`,
/// `PhloxExecutionScheduler.cs` 3448).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct TimerState {
    interval_ms: i64,
    armed: bool,
    armed_at: Option<u64>,
}

/// The rest of a sleep and the time a timer had left when the owner's stop
/// took the session off the lists, kept for that session's start (Q799).
///
/// The pin keeps both halves. `ApplyEnableDisable` 2066-2068 writes the
/// timer's `TimerTimeLeft` (2087-2094) into `m_StoppedTimerLeft` — but only
/// when the script was enabled, which is `GeneralEnable && LocalDisable ==
/// None` (`Source/InWorldz.Phlox/VM/RuntimeState.cs` 347-353) — and then
/// `UnregisterFromNotifications` (3247-3271) takes the standard-sleep handle
/// and the timer handle off the sleep heap. The sleep's own deadline is not
/// in either map: it is the script state's `NextWakeup`, which the stop does
/// not clear and `StartAfterStop` 2121-2124 re-tracks with `TrackSleep`.
/// `ResetNow` runs the same `UnregisterFromNotifications` (849), and
/// `RuntimeState.Reset` zeroes `NextWakeup` (`RuntimeState.cs` 425), so a
/// reset drops both halves and a stopped script's rest goes with it.
///
/// Ferroan's host holds the deadlines and its `TimerState` holds the
/// interval, and neither survives [`Host::forget`], so the stop copies the
/// two figures here and [`start_after_stop`] reads them back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StoppedRest {
    /// The plain sleep's absolute deadline, [`Wake::None`] on the host: the
    /// figure `StartAfterStop` 2121-2124 re-tracks. `None` is no sleep to
    /// wait out, so the start queues the session instead.
    sleep_until: Option<u64>,
    /// The timer's time left in milliseconds, the pin's `TimerTimeLeft`:
    /// `None` when the script had no timer or was not enabled at the stop,
    /// and `Some(0)` when its handle was already spent, as 2090-2092 says.
    timer_left: Option<u64>,
}

/// One held session's touch state (Q272), as the pin carries it: whether a
/// `touch_start` opened the repeat (`RuntimeState.TouchActive`,
/// `PhloxExecutionScheduler.cs` 1641), the detect variables every repeat of
/// the touch carries (`RuntimeState.CurrentTouchDetectVars`, set at 1641 and
/// replaced by a folded grab update at 1691-1699), and whether the repeat's
/// wake is armed (`m_TouchHandles`: the handle `ResetTouchInterval` adds at
/// 1671-1684, `CheckSleepingScripts` consumes when the wake falls due at
/// 1577, and `touch_end` removes at 1653).
#[derive(Debug, Clone, Default)]
struct TouchState {
    /// A `touch_start` was posted for a script whose state handles `touch`
    /// (`HandlesTouch`, 1630-1631), and no `touch_end` has closed the
    /// sequence.
    active: bool,
    /// The detect variables the repeats carry, while the sequence is open.
    detect: Option<DetectVars>,
    /// The repeat's wake is on the sleep heap.
    armed: bool,
}

/// The touch repeat's interval in milliseconds: Phlox `TOUCH_INTERVAL`
/// (`PhloxExecutionScheduler.cs` 73), the period `ResetTouchInterval` re-arms
/// the repeat's wake at — `Clock.Now + TOUCH_INTERVAL`, 1671-1684 (Q272).
pub const TOUCH_INTERVAL_MS: u64 = 100;

/// The entries one held session's posted-object-event log keeps (Q272):
/// the number the crate's per-event bounds ride, and above every count the
/// P4.19m recording and one prim's posts produce. A completion past the cap
/// still completes; the log cuts the entry and the readout reports the count
/// since the last readout (`script.posted-events`).
pub const POSTED_EVENTS: usize = 64;

/// What became of one posted object event (Q272), as the recording's tap
/// reads it: the handler ran, the event was dropped, or a grab update was
/// folded onto the touch repeat already waiting
/// (`FoldGrabUpdate`, `PhloxExecutionScheduler.cs` 1691-1699) and completed
/// without becoming an event of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostedOutcome {
    /// The handler ran to completion.
    Ran,
    /// The event was dropped: the current state has no handler for it (the
    /// delivery's `FindEventHandler` null,
    /// `PhloxExecutionScheduler.cs` 1811), or the queue's bound refused it.
    Dropped,
    /// A grab update was folded onto the repeat already waiting: its detect
    /// data is the next repeat's, and it completed without an event of its
    /// own.
    Folded,
}

/// One object event a session completed (Q272): the event, what became of
/// it, the detect records it carried when it completed — a `touch` delivered
/// while its sequence is open carries the sequence's records
/// (`CheckAndResetTouchWait`, 1656-1667) — and the arguments the post
/// carried: the record count for the six kinds that post one
/// (`PhloxEngine.cs` 1189-1196, 1233-1247) and the ground position for the
/// three land kinds (1295-1310).
#[derive(Debug, Clone, PartialEq)]
pub struct PostedObjectEvent {
    /// The event the post carried.
    pub event: ObjectEvent,
    /// What became of it.
    pub outcome: PostedOutcome,
    /// The detect records at completion.
    pub detect: DetectVars,
    /// The integer argument the engine posted with the event: the detect
    /// record count, zero for the three land kinds, which post the position.
    pub count: i32,
    /// The ground position the three land kinds posted; zero for the other
    /// six.
    pub pos: [f32; 3],
}

/// One held session's posted-object-event log at a readout (Q272): the
/// entries since the last readout, in completion order, and the entries the
/// bound cut since then.
#[derive(Debug, Clone, PartialEq)]
pub struct PostedEvents {
    /// The logged entries, oldest first.
    pub events: Vec<PostedObjectEvent>,
    /// The entries the bound cut since the last readout.
    pub dropped: u64,
    /// The bound the log keeps (`POSTED_EVENTS`).
    pub bound: u64,
}

/// One session's posted-object-event log (Q272): the bounded entries and the
/// cut count, in the shape the permission sessions' observation log takes
/// (`PERMS_EVENTS`): the bound cuts new entries and counts them, and the
/// readout drains both.
#[derive(Debug, Default)]
struct PostedLog {
    entries: VecDeque<PostedObjectEvent>,
    dropped: u64,
}

impl PostedLog {
    /// Log one completion. The `script.posted-events` readout reports a cut.
    fn push(&mut self, entry: PostedObjectEvent) {
        if self.entries.len() >= POSTED_EVENTS {
            self.dropped = self.dropped.saturating_add(1);
            drop_bound(
                SCRIPT_POSTED_EVENTS,
                Kind::Hard,
                count(POSTED_EVENTS),
                count(POSTED_EVENTS).saturating_add(1),
                "posted object event",
            );
            return;
        }
        self.entries.push_back(entry);
    }

    /// Take the log for a readout: the entries and the cut count, both reset.
    fn take(&mut self) -> PostedEvents {
        PostedEvents {
            events: self.entries.drain(..).collect(),
            dropped: core::mem::take(&mut self.dropped),
            bound: count(POSTED_EVENTS),
        }
    }
}

/// The resets the pin tolerates per script per engine-clock second before
/// the throttle's sleep: `LSLSystemAPI.ThrottleScriptResets`'s
/// `MAX_RESETS_PER_SECOND` (`LSLSystemAPI.cs` 856), more than five in one
/// second — the sixth sleeps (873).
const RESETS_PER_SECOND: u64 = 5;

/// The throttle's sleep in milliseconds: `ScriptSleep(5000)`
/// (`LSLSystemAPI.cs` 885), on the engine clock.
const RESET_THROTTLE_SLEEP_MS: u64 = 5000;

/// The throttle warning's wall-clock gate: the pin warns once per hour
/// (`m_resetWarned`, `DateTime.UtcNow > m_resetWarned.AddMinutes(60)`,
/// `LSLSystemAPI.cs` 875-882).
const RESET_WARN_EVERY: Duration = Duration::from_secs(3600);

/// The per-script reset throttle's state (Q245, P4.11), as the pin's
/// `ThrottleScriptResets` carries it: the engine-clock second its count is
/// for (`m_resetSecond`), the count in that second (`m_resetCount`), the
/// number of sleeps the throttle has put the script to (`ResetSleepCount`,
/// which the storm recording reads), and the wall-clock instant of the
/// warning's last shout (`m_resetWarned`). A fresh session starts at second
/// 0 with no count, as the pin's fields do; a reset that runs in second 0
/// counts against that second.
#[derive(Debug, Clone, Default)]
struct ResetThrottle {
    second: u64,
    count: u64,
    sleeps: u64,
    last_warned: Option<Instant>,
}

/// The engine's timer floor in seconds: Phlox `DefaultMinTimerInterval`
/// (`PhloxEngine.cs` 147), the code default the shipped region runs — the
/// `[InWorldz.Phlox] MinTimerInterval` key is commented in
/// `RegionServerDefaults.ini` 2535, so the property reads the default
/// (`PhloxEngine.cs` 162, 276). The clamp is the API entry's
/// (`LSLSystemAPI.cs` 2802-2812): a positive request below the floor
/// becomes the floor; zero and negative are left exactly as they are and
/// stop the timer.
pub const MIN_TIMER_INTERVAL_SECONDS: f32 = 0.1;

/// The applied interval in milliseconds: the API entry's floor clamp first
/// (`LSLSystemAPI.cs` 2802-2812, the comparison in the pin's own f32),
/// then `SetTimer`'s `(int)(sec * 1000)` store
/// (`PhloxExecutionScheduler.cs` 1236), the multiply in f32 as the pin
/// multiplies. The pin stores int32 milliseconds and its unchecked cast
/// takes .NET's indefinite value past that range; Ferroan stores i64 and
/// the f32-to-i64 cast saturates instead (docs/found/Q240.md).
fn timer_interval_ms(raw_seconds: f64) -> i64 {
    let mut sec = raw_seconds as f32;
    if sec > 0.0 && MIN_TIMER_INTERVAL_SECONDS > 0.0 && sec < MIN_TIMER_INTERVAL_SECONDS {
        sec = MIN_TIMER_INTERVAL_SECONDS;
    }
    (sec * 1000.0f32) as i64
}

/// The passes one frozen-clock drain runs before it stops and reports
/// (`script.region-pump-passes`). The pin's master loop has no cap; the
/// drain stops so a session that never finishes cannot spin the script
/// thread inside one command, and the readout says so.
///
/// A pass is not a unit of work: it drives every runnable session once, so
/// this bound alone leaves the drain's wall time at passes × the sessions
/// it faces. [`REGION_PUMP_DRIVES`] is the work half of the bound.
pub const REGION_PUMP_PASSES: u64 = 256;

/// The drives one frozen-clock drain runs before it stops and reports
/// (`script.region-pump-drives`). One drive is one scheduler pass's work for
/// one session, worth up to [`REGION_START_SLICES`] slices of interpreter
/// work (`script.region-start-slices`, work-bounded since Q630a), so this
/// is the drain's work bound — its wall time is the host's: the pass count
/// alone scales with the runnable sessions, and at [`REGION_HELD`] busy ones
/// 256 passes are 16,384 drives, each able to spend its slice budget inside
/// a single `set_region_clock` command, with `region_start`, `post_listen`,
/// `derez` and `stop` queued behind it.
///
/// The value keeps the pass bound reachable for the drain the boundary test
/// builds: one session runs one drive per pass, so the 256-pass stop spends
/// 256 drives, and twice that leaves the pass cap firing first there while
/// capping a many-session drain at 4,096 slice-windows of interpreter work. The
/// pin has no counterpart to either bound — its master loop goes round again
/// at once (`PhloxMasterScheduler.cs` `WorkLoop`) — and its own harness
/// pumps one `DoWork` per iteration from outside, under a wall-time cap
/// (`SchedulerHarness.PumpUntilIdle`); the drain runs inside one command, so
/// it needs the bound the loop does not.
pub const REGION_PUMP_DRIVES: u64 = 512;

/// The `script.region-pump-passes` readout: a frozen drain used every pass
/// it had and sessions are still runnable. The observed value is the pass
/// the drain would have needed next.
fn report_pump_cap(passes: u64) {
    hit(&Hit {
        id: SCRIPT_REGION_PUMP_PASSES,
        kind: Kind::Hard,
        configured: REGION_PUMP_PASSES,
        observed: passes.saturating_add(1),
        action: Action::Delay,
        route: "script region pump",
        agent_id: None,
    });
}

/// The `script.region-pump-drives` readout: a frozen drain used every drive
/// it had and sessions are still runnable. The observed value is the drive
/// the drain would have run next.
fn report_pump_drives(drives: u64) {
    hit(&Hit {
        id: SCRIPT_REGION_PUMP_DRIVES,
        kind: Kind::Hard,
        configured: REGION_PUMP_DRIVES,
        observed: drives.saturating_add(1),
        action: Action::Delay,
        route: "script region pump",
        agent_id: None,
    });
}

/// Hand a drive's event completions to the session's sink, once. A drive
/// with no completion hands nothing.
fn hand_ran(sink: &mut RegionSink, state: &RegionStart) {
    if !state.ran.is_empty() {
        sink(RegionNote::Ran(state.ran.clone()));
    }
}

/// Arm the session's timer wake at `now`, as `TrackTimer` does
/// (`PhloxExecutionScheduler.cs` 3437-3450): the sleep-heap entry, the
/// handle, the armed-at reading, and the removal of any queued timer
/// event. An interval at or below zero does not arm, as `TrackTimer` is
/// only reached with one. A refused arm leaves the timer unarmed and is
/// reported by the heap's own bound.
fn arm_timer(
    timer: &mut TimerState,
    host: &mut Host,
    held_id: u64,
    posted: &mut PostedQueue,
    now: u64,
) {
    if timer.interval_ms <= 0 {
        return;
    }
    let interval = u64::try_from(timer.interval_ms).unwrap_or(u64::MAX);
    let ready_on = now.saturating_add(interval);
    if host.sleep(held_id, ready_on, Wake::Timer).is_err() {
        return;
    }
    timer.armed = true;
    timer.armed_at = Some(now);
    posted.remove_timer();
}

/// Apply what a drive left for the timer (P4.6), in the pin's order.
///
/// `head_timer_delivered` says the drive delivered the session's queued
/// timer event: `CheckAndResetTimer` runs at that delivery and re-arms at
/// the delivery's clock reading
/// (`PhloxExecutionScheduler.cs` 3188-3198) — `DoEvent` only sets up the
/// stack frame (`RuntimeState.cs` 454-470), so the arm happens when the
/// handler starts, not when it finishes. The `llSetTimerEvent` request the
/// drive recorded applies after, as `SetTimer` runs inside the script's
/// call (`PhloxExecutionScheduler.cs` 1231-1256): the interval is stored
/// as the applied clamp, the handle and any queued timer event are removed,
/// and only an interval above zero arms. The last request of a drive is
/// the one that applies, as each `SetTimer` is a full reset of the timer
/// state.
fn apply_timer_request(
    timer: &mut TimerState,
    host: &mut Host,
    held_id: u64,
    posted: &mut PostedQueue,
    request: Option<f64>,
    head_timer_delivered: bool,
    now: u64,
) {
    // CheckAndResetTimer at the delivery: a timer handler that started
    // re-arms when the interval is above zero and no handle is armed.
    if head_timer_delivered && timer.interval_ms > 0 && !timer.armed {
        arm_timer(timer, host, held_id, posted, now);
    }
    if let Some(raw) = request {
        timer.interval_ms = timer_interval_ms(raw);
        host.remove_timer(held_id);
        posted.remove_timer();
        timer.armed = false;
        if timer.interval_ms > 0 {
            arm_timer(timer, host, held_id, posted, now);
        }
    }
}

/// Arm the session's touch-repeat wake at `now`, as `ResetTouchInterval`
/// does (`PhloxExecutionScheduler.cs` 1671-1684): one wake per script, and
/// none while a handle is armed or a `touch` already waits in the script's
/// queue — a busy script gets its next repeat when it takes the waiting one,
/// not a backlog. The taking is the delivery: [`drive_held`] runs this arm
/// after a delivered `Touch` head, when the event is out of the queue and
/// the guard reads the rest of it, as the pin's dequeue hook does
/// (`TransitionToWait`, 1526-1530). A refused arm leaves the repeat unarmed
/// and is reported by the heap's own bound (Q272).
fn reset_touch_interval(
    host: &mut Host,
    held_id: u64,
    touch: &mut TouchState,
    posted: &mut PostedQueue,
    now: u64,
) {
    if touch.armed || posted.queued_touch() {
        return;
    }
    let ready_on = now.saturating_add(TOUCH_INTERVAL_MS);
    if host.sleep(held_id, ready_on, Wake::Touch).is_err() {
        return;
    }
    touch.armed = true;
}

/// Close the touch sequence's wake, as `touch_end` does
/// (`CheckAndResetTouchWait`, `PhloxExecutionScheduler.cs` 1646-1650): the
/// handle comes off the heap, so nothing repeats. The flag always clears —
/// it mirrors the handle map, and `RemoveWake` is the operation (Q272).
fn clear_touch_wake(host: &mut Host, held_id: u64, touch: &mut TouchState) {
    host.remove_touch(held_id);
    touch.armed = false;
}

/// One posted object event through the pin's `ProcessEventQueue` rules
/// (Q272). A grab update for a script whose touch is active folds onto the
/// repeat already waiting (`FoldGrabUpdate`,
/// `PhloxExecutionScheduler.cs` 1691-1699, reached from 1809): its detect
/// data is the next repeat's, its wake stays as the armed handle keeps it,
/// and the event completes without becoming one of its own — the log entry
/// is the drop the recording reads. Every other post runs
/// `CheckAndResetTouchWait`'s touch hook (1634-1664) before the queue, as
/// the pin runs it at 1811-1813: `touch_start` opens the sequence for a
/// script whose state handles `touch` and arms the repeat, `touch_end`
/// closes the sequence and takes the wake off the heap, and a `touch` rides
/// the sequence's records and re-arms. The event then joins the queue under
/// its own depth rules and makes the session runnable, unless the lane
/// holds it (the timer fire's admission makes the same check,
/// `region_work`). A queue refusal leaves the log's dropped entry, as the
/// pin's depth drop completes the event with its own readout (1828-1833).
fn object_post(
    held: &mut RegionHeld,
    host: &mut Host,
    now: u64,
    mut post: ObjectPost,
) -> Result<(), ScheduleError> {
    if post.grab_update
        && post.event == ObjectEvent::Touch
        && held.touch.active
        && session_handles_touch(&held.session)
    {
        held.touch.detect = Some(post.detect.clone());
        reset_touch_interval(host, held.held_id, &mut held.touch, &mut held.posted, now);
        let count = post.count();
        let pos = post.pos;
        held.posted_log.push(PostedObjectEvent {
            event: post.event,
            outcome: PostedOutcome::Folded,
            detect: post.detect,
            count,
            pos,
        });
        return Ok(());
    }
    match post.event {
        ObjectEvent::TouchStart => {
            // The pin's activation gate is the `touch` handler, not this
            // event's: a state that advertises `touch()` and not
            // `touch_start()` still opens the sequence (the region asks for
            // both flags — `PhloxEngine.cs` 1132-1133's comment), and the
            // handler-less `touch_start` post drops at its delivery.
            if session_handles_touch(&held.session) {
                held.touch.active = true;
                held.touch.detect = Some(post.detect.clone());
                reset_touch_interval(host, held.held_id, &mut held.touch, &mut held.posted, now);
            }
        }
        ObjectEvent::TouchEnd => {
            if held.touch.active {
                held.touch.active = false;
                held.touch.detect = None;
                clear_touch_wake(host, held.held_id, &mut held.touch);
            }
        }
        ObjectEvent::Touch => {
            if held.touch.active {
                if session_handles_touch(&held.session) {
                    // The posted repeat rides the sequence's records and
                    // re-arms the next one (1651-1662).
                    post.detect = held.touch.detect.clone().unwrap_or_default();
                    reset_touch_interval(
                        host,
                        held.held_id,
                        &mut held.touch,
                        &mut held.posted,
                        now,
                    );
                } else {
                    // A state change took the handler away: nothing is
                    // left to repeat (1653-1658).
                    held.touch.active = false;
                    held.touch.detect = None;
                }
            }
            // An inactive sequence's `touch` keeps its own records: the
            // hook does nothing (1652), and a grab update lands as the
            // event it is.
        }
        ObjectEvent::CollisionStart
        | ObjectEvent::Collision
        | ObjectEvent::CollisionEnd
        | ObjectEvent::LandCollisionStart
        | ObjectEvent::LandCollision
        | ObjectEvent::LandCollisionEnd => {}
    }
    let drop = PostedObjectEvent {
        event: post.event,
        outcome: PostedOutcome::Dropped,
        detect: post.detect.clone(),
        count: post.count(),
        pos: post.pos,
    };
    if !held.posted.push(SessionPost::Object(post)) {
        held.posted_log.push(drop);
        return Ok(());
    }
    if !held.state.lane_parked {
        let _ = host.enqueue(held.held_id);
    }
    Ok(())
}

/// Walk one post's detect records against the caps Q272 set for an object
/// post and the sensor post rides (Q845): the record count at most
/// [`POST_DETECT_RECORDS`] and each record's key, owner and group at
/// [`POST_DETECT_KEY_BYTES`] and its name at [`POST_DETECT_NAME_BYTES`],
/// refused before the command queues and reported under `limit`, whose
/// readout names the post through `route`. The first refusal carries a
/// readout of the quantity that tripped the bound — the record count, or the
/// length of the first field past its cap, walked in key, owner, group and
/// name order.
fn detect_records_within_caps(
    records: &DetectVars,
    limit: &'static str,
    route: &str,
) -> Result<(), ScheduleError> {
    let total = records.len();
    if total > POST_DETECT_RECORDS {
        refuse(
            limit,
            Kind::Hard,
            count(POST_DETECT_RECORDS),
            count(total),
            route,
        );
        return Err(ScheduleError::Engine(
            "the post's detect records exceed the cap".to_owned(),
        ));
    }
    // The count check above bounded the array; the walk visits exactly
    // the records it carries, with no index to bound and nothing to
    // unwrap — the workspace's clippy refuses `expect` on an outside
    // input whatever the proof beside it.
    for record in records.records() {
        for (text, cap) in [
            (record.key.as_str(), POST_DETECT_KEY_BYTES),
            (record.owner.as_str(), POST_DETECT_KEY_BYTES),
            (record.group.as_str(), POST_DETECT_KEY_BYTES),
            (record.name.as_str(), POST_DETECT_NAME_BYTES),
        ] {
            let len = u64::try_from(text.len()).unwrap_or(u64::MAX);
            if len > count(cap) {
                refuse(limit, Kind::Hard, count(cap), len, route);
                return Err(ScheduleError::Engine(
                    "a detect record's text exceeds the cap".to_owned(),
                ));
            }
        }
    }
    Ok(())
}

/// Validate one object post before it crosses to the script thread (Q272's
/// caps, shared by [`ScriptThread::post_object`] and
/// [`ScriptThread::post_object_touch`]): the detect record count at most
/// [`POST_DETECT_RECORDS`], each record's key, owner and group at
/// [`POST_DETECT_KEY_BYTES`] and its name at [`POST_DETECT_NAME_BYTES`],
/// refused before the command queues and reported under
/// `script.object-post-detect` by [`detect_records_within_caps`], which Q845
/// lifted out of this function unchanged so the sensor post's records ride the
/// same caps under their own limit id; every post's ground position finite;
/// and a `grab_update` flag on any event but `touch` a caller fault. The first
/// refusal carries a readout of the quantity that tripped the bound — the
/// record count, or the length of the first field past its cap, walked in
/// key, owner, group and name order; the last two carry none, the shape the
/// `remote_data` kind check takes.
fn validate_object_post(post: &ObjectPost) -> Result<(), ScheduleError> {
    detect_records_within_caps(&post.detect, SCRIPT_OBJECT_POST_DETECT, "object-post")?;
    if !post.pos.iter().all(|component| component.is_finite()) {
        return Err(ScheduleError::Engine(
            "the post's ground position is not finite".to_owned(),
        ));
    }
    if post.grab_update && post.event != ObjectEvent::Touch {
        return Err(ScheduleError::Engine(
            "a grab update is a touch event".to_owned(),
        ));
    }
    Ok(())
}

/// Validate one sensor sweep's post before it crosses to the script thread
/// (Q845): the detect records the sweep built at most [`POST_DETECT_RECORDS`]
/// and each record's key, owner and group at [`POST_DETECT_KEY_BYTES`] and its
/// name at [`POST_DETECT_NAME_BYTES`], refused before the command queues and
/// reported under `script.sensor-post-detect` by
/// [`detect_records_within_caps`], the walk an object post's records ride under
/// its own id.
///
/// Nothing else is checked here, and that is the pin's shape and not an
/// omission: a sweep's post carries no position, no count of its own and no
/// completion, so there is no finite word to test and no flag to be wrong
/// about. The count the handler reads is [`SensorPost::count`]'s, read out of
/// the array's own length where the event is `sensor` and zero where it is not,
/// so it needs no bound of its own either — it is the array's length and the
/// array is bounded above.
fn validate_sensor_post(post: &SensorPost) -> Result<(), ScheduleError> {
    detect_records_within_caps(&post.detect, SCRIPT_SENSOR_POST_DETECT, "sensor-post")
}

/// Empty the session's two queues the way the pin's `DropPendingEventsLocked`
/// and `StateChangePrep` do (Q245, P4.11): the window's held touch/changed
/// events and the posted queue's timer/listen/remote-data events all leave
/// with the clear, each one a dropped completion the trace carries. The pin
/// holds one `EventQueue` and drops it in post order; Ferroan splits the
/// queues, so the window drains first, then the posted queue. The recording's
/// traces never interleave the two kinds, so the split's order is the pin's
/// for what each holds.
fn clear_session_queues(held: &mut RegionHeld) -> Vec<(RanEvent, bool)> {
    let mut dropped = Vec::new();
    // The minimum-delay wake's release mark leaves with the head it was set
    // for (Q844a). The mark says the next drive's first handler start arms no
    // floor, because the pin's `DeliverNextQueuedEvent` runs that event
    // through `DoEvent` and not `StartEvent` (2189-2216 at Pin10
    // `7dbaf74dd6`); a head that never reaches that drive has no release to
    // honour, and a mark left standing would exempt the first start of a
    // later, unrelated event instead. The pin holds no mark and cannot orphan
    // one, its one queue delivering the wake's event inside the sleep-heap
    // switch, so this is Ferroan's own carry of the rule across the posted
    // queue's split from it (P4.6). Nothing reaches the orphan today: the
    // mark's life ends with the head it was set for — the drive that delivers
    // takes it, and the drive that skips a handlerless head puts it back only
    // while the queue still holds a head, an empty queue retiring it
    // (`drive_held`'s skip branch) — so a reset's clear finds it standing only
    // over a queue this clear empties, and runs either before the mark is set,
    // the queue then empty and the nudge finding nothing to mark, or after the
    // delivery has taken it. The clear keeps the mark's life inside the
    // session's queues rather than an invariant of the pass order.
    held.wake_delivery = false;
    while let Some((kind, _)) = held.delay.held.pop() {
        // The window carries the two posted stimulus codes, `RAN_TOUCH_START`
        // (7) and `RAN_CHANGED` (3); a code outside them never waits there,
        // and `HeldQueue::events` reads any other as a touch start, so this
        // does the same. Q272 gave the posted TOUCH object event a ran event
        // of its own, so the held stimulus is `TouchStart` — the variant the
        // minimum event delay's post entry delivers the window's head as —
        // and not `Touch`, which is code 8 and never waits in this window.
        let event = if kind == RAN_CHANGED {
            RanEvent::Changed
        } else {
            RanEvent::TouchStart
        };
        dropped.push((event, false));
    }
    while let Some(post) = held.posted.pop() {
        let event = match post {
            SessionPost::Timer => RanEvent::Timer,
            SessionPost::Listen(_) => RanEvent::Listen,
            SessionPost::RemoteData(_) => RanEvent::RemoteData,
            // A reset or a state change drops the object posts the same way
            // the pin's `Reset` signals every queued `PostedEvent` and
            // clears the queue (RuntimeState.cs), so each one is a dropped
            // completion the trace carries under its own ran code (Q272's
            // nine object events).
            SessionPost::Object(object) => match object.event {
                ObjectEvent::TouchStart => RanEvent::TouchStart,
                ObjectEvent::Touch => RanEvent::Touch,
                ObjectEvent::TouchEnd => RanEvent::TouchEnd,
                ObjectEvent::CollisionStart => RanEvent::CollisionStart,
                ObjectEvent::Collision => RanEvent::Collision,
                ObjectEvent::CollisionEnd => RanEvent::CollisionEnd,
                ObjectEvent::LandCollisionStart => RanEvent::LandCollisionStart,
                ObjectEvent::LandCollision => RanEvent::LandCollision,
                ObjectEvent::LandCollisionEnd => RanEvent::LandCollisionEnd,
            },
            // The dataserver kind is Q375's and arrived after this match was
            // written. The pin posts a dataserver answer through the same
            // `PostObjectEvent` path as every other kind (Dataserver.cs 255),
            // into the one `EventQueue` `RuntimeState.QueueEvent` keeps, whose
            // own queue-full log counts DATASERVER and TOUCH_START together
            // (PhloxExecutionScheduler.cs 1981). `Reset` signals each queued
            // `PostedEvent` and clears it whatever its kind (RuntimeState.cs
            // 410-423), so an answer still queued at a reset leaves with the
            // clear and reports `FERROAN_RAN_DATASERVER` (16).
            SessionPost::Dataserver(_) => RanEvent::Dataserver,
            // The changed kind is Q432d's, for Q507's channel, and arrived
            // after this match was written. The frame posts a part's changed
            // mask to every LSL script of the part through the same
            // posted-event path as every other kind, as the pin's
            // `DrainPrimLane` posts to every `LSLText` item, and `Reset`
            // signals each queued `PostedEvent` and clears it whatever its
            // kind (RuntimeState.cs 410-423), so a mask still queued at a
            // reset leaves with the clear and reports `FERROAN_RAN_CHANGED`
            // (3).
            SessionPost::Changed(_) => RanEvent::Changed,
            // The control kind is Q432d's, for Q475's channel, and arrived
            // after this match was written. The pin posts the viewer's control
            // input to the scripts holding the controls permission
            // (`SendControlsToScripts`, `ScenePresence.cs` 6679-6740) through
            // the same posted-event path, and `Reset` signals each queued
            // `PostedEvent` and clears it whatever its kind (RuntimeState.cs
            // 410-423), so an input still queued at a reset leaves with the
            // clear and reports `FERROAN_RAN_CONTROL` (20).
            SessionPost::Control(_) => RanEvent::Control,
            // The email kind is Q273a's and arrived after this match was
            // written. The pin posts the mail one `llGetNextEmail` took off
            // the prim's queue to every script of that prim through the same
            // posted-event path as every other kind: `DrainPrimLane` hands it
            // to `PostScriptEvent`, which builds the `PostedEvent` and gives
            // it to the scheduler's `PostEvent` (PhloxEngine.cs 2022-2058,
            // 1773-1797). `Reset` signals each queued `PostedEvent` and clears
            // it whatever its kind (RuntimeState.cs 410-423), so a mail still
            // queued at a reset leaves with the clear and reports
            // `FERROAN_RAN_EMAIL` (17).
            SessionPost::Email(_) => RanEvent::Email,
            // The link-message kind is Q243's and arrived after this match was
            // written: main's `clear_session_queues` enumerates the kinds the
            // queue held when it was written, and this row added the seventh
            // to the enum without touching the match, so git merged the two
            // cleanly and the combination was the one non-exhaustive pattern
            // the compile gate caught. The pin posts a message to every script
            // of the targeted prim through the same posted-event path as every
            // other kind: `llMessageLinked` builds one `EventParams` carrying
            // the empty detect array its call passes (`LSLSystemAPI.cs`
            // 3076-3089 at Pin10) and `PostObjectEvent` defers it to
            // `DrainPrimLane`, which walks the prim's stored inventory and
            // hands every LSL item the same params (`PhloxEngine.cs`
            // 2022-2058, the walk at 2036-2044). `Reset` signals each queued
            // `PostedEvent` and clears it whatever its kind (RuntimeState.cs
            // 410-423), so a message still queued at a reset leaves with the
            // clear and reports `FERROAN_RAN_LINK_MESSAGE` (19).
            SessionPost::LinkMessage(_) => RanEvent::LinkMessage,
            // The response kind is Q372's and arrived after this match was
            // written. The pin's pump posts each completed request to every
            // script of the prim through `PostObjectEvent`, the same
            // posted-event path as every other kind (`HttpRequest.cs` 57-103,
            // `PhloxEngine.cs` 1968-1971). `Reset` signals each queued
            // `PostedEvent` and clears it whatever its kind (RuntimeState.cs
            // 410-423), so a completion still queued at a reset leaves with
            // the clear and reports `FERROAN_RAN_HTTP_RESPONSE` (21).
            SessionPost::HttpResponse(_) => RanEvent::HttpResponse,
            // The damage kind is Q474's and arrived after this match was
            // written. The pin's `Reset` and `StateChangePrep` signal every
            // queued `PostedEvent` and clear the queue whatever its kind
            // (`RuntimeState.cs` 410-423 and 520-537, "no waiter waits for a
            // cleared event"), so a damage post still queued at a state change
            // or a reset signals the door's completion here — the pin's
            // `Completed` firing for the cleared event — and reports its own
            // ran code.
            SessionPost::Damage(damage) => {
                if let Some(done) = damage.done {
                    done();
                }
                match damage.kind {
                    DamageEventKind::OnDamage => RanEvent::OnDamage,
                    DamageEventKind::FinalDamage => RanEvent::FinalDamage,
                }
            }
            // The object_rez kind is Q450c's and arrived after this match was
            // written: the pin posts the rezzed root's key to the calling prim
            // through the same `PostObjectEvent` lane as every other kind
            // (`LSLSystemAPI.cs` 6418-6423 into `PhloxEngine.cs` 1968-2059),
            // and `Reset` signals each queued `PostedEvent` and clears it
            // whatever its kind (RuntimeState.cs 410-423), so a post still
            // queued at a reset leaves with the clear and reports
            // `FERROAN_RAN_OBJECT_REZ` (22).
            SessionPost::ObjectRez(_) => RanEvent::ObjectRez,
            // The linkset-data kind is Q440's: the frame posts the store's
            // action, name and value to every script of the linkset through
            // the same `PostObjectEvent` path a link message rides
            // (`PhloxEngine.cs` 2070-2088 at Pin10), and `Reset` signals each
            // queued `PostedEvent` and clears it whatever its kind
            // (RuntimeState.cs 410-423), so an event still queued at a reset
            // leaves with the clear and reports `FERROAN_RAN_LINKSET_DATA`
            // (23).
            SessionPost::LinksetData(_) => RanEvent::LinksetData,
            // The run-time-permissions kind is Q809's: the pin posts the
            // granted mask to the one script that asked, through
            // `PostObjectEvent` and `DrainPrimLane` exactly as a link
            // message's does (`LSLSystemAPI.cs` 3281-3283 and 3318-3320 into
            // `PhloxEngine.cs` 1968-2059 at Pin10), and `Reset` signals each
            // queued `PostedEvent` and clears it whatever its kind
            // (RuntimeState.cs 410-423), so an event still queued at a reset
            // leaves with the clear and reports
            // `FERROAN_RAN_RUN_TIME_PERMISSIONS` (26).
            SessionPost::RunTimePermissions(_) => RanEvent::RunTimePermissions,
            // The attach kind is Q478's and arrived after this match was
            // written: the pin posts the wearer's key to the prim's scripts
            // through `EventManager.TriggerOnAttach` and
            // `PhloxEngine.OnAttach` (`AttachmentsModule.cs` 743 into
            // `PhloxEngine.cs` 1315-1323 at Pin10), and `Reset` signals each
            // queued `PostedEvent` and clears it whatever its kind
            // (RuntimeState.cs 410-423), so a post still queued at a reset
            // leaves with the clear and reports `FERROAN_RAN_ATTACH` (31).
            SessionPost::Attach(_) => RanEvent::Attach,
            // The target kind is Q466's and arrived after this match was
            // written. The pin's frame check posts each of the four through
            // the same `PostScriptEvent` path every other kind rides
            // (`SceneObjectGroup.cs` 6415-6430 and 6462-6477 into
            // `EventManager.cs` 2360-2440 into `PhloxEngine.cs` 1560-1586),
            // and `Reset` signals each queued `PostedEvent` and clears it
            // whatever its kind (RuntimeState.cs 410-423), so a post still
            // queued at a reset leaves with the clear. Unlike the damage kind
            // above the ran code is not one of two: the four kinds carry four
            // codes, so the arm reads the post's own event and reports the
            // code that names it — `FERROAN_RAN_AT_TARGET` (27),
            // `FERROAN_RAN_NOT_AT_TARGET` (28), `FERROAN_RAN_AT_ROT_TARGET`
            // (29) and `FERROAN_RAN_NOT_AT_ROT_TARGET` (30).
            SessionPost::Target(target) => match target.event {
                TargetEvent::AtTarget => RanEvent::AtTarget,
                TargetEvent::NotAtTarget => RanEvent::NotAtTarget,
                TargetEvent::AtRotTarget => RanEvent::AtRotTarget,
                TargetEvent::NotAtRotTarget => RanEvent::NotAtRotTarget,
            },
            // The inbound-request kind is Q844a's, and arrived after this
            // match was written. The pin's URL module appends an inbound
            // `http_request` to the one `EventQueue` the script's events
            // share (`UrlModule.cs` 807 into `RuntimeState.cs` 482 at Pin10
            // `7dbaf74dd6`), and `Reset` signals each queued `PostedEvent`
            // and clears it whatever its kind (`RuntimeState.cs` 410-423),
            // so a request still queued at a reset or a state change leaves
            // with the clear and reports `FERROAN_RAN_HTTP_REQUEST` (32) —
            // the code the delivered request reports, which the same item
            // gave this event for the first time.
            SessionPost::HttpRequest(_) => RanEvent::HttpRequest,
            // The sensor kind is Q845's and arrived after this match was
            // written. The pin's sweep posts each of the two through
            // `PostScriptEvent(ts.itemID, ...)` — `SensorSweep` at
            // `SensorRepeat.cs` 208, 239 and 243-246 at Pin10, into
            // `PhloxEngine.PostScriptEvent` and the scheduler's `PostEvent`
            // (`PhloxEngine.cs` 1773-1797) — and `Reset` signals each queued
            // `PostedEvent` and clears it whatever its kind
            // (`RuntimeState.cs` 410-423), so a sweep still queued at a reset
            // leaves with the clear. Like the target kind above and unlike the
            // damage kind, the ran code is not one of two fixed: the post
            // carries the event it raises, so the arm reads it and reports the
            // code that names it — `FERROAN_RAN_SENSOR` (33) and
            // `FERROAN_RAN_NO_SENSOR` (34).
            SessionPost::Sensor(sensor) => match sensor.event {
                SensorEvent::Sensor => RanEvent::Sensor,
                SensorEvent::NoSensor => RanEvent::NoSensor,
            },
        };
        dropped.push((event, false));
    }
    dropped
}

/// Releases every completion a damage post of the session still holds
/// (Q474): the queued posts' and the pending sliced handler's. The pin
/// signals both when the script goes away — the delivery sweep signals every
/// event of a script that is not here (`PhloxExecutionScheduler.cs`
/// 1751-1752, "A waiter must not wait for a script that is not here"), and a
/// terminated script's running event with the rest (`TerminateWithError`,
/// 3454) — so the door's waiter is never left counting a handler that cannot
/// finish, however the session ended. A post whose handler already ran or
/// dropped is no longer queued or pending, so each completion signals once.
fn signal_damage_waiters(held: &mut RegionHeld) {
    held.posted.take_damage_dones();
    if let Some((_, done)) = held.pending_damage.take() {
        done();
    }
}

/// The throttle's warning, as the pin's `ThrottleScriptResets` speaks it:
/// `ScriptShoutError`'s "Script error: " prefix on [`DEBUG_CHANNEL`]
/// (`LSLSystemAPI.cs` 269-272, 658-662, 875-882), the script named and the
/// context carried. The pin names the script (`llGetScriptName`) and its part
/// (`m_host.ParentGroup.Name`, the link number and the position); the session
/// carries the script asset's UUID and the drive's facts (the position), and
/// the script's and part's names arrive with the wiring rows that give the
/// session its prim, so the message names the asset and carries the position
/// it has. The recording checks the channel and the phrase, not the names.
fn reset_warning(asset: Uuid, facts: Option<&GateFacts>) -> HostSay {
    let position = facts.map_or([0.0f32; 3], |facts| facts.host_position);
    HostSay {
        channel: DEBUG_CHANNEL,
        message: format!(
            "Script error: Script {asset} calling llResetScript too frequently: \
             at {}/{}/{}",
            position[0] as i32, position[1] as i32, position[2] as i32,
        )
        .into_bytes(),
    }
}

/// The scheduler half of the pin's `ResetNow` (`PhloxExecutionScheduler.cs`
/// 841-903), after the shim ran the engine half inside the drive (Q245): the
/// sleep heap and run queue forget the session (`UnregisterFromNotifications`
/// and `RuntimeState.Reset`'s `NextWakeup = 0` cancel what the script had
/// parked), the timer state resets (`RuntimeState.Reset`'s `TimerInterval = 0`,
/// `TimerLastScheduledOn = 0`; `UnregisterFromNotifications` took the handle
/// off the heap), the throttle counts this reset
/// (`LSLSystemAPI.ThrottleScriptResets` 867-890: more than five in one
/// engine-clock second sleeps 5 s and warns once an hour on the debug
/// channel), the queues empty with their drops (`DropPendingEventsLocked`),
/// and the script goes back to the sleep heap for the throttle's 5 s or to
/// the run queue for its fresh `state_entry` — the join only while the script
/// is enabled, the sleep even when it is not.
///
/// The pin's order runs here too: the warning precedes the drops (the
/// throttle sits inside `script.Reset()`, before `ResetNow`'s queue clear),
/// and the fresh `state_entry` waits behind the throttle's sleep (the storm
/// recording's `entries 6` / `entries after wake 7`). The engine half — fresh
/// globals, the default state's `state_entry` pending, `active_listens`
/// zeroed — the shim ran in `Script::reset()`; this is the scheduler's half.
///
/// `UnregisterFromNotifications` takes the session's min-delay wake off the
/// heap with the rest, where the pin's heap would keep the (now stale) wake
/// to consume with nothing delivered: both leave the session parked with no
/// event to run, and the floor itself survives in [`DelayState`], so the next
/// post re-arms the wake. The difference is unobservable.
///
/// The run-time mark restarts here too, at the reset moment and before the
/// throttle's sleep. The pin's `ResetNow` ends in `RuntimeState.Reset`, whose
/// last statement is `ResetRuntime` — `OtherRuntime` to 0 and
/// `StartTimeOnSimulator` to the clock's reading now (`RuntimeState.cs` 446,
/// 565-569) — and `Interpreter.Reset` runs that before `OnScriptReset` reaches
/// `ThrottleScriptResets` (`Interpreter.cs` 122-127, `LSLSystemAPI.cs`
/// 691-697, 867-890). The 5 s sleep therefore runs after the mark moved, and
/// the fresh `state_entry` of a throttled reset reads `llGetTime` about 5 s
/// (`LSLSystemAPI.cs` 1932: `TotalRuntime` is the span from that mark). A
/// state change leaves the mark alone — `StateChangePrep`
/// (`RuntimeState.cs` 520-537) does not call `ResetRuntime`.
fn apply_reset(
    held: &mut RegionHeld,
    host: &mut Host,
    runtime: &SharedRuntime,
    item: Uuid,
    now: u64,
) {
    host.forget(held.held_id);
    held.timer = TimerState::default();
    // The reset drops the stop's kept rest with the rest of the scheduler
    // state, as the pin does twice over: `ResetNow` runs
    // `UnregisterFromNotifications` (`PhloxExecutionScheduler.cs` 849),
    // which removes `m_StoppedTimerLeft` (3251), and `RuntimeState.Reset`
    // zeroes `NextWakeup` (`RuntimeState.cs` 425), the sleep's own figure.
    held.stopped = None;
    // Q802's restore publishes a fresh run-time mark, so a restored session
    // is restarted here as every started session is; the region start's
    // admission or the rez run published the others, and the `let _` drops
    // the answer for a session that holds no mark to restart.
    let _ = runtime.reset(SessionId::Item(item));
    // The reset's HTTP release (Q372's review FIX), in the pin's own place:
    // `script.Reset()` runs `OnScriptReset`, whose
    // `ReleaseScriptResources(ScriptEnd.Reset)` forgets the item's outstanding
    // request ids (`HttpRequestPlugin.RemoveEvents(m_localID, m_itemID,
    // stopInCore: false)`, `LSLSystemAPI.cs` 826 at Pin10 `7dbaf74dd6`) and
    // stops the ones still in flight (`StopHttpRequestsInCore`, 829-836,
    // `HttpRequestModule.StopHttpRequest` 465-486), all of it before the
    // throttle counts and the queue clears (`ResetNow`,
    // `PhloxExecutionScheduler.cs` 841-903). The frame's hook is the door's
    // `forget`, run here on the script thread where the pin runs it on its
    // scheduler thread — synchronously, because the release snapshots the
    // outstanding set at the reset: a queued note or a polled drain would
    // both land after the fresh `state_entry` has started its own requests,
    // missing the ones the reset should forget and stopping ones the pin
    // keeps. A late response is then dropped by the door's ownership check
    // (`HttpRequest.cs` 81-86, 210-224), and a state change releases nothing
    // (`ReleaseScriptResources`' StateChange arm, 807-838 — the requests
    // stay). A session with no part local releases nothing: a restored one
    // holds no request, its scene calls being refused.
    if let (Some(local), Some(hook)) = (held.local, runtime.http_release_hook()) {
        hook(local, item);
    }
    let second = now / 1000;
    if held.throttle.second == second {
        held.throttle.count = held.throttle.count.saturating_add(1);
    } else {
        held.throttle.count = 1;
        held.throttle.second = second;
    }
    let mut throttled = false;
    if held.throttle.count > RESETS_PER_SECOND {
        if held
            .throttle
            .last_warned
            .is_none_or(|at| at.elapsed() >= RESET_WARN_EVERY)
        {
            held.throttle.last_warned = Some(Instant::now());
            let say = reset_warning(held.asset, held.facts.as_ref());
            (held.sink)(RegionNote::Says(vec![say]));
        }
        held.throttle.sleeps = held.throttle.sleeps.saturating_add(1);
        throttled = true;
    }
    let dropped = clear_session_queues(held);
    if !dropped.is_empty() {
        (held.sink)(RegionNote::Ran(dropped));
    }
    // The pin gates the join on `script.ScriptState.Enabled`, the flag
    // conjoined with the parcel rule (`RuntimeState.cs` 351), and gates the
    // throttle's sleep on nothing at all.
    let joined = held.general_enable && !held.paused;
    // The throttle's sleep is the pin's `ScriptSleep`, and it is written
    // inside `script.Reset()` — `OnScriptReset`'s last statement is
    // `ThrottleScriptResets` (`LSLSystemAPI.cs` 691-697), whose sixth and
    // later reset of one engine-clock second runs `ScriptSleep(5000)`
    // (867-890), and `ScriptSleep` writes the wake with no condition on the
    // script's state (241-250). So it runs *before* `ResetNow`'s gate and is
    // not subject to it: a reset of a script the owner stopped or the parcel
    // pauses still writes the wake, and `StartAfterStop`'s `Sleeping` arm
    // (2121-2124) re-tracks that figure when the script is started again,
    // which is what carries the throttle's five seconds past the stop. The
    // join below is the only half the gate reaches.
    if throttled {
        let ready = now.saturating_add(RESET_THROTTLE_SLEEP_MS);
        // A refused heap leaves the wake unrecorded, and the fallback that
        // joins the session is the pin's join and no more: it runs where
        // 892-900 would join, so a refused wake leaves a session that is not
        // enabled off the lists rather than on the run queue.
        if host.sleep(held.held_id, ready, Wake::None).is_err() && joined {
            let _ = host.enqueue(held.held_id);
        }
    }
    // The reset's last statement of `ResetNow` (892-900): the script goes
    // back on the run queue only while it is enabled. A reset of a script the
    // owner stopped therefore leaves the fresh `state_entry` queued and the
    // session off the lists, and a reset of a parcel-paused one does the
    // same; both wait for the flag or the parcel to answer before they
    // run. Every route that reaches here from a drive resets a script
    // that is running and allowed, so the queue takes it as before.
    if !joined {
        return;
    }
    if !throttled {
        let _ = host.enqueue(held.held_id);
    }
}

/// Publish one held session's lifecycle into the runtime (Q509a), where the
/// figures behind [`ScriptLifecycle`] have just moved and the frame's
/// `llGetScriptState` and `llResetOtherScript` handlers may read them.
///
/// What the frame reads is the read the pin makes on the calling thread
/// (`GetScriptRunning` `PhloxExecutionScheduler.cs` 924-939): a start or stop
/// asked for and not yet applied first, then the owner's flag, conjoined with
/// the parcel-masked hold. [`RegionHeld::lifecycle`] is that read over that
/// session, so this publishes the whole record rather than the one figure that
/// moved, and a session the map no longer holds publishes nothing — the frame
/// answers the item's stored `ScriptRunning` flag there, as the pin's
/// no-engine arm answers (`LSLSystemAPI.cs` 2934-2938).
fn publish_lifecycle(started: &HashMap<Uuid, RegionHeld>, runtime: &SharedRuntime, item: Uuid) {
    if let Some(held) = started.get(&item) {
        runtime.publish_lifecycle(SessionId::Item(item), held.lifecycle());
    }
}

/// The outside reset's thread half (Q850): reset the held session `item`
/// between two drives, on the script thread that owns it, and answer whether
/// the script was there. This is the pin's queued route — `ProcessResets`
/// (`PhloxExecutionScheduler.cs` 3019-3031) applies the viewer's reset on the
/// scheduler thread from `DoWork` (1365), between one slice and the next — and
/// the answer is `ResetNow`'s own bool: `false` for an item the scheduler does
/// not run (844), as an item this thread does not hold is here.
///
/// The engine half is [`executor::region_reset`], which runs the same
/// `Script::reset()` the drive's own reset runs, so the order of the pin's
/// `RuntimeState.Reset` (`RuntimeState.cs` 410-447) exists once and neither
/// route compiles the script again or copies its source. The scheduler half is
/// [`apply_reset`], the function both drive reset branches call, so the
/// throttle, the queue clear's drops, the reset's HTTP release and the
/// re-queue are one piece of code for both routes.
///
/// Three lines a drive's reset branch runs around [`apply_reset`] are not
/// here, each absent for a reason. A drive hands its ran list and its says
/// over first because a drive ran something; this reset ran no handler, so the
/// report's `ran` and `says` are empty and [`hand_ran`] and [`hand_says`]
/// would hand nothing. [`sync_delay`] folds the floor the drive observed, and
/// a reset does not change the floor — `RuntimeState.Reset` leaves
/// `MinEventDelayMs` alone (`RuntimeState.cs` 133) — so the fold has nothing
/// new to write and [`delay.floor_ms`](DelayState) keeps the reading the last
/// drive left. The throttle's warning, when this reset is one too many in an
/// engine-clock second, reaches the sink from inside [`apply_reset`] as it
/// does from a drive.
///
/// Two things this route does that neither drive branch meets. A session that
/// stopped in a lane host call is parked in the lane's own map, the last drive
/// having reported `lane_parked`; the reset destroys the frame that call was
/// made in, so the park goes with it and the answer, when it comes, is dropped
/// by [`Lane::guard_return`] and counted stale ([`Lane::unpark`]) instead of
/// resumed onto a fresh instance. And a session the engine refuses — one
/// inside an execute call, which the command loop's own guarantee excludes and
/// the shim's `executing` guard is the second line of — is an error that
/// changes nothing, as every held-session command's refusal is.
fn reset_held(
    lane: &mut Lane,
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    bridge: Option<&Arc<dyn SceneBridge>>,
    runtime: &SharedRuntime,
    item: Uuid,
    now: u64,
) -> Result<bool, ScheduleError> {
    let Some(held) = started.get_mut(&item) else {
        return Ok(false);
    };
    // Read before the engine half: the reset's own report carries no park,
    // and `held.state` is replaced below.
    let parked = held.state.lane_parked;
    // What the script was when the reset found it decides the reset's two
    // halves (`ResetNow` 851-867, Q799). A script the engine
    // ended with an error is the pin's `wasCrashed`: the reason clears,
    // the flag goes on and the item's running flag is written back, so
    // the reset is how a crashed script runs again — the SL wiki's crash
    // monitor restarts one this way. A script whose owner stopped it is
    // `wasStopped`: the reset runs, the flag is put back off and the
    // fresh `state_entry` waits for the checkbox, which is
    // `StoppedScriptResetTests.cs`'s whole subject. Anything else was
    // running, and the reset restarts it as every reset has.
    let was_crashed = held.terminated.is_some();
    let was_stopped = !was_crashed && !held.general_enable;
    // The hold's pause goes the same way and for the same reason. `paused` is
    // host state the engine has no reading of — every [`RegionStart`] the shim
    // builds reads it false, `region_open`'s `run` flag being spent by the time
    // the session is held — while the pin keeps a script the region holds
    // not-run not-run through a reset: `RuntimeState.Reset` (410-447) touches
    // neither `LocalDisable` nor the parcel's flag, and `ResetNow` puts the
    // owner's `GeneralEnable` back off for a stopped script (861-862) before
    // its re-queue asks for `Enabled` (892) — the arm below. So the report the
    // reset writes carries the pause over, and [`ScriptThread::region_state`]
    // keeps reading the session the region holds.
    let paused = held.state.paused;
    // `ResetNow` 858 spends the held-fresh membership before the reset runs —
    // "a reset of a held script owes it nothing more" — so a reset of a script
    // Q878's loaded-and-held start built takes the running arm below and not
    // [`apply_enable_disable`]'s held-fresh one, however many times the owner
    // ticks the box afterwards. It goes here rather than with the two arms
    // below because the pin spends it at 858, ahead of `script.Reset()` (859)
    // and therefore ahead of the engine half.
    held.held_fresh = false;
    // The engine half runs under the session's own scene-call context, the
    // way [`drive_held`] installs it for a drive. The two frame calls the
    // pin's `OnScriptReset` reaches — the listen release and the permission
    // end (`LSLSystemAPI.cs` 691-697) — read the item, the owner and the
    // bridge off this thread's context, and with none installed each answers
    // the no-op of a thread outside a drive (`executor.rs`'s
    // `with_scene_context`), leaving the frame's registrations and the grant
    // standing while the shim zeroes its own listen count. The guard is
    // scoped to the engine call, so both frame calls — each a round trip the
    // frame answers on its own thread — finish before [`apply_reset`] queues
    // the fresh `state_entry`, whose own `llListen` then arms against an
    // empty item. A session with no bridge or no owner installs none, and
    // the two calls stay the no-op they are for it.
    let (mut state, _drive) = {
        let _context = drive_context(bridge, held.owner, SessionId::Item(item), Some(item));
        executor::region_reset(&held.session).map_err(from_exec)?
    };
    state.paused = paused;
    // `RuntimeState.Reset` ends the engine half with `GeneralEnable = true`
    // (`RuntimeState.cs` 414), which the two arms above it then correct:
    // the stopped arm puts the flag back off (860) and the crashed arm
    // clears the reason and leaves the flag on (861-867). The reason is
    // cleared here whatever the arm, as the pin's `ResetNow` does before
    // it branches on `wasCrashed` for the shout and the running flag.
    held.terminated = None;
    held.general_enable = !was_stopped;
    if was_crashed {
        // `ResetNow` 866, Q878 (P4.G12.12a1): a reset is how a crashed script
        // comes back — fresh and running again — and the item's stored Running
        // flag goes on with it, so the viewer's checkbox and the row agree with
        // the session instead of reading a script off that is running. The pin
        // writes it inside the `wasCrashed` arm and after both state writes
        // (864-865), which is the order this is in; the stopped arm writes
        // nothing, as 860's own flag does not move the row.
        //
        // `local` is the session's own figure, the pin's `script.HostLocalId`,
        // and `None` is a session with no part — a restore the restart carried
        // no routing for — which the pin meets as its null part and leaves
        // alone (`PhloxEngine.cs` 1002, 1004). The door is the frame's, on the
        // thread that owns the row (D39), and the wait is what makes the write
        // a fact before the reset's own `ScriptChanged` and before a save taken
        // behind it.
        if let Some(bridge) = bridge {
            bridge.set_item_running(held.local, item, true);
        }
    }
    if parked {
        lane.unpark(item);
    }
    // As both drive reset branches (Q474): the reset destroys a sliced damage
    // handler, and the pin's `Reset` nulls `RunningEvent` without signalling
    // it (`RuntimeState.cs` 429), so the completion goes un-signalled and the
    // door's bound takes it.
    held.pending_damage = None;
    apply_reset(held, host, runtime, item, now);
    held.state = state;
    // Q509a: the reset cleared the reason and rewrote the owner's flag, so the
    // record the frame answers `llGetScriptState` from and gates
    // `llResetOtherScript` on moves with it. A restart out of a crash is the
    // case the pin's own test holds (`StoppedScriptResetTests.cs` 234-253):
    // by then the reason is gone and `running` is the flag this call turned on,
    // which is what lets the next `llResetOtherScript` of the same script pass
    // its own gate.
    publish_lifecycle(started, runtime, item);
    Ok(true)
}

/// One queued start or stop, the pin's `EnableDisableReq`
/// (`PhloxExecutionScheduler.cs` 131-132, the struct beside the queue): the
/// item, the state asked for, and the sequence the session's own counter gave
/// the request (`m_EnableSeq`, 139). Q509a's review FIX 1.
///
/// The batch this rides in is the pin's `m_EnableDisableQueue` (131), and its
/// bound is the command channel's own `script.command-queue`: every entry
/// arrives as one [`Command::RegionSetEnabled`], and the loop takes at most
/// [`COMMAND_QUEUE`] commands while a batch stands, so the batch cannot
/// outgrow the channel that fed it and no bound of its own is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EnableRequest {
    item: Uuid,
    enable: bool,
    seq: u64,
}

/// One `ChangeEnabledStatus` on the command loop's side (Q509a's review
/// FIX 1): record the request under the session's own sequence, publish the
/// figure the caller that asked reads, answer the door's reply, and hand the
/// request to the pass's batch. `ChangeEnabledStatus`
/// (`PhloxExecutionScheduler.cs` 774-783) does the recording under the same
/// lock as the enqueue — `m_PendingEnable[itemId] = (enable, seq)` beside
/// `m_EnableDisableQueue.Enqueue(...)` — so the two are one step here and the
/// batch cannot miss a request the slot holds.
///
/// The answer is the request's sequence, or `None` for an item this thread
/// holds no session for. That is the pin's pass at 2040-2041 and the `asked`
/// false the queued door already answers with; no batch entry is recorded for
/// it, because [`process_enable_disable`] would skip it either way.
fn record_enable(
    item: Uuid,
    enable: bool,
    reply: Option<Sender<bool>>,
    started: &mut HashMap<Uuid, RegionHeld>,
    runtime: &SharedRuntime,
    batch: &mut Vec<EnableRequest>,
) -> Option<u64> {
    let seq = match started.get_mut(&item) {
        Some(held) => {
            held.enable_seq = held.enable_seq.saturating_add(1);
            held.pending_enable = Some((enable, held.enable_seq));
            held.enable_seq
        }
        None => {
            if let Some(reply) = reply {
                let _ = reply.send(false);
            }
            return None;
        }
    };
    // Q509a: `ChangeEnabledStatus` records the request under the same lock as
    // the enqueue (`PhloxExecutionScheduler.cs` 774-783,
    // `m_PendingEnable[itemId] = (enable, seq)`), so a read made by the caller
    // that asked sees the state it asked for. This thread holds the request in
    // its own channel until `ProcessEnableDisable` takes it up, so the
    // published copy is what the frame's `llGetScriptState` answers and what
    // `llResetOtherScript`'s gate reads until the apply republishes the
    // applied figure. An item with no session publishes nothing, as the
    // `None` above says.
    publish_lifecycle(started, runtime, item);
    // The queued door (Q846's review FIX) answers nothing: the pin's
    // `ChangeEnabledStatus` returns void, and an item this thread holds no
    // session for passes the way its dropped `ProcessEnableDisable` entry
    // passes, so there is nothing for this step to report either.
    if let Some(reply) = reply {
        let _ = reply.send(true);
    }
    batch.push(EnableRequest { item, enable, seq });
    Some(seq)
}

/// The pin's `ProcessEnableDisable` (`PhloxExecutionScheduler.cs`
/// 2010-2036) on the script thread, between two drives (Q799): the pass's
/// whole batch of start and stop requests is applied in the order it was
/// asked for, before the pass's timeslices are taken. The pin's `DoWork`
/// calls it at 1363, after its sleep and event processing and before
/// `DoTimeslices`, so a stop takes the session off the lists before any drive
/// of this pass runs it and a start's fresh queue entry is there when the
/// timeslices are taken.
///
/// The batch is the pin's `m_EnableDisableQueue`, drained whole in one pass
/// and then applied entry by entry (2018-2027), and the pending entry is
/// dropped only while its `Seq` still matches (2028-2034). Q509a's review
/// FIX 1 is what the whole-batch drain is for. Ferroan used to carry the
/// latest request in the session's one slot and apply that, on the argument
/// that the slot and the queue reach the same state because no drive runs
/// between the queue's entries. The argument does not hold here, and the
/// review's case is the one that shows it: this loop takes **one** command per
/// pass and runs the pass's drives inside [`region_work`], so a handler that
/// asked for a start and then a stop in one drive left the start in the
/// channel, applied and driven a pass before the stop was even taken, and the
/// script ran the entry the start had queued. The pin cannot do that — its
/// `DoWork` applies both requests at 1363 and only then timeslices at 1370 —
/// and neither can this one now: the loop collects the channel's requests
/// into the batch as it takes the first and holds its own pass off — the
/// window — while the batch stands, so a command that is not a request runs
/// in the channel's own order between two entries instead of waiting for a
/// pass, and no drive runs between them either.
///
/// What the pin does with a load that is still queued when the batch is
/// applied is to not wait for it: `ApplyEnableDisable` returns at 2041 for an
/// item `m_AllScripts` holds no interpreter for, and the `finally` at
/// 2028-2034 spends the request's pending mark whether the entry applied or
/// passed, the `Seq` check at 2032 keeping a newer request's. `ChangeEnabledStatus`
/// (774-783) records under the queue lock without looking at `m_AllScripts`,
/// so the pin's drop is at apply time and this thread's is at record time, in
/// [`record_enable`]'s no-session branch, where the reply says so. What the pin
/// does guarantee, and the window keeps, is that nothing runs between two
/// entries of one batch: `DoWork` applies the whole queue at 1363 and only
/// then timeslices at 1370.
///
/// Applying both entries is not the same as collapsing them to the latest,
/// and the order inside the batch is what tells the two apart. A start then a
/// stop of a running script enqueues it and then forgets it (2065-2068), so
/// the script is off the lists and never driven; collapsing them to the stop
/// alone would take the `was_on` guard at 2061 and do nothing at all, leaving
/// the script running. A stop then a start keeps the sleep the stop parked and
/// the timer time it measured, which a collapsed start alone — `was_on` still
/// true, so no [`start_after_stop`] — would not restore.
fn process_enable_disable(
    lane: &mut Lane,
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    bridge: Option<&Arc<dyn SceneBridge>>,
    runtime: &SharedRuntime,
    batch: &[EnableRequest],
) {
    let now = runtime.now_ms();
    for EnableRequest { item, enable, seq } in batch.iter().copied() {
        // `ApplyEnableDisable` 2043-2046: an enable on a script the engine
        // ended runs the reset instead, and the reset is the whole of it —
        // [`reset_held`] clears the reason, turns the flag on and re-queues
        // the fresh `state_entry`. A refusal there changes nothing and the
        // request is spent, as every held-session command's refusal is.
        if enable
            && started
                .get(&item)
                .is_some_and(|held| held.terminated.is_some())
        {
            // The bridge rides along for the reset's two frame calls (Q850).
            let _ = reset_held(lane, started, host, bridge, runtime, item, now);
            retire_pending_enable(started, runtime, item, seq);
            continue;
        }
        // `ApplyEnableDisable` 2040-2041: an item the scheduler does not hold
        // passes, and so does a request whose session went between the record
        // and the apply. The batch carries such an entry only if the session
        // was removed after [`record_enable`] recorded it.
        let Some(held) = started.get_mut(&item) else {
            continue;
        };
        apply_enable_disable(held, host, now, enable, bridge, runtime, item);
        retire_pending_enable(started, runtime, item, seq);
    }
}

/// The pin's `finally` (`PhloxExecutionScheduler.cs` 2028-2034): the request
/// is applied, so the pending entry is dropped only while it still carries
/// this request's own `Seq`. A newer request that replaced it stays for the
/// pass that takes it up, which is the pin's "unless a newer request is
/// waiting" at 2029. The republish runs either way and is what the frame's
/// read answers from: [`RegionHeld::running`] puts the pending entry ahead of
/// the applied flag, exactly as `GetScriptRunning`'s `asked ?? st.GeneralEnable`
/// does (931-936).
fn retire_pending_enable(
    started: &mut HashMap<Uuid, RegionHeld>,
    runtime: &SharedRuntime,
    item: Uuid,
    seq: u64,
) {
    if let Some(held) = started.get_mut(&item)
        && held
            .pending_enable
            .is_some_and(|(_, pending)| pending == seq)
    {
        held.pending_enable = None;
    }
    publish_lifecycle(started, runtime, item);
}

/// One session's half of the pin's `ApplyEnableDisable`
/// (`PhloxExecutionScheduler.cs` 2038-2075), with its request already
/// taken off the session (Q799).
///
/// Two of the pin's side effects have no door on the script thread and are
/// not here. `api.OnScriptStopped` (2071) is `LSLSystemAPI.OnScriptStopped`
/// (`LSLSystemAPI.cs` 720-725), not the attachment event's inbound of the
/// same name: it pauses the sensor repeat, clears the item's pending
/// dataserver completions and runs `ReleaseControlsOnUnload` (761-773). The
/// release is the third of those and Q799's review FIX 3 gives it a door —
/// [`SceneBridge::release_controls`] below — while the sensor repeat waits on
/// Q242's parcel and the pending dataserver completions have no Ferroan
/// counterpart, a session owing no query id. `StateManager.ScriptChanged`
/// (2072) asks for the stop's save, which is Q802's (#1099) and the row that
/// carries the saved enable across a restart.
///
/// `script.SetScriptEventFlags` (2074) **is** here, as the last act of both
/// arms: the effective subscription word the frame's grab path reads
/// ([`SharedRuntime::subscription_mask`]), which is zero whenever the session
/// is off. Q859's review FIX 2, and the reason it is the last act and not the
/// drive's: a stop takes the session off the run queue, so the next drive's
/// publication — the one at the drive's start, and the only one a running
/// script gets — never runs for it, and the word the last drive published
/// stays on the part for as long as the script stays stopped. The harm is the
/// drag: `GrabMovement`'s `anytouch` gate (`SceneObjectGroup.cs` 4929-4934)
/// reads that word and refuses the group to the hand, so a script the owner
/// stopped held its object in place while the viewer's own checkbox said it
/// was off. The pin has no such window because 2074 runs on the way out as
/// well as on the way in.
///
/// `bridge` and `item` ride along for that release and for the start's
/// retake, which is the same hook's other half in [`start_after_stop`]. The
/// bridge is optional for the reason [`reset_held`] takes it optionally: a
/// thread with no bridge installed has no frame to release from, exactly as the
/// pin's `m_Apis.TryGetValue` failing at 2071 does. The release asks for no
/// owner while the retake asks for one — the grant it gates on is keyed by the
/// part — so a session with no owner, a restore outside a region before Q802's
/// routing wires one in, still lets go of what it took and takes nothing back.
fn apply_enable_disable(
    held: &mut RegionHeld,
    host: &mut Host,
    now: u64,
    enable: bool,
    bridge: Option<&Arc<dyn SceneBridge>>,
    runtime: &SharedRuntime,
    item: Uuid,
) {
    let was_on = held.general_enable;
    held.general_enable = enable;
    if enable {
        // `ApplyEnableDisable` 2043-2060, and Q878 (P4.G12.12a1) landed the
        // arm the pin's `m_HeldFresh` takes. The membership is spent on every
        // enable, whether or not the arm reads it (2049-2050), so a second tick
        // of the box takes the `StartAfterStop` arm and not this one.
        let held_fresh = held.held_fresh;
        held.held_fresh = false;
        if held_fresh {
            // 2051-2056: the `state_entry` the load owed is posted and the
            // script goes on the run queue, unless it is already on it.
            //
            // Ferroan's owed `state_entry` is not a post: `region_open` with
            // the drive refused leaves it in the session's own pending bits and
            // reports it (`*queued_state_entry`, `executor.cpp` 16337), which is
            // where the pin's post lands too before `ProcessEventQueue` moves it
            // into the script's queue. So posting it here is queuing the
            // session, and [`executor::region_continue`]'s first drive runs the
            // pending bits — the same act the pin's `AddToRunQueue` and the
            // timeslice reach.
            //
            // The parcel's gate is `AddToRunQueue`'s own (3205-3206): a script
            // the parcel pauses is never queued, whatever posts it, and
            // `ResumeForParcel` is the door that queues it later. Ferroan's
            // `paused` is that bit, so a held script the parcel also pauses is
            // left off the queue here and not put on it to be dropped by
            // [`drive_held`]'s guard, which would spend a run-queue slot and a
            // report of the bound to do it.
            //
            // The guard's catch makes the gate's deletion indistinguishable
            // from keeping it through every door the thread answers, so no
            // test witnesses the gate: the enqueue it refuses would run in a
            // pass the loop takes between commands, whose drive report goes
            // nowhere, and the guard forgets the session before it can say,
            // post or answer anything. The pair's figures are pinned instead,
            // in `script_lifecycle.rs` beside the held flag's own tick test.
            if !held.paused {
                // `Host::enqueue` is already the pin's `!m_RunIndex.ContainsKey`
                // half: a script on the queue is left where it is (1637-1660).
                let _ = host.enqueue(held.held_id);
            }
        } else if !was_on {
            start_after_stop(held, host, now, bridge, item);
        }
    } else if was_on {
        // The pin gates its stop on the flag already being on (2061): a second
        // stop changes nothing, and so does a stop of a script that is already
        // off. The flag is written either way, as the pin's `GeneralEnable =
        // false` at 2064 sits inside the guard but can only turn a true to a
        // false.
        // 2065-2068: the script leaves the run queue, the timer's time left is
        // kept for the start, and `UnregisterFromNotifications` takes the
        // standard-sleep, timer and touch handles off the heap. Both figures the
        // start needs are read here, before the forget takes them.
        //
        // The timer's figure is the pin's `wasEnabled ? TimerTimeLeft(script) :
        // null` (2066), and `wasEnabled` is `st.Enabled` read before the flag
        // turned — the flag conjoined with the parcel rule
        // (`Source/InWorldz.Phlox/VM/RuntimeState.cs` 347-353) — so a stop of a
        // script the parcel pauses keeps nothing. `TimerTimeLeft` itself
        // (2087-2094) answers null for no interval, 0 for a spent handle, and
        // the deadline's remainder otherwise, clamped at zero.
        //
        // The sleep's figure is the heap's own absolute deadline. The pin does
        // not keep it in a map: `UnregisterFromNotifications` takes the handle
        // off the heap and leaves `st.NextWakeup` alone, and `StartAfterStop`
        // 2121-2124 re-tracks that value.
        let mut timer_left: Option<u64> = None;
        if !held.paused && held.timer.interval_ms > 0 {
            timer_left = Some(
                host.deadline(held.held_id, Wake::Timer)
                    .map_or(0, |ready_on| ready_on.saturating_sub(now)),
            );
        }
        held.stopped = Some(StoppedRest {
            sleep_until: host.deadline(held.held_id, Wake::None),
            timer_left,
        });
        host.forget(held.held_id);
        held.timer.armed = false;
        held.timer.armed_at = None;
        // 2069-2071, the third of `OnScriptStopped`'s three legs and the one Q799's
        // review FIX 3 gives a door: the taken controls go, the record beside them
        // stays, and the start takes them up again. The pin's comment says as much —
        // "the async handlers stop and taken controls are let go. Their records stay,
        // so a start takes them up again (StartAfterStop)" — and the harm without it
        // is the one the review names: with passing disabled the registration puts
        // the script's bits into the holder avatar's ignored word, the word the
        // movement filter subtracts, and a stop that left it standing suppressed the
        // avatar's movement for as long as the script stayed stopped.
        //
        // The gate is the pin's `wasEnabled` at 2063 and 2071, the flag conjoined
        // with the parcel rule — the same reading `timer_left` above takes — so a
        // stop of a script the parcel pauses releases nothing, as it keeps no timer
        // figure either. It runs last, after `UnregisterFromNotifications` (2067) and
        // the kept figures (2066-2068), in the pin's order; nothing here reads the
        // registration, so the order is the pin's rather than Ferroan's need.
        if !held.paused
            && let Some(bridge) = bridge
        {
            bridge.release_controls(Some(item));
        }
    }
    // 2074, `script.SetScriptEventFlags()`: the last act of the call, on both
    // arms and on neither's early exit, as the pin's sits outside its own
    // `if (req.Enable)` / `else if`. [`effective_subscription`] is the gate
    // `LSLSystemAPI.cs` 562-569 gives it.
    runtime.publish_subscription(SessionId::Item(item), effective_subscription(held));
}

/// The subscription word the pin's `SetScriptEventFlags` (`LSLSystemAPI.cs`
/// 559-570 at Pin10 `7dbaf74dd6`) writes for one session: its declared
/// handler bits when the script may run, and **zero** when it may not.
///
/// The pin's gate is `GeneralEnable && Enabled && LocalDisable ==
/// LocalDisableFlag.None`, and `Enabled` is itself `GeneralEnable &&
/// LocalDisable == None` (`RuntimeState.cs` 347-353), so the whole conjunction
/// reduces to the owner's flag conjoined with the local-disable flag. Ferroan
/// carries the latter as [`RegionHeld::paused`] — the parcel is the only hold
/// bit it has, so `!paused` is the pin's `LocalDisable == None` — and the
/// owner's as [`RegionHeld::general_enable`].
///
/// The declared half is [`session_subscription_mask`], which is the pin's
/// `EventTypesHandledIn(LSLState)` run through `MapEventFlag` with the touch
/// trio's one implication.
fn effective_subscription(held: &RegionHeld) -> u64 {
    if held.general_enable && !held.paused {
        session_subscription_mask(&held.session)
    } else {
        0
    }
}

/// The pin's `StartAfterStop` (`PhloxExecutionScheduler.cs` 2104-2135): a
/// script whose owner started it again goes back on the run queue, or onto
/// the sleep heap where it was asleep, or to its next queued event where it
/// was waiting for one, and its timer comes back with the time it had left
/// (Q799).
///
/// Ferroan's four run-state arms are two. The pin's `Running` arm queues and
/// its `Waiting` arm delivers whatever is queued, and a session put back on
/// the run queue reaches both through the drive's own switch, because the
/// engine's state — a handler in flight, an event waiting in its queue — is
/// what the next drive reads. Its `Sleeping` arm is the one that has to be
/// here rather than left to the drive: a queued session is driven at once,
/// and [`executor::region_continue`] zeroes the engine's sleep before the
/// window on the premise that the host served it, so an `llSleep` whose rest
/// the stop dropped would finish immediately. Re-arming the kept absolute
/// deadline is not an invented wake — the engine still holds `getSleep()`
/// and `host_sleep` until that `region_continue` runs, and the host is what
/// decides when it runs.
///
/// The pin's `Syscall` arm does nothing and the call's return queues the
/// script; Ferroan's lane owns that return, so the enqueue below is the same
/// answer.
///
/// The last thing it does is the pin's 2133, `script.OnScriptInjected(false)`
/// (`LSLSystemAPI.cs` 910-936): the `Control` arm of that walk is
/// `TakeControlsInternal(controls, accept, pass_on, UUID.Zero)` (1323-1340), the
/// controls taken back from the record the stop's release kept — Q799's review
/// FIX 3, through [`SceneBridge::retake_controls`]. It sits after the run-state
/// arms and after the enabled-and-not-paused guard at 2108, in the pin's order,
/// so a start of a script the parcel still pauses takes nothing back. The pin's
/// other two legs of that walk have no Ferroan counterpart: the sensor repeat
/// waits on Q242's parcel, and the owed dataserver query id is not one a session
/// keeps.
fn start_after_stop(
    held: &mut RegionHeld,
    host: &mut Host,
    now: u64,
    bridge: Option<&Arc<dyn SceneBridge>>,
    item: Uuid,
) {
    // 2106-2108: the kept figure comes out of the map before the enabled
    // check, so a start of a script the parcel still pauses spends it
    // without restoring it, and `ResumeForParcel` — the door that starts
    // that script — finds nothing to put back.
    let rest = held.stopped.take();
    // `st.Enabled` at 2108, the flag conjoined with the parcel rule.
    if !held.general_enable || held.paused {
        return;
    }
    // 2110-2114: the timer comes back with the time it had left, or with a
    // whole interval when the stop kept no figure.
    if held.timer.interval_ms > 0 && !held.timer.armed {
        match rest.and_then(|kept| kept.timer_left) {
            Some(left) => resume_timer(
                &mut held.timer,
                host,
                held.held_id,
                &mut held.posted,
                left,
                now,
            ),
            None => arm_timer(&mut held.timer, host, held.held_id, &mut held.posted, now),
        }
    }
    // 2121-2124: a sleeping script is not queued, it waits out the rest of
    // its sleep. The pin's `!m_StdSleepHandles.ContainsKey` guard is always
    // true here — the stop's `UnregisterFromNotifications` took the handle —
    // and so is [`Host::sleep`]'s own replacement of an entry of the same
    // wake.
    if let Some(until) = rest.and_then(|kept| kept.sleep_until) {
        let _ = host.sleep(held.held_id, until, Wake::None);
    } else {
        let _ = host.enqueue(held.held_id);
    }
    // 2133: the controls come back from the record the stop's release kept, and
    // they come back after the run-state arms — a sleeping script is re-armed
    // above and still takes them, as the pin's `Sleeping` case breaks out of the
    // switch to this line. The pin wraps the call in a `try`/`catch` that logs and
    // carries on (2134), which is what [`SceneBridge::retake_controls`] answering
    // nothing on a closed channel already is: a frame that stopped has no
    // registration to take and the started script runs either way.
    if let (Some(bridge), Some(owner)) = (bridge, held.owner) {
        bridge.retake_controls(owner, Some(item));
    }
}

/// Arm the session's timer wake at the time the stop kept, as
/// `ResumeTimerWithTimeLeft` does (`PhloxExecutionScheduler.cs`
/// 3009-3017): the kept figure clamped to the interval, and
/// `TimerLastScheduledOn` moved back as if the timer had been scheduled that
/// long ago, so a save or a second pause measures from the same schedule
/// rather than counting the first pause again. The pin reaches
/// [`arm_timer`]'s shape through `TrackTimer` with `fromRestore`, which is
/// what leaves `TimerLastScheduledOn` to this caller (3447-3449).
fn resume_timer(
    timer: &mut TimerState,
    host: &mut Host,
    held_id: u64,
    posted: &mut PostedQueue,
    left: u64,
    now: u64,
) {
    let interval = u64::try_from(timer.interval_ms).unwrap_or(u64::MAX);
    let left = left.min(interval);
    let ready_on = now.saturating_add(left);
    if host.sleep(held_id, ready_on, Wake::Timer).is_err() {
        return;
    }
    timer.armed = true;
    timer.armed_at = Some(now.saturating_sub(interval.saturating_sub(left)));
    posted.remove_timer();
}

/// The clock ticks one engine sleep of seconds makes, in whole
/// milliseconds — rounded, not counted up. The engine's sleep field is
/// float seconds and the host's sleeps write integer milliseconds through
/// it (`ms / 1000.0f`), so the float's own error lands four of the row's
/// five pause values a hair above their exact reading: 100 ms comes back
/// as 100.000001490, 50 ms as 50.000000745, 25 ms as 25.000000373 and
/// 1 ms as 1.000000047, while 15 ms comes back as 14.999999665 — all five
/// measured. The pin's `ScriptSleep` adds the exact integer to `NextWakeup`
/// (`LSLSystemAPI.cs` 248 at Pin10), so the round recovers the millisecond
/// the host wrote for every value the rows carry; the ceil would over-tick
/// the four that land above by one — the 1 ms pause to 2. A raw `llSleep`
/// fraction the pin truncates (`(int)(sec * 1000)`, 2824) rounds the same
/// way for every value its recordings hold.
fn sleep_ms(sleep: f32) -> u64 {
    let millis = f64::from(sleep) * 1000.0;
    if !millis.is_finite() || millis <= 0.0 {
        return 0;
    }
    // The float-to-int cast saturates, so an absurdly large sleep saturates
    // at `i128::MAX` and `try_from` falls back to `u64::MAX`.
    u64::try_from(millis.round() as i128).unwrap_or(u64::MAX)
}

/// Milliseconds on the script thread's own monotonic clock since `epoch`.
/// The scheduler's readings now come from [`SharedRuntime`]'s clock — the
/// same basis with the frozen verification cell folded in (Q510) — so this
/// survives for the lane-clock tests that build their own epoch.
#[cfg(test)]
fn region_clock(epoch: Instant) -> u64 {
    u64::try_from(epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Hand a drive's says to the session's sink, once. A drive with none says
/// nothing.
fn hand_says(sink: &mut RegionSink, state: &RegionStart) {
    if !state.says.is_empty() {
        sink(RegionNote::Says(state.says.clone()));
    }
}

/// Put a held session where its last drive left it: on the sleep heap for
/// a sleep, back on the run queue for work its slices did not finish or a
/// posted event still waiting (P4.6), or off both lists once its start
/// finished with nothing posted — a settled session keeps its armed timer
/// wake, as the pin's heap keeps it (`Host::settle`). A paused session is
/// never put on either. The region sessions' lists hold at most
/// [`REGION_HELD`] distinct ids and the sleep heap's cap counts scripts, so
/// a session that is not itself on the heap leaves at most
/// [`REGION_HELD`] − 1 others: the cap cannot refuse a region session's
/// plain sleep. A refusal is still reported by the list itself, and the
/// session then waits on the run queue. A drive that left work without
/// sleeping stopped at [`REGION_START_SLICES`]; that delay is reported once
/// per drive as `script.region-start-slices`.
///
/// `saved_rest_ms` is the wake a saved row carries for this session
/// ([`SavedScript::sleep_rest_ms`], Q799's review FIX). Only a restore has
/// one: a live drive leaves its sleep in the engine's own field and the
/// payload's duration is the figure. When a row carries one, it replaces that
/// duration, because the duration is what the sleep *started* at and not what
/// is left of it.
fn schedule_held(
    host: &mut Host,
    held_id: u64,
    paused: bool,
    state: &RegionStart,
    now: u64,
    posted_pending: bool,
    saved_rest_ms: Option<u64>,
) {
    if paused {
        host.forget(held_id);
    } else if state.lane_parked {
        // A service lane host call parked the script (P4.21): the lane owns
        // the session until the scheduler answers the call, so it is off
        // the run queue and the sleep heap's plain sleeps. The lane's own
        // wake brings it back (the answer reschedules it). An armed timer
        // wake stays, as the pin's heap keeps it while a script is parked
        // on a call: its event posts to the session's queue and waits there
        // until the answer resumes the drive, and the fired wake does not
        // make a lane-held session runnable.
        host.settle(held_id);
    } else if let Some(rest) = saved_rest_ms.or((state.sleep > 0.0).then(|| sleep_ms(state.sleep)))
    {
        // A restored row's own remainder wins over the payload's duration: the
        // duration is what the sleep started at, and a restore that adds it to
        // the new reading repeats every millisecond the process already spent
        // before the save. The pin has one figure and it is the remainder
        // (`SerializedRuntimeState.cs` 228-236, 317-320).
        let ready = now.saturating_add(rest);
        if host.sleep(held_id, ready, Wake::None).is_err() {
            let _ = host.enqueue(held_id);
        }
    } else if state.finished && !posted_pending {
        host.settle(held_id);
    } else {
        if !state.finished {
            report_slice_cap();
        }
        let _ = host.enqueue(held_id);
    }
}

/// The `script.region-start-slices` readout: a drive used every slice it
/// had and the rest of the start waits for the next pass. The observed
/// value is the slice the drive would have needed next.
fn report_slice_cap() {
    let configured = u64::from(REGION_START_SLICES);
    hit(&Hit {
        id: SCRIPT_REGION_START_SLICES,
        kind: Kind::Hard,
        configured,
        observed: configured.saturating_add(1),
        action: Action::Delay,
        route: "script region start",
        agent_id: None,
    });
}

/// The pin's kill shout: `TerminateWithError` speaks
/// `Script {asset} encountered a problem and was stopped: {message}`
/// (`PhloxExecutionScheduler.cs` 3475), and `ShoutError` prefixes
/// `Script error: ` and sends it on [`DEBUG_CHANNEL`]
/// (`LSLSystemAPI.cs` 658-662). The pin cuts a shout as it cuts chat
/// (`CapChatBytes`, 1024 bytes, `LSLSystemAPI.cs` 1563); the kill text is
/// the engine's fixed message beside one key and stays far under the cap,
/// so the shout is not cut (Q336).
fn kill_shout(asset: Uuid, message: &str) -> HostSay {
    HostSay {
        channel: DEBUG_CHANNEL,
        message: format!(
            "Script error: Script {asset} encountered a problem and was stopped: {message}"
        )
        .into_bytes(),
    }
}

/// One drive of the held session `held_id`, the scheduler's timeslice. A
/// paused session is not driven. The drive is handed the front of the
/// session's posted queue and reports what it did with it (P4.6): the
/// queue moves on the reported outcome, and the `llSetTimerEvent` request
/// the drive recorded applies after it. The drive's says and ran events go
/// to the sink once, and the session goes where the drive left it. A
/// sleep's deadline is taken from the thread's clock when this drive
/// returns, not from the pass's start: the pin sets `NextWakeup` from
/// `Clock.Now` at the sleep itself (`LSLSystemAPI.cs` 248,
/// `PhloxExecutionScheduler.cs` 3076), and the drive returns after the
/// sleep call, so the wake is never earlier than the script asked for
/// however long the drives before it ran. A drive that faults or that the
/// engine refuses hands the says it made before the fault to the sink,
/// then the reason, closes the session and leaves the map, as a faulted
/// start leaves nothing held. A drive whose fault is the pin's
/// `TerminateWithError` kill hands the pin's shout over as the say it is,
/// then [`RegionNote::Killed`], in the pin's order (Q336).
#[allow(clippy::too_many_arguments)]
fn drive_held(
    lane: &mut Lane,
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    account: &ScriptAccount,
    bridge: Option<&Arc<dyn SceneBridge>>,
    runtime: &SharedRuntime,
    held_id: u64,
) {
    let Some(item) = find_item_by_held_id(started, held_id) else {
        host.forget(held_id);
        return;
    };
    let Some(held) = started.get_mut(&item) else {
        return;
    };
    // A script the owner stopped or the engine ended runs nothing
    // (Q799). The stop and the kill have already taken the session off the
    // lists, so this is the second line: a stale run-queue entry drives
    // nothing while the flag is off or the termination reason stands, as
    // the pin's `DoTimeslices` takes a `Killed` run state nowhere and its
    // `Enabled` is the flag conjoined with the parcel rule
    // (`RuntimeState.cs` 351).
    if held.paused || !held.general_enable || held.terminated.is_some() {
        host.forget(held_id);
        return;
    }
    let clock = RegionClock {
        sim_fps: account.region_fps(),
        time_dilation: account.region_time_dilation(),
    };
    // The floor holds a queued head as much as a fresh post (Q844a). The
    // pin reads the deadline when it takes the queued event, restores the
    // event at the front and goes idle with the wake armed when the floor
    // still holds it (`TransitionToWait`,
    // `PhloxExecutionScheduler.cs` 1535-1545 at Pin10 `7dbaf74dd6`), and
    // this drive's delivery point is where it takes one: handing the head to
    // the executor without reading the deadline ran a second request posted
    // during a sleep at the first request's timestamp, where the pin holds it
    // for the window the first one's start armed.
    //
    // A handler in flight is not a queued head and is not held here: this
    // drive resumes it, and the pin's sleeping script neither queues nor
    // starts (1866-1868) — the resume is the sleep's own wake, which the
    // floor says nothing about. The review's repro posted its two requests
    // inside a sleep precisely so that neither met the admission's floor
    // check (`Command::PostHttpRequest`) and both waited here.
    if held.posted.front().is_some() && !session_handler_active(&held.session) {
        let hold_at = runtime.now_ms();
        if held.delay.holds(hold_at) {
            // The event goes back at the front and the session goes idle with
            // the wake armed: a wake already on the heap is left alone, as
            // `TrackMinDelayWake`'s once-guard reads (3169-3176), and the
            // heap's own entry carries the session off the run queue.
            if !host.min_delay_armed(held.held_id)
                && host
                    .sleep(held.held_id, held.delay.next_allowed_on, Wake::MinDelay)
                    .is_err()
            {
                // The heap refused the wake: the session goes back on the run
                // queue and retries on its next drive, as a refused sleep
                // does in [`drain_held`].
                let _ = host.enqueue(held.held_id);
            }
            return;
        }
    }
    // The posted head: the front of the session's queue, which the drive
    // delivers at its delivery point and reports the outcome of.
    let head_timer = matches!(held.posted.front(), Some(PostRef::Timer));
    // The head's object payload, for the observation log (Q272): the queue
    // moves on the reported outcome, and the entry the log carries is the
    // event's own — its detect records, the count or ground position the
    // post carried. The copy is bounded: the post admitted at most
    // `POST_DETECT_RECORDS` records.
    let head_object = match held.posted.front() {
        Some(PostRef::Object(object)) => Some(object.clone()),
        _ => None,
    };
    // The damage head's kind and completion (Q474): the same clone-the-front
    // shape, because the queue moves on the reported outcome and the
    // completion must survive the pop to be signalled where the handler
    // finishes or drops. The hook stays in the post: the handoff the drive
    // publishes below carries it to the handler's `llAdjustDamage`.
    let head_damage = match held.posted.front() {
        Some(PostRef::Damage(damage)) => Some((damage.kind, damage.done.clone())),
        _ => None,
    };
    // The running event's detect array, published for the frame to answer
    // the ten `llDetected*` pose and touch-surface reads from (Q494). The
    // pin reads it off the running event (`LSLSystemAPI.cs` 5198) and sets
    // that event when a handler starts (`RuntimeState.DoEvent` 468),
    // clearing it only when the script goes idle to wait for its next event
    // (`TransitionToWait`, 1518-1519) and at a reset and a restore — so
    // across a park and a resume the array a read answers belongs to the
    // event whose handler is in flight. The publication is therefore made
    // here — before the drive, where the head is still the queue's front and
    // the handler has not run — only for a drive that delivers a head:
    //
    //   * a drive with a handler in flight resumes it instead of reaching
    //     its delivery point (`drive_region_start` tests `isHandlerActive`
    //     at the top of every slice), so it publishes nothing and the array
    //     the parked event published stands across the park and the resume:
    //     a touch posted while a `touch_start` handler sleeps becomes this
    //     drive's head, but the resumed handler still reads the parked
    //     event's records, as the pin's `RunningEvent` does — the sleep's
    //     park goes through `TrackSleep` and the resume through
    //     `AddToRunQueue`, neither touching `RunningEvent`
    //     (`PhloxExecutionScheduler.cs` 1492-1496, 1588-1589);
    //   * an object head publishes the records the post carried, the array
    //     the pin's `ConvertDetectParams` stored on the posted event;
    //   * a sensor head publishes the records its sweep built (Q845), the
    //     array the pin's post rides into the posted event's `DetectVars`
    //     through the same `ConvertDetectParams`
    //     (`SensorRepeat.cs` 246 into `PhloxEngine.cs` 1784 and 1790 at Pin10);
    //   * a timer, remote-data and dataserver head publishes the empty
    //     array, and there the pin agrees: those three posts carry an empty
    //     detect array — `new DetectParams[0]` (`ScriptTimer.cs` 139-141,
    //     `Dataserver.cs` 238 and 256), `Array.Empty<DetectParams>()`
    //     (`XmlRequest.cs` 126 and 143) — so the pin's `GetDetect` answers
    //     `InvalidDetect()` on the out-of-range read (`LSLSystemAPI.cs`
    //     5196-5199), the record this arm publishes;
    //   * a **listen** head publishes the empty array too, and for a listen
    //     that is a divergence and not a match. The pin attaches
    //     `BotListenDetect(entry.HostID)` to a listen post
    //     (`PhloxListenManager.cs` 761): `null` while the host is not a
    //     presence and a one-record array carrying only `BotID` when it is
    //     (745-749), and a listen's host is its prim or, for `botListen`,
    //     the bot's avatar (542). `GetDetect` answers `InvalidDetect()` on
    //     a null array as well, so an ordinary prim listen agrees with this
    //     arm record for record; a `botListen` whose host is present does
    //     not — the pin answers `default(int)` 0 for `llDetectedTouchFace(0)`
    //     and `(0,0,0)` for `llDetectedTouchST(0)` and
    //     `llDetectedTouchUV(0)`, where this arm answers the invalid record's
    //     −1 and (−1,−1,0), and the other seven getters answer the same
    //     zeroes either way. It is recorded rather than carried because this
    //     seam takes no host id and the scripting crate holds no presence, so
    //     it cannot tell the two listen kinds apart, and the record's one set
    //     field has no reader here: `DetectRecord` carries sixteen fields and
    //     no bot id, and `iwDetectedBot` is a declaration at
    //     `slua-patch/ossl-builtins.txt` 49 with no binding behind it;
    //     closing it needs the production chat delivery, which is residual
    //     gap (5) in `docs/found/Q494.md`;
    //   * no head publishes nothing.
    //
    // The clone is bounded by the cap `post_object` checked before it
    // admitted the post (`POST_DETECT_RECORDS`), and the entry retires with
    // the session where `runtime.forget` runs.
    let mut wake_delivery = false;
    if let Some(head) = held.posted.front()
        // The engine's own flag the drive's delivery point tests: a handler
        // in flight means this drive resumes it and delivers no head.
        && !session_handler_active(&held.session)
    {
        // This drive delivers a head, so a minimum-delay wake's release of it
        // is this drive's to fold (Q844a): the mark is taken here and not at
        // the fold below, so a drive that resumes a handler in flight leaves
        // it for the drive that delivers.
        wake_delivery = std::mem::take(&mut held.wake_delivery);
        match head {
            PostRef::Object(object) => {
                runtime.publish_detect(SessionId::Item(item), object.detect.clone());
                // Q474's handoff goes with the array: a non-damage head's
                // running event is not `ON_DAMAGE`, and the pin's
                // `RunningEvent` is that event by the time a read happens,
                // so `llAdjustDamage` shouts.
                runtime.publish_damage(SessionId::Item(item), None);
            }
            PostRef::Damage(damage) => {
                // The damage posts carry no detect records yet (the
                // `llDetectedDamage` row lands them), so the array is the
                // empty one and the handoff is the whole publication: the
                // kind and the hook the handler's `llAdjustDamage` reads
                // where the pin reads `RunningEvent.EventType` and its
                // detect record's `AdjustDamage`
                // (`LSLSystemAPI.cs` 20143-20155).
                runtime.publish_detect(SessionId::Item(item), DetectVars::empty());
                runtime.publish_damage(
                    SessionId::Item(item),
                    Some(crate::runtime::DamageHandoff {
                        kind: damage.kind,
                        hook: damage.hook.clone(),
                    }),
                );
            }
            PostRef::Sensor(sensor) => {
                // A sweep publishes the records it built, not the empty array
                // (Q845): the pin's `SensorSweep` hands `detected.ToArray()` to
                // `PostScriptEvent` as the post's detect array
                // (`SensorRepeat.cs` 246 at Pin10) and
                // `PhloxEngine.PostScriptEvent` converts it into the posted
                // event's `DetectVars` (`PhloxEngine.cs` 1784 and 1790), which
                // is what `GetDetect` reads afterwards
                // (`LSLSystemAPI.cs` 5196-5199). A `no_sensor` post rides the
                // array `NoSensorDetect` built — empty for a scripted object's
                // own sweep, the bot's one record when a bot scripts it
                // (`SensorRepeat.cs` 253-256) — so the arm publishes the post's
                // own for both events and the empty one only for the kinds
                // whose post really carries none.
                runtime.publish_detect(SessionId::Item(item), sensor.detect.clone());
                runtime.publish_damage(SessionId::Item(item), None);
            }
            _ => {
                runtime.publish_detect(SessionId::Item(item), DetectVars::empty());
                runtime.publish_damage(SessionId::Item(item), None);
            }
        }
    }
    // The drive runs under the session's scene-call context (Q432c): a
    // scene call the drive's script makes is answered by the bridge the
    // region frame installed, for the part the session belongs to and the
    // item its script is held under — the map key the session was started
    // by (Q476), and the pin's `m_itemID` the remote-data bodies post
    // events to, which the bridge carries so a handler can name the script
    // that called (Q443). A restored session has no owner yet and runs
    // without one.
    // The queue-depth publication the frame's `llHTTPRequest` handler reads
    // for its pressure sleep (Q372): what the drive was handed less the head
    // the drive delivers — the pin's queue has taken the delivered event out
    // when its handler runs (`ProcessEventQueue` pops before dispatch), and a
    // post with no handler never queues at all (`PhloxExecutionScheduler.cs`
    // 1810-1813). The lane and URL events Ferroan keeps beside the posted
    // queue are in the pin's one queue, so a handler that posts one of those
    // and then requests reads a depth the pin would count higher; the
    // recording's pressure cases drive none between the post and the call,
    // and `docs/found/Q372.md` records the divergence.
    // The subscription mask the frame's grab path reads (Q859): the pin writes
    // it at every state change (`XMRInstBackend.cs` 609, `SetScriptEvents`
    // with the new state's flags) and reads it back off the part's aggregate
    // (`SceneObjectPart.cs` 5451-5465) without waiting on this thread, so the
    // thread publishes what the engine reads at the drive's start — the same
    // point and the same reason as the queue depth below. A state change inside
    // this drive is published where the pin makes it, at the change itself and
    // not at the next drive's start: the pin's mask moves on the engine thread
    // the instant `StateChange` runs and the scene thread reads it the instant
    // it asks, so waiting for the next publication would leave a script that
    // changes state and then goes idle holding the frame on the previous
    // state's word for as long as it stays idle. The `if drive.state_changed`
    // publication below is that point, and `run_delivery` makes the same one
    // for the delivery it drives.
    runtime.publish_subscription(
        SessionId::Item(item),
        session_subscription_mask(&held.session),
    );
    runtime.note_queue_depth(
        SessionId::Item(item),
        held.posted
            .len()
            .saturating_sub(usize::from(held.posted.front().is_some())),
    );
    // Q509b's event-boundary sample is not taken here. The pin folds it in
    // `StartEvent`, immediately before it runs the handler
    // (`PhloxExecutionScheduler.cs` 3138-3144 at Pin10 `7dbaf74dd6`, the call
    // commented `// Event boundary` at 3143), and `StartEvent`'s one call site
    // is the event queue's pop for a script whose run state is Waiting
    // (1847-1858). One reading per drive would fold what the pin leaves alone:
    // a sleep's wake, which resumes without starting, and a head this door
    // hands the drive while a handler is already in flight — the pin queued
    // that event because the script was Running or Sleeping (1866-1868) and
    // delivers it from `TransitionToWait`'s drain (1545), which samples
    // nothing. So the engine takes the sample at a handler start inside the
    // drive, where the pin's run state at the pop is the drive's own question,
    // and crosses it here (`ferroan_sample_memory_peak`).
    let drive_started = Instant::now();
    let continued = {
        let _context = drive_context(bridge, held.owner, SessionId::Item(item), Some(item));
        executor::region_continue(&mut held.session, clock, held.facts, held.posted.front())
    };
    // The floor fold's exemption for this drive (Q844a): a head the
    // minimum-delay wake released arms nothing for its handler start, as the
    // pin's `DeliverNextQueuedEvent` leaves the deadline at the wake's own
    // reading, and every other drive's starts arm as `StartEvent` does.
    let exempt = if wake_delivery {
        Exempt::First
    } else {
        Exempt::None
    };
    // The drive is the scheduler's timeslice, so its elapsed folds into the
    // session's decaying execution time as the pin's slice-end write does
    // (Q772, PhloxExecutionScheduler.cs 1467-1471); a faulted drive is the
    // pin's terminated slice, which that guard skips.
    if continued.is_ok() {
        runtime.note_drive(
            SessionId::Item(item),
            drive_started.elapsed().as_secs_f64() * 1000.0,
        );
    }
    match continued {
        Ok((mut state, drive)) => {
            state.paused = false;
            // The queue moves with the outcome the drive reported: a
            // delivered or dropped event leaves it, and a timer request
            // recorded during the drive took the queued timer with it, as
            // SetTimer's RemovePendingTimerEvent does.
            match state.head_outcome {
                HeadOutcome::Delivered | HeadOutcome::Dropped => {
                    held.posted.pop();
                }
                HeadOutcome::Replaced => {
                    held.posted.remove_timer();
                }
                HeadOutcome::Stays => {}
            }
            // The wake's release survives a head this drive skipped (Q844a).
            // The mark was taken before the drive ran, when the queue's front
            // was all the drive could see, and a head the state has no handler
            // for is not the wake's delivery: the pin's
            // `DeliverNextQueuedEvent` loops past a head `FindEventHandler`
            // finds no handler for and arms nothing until it starts one, so the
            // exemption belongs to the first handler that wake's delivery
            // starts and not to the head the drive was handed
            // (`PhloxExecutionScheduler.cs` 2196-2204 at Pin10
            // `7dbaf74dd6`; the admission's own discard of a handlerless event
            // is 1811-1813, and the pin never queues one). A drive that started
            // no handler spent nothing, so the mark goes back for the drive
            // that does — without it the request behind the drop armed the
            // floor with its own start and a request posted at the wake's
            // reading waited out a window the pin's `MinDelayHolds` does not
            // hold, which reads `Clock.Now < NextEventAllowedOn` and so is false
            // at the deadline (3157-3159).
            //
            // With the queue empty there is no head left for the mark and it
            // goes with the queues, as [`clear_session_queues`] retires it: the
            // pin's delivery loop returns on an empty queue and arms nothing
            // (2196-2198), so the next event's own start arms as `StartEvent`
            // does (3138-3147), and an orphan would exempt that start instead.
            if wake_delivery && drive.starts.is_empty() {
                held.wake_delivery = !held.posted.is_empty();
            }
            // The says went out while the handlers ran and the ran list
            // fills as events complete, so the says hand over first.
            hand_says(&mut held.sink, &state);
            // The clock reading this drive's hooks and schedules take: the
            // delivery's touch re-arm dates the next repeat from it, as the
            // pin's `ResetTouchInterval` reads `Clock.Now` at the dequeue
            // (PhloxExecutionScheduler.cs 1680).
            let now = runtime.now_ms();
            // The observation log's entries for this drive (Q272). The
            // pending entry comes first: an earlier drive delivered it and
            // its handler finished in this one, before this drive's head
            // could be delivered at all. A head that completed runs now; a
            // sliced one waits in `pending_post`, because the queue has
            // already moved on and its payload would be lost.
            let mut ran_from = 0usize;
            if let Some(pending) = held.pending_post.take() {
                if let Some(pos) = state
                    .ran
                    .iter()
                    .position(|ran| ran.0.object_event() == Some(pending.event))
                {
                    ran_from = pos + 1;
                    let mut entry = pending;
                    entry.outcome = PostedOutcome::Ran;
                    held.posted_log.push(entry);
                } else {
                    held.pending_post = Some(pending);
                }
            }
            // The damage completion comes first for the same reason (Q474):
            // an earlier drive delivered the head, its handler was sliced,
            // and this drive's ran list is where the pin's scheduler reports
            // the handler finished (`TransitionToWait`'s
            // `RunningEvent?.SignalCompleted()`,
            // `PhloxExecutionScheduler.cs` 1518). The ran-from offset takes
            // the resolved entry's place, so a head this same drive delivers
            // is matched against the entries after it and cannot ride the
            // pending one's completion.
            if let Some((kind, done)) = held.pending_damage.take() {
                if let Some(pos) = state
                    .ran
                    .iter()
                    .position(|ran| ran.0.damage_event() == Some(kind))
                {
                    ran_from = ran_from.max(pos + 1);
                    done();
                } else {
                    held.pending_damage = Some((kind, done));
                }
            }
            if let Some(head) = &head_object {
                let mut entry = PostedObjectEvent {
                    event: head.event,
                    outcome: PostedOutcome::Dropped,
                    detect: head.detect.clone(),
                    count: head.count(),
                    pos: head.pos,
                };
                match state.head_outcome {
                    HeadOutcome::Delivered => {
                        if head.event == ObjectEvent::Touch && held.touch.active {
                            // The delivery's touch hook, re-arm half (Q272):
                            // the pin runs `CheckAndResetTouchWait` when a
                            // queued event is dequeued (`TransitionToWait`,
                            // PhloxExecutionScheduler.cs 1526-1530), and for
                            // a `touch` whose sequence is open it re-arms the
                            // next repeat — the dequeued event is out of the
                            // queue by then, so `ResetTouchInterval`'s
                            // `IsEventQueued` guard reads the rest of it
                            // (1651-1662, 1671-1684). The post-side hook's
                            // arm is refused while a repeat waits, and this
                            // is the arm a busy script's next repeat rides
                            // once the queue drains.
                            reset_touch_interval(
                                host,
                                held.held_id,
                                &mut held.touch,
                                &mut held.posted,
                                now,
                            );
                        }
                        if state.ran[ran_from..]
                            .iter()
                            .any(|ran| ran.0.object_event() == Some(head.event))
                        {
                            entry.outcome = PostedOutcome::Ran;
                            held.posted_log.push(entry);
                        } else {
                            held.pending_post = Some(entry);
                        }
                    }
                    HeadOutcome::Dropped => {
                        held.posted_log.push(entry);
                        if head.event == ObjectEvent::Touch {
                            // The delivery's touch hook: a `touch` the
                            // state lost its handler for clears the
                            // sequence, as the pin's dequeue hook does
                            // (`CheckAndResetTouchWait`'s TOUCH case,
                            // PhloxExecutionScheduler.cs 1653-1658).
                            held.touch.active = false;
                            held.touch.detect = None;
                        }
                    }
                    HeadOutcome::Stays | HeadOutcome::Replaced => {}
                }
            }
            // The damage head's completion (Q474), the counterpart of the
            // observation entry above: the door's bounded wait counts the
            // handler's own completion (`PhloxEngine.cs` 1884-1888 — one
            // `AddCount` per post, one `Signal` per handler that finished or
            // whose post was dropped). A delivered head whose handler ran in
            // this drive signals now; a sliced one waits in
            // [`Self::pending_damage`] for the drive that finishes it; a
            // dropped one signals at once, as the pin's delivery signals the
            // drop (`PhloxExecutionScheduler.cs` 1811-1813's
            // `FindEventHandler` null).
            if let Some((kind, done)) = head_damage {
                match state.head_outcome {
                    HeadOutcome::Delivered => {
                        if state.ran[ran_from..]
                            .iter()
                            .any(|ran| ran.0.damage_event() == Some(kind))
                        {
                            if let Some(done) = done {
                                done();
                            }
                        } else if let Some(done) = done {
                            // The handler is sliced: the completion waits for
                            // the drive that finishes it. A `final_damage` post
                            // carries none — the pin waits on neither — and
                            // nothing waits for it.
                            held.pending_damage = Some((kind, done));
                        }
                    }
                    HeadOutcome::Dropped => {
                        if let Some(done) = done {
                            done();
                        }
                    }
                    HeadOutcome::Stays | HeadOutcome::Replaced => {}
                }
            }
            // The pin's OnStateChange clears the queues while the handler
            // runs (Q245): the cleared events' completions fire before the
            // triggering event's own, so the clear's drops hand over before
            // the drive's trace note, in the pin's completion order.
            // UnregisterFromNotifications takes the timer's wake off the
            // heap with the rest, and the report's carried flag re-arms it
            // for the state that has timer().
            if drive.state_changed {
                // The pin's `StateChange` writes the new state's flags to the
                // part at the change itself (`XMRInstBackend.cs` 609), and
                // `region_continue` moved `held.session` to that state in
                // place, so this is the word the pin's scene thread reads now
                // rather than at the next drive's start (Q859).
                runtime.publish_subscription(
                    SessionId::Item(item),
                    session_subscription_mask(&held.session),
                );
                let dropped = clear_session_queues(held);
                host.remove_timer(held.held_id);
                held.timer.armed = false;
                if !dropped.is_empty() {
                    (held.sink)(RegionNote::Ran(dropped));
                }
            }
            if state.reset {
                // The completions that ran before the reset hand over
                // first; the handler the reset destroyed completes with
                // nothing, as the pin's destroyed frame does. apply_reset
                // runs the scheduler half of ResetNow — the throttle, the
                // queue clear's drops, the sleep heap or the run queue — in
                // the pin's order, and the session goes where it left it.
                hand_ran(&mut held.sink, &state);
                sync_delay_from(&mut held.delay, &state, &drive, now, exempt);
                // The reset destroys a sliced damage handler too, and the
                // pin's `Reset` nulls `RunningEvent` without signalling it
                // (`RuntimeState.cs` 429) — the queue's own events are
                // signalled by the clear above, the running one's waiter is
                // not, and the door's bound takes it (Q474).
                held.pending_damage = None;
                apply_reset(held, host, runtime, item, now);
                held.state = state;
                return;
            }
            hand_ran(&mut held.sink, &state);
            // The drive's minimum event delay observations fold in (P4.10):
            // the floor the script left and the deadline its handler starts
            // armed. A state change's cleared queue handed over above.
            sync_delay_from(&mut held.delay, &state, &drive, now, exempt);
            let idle = state.finished;
            let sleep = state.sleep;
            let mut lane_fault: Option<String> = None;
            let mut handed = false;
            if state.lane_parked {
                // The drive stopped in a lane host call (P4.21): hand the
                // request it packed to the lane before the session goes
                // anywhere. A call the lane cannot take faults the session,
                // as a faulted drive leaves nothing held.
                match hand_parked_call(lane, &mut held.session, item) {
                    Ok(LanePark::Handed) => handed = true,
                    Ok(LanePark::Inline(Ok(outcome))) => {
                        // `LaneMode::Never` ran the body inline: store the
                        // answer so the next drive resumes the handler. The
                        // pin's inline path returns the result at once and
                        // carries no sleep.
                        let event = outcome
                            .event
                            .as_ref()
                            .map(|e| (e.key.as_slice(), e.data.as_slice()));
                        match executor::lane_answer(
                            &mut held.session,
                            outcome.value.kind(),
                            outcome.value.bytes(),
                            event,
                        ) {
                            Ok(()) => state.lane_parked = false,
                            Err(error) => lane_fault = Some(error.to_string()),
                        }
                    }
                    Ok(LanePark::Inline(Err(fault))) | Err(fault) => {
                        lane_fault = Some(fault.message);
                    }
                }
            }
            if let Some(message) = lane_fault {
                host.forget(held_id);
                if let Some(mut gone) = started.remove(&item) {
                    // The faulted session's damage waiters go with it (Q474):
                    // the pin signals the events of a script that is not
                    // here and a terminated script's running event
                    // (`PhloxExecutionScheduler.cs` 1751-1752, 3454).
                    signal_damage_waiters(&mut gone);
                    (gone.sink)(RegionNote::Fault(message));
                }
                // The session is gone, so its run-time mark is retired
                // with it (Q510): the frame answers no call for a mark
                // that outlived its session.
                runtime.forget(SessionId::Item(item));
                lane.forget(item);
                return;
            }
            // The pin's FindEventHandler re-arms the carried timer when the
            // state change's state_entry is delivered and the new state has
            // timer() (Q245): the wake the change took off the heap comes
            // back, armed at this drive's clock reading with the interval
            // the timer row keeps. A state with no timer() leaves it
            // removed, as the recording's "timers dropped" reads.
            if state.timer_carried && held.timer.interval_ms > 0 && !held.timer.armed {
                arm_timer(&mut held.timer, host, held_id, &mut held.posted, now);
            }
            // The timer request applies after the drive, as the pin's
            // SetTimer runs on the scheduler's state, and a parked
            // session's request arms too: its event waits in the posted
            // queue until the answer resumes the session (P4.21), and the
            // fired wake does not make a lane-held session runnable.
            apply_timer_request(
                &mut held.timer,
                host,
                held_id,
                &mut held.posted,
                state.timer_request,
                head_timer && state.head_outcome == HeadOutcome::Delivered,
                now,
            );
            if handed {
                // The lane owns the session until the answer resumes it:
                // off the run queue and the plain sleeps, as
                // `schedule_held`'s park branch keeps it, and the armed
                // timer wake stays with it — the pin's heap keeps a parked
                // script's timer, and its event waits in the posted queue
                // until the answer resumes the drive (P4.21). The answer's
                // apply puts the session back.
                host.settle(held_id);
                held.state = state;
                return;
            }
            schedule_held(
                host,
                held_id,
                false,
                &state,
                now,
                !held.posted.is_empty(),
                None,
            );
            held.state = state;
            // The pin's drain runs right behind a drive that left the
            // script idle with nothing to sleep on (Q244): the window's
            // held events come out at the same instant, and TB258's exempt
            // start belongs to that delivery. A drive that left work, a
            // sleep or a lane hold drains on its next one.
            if idle && sleep <= 0.0 {
                drain_held(lane, started, host, account, bridge, item, runtime);
            }
        }
        Err(fault) => {
            close_faulted(lane, started, host, bridge, runtime, item, fault);
        }
    }
}

/// The item a sleep-heap id belongs to, the lookup every wake-side path
/// starts from: a stale id — a session that faulted or was removed while
/// its wake was on the heap — reads `None` and the wake is consumed with
/// nothing delivered.
fn find_item_by_held_id(started: &HashMap<Uuid, RegionHeld>, held_id: u64) -> Option<Uuid> {
    started
        .iter()
        .find(|(_, held)| held.held_id == held_id)
        .map(|(item, _)| *item)
}

/// Close a session a drive faulted or the engine refused (P4.10): the id
/// leaves the lists, the says the drive made before the fault hand over, a
/// kill reports itself as the pin's shout then [`RegionNote::Killed`]
/// (Q336), and the lane drops what the session no longer owns. A fault that
/// is not a kill takes the session with it and retires its run-time mark
/// (Q510); a kill keeps the session, as the pin's `TerminateWithError` keeps
/// the interpreter in `m_AllScripts` (`PhloxExecutionScheduler.cs`
/// 3452-3478) — see the decision recorded at [`RegionHeld::terminated`], and
/// with it the service bodies the kept session still answers from (Q799). A
/// faulted start leaves nothing held either way, and every delivery path
/// faults the same way.
///
/// `bridge` rides along for the kill's one frame call — the item's stored
/// Running flag written off (`PhloxExecutionScheduler.cs` 3463, Q878) — and is
/// optional for the reason [`reset_held`] takes it optionally: a thread with no
/// bridge installed has no frame to write to, exactly as the pin's
/// `m_Engine.SetItemRunningFlag` meeting a null scene does.
fn close_faulted(
    lane: &mut Lane,
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    bridge: Option<&Arc<dyn SceneBridge>>,
    runtime: &SharedRuntime,
    item: Uuid,
    fault: executor::RegionFault,
) {
    let Some(mut gone) = started.remove(&item) else {
        return;
    };
    // The killed or faulted session's damage waiters go with it (Q474): the
    // pin signals the events of a script that is not here and a terminated
    // script's running event (`PhloxExecutionScheduler.cs` 1751-1752,
    // 3454), so the door's waiter is never left counting a handler that
    // cannot finish.
    signal_damage_waiters(&mut gone);
    host.forget(gone.held_id);
    if !fault.says.is_empty() {
        (gone.sink)(RegionNote::Says(fault.says));
    }
    if fault.killed {
        // The pin's order: the script's own says ran first, then
        // TerminateWithError's shout on DEBUG_CHANNEL, and the script is
        // stopped with the engine's message (Q336).
        let message = fault.error.to_string();
        (gone.sink)(RegionNote::Says(vec![kill_shout(gone.asset, &message)]));
        (gone.sink)(RegionNote::Killed {
            message: message.clone(),
        });
        // `TerminateWithError`'s own three writes (3455-3461): the run state
        // goes to `Killed`, the flag goes off and the reason stands, with
        // the interpreter left in `m_AllScripts` so `IsTerminated` answers
        // and a reset — the SL wiki's crash monitor's route — starts the
        // script again. The session keeps its run-time mark for that reset:
        // `apply_reset` restarts the mark when it runs, and retiring it here
        // would leave a restarted script answering no run time. The session
        // counts in the same bound as every loaded script, and the drive
        // guard takes nothing while the reason stands.
        gone.general_enable = false;
        gone.terminated = Some(message);
        // `TerminateWithError` 3463, Q878 (P4.G12.12a1): the item's stored
        // Running flag goes off with the session's, the way `llSetScriptState`
        // and the viewer's checkbox take it off, so the row the region saves
        // and the checkbox the viewer shows both say stopped and not running.
        // The pin's own comment at 3457-3459 names the harm: the flag cannot
        // carry the killed state across a restart, because the region database
        // never stores it, so the row has to be written here or the next start
        // finds a checkbox that says running. It is the fourth of the method's
        // writes and the third the pin makes on the session's behalf, after
        // `GeneralEnable` (3460) and `TerminatedReason` (3461) and ahead of
        // `ScriptChanged` (3469) — the order this is in, the shout having
        // already gone out above as Q336 settled.
        //
        // `gone.local` is the pin's `script.HostLocalId`, and `None` is a
        // session with no part, which the pin meets as its null part and leaves
        // alone (`PhloxEngine.cs` 1002, 1004). The write is the frame's, on the
        // thread that owns the row (D39), and the wait is what makes it a fact
        // before the save the kill's `ScriptChanged` asks for.
        if let Some(bridge) = bridge {
            bridge.set_item_running(gone.local, item, false);
        }
        started.insert(item, gone);
        // Q509a: the fault left the session held with its reason standing and
        // its flag off, which is the pair `llResetOtherScript`'s gate reads —
        // the SL wiki's crash-monitor restart, which `llSetScriptState` cannot
        // perform (`LSLSystemAPI.cs` 2846-2851, `StoppedScriptResetTests.cs`
        // 234-253). The mark is kept above for the same reason, and so is this.
        publish_lifecycle(started, runtime, item);
        // The lane keeps the session's service bodies with it (Q799), because
        // the session is kept: the pin's `TerminateWithError`
        // (`PhloxExecutionScheduler.cs` 3452-3478) leaves the interpreter in
        // `m_AllScripts` and its `LSLSystemAPI` in `m_Apis`, and the reset that
        // starts the killed script again (861-867) finds the same per-script
        // object answering its calls. Retiring the bodies here would fault
        // every one of them after the restart, and nothing re-seats them.
        lane.forget_calls(item);
    } else {
        // The faulted session is gone, so its run-time mark is retired with
        // it (Q510), as the pin's stopped script keeps no run time to answer.
        runtime.forget(SessionId::Item(item));
        (gone.sink)(RegionNote::Fault(fault.error.to_string()));
        lane.forget(item);
    }
}

/// Fold one drive's minimum event delay observations into the session's
/// [`DelayState`] (P4.10), as the pin's scheduler keeps its state across
/// the drives: the floor the script left, the deadline its handler starts
/// armed, the trace's lines and a state change's cleared window.
fn sync_delay(delay: &mut DelayState, state: &RegionStart, drive: &RegionDrive, now: u64) {
    sync_delay_from(delay, state, drive, now, Exempt::None);
}

/// Which of a drive's handler starts a minimum-delay delivery exempts from
/// arming the floor.
///
/// The pin's `DeliverNextQueuedEvent` — the one delivery its
/// `CheckSleepingScripts` MinDelay case makes — runs the event's handler
/// through `DoEvent` and not `StartEvent`, so `ArmMinDelay` never runs for
/// it and the deadline stays where the last handler start left it
/// (`PhloxExecutionScheduler.cs` 2189-2216 and 3138-3147 at Pin10
/// `7dbaf74dd6`; TB258 and [D237](../../../docs/DECISIONS.md)). Every other
/// delivery the pin makes arms: `StartEvent` from `ProcessEventQueue`'s idle
/// branch, and `TransitionToWait`'s drain of the queue behind it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Exempt {
    /// Every start arms, as `StartEvent` and the drain do.
    None,
    /// The first start carrying this ran code arms nothing; the rest arm.
    /// The window's delivery names its own event, so a drive that also
    /// completes another start arms for that one.
    Code(i32),
    /// The first start of the drive arms nothing whatever its code; the rest
    /// arm. The posted queue's head is the wake's release the same way the
    /// window's is, and a head carries no ran code the drive reports before
    /// it delivers — the queue's kinds and the ran vocabulary are not one
    /// list — so the mark is on the start's position and not its name.
    First,
}

/// [`sync_delay`] for a delivery, where the pin's `DeliverNextQueuedEvent`
/// runs the event's handler without arming the floor (TB258): `exempt` is
/// the delivery's exemption, and the start or starts it names arm nothing.
/// Every other start in the drive arms as `ArmMinDelay` does.
fn sync_delay_from(
    delay: &mut DelayState,
    state: &RegionStart,
    drive: &RegionDrive,
    now: u64,
    exempt: Exempt,
) {
    delay.floor_ms = drive.min_delay_ms;
    let mut exempted = false;
    for &(code, floor) in &drive.starts {
        let skip = match exempt {
            Exempt::None => false,
            Exempt::Code(wanted) => wanted == code && !exempted,
            Exempt::First => !exempted,
        };
        if skip {
            exempted = true;
            continue;
        }
        if floor > 0 {
            delay.next_allowed_on = now.saturating_add(floor);
        }
    }
    // A cleared floor leaves no deadline to hold the next start (the pin's
    // `SetMinEventDelay` at 0 stores 0, and the hold check reads the
    // positive floor first).
    if delay.floor_ms == 0 {
        delay.next_allowed_on = 0;
    }
    // The trace keeps the drive's completions that ran, honest names and
    // all: the pin's tap records what the engine reports it ran. The dropped
    // completions (Q245) hand over on their own `RegionNote::Ran` notes and
    // stay out of this trace, as the ran-only log always was.
    for &(event, ran) in &state.ran {
        if ran {
            delay.trace(event);
        }
    }
    // The pin's `StateChangePrep` clears the queued events but not the floor
    // or its deadline (`PhloxExecutionScheduler.cs` at Pin10
    // `7dbaf74dd6`): a state change takes the held events with it. The clear
    // itself — and the drops it hands over — runs at each drive site before
    // the completions hand over, so the trace keeps the pin's order; this
    // only folds the floor and deadline.
}

/// The test-only injection seam's thread half (Q630a): write the held
/// session `item`'s engine sleep without the host-glue mark, between this
/// command and the next. The command loop runs only between execute calls,
/// so no drive is in flight here; the sleep stands until the next drive
/// that does not clear it first — the posted-event entry — meets it at the
/// top of its first slice, where the drive's discrimination drops it as
/// the engine's and never reports or serves it as the script's own park.
/// An item the thread does not hold is an error, as every held-session
/// command's is.
fn inject_unmarked_sleep(
    started: &mut HashMap<Uuid, RegionHeld>,
    item: Uuid,
    seconds: f32,
) -> Result<(), ScheduleError> {
    let Some(held) = started.get_mut(&item) else {
        return Err(ScheduleError::Engine(
            "the item is not held on the script thread".to_owned(),
        ));
    };
    executor::region_inject_unmarked_sleep(&held.session, seconds).map_err(from_exec)
}

/// Deliver one held event through the session's own post entry (P4.10):
/// the pin's `StartEvent` for a queued event, with the floor exempted when
/// the wake's delivery runs it (TB258). The event leaves the window before
/// this call — [`drain_held`] and [`min_delay_wake`] popped it — so a fault
/// here closes the session with the event gone, as the pin's faulted start
/// does. Returns whether the delivery ran to the session's end: the caller
/// drains the rest of the window at the same instant when it did.
///
/// **A damage head never arrives at this function**, and the two damage lines
/// inside its `match` are not there for one. `kind` comes only from `pop_deliverable`,
/// which pops the minimum-delay heap; `RegionEvent` carries `TouchStart` and
/// `Changed(i32)` and nothing else; and that heap's three writers are
/// `post_region_event`'s pushes of a `RegionEvent`'s own kind and arg. Q474's
/// damage posts take the other queue — `Command::PostDamage` pushes them onto
/// `RegionHeld::posted`, and `drive_held` publishes the handoff and pops that
/// head — so no path hands this function a `SessionPost::Damage`.
///
/// The three Q474 lines inside it are still needed, and each acts on session
/// state an *earlier* drive can have left and this function can still meet. The
/// handoff clear at the top is the first: a session that ran an `on_damage` head
/// through `drive_held` still holds that head's handoff, and the delivered
/// handler's `llAdjustDamage` would read the stale kind and answer success where
/// the pin shouts. The reset branch drops `pending_damage`, which a sliced
/// damage handler set and only `drive_held`'s ran-list resolution clears. The
/// lane-fault path signals every completion the session still holds, queued or
/// pending. The last two mirror the pin — a reset nulls `RunningEvent` without
/// signalling it (`RuntimeState.cs` 429) and a termination signals a script's
/// running event with the rest (`PhloxExecutionScheduler.cs` 3454) — and
/// dropping either would leave the door's counter waiting on a handler that
/// cannot finish, which is the 500 ms bound they exist to avoid.
/// `docs/found/Q474.md` carries the measurement.
///
/// `start_event` is the pin's distinction between the two handler-start
/// deliveries this function makes (Q509b), and its three callers are the three
/// ways a post reaches a handler here. [`post_region_event`]'s deliver arm
/// passes `true`: the session was idle and outside its floor, so the pin's
/// `ProcessEventQueue` pops the event against `Waiting` and reaches
/// `StartEvent`, the one place it folds the profiler peak (3138-3147 at Pin10
/// `7dbaf74dd6`). [`drain_held`] and [`min_delay_wake`] pass `false`: every
/// event they deliver came out of [`RegionHeld`]'s held window, which is the
/// pin's `EventQueue` and is fed only by its `QueueEvent` branches — a session
/// that was running or sleeping (1866-1868), or one inside its minimum-delay
/// floor — and both drains call `DoEvent`, which folds nothing
/// (`TransitionToWait` 1542-1545, `DeliverNextQueuedEvent` 2203-2204). The
/// window is the reason a drain that begins a drive of its own is still a
/// drain: by the time it runs, the session holds no handler in flight, and
/// reading the pin's `Waiting` off that alone folds a peak the pin leaves where
/// the last `StartEvent` left it.
#[allow(clippy::too_many_arguments)]
fn run_delivery(
    lane: &mut Lane,
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    account: &ScriptAccount,
    bridge: Option<&Arc<dyn SceneBridge>>,
    item: Uuid,
    kind: i32,
    arg: i32,
    exempt: Exempt,
    start_event: bool,
    runtime: &SharedRuntime,
) -> bool {
    let Some(held_id) = started.get(&item).map(|held| held.held_id) else {
        return false;
    };
    let clock = RegionClock {
        sim_fps: account.region_fps(),
        time_dilation: account.region_time_dilation(),
    };
    let Some(held) = started.get_mut(&item) else {
        return false;
    };
    // Q474: every delivery here starts a fresh handler, so the session's
    // damage handoff is cleared before the drive rather than left standing
    // from the last one. The pin's `RunningEvent` is the event being run, and
    // the only events that reach this function are the two
    // [`RegionEvent`] variants — `TouchStart` and `Changed`
    // (`LSLSystemAPI.cs` 20143-20147: `llAdjustDamage` shouts unless
    // `RunningEvent.EventType` is `ON_DAMAGE`). A session that ran an
    // `on_damage` head through `drive_held` still holds that head's handoff,
    // because `drive_held` publishes one per posted head and nothing clears it
    // when the handler finishes; without this line the delivered handler's
    // `llAdjustDamage` reads the stale handoff, finds `OnDamage`, and answers
    // success where the pin shouts.
    //
    // `drive_held` needs no such line for the same reason it needs none for
    // the detect array: its three arms publish on every head, and the two
    // cases it skips — a resumed handler, whose handoff is the one that
    // started it, and a drive with no head and no handler, which runs no
    // script — leave a handoff that is either correct or unread.
    runtime.publish_damage(SessionId::Item(item), None);
    // The drive runs under the session's scene-call context (Q432c), as
    // `drive_held`'s does: a scene call the delivered handler makes is
    // answered by the region frame's bridge for this session's part.
    // Q509b's event-boundary sample is taken inside the drive, at the handler
    // start, as `drive_held`'s comment records: the delivered event's handler
    // has not run yet when the engine folds the reading. `region_post` makes
    // the posted event this drive's work, and `start_event` says which of the
    // pin's two deliveries that is: this function's own doc names the three
    // callers and the queue each one drains.
    let drive_started = Instant::now();
    let posted = {
        let _context = drive_context(bridge, held.owner, SessionId::Item(item), Some(item));
        executor::region_post(&mut held.session, kind, arg, clock, held.facts, start_event)
    };
    // The delivered event runs in a timeslice as the pin's scheduler runs
    // it, so its elapsed folds into the session's decaying execution time
    // (Q772, PhloxExecutionScheduler.cs 1467-1471); a faulted delivery is
    // the pin's terminated slice, which that guard skips.
    if posted.is_ok() {
        runtime.note_drive(
            SessionId::Item(item),
            drive_started.elapsed().as_secs_f64() * 1000.0,
        );
    }
    match posted {
        Ok((mut state, drive)) => {
            state.paused = false;
            hand_says(&mut held.sink, &state);
            let now = runtime.now_ms();
            // The state change's clear and the reset's scheduler half, as
            // `drive_held` runs them (Q245): a touch or changed handler may
            // change state or reset, and the cleared queues' drops hand over
            // before the drive's completions, in the pin's order.
            if drive.state_changed {
                // The same point as `drive_held`'s (Q859): `XMRInstBackend.cs`
                // 609 writes the new state's flags at the change, and
                // `region_post` moved `held.session` there in place, so the
                // frame reads the new word and not the event's own state's.
                runtime.publish_subscription(
                    SessionId::Item(item),
                    session_subscription_mask(&held.session),
                );
                let dropped = clear_session_queues(held);
                host.remove_timer(held.held_id);
                held.timer.armed = false;
                if !dropped.is_empty() {
                    (held.sink)(RegionNote::Ran(dropped));
                }
            }
            if state.reset {
                // The delivery did not run to the session's end: the reset
                // destroyed its handler and `apply_reset` put the session
                // back for its fresh `state_entry`, so the drain stops here.
                hand_ran(&mut held.sink, &state);
                sync_delay_from(&mut held.delay, &state, &drive, now, exempt);
                // As `drive_held`'s reset branch (Q474): a reset drops the
                // pending damage completion without signalling it, the pin
                // nulling `RunningEvent` without a signal
                // (`RuntimeState.cs` 429).
                held.pending_damage = None;
                apply_reset(held, host, runtime, item, now);
                held.state = state;
                return false;
            }
            hand_ran(&mut held.sink, &state);
            sync_delay_from(&mut held.delay, &state, &drive, now, exempt);
            let idle = state.finished;
            let sleep = state.sleep;
            let mut lane_fault: Option<String> = None;
            let mut handed = false;
            if state.lane_parked {
                // The delivery stopped in a lane host call (P4.21): hand the
                // request it packed to the lane, as `drive_held` does.
                match hand_parked_call(lane, &mut held.session, item) {
                    Ok(LanePark::Handed) => handed = true,
                    Ok(LanePark::Inline(Ok(outcome))) => {
                        let event = outcome
                            .event
                            .as_ref()
                            .map(|e| (e.key.as_slice(), e.data.as_slice()));
                        match executor::lane_answer(
                            &mut held.session,
                            outcome.value.kind(),
                            outcome.value.bytes(),
                            event,
                        ) {
                            Ok(()) => state.lane_parked = false,
                            Err(error) => lane_fault = Some(error.to_string()),
                        }
                    }
                    Ok(LanePark::Inline(Err(fault))) | Err(fault) => {
                        lane_fault = Some(fault.message);
                    }
                }
            }
            if let Some(message) = lane_fault {
                host.forget(held_id);
                if let Some(mut gone) = started.remove(&item) {
                    // As `drive_held`'s lane-fault path (Q474).
                    signal_damage_waiters(&mut gone);
                    (gone.sink)(RegionNote::Fault(message));
                }
                // The session is gone, so its run-time mark is retired
                // with it (Q510), as `drive_held`'s lane-fault path does.
                runtime.forget(SessionId::Item(item));
                lane.forget(item);
                return false;
            }
            // The carried timer re-arms for the state that has timer(), as
            // `drive_held` does (Q245); the request applies after.
            if state.timer_carried && held.timer.interval_ms > 0 && !held.timer.armed {
                arm_timer(&mut held.timer, host, held_id, &mut held.posted, now);
            }
            // The timer request applies after the drive, as in
            // `drive_held`: this drive delivered the event it was handed,
            // not the posted queue's head, so no head timer moved.
            apply_timer_request(
                &mut held.timer,
                host,
                held_id,
                &mut held.posted,
                state.timer_request,
                false,
                now,
            );
            if handed {
                host.settle(held_id);
                held.state = state;
                return false;
            }
            held.state = state;
            // A posted queue still holding an event makes the session
            // runnable for its own head drive (P4.6), even when the
            // delivery itself ran to the end: the two queues deliver
            // independently, and the head's drive re-runs this session's
            // drain gate.
            let queued = !held.posted.is_empty();
            if sleep > 0.0 || !idle || queued {
                schedule_held(
                    host,
                    held_id,
                    false,
                    &held.state,
                    runtime.now_ms(),
                    queued,
                    None,
                );
            }
            idle && sleep <= 0.0
        }
        Err(fault) => {
            close_faulted(lane, started, host, bridge, runtime, item, fault);
            false
        }
    }
}

/// The window's drain (P4.10): the pin's `TransitionToWait` queued-start
/// loop (`PhloxExecutionScheduler.cs` 1516-1562 at Pin10 `7dbaf74dd6`) —
/// take the held events in post order, drop the handlerless ones, hold
/// behind the floor with the wake armed, and deliver the rest through
/// [`run_delivery`] while the session runs to its end. The loop stops when
/// a delivery left the session runnable, sleeping or lane-held: the rest
/// of the window waits for its next drive, as the pin's drain does.
#[allow(clippy::too_many_arguments)]
fn drain_held(
    lane: &mut Lane,
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    account: &ScriptAccount,
    bridge: Option<&Arc<dyn SceneBridge>>,
    item: Uuid,
    runtime: &SharedRuntime,
) {
    let Some(held_id) = started.get(&item).map(|held| held.held_id) else {
        return;
    };
    loop {
        let now = runtime.now_ms();
        let event = {
            let Some(held) = started.get_mut(&item) else {
                return;
            };
            if held.paused {
                return;
            }
            let Some(front) = held.delay.held.peek() else {
                return;
            };
            match executor::region_handles(&held.session, front.0) {
                Ok(true) => {}
                // The pin's drop: an event whose handler the state does not
                // carry never runs (FindEventHandler, 1810-1812), and a
                // handler removed after the queueing leaves here.
                Ok(false) => {
                    held.delay.held.pop();
                    continue;
                }
                // The engine refuses the query: the session stays held and
                // the drain waits for its next drive, as a refused drive's
                // wake does.
                Err(_) => return,
            }
            if held.delay.holds(now) {
                // The pin puts the event back at the front and goes idle
                // with the wake armed (`InsertFirst` 1536-1543,
                // `ArmMinDelay` 3162-3167 at Pin10 `7dbaf74dd6`): a wake
                // already on the heap is left alone, `TrackMinDelayWake`'s
                // once-guard reading.
                if !host.min_delay_armed(held_id) {
                    let ready = held.delay.next_allowed_on;
                    if host.sleep(held_id, ready, Wake::MinDelay).is_err() {
                        // The heap refused the wake: the session goes on
                        // the run queue and retries on its drive, as a
                        // refused plain sleep does.
                        let _ = host.enqueue(held_id);
                    }
                }
                return;
            }
            match held.delay.held.pop() {
                Some(event) => event,
                None => return,
            }
        };
        // The window's own drain: every event in it was `QueueEvent`'d against
        // a session that was not idle, and the pin's `TransitionToWait` delivers
        // one through `DoEvent` with no sample (Q509b).
        if !run_delivery(
            lane,
            started,
            host,
            account,
            bridge,
            item,
            event.0,
            event.1,
            Exempt::None,
            false,
            runtime,
        ) {
            return;
        }
    }
}

/// The fired minimum-delay wake's delivery (P4.10): the pin's
/// `CheckSleepingScripts` MinDelay case (`PhloxExecutionScheduler.cs`
/// 1598-1608 at Pin10 `7dbaf74dd6`) — the entry is already consumed with
/// the heap's removal (1577-1579), the script delivers its next held event
/// when it is idle and holds events, and the rest drains behind it. A
/// stale wake — the session woke on its own first, or a state change
/// emptied the window — is consumed with nothing delivered.
#[allow(clippy::too_many_arguments)]
fn min_delay_wake(
    lane: &mut Lane,
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    account: &ScriptAccount,
    bridge: Option<&Arc<dyn SceneBridge>>,
    held_id: u64,
    runtime: &SharedRuntime,
) {
    let Some(item) = find_item_by_held_id(started, held_id) else {
        return;
    };
    let holds = started
        .get(&item)
        .is_some_and(|held| held.state.finished && !held.delay.held.is_empty());
    // Whether this wake delivered the window's own event. The pin's one
    // queue makes the two deliveries below one and `DeliverNextQueuedEvent`
    // runs a single event, so a wake that delivered from the window leaves
    // whatever else waits to the transition behind it — which arms, as
    // `TransitionToWait`'s drain does — and a wake whose window was empty
    // leaves the posted queue's head to the nudge, and that head is the
    // release the mark below is for.
    let mut window_delivered = false;
    if holds && let Some((kind, arg)) = pop_deliverable(started, &item) {
        // The wake's delivery runs the event without arming the floor —
        // the pin's TB258: `DeliverNextQueuedEvent` goes through
        // `DoEvent`, not `StartEvent` (2189-2216) — so a window holding
        // two or more events releases the second at the same instant as
        // the first ([D237](../../../docs/DECISIONS.md)). That same
        // `DoEvent` is why `start_event` is false here (Q509b): the event was
        // queued against the floor, and the drain that delivers it folds no
        // peak, nor does the window's drain behind it.
        if run_delivery(
            lane,
            started,
            host,
            account,
            bridge,
            item,
            kind,
            arg,
            Exempt::Code(kind),
            false,
            runtime,
        ) {
            window_delivered = true;
            drain_held(lane, started, host, account, bridge, item, runtime);
        }
    }
    // The pin's single queue would deliver a listen or timer event waiting
    // here too — `DeliverNextQueuedEvent` takes the queue's front whatever
    // kind it is — but the region's posted queue is Ferroan's own (P4.6),
    // and a post that arrived inside the window had its pending mark ride
    // the MinDelay entry the heap just consumed. A wake that left an
    // idle session's posted queue non-empty nudges it runnable, and the
    // next drive's head delivers the event.
    //
    // That drive is the wake's delivery for the floor's sake too (Q844a):
    // the head it releases is the pin's `DeliverNextQueuedEvent` event, so
    // the mark says the drive arms nothing for it and the deadline stays at
    // the wake's own reading. Without it the next post arriving at that same
    // reading met a deadline a window later and waited it out, where the
    // pin's `MinDelayHolds` reads false at `now == NextEventAllowedOn`
    // (3157-3159) and its `ProcessEventQueue` starts the post at once
    // (1846-1857) — the review's second finding, and the reason the drive's
    // hold check and this mark are one rule seen from two queues.
    if let Some(held) = started.get_mut(&item)
        && held.state.finished
        && !held.paused
        && !held.posted.is_empty()
        && !host.asleep(held_id)
        && !host.running.contains(&held_id)
    {
        if !window_delivered {
            held.wake_delivery = true;
        }
        let _ = host.enqueue(held_id);
    }
}

/// Pop the window's next event the state still handles, dropping the
/// handlerless ones as the pin's delivery loop does (FindEventHandler's
/// drop, 1810-1812). `None` when the window is empty or the engine
/// refuses the query; the session stays held either way.
fn pop_deliverable(started: &mut HashMap<Uuid, RegionHeld>, item: &Uuid) -> Option<(i32, i32)> {
    let held = started.get_mut(item)?;
    loop {
        let (kind, arg) = held.delay.held.pop()?;
        match executor::region_handles(&held.session, kind) {
            Ok(true) => return Some((kind, arg)),
            Ok(false) => continue,
            Err(_) => return None,
        }
    }
}

/// One event the region posts to a held session (P4.10): the pin's
/// `ProcessEventQueue` delivery decision (`PhloxExecutionScheduler.cs`
/// 1760-1868 at Pin10 `7dbaf74dd6`) runs here, on the script thread —
/// a paused parcel drops the stimulus, a handlerless event is dropped, a
/// full queue drops it with the queue's readout, a busy or sleeping
/// session queues it, an idle session inside its floor's window queues it
/// and arms the heap wake once, and an idle session outside the window
/// delivers it now and drains the rest of the window behind it.
#[allow(clippy::too_many_arguments)]
fn post_region_event(
    lane: &mut Lane,
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    account: &ScriptAccount,
    bridge: Option<&Arc<dyn SceneBridge>>,
    item: Uuid,
    event: RegionEvent,
    runtime: &SharedRuntime,
) -> Result<(), ScheduleError> {
    let Some(held_id) = started.get(&item).map(|held| held.held_id) else {
        return Err(ScheduleError::Engine(
            "the item is not held on the script thread".to_owned(),
        ));
    };
    let now = runtime.now_ms();
    let deliver = {
        let Some(held) = started.get_mut(&item) else {
            return Ok(());
        };
        // The pin drops a paused parcel's stimuli (`!Enabled`,
        // 1801-1805): the post is refused, not queued. `Enabled` is the
        // owner's flag conjoined with the parcel rule (`RuntimeState.cs`
        // 351), so a script the owner stopped and one the engine ended are
        // refused by the same guard (Q799): `TerminateWithError` turns the
        // flag off (3460) and `ApplyEnableDisable`'s stop arm turns it
        // off (2061-2073), and neither script takes a stimulus until a start
        // or a reset puts it back.
        if held.paused || !held.general_enable {
            return Ok(());
        }
        // The pin's handler lookup runs before every branch
        // (FindEventHandler, 1810-1812): an event with no handler in the
        // state is dropped, not queued.
        match executor::region_handles(&held.session, event.kind()) {
            Ok(true) => {}
            Ok(false) => return Ok(()),
            Err(error) => return Err(from_exec(error)),
        }
        // The pin's flood pre-check (1820-1833): a full queue drops the
        // post, and the queue reports the drop with its own readout.
        if !held.delay.held.admits() {
            let _ = held.delay.held.push(event.kind(), event.arg());
            return Ok(());
        }
        let idle = held.state.finished;
        if !idle {
            // A running or sleeping session queues the event; its next
            // idle drive delivers it (the pin's else branch,
            // 1862-1864).
            held.delay.held.push(event.kind(), event.arg());
            return Ok(());
        }
        if held.delay.holds(now) {
            // The idle session inside its floor's window queues the event
            // and arms the heap wake once (1846-1857), as the pin's floor
            // branch does.
            held.delay.held.push(event.kind(), event.arg());
            if !host.min_delay_armed(held_id)
                && host
                    .sleep(held_id, held.delay.next_allowed_on, Wake::MinDelay)
                    .is_err()
            {
                let _ = host.enqueue(held_id);
            }
            return Ok(());
        }
        // The idle session outside the window delivers now (StartEvent,
        // 3138-3152), arming the floor at the start.
        true
    };
    // `deliver` is the pin's own `StartEvent` arm, so this delivery is the one
    // of the three that folds the peak (Q509b); the window's drain behind it is
    // the `TransitionToWait` drain and folds nothing, as the two arguments say.
    if deliver
        && run_delivery(
            lane,
            started,
            host,
            account,
            bridge,
            item,
            event.kind(),
            event.arg(),
            Exempt::None,
            true,
            runtime,
        )
    {
        drain_held(lane, started, host, account, bridge, item, runtime);
    }
    Ok(())
}

/// The [`RegionDelay`] readout of one held session (P4.10).
fn region_delay_state(
    started: &HashMap<Uuid, RegionHeld>,
    host: &Host,
    item: Uuid,
) -> Option<RegionDelay> {
    let held = started.get(&item)?;
    Some(RegionDelay {
        floor_ms: held.delay.floor_ms,
        next_allowed_on: held.delay.next_allowed_on,
        held: held.delay.held.events(),
        wakes: host.min_delay_count(held.held_id),
        events: held
            .delay
            .events
            .iter()
            .map(|&(event, ran)| (event.to_string(), ran))
            .collect(),
        events_dropped: held.delay.events_dropped,
        waiting: held.state.finished
            && !held.paused
            && !host.asleep(held.held_id)
            && !host.running.contains(&held.held_id),
    })
}

/// The region sessions' share of the pin's `DoWork`: wake the sleepers due
/// at `now` (`CheckSleepingScripts`), post the fired timer wakes' events and
/// make their sessions runnable (P4.6), deliver the fired minimum-delay
/// wakes' held events (P4.10), then post the fired touch repeats' events and
/// make their sessions runnable (Q272), and give every session that was
/// runnable one drive, in run-queue order (`DoTimeslices`). A session its
/// drive left runnable joins the back of the queue for the next pass. The
/// wake check reads the clock once at the pass's start, as
/// `CheckSleepingScripts` does; each drive reads it again for its own
/// sleep's deadline and its timer's arm.
///
/// Returns the drives the pass ran, which is how much work the pass was:
/// the thread's own loop ignores it, and the frozen drain charges it against
/// [`REGION_PUMP_DRIVES`].
fn region_work(
    lane: &mut Lane,
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    account: &ScriptAccount,
    bridge: Option<&Arc<dyn SceneBridge>>,
    runtime: &SharedRuntime,
    batch: &[EnableRequest],
) -> usize {
    // The lists hold at most `REGION_HELD`, so a full run queue is not
    // reachable; a refusal is reported by the list and retried next pass.
    let (_, fired, fired_touch, _) = host.tick(runtime.now_ms());
    // A fired timer wake posts its TIMER event and makes the session
    // runnable, as CheckSleepingScripts posts when the script is enabled
    // (PhloxExecutionScheduler.cs 1577-1596); the handle is consumed with
    // the wake, so the fire does not re-arm — the delivery re-arms, when
    // the event runs.
    for fired_id in fired {
        if let Some(held) = started.values_mut().find(|held| held.held_id == fired_id) {
            held.timer.armed = false;
            let _ = held.posted.push(SessionPost::Timer);
            // A session the lane holds is parked until the answer resumes
            // it (P4.21): the event waits in its posted queue and the run
            // queue does not wake it, as the pin's parked script keeps its
            // queued events until the script runs again.
            if !held.state.lane_parked {
                let _ = host.enqueue(fired_id);
            }
        }
    }
    // The fired minimum-delay wakes deliver here (P4.10), before the run
    // queue's drives: the pin's CheckSleepingScripts runs its switch over
    // the consumed entry before DoTimeslices takes the pass's scripts
    // (1577-1608 at Pin10 `7dbaf74dd6`), and TB258's exempt start belongs
    // to that delivery, not to a later drive's. The held events are the
    // older posts, and the touch loop below posts this pass's repeats after
    // them, so the queue keeps the pin's order; the pin's own switch takes
    // its MinDelay case before its Touch case (1599-1620).
    for fired_id in host.take_fired_min_delay() {
        min_delay_wake(lane, started, host, account, bridge, fired_id, runtime);
    }
    // A fired touch-repeat wake posts the session's `touch` with the
    // sequence's detect variables and makes the session runnable, as
    // CheckSleepingScripts posts when `TouchActive`
    // (PhloxExecutionScheduler.cs 1609-1620); the handle is consumed with
    // the wake. The repeat's next arm happens here, at the fire's reading —
    // the pin's ProcessEventQueue re-arms when it processes the post, one
    // pass later, and under the frozen clock the two readings are the same
    // (Q272).
    let now = runtime.now_ms();
    for fired_id in fired_touch {
        let Some(held) = started.values_mut().find(|held| held.held_id == fired_id) else {
            continue;
        };
        held.touch.armed = false;
        if !held.touch.active {
            // The sequence ended before the fire (a `touch_end` closed it
            // or a delivery took the handler away): the pin posts nothing,
            // and the waiting slot the tick reserved has nothing riding it.
            host.unwait(fired_id);
            continue;
        }
        let post = ObjectPost {
            event: ObjectEvent::Touch,
            grab_update: false,
            pos: [0.0; 3],
            detect: held.touch.detect.clone().unwrap_or_default(),
        };
        // The event's own processing hooks, before it enters the queue, as
        // ProcessEventQueue runs them on the post: the fold does not apply
        // (not a grab update), and the touch hook re-arms the next repeat
        // while a `touch` does not already wait — the post being processed
        // is not in the queue yet, as the pin's `IsEventQueued` does not
        // see it either (PhloxExecutionScheduler.cs 1651-1662, 1671-1684).
        if session_handles_touch(&held.session) {
            reset_touch_interval(host, fired_id, &mut held.touch, &mut held.posted, now);
        }
        if !held.posted.push(SessionPost::Object(post)) {
            // The queue's bound refused the repeat: the pin drops it with
            // its own readout, and the tap reads the drop
            // (PhloxExecutionScheduler.cs 1828-1833).
            held.posted_log.push(PostedObjectEvent {
                event: ObjectEvent::Touch,
                outcome: PostedOutcome::Dropped,
                detect: held.touch.detect.clone().unwrap_or_default(),
                count: 1,
                pos: [0.0; 3],
            });
        } else if !held.state.lane_parked {
            let _ = host.enqueue(fired_id);
        }
    }
    // The pass's whole batch of start and stop requests runs here, after this
    // pass's wake handling and before its drives: the pin's `DoWork` calls
    // `ProcessEnableDisable` (1363) between `CheckSleepingScripts` and
    // `DoTimeslices` (1370), so a stop takes the session off the lists before
    // any drive of this pass runs it, and a timer wake the tick above posted
    // cannot re-queue a script that has just been stopped. Q509a's review
    // FIX 1 is the "whole" in that first line — the batch is every request
    // the loop collected, not the one the session's slot happens to hold.
    process_enable_disable(lane, started, host, bridge, runtime, batch);
    let runnable = std::mem::take(&mut host.running);
    let drives = runnable.len();
    for held_id in runnable {
        drive_held(lane, started, host, account, bridge, runtime, held_id);
    }
    drives
}

/// Hand the request a parked lane call packed to the lane (P4.21): take the
/// wire the host function recorded, parse it, and defer it under the
/// registration for its function name. The session is left to the caller:
/// [`LanePark::Handed`] leaves it to the lane, [`LanePark::Inline`] is the
/// caller's to store, and the fault is the caller's to close the session
/// with.
fn hand_parked_call(
    lane: &mut Lane,
    session: &mut RegionSession,
    item: Uuid,
) -> Result<LanePark, LaneFault> {
    let wire = executor::lane_take_request(session).map_err(|error| LaneFault {
        message: error.to_string(),
    })?;
    let (function, args) = parse_request(&wire)?;
    lane.defer(item, &function, args)
}

/// The lane step at the top of every pass (P4.21): the deadline sweep
/// (`ProcessServiceDeadlines` 1199-1217), then every posted return applied
/// under the guard (`ProcessSyscallReturns` 3033-3078). An answer resumes its
/// parked session — back on the run queue, or on the sleep heap for the sleep
/// the answer carries; a body's fault, or an answer the engine refuses,
/// closes the session with the fault, as a faulted drive leaves nothing held.
fn lane_step(
    lane: &mut Lane,
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    runtime: &SharedRuntime,
) {
    lane.sweep(lane.now());
    while let Some(ret) = lane.core().dequeue_return() {
        let held_now = started.contains_key(&ret.item);
        if !lane.guard_return(&ret, held_now) {
            // The script is gone, or no longer parked in this call: a late
            // answer, dropped and counted.
            continue;
        }
        let item = ret.item;
        let mut fault = ret.fault.clone();
        // The mail the body answered with (Q273a) goes out before the answer
        // resumes the caller: the pin enqueues the `email` event inside the
        // call, before its async return (`LSLSystemAPI.cs` 15461-15470, then
        // `RunAsync`'s completion), so every script of the prim has the event
        // queued by the time the caller runs again.
        if fault.is_none()
            && let Some(mail) = ret.email.as_ref()
        {
            post_prim_email(started, host, item, mail);
        }
        if fault.is_none()
            && let Some(held) = started.get_mut(&item)
        {
            let event = ret
                .event
                .as_ref()
                .map(|e| (e.key.as_slice(), e.data.as_slice()));
            match executor::lane_answer(
                &mut held.session,
                ret.value.kind(),
                ret.value.bytes(),
                event,
            ) {
                Ok(()) => held.state.lane_parked = false,
                Err(error) => {
                    fault = Some(LaneFault {
                        message: error.to_string(),
                    })
                }
            }
        }
        let Some(held_id) = started.get(&item).map(|held| held.held_id) else {
            // Unreachable: the guard just checked the session is held.
            continue;
        };
        match fault {
            Some(fault) => {
                host.forget(held_id);
                if let Some(mut gone) = started.remove(&item) {
                    // As `drive_held`'s lane-fault path (Q474).
                    signal_damage_waiters(&mut gone);
                    (gone.sink)(RegionNote::Fault(fault.message));
                }
                // The faulted session is gone, so its run-time mark is
                // retired with it (Q510).
                runtime.forget(SessionId::Item(item));
                lane.forget(item);
            }
            None => {
                let now = runtime.now_ms();
                if ret.delay_ms == 0 {
                    let _ = host.enqueue(held_id);
                } else {
                    // The pin sets `NextWakeup` from `Clock.Now` at the
                    // sleep itself (`ProcessSyscallReturns` 3068-3077).
                    let ready = now.saturating_add(u64::from(ret.delay_ms));
                    if host.sleep(held_id, ready, Wake::None).is_err() {
                        let _ = host.enqueue(held_id);
                    }
                }
            }
        }
    }
}

/// Posts one mail to every script of the prim the calling script belongs to
/// (Q273a).
///
/// The pin's `PostObjectEvent(m_host.LocalId, ...)` looks the part up, enqueues
/// the event into a lane of its own per prim local id, and a thread-pool work
/// item delivers it to every script of that prim's task inventory
/// (`PhloxEngine.cs` 1968-2017 and `DrainPrimLane` 2022-2058 at Pin10
/// `7dbaf74dd6`), so the queue belongs to the prim and is open to any script
/// inside it (`LSLSystemAPI.cs` 15471-15473). Ferroan's driver is the script
/// thread's own lane step, which is where this runs, and the caller's part is
/// the one its session records as its owner (Q432c): the held sessions are the
/// region's starts, so the prim is a part id and not the pin's local id, and a
/// session the thread holds no owner for — a restore outside a region, whose
/// routing Q802 wires only for a region restart — posts to nobody, as the
/// pin's `GetSceneObjectPart` null returns.
///
/// A mail past [`EMAIL_POST_BYTES`] is dropped and reported on
/// `script.email-post-bytes`, never cut: the pin cuts nothing on this path, and
/// a cut mail would tell a script a sender or a subject the queue does not
/// hold. A session the lane holds is not made runnable — its event waits in its
/// posted queue until the answer resumes it, as the pin's parked script keeps
/// its queued events (`region_work`'s timer post) — which is also what keeps
/// the caller from being enqueued twice: the answer path enqueues it.
fn post_prim_email(
    started: &mut HashMap<Uuid, RegionHeld>,
    host: &mut Host,
    from: Uuid,
    mail: &ServiceMail,
) {
    let Some(prim) = started.get(&from).and_then(|held| match held.owner {
        Some(SceneOwner::Part(prim)) => Some(prim),
        Some(SceneOwner::Local(_)) | None => None,
    }) else {
        return;
    };
    if !admit_email_post(mail) {
        return;
    }
    for held in started.values_mut() {
        let Some(SceneOwner::Part(part)) = held.owner else {
            continue;
        };
        if part != prim {
            continue;
        }
        // The admission rules are the posted queue's own, so an event past the
        // depth is dropped and reported there as every other kind is
        // (`script.event-queue`, `script.event-retain`).
        let _ = held.posted.push(SessionPost::Email(mail.clone()));
        if !held.state.lane_parked {
            let _ = host.enqueue(held.held_id);
        }
    }
}

fn earliest(sleeping: &[Entry]) -> Option<usize> {
    sleeping
        .iter()
        .enumerate()
        .min_by_key(|(_, entry)| (entry.ready_on, entry.id))
        .map(|(index, _)| index)
}

/// The distinct script ids on the sleep heap. The cap counts scripts, not
/// entries: a script holds at most one entry per wake kind
/// ([`Host::sleep`]), so several entries can share one id.
fn held_scripts(sleeping: &[Entry]) -> usize {
    sleeping
        .iter()
        .map(|entry| entry.id)
        .collect::<HashSet<_>>()
        .len()
}

fn count(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn from_exec(error: ExecError) -> ScheduleError {
    match error {
        ExecError::Chunk => ScheduleError::Chunk,
        ExecError::Saved => ScheduleError::Saved,
        ExecError::MemoryLimit => ScheduleError::MemoryLimit,
        ExecError::Clock => ScheduleError::Clock,
        ExecError::Resume => ScheduleError::Resume,
        ExecError::Backlog => ScheduleError::Backlog,
        other => ScheduleError::Engine(other.to_string()),
    }
}

/// One script thread.
///
/// [`Self::start`] returns after the thread is parked. [`Self::eval`] runs the
/// one chunk on that thread. [`Self::run_script`] runs the default script
/// there too. The memory calls, sleep, wake and the quanta slice run on this
/// thread. [`Self::stop`] joins it. Drop joins it too. There is one thread,
/// and it is the only thread this value starts.
struct Waiting {
    mailbox: usize,
    command: usize,
}

struct Ready {
    name: String,
    ran: Arc<Mutex<ThreadId>>,
}

/// Which reserved slot a command took.
#[derive(Clone, Copy)]
enum Slot {
    Mailbox,
    Command,
}

pub struct ScriptThread {
    name: String,
    id: ThreadId,
    tx: SyncSender<Command>,
    waiting: Arc<Mutex<Waiting>>,
    ran: Arc<Mutex<ThreadId>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    /// The run-time state the thread publishes its session marks to and the
    /// region frame answers the Time row's scene calls from (Q510). The
    /// thread keeps it for its whole life; the frame holds a clone after
    /// the thread ends, so [`Self::stop`] retires every mark.
    runtime: Arc<SharedRuntime>,
}

impl ScriptThread {
    /// Start the script thread and wait until it is parked.
    pub fn start() -> Result<Self, ThreadError> {
        Self::start_with(None)
    }

    /// Start the thread with the service lane's clock moved by the caller's
    /// cell (P4.21): the test seam for the deadline sweep, as the pin's
    /// oracle harness freezes `Clock` and steps it by hand
    /// (`Clock.SetSourceForTesting`). The lane's mode stays the code default
    /// `auto`.
    #[cfg(test)]
    pub(crate) fn start_with_lane_clock(clock: LaneClock) -> Result<Self, ThreadError> {
        Self::start_with(Some(clock))
    }

    fn start_with(lane_clock: Option<LaneClock>) -> Result<Self, ThreadError> {
        let (tx, rx) = mpsc::sync_channel(JOB_SLOTS + LANE_WAKE_SLOT);
        // The lane's wake: a posted return rouses the script loop, the pin's
        // `m_WorkArrived` (`PostSyscallReturn` 1116). Best effort — the
        // command queue may be full, and the loop runs the lane step at the
        // top of every pass, so a refused wake is picked up on the next one.
        // It reports whether the channel took it, which is what
        // `LaneCore::rouse` gives its pending flag back for.
        let wake_tx = tx.clone();
        let core = LaneCore::new(Arc::new(move || {
            wake_tx.try_send(Command::LaneWake).is_ok()
        }));
        let (ready_tx, ready_rx) = mpsc::channel();
        let waiting = Arc::new(Mutex::new(Waiting {
            mailbox: 0,
            command: 0,
        }));
        let worker_waiting = Arc::clone(&waiting);
        // The run-time state is built here rather than inside the worker
        // because the caller keeps an `Arc` of it to hand the region frame
        // (Q510). Its epoch is the instant every reading counts from, taken
        // just before the spawn instead of inside `script_main` as it was
        // before the split; readings are relative to it, so no number the
        // thread reports moves, and the lane's monotonic clock shares it in
        // `script_main`'s `Lane::new` exactly as it shared the worker's own.
        let runtime = SharedRuntime::new(Instant::now());
        let worker_runtime = Arc::clone(&runtime);
        let thread = std::thread::Builder::new()
            .name(THREAD_NAME.to_owned())
            .spawn(move || {
                script_main(
                    ready_tx,
                    rx,
                    worker_waiting,
                    core,
                    lane_clock,
                    worker_runtime,
                )
            })
            .map_err(|_| ThreadError::Spawn)?;
        let ready = match ready_rx.recv() {
            Ok(ready) => ready,
            Err(_) => {
                let _ = thread.join();
                return Err(ThreadError::Ready);
            }
        };
        let id = thread.thread().id();
        Ok(Self {
            name: ready.name,
            id,
            tx,
            waiting,
            ran: ready.ran,
            thread: Mutex::new(Some(thread)),
            runtime,
        })
    }

    /// The run-time state the region frame answers the Time row's scene
    /// calls from (Q510): the shared clock the frozen verification cell
    /// writes and the per-session run-time marks the thread publishes.
    pub fn shared_runtime(&self) -> Arc<SharedRuntime> {
        Arc::clone(&self.runtime)
    }

    /// The id of the script thread.
    pub fn id(&self) -> ThreadId {
        self.id
    }

    /// Run one chunk on the script thread and return its integer.
    ///
    /// The length is checked before the chunk is copied onto that thread.
    /// The copy waits until the mailbox accepts the request.
    /// A second call uses the same environment and is refused.
    ///
    /// The eval path has no run window: the chunk runs to completion on the
    /// script thread, so a chunk that never yields never returns. Region
    /// script text does not come through here. It runs through
    /// [`Self::run_script`], which bounds each state entry to eight
    /// one-second slices and then refuses with Ferroan's own message
    /// `state_entry did not finish` — that cap is Ferroan's; the pinned
    /// harness's resume loop is open-ended — and through
    /// [`Self::run_quanta`], which bounds the resumes. The only
    /// caller outside the crate is `tools/script-link`, which links the
    /// fixed chunk `return 40 + 2`.
    pub fn eval(&self, chunk: &[u8]) -> Result<i32, ExecError> {
        self.drive(chunk).map(|(value, _)| value)
    }

    /// Run one chunk and report the thread that executed it.
    ///
    /// This is [`Self::eval`] with the running thread reported; the
    /// no-run-window note there applies.
    pub fn eval_thread(&self, chunk: &[u8]) -> Result<(i32, ThreadId), ExecError> {
        self.drive(chunk)
    }

    /// Run one default script on this thread and report the thread that said.
    ///
    /// The length is checked before the source is copied onto that thread.
    /// The copy waits until the command queue accepts the request.
    /// The host callback runs on the same thread as the native call.
    /// [`Self::run_script_with`] is that callback. This call delivers nothing.
    pub fn run_script(&self, source: &[u8], lsl: bool) -> Result<(HostSay, ThreadId), ExecError> {
        self.run_script_with(source, lsl, |_say| {})
    }

    /// Run one default script and invoke `deliver` on this thread before returning.
    ///
    /// `deliver` sees the say the native call recorded. One script keeps one
    /// delivery in flight: the worker does not start another script until
    /// `deliver` returns. The source is copied only after the command queue
    /// accepts the request.
    pub fn run_script_with<F>(
        &self,
        source: &[u8],
        lsl: bool,
        deliver: F,
    ) -> Result<(HostSay, ThreadId), ExecError>
    where
        F: FnOnce(&HostSay) + Send + 'static,
    {
        let len = u64::try_from(source.len()).unwrap_or(u64::MAX);
        if len > CHUNK_BYTES {
            refuse(
                SCRIPT_CHUNK_BYTES,
                Kind::Hard,
                CHUNK_BYTES,
                len,
                "script.chunk",
            );
            return Err(ExecError::Chunk);
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let (body_tx, body_rx) = mpsc::channel();
        self.admit_exec(Command::Script {
            source: body_rx,
            lsl,
            reply: reply_tx,
            deliver: Box::new(deliver),
        })?;
        body_tx.send(source.to_vec()).map_err(|_| ExecError::Open)?;
        reply_rx.recv().map_err(|_| ExecError::Open)?
    }

    /// Run one LSL script on this thread with its snapshot globals written in.
    ///
    /// The staged main initializes the globals, the shim writes each entry of
    /// `blob` into the global it names, then `state_entry` runs and the say it
    /// recorded comes back. `blob` is what [`crate::snapshot_globals`] encoded.
    /// Both lengths are checked before the buffers are copied onto that
    /// thread, and the copies wait until the command queue accepts the request.
    pub fn run_snapshot_script(
        &self,
        source: &[u8],
        blob: &[u8],
    ) -> Result<(HostSay, ThreadId), ExecError> {
        let source_len = u64::try_from(source.len()).unwrap_or(u64::MAX);
        if source_len > CHUNK_BYTES {
            refuse(
                SCRIPT_CHUNK_BYTES,
                Kind::Hard,
                CHUNK_BYTES,
                source_len,
                "script.chunk",
            );
            return Err(ExecError::Chunk);
        }
        let blob_len = u64::try_from(blob.len()).unwrap_or(u64::MAX);
        if blob_len > SNAPSHOT_BYTES {
            refuse(
                SCRIPT_SNAPSHOT_BYTES,
                Kind::Hard,
                SNAPSHOT_BYTES,
                blob_len,
                "script.snapshot",
            );
            return Err(ExecError::Snapshot);
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let (body_tx, body_rx) = mpsc::channel();
        self.admit_exec(Command::Snapshot {
            body: body_rx,
            reply: reply_tx,
        })?;
        body_tx
            .send((source.to_vec(), blob.to_vec()))
            .map_err(|_| ExecError::Open)?;
        reply_rx.recv().map_err(|_| ExecError::Open)?
    }

    /// Run one default script on this thread and record every `ll.Say` line.
    ///
    /// Like [`Self::run_script`], but a say loop is not cut off at the first
    /// line: the run keeps every say up to [`crate::executor::SAY_LIST_COUNT`]
    /// lines and [`crate::executor::SAY_LIST_BYTES`] message bytes, and a
    /// script that faults keeps the says it made before the fault with the
    /// fault text. The length is checked before the source is copied onto
    /// that thread. The copy waits until the command queue accepts the
    /// request. This call delivers nothing to the host.
    pub fn run_script_says(&self, source: &[u8], lsl: bool) -> Result<HostScriptRun, ExecError> {
        let len = u64::try_from(source.len()).unwrap_or(u64::MAX);
        if len > CHUNK_BYTES {
            refuse(
                SCRIPT_CHUNK_BYTES,
                Kind::Hard,
                CHUNK_BYTES,
                len,
                "script.chunk",
            );
            return Err(ExecError::Chunk);
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let (body_tx, body_rx) = mpsc::channel();
        self.admit_exec(Command::ScriptSays {
            source: body_rx,
            lsl,
            reply: reply_tx,
        })?;
        body_tx.send(source.to_vec()).map_err(|_| ExecError::Open)?;
        reply_rx.recv().map_err(|_| ExecError::Open)?
    }

    fn drive(&self, chunk: &[u8]) -> Result<(i32, ThreadId), ExecError> {
        let len = u64::try_from(chunk.len()).unwrap_or(u64::MAX);
        if len > CHUNK_BYTES {
            refuse(
                SCRIPT_CHUNK_BYTES,
                Kind::Hard,
                CHUNK_BYTES,
                len,
                "script.chunk",
            );
            return Err(ExecError::Chunk);
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let (body_tx, body_rx) = mpsc::channel();
        self.admit_exec(Command::Eval {
            chunk: body_rx,
            reply: reply_tx,
        })?;
        body_tx
            .send(owned_source(chunk))
            .map_err(|_| ExecError::Open)?;
        reply_rx.recv().map_err(|_| ExecError::Open)?
    }

    /// Reserve one slot. The caller copies the source only after this
    /// returns `Ok`. An eval and a memory call take the mailbox. The default
    /// script takes a command slot.
    fn admit_exec(&self, command: Command) -> Result<(), ExecError> {
        let slot = if is_mailbox(&command) {
            Slot::Mailbox
        } else {
            Slot::Command
        };
        self.send_reserved(command, slot)
    }

    fn submit(&self, command: Command) -> Result<(), ScheduleError> {
        let slot = match command {
            #[cfg(test)]
            Command::Hold { .. } => Slot::Mailbox,
            _ => Slot::Command,
        };
        match self.send_reserved(command, slot) {
            Ok(()) => Ok(()),
            Err(ExecError::Backlog) => Err(ScheduleError::Backlog),
            Err(_) => Err(ScheduleError::Closed),
        }
    }

    /// Hold the worker inside one command so another caller can fill the mailbox.
    #[cfg(test)]
    fn park_until(&self, entered: Sender<()>, release: Receiver<()>) -> Result<(), ScheduleError> {
        self.submit(Command::Hold { entered, release })
    }

    fn send_reserved(&self, command: Command, slot: Slot) -> Result<(), ExecError> {
        let mailbox = matches!(slot, Slot::Mailbox);
        self.reserve(slot)?;
        match self.tx.try_send(command) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => {
                release_slot(&self.waiting, mailbox);
                self.refuse_slot(slot);
                if mailbox {
                    Err(ExecError::Mailbox)
                } else {
                    Err(ExecError::Backlog)
                }
            }
            Err(TrySendError::Disconnected(_)) => {
                release_slot(&self.waiting, mailbox);
                Err(ExecError::Open)
            }
        }
    }

    fn reserve(&self, slot: Slot) -> Result<(), ExecError> {
        let mut waiting = match self.waiting.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        match slot {
            Slot::Mailbox => {
                if waiting.mailbox >= MAILBOX {
                    drop(waiting);
                    self.refuse_slot(slot);
                    return Err(ExecError::Mailbox);
                }
                waiting.mailbox += 1;
            }
            Slot::Command => {
                if waiting.command >= COMMAND_QUEUE {
                    drop(waiting);
                    self.refuse_slot(slot);
                    return Err(ExecError::Backlog);
                }
                waiting.command += 1;
            }
        }
        Ok(())
    }

    fn refuse_slot(&self, slot: Slot) {
        match slot {
            Slot::Mailbox => refuse(SCRIPT_THREAD_MAILBOX, Kind::Hard, 1, 2, "script.thread"),
            Slot::Command => {
                let cap = u64::try_from(COMMAND_QUEUE).unwrap_or(u64::MAX);
                refuse(
                    SCRIPT_COMMAND_QUEUE,
                    Kind::Hard,
                    cap,
                    cap.saturating_add(1),
                    "script.command",
                );
            }
        }
    }

    /// The name the running thread reported.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The thread that ran the last memory call.
    pub fn ran_on(&self) -> ThreadId {
        match self.ran.lock() {
            Ok(id) => *id,
            Err(poison) => *poison.into_inner(),
        }
    }

    /// Run the resize source on this thread for a grow request of `requested`
    /// bytes.
    ///
    /// The request is refused here, before a slot is taken and before the
    /// source is copied, when it is past [`MEMORY_LIMIT_BYTES`][crate::MEMORY_LIMIT_BYTES].
    /// The request then rides on to the boundary operation, which refuses it
    /// again before the native memory call, so the native call only ever runs
    /// for an admitted request.
    ///
    /// The source is a fixture measurement input from `fixtures/script-memory`,
    /// not external text; see [`Self::submit_source`] for why a source cannot
    /// stall the thread.
    pub fn memory_grow(&self, requested: u64, source: &[u8]) -> Result<MemoryGrow, ExecError> {
        admit_memory_grow(requested)?;
        self.submit_source(source, move |source, reply| Command::Grow {
            requested,
            source,
            reply,
        })
    }

    /// Run the host-function source on this thread. The source is a fixture
    /// measurement input, not external text; see [`Self::submit_source`].
    pub fn memory_host(&self, source: &[u8]) -> Result<MemoryHost, ExecError> {
        self.submit_source(source, |source, reply| Command::Host { source, reply })
    }

    /// Run the two-script source on this thread. The source is a fixture
    /// measurement input, not external text; see [`Self::submit_source`].
    pub fn memory_pair(&self, source: &[u8]) -> Result<MemoryPair, ExecError> {
        self.submit_source(source, |source, reply| Command::Pair { source, reply })
    }

    /// Run an uncaught allocation on this thread. The source is a fixture
    /// measurement input, not external text; see [`Self::submit_source`].
    pub fn memory_fault(&self, source: &[u8]) -> Result<MemoryFault, ExecError> {
        self.submit_source(source, |source, reply| Command::Fault { source, reply })
    }

    /// Run one conformance script on this thread (P4.28a1). The shim runs it
    /// on the Executor host and records the script's last returned value, as
    /// the pinned suite checks the last value on the stack. `name` is the
    /// case's script file name, which the shim loads the chunk under
    /// (P4.28a4); `case` carries the pinned case whose registrations the run
    /// adds (P4.28a4, P4.28a5). An overlong name is refused on
    /// `script.conformance-name` before the queued command copies it, as the
    /// source is refused before `submit_source` copies it (P4.28a4
    /// re-review); the worker refuses it again before the native call. This
    /// is the test-only part of the shim: it exists only under the crate's
    /// `conformance` feature, and the default library does not carry it.
    #[cfg(feature = "conformance")]
    pub fn run_conformance(
        &self,
        source: &[u8],
        name: &str,
        case: ConformanceCase,
    ) -> Result<ConformanceRun, ExecError> {
        admit_conformance_name(name)?;
        self.submit_source(source, |source, reply| Command::Conformance {
            source,
            name: name.to_owned(),
            case,
            reply,
        })
    }

    /// Take the mailbox slot, then copy. An overlong source is refused first
    /// and does not take the slot. A full mailbox is refused before the copy.
    ///
    /// The memory image's interrupt clock charges the allocation alone, so a
    /// source that spins without allocating runs to completion before its
    /// reply is sent. The fixture sources finish on their own, and no caller
    /// outside the crate submits a source here.
    fn submit_source<T>(
        &self,
        source: &[u8],
        build: impl FnOnce(Receiver<Vec<u8>>, Sender<Result<T, ExecError>>) -> Command,
    ) -> Result<T, ExecError> {
        let len = u64::try_from(source.len()).unwrap_or(u64::MAX);
        if len > CHUNK_BYTES {
            refuse(
                SCRIPT_CHUNK_BYTES,
                Kind::Hard,
                CHUNK_BYTES,
                len,
                "script.chunk",
            );
            return Err(ExecError::Chunk);
        }
        let (body_tx, body_rx) = mpsc::sync_channel(1);
        let (reply_tx, reply_rx) = mpsc::channel();
        self.admit_exec(build(body_rx, reply_tx))?;
        body_tx
            .send(owned_source(source))
            .map_err(|_| ExecError::Open)?;
        wait_reply(reply_rx)
    }

    /// The thread has been joined, or it has already finished.
    pub fn finished(&self) -> bool {
        let guard = match self.thread.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        match &*guard {
            None => true,
            Some(thread) => thread.is_finished(),
        }
    }

    /// Put `id` on the run queue unless it is already running or asleep.
    pub fn enqueue(&self, id: u64) -> Result<(), ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::Enqueue { id, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// Take `id` off the run queue and park it until `ready_on`.
    ///
    /// A script that is already asleep keeps its place and takes the new wake.
    /// That replacement does not grow the heap.
    pub fn sleep(&self, id: u64, ready_on: u64, wake: Wake) -> Result<(), ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::Sleep {
            id,
            ready_on,
            wake,
            reply,
        })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// Wake every sleep whose ready time is at or before `now`.
    ///
    /// `now` is the injected clock. A due [`Wake::None`] returns to the run
    /// queue. A due timer, touch or minimum-delay wake leaves the heap and
    /// stays ineligible until [`Self::enqueue`] or a later plain wake.
    /// A sleep that is not due yet stays, including when an earlier sleep was
    /// already due.
    pub fn tick(&self, now: u64) -> Result<Schedule, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::Tick { now, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// Run one Luau source for one quanta slice on this thread.
    pub fn run_quanta(
        &self,
        source: &[u8],
        clock_step: f64,
        quanta: f64,
    ) -> Result<QuantaRun, ScheduleError> {
        checked_source(source, clock_step, quanta)?;
        let (reply, rx) = mpsc::channel();
        let (body_tx, body_rx) = mpsc::channel();
        self.submit(Command::Quanta {
            source: body_rx,
            clock_step,
            quanta,
            reply,
        })?;
        body_tx
            .send(owned_source(source))
            .map_err(|_| ScheduleError::Closed)?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// Load `id` and run its first window. The script stays on this thread.
    ///
    /// A preempted script counts toward [`RUN_QUEUE`]. The next one is refused
    /// before the engine opens it. A script that finishes in this window does
    /// not take a slot.
    pub fn begin_script(
        &self,
        id: u64,
        source: &[u8],
        clock_step: f64,
        quanta: f64,
    ) -> Result<QuantaSlice, ScheduleError> {
        checked_source(source, clock_step, quanta)?;
        let (reply, rx) = mpsc::channel();
        let (body_tx, body_rx) = mpsc::channel();
        self.submit(Command::Begin {
            id,
            source: body_rx,
            clock_step,
            quanta,
            reply,
        })?;
        body_tx
            .send(owned_source(source))
            .map_err(|_| ScheduleError::Closed)?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// One more window of a script [`Self::begin_script`] kept.
    ///
    /// A script still on the sleep heap is not due. A script waiting after an
    /// expired timer, touch or minimum-delay wake is not due either.
    /// [`Self::tick`] moves a due [`Wake::None`] onto the run queue first.
    /// A finished or failed script leaves the session and the scheduler lists,
    /// including a script that finishes or fails in its first window.
    pub fn resume_script(&self, id: u64) -> Result<QuantaSlice, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::Resume { id, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// Open one permission-grant session (P4.12): compile `source`, run its
    /// `state_entry`, and keep the script for the answer.
    ///
    /// `task` is the prim UUID the pin's question carries and `owner` the
    /// prim's owner key `llGetOwner` returns; both are host-supplied, checked
    /// for length and shape before the command is sent. The source is copied
    /// only after the command queue accepts the request. The run's first
    /// observations come back with the open. A session counts toward
    /// [`PERMS_SESSIONS`], and [`Self::answer_permissions`] answers its
    /// pending question.
    pub fn open_permissions(
        &self,
        id: u64,
        source: &[u8],
        task: &str,
        owner: &str,
    ) -> Result<PermsRun, ScheduleError> {
        let len = u64::try_from(source.len()).unwrap_or(u64::MAX);
        if len > CHUNK_BYTES {
            refuse(
                SCRIPT_CHUNK_BYTES,
                Kind::Hard,
                CHUNK_BYTES,
                len,
                "script.chunk",
            );
            return Err(ScheduleError::Chunk);
        }
        executor::check_perms_key(task).map_err(from_exec)?;
        executor::check_perms_key(owner).map_err(from_exec)?;
        let (reply, rx) = mpsc::channel();
        let (body_tx, body_rx) = mpsc::channel();
        self.submit(Command::PermsOpen {
            id,
            source: body_rx,
            task: task.to_owned(),
            owner: owner.to_owned(),
            reply,
        })?;
        body_tx
            .send(owned_source(source))
            .map_err(|_| ScheduleError::Closed)?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// The host's answer to one session's pending question: the granter key
    /// the answering client carries, and the mask the viewer allowed. The
    /// grant is the answer masked to what was asked, the granter is noted,
    /// and `run_time_permissions` runs with the granted mask. The run's
    /// observations come back with the answer. Fails when no question is
    /// pending, as the pin's answer path drops an answer for a question no
    /// longer waiting.
    pub fn answer_permissions(
        &self,
        id: u64,
        granter: &str,
        answer: i32,
    ) -> Result<PermsRun, ScheduleError> {
        executor::check_perms_key(granter).map_err(from_exec)?;
        let (reply, rx) = mpsc::channel();
        self.submit(Command::PermsAnswer {
            id,
            granter: granter.to_owned(),
            answer,
            reply,
        })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// Close one session and free its slot. The reply is whether it was open.
    /// A session the thread keeps when it stops is closed there.
    pub fn close_permissions(&self, id: u64) -> Result<bool, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::PermsClose { id, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)
    }

    /// Rez one default script: run its `state_entry` on this thread, then
    /// keep `id` counted in `ActiveScripts` until [`Self::derez`].
    ///
    /// The call returns once the command queue has accepted the request and
    /// the source is copied. It does not wait for the script. `deliver` sees
    /// the say on this thread, and `done` receives the result there after it.
    /// The run is one event, and its elapsed time is measured on this thread.
    /// A source the engine refuses adds no event and `id` is not kept.
    ///
    /// `routing` carries the object that owns the item, the item's flags and
    /// the region's engine layout. When the compile refuses a script the
    /// region routes to YEngine, this answers [`RezError::Refused`] instead of
    /// [`RezError::Exec`]: the report named the object, the item and the
    /// reason once under [`crate::routing::YENGINE_ONLY_ROUTE`], and the
    /// script is not started (D125). Every other failure, including a compile
    /// refusal on another route and a runtime failure on any route, is an
    /// ordinary error.
    pub fn rez_script<D, F>(
        &self,
        id: u64,
        source: &[u8],
        lsl: bool,
        routing: RezRouting,
        deliver: D,
        done: F,
    ) -> Result<(), ExecError>
    where
        D: FnOnce(&HostSay) + Send + 'static,
        F: FnOnce(Result<HostSay, RezError>) + Send + 'static,
    {
        self.rez_script_with_start_param(id, source, lsl, routing, 0, deliver, done)
    }

    /// [`Self::rez_script`] with the start parameter the rezzed script keeps
    /// for [`Self::rez_start_param`] (Q452): a remote load's copied item
    /// rez's with the parameter its `llRemoteLoadScriptPin` carried, as the
    /// pin's fresh instance takes `req.StartParam`
    /// (`PhloxExecutionScheduler.cs` 368 at Pin10). The record rides the
    /// counted `id`: a refused or failed run records nothing, and `Derez`
    /// retires the record with the count.
    #[allow(clippy::too_many_arguments)]
    pub fn rez_script_with_start_param<D, F>(
        &self,
        id: u64,
        source: &[u8],
        lsl: bool,
        routing: RezRouting,
        start_param: i32,
        deliver: D,
        done: F,
    ) -> Result<(), ExecError>
    where
        D: FnOnce(&HostSay) + Send + 'static,
        F: FnOnce(Result<HostSay, RezError>) + Send + 'static,
    {
        admit_source_len(source.len())?;
        let (body_tx, body_rx) = mpsc::channel();
        self.admit_exec(Command::Rez {
            id,
            source: body_rx,
            lsl,
            routing,
            start_param,
            deliver: Box::new(deliver),
            done: Box::new(done),
        })?;
        body_tx
            .send(owned_source(source))
            .map_err(|_| ExecError::Open)
    }

    /// The start parameter the counted rez `id` keeps, if this thread counts
    /// it (Q452): `Some` for a rezzed script that ran, `None` for an id the
    /// thread does not count — never rezzed, refused, or retired by
    /// [`Self::derez`]. The pin's readable is the instance's own
    /// `ScriptState.StartParameter`; this is Ferroan's record of what the
    /// rez carried, kept beside the count for the row that reads it back
    /// (`llGetStartParameter`, Q508).
    pub fn rez_start_param(&self, id: u64) -> Result<Option<i32>, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::RezStartParam { id, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)
    }

    /// One fresh region start of a loaded prim's LSL item on this thread.
    ///
    /// `change` is the `changed()` argument (`CHANGED_REGION_START` for a
    /// region start). `run` false is the parcel-paused start: the source is
    /// compiled, the queued events are reported, and nothing runs, then or
    /// later; the session keeps the pause for its whole lifetime. A running
    /// start is driven once here; a sleep it leaves parks it on the thread's
    /// own sleep heap, and work its slices did not finish goes on the
    /// thread's own run queue, both driven by the thread's scheduler loop
    /// without a further call. `sink` takes every drive's says once,
    /// starting with this one's, and a fault a later drive meets; it runs on
    /// the script thread, so it must not wait on the caller.
    ///
    /// `asset` is the script asset's UUID, `TaskInventoryItem.AssetID`. The
    /// engine does not read it; a kill speaks it in the pin's shout, which
    /// carries `ScriptAsset.AssetId` (`PhloxExecutionScheduler.cs` 3475,
    /// Q336).
    ///
    /// `url` is the region's URL module for the session's four URL calls
    /// (`llGetFreeURLs`, `llRequestURL`, `llRequestSecureURL`,
    /// `llReleaseURL` — P4.F3.9, Q373); `None` is the missing module, and
    /// the calls answer the pin's no-module returns
    /// (`LSLSystemAPI.cs` 15393-15422). The bridge runs on the script
    /// thread inside the calls, as the pin's inline shims run
    /// (`SyscallShim.cs` 4397-4428), and the module's `http_request` posts
    /// ride this thread's event queue, not the service lane.
    ///
    /// The started instance is kept by `item` until the thread stops or the
    /// script faults, as the pin keeps the interpreter in `m_AllScripts`;
    /// `ActiveScripts` does not count it. The length is checked before the
    /// source is copied onto that thread, and the copy waits until the
    /// command queue accepts the request. The thread already holding `item`,
    /// or holding [`REGION_HELD`] sessions, is refused before the engine
    /// opens the source.
    ///
    /// `routing` carries the part that stores the item, the item's flags and
    /// the region's engine layout. When the compile refuses a script the
    /// region routes to YEngine, the answer is [`ScheduleError::Refused`]:
    /// the report named the part, the item and the reason once under
    /// [`crate::routing::YENGINE_ONLY_ROUTE`], and the script is not started
    /// or held (D125). Every other failure, including a compile refusal on
    /// another route, is an ordinary error.
    #[allow(clippy::too_many_arguments)]
    pub fn region_start(
        &self,
        item: Uuid,
        asset: Uuid,
        source: &[u8],
        change: i32,
        run: bool,
        sink: RegionSink,
        routing: StartRouting,
        url: Option<Arc<dyn executor::UrlHost>>,
    ) -> Result<RegionStart, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.region_start_async(
            item,
            asset,
            source,
            change,
            false,
            0,
            run,
            false,
            sink,
            routing,
            None,
            None,
            url,
            Box::new(move |result| {
                let _ = reply.send(result);
            }),
        )?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// [`Self::region_start`] with the OSSL gate facts (Q347).
    ///
    /// `facts` are the host and item the pin's gate reads for this session's
    /// gated `os*` calls (`OsslGate.cs` 121): the prim's owner, its position
    /// and the item's identity. The thread holds them for the session and
    /// sets them around every drive; `None` — a caller that holds no facts —
    /// drives with the nil host and no item, which refuses the owner and
    /// creator grants those reads would have answered and leaves the threat
    /// test and the `Allow_` lines standing. The region frame builds them
    /// from the part and the item as it rezzes.
    /// Q432c made the start itself asynchronous, so this synchronous form
    /// rides the same completion and waits for it.
    #[allow(clippy::too_many_arguments)]
    pub fn region_start_with(
        &self,
        item: Uuid,
        asset: Uuid,
        source: &[u8],
        change: i32,
        run: bool,
        sink: RegionSink,
        routing: StartRouting,
        facts: Option<GateFacts>,
    ) -> Result<RegionStart, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.region_start_async(
            item,
            asset,
            source,
            change,
            false,
            0,
            run,
            false,
            sink,
            routing,
            facts,
            None,
            None,
            Box::new(move |result| {
                let _ = reply.send(result);
            }),
        )?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// [`Self::region_start`] without waiting: `done` receives the record on
    /// this thread when the start ran or was refused (Q432c). The region
    /// frame answers its own request loop while a start runs, so a
    /// `state_entry` that makes a scene call is answered instead of the
    /// frame waiting here for the reply it would need to answer with. A
    /// refusal of the admission itself (an oversize source, a full held set,
    /// a full command queue, a stopped thread) comes back as the `Err` of
    /// this call and `done` does not run; once the command is queued,
    /// `done` runs whichever way the start goes.
    ///
    /// `facts` are the OSSL gate's host and item facts for the session
    /// (Q347), which the thread holds for every drive; `None` drives with
    /// the nil host and no item, as [`Self::region_start`] does.
    ///
    /// `post_on_rez` and `start_parameter` are the rez's two load facts
    /// (Q450b): the pin's `PhloxLoadRequest.PostOnRez` and `StartParam`.
    /// A non-zero `post_on_rez` posts `on_rez` with the load — after
    /// `state_entry` and before the arrival changed, the pin's post order
    /// (`PhloxExecutionScheduler.cs` 536-549 at Pin10) — carrying
    /// `start_parameter`, which the instance keeps for `llGetStartParameter`
    /// (Q508's read; the pin does not persist it, SVC-2251). The agent-
    /// inventory rez door passes `0` and true
    /// (`InventoryAccessModule.cs` 1114); a region start passes false and 0,
    /// as [`Self::region_start`] does for its callers.
    ///
    /// `url` is the region's URL module for the session's four URL calls
    /// (P4.F3.9, Q373); `None` is the missing module, and the calls answer
    /// the pin's no-module returns, as they do on [`Self::region_start`].
    ///
    /// `local` is the part's local id, which the frame resolves at the
    /// admission (Q372's review FIX): the reset's HTTP release hands it to
    /// the door with the item, the pin's `RemoveEvents(m_localID, m_itemID,
    /// …)` shape (`LSLSystemAPI.cs` 826 at Pin10). The synchronous wrappers
    /// pass `None` — their callers are the engine's own tests, and a
    /// session without the figure releases nothing at its reset.
    ///
    /// `hold` is Q878's (P4.G12.12a1) loaded-and-held start: `true` is the
    /// item whose stored Running flag is off, which the pin's scheduler loads
    /// and holds without starting it (`PhloxExecutionScheduler.cs` 395-405,
    /// the flag read at 397). It is a second figure and not `run`'s, because
    /// the pin reads the two separately — the flag at 397 and the parcel rule
    /// at 404 — and the session's two states differ: `run` false is the
    /// parcel's pause, which leaves [`RegionHeld::paused`] on and the owner's
    /// flag alone, while `hold` leaves the flag off
    /// ([`RegionHeld::general_enable`]) and the session a member of
    /// [`RegionHeld::held_fresh`], with nothing driven either way. The
    /// synchronous wrappers pass `false`: a held start is the frame's fresh
    /// start's, and it rides the completion.
    #[allow(clippy::too_many_arguments)]
    pub fn region_start_async(
        &self,
        item: Uuid,
        asset: Uuid,
        source: &[u8],
        change: i32,
        post_on_rez: bool,
        start_parameter: i32,
        run: bool,
        hold: bool,
        sink: RegionSink,
        routing: StartRouting,
        facts: Option<GateFacts>,
        local: Option<u32>,
        url: Option<Arc<dyn executor::UrlHost>>,
        done: Box<dyn FnOnce(Result<RegionStart, ScheduleError>) + Send>,
    ) -> Result<(), ScheduleError> {
        let len = u64::try_from(source.len()).unwrap_or(u64::MAX);
        if len > CHUNK_BYTES {
            refuse(
                SCRIPT_CHUNK_BYTES,
                Kind::Hard,
                CHUNK_BYTES,
                len,
                "script.chunk",
            );
            return Err(ScheduleError::Chunk);
        }
        let (body_tx, body_rx) = mpsc::channel();
        self.submit(Command::RegionStart {
            item,
            asset,
            source: body_rx,
            change,
            post_on_rez,
            start_parameter,
            run,
            hold,
            sink,
            routing,
            facts,
            local,
            url,
            done,
        })?;
        // The send fails only once the receiver — which rides inside the
        // queued command — has been dropped, so the command and its `done`
        // are gone and no worker ever answers it; a stopped thread dropping
        // the queue is the common way that happens. Return the error rather
        // than swallowing it, so the frame answers its own hold with the
        // refusal instead of leaving the reply to be dropped.
        if body_tx.send(owned_source(source)).is_err() {
            return Err(ScheduleError::Closed);
        }
        Ok(())
    }

    /// One fresh region start of a loaded prim's LSL item that carries an
    /// imported state document (Q247), and waits for its record.
    ///
    /// `document` is the state document the pin's reader would be handed;
    /// the start reads it the way `processXstate` reads it
    /// ([`crate::plan_document`]) and applies what it placed through the
    /// engine's state import. A document the read refuses does not refuse
    /// the start, with the one exception of P4.15: the failure rides the
    /// [`DocumentStart`], and the script runs the fresh default start the
    /// pin answers a failed read with (`XMRInstCtor.cs` 376-440) — but a
    /// Phlox carried-state envelope refuses the start itself, at every
    /// length the pin's own reader would keep, answering
    /// [`ScheduleError::PhloxEnvelope`] with the script neither reset nor
    /// started empty.
    #[allow(clippy::too_many_arguments)]
    pub fn region_start_document(
        &self,
        item: Uuid,
        asset: Uuid,
        source: &[u8],
        document: &[u8],
        change: i32,
        run: bool,
        sink: RegionSink,
        routing: StartRouting,
        facts: Option<GateFacts>,
        url: Option<Arc<dyn executor::UrlHost>>,
    ) -> Result<DocumentStart, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.region_start_document_async(
            item,
            asset,
            source,
            document,
            change,
            run,
            sink,
            routing,
            facts,
            None,
            url,
            Box::new(move |result| {
                let _ = reply.send(result);
            }),
        )?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// [`Self::region_start_document`] without waiting: `done` receives the
    /// record on this thread when the start ran or was refused, as
    /// [`Self::region_start_async`]'s does (Q432c). A refusal of the
    /// admission itself comes back as the `Err` of this call and `done` does
    /// not run; once the command is queued, `done` runs whichever way the
    /// start goes. A document too large for its bound is not an admission
    /// refusal either: its bytes are never copied — the worker takes the
    /// observed length, answers the reader's own bound refusal, and the
    /// start runs fresh with the failure recorded. The one exception is a
    /// Phlox envelope the pin's own reader would still keep (up to
    /// [`PHLOX_ENVELOPE_MAX_BYTES`]): the head gate classifies it from its
    /// opening tag at admission, the oversized bytes are still never
    /// copied, and the start answers the envelope refusal (P4.15).
    ///
    /// `local` is the part's local id for the reset's HTTP release, as
    /// [`Self::region_start_async`]'s (Q372's review FIX); the synchronous
    /// wrapper passes `None`.
    #[allow(clippy::too_many_arguments)]
    pub fn region_start_document_async(
        &self,
        item: Uuid,
        asset: Uuid,
        source: &[u8],
        document: &[u8],
        change: i32,
        run: bool,
        sink: RegionSink,
        routing: StartRouting,
        facts: Option<GateFacts>,
        local: Option<u32>,
        url: Option<Arc<dyn executor::UrlHost>>,
        done: Box<dyn FnOnce(Result<DocumentStart, ScheduleError>) + Send>,
    ) -> Result<(), ScheduleError> {
        let len = u64::try_from(source.len()).unwrap_or(u64::MAX);
        if len > CHUNK_BYTES {
            refuse(
                SCRIPT_CHUNK_BYTES,
                Kind::Hard,
                CHUNK_BYTES,
                len,
                "script.chunk",
            );
            return Err(ScheduleError::Chunk);
        }
        // The over-bound document is never copied: the bound's purpose is
        // keeping the oversized bytes out of the queue, so the worker takes
        // the observed length and answers the reader's own bound refusal —
        // the start still runs fresh, as every document failure does. The
        // exception is the Phlox envelope the pin's own reader would still
        // keep (up to its cap, `PhloxEngine.cs` 1726-1731): the head gate
        // classifies it from the opening tag alone, and the worker's Phlox
        // arm refuses the start with it (P4.15).
        let doc_len = u64::try_from(document.len()).unwrap_or(u64::MAX);
        let body = if doc_len > DOCUMENT_BYTES {
            if doc_len <= PHLOX_ENVELOPE_MAX_BYTES && phlox_envelope_head(document) {
                DocumentBody::OversizeEnvelope
            } else {
                DocumentBody::Oversize(doc_len)
            }
        } else {
            DocumentBody::Within(document.to_vec())
        };
        let (body_tx, body_rx) = mpsc::channel();
        self.submit(Command::RegionStartDocument {
            item,
            asset,
            body: body_rx,
            change,
            run,
            sink,
            routing,
            facts,
            local,
            url,
            done,
        })?;
        // The send fails only once the receiver — which rides inside the
        // queued command — has been dropped, so the command and its `done`
        // are gone and no worker ever answers it, as in
        // `region_start_async`.
        if body_tx.send((owned_source(source), body)).is_err() {
            return Err(ScheduleError::Closed);
        }
        Ok(())
    }

    /// The record of the last drive of the region-start session `item`
    /// keeps, or `None` when the item is not held. The lifetime readout: a
    /// started script stays held after its start finishes, as the pin's
    /// interpreter stays registered by item id, and a paused one reads
    /// `paused`.
    pub fn region_state(&self, item: Uuid) -> Result<Option<RegionStart>, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::RegionState { item, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)
    }

    /// Post one event to the region-start session `item` keeps (P4.10): the
    /// pin's scene raises a touch or a scale/position change through the
    /// engine, and the scheduler's `ProcessEventQueue` decides whether the
    /// stimulus queues, holds behind the floor's wake or delivers at once.
    /// The decision runs on this thread, and a delivery drives the session's
    /// own post entry. The pin's drop cases answer `Ok` — a paused parcel, a
    /// state without the handler, a full queue — and the error is the item
    /// not held or the engine refusing the drive.
    pub fn region_post(&self, item: Uuid, event: RegionEvent) -> Result<(), ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::RegionPost { item, event, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// Reset the region-start session `item` keeps from outside a drive
    /// (Q850): the pin's queued route, the viewer's reset packet applied on
    /// the scheduler thread between two slices — `ProcessResets`,
    /// `PhloxExecutionScheduler.cs` 3019-3031, from `DoWork` 1365 — and not
    /// its in-call route, which a drive reaches through `ll_reset_script`. The
    /// command runs on this thread's command loop, which only runs between
    /// execute calls, so the reset lands with the script resting and no drive
    /// in flight, the one place the engine's `!mInExecution` holds.
    ///
    /// The answer is `ResetNow`'s own bool: `true` when the session was there
    /// and was reset, `false` when the thread holds no session for `item`, the
    /// pin's `m_AllScripts.TryGetValue` miss (844). The engine's refusal —
    /// a session inside an execute call, which this command's own guarantee
    /// excludes and the shim's guard is the second line of — is the error and
    /// changes nothing.
    ///
    /// Q799 gave this the running flag its `wasStopped` and `wasCrashed`
    /// arms read — [`Self::region_set_enabled`] for the viewer's checkbox
    /// and `llSetScriptState`, [`RegionHeld::terminated`] for the engine's
    /// kill — so a reset of a stopped script leaves it stopped and a reset
    /// of a crashed one starts it again, as `ResetNow` 860 and 861-867 do. The
    /// packet that raises it and the `Scene.ProcessScriptReset` route are
    /// still to come: the viewer's packets are Q846's and the three
    /// name-taking calls are Q509a's.
    pub fn region_reset(&self, item: Uuid) -> Result<bool, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::RegionReset {
            item,
            reply: Some(reply),
        })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// Queue the reset of `item` without waiting for it (Q846's review FIX):
    /// the pin's `ResetScript` (`PhloxExecutionScheduler.cs` 785-790), which
    /// enqueues the item id on `m_PendingResets`, wakes the scheduler through
    /// `m_WorkArrived()` and returns void. [`Self::region_reset`] is the same
    /// command with an answer, and the answer is what a caller that owns both
    /// threads can afford and the region frame cannot: the reset runs the
    /// engine's listen release and permission end through the scene bridge,
    /// and each of those waits for the frame to acknowledge it, so a frame
    /// waiting here waits behind a call that can only be answered by the frame
    /// itself. The region's viewer packet takes this door, and the void return
    /// of `Scene.PacketHandlers.ProcessScriptReset` (`Scene.PacketHandlers.cs`
    /// 480-491) is what it answers.
    ///
    /// The only error is the command queue's: [`ScheduleError::Backlog`] when
    /// the queue already holds [`COMMAND_QUEUE`] commands and
    /// [`ScheduleError::Closed`] when the thread has stopped. What the reset
    /// makes of the item is not returned at all — the pin's enqueue takes an id
    /// and learns nothing, and an item this thread holds no session for passes
    /// as its `m_AllScripts` miss does — while an engine refusal is reported on
    /// this thread's own log, where [`Self::region_reset`] would have answered
    /// it.
    pub fn queue_region_reset(&self, item: Uuid) -> Result<(), ScheduleError> {
        self.submit(Command::RegionReset { item, reply: None })
    }

    /// What the pin's scheduler answers about the item `item`'s session
    /// (Q799): `GetScriptRunning`, `IsTerminated`, `IsParcelPaused` and
    /// `IsLoaded` (`PhloxExecutionScheduler.cs` 924-961), and the owner's
    /// flag itself beside them. `None` is an item this thread holds no
    /// session for, which answers the pin's four `false`s for an item its
    /// scheduler does not run.
    ///
    /// The read runs on the script thread, between two drives, so it sees
    /// the session as its last applied request and drive left it: a start
    /// or stop asked for through [`Self::region_set_enabled`] and not yet
    /// applied answers first, which is the pin's own order
    /// (`GetScriptRunning` 931-936, whose comment gives the reason — this
    /// thread applies a request before it drops the entry).
    pub fn region_lifecycle(&self, item: Uuid) -> Result<Option<ScriptLifecycle>, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::RegionLifecycle {
            item,
            answer: LifecycleAnswer::Channel(reply),
        })?;
        rx.recv().map_err(|_| ScheduleError::Closed)
    }

    /// Ask for the item `item`'s lifecycle and hand the answer to `sink` when
    /// this thread is ready, without the asker waiting (Q846's review FIX).
    ///
    /// The pin's `GetScriptRunning` (`PhloxExecutionScheduler.cs` 924-939) is a
    /// lock read on the calling thread: the viewer's packet reaches it from the
    /// scene's own thread and the scheduler's `m_AllScriptsLock` is the only
    /// thing between them, so there is no hop and nothing to wait for.
    /// Ferroan's sessions belong to this thread, so the same read is a command,
    /// and a command from the frame would put the frame's reply behind a drive
    /// that may itself be waiting for the frame — the reset's listen release
    /// and permission end, and every LSL scene call, are frame round trips. The
    /// sink is how the frame stays available while the read completes: it runs
    /// on this thread, between two drives, with the answer, and the asker has
    /// already returned.
    ///
    /// The cost of the hop is recorded, not hidden: the answer arrives after
    /// this thread's command loop takes the command, so a viewer's checkbox
    /// reads a session as its last applied drive left it and the reply can
    /// arrive a frame or two after the pin's would. An item this thread holds
    /// no session for answers `None` to the sink, which is the pin's
    /// `HasScript` false and the no-reply case the viewer's read already has.
    ///
    /// The only error is the command queue's, as [`Self::queue_region_reset`]'s
    /// is. A sink that panics takes this thread with it, as every command body
    /// does; the frame's own sink sends one packet and cannot fail.
    pub fn ask_region_lifecycle(
        &self,
        item: Uuid,
        sink: impl FnOnce(Option<ScriptLifecycle>) + Send + 'static,
    ) -> Result<(), ScheduleError> {
        self.submit(Command::RegionLifecycle {
            item,
            answer: LifecycleAnswer::Sink(Box::new(sink)),
        })
    }

    /// Ask for the item `item`'s session to be started or stopped (Q799):
    /// the pin's `ChangeEnabledStatus` (`PhloxExecutionScheduler.cs`
    /// 774-783), which records the request on the scheduler's queue and
    /// wakes it rather than applying it, so the answer to
    /// [`Self::region_lifecycle`] taken before the next pass is the request
    /// and not the flag. The apply is `ProcessEnableDisable`'s
    /// (`ApplyEnableDisable` 2038-2075), on the script thread between two
    /// drives: a stop takes the session off the run queue and the sleep
    /// heap and turns the owner's flag off, and a start turns it on and
    /// puts the session back (`StartAfterStop` 2104-2135). An enable on a
    /// script the engine ended runs [`Self::region_reset`] instead, which is
    /// the pin's own route for restarting a crashed script (2043-2046).
    ///
    /// The reply is whether the session was there to ask about: `false` for
    /// an item this thread holds no session for, which the pin's
    /// `ChangeEnabledStatus` also answers silently — it enqueues for an item
    /// id and its `ProcessEnableDisable` drops the entry when no interpreter
    /// carries it.
    ///
    /// This is the general-enable door, the one the viewer's Running
    /// checkbox takes: it changes the owner's flag and leaves the item's
    /// stored `ScriptRunning` alone, as `EventManager.TriggerStartScript` →
    /// `PhloxEngine.OnStartScript` → `ChangeEnabledStatus` does
    /// (`PhloxEngine.cs` 1010-1014) without reaching
    /// `SetItemRunningFlag` (1000-1008). `llSetScriptState` changes both,
    /// and that door is Q509a's.
    pub fn region_set_enabled(&self, item: Uuid, enable: bool) -> Result<bool, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::RegionSetEnabled {
            item,
            enable,
            reply: Some(reply),
        })?;
        rx.recv().map_err(|_| ScheduleError::Closed)
    }

    /// Queue the start or stop of `item` without waiting for it (Q846's review
    /// FIX). [`Self::region_set_enabled`] carries the same command with an
    /// answer; the pin's `ChangeEnabledStatus` (`PhloxExecutionScheduler.cs`
    /// 774-783) carries none — it takes the `m_EnableDisableQueue` lock, records
    /// the request with its sequence, writes `m_PendingEnable`, calls
    /// `m_WorkArrived()` and returns void, so the region frame has nothing to
    /// wait for and waiting here would put the frame behind a drive that may
    /// itself be waiting for the frame.
    ///
    /// The only error is the command queue's, as [`Self::queue_region_reset`]'s
    /// is. Whether the session was there is not returned at all: the pin
    /// enqueues for an id and its `ProcessEnableDisable` drops the entry when no
    /// interpreter carries it, and the `false` [`Self::region_set_enabled`]
    /// answers has no queued counterpart.
    pub fn queue_region_set_enabled(&self, item: Uuid, enable: bool) -> Result<(), ScheduleError> {
        self.submit(Command::RegionSetEnabled {
            item,
            enable,
            reply: None,
        })
    }

    /// Test-only injection seam (Q630a): write `seconds` as the held
    /// session's engine sleep without the host-glue mark — the shape the
    /// engine's slowness punishment has at the engine's `getSleep()`.
    /// Under the drive's work clock nothing natural writes an unmarked
    /// sleep (`docs/found/Q630a.md`), so this is the seam the committed
    /// test feeds the drive's drop path with: the command runs between
    /// drives, and the next drive that does not clear the sleep first
    /// (the posted-event entry) must drop it at the top of its first
    /// slice, never reporting or serving it as the script's own park.
    /// Production never calls this; it exists so the discrimination has a
    /// test that fails when the gate is deleted. A duration that is not
    /// finite and positive, or an item the thread does not hold, is an
    /// error and changes nothing.
    pub fn inject_unmarked_sleep(&self, item: Uuid, seconds: f32) -> Result<(), ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::InjectUnmarkedSleep {
            item,
            seconds,
            reply,
        })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// The minimum event delay state of the region-start session `item`
    /// keeps, or `None` when the item is not held (P4.10): the floor, the
    /// armed deadline, the window's held events, the wakes on the heap, the
    /// trace log and whether the session is waiting — the pin's
    /// `RunState.Waiting` counterpart and the pin's harness taps' readout.
    pub fn region_delay(&self, item: Uuid) -> Result<Option<RegionDelay>, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::RegionDelayState { item, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)
    }

    /// Register the body an LSL function's lane call runs (P4.21). The body
    /// is the seam the service wiring sits behind: a lane call to a function
    /// with no registered body faults the script's session. The registration
    /// is applied on the script thread, so no later command can park in the
    /// function before it.
    pub fn lane_register(
        &self,
        function: &str,
        registration: LaneRegistration,
    ) -> Result<(), StatsError> {
        let (reply, rx) = mpsc::channel();
        self.submit_stats(Command::LaneRegister {
            function: function.to_owned(),
            registration,
            reply,
        })?;
        rx.recv().map_err(|_| StatsError::Closed)
    }

    /// Step the lane and report its readout (P4.21): the deadline sweep runs
    /// and every posted return is applied before the stats are taken. The
    /// test seam for the deadline, as the pin's oracle harness steps its
    /// frozen clock by hand (`Clock.SetSourceForTesting`).
    pub fn lane_step(&self) -> Result<LaneStats, StatsError> {
        let (reply, rx) = mpsc::channel();
        self.submit_stats(Command::LaneStep { reply })?;
        rx.recv().map_err(|_| StatsError::Closed)
    }

    /// The lane's readout, without stepping it (P4.21).
    pub fn lane_stats(&self) -> Result<LaneStats, StatsError> {
        let (reply, rx) = mpsc::channel();
        self.submit_stats(Command::LaneStats { reply })?;
        rx.recv().map_err(|_| StatsError::Closed)
    }

    /// Post one listen event to the held region-start session `item`
    /// (Q836's production seam): the frame's listen delivery posts the event
    /// every matching registration made, and P4.6's recording drives ride the
    /// same post. The event joins the session's posted queue under the
    /// queue's own admission, and the session is runnable for its next drive.
    ///
    /// Unlike the waits it replaced this never blocks (D6, D39). The frame
    /// posts while the script thread sits inside a scene call whose answer the
    /// frame owes, and the command loop only runs between execute calls, so a
    /// wait for admission would deadlock the call in flight; the send is the
    /// queue's own `try_send`, a full queue is [`ScheduleError::Backlog`] the
    /// caller reports, and two lines of one speaker keep their order because
    /// one command queue is FIFO. An item the thread does not hold is dropped
    /// on the command loop, as the pin's `PostScriptEvent` answers false.
    ///
    /// The name and the message are the engine's own event caps —
    /// `FERROAN_EXECUTOR_POST_NAME_BYTES` and `FERROAN_EXECUTOR_POST_MESSAGE_BYTES`
    /// in `ferroan_executor.h` 92-93, which the shim refuses a longer event at —
    /// and a longer one is refused before the copy. The pin bounds nothing on
    /// the listen path; these two are Ferroan's bounds on outside input and the
    /// only two numbers the engine's own head can carry. They are one number
    /// and one id, because the store admits a delivered speaker name and a
    /// message to that same bound, `LISTEN_TEXT_BYTES`, before it posts: a post
    /// under it refuses at the engine a name or a line the match already
    /// admitted, which the frame logs and drops
    /// (`crates/ferroan-scene/src/frame/scene_listen.rs`), and one id holds
    /// both halves (`script.listen-text-bytes`). Neither is the chat name
    /// field's 255 or `CapChatBytes`'s 1,024, which cut the viewer's name
    /// field and an outbound `llSay` (`LSLSystemAPI.cs` 1541, 1563, 1570 at
    /// Pin10) and not what a script hears, and drop what the pin delivers.
    pub fn post_listen(
        &self,
        item: Uuid,
        channel: i32,
        name: &[u8],
        key: [u8; 16],
        message: &[u8],
    ) -> Result<(), ScheduleError> {
        let name_len = u64::try_from(name.len()).unwrap_or(u64::MAX);
        if name_len > count(POST_LISTEN_NAME_BYTES) {
            refuse(
                SCRIPT_LISTEN_TEXT_BYTES,
                Kind::Hard,
                count(POST_LISTEN_NAME_BYTES),
                name_len,
                "listen-post",
            );
            return Err(ScheduleError::Engine(
                "listen name exceeds the cap".to_owned(),
            ));
        }
        let message_len = u64::try_from(message.len()).unwrap_or(u64::MAX);
        if message_len > count(POST_MESSAGE_BYTES) {
            refuse(
                SCRIPT_LISTEN_TEXT_BYTES,
                Kind::Hard,
                count(POST_MESSAGE_BYTES),
                message_len,
                "listen-post",
            );
            return Err(ScheduleError::Engine(
                "listen message exceeds the cap".to_owned(),
            ));
        }
        self.submit(Command::PostListen {
            item,
            post: ListenPost {
                channel,
                name: name.to_vec(),
                key,
                message: message.to_vec(),
            },
        })?;
        Ok(())
    }

    /// Post one `remote_data` event to the held region-start session `item`
    /// (Q443's pump seam): the frame posts the module's completed inbound
    /// requests and outbound answers, and the open's own body posts the
    /// channel event, through here.
    ///
    /// Unlike [`ScriptThread::post_listen`] this never waits. The frame
    /// posts while the script thread sits inside a scene call whose answer
    /// the frame owes, and the command loop only runs between execute
    /// calls, so a wait for admission would deadlock the call in flight;
    /// the send is the queue's own `try_send`, and a full queue is
    /// [`ScheduleError::Backlog`] the caller can log. An item the thread
    /// does not hold is dropped on the command loop, as the pin's
    /// `PostScriptEvent` answers false and its pump ignores the answer
    /// (`XmlRequest.cs` 121-126).
    ///
    /// The caps are Ferroan's own bounds on outside input, not the pin's:
    /// the channel and message id at most [`POST_KEY_BYTES`] bytes and the
    /// data at most [`POST_DATA_BYTES`], refused before the command queues
    /// and reported under `script.remote-data-post-bytes`. The kind must be
    /// one of the three the pin posts — 1 the channel opened, 2 an inbound
    /// request, 3 an outbound answer (`LSLSystemAPI.cs` 15497,
    /// `XmlRequest.cs` 78 and 100); any other value is a caller fault and is
    /// refused without a readout, the shape of the not-held refusal.
    pub fn post_remote_data(&self, item: Uuid, post: RemoteDataPost) -> Result<(), ScheduleError> {
        if !matches!(post.kind, 1..=3) {
            return Err(ScheduleError::Engine(
                "remote_data event kind is not one the pin posts".to_owned(),
            ));
        }
        let channel_len = u64::try_from(post.channel.len()).unwrap_or(u64::MAX);
        if channel_len > count(POST_KEY_BYTES) {
            refuse(
                SCRIPT_REMOTE_DATA_POST,
                Kind::Hard,
                count(POST_KEY_BYTES),
                channel_len,
                "remote-data-post",
            );
            return Err(ScheduleError::Engine(
                "remote_data channel exceeds the cap".to_owned(),
            ));
        }
        let message_len = u64::try_from(post.message_id.len()).unwrap_or(u64::MAX);
        if message_len > count(POST_KEY_BYTES) {
            refuse(
                SCRIPT_REMOTE_DATA_POST,
                Kind::Hard,
                count(POST_KEY_BYTES),
                message_len,
                "remote-data-post",
            );
            return Err(ScheduleError::Engine(
                "remote_data message id exceeds the cap".to_owned(),
            ));
        }
        let sdata_len = u64::try_from(post.sdata.len()).unwrap_or(u64::MAX);
        if sdata_len > count(POST_DATA_BYTES) {
            refuse(
                SCRIPT_REMOTE_DATA_POST,
                Kind::Hard,
                count(POST_DATA_BYTES),
                sdata_len,
                "remote-data-post",
            );
            return Err(ScheduleError::Engine(
                "remote_data data exceeds the cap".to_owned(),
            ));
        }
        self.submit(Command::PostRemoteData { item, post })
    }

    /// Post one `http_response` event to the held region-start session `item`
    /// (Q372's pump seam): the frame's HTTP pump posts every completed
    /// request the module's completed queue holds, to every script of the
    /// prim the request belongs to, through here.
    ///
    /// Like [`ScriptThread::post_remote_data`] this never waits: the frame
    /// posts while the script thread may sit inside a scene call, and a wait
    /// for admission would deadlock the call in flight. An item the thread
    /// does not hold is dropped on the command loop, as the pin's
    /// `PostObjectEvent` answers false and the pump ignores it
    /// (`HttpRequest.cs` 102-110).
    ///
    /// The caps are Ferroan's own bounds on outside input, not the pin's: the
    /// request id at most [`POST_KEY_BYTES`] bytes — every path that posts
    /// one carries the module's `UUID.Random()` text, 36 characters — and the
    /// body at most [`POST_HTTP_BODY_BYTES`], the module's own default
    /// `HTTP_BODY_MAXLENGTH` cap reused, refused before the command queues and
    /// reported under `script.http-response-post-bytes`. The readout's
    /// observed value is the byte length that would have been copied.
    pub fn post_http_response(
        &self,
        item: Uuid,
        post: HttpResponsePost,
    ) -> Result<(), ScheduleError> {
        let id_len = u64::try_from(post.request_id.len()).unwrap_or(u64::MAX);
        if id_len > count(POST_KEY_BYTES) {
            refuse(
                SCRIPT_HTTP_RESPONSE_POST,
                Kind::Hard,
                count(POST_KEY_BYTES),
                id_len,
                "http-response-post",
            );
            return Err(ScheduleError::Engine(
                "http_response request id exceeds the cap".to_owned(),
            ));
        }
        let body_len = u64::try_from(post.body.len()).unwrap_or(u64::MAX);
        if body_len > count(POST_HTTP_BODY_BYTES) {
            refuse(
                SCRIPT_HTTP_RESPONSE_POST,
                Kind::Hard,
                count(POST_HTTP_BODY_BYTES),
                body_len,
                "http-response-post",
            );
            return Err(ScheduleError::Engine(
                "http_response body exceeds the cap".to_owned(),
            ));
        }
        self.submit(Command::PostHttpResponse { item, post })
    }

    /// Post one inbound `http_request` event to the held region-start session
    /// `item` (Q844a): the region's URL listener posts the request's id, its
    /// method and its body to the script that asked for the URL, as the pin's
    /// `HttpRequestHandler` posts them through
    /// `url.engine.PostScriptEvent(url.itemID, "http_request", …)`
    /// (`UrlModule.cs` 807 at Pin10 `7dbaf74dd6`). The post rides the session's
    /// posted queue, as the pin's does: `PostScriptEvent` hands the event to
    /// the scheduler's `PostEvent`, which appends it to the one `EventQueue`
    /// every event of that script shares (`PhloxEngine.cs` 1773-1797 into
    /// `RuntimeState.cs` 482 at Pin10) and delivers oldest-first
    /// (`PhloxExecutionScheduler.cs` 1527). The engine's URL events carry only
    /// the grant and the denial a call answers (Q844a), so an inbound request
    /// runs in arrival order against the script's other events and its depth
    /// and its drop count are the posted queue's, `script.event-queue`.
    ///
    /// Like [`ScriptThread::post_http_response`] this never waits: the listener
    /// runs on a tokio task while the script thread may sit inside a call, and
    /// a wait for admission would hold the client's connection for it. An item
    /// the thread does not hold is dropped on the command loop.
    ///
    /// The caps are Ferroan's own bounds on outside input, not the pin's: the
    /// request id and the method at most [`POST_KEY_BYTES`] bytes each — the id
    /// is the poll service's `UUID.Random()` text, 36 characters, and the method
    /// is the short text the server read off the request line — and the body at
    /// most [`POST_HTTP_REQUEST_BODY_BYTES`], the URL module's own inbound cap
    /// reused, refused before the command queues and reported under
    /// `script.http-request-post-bytes`. The readout's observed value is the
    /// byte length that would have been copied. The same three numbers are the
    /// shim's boundary caps, so a post that reaches it is always within them.
    pub fn post_http_request(
        &self,
        item: Uuid,
        post: HttpRequestPost,
    ) -> Result<(), ScheduleError> {
        for (name, len, cap) in [
            (
                "http-request id",
                u64::try_from(post.request_id.len()).unwrap_or(u64::MAX),
                count(POST_KEY_BYTES),
            ),
            (
                "http-request method",
                u64::try_from(post.method.len()).unwrap_or(u64::MAX),
                count(POST_KEY_BYTES),
            ),
            (
                "http-request body",
                u64::try_from(post.body.len()).unwrap_or(u64::MAX),
                count(POST_HTTP_REQUEST_BODY_BYTES),
            ),
        ] {
            if len > cap {
                refuse(
                    SCRIPT_HTTP_REQUEST_POST,
                    Kind::Hard,
                    cap,
                    len,
                    "http-request-post",
                );
                return Err(ScheduleError::Engine(format!("{name} exceeds the cap")));
            }
        }
        self.submit(Command::PostHttpRequest { item, post })
    }

    /// Post one touch or collision object event to the held region-start
    /// session `item` (Q272's stimulus seam): the region's grab path posts
    /// the three touch kinds — a grab update as `touch` with
    /// `grab_update: true` — and the scene's collision triggers post the six
    /// collision and land kinds, once the wiring rows land. The command
    /// runs the pin's `ProcessEventQueue` rules for the post
    /// (`PhloxExecutionScheduler.cs` 1809-1813): a grab update folds onto
    /// the touch repeat already waiting and never becomes a second event,
    /// the touch sequence's hooks run before the queue, and the event joins
    /// the queue under its depth rules and makes the session runnable.
    ///
    /// The caps are Ferroan's own bounds on outside input, not the pin's:
    /// the detect record count at most [`POST_DETECT_RECORDS`] and each
    /// record's key, owner and group at [`POST_DETECT_KEY_BYTES`] and its
    /// name at [`POST_DETECT_NAME_BYTES`], refused before the command
    /// queues and reported under `script.object-post-detect`; the readout's
    /// observed value is the quantity that tripped the bound: the record
    /// count, or the length of the first field past its cap, walked in key,
    /// owner, group and name order. Every post's ground position must be
    /// finite — the head carries the post's vector for all nine kinds, and
    /// the floats cross the boundary into the engine's vector push — and a
    /// `grab_update` flag on any event but `touch` is a caller fault; both
    /// refusals carry no readout, the shape the `remote_data` kind check
    /// takes. An item the thread does not hold is refused: the caller is
    /// the region's own wiring, unlike the pump's posts the pin drops
    /// silently.
    pub fn post_object(&self, item: Uuid, post: ObjectPost) -> Result<(), ScheduleError> {
        validate_object_post(&post)?;
        let (reply, rx) = mpsc::channel();
        self.submit(Command::PostObject { item, post, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// Route one viewer touch to the scripts of the parts it touches (Q837's
    /// stimulus seam): the region's grab path posts `touch_start`, `touch`
    /// and `touch_end` through here, one post per viewer packet, with the
    /// route naming the touched part and — when the pin's pass rule carries
    /// the touch to it — its root. The arm runs the pin's `ProcessObjectGrab`
    /// gate and pass rule (`Scene.PacketHandlers.cs` 315-429 at Pin10
    /// `7dbaf74dd6`) — the touched part's scripts take the post when any of
    /// them subscribes the event, the root takes it when the touched part did
    /// not handle it or the part carries `llPassTouches`, and each part posts
    /// to every held item of it in inventory order, as `DrainPrimLane` does
    /// (`PhloxEngine.cs` 2036-2044) — and then the pin's queue rules for
    /// every post it admits, as [`ScriptThread::post_object`] does for one
    /// item.
    ///
    /// As [`ScriptThread::post_dataserver`] this never waits: the frame posts
    /// from inside the scene call's answer, so a wait for admission would
    /// deadlock the call in flight; the send is the queue's own `try_send`,
    /// and a full queue is [`ScheduleError::Backlog`] the caller can log. The
    /// caps are [`ScriptThread::post_object`]'s and reported under the same
    /// `script.object-post-detect` id: one touch post carries the toucher's
    /// one detect record, and the record's texts ride the same caps.
    pub fn post_object_touch(
        &self,
        route: ObjectTouchRoute,
        post: ObjectPost,
    ) -> Result<(), ScheduleError> {
        validate_object_post(&post)?;
        self.submit(Command::PostObjectTouch { route, post })
    }

    /// The posted-object-event log of the held region-start session `item`,
    /// or `None` when the item is not held (Q272's observation seam): what
    /// each touch or collision event became — ran, dropped or folded — with
    /// the detect records it carried and the arguments its post carried, in
    /// completion order, since the last readout. The readout drains the log
    /// and the cut count, as the permission sessions' run readback drains
    /// theirs.
    pub fn posted_events(&self, item: Uuid) -> Result<Option<PostedEvents>, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::PostedEvents { item, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)
    }

    /// Post one `dataserver` event to the held region-start session `item`
    /// (Q375's fetch-answer seam): the region's notecard fan-out posts the
    /// answer to every script of the prim once its fetch lands, the asker's
    /// copy and the marked others' alike, through here.
    ///
    /// As [`ScriptThread::post_remote_data`] this never waits, for the
    /// reason it states: the frame posts while the script thread may sit
    /// inside a scene call whose answer the frame owes, so a wait for
    /// admission would deadlock the call in flight; the send is the queue's
    /// own `try_send`, and a full queue is [`ScheduleError::Backlog`] the
    /// caller can log. An item the thread does not hold is dropped on the
    /// command loop, as the pin's `PostScriptEvent` answers false when the
    /// item is not registered and the fan-out moves on
    /// (`PhloxEngine.cs` 2155-2163 at Pin10).
    ///
    /// The cap is Ferroan's own bound, not the pin's: the fan-out posts the
    /// answer's text whole, and the text's own bound is the notecard the
    /// answer came from. [`POST_DATASERVER_BYTES`] refuses a longer one
    /// before the command queues, reported under
    /// `script.dataserver-post-bytes`; the readout's observed value is the
    /// byte length that would have been copied. The notecard fan-out checks
    /// the same bound before it copies the answer for each script, so one
    /// over-bound answer reports once rather than once per script; this
    /// check stays as the API's own backstop for any other caller.
    pub fn post_dataserver(&self, item: Uuid, post: DataserverPost) -> Result<(), ScheduleError> {
        let data_len = u64::try_from(post.data.len()).unwrap_or(u64::MAX);
        if data_len > count(POST_DATASERVER_BYTES) {
            refuse(
                SCRIPT_DATASERVER_POST,
                Kind::Hard,
                count(POST_DATASERVER_BYTES),
                data_len,
                "dataserver-post",
            );
            return Err(ScheduleError::Engine(
                "dataserver data exceeds the cap".to_owned(),
            ));
        }
        self.submit(Command::PostDataserver { item, post })
    }

    /// Post one target event to the held region-start session `item`
    /// (Q466's check seam): the frame's target check posts the `at_target`
    /// of every reached position target and the `at_rot_target` of every
    /// reached rotation target to the target's own script, and one
    /// `not_at_target` or `not_at_rot_target` to every script that missed
    /// at least one of its kind — the posts the pin's `CheckAtTargets`
    /// raises through `EventManager.Trigger*TargetEvent`
    /// (`SceneObjectGroup.cs` 6389-6479 at Pin10 `7dbaf74dd6`, the four
    /// triggers at 6420, 6428, 6467 and 6475; `PhloxEngine.cs` 1560-1586).
    /// The command runs the pin's queue rules for the post and makes the
    /// session runnable, as [`ScriptThread::post_dataserver`]'s does; an
    /// item the thread does not hold is dropped on the command loop, as the
    /// pin's `PostScriptEvent` drops a post to an item it no longer knows.
    ///
    /// The finiteness rule is [`ScriptThread::post_object`]'s ground position's:
    /// every float the posted kind carries must be finite — the head crosses the
    /// boundary into the engine's vector and rotation pushes. A NaN answers the
    /// pin's comparisons false at `SceneObjectGroup.cs` 6401 and 6448 and posts
    /// no `at` event; an infinity answers `inf <= inf` true, is reached, and
    /// posts a non-finite pair this turns away, so the walk reports the refusal
    /// through `script.targets-nonfinite-post` and not by logging it — the pin
    /// serves the event, and [found/Q466.md](../../../docs/found/Q466.md) §1.7
    /// records the divergence. The two `not_at` kinds post no arguments
    /// (`PhloxEngine.cs` 1570 and 1584); the unused pair of the two `at` kinds is
    /// unchecked, the shim pushing only the pair the index names.
    pub fn post_target(&self, item: Uuid, post: TargetPost) -> Result<(), ScheduleError> {
        match post.event {
            TargetEvent::AtTarget => {
                if !post
                    .target
                    .into_iter()
                    .chain(post.pos)
                    .all(|c| c.is_finite())
                {
                    return Err(ScheduleError::Engine(
                        "the post's target positions are not finite".to_owned(),
                    ));
                }
            }
            TargetEvent::AtRotTarget => {
                if !post
                    .target_rot
                    .into_iter()
                    .chain(post.rot)
                    .all(|c| c.is_finite())
                {
                    return Err(ScheduleError::Engine(
                        "the post's target rotations are not finite".to_owned(),
                    ));
                }
            }
            TargetEvent::NotAtTarget | TargetEvent::NotAtRotTarget => {}
        }
        self.submit(Command::PostTarget { item, post })
    }

    /// Hand the held region-start session `item` one DEBUG_CHANNEL say the
    /// frame owes it outside a call (Q375's fetch-failure shout). The pin
    /// runs that shout on the thread pool's own thread — `ShoutError` with
    /// no pause and no event (`LSLSystemAPI.cs` 426, 437) — and the session
    /// hears it through the same sink its calls' says ride; this does the
    /// same, the text arriving already cut to the chat's bound and prefixed
    /// as the pin's `ShoutError` cuts and prefixes it (`script_error_shout`
    /// in `crates/ferroan-scene/src/notecard.rs` does the cutting).
    ///
    /// As [`ScriptThread::post_dataserver`] this never waits and an item the
    /// thread does not hold is dropped on the command loop: the session's
    /// fetch died with it, and the pin's shout — which names only the card —
    /// has nowhere to land either.
    pub fn post_shout(&self, item: Uuid, text: String) -> Result<(), ScheduleError> {
        self.submit(Command::PostShout { item, text })
    }

    /// Post one `link_message` event to the held region-start session `item`
    /// (Q243's delivery seam): the region posts one to every script of the
    /// targeted prim, as the pin's `PostObjectEvent` posts to the prim's lane
    /// and `DrainPrimLane` to every LSL item in it (`PhloxEngine.cs`
    /// 1968-2043), and this is one of those posts. The event carries the
    /// pin's four values and the empty detect array the call builds
    /// (`LSLSystemAPI.cs` 3081-3083), joins the session's posted queue under
    /// the queue's own admission, and makes the session runnable for its next
    /// drive. A state with no `link_message` handler drops it at the delivery
    /// point, as the pin's `FindEventHandler` null does
    /// (`PhloxExecutionScheduler.cs` 1811).
    ///
    /// Unlike [`ScriptThread::post_listen`] this never waits, for the reason
    /// [`ScriptThread::post_remote_data`] states: the post happens while the
    /// script thread may sit inside a scene call whose answer the frame owes,
    /// and a wait for admission would deadlock that call. An item the thread
    /// does not hold is dropped on the command loop, as the pin's
    /// `PostScriptEvent` answers false for an item the scheduler does not run
    /// and its callers ignore the answer.
    ///
    /// The `str` is bounded before the command queues, under
    /// `script.link-message-bytes`; the `id`'s key text is bounded the same
    /// way, under `script.scene-key-bytes` — the key text cap the scene
    /// boundary already enforced where the call crossed it, enforced here on
    /// every post the thread takes, so the head the drive hands the engine
    /// always carries a text the boundary's own check would have answered. The
    /// two integers are the caller's own.
    pub fn post_link_message(
        &self,
        item: Uuid,
        post: LinkMessagePost,
    ) -> Result<(), ScheduleError> {
        let text_len = u64::try_from(post.text.len()).unwrap_or(u64::MAX);
        if text_len > count(POST_LINK_TEXT_BYTES) {
            refuse(
                SCRIPT_LINK_MESSAGE_POST,
                Kind::Hard,
                count(POST_LINK_TEXT_BYTES),
                text_len,
                "link-message-post",
            );
            return Err(ScheduleError::Engine(
                "link_message text exceeds the cap".to_owned(),
            ));
        }
        let key_len = u64::try_from(post.key.len()).unwrap_or(u64::MAX);
        if key_len > count(POST_KEY_BYTES) {
            refuse(
                SCRIPT_SCENE_KEY_BYTES,
                Kind::Hard,
                count(POST_KEY_BYTES),
                key_len,
                "script.scene",
            );
            return Err(ScheduleError::Engine(
                "link_message key text exceeds the cap".to_owned(),
            ));
        }
        self.submit(Command::PostLinkMessage { item, post })
    }

    /// Post one `changed` event to the held region-start session `item`
    /// (Q507's channel): the frame posts a part's changed mask to every LSL
    /// script of the part when a write fires the pin's
    /// `TriggerScriptChangedEvent` (`SceneObjectPart.cs` 4751-4756), as the
    /// pin's `DrainPrimLane` posts to every `LSLText` item.
    ///
    /// The never-wait shape of [`ScriptThread::post_remote_data`], for the
    /// same reason: the frame posts while the script thread may sit inside a
    /// scene call the frame owes, so a wait for admission would deadlock the
    /// call in flight; a full queue is [`ScheduleError::Backlog`] the caller
    /// can log, and an item the thread does not hold is dropped, as the pin's
    /// `PostScriptEvent` answers false.
    ///
    /// A script whose state has no `changed()` handler drops the event at
    /// delivery, as the pin's `FindEventHandler` does. The frame does not
    /// track the per-script changed subscriptions the pin's part-level
    /// aggregate gate reads (`SceneObjectPart.cs` 4755's
    /// `ScriptEvents & scriptEvents.changed`), so a part whose scripts
    /// subscribe to none still gets the posts and the deliveries drop them —
    /// the settled queue reads the same, and only a transient one differs.
    pub fn post_changed(&self, item: Uuid, change: i32) -> Result<(), ScheduleError> {
        self.submit(Command::PostChanged { item, change })
    }

    /// Post one `control` event to the held region-start session `item`
    /// (Q475's channel): the viewer's control input — the agent's key and
    /// the held and edge flag words — for the scripts holding the controls,
    /// as the pin's `SendControlsToScripts` posts them per registered script
    /// (`ScenePresence.cs` 6679-6740).
    ///
    /// The never-wait shape of [`ScriptThread::post_remote_data`], and an
    /// item the thread does not hold is dropped, as the pin's
    /// `PostScriptEvent` answers false. A control whose change word is zero
    /// — the viewer repeating held keys, nothing new — is dropped on the
    /// command loop while a control already waits, as the pin's admission
    /// drops it (`IsNullChangeControl` + `ControlQueued`,
    /// `PhloxExecutionScheduler.cs` 1860-1865 and 2000-2008); the pin posts
    /// the same zero-change control when no control waits, and so does this.
    pub fn post_control(&self, item: Uuid, post: ControlPost) -> Result<(), ScheduleError> {
        self.submit(Command::PostControl { item, post })
    }

    /// Post one damage event to the held region-start session `item` (Q474's
    /// channel): the region's damage delivery posts `on_damage` and
    /// `final_damage` to every script on every worn attachment, as the pin's
    /// `PhloxEngine` posts them from the door's two raises
    /// (`PhloxEngine.cs` 1871-1911 at Pin10 `7dbaf74dd6`).
    ///
    /// The never-wait shape of [`ScriptThread::post_control`] and the same
    /// reason it states: the frame posts while a script thread may sit inside
    /// a scene call the frame owes. The completion the door's bounded wait
    /// counts is the post's own: the command loop signals it on every path
    /// that does not queue the post (an item the thread does not hold, an
    /// admission drop), and the delivery signals it where the head's handler
    /// finishes or drops, as the pin's `Completed` callback and its drop
    /// signals do (`PhloxExecutionScheduler.cs` 1751-1864,
    /// `RuntimeState.cs` 422). A `final_damage` post carries no completion:
    /// the pin waits on neither (1899-1911).
    pub fn post_damage(&self, item: Uuid, post: DamagePost) -> Result<(), ScheduleError> {
        self.submit(Command::PostDamage { item, post })
    }

    /// Post one `object_rez` event to the held region-start session `item`
    /// (Q450c's channel): the rezzed object's root key, the one value the
    /// pin's `PostObjectRez` posts (`LSLSystemAPI.cs` 6418-6423 at Pin10
    /// `7dbaf74dd6`, the key at 6420 as `new object[] { rootKey }`). The
    /// caller's own walk makes one call per script: the pin's lane hands the
    /// one `EventParams` to every `LSLText` item of the prim it named
    /// (`PhloxEngine.DrainPrimLane`, 2036-2044), so [`crate::events::SessionPost::ObjectRez`]
    /// joins the queue the same way [`Self::post_link_message`]'s does.
    ///
    /// The never-wait shape of [`Self::post_remote_data`], for the reason it
    /// states: the post happens while the script thread may sit inside a scene
    /// call whose answer the frame owes, and a wait for admission would
    /// deadlock that call. An item the thread does not hold is dropped on the
    /// command loop, as the pin's `PostScriptEvent` answers false and its lane
    /// ignores the answer. A script whose state has no `object_rez()` handler
    /// drops the event at delivery, as the pin's `FindEventHandler` does, and
    /// that is the engine's drop and not this method's.
    ///
    /// The key is fixed at 16 bytes — the engine's compact key, the order
    /// [`ControlPost`]'s agent field states — so there is no length to bound and no
    /// cap to refuse at, as with the link message's text and the two integers.
    pub fn post_object_rez(&self, item: Uuid, root: [u8; 16]) -> Result<(), ScheduleError> {
        self.submit(Command::PostObjectRez { item, root })
    }

    /// Post one `attach` event to the held region-start session `item`
    /// (Q478's channel): the wearer's key, the one value the pin's
    /// `PhloxEngine.OnAttach` posts (`PhloxEngine.cs` 1315-1323 at Pin10
    /// `7dbaf74dd6`, the key at 1317-1319 as `new object[] {
    /// avatarID.ToString() }`, the post reached from
    /// `AttachmentsModule.AttachObjectInternal`'s `TriggerOnAttach` at 743,
    /// which `EventManager.TriggerOnAttach` 1170-1189 hands to the engine's
    /// delegate). The caller's own walk makes one call per script: the pin's
    /// lane hands the one `EventParams` to every `LSLText` item of the prim it
    /// named (`PhloxEngine.DrainPrimLane`, 2036-2044), so
    /// [`crate::events::SessionPost::Attach`] joins the queue the same way
    /// [`Self::post_object_rez`]'s does.
    ///
    /// The never-wait shape of [`Self::post_remote_data`], for the reason it
    /// states: the post happens while the script thread may sit inside a scene
    /// call whose answer the frame owes, and a wait for admission would
    /// deadlock that call. An item the thread does not hold is dropped on the
    /// command loop, as the pin's `PostScriptEvent` answers false and its lane
    /// ignores the answer. A script whose state has no `attach()` handler drops
    /// the event at delivery, as the pin's `FindEventHandler` does, and that is
    /// the engine's drop and not this method's.
    ///
    /// The key is fixed at 16 bytes — the engine's compact key, the order
    /// [`ControlPost`]'s agent field states — so there is no length to bound
    /// and no cap to refuse at, as with the object_rez post's.
    pub fn post_attach(&self, item: Uuid, key: [u8; 16]) -> Result<(), ScheduleError> {
        self.submit(Command::PostAttach { item, key })
    }

    /// Post one `linkset_data` event to the held region-start session `item`
    /// (Q440's channel): the frame posts the store's action, name and value to
    /// every script of the linkset when a `llLinksetData*` body changes it, as
    /// the pin's `PostLinksetData` fans out through
    /// `PostObjectLinksetDataEvent` to every prim of the group and
    /// `DrainPrimLane` posts to every `LSLText` item in it
    /// (`LSLSystemAPI.cs` 17147-17154 and `PhloxEngine.cs` 2070-2088 at Pin10).
    ///
    /// The never-wait shape of [`ScriptThread::post_changed`], for the same
    /// reason: the frame posts while the script thread may sit inside a scene
    /// call the frame owes, so a wait for admission would deadlock the call in
    /// flight; a full queue is [`ScheduleError::Backlog`] the caller can log,
    /// and an item the thread does not hold is dropped, as the pin's
    /// `PostScriptEvent` answers false.
    ///
    /// A script whose state has no `linkset_data()` handler drops the event at
    /// delivery, as the pin's `FindEventHandler` does.
    ///
    /// Each of the two texts is capped at [`POST_LINKSET_BYTES`] here, before
    /// the command queues and on `script.linkset-data-bytes`, as
    /// [`ScriptThread::post_link_message`] caps its text: the frame's
    /// fan-out refuses an oversized text before it walks the linkset's items,
    /// so one post reads as one refusal, and this is the second line for a
    /// post that reaches the thread from elsewhere. The cap is above every
    /// text the scene-call bridge can hand a handler (the bound is the
    /// script-chunk buffer's, which `pure_string` already answers to), so the
    /// refusal is the guard it reads as and not a pin divergence.
    pub fn post_linkset_data(
        &self,
        item: Uuid,
        post: LinksetDataPost,
    ) -> Result<(), ScheduleError> {
        for (which, text) in [("name", &post.name), ("value", &post.value)] {
            let len = u64::try_from(text.len()).unwrap_or(u64::MAX);
            if len > count(POST_LINKSET_BYTES) {
                refuse(
                    SCRIPT_LINKSET_DATA_POST,
                    Kind::Hard,
                    count(POST_LINKSET_BYTES),
                    len,
                    "linkset-data-post",
                );
                return Err(ScheduleError::Engine(format!(
                    "linkset_data {which} exceeds the cap"
                )));
            }
        }
        self.submit(Command::PostLinksetData { item, post })
    }

    /// Post one `run_time_permissions` event to the held region-start session
    /// `item` (Q809's channel): the granted mask, one LSL integer, the value
    /// the pin's post builds as `(int)item.PermsMask` re-read after
    /// `PermsChange` wrote the grant (`LSLSystemAPI.cs` 3281-3283 and
    /// 3318-3320 at Pin10 `7dbaf74dd6`).
    ///
    /// The never-wait shape of [`Self::post_changed`], for the reason it
    /// states and the sharpest instance of it: the frame writes the grant and
    /// posts this from inside the answer to a scene call the script itself
    /// made, so the script thread is already blocked on that call's reply and
    /// a wait for admission would deadlock it. A full queue is
    /// [`ScheduleError::Backlog`] the caller can log, and an item the thread
    /// does not hold is dropped, as the pin's `PostScriptEvent` answers false
    /// and its lane ignores the answer.
    ///
    /// A script whose state has no `run_time_permissions()` handler drops the
    /// event at delivery, as the pin's `FindEventHandler` null does
    /// (`PhloxExecutionScheduler.cs` 1811-1813).
    ///
    /// The mask is one integer with no length, so there is nothing here to cap
    /// and no limit id: the hostile field of this flow is the answer packet's
    /// mask word, which the frame bounds and AND-s against the requested mask
    /// before it ever reaches this method.
    pub fn post_run_time_permissions(&self, item: Uuid, mask: i32) -> Result<(), ScheduleError> {
        self.submit(Command::PostRunTimePermissions { item, mask })
    }

    /// Post one sensor sweep's event to the held region-start session `item`
    /// (Q845's channel): the `sensor` or `no_sensor` a due repeater's sweep
    /// raised, with the detect records it built. The pin posts one event to one
    /// item — `SensorSweep` ends with `PostScriptEvent(ts.itemID, ...)`
    /// (`SensorRepeat.cs` 208, 239 and 243-246 at Pin10 `7dbaf74dd6`) and
    /// `PhloxEngine.PostScriptEvent` hands it to the scheduler's `PostEvent`
    /// for that item alone (`PhloxEngine.cs` 1773-1797, the call at 1796) — so
    /// the frame calls this once per due repeater, for the item the repeater
    /// belongs to, and no other script of the prim hears the sweep.
    ///
    /// The never-wait shape of [`Self::post_run_time_permissions`], for the
    /// reason it states and the most frequent instance of it: the sweep is due
    /// work the frame thread finds when it looks, and the frame loop never waits
    /// for the script thread, so a full queue is [`ScheduleError::Backlog`] the
    /// caller reports through the diagnostics helper and drops, exactly as the
    /// pin drops a post its scheduler's queue refused
    /// (`PhloxExecutionScheduler.cs` 1981's queue-full log). An item the thread
    /// does not hold is dropped on the command loop, as the pin's
    /// `PostScriptEvent` answers false and its caller ignores the answer.
    ///
    /// A script whose state has no handler for the event the sweep raised is not
    /// queued at all, which is the pin's own order and not a shortcut around
    /// it: `FindEventHandler` null at `PhloxExecutionScheduler.cs` 1811-1813
    /// discards the event before the depth cap at 1828 reads the queue, so an
    /// unhandled sweep costs the pin nothing it has to remember. Asking here
    /// rather than only at the delivery point is what keeps a crowd of misses
    /// from filling the queue and refusing the hit behind them, and
    /// [`Command::PostSensor`]'s arm states the two rules in the pin's order.
    ///
    /// The detect records are capped by [`validate_sensor_post`] before the
    /// command queues, under `script.sensor-post-detect`: the sweep built them
    /// on the frame thread and the pin's own count bound
    /// (`SensorMaxResults`, 32 by default) sits under the cap, so the refusal is
    /// the guard it reads as and not a pin divergence.
    pub fn post_sensor(&self, item: Uuid, post: SensorPost) -> Result<(), ScheduleError> {
        validate_sensor_post(&post)?;
        self.submit(Command::PostSensor { item, post })
    }

    /// Save every held script's thread, the region stop's save half.
    ///
    /// The command runs on the script thread's command loop, and that loop
    /// only runs between execute calls: a script still inside an execute
    /// call waits until that call returns, because the save request sits in
    /// the queue behind the drive in flight. The pin's shutdown waits for
    /// its scheduler thread the same way before the final save
    /// (`PhloxEngine.cs` `OnShutdown` → `SaveStateAtStop`); this is the
    /// structural half of that wait, on the thread that owns the engine.
    ///
    /// Every held session's thread is written through the engine's
    /// `serializeState`: sleep, memory limit, fault, the state registers and
    /// the thread blob. Host state is P4.27b and is not in the payload.
    /// Items come back sorted by id. Any script whose save the engine
    /// refuses fails the whole save with its text: a partial save at region
    /// stop is worse than none, and the caller can retry.
    pub fn save_scripts(&self) -> Result<Vec<SavedScript>, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::SaveAll { reply, write: None })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// The region stop's bounded [`Self::save_scripts`] (Q802).
    ///
    /// The frame's exit hook runs this with [`SAVE_BOUND`] and a writer for
    /// the region's store. The bound is the pin's master-scheduler join
    /// (`PhloxMasterScheduler.cs` 93-97) and it bounds the *wait*: when it runs
    /// out the hook is answered [`BoundedSave::GivenUp`] and goes on with the
    /// teardown behind it, because the command loop takes commands only between
    /// execute calls and a script still inside a call holds the loop until that
    /// call returns. A script that never returns would hold the frame worker
    /// with it, and the worker owes the region its reaping and its exit — the
    /// pin's own two waits at this point are both bounded (`Join(5000)` on the
    /// scheduler, `Join(5000)` on the state manager's flush thread,
    /// `StateManager.cs` 249-262), so its shutdown always reaches its end.
    ///
    /// Giving the wait up does not give the save up. The command stays queued
    /// with `write` beside it, so when the drive in flight returns the loop
    /// takes the save and writes the payloads into the store the caller handed
    /// it: a stop whose script was merely slow still lands its state, and only
    /// a drive that never returns lands nothing. The reply dies with the wait
    /// and the loop's send into it fails harmlessly.
    ///
    /// The pin takes the other branch at the same point. Its state manager
    /// writes rows continuously on its own thread, so a join that did not
    /// finish costs only the stuck script's row and
    /// `StateManager.StopExcept(running)` saves every other script
    /// (`PhloxEngine.cs` 958-981, `StateManager.cs` 249-262). This save is one
    /// command on one loop, so it cannot serialize the resting sessions while
    /// one script is inside a call: a give-up here costs the whole save, where
    /// the pin's costs one row. The crossing reports as `script.save-bound`
    /// with the elapsed milliseconds, the same readout as `script.lane-join`'s.
    pub fn save_scripts_within(
        &self,
        bound: Duration,
        write: Option<Box<dyn FnOnce(Vec<SavedScript>) + Send>>,
    ) -> BoundedSave {
        let (reply, rx) = mpsc::channel();
        if let Err(error) = self.submit(Command::SaveAll { reply, write }) {
            return BoundedSave::Refused(error);
        }
        let started = Instant::now();
        match rx.recv_timeout(bound) {
            Ok(Ok(saved)) => BoundedSave::Saved(saved),
            Ok(Err(error)) => BoundedSave::Refused(error),
            Err(RecvTimeoutError::Disconnected) => BoundedSave::Refused(ScheduleError::Closed),
            Err(RecvTimeoutError::Timeout) => {
                let waited = started.elapsed();
                // The bound ran out with the loop still inside a drive. Report
                // the crossing and give the wait up: the command stays queued
                // with its writer, so the payloads still land when the drive
                // returns, and this caller's exit is not held on a script that
                // may never come back to its command loop.
                hit(&Hit {
                    id: SCRIPT_SAVE_BOUND,
                    kind: Kind::Hard,
                    configured: u64::try_from(bound.as_millis()).unwrap_or(u64::MAX),
                    observed: u64::try_from(waited.as_millis()).unwrap_or(u64::MAX),
                    action: Action::Delay,
                    route: "region stop save",
                    agent_id: None,
                });
                BoundedSave::GivenUp
            }
        }
    }

    /// Restore one saved script as a held session the scheduler drives.
    ///
    /// `source` is the item's own LSL text, compiled the way the fresh start
    /// compiles it, and `state` the payload [`Self::save_scripts`] saved for
    /// it. `asset` is the script asset's UUID, `TaskInventoryItem.AssetID`;
    /// the engine does not read it, but the pin's kill shout speaks
    /// `ScriptAsset.AssetId` (`PhloxExecutionScheduler.cs` 3475), and a
    /// restored script killed mid-handler shouts it the same way (Q336). The
    /// engine's `restoreState` rebuilds the instance from the
    /// payload: the registers come back as they were, a handler in flight
    /// resumes where it stopped, a pending state change is still pending,
    /// and a script asleep inside a handler parks on the sleep heap and
    /// resumes inside that handler when its wake passes. The session takes
    /// the item's place in the held set, so it counts against
    /// [`REGION_HELD`] and a held item is refused. Both lengths are checked
    /// before the bytes are copied, on `script.chunk-bytes` or
    /// `script.state-bytes`. The compile is the fresh start's own, but a
    /// compile refusal here is an ordinary error rather than the YEngine-only
    /// refusal: the region's walk resolves the engine before it attempts a
    /// restore (Q802), so an item only YEngine can compile never reaches
    /// this path. `routing` is the region restart's host facts (Q802): with
    /// `Some`, the session keeps the part as its scene-call owner, seats the
    /// service bodies a fresh start seats, and carries the gate facts and
    /// the part's local, the pin's restored script keeping its host for its
    /// life; with `None` — a restore outside a region restart — the session
    /// keeps no owner and its scene calls are refused, as the routing-less
    /// restore always has. Host state stays P4.27b either way: a restored
    /// session's timer, queue, listens and touch sequence open fresh.
    /// `lifecycle` is the row's own lifecycle figure (Q799) — the enable the
    /// owner left it with and the reason the engine gave it — and the session
    /// is born with it, so a restart does not run a script the owner had
    /// stopped or the engine had killed. [`SavedLifecycle::fresh`] is what a
    /// restore with no saved row passes.
    /// `sleep_rest_ms` is the row's own wake figure
    /// ([`SavedScript::sleep_rest_ms`], Q799's review FIX): the time the
    /// saved sleep had left, clamped at zero. `None` — a restore with no
    /// saved row, or one whose host held no wake — leaves the engine's own
    /// sleep field as the figure, which is the reading every restore took
    /// before this one.
    /// Q432c made the restore asynchronous for the frame's restart (Q802),
    /// so this synchronous form rides the same completion and waits for it.
    #[allow(clippy::too_many_arguments)]
    pub fn restore_script(
        &self,
        item: Uuid,
        asset: Uuid,
        source: &[u8],
        state: &[u8],
        lifecycle: SavedLifecycle,
        sleep_rest_ms: Option<u64>,
        sink: RegionSink,
        routing: Option<RestoreRouting>,
    ) -> Result<RegionStart, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.restore_script_async(
            item,
            asset,
            source,
            state,
            lifecycle,
            sleep_rest_ms,
            sink,
            routing,
            Box::new(move |result| {
                let _ = reply.send(result);
            }),
        )?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// [`Self::restore_script`] as a completion: the restore runs on the
    /// script thread's command loop, and `done` runs there with the record
    /// once the restore ran or was refused. Queue-full and stopped-thread
    /// refusals come back as the `Err` of the call and `done` does not run;
    /// once the command is queued, `done` runs whichever way the restore
    /// goes. The frame's restart arm takes this form so the frame loop keeps
    /// answering its own requests — including the scene calls a parked
    /// drive of another session waits on — while the restore waits its turn
    /// behind the drives in flight (Q432c's reason for the fresh start, Q802's).
    #[allow(clippy::too_many_arguments)]
    pub fn restore_script_async(
        &self,
        item: Uuid,
        asset: Uuid,
        source: &[u8],
        state: &[u8],
        lifecycle: SavedLifecycle,
        sleep_rest_ms: Option<u64>,
        sink: RegionSink,
        routing: Option<RestoreRouting>,
        done: Box<dyn FnOnce(Result<RegionStart, ScheduleError>) + Send>,
    ) -> Result<(), ScheduleError> {
        admit_source_len(source.len()).map_err(from_exec)?;
        admit_state_len(state.len()).map_err(from_exec)?;
        let (body_tx, body_rx) = mpsc::channel();
        self.submit(Command::Restore {
            item,
            asset,
            body: body_rx,
            sink,
            routing,
            done,
        })?;
        // The send fails only once the receiver — which rides inside the
        // queued command — has been dropped, so the command and its `done`
        // are gone and no worker ever answers it; a stopped thread dropping
        // the queue is the common way that happens
        // ([`Self::region_start_async`]'s note). Return the error rather
        // than swallowing it, so the frame answers its own hold with the
        // refusal instead of leaving the reply to be dropped.
        if body_tx
            .send((source.to_vec(), state.to_vec(), lifecycle, sleep_rest_ms))
            .is_err()
        {
            return Err(ScheduleError::Closed);
        }
        Ok(())
    }

    /// The timer state of the held region-start session `item`, or `None`
    /// when the item is not held (P4.6's observation seam: the recording's
    /// engine read-backs — the interval, the handle count, the armed-at
    /// reading, the earliest sleep-heap wake, the posted queue and the run
    /// state).
    pub fn session_state(&self, item: Uuid) -> Result<Option<SessionState>, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::SessionState { item, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)
    }

    /// Freeze the region sessions' clock at `now`, or lift the freeze with
    /// `None`, and drain the scheduler at the reading (P4.6's verification
    /// seam, the pin's `Clock.SetSourceForTesting` with the harness's pump).
    /// The drain runs the scheduler's passes until nothing is runnable or a
    /// cap stops it — [`REGION_PUMP_PASSES`] rounds, or [`REGION_PUMP_DRIVES`]
    /// drives, whichever comes first — and reports the passes, the drives and
    /// whether a cap stopped it; a capped drain leaves the runnable sessions
    /// for the thread's own passes, which keep driving them.
    ///
    /// The drain runs inside this one command, so both caps are what bound
    /// how long the script thread is held: a pass drives every runnable
    /// session, and the drive cap is the wall-time half of the bound.
    pub fn set_region_clock(&self, now: Option<u64>) -> Result<RegionPump, ScheduleError> {
        let (reply, rx) = mpsc::channel();
        self.submit(Command::SetRegionClock { now, reply })?;
        rx.recv().map_err(|_| ScheduleError::Closed)?
    }

    /// Stop counting `id`. False when it was not counted.
    pub fn derez(&self, id: u64) -> Result<bool, StatsError> {
        let (reply, rx) = mpsc::channel();
        self.derez_async(
            id,
            Box::new(move |removed| {
                let _ = reply.send(removed);
            }),
        )?;
        rx.recv().map_err(|_| StatsError::Closed)
    }

    /// [`Self::derez`] without waiting: `done` receives whether the id was
    /// counted, on this thread when the command ran (Q432c). The frame
    /// answers its own request loop while the command waits for a drive to
    /// end, so a drive that makes a scene call is answered instead of the
    /// frame waiting here. A refusal of the admission itself comes back as
    /// the `Err` of this call and `done` does not run.
    pub fn derez_async(
        &self,
        id: u64,
        done: Box<dyn FnOnce(bool) + Send>,
    ) -> Result<(), StatsError> {
        self.submit_stats(Command::Derez { id, done })
    }

    /// Puts `gate` in front of every `os*` name the scripts on this thread
    /// call from now on (Q418, D167, Q345). While `AllowOSFunctions` is false
    /// ([`OsslGate::check`] refuses), a call of an `os*` name that no row has
    /// bound yet kills the script with the gate's exact text, the pin's
    /// `TerminateWithError` stop, through the same path as any other kill.
    /// While it is true, that call answers as Phlox answers a function it does
    /// not implement. Since Q348 the command carries the gate itself as
    /// well: the bound `os*` bodies run the whole [`OsslGate::check_call`],
    /// master switch and per-function test, against it.
    ///
    /// A name whose own body passes a key to the pin's gate is checked here
    /// too, through [`NAMED_GATE_KEYS`], and its verdict goes across beside
    /// the master switch: `osMax` gates on `osGetRezzingObject`
    /// (`LSLSystemAPI.cs` 12406-12410), so `Allow_osGetRezzingObject = false`
    /// stops a script that calls `osMax` with the pin's text and `Allow_osMax`
    /// does not (TB288, and the recording's `max-other-key` section shows it).
    /// The threat levels and `Allow_` lines are each function's own row. A
    /// thread that never gets a gate runs with the switch on, as the pin's
    /// `OsslGate(null)` does. Commands run in order, so a script started after
    /// this returns sees it. The region frame (`ferroan-scene`) calls this with
    /// the gate read from the region ini as soon as it starts the thread.
    ///
    /// A named verdict is computed once, for the thread, with no caller: the
    /// pin reads `host.OwnerID`, the land at the host position and the estate
    /// and god roles per call ([`OsslGate::test`]), and none of those reach the
    /// script thread. A key the operator set to `false`, to `true` or left out
    /// is therefore exact, and a key listing role tokens or UUIDs is refused
    /// with the pin's text where the pin would allow it. [`NoWorld`] is the
    /// same stub Q418 shipped for every other `os*` name; `docs/found/Q345.md`
    /// records the gap and the row that closes it.
    pub fn set_ossl_gate(&self, gate: Arc<OsslGate>) -> Result<(), ScheduleError> {
        let denial = match gate.check() {
            Ok(()) => None,
            Err(OsslError::Denied { message }) => Some(message),
            Err(other) => return Err(ScheduleError::Engine(other.to_string())),
        };
        // With the master switch off every gated body stops on it first, so no
        // named verdict is read and none is computed.
        let mut named: Vec<(String, String)> = Vec::new();
        if denial.is_none() {
            let caller = CallContext {
                host_owner: Uuid::nil(),
                host_position: [0.0; 3],
                item: None,
            };
            for &(name, key) in &NAMED_GATE_KEYS {
                match gate.check_call(ThreatLevel::None, key, &caller, &NoWorld) {
                    Ok(()) => {}
                    Err(OsslError::Denied { message }) => {
                        named.push((name.to_owned(), message));
                    }
                    Err(other) => return Err(ScheduleError::Engine(other.to_string())),
                }
            }
        }
        let (reply, rx) = mpsc::channel();
        match self.send_reserved(
            Command::Ossl {
                denial,
                named,
                gate: Some(Arc::clone(&gate)),
                reply,
            },
            Slot::Command,
        ) {
            Ok(()) => {}
            Err(ExecError::Backlog) => return Err(ScheduleError::Backlog),
            Err(_) => return Err(ScheduleError::Closed),
        }
        match rx.recv() {
            Ok(true) => Ok(()),
            Ok(false) => Err(ScheduleError::Engine(
                "the OSSL gate's denial text or a named verdict is longer than the shim takes"
                    .to_owned(),
            )),
            Err(_) => Err(ScheduleError::Closed),
        }
    }

    /// Puts the engine's two anti-abuse switches in front of the scripts on
    /// this thread from now on (Q348): the `iwFormatString` throttle and the
    /// chat pause, as the pin's `PhloxEngine.Initialise` reads them
    /// (`PhloxEngine.cs` 304, 310). A thread that never gets them runs both
    /// on, the pin's defaults (`PhloxEngine.cs` 185, 203-204). Commands run
    /// in order, so a script started after this returns sees them. The
    /// region frame calls this beside [`Self::set_ossl_gate`]. The struct's
    /// third switch, `HttpInFlightThrottle` (Q372), is the frame's to read:
    /// the frame holds it on its own scene state for the `llHTTPRequest`
    /// handler (`PhloxEngine.cs` 311).
    pub fn set_engine_throttles(&self, throttles: EngineThrottles) -> Result<(), ScheduleError> {
        let (reply, rx) = mpsc::channel();
        match self.send_reserved(Command::Throttles { throttles, reply }, Slot::Command) {
            Ok(()) => {}
            Err(ExecError::Backlog) => return Err(ScheduleError::Backlog),
            Err(_) => return Err(ScheduleError::Closed),
        }
        match rx.recv() {
            Ok(true) => Ok(()),
            Ok(false) => Err(ScheduleError::Engine(
                "the engine throttles did not reach the script thread".to_owned(),
            )),
            Err(_) => Err(ScheduleError::Closed),
        }
    }

    /// One region frame. The time measured since the previous frame is
    /// converted to whole milliseconds once, and `clock` becomes the pair
    /// the script accessors read. This returns once the command is queued.
    /// Commands run in order, so a later read sees this frame.
    pub fn end_frame(&self, clock: RegionClock) -> Result<(), StatsError> {
        self.submit_stats(Command::EndFrame {
            sim_fps: Some(clock.sim_fps),
            time_dilation: clock.time_dilation,
        })
    }

    /// One frame of a region whose reporter owns the sim FPS: fold the
    /// measured time and store `time_dilation` (`Scene.TimeDilation`). The
    /// FPS `llGetRegionFPS` reads stays the last [`Self::report_interval`]'s,
    /// so a frame that read an older report cannot put it back.
    pub fn end_scene_frame(&self, time_dilation: f32) -> Result<(), StatsError> {
        self.submit_stats(Command::EndFrame {
            sim_fps: None,
            time_dilation,
        })
    }

    /// `ActiveScripts`, `ScriptMS` and `ScriptEps`, read on this thread.
    /// Script time and the event count go back to zero.
    pub fn report(
        &self,
        per_frame_factor: f32,
        update_time_factor: f32,
    ) -> Result<ScriptWire, StatsError> {
        let (reply, rx) = mpsc::channel();
        self.report_with(per_frame_factor, update_time_factor, move |wire| {
            let _ = reply.send(wire);
        })?;
        rx.recv().map_err(|_| StatsError::Closed)
    }

    /// [`Self::report`] without waiting: `publish` receives the three stats
    /// on this thread. The region frame hands them to its viewers this way.
    pub fn report_with<F>(
        &self,
        per_frame_factor: f32,
        update_time_factor: f32,
        publish: F,
    ) -> Result<(), StatsError>
    where
        F: FnOnce(ScriptWire) + Send + 'static,
    {
        self.submit_stats(Command::Report {
            per_frame_factor,
            update_time_factor,
            sim_fps: None,
            publish: Box::new(publish),
        })
    }

    /// [`Self::report_with`] for the reporter's own timer. `sim_fps` is the
    /// interval's `lastReportedSimFPS`, and `llGetRegionFPS` returns it from
    /// this report on, even when no frame has ended since.
    pub fn report_interval<F>(
        &self,
        per_frame_factor: f32,
        update_time_factor: f32,
        sim_fps: f32,
        publish: F,
    ) -> Result<(), StatsError>
    where
        F: FnOnce(ScriptWire) + Send + 'static,
    {
        self.submit_stats(Command::Report {
            per_frame_factor,
            update_time_factor,
            sim_fps: Some(sim_fps),
            publish: Box::new(publish),
        })
    }

    /// `llGetRegionFPS`: the sim FPS of the last [`Self::end_frame`] or
    /// [`Self::report_interval`], whichever ran later.
    pub fn region_fps(&self) -> Result<f32, StatsError> {
        self.region_clock().map(|clock| clock.sim_fps)
    }

    /// `llGetRegionTimeDilation`: the dilation of the last [`Self::end_frame`].
    pub fn region_time_dilation(&self) -> Result<f32, StatsError> {
        self.region_clock().map(|clock| clock.time_dilation)
    }

    fn region_clock(&self) -> Result<RegionClock, StatsError> {
        let (reply, rx) = mpsc::channel();
        self.region_clock_async(Box::new(move |clock| {
            let _ = reply.send(clock);
        }))?;
        rx.recv().map_err(|_| StatsError::Closed)
    }

    /// [`Self::region_clock`] without waiting: `done` receives the pair on
    /// this thread when the command ran (Q432c), as [`Self::derez_async`]'s
    /// does. The frame's script-clock answer runs this way, so a drive that
    /// makes a scene call is answered while the frame reads the clock.
    pub fn region_clock_async(
        &self,
        done: Box<dyn FnOnce(RegionClock) + Send>,
    ) -> Result<(), StatsError> {
        self.submit_stats(Command::Clock { done })
    }

    /// Installs the scene-call bridge the region frame answers through
    /// (Q432c), the gate's own shape: commands run in order, so every script
    /// started after this returns runs its drives under the bridge, and the
    /// frame's own start installs it before the first request. A thread that
    /// never gets one refuses every scene call with its own text, as a
    /// thread with no gate runs with the switch on.
    pub fn set_scene_bridge(&self, bridge: Arc<dyn SceneBridge>) -> Result<(), ScheduleError> {
        let (reply, rx) = mpsc::channel();
        match self.send_reserved(Command::SceneBridge { bridge, reply }, Slot::Command) {
            Ok(()) => {}
            Err(ExecError::Backlog) => return Err(ScheduleError::Backlog),
            Err(_) => return Err(ScheduleError::Closed),
        }
        rx.recv().map_err(|_| ScheduleError::Closed)?;
        Ok(())
    }

    /// Installs the region's services behind one door per session (Q273a), the
    /// scene bridge's own shape: commands run in order, so every region start
    /// after this returns boxes its session's door from it and registers the
    /// production lane bodies over it. A thread that never gets one boxes the
    /// no-services door for every session, whose answers are the pin's
    /// missing-module returns — the call still parks and resumes as the pin's
    /// `RunAsync` does, and posts no event.
    pub fn set_service_source(
        &self,
        source: Arc<dyn ServiceDoorSource>,
    ) -> Result<(), ScheduleError> {
        let (reply, rx) = mpsc::channel();
        match self.send_reserved(Command::ServiceSource { source, reply }, Slot::Command) {
            Ok(()) => {}
            Err(ExecError::Backlog) => return Err(ScheduleError::Backlog),
            Err(_) => return Err(ScheduleError::Closed),
        }
        rx.recv().map_err(|_| ScheduleError::Closed)?;
        Ok(())
    }

    /// Installs the damage and health row's registration factory (Q474), the
    /// service source's own shape: commands run in order, so every region
    /// start after this one builds `llDamage`'s and `llSetHealth`'s bodies
    /// from it per session, over the frame's request channel the factory
    /// captured. A thread that never gets one registers no body for either
    /// call, and a script calling one faults with the lane's own message.
    pub fn set_damage_lane_factory(&self, factory: DamageLaneFactory) -> Result<(), ScheduleError> {
        let (reply, rx) = mpsc::channel();
        match self.send_reserved(Command::DamageLaneFactory { factory, reply }, Slot::Command) {
            Ok(()) => {}
            Err(ExecError::Backlog) => return Err(ScheduleError::Backlog),
            Err(_) => return Err(ScheduleError::Closed),
        }
        rx.recv().map_err(|_| ScheduleError::Closed)?;
        Ok(())
    }

    /// Installs the seat the email family's lane bodies ask the frame for their
    /// prim facts through (Q370), the service source's own shape: commands run
    /// in order, so every region start after this boxes its email bodies over
    /// it. `docs/decisions/D-Q370-service-lane-prim-facts-request.md` records
    /// why the facts are neither a [`ServiceDoor`] reach nor a scene call. A
    /// thread that never gets one boxes the bodies with no ask, which answers
    /// the pin's `World == null` on every path — no send, and the 20-second
    /// sleep the `finally` carries either way.
    pub fn set_part_facts_ask(&self, ask: Arc<dyn PartFactsAsk>) -> Result<(), ScheduleError> {
        let (reply, rx) = mpsc::channel();
        match self.send_reserved(Command::PartFactsAsk { ask, reply }, Slot::Command) {
            Ok(()) => {}
            Err(ExecError::Backlog) => return Err(ScheduleError::Backlog),
            Err(_) => return Err(ScheduleError::Closed),
        }
        rx.recv().map_err(|_| ScheduleError::Closed)?;
        Ok(())
    }

    fn submit_stats(&self, command: Command) -> Result<(), StatsError> {
        match self.send_reserved(command, Slot::Command) {
            Ok(()) => Ok(()),
            Err(ExecError::Backlog) => Err(StatsError::Backlog),
            Err(_) => Err(StatsError::Closed),
        }
    }

    /// Unblock the thread and join it. A second call does nothing.
    pub fn stop(&mut self) -> Result<(), ThreadError> {
        let occupied = {
            let guard = match self.thread.lock() {
                Ok(guard) => guard,
                Err(poison) => poison.into_inner(),
            };
            guard.is_some()
        };
        if occupied {
            let _ = self.tx.send(Command::Stop);
        }
        let handle = match self.thread.get_mut() {
            Ok(slot) => slot.take(),
            Err(poison) => poison.into_inner().take(),
        };
        if let Some(thread) = handle {
            thread.join().map_err(|_| ThreadError::Join)?;
        }
        Ok(())
    }
}

/// One dispatched default-script event. The elapsed time is read on this
/// thread around the native call. A source the engine refuses ran no
/// handler, so it adds neither time nor an event. `llGetRegionFPS` and
/// `llGetRegionTimeDilation` inside the run read the pair the last
/// [`ScriptThread::end_frame`] stored.
fn timed_run(account: &mut ScriptAccount, source: &[u8], lsl: bool) -> Result<HostSay, ExecError> {
    let clock = RegionClock {
        sim_fps: account.region_fps(),
        time_dilation: account.region_time_dilation(),
    };
    let started = Instant::now();
    let say = run_script(source, lsl, clock)?;
    let ticks = i64::try_from(started.elapsed().as_nanos()).unwrap_or(i64::MAX);
    account.note_event(ticks);
    Ok(say)
}

/// One dispatched recorded run. Only a run that finished counts for time
/// and one event. A run that faulted partway and a source the engine
/// refuses count neither, the same as [`timed_run`] counts a refused
/// source.
fn timed_run_says(
    account: &mut ScriptAccount,
    source: &[u8],
    lsl: bool,
) -> Result<HostScriptRun, ExecError> {
    let clock = RegionClock {
        sim_fps: account.region_fps(),
        time_dilation: account.region_time_dilation(),
    };
    let started = Instant::now();
    let run = run_script_says(source, lsl, clock)?;
    if run.fault.is_none() {
        let ticks = i64::try_from(started.elapsed().as_nanos()).unwrap_or(i64::MAX);
        account.note_event(ticks);
    }
    Ok(run)
}

fn stopped() -> ExecError {
    ExecError::Engine("script thread stopped".to_owned())
}

fn wait_reply<T>(reply: Receiver<Result<T, ExecError>>) -> Result<T, ExecError> {
    match reply.recv() {
        Ok(value) => value,
        Err(_) => Err(stopped()),
    }
}

fn note(ran: &Mutex<ThreadId>) {
    let id = std::thread::current().id();
    match ran.lock() {
        Ok(mut slot) => *slot = id,
        Err(poison) => *poison.into_inner() = id,
    }
}

fn eval_chunk(vm: &mut Option<Executor>, chunk: &[u8]) -> Result<i32, ExecError> {
    if vm.is_none() {
        *vm = Some(Executor::open()?);
    }
    match vm.as_mut() {
        Some(opened) => opened.eval(chunk),
        None => Err(ExecError::Open),
    }
}

/// Copy `source` onto the script thread. Callers invoke this only after the
/// mailbox or the command queue has accepted the request.
fn owned_source(source: &[u8]) -> Vec<u8> {
    #[cfg(test)]
    {
        COUNT_SOURCE.with(|slot| {
            if let Some(copies) = slot.borrow().as_ref() {
                let _ = copies.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        });
    }
    source.to_vec()
}

/// The state document a [`Command::RegionStartDocument`] carries: the bytes
/// inside [`DOCUMENT_BYTES`], the observed length of a document past the
/// bound, which the admission wrapper never copies, or the admission head
/// gate's answer for an oversize Phlox envelope within the pin's read cap
/// (P4.15), whose bytes are never copied either. The worker answers the
/// markers with the reader's own refusals — the bound refusal for the
/// oversize length, the envelope refusal for the classified head — so the
/// record is the one a planned read of the same document would carry, and
/// the oversize document failure still never refuses the start; the bound's
/// purpose is keeping the oversized bytes out of the queue in the first
/// place.
enum DocumentBody {
    Within(Vec<u8>),
    Oversize(u64),
    /// An oversize document whose head declared the Phlox engine within the
    /// pin's read cap: the read answers [`DocumentError::PhloxEnvelope`],
    /// the worker's Phlox arm refuses the start, and the bytes stay out of
    /// the queue.
    OversizeEnvelope,
}

/// What the document read of a region start answered (Q247).
enum DocumentRead {
    /// The document read to a plan against the script's own tables: the
    /// globals the blob places, the state the import names and whether the
    /// script runs.
    Planned(Plan),
    /// The read refused the document — a form the pin's `SetXMLState` would
    /// not have written, or a value it failed to decode. The pin deletes the
    /// state file and runs the fresh default start
    /// (`XMRInstCtor.cs` 376-440), so the refusal rides the record and the
    /// start runs fresh.
    Refused(DocumentError),
    /// The tokenizer refused the source, so the slot and state-name tables
    /// do not exist: the compile refuses the same source — the shim compiles
    /// what `asset_text` converted, exactly as the token walk read it — and
    /// the open reports the compile's refusal. The document is not read.
    Unreadable,
}

/// Reads a state document for the region-start worker (Q247): the token walk
/// and the document read both see what the shim compiles and what
/// `processXstate` would parse, so the plan answers for the script the engine
/// builds.
fn read_start_document(source: &[u8], document: &[u8]) -> DocumentRead {
    // One text for both walks: `asset_text` strips the trailing NUL the
    // asset carries and replaces malformed UTF-8, exactly as the compile
    // path converts it (`executor.rs` `region_open_inner`), so the slot
    // table answers for the same source the engine compiles.
    let text = executor::asset_text(source);
    let Ok(text) = std::str::from_utf8(&text) else {
        // `asset_text` answers lossy UTF-8: this arm cannot fire.
        return DocumentRead::Unreadable;
    };
    let Ok(parsed) = tokenize(text) else {
        return DocumentRead::Unreadable;
    };
    let globals = assign_global_slots(&parsed.tokens);
    let names = state_names(&parsed.tokens);
    match plan_document(document, &globals, &names) {
        Ok(plan) => DocumentRead::Planned(plan),
        Err(failure) => DocumentRead::Refused(failure),
    }
}

// Each test counts the copies its own caller threads make, so two tests that
// run at once do not see each other's copies.
#[cfg(test)]
type Copies = Arc<std::sync::atomic::AtomicUsize>;

#[cfg(test)]
thread_local! {
    static COUNT_SOURCE: std::cell::RefCell<Option<Copies>> = const { std::cell::RefCell::new(None) };
}

fn checked_source(source: &[u8], clock_step: f64, quanta: f64) -> Result<(), ScheduleError> {
    if !clock_step.is_finite() || !quanta.is_finite() || clock_step < 0.0 || quanta <= 0.0 {
        return Err(ScheduleError::Clock);
    }
    let len = u64::try_from(source.len()).unwrap_or(u64::MAX);
    if len > CHUNK_BYTES {
        refuse(
            SCRIPT_CHUNK_BYTES,
            Kind::Hard,
            CHUNK_BYTES,
            len,
            "script.chunk",
        );
        return Err(ScheduleError::Chunk);
    }
    Ok(())
}

fn is_mailbox(command: &Command) -> bool {
    match command {
        Command::Eval { .. }
        | Command::Grow { .. }
        | Command::Host { .. }
        | Command::Pair { .. }
        | Command::Fault { .. } => true,
        #[cfg(feature = "conformance")]
        Command::Conformance { .. } => true,
        #[cfg(test)]
        Command::Hold { .. } => true,
        _ => false,
    }
}

fn release_slot(waiting: &Mutex<Waiting>, mailbox: bool) {
    let mut waiting = match waiting.lock() {
        Ok(guard) => guard,
        Err(poison) => poison.into_inner(),
    };
    if mailbox {
        waiting.mailbox = waiting.mailbox.saturating_sub(1);
    } else {
        waiting.command = waiting.command.saturating_sub(1);
    }
}

/// Seat the service bodies one held session's lane runs on (Q273a, Q474,
/// Q370, Q445): the email family's `llGetNextEmail`, the damage row's two
/// `RunAsync` bodies, the mail family's three calls and the six experience
/// key-value bodies, over one per-session [`ServiceHost`] and door. A fresh
/// start and a region's restart seat the same bodies (Q802): the pin's
/// restored script keeps its host for its life — the scheduler's `m_Apis`
/// entry stays beside the interpreter — so its email family resolves the
/// same door and its key-value bodies the same experience. A thread the
/// region handed no services boxes the no-services door, which answers the
/// pin's missing-module returns; a thread the region frame did not wire
/// registers neither damage body, and a script calling one faults with the
/// lane's own message.
fn seat_service_bodies(
    lane: &mut Lane,
    item: Uuid,
    object: Uuid,
    facts: Option<GateFacts>,
    service_source: &Option<Arc<dyn ServiceDoorSource>>,
    damage_lane_factory: &Option<DamageLaneFactory>,
    part_facts_ask: &Option<Arc<dyn PartFactsAsk>>,
) {
    // The service wiring's per-session body (Q273a), registered before the
    // session's first drive: a call that yields parks in the body, and the
    // park is handed to the lane below. The body's own context is one per
    // script — the pin's `LSLSystemAPI` reads `m_host` and `m_itemID` off
    // itself (`LSLSystemAPI.cs` 15440, 15458) — so it goes under this item
    // and not in the thread-level map.
    let host = ServiceHost {
        prim: object,
        owner: facts.map_or(Uuid::nil(), |facts| facts.host_owner),
        item,
    };
    let door = service_source
        .as_ref()
        .map_or_else(|| no_services_door(host), |source| source.door(host));
    lane.register_for(
        item,
        "llGetNextEmail".to_owned(),
        LaneRegistration {
            // The pin's shim routes `llGetNextEmail` through `RunAsync`
            // (`SyscallShim.cs` 2345-2357), so the call runs on the async
            // lane: no deadline, and the failure value is never used.
            kind: LaneKind::Async,
            failure: LaneAnswer::Void,
            body: email_next_body(door.clone()),
        },
    );
    // Q474's two `RunAsync` calls (`SyscallShim.cs` 6825 and 7168-7174): the
    // region frame's factory builds each body over the frame's request
    // channel, per session, because each carries the host the script runs
    // on — the pin's bodies read `m_host` off the per-script `LSLSystemAPI`
    // (`LSLSystemAPI.cs` 20170 and 21748 at Pin10).
    if let Some(factory) = damage_lane_factory.as_ref() {
        for name in ["llDamage", "llSetHealth"] {
            if let Some(registration) = factory(name, &host) {
                lane.register_for(item, (*name).to_owned(), registration);
            }
        }
    }
    // Q370's three calls, over the same door and the frame's part-facts
    // seat: `llEmail` on the async lane as `Shim_llEmail` routes it
    // (`SyscallShim.cs` 2331-2343) and both `llTargetedEmail` forms on the
    // service lane as their two `Defer` shims do (6350-6356 and 7148-7155),
    // one registration serving both overloads as the pin's one LSL name
    // does. The facts they send and the recipient rules they read come from
    // the frame, not from this thread (D-Q370), so a session with no ask
    // boxes the bodies with `None` and they answer the pin's
    // `World == null`.
    for (function, registration) in email_registrations(door.clone(), part_facts_ask.clone()) {
        lane.register_for(item, function, registration);
    }
    // The six experience key-value bodies (Q445), registered under this item
    // whether or not the session carries gate facts: the door is the
    // session's own box and the experience id the item's own fact — the pin
    // reads both at the call itself (`LSLSystemAPI.cs` 20535-20559 with
    // `PhloxExperienceAdapter.cs` 230-237), and the bodies hold neither. A
    // session the frame started without facts — a rootless link member —
    // seats them with the nil experience id: the wiki names answer the pin's
    // `0,5` no-experience code (or `0,12` with no store) and the SL names
    // take the owner fallback over the session's nil host owner, the
    // divergences `docs/found/Q445.md` records. The pin resolves its adapter
    // and the item's experience per call and carries no path that closes a
    // script on these calls (KeyValueRequest 20535-20559; the Sync family
    // 20443-20517 with its wrappers 20712-20745), so the lane's no-body
    // fault — which closes the session — is not an answer the pin gives for
    // any of the six. A restore outside a region restart seats no body at
    // all — its `routing` is `None` and its calls fault as they always have
    // (Q802) — while a region's restart seats this same set.
    let experience = facts.map_or(Uuid::nil(), |facts| {
        facts.item.map_or(Uuid::nil(), |item| item.experience_id)
    });
    for (name, registration) in crate::key_value::registrations(Arc::clone(&door), experience) {
        lane.register_for(item, name.to_owned(), registration);
    }
}

fn script_main(
    ready_tx: Sender<Ready>,
    rx: Receiver<Command>,
    waiting: Arc<Mutex<Waiting>>,
    core: Arc<LaneCore>,
    lane_clock: Option<LaneClock>,
    runtime: Arc<SharedRuntime>,
) {
    // The thread's accounting runtime for the scene-call entry's live VM
    // memory publish (Q772): installed once, the runtime is the thread's
    // for its whole life, and every scene call publishes its sample
    // through it before the frame answers.
    crate::scene::install_accounting(&runtime);
    let name = std::thread::current()
        .name()
        .unwrap_or(THREAD_NAME)
        .to_owned();
    let ran = Arc::new(Mutex::new(std::thread::current().id()));
    let _ = ready_tx.send(Ready {
        name,
        ran: Arc::clone(&ran),
    });
    let mut vm = None;
    let mut host = Host {
        running: Vec::new(),
        sleeping: Vec::new(),
        waiting: Vec::new(),
        // The injected-clock lists keep the schedule commands' reading of
        // a fired minimum-delay wake: the entry is consumed with its old
        // semantics and reported nowhere (P4.10).
        collect_min_delay: false,
        fired_min_delay: Vec::new(),
    };
    let mut sessions = HashMap::new();
    let mut perms_sessions: HashMap<u64, executor::PermsSession> = HashMap::new();
    let mut rezzed: HashSet<u64> = HashSet::new();
    // The start parameter each counted rez keeps (Q452): inserted beside
    // `rezzed` on a successful run, retired by `Derez` with the count, and
    // bounded by the same set — every entry's id is counted in `rezzed` while
    // it lives.
    let mut rez_starts: HashMap<u64, i32> = HashMap::new();
    let mut started: HashMap<Uuid, RegionHeld> = HashMap::new();
    let mut next_held = 1u64;
    // The scene-call bridge the region frame installed at startup (Q432c):
    // the drives of a session with an owner run under it, and a thread
    // without one refuses every scene call with its own text.
    let mut scene_bridge: Option<Arc<dyn SceneBridge>> = None;
    // The region's services behind one door per session (Q273a). `None` is a
    // region with no service modules, and every start then boxes the
    // no-services door, whose answers are the pin's missing-module returns.
    let mut service_source: Option<Arc<dyn ServiceDoorSource>> = None;
    // The damage and health row's registration factory (Q474). `None` is a
    // thread the region frame did not wire: every start then registers no
    // body for `llDamage` and `llSetHealth`, and a script calling either
    // faults with the lane's own message.
    let mut damage_lane_factory: Option<DamageLaneFactory> = None;
    // The seat the region frame installed for the email family's lane bodies
    // (Q370): the part-facts ask over the frame's own request channel. `None`
    // is a region that installed none, and every start then boxes the email
    // bodies with no ask, which answers the pin's `World == null` on every
    // path and still sleeps.
    let mut part_facts_ask: Option<Arc<dyn PartFactsAsk>> = None;
    // The region sessions' own run queue and sleep heap, apart from the
    // injected-clock lists the schedule commands drive, on the thread's own
    // monotonic clock.
    let mut region_host = Host {
        running: Vec::new(),
        sleeping: Vec::new(),
        waiting: Vec::new(),
        // The region sessions' heap collects the fired minimum-delay wakes
        // for the pass's delivery (P4.10), as CheckSleepingScripts runs its
        // switch over each consumed entry.
        collect_min_delay: true,
        fired_min_delay: Vec::new(),
    };
    // The service-call lane's script-thread side (P4.21): the outstanding
    // service calls, the parked map, the registrations, the mode and the
    // clock. The mode is the code default `auto`, the pin's configuration
    // default (`PhloxEngine.cs` 328-335).
    let mut lane = Lane::new(
        core,
        LaneMode::Auto,
        lane_clock.unwrap_or(LaneClock::Monotonic {
            epoch: runtime.clock().epoch(),
        }),
    );
    let mut account = ScriptAccount::new();
    // The pass's batch of start and stop requests (Q509a's review FIX 1, built
    // the other way round on the manager's ruling of 29 December: hold back the
    // pass's drives, not the other commands). An entry is the command channel's
    // own depth, `COMMAND_QUEUE` — one command puts one entry in it — so
    // `script.command-queue` bounds it and it needs no bound or a readout of
    // its own.
    let mut enable_batch: Vec<EnableRequest> = Vec::new();
    // The window a batch holds open: `Some(taken)` while `enable_batch` is not
    // empty and the loop is still taking the channel's own commands behind it.
    // The pin applies its whole enable/disable queue at `DoWork`
    // (`PhloxExecutionScheduler.cs` 1363) and only then takes its timeslices at
    // 1370, so no drive runs between the queue's entries; this loop takes one
    // command per pass and runs the pass's drives inside [`region_work`], so the
    // pair is collected here instead. The window holds the pass's drives back —
    // the lane step and `region_work` together, the pass being both — and lets
    // every other command through in the channel's own order, so an admission
    // between two requests has run before the batch is applied, a save is
    // answered in its place, a stop ends the thread where it stands in the
    // channel and a reset between two requests does not break the batch in two,
    // which was the reason for the drain. `taken` counts the commands taken
    // since the batch was opened and closes the window at [`COMMAND_QUEUE`], the
    // channel's own depth, so a producer that keeps refilling cannot hold the
    // pass. Nothing is held in the window itself: a command is taken up out of
    // the channel and its slot released there, so the bound stays charged for
    // every command in flight and no command waits behind the batch.
    let mut window: Option<usize> = None;
    loop {
        // The pin's master scheduler loop (`PhloxMasterScheduler.cs`
        // `WorkLoop`): the lane step first — the deadline sweep and the
        // guarded apply, as `WorkLoop` runs
        // `ProcessServiceDeadlines`/`ProcessSyscallReturns` before its work
        // pass — then the due work, then round again at once while a session
        // is runnable, otherwise wait for a command or the earliest wake. A
        // command is taken between passes, so a busy script does not shut
        // the thread's callers out. A batch holds the pass off entirely (the
        // pin's 1363 before 1370): while the window stands, the pass — both
        // halves, because the pass's drives are the only thing `region_work`
        // runs and the batch must be applied before any of them — does not run.
        if window.is_none() {
            lane_step(&mut lane, &mut started, &mut region_host, &runtime);
            region_work(
                &mut lane,
                &mut started,
                &mut region_host,
                &account,
                scene_bridge.as_ref(),
                &runtime,
                &enable_batch,
            );
            // The batch is this pass's queue and the pass has taken its
            // timeslices: every entry in it has been applied and retired, and
            // the next pass starts with an empty one.
            enable_batch.clear();
        }
        // A window's own take: the channel's next command and nothing else,
        // because the pass that would apply the batch is what this branch is
        // holding back. Every take counts itself, and the count reaching
        // [`COMMAND_QUEUE`] closes the window behind the command it counted, so
        // the pass the next iteration runs applies the batch and the bound is
        // the channel's own depth. A channel that runs empty closes the window
        // at once, which is the ordinary "apply what is queued" the pin's 1363
        // does before its 1370.
        let next = if let Some(taken) = window {
            match rx.try_recv() {
                Ok(command) => {
                    let taken = taken + 1;
                    window = if taken < COMMAND_QUEUE {
                        Some(taken)
                    } else {
                        None
                    };
                    Some(command)
                }
                Err(TryRecvError::Empty) => {
                    window = None;
                    continue;
                }
                Err(TryRecvError::Disconnected) => break,
            }
        } else {
            // The pin waits at most the earliest of the next sleep wake and the
            // earliest service deadline (`PhloxMasterScheduler.cs` 1377,
            // `EarliestServiceDeadline` 1219-1226). The fold holds only while
            // the lane clock shares the sessions' clock basis; the
            // test-injected clock is moved by hand and stepped with `LaneStep`.
            let deadline_wake = if lane.clock_is_monotonic() {
                let now = runtime.now_ms();
                lane.earliest_deadline_delta(now)
                    .map(|delta| now.saturating_add(delta))
            } else {
                None
            };
            let wake = match (region_host.next_wake(), deadline_wake) {
                (Some(sleep), Some(deadline)) => Some(sleep.min(deadline)),
                (Some(sleep), None) => Some(sleep),
                (None, Some(deadline)) => Some(deadline),
                (None, None) => None,
            };
            if !region_host.running.is_empty() {
                match rx.try_recv() {
                    Ok(command) => Some(command),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => break,
                }
            } else if let Some(wake) = wake {
                let wait = Duration::from_millis(wake.saturating_sub(runtime.now_ms()));
                match rx.recv_timeout(wait) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match rx.recv() {
                    Ok(command) => Some(command),
                    Err(_) => break,
                }
            }
        };
        let Some(command) = next else {
            continue;
        };
        // Every slot is released when its command is really taken up, which is
        // the only place it is taken up; `Stop` and `LaneWake` never held one.
        if !matches!(command, Command::Stop | Command::LaneWake) {
            release_slot(&waiting, is_mailbox(&command));
        }
        // Whether the batch already stood when this command was taken. Only the
        // request's own arm opens it and that arm runs to the end of the match,
        // so an arm that `continue`s leaves the window exactly as the take set
        // it: a window iteration has counted itself already, and a pass
        // iteration leaves the window closed so the next iteration runs the
        // pass that applies the batch.
        let batch_stood = !enable_batch.is_empty();
        match command {
            Command::Stop => {
                // The thread is ending: retire every run-time mark, so a
                // frame still holding the runtime reads no session that no
                // longer exists (Q510).
                runtime.clear();
                break;
            }
            Command::Eval { chunk, reply } => {
                let id = std::thread::current().id();
                let result = match chunk.recv() {
                    Ok(chunk) => eval_chunk(&mut vm, &chunk).map(|value| (value, id)),
                    Err(_) => Err(ExecError::Open),
                };
                let _ = reply.send(result);
            }
            Command::Script {
                source,
                lsl,
                reply,
                deliver,
            } => {
                let id = std::thread::current().id();
                let result = match source.recv() {
                    Ok(source) => match timed_run(&mut account, &source, lsl) {
                        Ok(say) => {
                            deliver(&say);
                            Ok((say, id))
                        }
                        Err(error) => Err(error),
                    },
                    Err(_) => Err(ExecError::Open),
                };
                let _ = reply.send(result);
            }
            Command::ScriptSays { source, lsl, reply } => {
                let result = match source.recv() {
                    Ok(source) => timed_run_says(&mut account, &source, lsl),
                    Err(_) => Err(ExecError::Open),
                };
                let _ = reply.send(result);
            }
            Command::RegionStart {
                item,
                asset,
                source,
                change,
                post_on_rez,
                start_parameter,
                run,
                hold,
                mut sink,
                routing,
                facts,
                local,
                url,
                done,
            } => {
                let result = match source.recv() {
                    Ok(source) => {
                        if started.contains_key(&item) {
                            Err(ScheduleError::Engine(
                                "the item is already held on the script thread".to_owned(),
                            ))
                        } else if started.len() >= REGION_HELD {
                            refuse(
                                SCRIPT_REGION_HELD,
                                Kind::Hard,
                                count(REGION_HELD),
                                count(started.len()).saturating_add(1),
                                "script region",
                            );
                            Err(ScheduleError::Held)
                        } else {
                            let clock = RegionClock {
                                sim_fps: account.region_fps(),
                                time_dilation: account.region_time_dilation(),
                            };
                            // The first drive runs under the start's scene-call
                            // context (Q432c): a `state_entry` that makes a scene
                            // call is answered by the bridge for the part the
                            // item belongs to, and the session keeps the owner
                            // for its later drives. The item rides the context
                            // too (Q476, Q443): the call carries the pin's
                            // `m_itemID` — the key the script's own permissions
                            // hang off, and the target the pin's remote-data
                            // bodies name for the event.
                            let owner = SceneOwner::Part(routing.object);
                            // The service bodies the session's lane runs on,
                            // seated before the first drive: a `state_entry`
                            // that makes a yielding call parks in one, and the
                            // park is handed to the lane below.
                            seat_service_bodies(
                                &mut lane,
                                item,
                                routing.object,
                                facts,
                                &service_source,
                                &damage_lane_factory,
                                &part_facts_ask,
                            );
                            // The run-time mark goes in before the first
                            // drive, as the pin's fresh `RuntimeState` is
                            // built with its start reading before
                            // `state_entry` runs (`RuntimeState.cs` 403):
                            // a `state_entry` that reads `llGetTime` is
                            // answered 0 on a still clock (Q510).
                            runtime.mark(SessionId::Item(item), runtime.now_ms());
                            // The start drive's wall clock, which folds into
                            // the session's decaying execution time when the
                            // drive ran and completed (Q772), as the pin's
                            // slice-end write does (PhloxExecutionScheduler.cs
                            // 1467-1471).
                            //
                            // What the engine drives is `run` and not the
                            // parcel's pause alone once Q878's loaded-and-held
                            // start is here. The pin reads the item's stored
                            // flag (397) and the parcel rule (404) separately,
                            // and a script held fresh is neither driven nor
                            // paused: it is loaded, held with its owner's flag
                            // off and its `state_entry` owed (395-405). `paused`
                            // below stays the parcel's figure, as the pin's
                            // `LocalDisable` is, so a held script the parcel
                            // also pauses reads paused and not driven.
                            let driven = run && !hold;
                            let drive_started = Instant::now();
                            let opened = {
                                let _context = drive_context(
                                    scene_bridge.as_ref(),
                                    Some(owner),
                                    SessionId::Item(item),
                                    Some(item),
                                );
                                // `driven` is what the engine runs and `hold`
                                // is what the load owes nothing of (Q878): the
                                // pin's load branch returns at
                                // `PhloxExecutionScheduler.cs` 405, before the
                                // `on_rez` post (542-549) and the arrival
                                // changed (563-583), and the held-fresh arm
                                // posts the `state_entry` alone when the owner
                                // ticks the box (2051-2056). The two arrival
                                // debts go with it and the start parameter
                                // rides on.
                                executor::region_open(
                                    &source,
                                    change,
                                    post_on_rez,
                                    start_parameter,
                                    driven,
                                    hold,
                                    clock,
                                    facts,
                                    url,
                                )
                            };
                            // A parcel-paused or loaded-and-held start ran
                            // nothing and folds nothing, as a pin slice that
                            // never ran carries no execution time; a faulted
                            // drive is the pin's terminated slice, which the
                            // guard at 1467 skips.
                            if driven && opened.is_ok() {
                                runtime.note_drive(
                                    SessionId::Item(item),
                                    drive_started.elapsed().as_secs_f64() * 1000.0,
                                );
                            }
                            match opened {
                                Ok((mut session, mut state, drive)) => {
                                    let held_id = next_held;
                                    next_held = next_held.wrapping_add(1);
                                    // The start drive has run, so the session
                                    // carries its default state's subscriptions
                                    // already: the pin writes them in `Reset`
                                    // before `state_entry` posts
                                    // (`XMRInstRun.cs` 888), and the frame's
                                    // grab path reads the published mask without
                                    // waiting on this thread (Q859). A paused
                                    // start carries them too — a pin script the
                                    // parcel holds is still a script whose state
                                    // declares its handlers.
                                    runtime.publish_subscription(
                                        SessionId::Item(item),
                                        session_subscription_mask(&session),
                                    );
                                    state.paused = !run;
                                    hand_says(&mut sink, &state);
                                    hand_ran(&mut sink, &state);
                                    let mut lane_fault: Option<String> = None;
                                    if state.lane_parked {
                                        // The first drive stopped in a lane
                                        // host call (P4.21): hand the request
                                        // it packed to the lane before the
                                        // session is kept. A call the lane
                                        // cannot take faults the session, as
                                        // a faulted drive leaves nothing
                                        // held.
                                        match hand_parked_call(&mut lane, &mut session, item) {
                                            Ok(LanePark::Handed) => {}
                                            Ok(LanePark::Inline(Ok(outcome))) => {
                                                // `LaneMode::Never` ran the
                                                // body inline: store the
                                                // answer so the next drive
                                                // resumes the handler.
                                                let event = outcome
                                                    .event
                                                    .as_ref()
                                                    .map(|e| (e.key.as_slice(), e.data.as_slice()));
                                                match executor::lane_answer(
                                                    &mut session,
                                                    outcome.value.kind(),
                                                    outcome.value.bytes(),
                                                    event,
                                                ) {
                                                    Ok(()) => state.lane_parked = false,
                                                    Err(error) => {
                                                        lane_fault = Some(error.to_string())
                                                    }
                                                }
                                            }
                                            Ok(LanePark::Inline(Err(fault))) | Err(fault) => {
                                                lane_fault = Some(fault.message);
                                            }
                                        }
                                    }
                                    if let Some(message) = lane_fault {
                                        // The start faulted before the
                                        // session was kept: retire the
                                        // mark published above (Q510).
                                        runtime.forget(SessionId::Item(item));
                                        sink(RegionNote::Fault(message.clone()));
                                        Err(ScheduleError::Engine(message))
                                    } else {
                                        // A fresh session's posted queue is
                                        // empty: nothing waits to deliver, and
                                        // its timer state is the default.
                                        let mut posted = PostedQueue::new();
                                        let mut timer = TimerState::default();
                                        let now = runtime.now_ms();
                                        // The start's own minimum event delay
                                        // observations fold in (P4.10): the
                                        // floor `state_entry`'s
                                        // `llMinEventDelay` left, the deadline
                                        // its handler starts armed, and the
                                        // trace's lines. A paused start ran
                                        // nothing and its state stays empty;
                                        // the first drive's report mirrors it
                                        // back either way.
                                        let mut delay = DelayState::new();
                                        sync_delay(&mut delay, &state, &drive, now);
                                        // The first drive's request applies here,
                                        // as the pin's SetTimer runs inside the
                                        // call during state_entry
                                        // (PhloxExecutionScheduler.cs
                                        // 1231-1256, reached from
                                        // LSLSystemAPI's llSetTimerEvent
                                        // 2802-2819): the next drive's
                                        // begin_drive clears the recorded request
                                        // in the shim, so a start that arms its
                                        // timer in state_entry never gets a
                                        // second chance. The fresh posted queue
                                        // holds no timer event to remove, and no
                                        // head was delivered.
                                        // A parked start's request arms too: its event
                                        // waits in the posted queue until the answer
                                        // resumes the session (P4.21), and the fired
                                        // wake does not make a lane-held session
                                        // runnable.
                                        apply_timer_request(
                                            &mut timer,
                                            &mut region_host,
                                            held_id,
                                            &mut posted,
                                            state.timer_request,
                                            false,
                                            now,
                                        );
                                        let mut held = RegionHeld {
                                            session,
                                            held_id,
                                            paused: !run,
                                            // Q799: a fresh session is born
                                            // enabled and not terminated, as
                                            // `RuntimeState`'s constructor
                                            // leaves it, with no start or stop
                                            // pending. Q878's loaded-and-held
                                            // start is the one exception to the
                                            // first half: the pin's scheduler
                                            // sets `GeneralEnable = false` at
                                            // 401 when the item's stored flag
                                            // is off, and the two flags go off
                                            // together (397-402).
                                            general_enable: !hold,
                                            held_fresh: hold,
                                            terminated: None,
                                            pending_enable: None,
                                            enable_seq: 0,
                                            asset,
                                            owner: Some(owner),
                                            local,
                                            sink,
                                            state: state.clone(),
                                            facts,
                                            posted,
                                            timer,
                                            stopped: None,
                                            delay,
                                            wake_delivery: false,
                                            throttle: ResetThrottle::default(),
                                            touch: TouchState::default(),
                                            posted_log: PostedLog::default(),
                                            pending_post: None,
                                            pending_damage: None,
                                        };
                                        if state.reset {
                                            // A reset in the first drive
                                            // (Q245): the session is fresh and
                                            // its queues empty, so
                                            // `apply_reset`'s clear drops
                                            // nothing, but the throttle counts
                                            // this reset and the session goes
                                            // to the run queue — or the
                                            // throttle's sleep — for its fresh
                                            // `state_entry`, as `ResetNow`'s
                                            // scheduler half does wherever the
                                            // reset ran. A paused start ran
                                            // nothing and never resets. The
                                            // mark the start published above
                                            // restarts here as anywhere else,
                                            // which at this reading is the
                                            // same reading and so moves
                                            // nothing.
                                            apply_reset(
                                                &mut held,
                                                &mut region_host,
                                                &runtime,
                                                item,
                                                now,
                                            );
                                        } else if hold {
                                            // The pin's loaded-and-held branch
                                            // (395-405) leaves the script held
                                            // and on no list: nothing is posted
                                            // and nothing is queued, and the
                                            // owed `state_entry` waits in the
                                            // session's own pending bits until
                                            // the owner ticks the box and
                                            // [`apply_enable_disable`]'s
                                            // held-fresh arm (2049-2057) queues
                                            // it. A parcel-paused script is off
                                            // the queue for the same reason —
                                            // `AddToRunQueue`'s gate (3205-3206)
                                            // — and [`drive_held`]'s guard would
                                            // take it off again while the flag is
                                            // off, as the pin's `Enabled` does.
                                            region_host.forget(held_id);
                                        } else {
                                            schedule_held(
                                                &mut region_host,
                                                held_id,
                                                !run,
                                                &held.state,
                                                now,
                                                false,
                                                None,
                                            );
                                        }
                                        started.insert(item, held);
                                        // Q509a: the admitted session's lifecycle
                                        // goes out with its mark, so a
                                        // `llGetScriptState` of it inside the
                                        // first drive answers the flag this start
                                        // ran under rather than the stored one.
                                        publish_lifecycle(&started, &runtime, item);
                                        Ok(state)
                                    }
                                }
                                Err(fault) => {
                                    // The first drive faulted: nothing is
                                    // held, so the mark published before it
                                    // is retired here (Q510).
                                    runtime.forget(SessionId::Item(item));
                                    // The says the first drive made before
                                    // the fault are handed on once, then
                                    // the fault is the start's answer. A
                                    // kill hands the pin's shout over as
                                    // the say it is and then
                                    // RegionNote::Killed, in the pin's
                                    // order (Q336).
                                    if !fault.says.is_empty() {
                                        sink(RegionNote::Says(fault.says));
                                    }
                                    if fault.killed {
                                        let message = fault.error.to_string();
                                        // The kill clears the item's Running
                                        // flag before it shouts (Q878,
                                        // P4.G12.12a1): `TerminateWithError`
                                        // (`PhloxExecutionScheduler.cs`
                                        // 3452-3478) sets the run state at
                                        // 3455, the engine flag at 3460 and the
                                        // item's inventory flag at 3463, and
                                        // only then logs (3470) and shouts
                                        // (3475). 3464-3468 says why the write
                                        // is not conditional on the script
                                        // having run a while: the crash branch
                                        // returns before its `ScriptChanged`,
                                        // so a death in the first slice was
                                        // never dirty and the next start would
                                        // find the previous asset's row — the
                                        // case this branch is. A compilation
                                        // refusal is not a kill and takes no
                                        // write: the pin's `StateLoadFailed`
                                        // arm (376-381) never reaches
                                        // `TerminateWithError`.
                                        //
                                        // The order is the pin's, so the write
                                        // goes ahead of the shout. `None` is a
                                        // start the routing carried no part for,
                                        // and the pin's door leaves the flag
                                        // alone there (`PhloxEngine.cs` 1002
                                        // answering null, 1004 returning); a
                                        // flag already off is the same no-op at
                                        // 1004.
                                        if let Some(bridge) = scene_bridge.as_ref() {
                                            bridge.set_item_running(local, item, false);
                                        }
                                        sink(RegionNote::Says(vec![kill_shout(asset, &message)]));
                                        sink(RegionNote::Killed { message });
                                    }
                                    match fault.error {
                                        // The compile phase refused the
                                        // source. When the region routes
                                        // this item to YEngine, that is the
                                        // refusal: the report named the
                                        // part, the item and the reason
                                        // once, and nothing is held (D125).
                                        // On another route it is an
                                        // ordinary error.
                                        ExecError::Compile(reason) => {
                                            match refuse_yengine_only_if(
                                                &source,
                                                routing.flags,
                                                &routing.layout,
                                                routing.object,
                                                item,
                                                Some(&reason),
                                            ) {
                                                Some(refusal) => {
                                                    Err(ScheduleError::Refused(refusal))
                                                }
                                                None => Err(from_exec(ExecError::Compile(reason))),
                                            }
                                        }
                                        error => Err(from_exec(error)),
                                    }
                                }
                            }
                        }
                    }
                    Err(_) => Err(ScheduleError::Closed),
                };
                note(&ran);
                done(result);
            }
            Command::RegionStartDocument {
                item,
                asset,
                body,
                change,
                run,
                mut sink,
                routing,
                facts,
                local,
                url,
                done,
            } => {
                let result = match body.recv() {
                    Ok((source, document)) => {
                        if started.contains_key(&item) {
                            Err(ScheduleError::Engine(
                                "the item is already held on the script thread".to_owned(),
                            ))
                        } else if started.len() >= REGION_HELD {
                            refuse(
                                SCRIPT_REGION_HELD,
                                Kind::Hard,
                                count(REGION_HELD),
                                count(started.len()).saturating_add(1),
                                "script region",
                            );
                            Err(ScheduleError::Held)
                        } else {
                            let clock = RegionClock {
                                sim_fps: account.region_fps(),
                                time_dilation: account.region_time_dilation(),
                            };
                            // The first drive runs under the start's scene-call
                            // context (Q432c), the item rides it (Q476, Q443)
                            // and the run-time mark goes in before it (Q510),
                            // as the region start's does.
                            let owner = SceneOwner::Part(routing.object);
                            runtime.mark(SessionId::Item(item), runtime.now_ms());
                            // The document's read happens before the open: the
                            // plan names the state the import sets and carries
                            // the blob the shim places, and a refusal or an
                            // unreadable source decides the open's shape before
                            // the engine runs. An over-bound document rode as
                            // the observed length — the admission wrapper never
                            // copied it — and answers the reader's own bound
                            // refusal, the same record a planned read would
                            // carry; the oversize Phlox envelope rode as the
                            // admission head gate's answer and answers the
                            // envelope refusal, with no byte-bound readout
                            // behind it (P4.15).
                            let read = match document {
                                DocumentBody::Within(doc) => read_start_document(&source, &doc),
                                DocumentBody::Oversize(len) => {
                                    DocumentRead::Refused(refuse_document_bytes(len))
                                }
                                DocumentBody::OversizeEnvelope => {
                                    DocumentRead::Refused(DocumentError::PhloxEnvelope)
                                }
                            };
                            // P4.15: the Phlox carried-state envelope refuses the
                            // start itself, in bound or past the byte bound
                            // within the pin's read cap. The read answered
                            // [`DocumentError::PhloxEnvelope`]: the state is a
                            // Phlox protobuf envelope
                            // (`PhloxEngine.cs` 1665-1689, 1702-1715), and Ferroan ports
                            // neither Phlox's engine nor its state format. The
                            // report names the item and the engine under
                            // [`crate::xstate::PHLOX_ENVELOPE_ROUTE`], the mark
                            // published above is retired as a faulted start's
                            // is (Q510), and no engine runs: the script is
                            // neither reset nor started empty, and nothing is
                            // held. Every other document failure below still
                            // falls back to the fresh default start.
                            if let DocumentRead::Refused(DocumentError::PhloxEnvelope) = &read {
                                runtime.forget(SessionId::Item(item));
                                Err(ScheduleError::PhloxEnvelope(refuse_phlox_envelope(item)))
                            } else {
                                // The fresh default start every document failure
                                // falls back to: the pin deletes the state file and
                                // re-runs the default state
                                // (`XMRInstCtor.cs` 376-440), so a refused document
                                // starts as if there were none, and the refusal
                                // rides the record. The URL rides a clone: the
                                // planned open takes the original.
                                let url_fresh = url.clone();
                                let fresh = |failure: Option<DocumentError>| {
                                    // The remote-load command carries no rez load
                                    // facts, and a refused document's fresh start
                                    // re-runs the pin's default state with no
                                    // on_rez post: the same false and 0 pair the
                                    // synchronous wrappers pass. It carries no
                                    // held load either — Q878's held start has no
                                    // document door — so the last false is
                                    // `held_fresh` and `run` is the whole of the
                                    // start's shape.
                                    executor::region_open(
                                        &source, change, false, 0, run, false, clock, facts,
                                        url_fresh,
                                    )
                                    .map(
                                        |(session, start, drive)| {
                                            (
                                                session,
                                                DocumentStart {
                                                    start,
                                                    plan: None,
                                                    failure,
                                                    current_state: 0,
                                                },
                                                drive,
                                            )
                                        },
                                    )
                                };
                                // The document open's wall clock, which folds into
                                // the session's decaying execution time when the
                                // drive ran and completed (Q772), over the same
                                // span the region start's fold measures: after
                                // the state import returns, the pin still posts
                                // the start events when `m_Running`
                                // (`XMRInstCtor.cs` 393-422 — the return at 626
                                // is inside `LoadScriptState`), and those events
                                // are the slices the open runs before it returns,
                                // each charged at its slice end
                                // (`PhloxExecutionScheduler.cs` 1467-1471).
                                let drive_started = Instant::now();
                                let opened = {
                                    let _context = drive_context(
                                        scene_bridge.as_ref(),
                                        Some(owner),
                                        SessionId::Item(item),
                                        Some(item),
                                    );
                                    match read {
                                        DocumentRead::Planned(plan) => {
                                            // The grant the document's reader
                                            // left holding (P4.13d, Q250): the
                                            // key's canonical text and the
                                            // mask, taken onto the session's
                                            // record before the drive, as the
                                            // pin assigns them to the item
                                            // (XMRInstCtor.cs 1107-1110).
                                            let granter_text = plan.perms.granter.to_string();
                                            match executor::region_open_document(
                                                &source,
                                                &plan.blob,
                                                plan.state_index,
                                                plan.running,
                                                &granter_text,
                                                plan.perms.mask,
                                                change,
                                                run,
                                                clock,
                                                facts,
                                                url,
                                            ) {
                                                Ok((session, restore)) => Ok((
                                                    session,
                                                    DocumentStart {
                                                        start: restore.start,
                                                        plan: Some(plan),
                                                        failure: None,
                                                        current_state: restore.current_state,
                                                    },
                                                    restore.drive,
                                                )),
                                                Err(fault) => {
                                                    // The bound crossings fall back
                                                    // to the fresh default start, as
                                                    // every document failure does;
                                                    // the refuse readout already
                                                    // fired in the wrapper. Any
                                                    // other fault is the start's
                                                    // answer.
                                                    let failure = match &fault.error {
                                                        ExecError::SnapshotParse => {
                                                            Some(DocumentError::Bound {
                                                                id: SCRIPT_SNAPSHOT_PARSE_BYTES,
                                                            })
                                                        }
                                                        ExecError::SnapshotDepth => {
                                                            Some(DocumentError::Bound {
                                                                id: SCRIPT_SNAPSHOT_DEPTH,
                                                            })
                                                        }
                                                        _ => None,
                                                    };
                                                    match failure {
                                                        Some(failure) => fresh(Some(failure)),
                                                        None => Err(fault),
                                                    }
                                                }
                                            }
                                        }
                                        DocumentRead::Refused(failure) => fresh(Some(failure)),
                                        DocumentRead::Unreadable => fresh(None),
                                    }
                                };
                                // The guard matches the pause below: the fresh
                                // fallback runs on `run` alone and a planned
                                // document on `run && plan.running` — a parcel
                                // pause and a cleared Running flag run nothing,
                                // and the ordinary arm folds nothing for them
                                // either; a faulted drive is the pin's terminated
                                // slice, which the guard at 1467 skips. The fold
                                // lands on the mark published above the open, so
                                // the session is there to take it.
                                let folds = match &opened {
                                    Ok((_, state, _)) => match &state.plan {
                                        Some(plan) => run && plan.running,
                                        None => run,
                                    },
                                    Err(_) => false,
                                };
                                if folds {
                                    runtime.note_drive(
                                        SessionId::Item(item),
                                        drive_started.elapsed().as_secs_f64() * 1000.0,
                                    );
                                }
                                match opened {
                                    Ok((mut session, mut state, drive)) => {
                                        let held_id = next_held;
                                        next_held = next_held.wrapping_add(1);
                                        // As the region start's: the imported
                                        // document's state ran, so the session
                                        // carries its subscriptions now and the
                                        // frame reads them without waiting on
                                        // this thread (Q859).
                                        runtime.publish_subscription(
                                            SessionId::Item(item),
                                            session_subscription_mask(&session),
                                        );
                                        // A running document holds its session
                                        // unpaused; a stopped one holds it paused,
                                        // as the pin's `m_Running = false` leaves
                                        // the script (XMRInstCtor.cs 394: the post
                                        // block the run loop reads is gated on it),
                                        // and a parcel pause holds it paused as the
                                        // run flag does. A refused document holds
                                        // the fresh start, which the run flag alone
                                        // pauses.
                                        let paused = match &state.plan {
                                            Some(plan) => !(run && plan.running),
                                            None => !run,
                                        };
                                        state.start.paused = paused;
                                        hand_says(&mut sink, &state.start);
                                        hand_ran(&mut sink, &state.start);
                                        let mut lane_fault: Option<String> = None;
                                        if state.start.lane_parked {
                                            // The first drive stopped in a lane
                                            // host call (P4.21): hand the request
                                            // it packed to the lane before the
                                            // session is kept, as the region
                                            // start's does. A call the lane cannot
                                            // take faults the session, as a
                                            // faulted drive leaves nothing held.
                                            match hand_parked_call(&mut lane, &mut session, item) {
                                                Ok(LanePark::Handed) => {}
                                                Ok(LanePark::Inline(Ok(outcome))) => {
                                                    // `LaneMode::Never` ran the
                                                    // body inline: store the
                                                    // answer so the next drive
                                                    // resumes the handler.
                                                    let event = outcome.event.as_ref().map(|e| {
                                                        (e.key.as_slice(), e.data.as_slice())
                                                    });
                                                    match executor::lane_answer(
                                                        &mut session,
                                                        outcome.value.kind(),
                                                        outcome.value.bytes(),
                                                        event,
                                                    ) {
                                                        Ok(()) => state.start.lane_parked = false,
                                                        Err(error) => {
                                                            lane_fault = Some(error.to_string())
                                                        }
                                                    }
                                                }
                                                Ok(LanePark::Inline(Err(fault))) | Err(fault) => {
                                                    lane_fault = Some(fault.message);
                                                }
                                            }
                                        }
                                        if let Some(message) = lane_fault {
                                            // The start faulted before the session
                                            // was kept: retire the mark published
                                            // above (Q510).
                                            runtime.forget(SessionId::Item(item));
                                            sink(RegionNote::Fault(message.clone()));
                                            Err(ScheduleError::Engine(message))
                                        } else {
                                            // A fresh session's posted queue is
                                            // empty: nothing waits to deliver, and
                                            // its timer state is the default, as
                                            // the region start's is.
                                            let mut posted = PostedQueue::new();
                                            let mut timer = TimerState::default();
                                            let now = runtime.now_ms();
                                            // The start's own minimum event delay
                                            // observations fold in (P4.10): the
                                            // floor the imported state's
                                            // `llMinEventDelay` left, the deadline
                                            // its handler starts armed, and the
                                            // trace's lines. A start that ran
                                            // nothing — a parcel pause or the
                                            // document's cleared Running flag —
                                            // leaves the state empty; the first
                                            // drive's report mirrors it back
                                            // either way.
                                            let mut delay = DelayState::new();
                                            sync_delay(&mut delay, &state.start, &drive, now);
                                            // The first drive's request applies
                                            // here, as the pin's SetTimer runs
                                            // inside the call during the changed
                                            // handler (PhloxExecutionScheduler.cs
                                            // 1231-1256). A parked start's request
                                            // arms too: its event waits in the
                                            // posted queue until the answer resumes
                                            // the session (P4.21), and the fired
                                            // wake does not make a lane-held
                                            // session runnable.
                                            apply_timer_request(
                                                &mut timer,
                                                &mut region_host,
                                                held_id,
                                                &mut posted,
                                                state.start.timer_request,
                                                false,
                                                now,
                                            );
                                            let mut held = RegionHeld {
                                                session,
                                                held_id,
                                                paused,
                                                general_enable: true,
                                                // A document start opens a
                                                // running session and reads no
                                                // stored Running flag, which is
                                                // the only figure that makes the
                                                // pin hold a script fresh
                                                // (`PhloxExecutionScheduler.cs`
                                                // 397-402 at Pin10), so it is
                                                // never a member of
                                                // `m_HeldFresh` and Q878 has
                                                // nothing to add here.
                                                held_fresh: false,
                                                terminated: None,
                                                pending_enable: None,
                                                enable_seq: 0,
                                                asset,
                                                owner: Some(owner),
                                                local,
                                                sink,
                                                state: state.start.clone(),
                                                facts,
                                                posted,
                                                timer,
                                                stopped: None,
                                                delay,
                                                wake_delivery: false,
                                                // A document start is a fresh
                                                // session, so its reset
                                                // throttle starts empty (Q245),
                                                // as the region start's does.
                                                throttle: ResetThrottle::default(),
                                                touch: TouchState::default(),
                                                posted_log: PostedLog::default(),
                                                pending_post: None,
                                                pending_damage: None,
                                            };
                                            if state.start.reset {
                                                // A reset in the document start's
                                                // own first drive (Q245): the
                                                // document arm is the start path
                                                // Q247's imported-state open
                                                // landed on, and it takes the
                                                // same branch the ordinary start
                                                // has. The shim ran the engine
                                                // half inside the drive, but the
                                                // scheduler half — `ResetNow`'s
                                                // (`PhloxExecutionScheduler.cs`
                                                // 841-903) throttle count, the
                                                // run queue or the throttle's
                                                // sleep for the fresh
                                                // `state_entry` — runs here from
                                                // the report or not at all: a
                                                // session left to `schedule_held`
                                                // keeps the drive's `finished`
                                                // false with no sleep, which
                                                // reads as a slice cap
                                                // (`script.region-start-slices`)
                                                // although a reset is not one,
                                                // and the throttle never counts
                                                // the reset the pin counted in
                                                // `OnScriptReset`'s
                                                // `ThrottleScriptResets`
                                                // (`LSLSystemAPI.cs` 691-697,
                                                // 867-890). The reset stop leaves
                                                // the drive's `timer_requested`
                                                // recorded (`executor.cpp`'s
                                                // reset stop clears neither it
                                                // nor the arm), so the request
                                                // applied above is cleared here
                                                // with it: `apply_reset`'s
                                                // `host.forget` takes any armed
                                                // timer wake off the heap and
                                                // `TimerState::default()` takes
                                                // the interval, the handle and
                                                // the arm's reading, as the pin's
                                                // `Reset` zeroes `NextWakeup`,
                                                // `TimerLastScheduledOn` and
                                                // `TimerInterval`
                                                // (`RuntimeState.cs` 410-438).
                                                // The first reset counts 1, never
                                                // past the five, so the session
                                                // goes to the run queue here. A
                                                // paused start ran nothing and
                                                // never resets. The mark the
                                                // start published above restarts
                                                // here as anywhere else, which at
                                                // this reading is the same
                                                // reading and so moves nothing.
                                                apply_reset(
                                                    &mut held,
                                                    &mut region_host,
                                                    &runtime,
                                                    item,
                                                    now,
                                                );
                                            } else {
                                                schedule_held(
                                                    &mut region_host,
                                                    held_id,
                                                    paused,
                                                    &held.state,
                                                    now,
                                                    false,
                                                    None,
                                                );
                                            }
                                            started.insert(item, held);
                                            // Q509a: as the region start's
                                            // admission above, the second
                                            // admission's lifecycle goes out with
                                            // its mark.
                                            publish_lifecycle(&started, &runtime, item);
                                            Ok(state)
                                        }
                                    }
                                    Err(fault) => {
                                        // The start faulted: nothing is held, so
                                        // the mark published before it is retired
                                        // here (Q510). The says the start made
                                        // before the fault are handed on once, then
                                        // the fault is the start's answer. A kill
                                        // hands the pin's shout over as the say it
                                        // is and then RegionNote::Killed, in the
                                        // pin's order (Q336).
                                        runtime.forget(SessionId::Item(item));
                                        if !fault.says.is_empty() {
                                            sink(RegionNote::Says(fault.says));
                                        }
                                        if fault.killed {
                                            let message = fault.error.to_string();
                                            // The same write as the
                                            // [`Command::RegionStart`] kill
                                            // branch, for the same reason and
                                            // in the same order (Q878): a
                                            // document start that dies in its
                                            // first slice is the pin's
                                            // `TerminateWithError` on a script
                                            // with no saved state, and 3463
                                            // clears the item's flag before the
                                            // shout at 3475. A compilation
                                            // refusal takes no write either.
                                            if let Some(bridge) = scene_bridge.as_ref() {
                                                bridge.set_item_running(local, item, false);
                                            }
                                            sink(RegionNote::Says(vec![kill_shout(
                                                asset, &message,
                                            )]));
                                            sink(RegionNote::Killed { message });
                                        }
                                        match fault.error {
                                            // The compile phase refused the
                                            // source. When the region routes this
                                            // item to YEngine, that is the refusal:
                                            // the report named the part, the item
                                            // and the reason once, and nothing is
                                            // held (D125). On another route it is
                                            // an ordinary error.
                                            ExecError::Compile(reason) => {
                                                match refuse_yengine_only_if(
                                                    &source,
                                                    routing.flags,
                                                    &routing.layout,
                                                    routing.object,
                                                    item,
                                                    Some(&reason),
                                                ) {
                                                    Some(refusal) => {
                                                        Err(ScheduleError::Refused(refusal))
                                                    }
                                                    None => {
                                                        Err(from_exec(ExecError::Compile(reason)))
                                                    }
                                                }
                                            }
                                            error => Err(from_exec(error)),
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(_) => Err(ScheduleError::Closed),
                };
                note(&ran);
                done(result);
            }
            Command::RegionState { item, reply } => {
                let _ = reply.send(started.get(&item).map(|held| held.state.clone()));
            }
            Command::RegionPost { item, event, reply } => {
                note(&ran);
                // The pin's delivery decision runs on the scheduler's
                // thread (P4.10): the command takes the loop between
                // passes, so the decision reads the session as its last
                // drive left it.
                let _ = reply.send(post_region_event(
                    &mut lane,
                    &mut started,
                    &mut region_host,
                    &account,
                    scene_bridge.as_ref(),
                    item,
                    event,
                    &runtime,
                ));
            }
            Command::RegionReset { item, reply } => {
                note(&ran);
                // The pin's queued reset route (Q850): the command loop runs
                // only between execute calls, so the reset lands between two
                // drives with the script resting — the one place the pin's
                // `ProcessResets` applies one, and the one place the engine's
                // `!mInExecution` holds without the shim's guard being reached.
                // The thread's bridge rides along so the reset's two frame
                // calls reach the frame as they do inside a drive.
                let reset = reset_held(
                    &mut lane,
                    &mut started,
                    &mut region_host,
                    scene_bridge.as_ref(),
                    &runtime,
                    item,
                    runtime.now_ms(),
                );
                match reply {
                    Some(reply) => {
                        let _ = reply.send(reset);
                    }
                    // The queued door (Q846's review FIX) has no one to
                    // answer: what [`ScriptThread::region_reset`] returns is
                    // a warning here, so the region frame never waits behind
                    // the reset's own listen release and permission end, both
                    // of which round-trip through the frame.
                    None => {
                        if let Err(error) = reset {
                            tracing::warn!(
                                "[PHLOX ENGINE]: ResetScript({item}) refused: {error:?}"
                            );
                        }
                    }
                }
            }
            Command::RegionLifecycle { item, answer } => {
                // The pin's four reads take the lock the writes take
                // (`PhloxExecutionScheduler.cs` 926-928); this command loop
                // is that serialisation point, so the read sees the session
                // exactly as its last applied request and drive left it.
                let lifecycle = started.get(&item).map(RegionHeld::lifecycle);
                match answer {
                    LifecycleAnswer::Channel(reply) => {
                        let _ = reply.send(lifecycle);
                    }
                    // The frame's ask (Q846's review FIX): the answer goes to
                    // the sink this thread holds rather than back to an asker
                    // it must not keep waiting, and `None` is the pin's
                    // `HasScript` false.
                    LifecycleAnswer::Sink(sink) => sink(lifecycle),
                }
            }
            Command::RegionSetEnabled {
                item,
                enable,
                reply,
            } => {
                note(&ran);
                // `ChangeEnabledStatus` (774-783) records the request and
                // wakes the scheduler rather than applying it: the apply is
                // `ProcessEnableDisable`'s, on the next pass. The sequence is
                // this session's own counter, so the entry a read answers
                // carries the number it was asked under.
                record_enable(
                    item,
                    enable,
                    reply,
                    &mut started,
                    &runtime,
                    &mut enable_batch,
                );
                // Q509a's review FIX 1, built the other way round on the
                // manager's ruling of 29 December: the pin's queue holds every
                // request and `ProcessEnableDisable` drains the whole of it in
                // one pass, applied entry by entry, before `DoTimeslices` runs
                // anything (2010-2036, called from `DoWork` 1363 against the
                // timeslices at 1370). This loop takes one command per pass and
                // runs the pass's drives inside [`region_work`], so the rest of
                // the pass's batch is collected here rather than a pass later —
                // by holding the pass's drives back, not the other commands. The
                // window the loop opens once this arm has returned takes the
                // channel's own commands in the channel's own order through the
                // ordinary match, for at most [`COMMAND_QUEUE`] of them, so an
                // admission between two requests has run before the batch is
                // applied, a save is answered in its place, a stop ends the
                // thread where it stands in the channel, and a reset between two
                // requests does not break the batch in two, which was the reason
                // for the drain. Nothing is deferred and no command is held: the
                // loop keeps no inbox of its own, every slot is released when its
                // command is really taken up, and a producer that keeps refilling
                // cannot hold the pass.
            }
            Command::InjectUnmarkedSleep {
                item,
                seconds,
                reply,
            } => {
                // The test-only injection seam (Q630a): the command loop
                // runs only between execute calls, so the write lands with
                // no drive in flight — between the session's drives, the
                // one place a sleep the host did not write can stand until
                // the next drive that does not clear it first meets it.
                let _ = reply.send(inject_unmarked_sleep(&mut started, item, seconds));
            }
            Command::RegionDelayState { item, reply } => {
                let _ = reply.send(region_delay_state(&started, &region_host, item));
            }
            Command::SaveAll { reply, write } => {
                note(&ran);
                // The command loop only runs between execute calls, so every
                // held script is resting here: a drive in flight returned
                // before this command was taken up.
                let mut items: Vec<Uuid> = started.keys().copied().collect();
                items.sort();
                let mut saved = Vec::with_capacity(items.len());
                let mut buf = Vec::new();
                let mut failure = None;
                // One reading for the whole save, so every row's rest is
                // measured against the same clock the pin's capture reads once
                // (`SerializedRuntimeState.cs` 227: `tickCountNow` before the
                // figures it clamps against).
                let now = runtime.now_ms();
                for item in items {
                    let Some(held) = started.get_mut(&item) else {
                        continue;
                    };
                    // Q799's review FIX: the pin saves the wake's *remainder*
                    // and clamps it at the capture time when the wake has
                    // passed (`SerializedRuntimeState.cs` 228-236), so a
                    // restart cannot repeat time the process already spent.
                    // Two readings of "the session's plain sleep" feed it, and
                    // they are the pin's one `NextWakeup`: the heap's absolute
                    // deadline for a session that is asleep, and the figure the
                    // stop kept for `StartAfterStop` (3333) for one that is not
                    // — `UnregisterFromNotifications` takes the handle off the
                    // heap and leaves `st.NextWakeup` alone, which is why the
                    // pin's saved figure survives the stop. The remainder
                    // against this reading is what the restore re-adds, and
                    // `saturating_sub` is the pin's clamp: a wake that passed
                    // before the save leaves zero, not a negative.
                    let sleep_rest_ms = region_host
                        .deadline(held.held_id, Wake::None)
                        .or(held.stopped.as_ref().and_then(|kept| kept.sleep_until))
                        .map(|ready_on| ready_on.saturating_sub(now));
                    buf.clear();
                    match executor::region_save(&held.session, &mut buf) {
                        Ok(()) => saved.push(SavedScript {
                            item,
                            asset: held.asset,
                            state: buf.clone(),
                            // Q799: the pin writes the enable and the reason
                            // into the saved row beside the engine's payload,
                            // and a stop saves on purpose — "a stopped script
                            // never runs again to get itself saved"
                            // (`PhloxExecutionScheduler.cs` 2072) — so a
                            // restart reads them back rather than running
                            // `state_entry` again (3457-3469). Both figures
                            // ride here, the payload holding neither.
                            lifecycle: SavedLifecycle {
                                general_enable: held.general_enable,
                                terminated: held.terminated.clone(),
                            },
                            sleep_rest_ms,
                        }),
                        Err(error) => {
                            failure = Some(from_exec(error));
                            break;
                        }
                    }
                }
                let answer = match failure {
                    Some(error) => Err(error),
                    None => {
                        // The caller's writer takes the payloads on this
                        // thread, so a save whose wait ran out and was given up
                        // still writes the store it was handed when this command
                        // finally comes up behind the drive. A refusal writes
                        // nothing, as it always has.
                        if let Some(write) = write {
                            write(saved.clone());
                        }
                        Ok(saved)
                    }
                };
                let _ = reply.send(answer);
            }
            Command::Restore {
                item,
                asset,
                body,
                sink,
                routing,
                done,
            } => {
                let result = match body.recv() {
                    Ok((source, state, lifecycle, sleep_rest_ms)) => {
                        if started.contains_key(&item) {
                            Err(ScheduleError::Engine(
                                "the item is already held on the script thread".to_owned(),
                            ))
                        } else if started.len() >= REGION_HELD {
                            refuse(
                                SCRIPT_REGION_HELD,
                                Kind::Hard,
                                count(REGION_HELD),
                                count(started.len()).saturating_add(1),
                                "script region",
                            );
                            Err(ScheduleError::Held)
                        } else {
                            let clock = RegionClock {
                                sim_fps: account.region_fps(),
                                time_dilation: account.region_time_dilation(),
                            };
                            match executor::region_restore(&source, &state, clock) {
                                Ok((session, state)) => {
                                    let held_id = next_held;
                                    next_held = next_held.wrapping_add(1);
                                    // The region's restart seats the restored
                                    // session the way a fresh start seats its
                                    // own (Q802): the service bodies its lane
                                    // runs on, and the run-time mark the
                                    // `llGetTime` family reads before the
                                    // first drive after the restore
                                    // (`RuntimeState.cs` 403, Q510). The pin's
                                    // restored script keeps its host for its
                                    // life, so both belong to it from the
                                    // moment it comes back. A restore outside
                                    // a region restart carries no routing and
                                    // seats neither, its scene calls refused
                                    // as they always were (Q432c).
                                    if let Some(routing) = routing.as_ref() {
                                        seat_service_bodies(
                                            &mut lane,
                                            item,
                                            routing.object,
                                            routing.facts,
                                            &service_source,
                                            &damage_lane_factory,
                                            &part_facts_ask,
                                        );
                                        runtime.mark(SessionId::Item(item), runtime.now_ms());
                                    }
                                    // The restored session's subscriptions come
                                    // with the state its payload carried, as the
                                    // pin's restored script keeps the mask its
                                    // last `SetScriptEvents` wrote
                                    // (`XMRInstBackend.cs` 609). Publish what the
                                    // engine reads now, before the first drive
                                    // after the restore (Q859). A restore with no
                                    // routing published no mark above, so this
                                    // publishes nothing and the item answers no
                                    // subscriptions, as an unheld session does.
                                    //
                                    // The word is the **effective** one and not
                                    // the declared one (Q859's review FIX 2, the
                                    // same gate [`effective_subscription`] gives
                                    // the enable transition): the pin's restore
                                    // runs through the load path, whose
                                    // `interp.SetScriptEventFlags()`
                                    // (`PhloxExecutionScheduler.cs` 374) sits
                                    // after the state came back out of the
                                    // payload and so reads the row's own
                                    // `GeneralEnable`, and
                                    // `LSLSystemAPI.cs` 562-569 answers zero
                                    // when it is off. A row saved stopped — the
                                    // crash and the owner's stop both save it so
                                    // — therefore restores answering no
                                    // subscription, and the group it sits in is
                                    // draggable the moment the region is up
                                    // instead of holding still until someone
                                    // ticks the checkbox. The figure is
                                    // `lifecycle.general_enable`, the row's own
                                    // and the one the `RegionHeld` below is born
                                    // with, so the two reads cannot part.
                                    runtime.publish_subscription(
                                        SessionId::Item(item),
                                        if lifecycle.general_enable {
                                            session_subscription_mask(&session)
                                        } else {
                                            0
                                        },
                                    );
                                    // Q799: the enable the row was saved with
                                    // decides whether the restored session is
                                    // scheduled at all. The pin restores a
                                    // stopped row frozen — "nothing goes on the
                                    // run queue or the sleep heap and its timer
                                    // is not armed. Its RunState, frame and
                                    // timer's time left are kept for
                                    // StartAfterStop"
                                    // (`PhloxExecutionScheduler.cs` 440-445) —
                                    // gating both arms on `ScriptState.Enabled`
                                    // (449-465). Ferroan's payload carries no
                                    // RunState of its own, so the gate is the
                                    // saved enable and a stopped row leaves the
                                    // session off every list. A terminated row
                                    // is saved stopped (`close_faulted` writes
                                    // both figures together), and the drive's
                                    // own head guard would skip it in any case.
                                    let enabled = lifecycle.general_enable;
                                    let now = runtime.now_ms();
                                    // Q799's review FIX: the rest a stopped row's
                                    // sleep owes, kept while the session is frozen.
                                    // The pin rebases the saved wake onto the
                                    // restoring process's clock in
                                    // `SerializedRuntimeState.ToRuntimeState`
                                    // (`Source/InWorldz.Phlox/Serialization/SerializedRuntimeState.cs`
                                    // 317-320: `relativeNextWakeup =
                                    // currentTickCount + (NextWakeup -
                                    // StateCapturedOn)`, clamped at zero) and the
                                    // restore's `Sleeping` arm tracks it only when
                                    // the row is enabled
                                    // (`PhloxExecutionScheduler.cs` 456-462), the
                                    // stopped row's wake staying in the state for
                                    // `StartAfterStop` 2121-2124 to re-track when
                                    // the owner ticks Running (440-445: "Its
                                    // RunState, frame and timer's time left are
                                    // kept for StartAfterStop").
                                    //
                                    // The figure is the row's own
                                    // `sleep_rest_ms` (Q799's review FIX); the
                                    // payload's sleep field is only the fallback
                                    // for a row that carries none. The engine
                                    // writes a **duration** and nothing ever
                                    // decrements it (`Executor/src/Script.cpp`
                                    // 224, 321 and 886 set it, 696 writes it,
                                    // 923 reads it), so a payload saved 200 ms
                                    // into a 300 ms sleep still answers 300 ms,
                                    // and adding that to the new reading repeats
                                    // the 200 ms the process already spent. The
                                    // pin saves the clamped remainder instead
                                    // (`SerializedRuntimeState.cs` 228-236) and
                                    // this save reads that remainder off the heap
                                    // the way the stop does (3333). A row with no
                                    // figure behaves as every restore before
                                    // this one did: the enable finds no rest,
                                    // [`start_after_stop`] queues the session and
                                    // the drive's `region_continue` clears the
                                    // engine's sleep on the premise that the host
                                    // served it, so the rest of the sleep is
                                    // finished at once.
                                    let mut stopped_rest = None;
                                    if enabled {
                                        // The scheduler drives the restored
                                        // session from where its payload left
                                        // it: a sleep parks on the heap, work
                                        // left goes on the run queue, and a
                                        // finished script stays held. Nothing is
                                        // posted yet: the payload carries no host
                                        // state, so the queue the session opens
                                        // with is empty and no head is pending.
                                        schedule_held(
                                            &mut region_host,
                                            held_id,
                                            false,
                                            &state,
                                            now,
                                            false,
                                            sleep_rest_ms,
                                        );
                                    } else {
                                        region_host.forget(held_id);
                                        // `PhloxExecutionScheduler.cs` 483-491,
                                        // Q878 (P4.G12.12a1): the row came out of
                                        // the region database with the item's
                                        // Running flag at the default, true,
                                        // because the database never stores it —
                                        // the pin's own comment at 485-488 says
                                        // so — so the flag is written off here to
                                        // agree with the saved engine choice, and
                                        // the viewer's checkbox and the row both
                                        // say stopped. Without it the session is
                                        // correctly frozen and the checkbox still
                                        // reads running, which is the gap
                                        // `script-lifecycle-p4-g12-12a-q799.md`
                                        // names as the scene's half.
                                        //
                                        // The order is the pin's: the run-state
                                        // arms above (447-481) take the session
                                        // off the lists, then the flag (488),
                                        // then its own line. `None` is a restore
                                        // the restart carried no routing for, and
                                        // the pin's `req.Prim.LocalId` has no
                                        // answer there either; the door leaves it
                                        // alone (`PhloxEngine.cs` 1002, 1004).
                                        if let Some(bridge) = scene_bridge.as_ref() {
                                            bridge.set_item_running(
                                                routing.as_ref().and_then(|r| r.local),
                                                item,
                                                false,
                                            );
                                        }
                                        // The enabled arm's figure, the same one:
                                        // the row's remainder when it carries one
                                        // and the payload's duration otherwise.
                                        // A sleep whose wake passed before the
                                        // save leaves a remainder of zero and the
                                        // wake lands on the restoring reading —
                                        // the pin's clamp at capture
                                        // (`SerializedRuntimeState.cs` 228-236)
                                        // rebased at 317-320, `NextWakeup` equal
                                        // to the current tick and tracked as a
                                        // sleep that is due at once — rather than
                                        // a whole further sleep counted from it.
                                        let rest = sleep_rest_ms
                                            .or((state.sleep > 0.0).then(|| sleep_ms(state.sleep)));
                                        if let Some(rest) = rest {
                                            stopped_rest = Some(StoppedRest {
                                                sleep_until: Some(now.saturating_add(rest)),
                                                // The pin keeps the timer's time
                                                // left for the same start (465-470,
                                                // `m_StoppedTimerLeft`), but the
                                                // interval lives in host state the
                                                // save payload does not carry, so a
                                                // restored session has no timer to
                                                // arm and there is no figure to
                                                // keep. The stop's own arm reads it
                                                // off the heap; nothing here can.
                                                timer_left: None,
                                            });
                                        }
                                    }
                                    started.insert(
                                        item,
                                        RegionHeld {
                                            session,
                                            held_id,
                                            paused: false,
                                            // Q799: the session is born with the
                                            // row's own lifecycle figure, so a
                                            // restart does not run a script the
                                            // owner had stopped or the engine
                                            // had killed. What survives is that
                                            // figure, not the item's flag — the
                                            // region database never stores the
                                            // flag
                                            // (`PhloxExecutionScheduler.cs`
                                            // 483-489), which is why the pin
                                            // saves the enable into the script
                                            // state on a stop (2072) and on a
                                            // crash (3469) and reads it back
                                            // here (440-465). The pin's other
                                            // half of the read is
                                            // `SetItemRunningFlag(false)` (483),
                                            // which pushes the viewer's checkbox
                                            // off to agree; Q878 gave it a door
                                            // and the stopped arm above writes
                                            // it, so the checkbox and the row now
                                            // say what the session says.
                                            general_enable: enabled,
                                            // A restored row is never a member of
                                            // the pin's `m_HeldFresh`: the
                                            // restore arm does not add one
                                            // (440-465), so the row's first
                                            // enable takes `StartAfterStop`'s arm
                                            // and not the held-fresh one, however
                                            // the row's own flag reads.
                                            held_fresh: false,
                                            terminated: lifecycle.terminated,
                                            pending_enable: None,
                                            enable_seq: 0,
                                            asset,
                                            // The routing a region's restart
                                            // carries (Q802): the part the
                                            // item lives in, as the fresh
                                            // start's owner (Q294), and
                                            // `None` for a restore with no
                                            // routing, whose scene calls stay
                                            // refused (Q432c).
                                            owner: routing
                                                .as_ref()
                                                .map(|routing| SceneOwner::Part(routing.object)),
                                            // The part's local id the restart
                                            // resolved (Q372's review FIX),
                                            // for the reset's HTTP release;
                                            // `None` when the scene no longer
                                            // holds the part or the restore
                                            // carries no routing.
                                            local: routing.as_ref().and_then(|r| r.local),
                                            sink,
                                            state: state.clone(),
                                            // The gate facts the restart
                                            // resolved for the session's
                                            // gated calls (Q347), and `None`
                                            // for a restore with no routing or
                                            // a rootless member, which drives
                                            // with the nil host and no item.
                                            facts: routing.as_ref().and_then(|r| r.facts),
                                            posted: PostedQueue::new(),
                                            timer: TimerState::default(),
                                            // Q799's review FIX: a stopped row's
                                            // sleep rest, rebased onto this clock
                                            // above, kept while the session is
                                            // frozen for the owner's start to arm.
                                            stopped: stopped_rest,
                                            // The restored session starts
                                            // with an empty minimum event
                                            // delay state (P4.10): the
                                            // payload carries no queue, no
                                            // floor and no trace, and the
                                            // next drive's report mirrors
                                            // the engine's floor back.
                                            delay: DelayState::new(),
                                            wake_delivery: false,
                                            // A restored session carries no
                                            // touch sequence: the pin's save
                                            // payload holds the engine state,
                                            // not the scheduler's
                                            // `TouchActive` / `CurrentTouchDetectVars`
                                            // / `m_TouchHandles` (Q272), so a
                                            // restored script's next
                                            // `touch_start` opens a fresh
                                            // sequence.
                                            touch: TouchState::default(),
                                            posted_log: PostedLog::default(),
                                            pending_post: None,
                                            pending_damage: None,
                                            // The reset throttle starts
                                            // fresh (Q245): the pin's
                                            // `m_resetSecond`/`m_resetCount`/
                                            // `ResetSleepCount` live on the
                                            // API object the save payload
                                            // does not carry, so a restored
                                            // script's storm count begins
                                            // again.
                                            throttle: ResetThrottle::default(),
                                        },
                                    );
                                    // Q509a: the restored session's lifecycle
                                    // goes out with its mark, carrying the row's
                                    // own enable and termination figures. A
                                    // restored script's `llGetScriptState` then
                                    // answers the row rather than the item's
                                    // stored flag, which is the pin's own order
                                    // (`PhloxEngine.cs` 2185-2192 reads the
                                    // scheduler before it reads the item).
                                    publish_lifecycle(&started, &runtime, item);
                                    Ok(state)
                                }
                                Err(fault) => {
                                    // A refused restore hands nothing on:
                                    // the session never opened, and no drive
                                    // ran, so there are no says. The engine's
                                    // refusal text is the answer.
                                    Err(from_exec(fault.error))
                                }
                            }
                        }
                    }
                    Err(_) => Err(ScheduleError::Closed),
                };
                note(&ran);
                done(result);
            }
            Command::Snapshot { body, reply } => {
                let id = std::thread::current().id();
                let result = match body.recv() {
                    Ok((source, blob)) => {
                        let clock = RegionClock {
                            sim_fps: account.region_fps(),
                            time_dilation: account.region_time_dilation(),
                        };
                        run_snapshot_script(&source, &blob, clock).map(|say| (say, id))
                    }
                    Err(_) => Err(ExecError::Open),
                };
                let _ = reply.send(result);
            }
            Command::PostListen { item, post } => {
                // The pin's admission runs in the queue's own rules (the depth,
                // the retain and the overflow kinds); a dropped event is reported
                // by the queue's bound readout. An item the thread does not hold
                // loses the event with no readout, as the remote-data post does:
                // a script the region removed between the match and the post is
                // the pin's `PostScriptEvent` answering false.
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::Listen(post));
                    if queued && !held.state.lane_parked {
                        // A queued event is what makes the session
                        // runnable, as the pin's QueueEvent marks
                        // the script and the scheduler's next
                        // DoTimeslices drives it. A session the lane
                        // holds is parked until the answer resumes it
                        // (P4.21), so the event waits in its posted
                        // queue and the run queue does not wake it:
                        // the pin starts an event only for a script in
                        // `RuntimeState.Status.Waiting` and queues
                        // every other state's, including one inside a
                        // syscall
                        // (`PhloxExecutionScheduler.cs` 1846-1868).
                        // Waking a parked session instead gives the
                        // next drive a lane call the lane already took,
                        // which the take refuses and the drive then
                        // faults the session with, losing the pending
                        // answer and this event together. The fired
                        // timer's admission makes the same check
                        // (`region_work`).
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostRemoteData { item, post } => {
                // The pin's pump posts through `PostScriptEvent`, which
                // answers false when the scheduler is gone or the item is
                // not registered, and the pump ignores the answer
                // (`XmlRequest.cs` 121-126): a script removed between the
                // module's drain and the post loses the event with no
                // readout, and this does the same. A queued event makes the
                // session runnable for its next drive, as the listen post
                // does (`PhloxExecutionScheduler.PostEvent` →
                // `m_WorkArrived`).
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::RemoteData(post));
                    if queued {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostHttpResponse { item, post } => {
                // The pin's pump posts through `PostObjectEvent`
                // (`HttpRequest.cs` 102-104), which answers false when the
                // item is not registered and the pump moves on: a script
                // removed between the module's drain and the post loses the
                // event with no readout, and this does the same. A queued
                // event makes the session runnable for its next drive, as
                // the remote-data post does.
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::HttpResponse(post));
                    if queued {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostHttpRequest { item, post } => {
                // The pin's handler posts through the engine's own queue
                // (`UrlModule.cs` 807 at Pin10 `7dbaf74dd6`), which posts
                // nothing when the item is gone: a script removed between the
                // listener's hit and the post loses the event with no readout,
                // and this does the same.
                //
                // The event queues on the session's posted queue and not on
                // the engine's URL events (Q844a). The pin appends it to the
                // one `RuntimeState.QueueEvent` its script's events share
                // (`RuntimeState.cs` 482) and delivers the oldest
                // (`PhloxExecutionScheduler.cs` 1527), so a request that
                // arrives between two posted events runs between them; a
                // queue the engine keeps beside that one delivers it after
                // both, which is the overtake the review found. It also
                // carries the admission the pin's `ProcessEventQueue` runs
                // before it marks the script runnable (1846-1868): a session
                // the lane holds parks until the answer resumes it, and an
                // idle session inside its floor's window queues and arms the
                // wake once instead of waking. Both are the listen post's
                // rules, and the inbound request takes them for the same
                // reason — it is an event of the script's queue like any
                // other. The depth and the drop count are therefore the
                // posted queue's, `script.event-queue`.
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::HttpRequest(post));
                    if queued && !held.state.lane_parked {
                        let now = runtime.now_ms();
                        if held.state.finished && held.delay.holds(now) {
                            // The pin's floor branch (1846-1857): an idle
                            // script inside its own minimum delay queues the
                            // event and arms the heap wake once, and the
                            // expiry releases it. Arming is what the floor
                            // needs here: `sync_delay` folds a handler start's
                            // floor into the deadline and arms nothing, so
                            // without this the second request runs at the
                            // first one's timestamp. The delivery's own start
                            // arms nothing either (Q844a): the wake's release
                            // of a posted head is the pin's
                            // `DeliverNextQueuedEvent`, and
                            // [`RegionHeld`]'s `wake_delivery` mark carries
                            // that exemption to the drive that delivers, so a
                            // third request arriving at the same instant
                            // starts at once where the pin's `MinDelayHolds`
                            // reads false (3157-3159). The drive's hold check
                            // is the rule's other half: a post that arrives
                            // while the session is not idle meets it there.
                            if !region_host.min_delay_armed(held.held_id)
                                && region_host
                                    .sleep(held.held_id, held.delay.next_allowed_on, Wake::MinDelay)
                                    .is_err()
                            {
                                let _ = region_host.enqueue(held.held_id);
                            }
                        } else {
                            // A session the lane holds is parked until the
                            // answer resumes it (P4.21), and one that is
                            // neither parked nor inside its window is made
                            // runnable for its next drive, as the listen
                            // post's is.
                            let _ = region_host.enqueue(held.held_id);
                        }
                    }
                }
            }
            Command::PostObject { item, post, reply } => {
                // The item's own wiring posts to a session the region holds:
                // an item the thread does not hold is refused, as the listen
                // post's is, and the post runs the pin's queue rules for it
                // (Q272).
                let result = match started.get_mut(&item) {
                    None => Err(ScheduleError::Engine(
                        "the item is not held on the script thread".to_owned(),
                    )),
                    Some(held) => object_post(held, &mut region_host, runtime.now_ms(), post),
                };
                let _ = reply.send(result);
            }
            Command::PostObjectTouch { route, post } => {
                // The pin's gate, read off the parts' subscription masks
                // (Q837): the touched part takes the post when any held item
                // of it subscribes the event (`part.ScriptEvents &
                // scriptEvents.touch_start` and its two siblings,
                // `Scene.PacketHandlers.cs` 315-429 at Pin10 `7dbaf74dd6`),
                // and the root takes it when the touched part did not handle
                // the event or the part carries `llPassTouches` (the pin's
                // `if (!part.PassTouches) return;` before its root branch,
                // gated on `partLocalId != rootLocalId`). Each part that
                // takes it posts to every held item of it in inventory
                // order, as the pin's `DrainPrimLane` hands the one
                // `EventParams` to every `LSLText` item
                // (`PhloxEngine.cs` 2036-2044); an item the thread does not
                // hold is skipped, as the pin's `PostScriptEvent` answers
                // false and the lane moves on, and an item with no handler
                // for the event drops the post at its delivery, as the
                // recording's no-handler section shows. The aggregate the
                // gate reads is the held items' masks OR-ed together, as the
                // pin's part aggregate ORs every entry of `m_scriptEvents`
                // (`SceneObjectPart.cs` 5451-5465 at Pin10 `7dbaf74dd6`), and
                // an entry leaves it only when the script instance is removed
                // (`RemoveScriptEvents` 3212-3229, called from
                // `SceneObjectPartInventory.cs` 787 and `Scene.Inventory.cs`
                // 1935 and 2040): a stopped script keeps its entry,
                // `StopScriptInstance` (838-845) removing nothing. A Ferroan
                // session leaves `started` only when its drive faults or the
                // engine refuses it, so a faulted script stops gating the post
                // here and keeps gating it there; docs/found/Q837.md records
                // that.
                let bit = 1u64 << (post.event.index() as u64 - 1);
                let mut child_handled = false;
                for item in &route.items {
                    if let Some(held) = started.get(item)
                        && session_subscription_mask(&held.session) & bit != 0
                    {
                        child_handled = true;
                        break;
                    }
                }
                if child_handled {
                    for item in &route.items {
                        if let Some(held) = started.get_mut(item) {
                            // `object_post` always answers Ok: the queue's own
                            // refusals land in the posted log.
                            let _ =
                                object_post(held, &mut region_host, runtime.now_ms(), post.clone());
                        }
                    }
                }
                if (route.pass_touches || !child_handled)
                    && let Some(root) = &route.root
                {
                    let mut root_handled = false;
                    for item in &root.items {
                        if let Some(held) = started.get(item)
                            && session_subscription_mask(&held.session) & bit != 0
                        {
                            root_handled = true;
                            break;
                        }
                    }
                    if root_handled {
                        for item in &root.items {
                            if let Some(held) = started.get_mut(item) {
                                let _ = object_post(
                                    held,
                                    &mut region_host,
                                    runtime.now_ms(),
                                    post.clone(),
                                );
                            }
                        }
                    }
                }
            }
            Command::PostedEvents { item, reply } => {
                let events = started.get_mut(&item).map(|held| held.posted_log.take());
                let _ = reply.send(events);
            }
            Command::PostDataserver { item, post } => {
                // The pin's fan-out posts through `PostScriptEvent`, which
                // answers false when the item is not registered and moves
                // on (`PhloxEngine.cs` 2155-2163): a script removed between
                // the fetch answer and the post loses the event with no
                // readout, and this does the same. The asker's copy queues
                // ordinary and the marked others' under the half-depth
                // pre-check, as the pin's scheduler admits them
                // (`PhloxExecutionScheduler.cs` 1787, 1822), and a queued
                // event makes the session runnable for its next drive —
                // except one the lane holds, which waits in its posted
                // queue until the answer resumes it, as the listen post's
                // does (`PhloxExecutionScheduler.cs` 1846-1868: the pin
                // starts an event only for a `Waiting` script).
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::Dataserver(post));
                    if queued && !held.state.lane_parked {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostTarget { item, post } => {
                // The frame's target check posts through the pin's
                // `PostScriptEvent` path (`EventManager.cs` 2360-2440: each
                // trigger invokes the engine's subscription, which posts to
                // the item), and a post to an item the scheduler no longer
                // holds loses the event with no readout, as the pump's and
                // the fan-out's do. The event queues ordinary — the pin keeps
                // past the depth limit only `ON_REZ`, `STATE_ENTRY`,
                // `STATE_EXIT` and `TIMER` (`OverflowsQueueLimit`,
                // `PhloxExecutionScheduler.cs` 1995-1997) — and makes the
                // session runnable for its next drive, except one the lane
                // holds, which waits in its posted queue until the answer
                // resumes it, as the dataserver post's does
                // (`PhloxExecutionScheduler.cs` 1846-1868: the pin starts an
                // event only for a `Waiting` script).
                //
                // The script's own handler mask gates the post here and not at
                // the drive (Q466). The pin gates one level up, on the object's
                // aggregated `m_scriptListens_atTarget` and its three siblings
                // (`SceneObjectGroup.cs` 578-581, built at 3076-3129 and tested
                // at 6392 and 6434), so a kind no script on the object listens
                // for is never even computed; Ferroan has no aggregate this
                // turn, and the session's own bit is the same test at the same
                // point in the observable behaviour — the state's handler mask
                // drops an event the script has no handler for at the drive
                // anyway, as the pin's `FindEventHandler` does. Dropping it
                // here rather than there is what keeps the queue honest: the
                // walk runs every frame, so a script with a target and no
                // handler would otherwise fill its 64-deep posted queue with
                // events it cannot take and refuse the real ones behind them.
                if let Some(held) = started.get_mut(&item)
                    && session_handles_target(&held.session, post.event)
                {
                    let queued = held.posted.push(SessionPost::Target(post));
                    if queued && !held.state.lane_parked {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostChanged { item, change } => {
                // The same drop-not-held shape as the remote-data post, and
                // the same runnable mark: a queued changed event makes the
                // session runnable for its next drive, as the pin's
                // QueueEvent does for every event (`PostEvent` →
                // `m_WorkArrived`).
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::Changed(change));
                    if queued {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostShout { item, text } => {
                // The pin's fetch-failure shout, which runs on the thread
                // pool's own thread and lands on the session's DEBUG_CHANNEL
                // through the same chat path every say rides
                // (`LSLSystemAPI.cs` 426, 437 through `ShoutError` 658-663):
                // the sink takes the note as a drive's says do
                // (`hand_says`), and an item the thread does not hold loses
                // the shout with its event. The text arrives pre-cut; the
                // frame's `script_error_shout` is the one construction.
                if let Some(held) = started.get_mut(&item) {
                    (held.sink)(RegionNote::Says(vec![HostSay {
                        channel: DEBUG_CHANNEL,
                        message: text.into_bytes(),
                    }]));
                }
            }
            Command::PostLinkMessage { item, post } => {
                // The pin's `PostScriptEvent` answers false when the scheduler
                // is gone or the item is not registered, and `DrainPrimLane`
                // ignores the answer (`PhloxEngine.cs` 2022-2059): a script
                // the region let go between the walk and the post loses the
                // message with no readout, and this does the same. A queued
                // event makes the session runnable for its next drive, and a
                // session the lane holds is not woken, for the reason
                // `Command::PostListen` states (P4.21).
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::LinkMessage(post));
                    if queued && !held.state.lane_parked {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostControl { item, post } => {
                if let Some(held) = started.get_mut(&item) {
                    // Halcyon's rule the pin keeps: a control whose change
                    // word is zero — the viewer repeating held keys, nothing
                    // new — is not queued while a control already waits
                    // (`PhloxExecutionScheduler.cs` 1860-1865,
                    // `IsNullChangeControl` + `ControlQueued`). With nothing
                    // waiting it queues, as the pin's does.
                    let suppressed = post.changed == 0 && held.posted.has_control();
                    if !suppressed {
                        let queued = held.posted.push(SessionPost::Control(post));
                        if queued {
                            let _ = region_host.enqueue(held.held_id);
                        }
                    }
                }
            }
            Command::PostDamage { item, post } => {
                // Q474's delivery: every path that does not queue the post
                // signals its completion here, as the pin's damage delivery
                // signals a post that was not made
                // (`PhloxEngine.cs` 1884-1886: `AddCount`, then `Signal` on
                // the false answer, and on the drop the scheduler's delivery
                // makes of it, `PhloxExecutionScheduler.cs` 1751-1864). A
                // queued post makes the session runnable for its next drive,
                // except one the lane holds, which waits in its posted queue
                // until the answer resumes it, as the other kinds' posts do.
                let mut dropped = None;
                if let Some(held) = started.get_mut(&item) {
                    match held.posted.push_damage(post) {
                        Ok(()) => {
                            if !held.state.lane_parked {
                                let _ = region_host.enqueue(held.held_id);
                            }
                        }
                        Err(post) => dropped = Some(post),
                    }
                } else {
                    dropped = Some(post);
                }
                if let Some(post) = dropped
                    && let Some(done) = post.done
                {
                    done();
                }
            }
            Command::PostObjectRez { item, root } => {
                // The same drop-not-held shape and the same runnable mark as
                // the link message's post, for the same reason: the pin's
                // `PostScriptEvent` answers false when the scheduler is gone or
                // the item is not registered, and `DrainPrimLane` ignores the
                // answer (`PhloxEngine.cs` 2022-2059), so a script the region
                // let go between the frame's walk and this post loses the event
                // with no readout. A state with no `object_rez` handler drops
                // the post at the delivery point, as the pin's
                // `FindEventHandler` null does (`PhloxExecutionScheduler.cs`
                // 1811-1813), and that drop is the engine's, not this loop's.
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::ObjectRez(root));
                    if queued && !held.state.lane_parked {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostAttach { item, key } => {
                // The same drop-not-held shape and the same runnable mark as
                // the object_rez post, for the same reason: the pin reaches
                // the scheduler through `TriggerOnAttach`,
                // `PhloxEngine.OnAttach` and `DrainPrimLane` exactly as a rez's
                // does (`AttachmentsModule.cs` 743 into `PhloxEngine.cs`
                // 1315-1323 at Pin10), so a script the region let go between
                // the frame's walk and this post loses the event with no
                // readout. A state with no `attach` handler drops the post at
                // the delivery point, as the pin's `FindEventHandler` null does
                // (`PhloxExecutionScheduler.cs` 1811-1813), and that drop is
                // the engine's, not this loop's.
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::Attach(key));
                    if queued && !held.state.lane_parked {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostLinksetData { item, post } => {
                // The same drop-not-held shape as the link-message post, and
                // the same runnable mark: the pin's fan-out reaches the
                // scheduler through `PostObjectEvent` and `DrainPrimLane`
                // exactly as a link message's does
                // (`PhloxEngine.cs` 2070-2088 at Pin10), a queued event makes
                // the session runnable for its next drive, and a session the
                // lane holds is not woken, for the reason
                // `Command::PostListen` states (P4.21).
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::LinksetData(post));
                    if queued && !held.state.lane_parked {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostRunTimePermissions { item, mask } => {
                // The same drop-not-held shape and the same runnable mark as
                // the object_rez post: the pin reaches the scheduler through
                // `PostObjectEvent` and `DrainPrimLane` exactly as a rez's
                // does (`LSLSystemAPI.cs` 3281-3283 into `PhloxEngine.cs`
                // 1968-2059 at Pin10), so a script the region let go between
                // the grant write and this post loses the event with no
                // readout. A state with no `run_time_permissions` handler
                // drops the post at the delivery point, as the pin's
                // `FindEventHandler` null does
                // (`PhloxExecutionScheduler.cs` 1811-1813), and that drop is
                // the engine's and not this loop's.
                if let Some(held) = started.get_mut(&item) {
                    let queued = held.posted.push(SessionPost::RunTimePermissions(mask));
                    if queued && !held.state.lane_parked {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::PostSensor { item, post } => {
                // The same drop-not-held shape and the same runnable mark as
                // the object_rez post, with the one difference the pin's own
                // post makes: a sweep reaches the scheduler through
                // `PostScriptEvent(ts.itemID, ...)` and not through
                // `DrainPrimLane`, so it names the one item the repeater
                // belongs to and no other script of the prim hears it
                // (`SensorRepeat.cs` 208, 239 and 243-246 into `PhloxEngine.cs`
                // 1773-1797 at Pin10).
                //
                // Two of the pin's own admission rules run here and not at the
                // drive, in the pin's order, and both are Q845's review's (Q845).
                //
                // `PhloxExecutionScheduler.cs` 1803 drops an outside event for a
                // script that is not `Enabled` — and `Enabled` is the persisted
                // flag conjoined with the parcel rule (`RuntimeState.cs` 347-353),
                // which is this session's `general_enable` and `paused` as one
                // conjunction, the same one `RegionHeld::running` reads and the
                // one `apply_reset`'s `joined` takes. Ferroan's drive already
                // refuses to run a stopped or paused session (Q799, the guard
                // above `region_drive`), so without this rule a sweep that
                // arrived during a stop was not lost: it waited in the posted
                // queue, which a stop does not clear, and the owner's start ran
                // it — a stale miss heard after a restart, where the pin queues
                // nothing at all. A termination is not part of `Enabled` and is
                // not gated here either; the drive's own guard takes it, as the
                // pin's `DoTimeslices` takes a `Killed` run state nowhere.
                //
                // 1811-1813 drops an event the current state has no handler for,
                // ahead of the depth cap at 1828, so an unhandled sweep costs the
                // pin a question and nothing else. Ferroan asked that question at
                // the delivery point only, where the post had already taken a
                // slot: 64 misses of a script declaring `sensor` and not
                // `no_sensor` filled all 64 and the hit behind them was refused.
                // [`executor::session_handles_sensor`] asks it here, on the
                // session's own mask, for the reason Q466's target gate states.
                //
                // The pin's crossing-only hold at 1783 stands above 1803 and
                // keeps what arrives for a script held only by its object's
                // crossing; Ferroan has no such hold — the parcel is the only
                // hold bit a session keeps, as `RegionHeld::paused`'s own note
                // records — so nothing stands between the two rules and this
                // queue, and the pin's order needs no Ferroan counterpart here.
                if let Some(held) = started.get_mut(&item)
                    && held.general_enable
                    && !held.paused
                    && session_handles_sensor(&held.session, post.event)
                {
                    let queued = held.posted.push(SessionPost::Sensor(post));
                    if queued && !held.state.lane_parked {
                        let _ = region_host.enqueue(held.held_id);
                    }
                }
            }
            Command::SessionState { item, reply } => {
                let state = started.get(&item).map(|held| SessionState {
                    now: runtime.now_ms(),
                    interval_ms: held.timer.interval_ms,
                    handles: u64::from(held.timer.armed),
                    armed_at: held.timer.armed_at,
                    wake: region_host.next_wake(),
                    queue: held.posted.kind_names().collect(),
                    runstate: if region_host.plain_sleep(held.held_id) {
                        RunState::Sleeping
                    } else {
                        RunState::Waiting
                    },
                    listens: u64::from(held.state.listens),
                    reset_sleeps: held.throttle.sleeps,
                });
                let _ = reply.send(state);
            }
            Command::SetRegionClock { now, reply } => {
                // The verification seam's freeze, in the cell the shared
                // clock reads (Q510): every reading on this thread — the
                // scheduler's, the marks' and the frame's answers — takes
                // this value until `None` lifts it.
                runtime.clock().freeze(now);
                // The drain: run the scheduler's passes at the reading
                // until nothing is runnable or a cap stops it, as the
                // recording's harness pumps the master loop until its
                // condition holds. Two caps, because a pass is not a unit
                // of work: the passes bound the rounds, and the drives
                // bound the script time those rounds cost however many
                // sessions each one drives. Without the second, 256 passes
                // against REGION_HELD busy sessions are 16,384 drives —
                // minutes of the script thread inside this one command,
                // with every other command queued behind it.
                let mut passes = 0u64;
                let mut drives = 0u64;
                let mut capped = false;
                loop {
                    // The batch this command found standing, if any (Q509a's
                    // review FIX 1): a request the loop took before this one
                    // opened the window, and the window holds the loop's own
                    // pass off — the pass being the drives — so the drain is
                    // the pass that applies it. `region_work` applies the
                    // batch before its drives, as the pin's `DoWork` applies
                    // the queue at 1363 before its timeslices at 1370, and
                    // the clear below is what makes the drain's second and
                    // later passes take an empty one: the entries are spent,
                    // and applying them twice would run the same start or
                    // stop twice. The drain takes no commands of its own.
                    drives += region_work(
                        &mut lane,
                        &mut started,
                        &mut region_host,
                        &account,
                        scene_bridge.as_ref(),
                        &runtime,
                        &enable_batch,
                    ) as u64;
                    enable_batch.clear();
                    passes += 1;
                    if region_host.running.is_empty() {
                        break;
                    }
                    if passes >= REGION_PUMP_PASSES {
                        capped = true;
                        report_pump_cap(passes);
                        break;
                    }
                    if drives >= REGION_PUMP_DRIVES {
                        capped = true;
                        report_pump_drives(drives);
                        break;
                    }
                }
                // The batch is spent, so the window that held this loop's pass
                // off has nothing left to hold off: close it here rather than
                // let the loop take up to [`COMMAND_QUEUE`] more commands
                // behind an empty batch.
                window = None;
                note(&ran);
                let _ = reply.send(Ok(RegionPump {
                    passes,
                    drives,
                    capped,
                }));
            }
            Command::Rez {
                id,
                source,
                lsl,
                routing,
                start_param,
                deliver,
                done,
            } => {
                let body = source.recv();
                if rezzed.contains(&id) {
                    done(Err(RezError::Rezzed));
                    continue;
                }
                if rezzed.len() >= REZZED {
                    refuse(
                        SCRIPT_REZZED,
                        Kind::Hard,
                        count(REZZED),
                        count(rezzed.len()).saturating_add(1),
                        "script rez",
                    );
                    done(Err(RezError::Full));
                    continue;
                }
                let Ok(source) = body else {
                    done(Err(RezError::Exec(ExecError::Open)));
                    continue;
                };
                note(&ran);
                // The rezzed script's `state_entry` runs under the scene-call
                // context of its part (Q432c): `RezRouting.object` is the
                // part's local id, the `LocalId` the pin's `TriggerRezScript`
                // posts (`SceneObjectPartInventory.cs` 557-558). The drive
                // carries no script item (Q476, Q443): `Command::Rez`
                // carries the script's local id (`u64`), not its item UUID,
                // so a scene call that reads the item finds none — the pin's
                // null item, whose branches answer silent, and a remote-data
                // call refuses the ways the pin's bodies need an item id for.
                // The run-time mark goes in before the run, as the pin's
                // rezzed script gets a fresh `RuntimeState` before its
                // `state_entry` (`RuntimeState.cs` 403); the run is the
                // whole life this thread keeps of the script — a rez'd
                // default script is not held — so the mark retires as soon
                // as the run returns, whatever it returned (Q510).
                runtime.mark(SessionId::Rez(id), runtime.now_ms());
                let ran_result = {
                    let _context = drive_context(
                        scene_bridge.as_ref(),
                        Some(SceneOwner::Local(routing.object)),
                        SessionId::Rez(id),
                        None,
                    );
                    timed_run(&mut account, &source, lsl)
                };
                runtime.forget(SessionId::Rez(id));
                match ran_result {
                    Ok(say) => {
                        rezzed.insert(id);
                        // The start parameter rides the count (Q452): the
                        // pin's fresh instance keeps `req.StartParam` as its
                        // `StartParameter` (`PhloxExecutionScheduler.cs` 368),
                        // and `ScriptThread::rez_start_param` answers what the
                        // count keeps.
                        rez_starts.insert(id, start_param);
                        deliver(&say);
                        done(Ok(say));
                    }
                    // The compile phase refused the source. When the region
                    // routes this script to YEngine, that is the refusal
                    // rather than an ordinary error: the report named the
                    // object, the item and the reason once, and the script is
                    // not started (D125). On another route the same failure
                    // is an ordinary error.
                    Err(ExecError::Compile(reason)) => {
                        match refuse_yengine_only_if(
                            &source,
                            routing.flags,
                            &routing.layout,
                            routing.object,
                            id,
                            Some(&reason),
                        ) {
                            Some(refusal) => done(Err(RezError::Refused(refusal))),
                            None => done(Err(RezError::Exec(ExecError::Compile(reason)))),
                        }
                    }
                    Err(error) => done(Err(RezError::Exec(error))),
                }
            }
            Command::Derez { id, done } => {
                note(&ran);
                let removed = rezzed.remove(&id);
                // The start parameter retires with the count (Q452); an id
                // the thread never counted has no record to take.
                rez_starts.remove(&id);
                done(removed);
            }
            Command::RezStartParam { id, reply } => {
                let _ = reply.send(rez_starts.get(&id).copied());
            }
            Command::EndFrame {
                sim_fps,
                time_dilation,
            } => {
                note(&ran);
                account.end_frame(TICK_FREQUENCY);
                let sim_fps = sim_fps.unwrap_or_else(|| account.region_fps());
                account.set_region_clock(sim_fps, time_dilation);
            }
            Command::Report {
                per_frame_factor,
                update_time_factor,
                sim_fps,
                publish,
            } => {
                note(&ran);
                if let Some(sim_fps) = sim_fps {
                    let dilation = account.region_time_dilation();
                    account.set_region_clock(sim_fps, dilation);
                }
                let held = rezzed.len().saturating_add(sessions.len());
                account.set_running(i32::try_from(held).unwrap_or(i32::MAX));
                publish(account.report(per_frame_factor, update_time_factor));
            }
            Command::Ossl {
                denial,
                named,
                gate,
                reply,
            } => {
                note(&ran);
                // The gate itself for the per-function checks the `os*` rows
                // make (Q347), then the master switch's text for the
                // shim's placeholders (Q418).
                executor::set_ossl_gate_state(gate);
                let verdicts: Vec<(&str, &str)> = named
                    .iter()
                    .map(|(name, text)| (name.as_str(), text.as_str()))
                    .collect();
                let verdicts = executor::set_ossl_named_verdicts(&verdicts);
                let denial = executor::set_ossl_denial(denial.as_deref());
                let _ = reply.send(verdicts && denial);
            }
            Command::Throttles { throttles, reply } => {
                note(&ran);
                executor::set_engine_throttles(
                    throttles.format_string_throttle,
                    throttles.chat_throttle,
                );
                let _ = reply.send(true);
            }
            Command::SceneBridge { bridge, reply } => {
                note(&ran);
                scene_bridge = Some(bridge);
                let _ = reply.send(true);
            }
            Command::ServiceSource { source, reply } => {
                note(&ran);
                service_source = Some(source);
                let _ = reply.send(true);
            }
            Command::DamageLaneFactory { factory, reply } => {
                note(&ran);
                damage_lane_factory = Some(factory);
                let _ = reply.send(true);
            }
            Command::PartFactsAsk { ask, reply } => {
                note(&ran);
                part_facts_ask = Some(ask);
                let _ = reply.send(true);
            }
            Command::Clock { done } => {
                note(&ran);
                let clock = RegionClock {
                    sim_fps: account.region_fps(),
                    time_dilation: account.region_time_dilation(),
                };
                done(clock);
            }
            Command::LaneRegister {
                function,
                registration,
                reply,
            } => {
                lane.register(function, registration);
                let _ = reply.send(());
            }
            Command::LaneStep { reply } => {
                lane_step(&mut lane, &mut started, &mut region_host, &runtime);
                let _ = reply.send(lane.stats());
            }
            Command::LaneStats { reply } => {
                let _ = reply.send(lane.stats());
            }
            // The wake carries nothing: the pass that follows runs the lane
            // step, which takes every return posted so far. Clearing the flag
            // here, before that drain, is what lets the next post rouse the
            // loop again — a return posted while the flag stood is already on
            // the queue this pass drains, so it needs no wake of its own.
            Command::LaneWake => lane.core().clear_wake(),
            Command::Grow {
                requested,
                source,
                reply,
            } => {
                let value = match source.recv() {
                    Ok(source) => memory_grow(requested, &source),
                    Err(_) => Err(ExecError::Open),
                };
                note(&ran);
                let _ = reply.send(value);
            }
            Command::Host { source, reply } => {
                let value = match source.recv() {
                    Ok(source) => memory_host(&source),
                    Err(_) => Err(ExecError::Open),
                };
                note(&ran);
                let _ = reply.send(value);
            }
            Command::Pair { source, reply } => {
                let value = match source.recv() {
                    Ok(source) => memory_pair(&source),
                    Err(_) => Err(ExecError::Open),
                };
                note(&ran);
                let _ = reply.send(value);
            }
            Command::Fault { source, reply } => {
                let value = match source.recv() {
                    Ok(source) => memory_fault(&source),
                    Err(_) => Err(ExecError::Open),
                };
                note(&ran);
                let _ = reply.send(value);
            }
            #[cfg(feature = "conformance")]
            Command::Conformance {
                source,
                name,
                case,
                reply,
            } => {
                let value = match source.recv() {
                    Ok(source) => run_conformance(&source, &name, case),
                    Err(_) => Err(ExecError::Open),
                };
                note(&ran);
                let _ = reply.send(value);
            }
            Command::Enqueue { id, reply } => {
                let _ = reply.send(host.enqueue(id));
            }
            Command::Sleep {
                id,
                ready_on,
                wake,
                reply,
            } => {
                let _ = reply.send(host.sleep(id, ready_on, wake));
            }
            Command::Tick { now, reply } => {
                let (schedule, _fired, _fired_touch, error) = host.tick(now);
                let _ = reply.send(match error {
                    Some(error) => Err(error),
                    None => Ok(schedule),
                });
            }
            Command::Quanta {
                source,
                clock_step,
                quanta,
                reply,
            } => {
                let result = match source.recv() {
                    Ok(source) => {
                        executor::run_quanta(&source, clock_step, quanta).map_err(from_exec)
                    }
                    Err(_) => Err(ScheduleError::Closed),
                };
                let _ = reply.send(result);
            }
            Command::Begin {
                id,
                source,
                clock_step,
                quanta,
                reply,
            } => {
                // Take the body first so a refused open still accepts the
                // copy the caller made after the command queue admitted it.
                let body = source.recv();
                if sessions.contains_key(&id) {
                    let _ = reply.send(Err(ScheduleError::Engine(
                        "script is already open".to_owned(),
                    )));
                    continue;
                }
                if sessions.len() >= RUN_QUEUE {
                    refuse(
                        SCRIPT_RUN_QUEUE,
                        Kind::Hard,
                        count(RUN_QUEUE),
                        count(sessions.len()).saturating_add(1),
                        "script run",
                    );
                    let _ = reply.send(Err(ScheduleError::Run));
                    continue;
                }
                let source = match body {
                    Ok(source) => source,
                    Err(_) => {
                        let _ = reply.send(Err(ScheduleError::Closed));
                        continue;
                    }
                };
                match executor::open_session(&source, clock_step, quanta) {
                    Ok((session, slice)) => {
                        if slice.status != 0 {
                            sessions.insert(id, session);
                        } else {
                            host.forget(id);
                        }
                        let _ = reply.send(Ok(slice));
                    }
                    Err(error) => {
                        host.forget(id);
                        let _ = reply.send(Err(from_exec(error)));
                    }
                }
            }
            Command::Resume { id, reply } => {
                if host.asleep(id) || host.waiting(id) {
                    let _ = reply.send(Err(ScheduleError::Parked));
                    continue;
                }
                let open = sessions.contains_key(&id);
                let step = match sessions.get_mut(&id) {
                    Some(session) => session.resume().map_err(from_exec),
                    None => Err(ScheduleError::Engine("script is not open".to_owned())),
                };
                let finished = step.as_ref().ok().is_some_and(|slice| slice.status == 0);
                if open && (finished || step.is_err()) {
                    sessions.remove(&id);
                    host.forget(id);
                }
                let _ = reply.send(step);
            }
            Command::PermsOpen {
                id,
                source,
                task,
                owner,
                reply,
            } => {
                // Take the body first so a refused open still accepts the
                // copy the caller made after the command queue admitted it.
                let body = source.recv();
                note(&ran);
                if perms_sessions.contains_key(&id) {
                    let _ = reply.send(Err(ScheduleError::Engine(
                        "script is already open".to_owned(),
                    )));
                    continue;
                }
                if perms_sessions.len() >= PERMS_SESSIONS {
                    refuse(
                        SCRIPT_PERMS_SESSIONS,
                        Kind::Hard,
                        count(PERMS_SESSIONS),
                        count(perms_sessions.len()).saturating_add(1),
                        "script perms",
                    );
                    let _ = reply.send(Err(ScheduleError::Perms));
                    continue;
                }
                let source = match body {
                    Ok(source) => source,
                    Err(_) => {
                        let _ = reply.send(Err(ScheduleError::Closed));
                        continue;
                    }
                };
                let clock = RegionClock {
                    sim_fps: account.region_fps(),
                    time_dilation: account.region_time_dilation(),
                };
                match executor::PermsSession::open(&source, &task, &owner, clock) {
                    Ok((session, run)) => {
                        perms_sessions.insert(id, session);
                        let _ = reply.send(Ok(run));
                    }
                    Err(error) => {
                        let _ = reply.send(Err(from_exec(error)));
                    }
                }
            }
            Command::PermsAnswer {
                id,
                granter,
                answer,
                reply,
            } => {
                note(&ran);
                let step = match perms_sessions.get_mut(&id) {
                    Some(session) => session.answer(&granter, answer).map_err(from_exec),
                    None => Err(ScheduleError::Engine("script is not open".to_owned())),
                };
                let _ = reply.send(step);
            }
            Command::PermsClose { id, reply } => {
                note(&ran);
                let existed = perms_sessions.remove(&id).is_some();
                let _ = reply.send(existed);
            }
            #[cfg(test)]
            Command::Hold { entered, release } => {
                let _ = entered.send(());
                let _ = release.recv();
            }
        }
        // A request this command opened, and the only kind of command that
        // opens one: hold the pass off and take the channel's own commands
        // behind it, counting this one as the first take. A batch that already
        // stood keeps the window the take set, count and all, so the bound is
        // the commands taken since the batch was opened and not per request.
        if !batch_stood && !enable_batch.is_empty() {
            window = Some(1);
        }
    }
    // Every route the loop leaves by breaking retires the marks, not only
    // `Command::Stop`'s own above: the command channel ending ends the thread
    // the same way, at the breaks in the take that a disconnected channel
    // reaches, and the frame holds an `Arc` of this runtime after the thread is
    // gone. A panic unwinding through a drive skips this line; what such a
    // thread leaves is bounded by the session bounds, and the frame reads a
    // runtime only for a session that runtime's own thread published.
    runtime.clear();
    // Stop the lane's workers and join them, as the pin's scheduler
    // teardown waits for its service threads. A worker blocked in a body
    // is the caller's to release first: the join waits for it.
    lane.core().stop_and_join();
}

impl Drop for ScriptThread {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parked_script_keeps_its_prints_while_another_runs() {
        let mut thread = ScriptThread::start().unwrap();
        assert_ne!(thread.id(), std::thread::current().id());
        let first = b"print(\"one\")\nlocal total = 0\nfor i = 1, 80 do\n    total += i\nend\nprint(\"two\")\n";
        let mut slice = thread.begin_script(1, first, 0.001, 0.005).unwrap();
        let mut steps = 0;
        while !slice.printed.contains("one") && slice.status == 1 && steps < 16 {
            slice = thread.resume_script(1).unwrap();
            steps += 1;
        }
        assert!(slice.printed.contains("one"), "{}", slice.printed);
        assert!(!slice.printed.contains("two"), "{}", slice.printed);
        assert_eq!(slice.status, 1);

        let mut other = thread
            .begin_script(2, b"print(\"bee\")\n", 0.001, 0.005)
            .unwrap();
        steps = 0;
        while other.status == 1 && steps < 8 {
            other = thread.resume_script(2).unwrap();
            steps += 1;
        }
        assert_eq!(other.status, 0);
        assert!(other.printed.contains("bee"));

        let mut again = thread.resume_script(1).unwrap();
        steps = 0;
        while again.status == 1 && steps < 32 {
            again = thread.resume_script(1).unwrap();
            steps += 1;
        }
        assert_eq!(again.status, 0, "{}", again.printed);
        assert_eq!(again.printed.matches("one").count(), 1);
        assert!(again.printed.contains("two"), "{}", again.printed);
        thread.stop().unwrap();
    }

    /// The Q342 review's FIX: a scheduled script calls the nine base64 and
    /// URL functions the same way a default script does. Before the fix the
    /// names were nil in the scheduled environment and the first call
    /// faulted; the deprecated XOR binding also needed a sleep-recording
    /// context valid there, so its 300 ms write lands in the session's own
    /// record instead of past it. The values are the Phlox recording's
    /// (fixtures/script-oracle/base64.txt) and the functions.rs unit tests.
    #[test]
    fn a_scheduled_script_calls_the_base64_and_url_functions() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"\
print(ll.StringToBase64(\"abc\"))
print(ll.Base64ToString(\"YWJjZGVm\"))
print(ll.IntegerToBase64(1))
print(tostring(ll.Base64ToInteger(\"AB==\")))
print(ll.XorBase64Strings(\"YWJj\", \"YWJk\"))
print(ll.XorBase64StringsCorrect(\"YWJj\", \"YWJk\"))
print(ll.XorBase64(\"YWJj\", \"YWJk\"))
print(ll.EscapeURL(\"a b\"))
print(ll.UnescapeURL(\"%FF%41\"))
";
        let mut slice = thread.begin_script(1, source, 0.001, 0.005).unwrap();
        let mut steps = 0;
        while slice.status == 1 && steps < 16 {
            slice = thread.resume_script(1).unwrap();
            steps += 1;
        }
        assert_eq!(slice.status, 0, "{}", slice.printed);
        assert_eq!(
            slice.printed,
            "YWJj\nabcdef\nAAAAAQ==\n1048576\nAAAH\nAAAH\nAAAH\na%20b\n%FFA"
        );
        thread.stop().unwrap();
    }

    #[test]
    fn an_oversize_quanta_is_refused_before_it_is_queued() {
        let thread = ScriptThread::start().unwrap();
        let source = vec![b'a'; (CHUNK_BYTES as usize) + 1];
        let error = thread.run_quanta(&source, 0.001, 0.005).unwrap_err();
        assert!(matches!(error, ScheduleError::Chunk));
    }

    /// The scheduled-script environment installs the P4.F1.7 bindings too
    /// (the review's fault: a scheduled call to `iw.SubStringIndex`
    /// faulted because the quanta environment omitted the registration the
    /// default script's run carries). Both scheduled entries reach them —
    /// the one-shot run and the kept session — and so does the region
    /// start, the production path for a loaded prim's scripts (the second
    /// review's fault: `populate_start` omitted the registration, and a
    /// region start calling the bindings faulted with "runtime error").
    #[test]
    fn a_scheduled_script_calls_the_string_bindings() {
        // The capture takes strings only, so every result is tostring'ed:
        // a missing binding would fault the concat or tostring on nil.
        let source = b"print(tostring(iw.SubStringIndex(\"a\", \"a\", 0, 1)))\n\
                       print(tostring(ll.ToUpper(\"ab\")))\n\
                       print(tostring(iw.ReverseString(\"ab\")))\n\
                       print(tostring(iw.Char2Int(\"A\", 0)))\n\
                       print(tostring(iw.Int2Char(65)))\n";
        let want = "0\nAB\nba\n65\nA";
        let mut thread = ScriptThread::start().unwrap();
        // An `Ok` return is the run finished (the engine resumes a
        // preempted first window to completion); the prints are the proof
        // the bindings ran.
        let run = thread.run_quanta(source, 0.001, 0.005).unwrap();
        assert_eq!(run.printed, want, "the one-shot scheduled run");
        let mut slice = thread.begin_script(1, source, 0.001, 0.005).unwrap();
        let mut steps = 0;
        while slice.status == 1 && steps < 8 {
            slice = thread.resume_script(1).unwrap();
            steps += 1;
        }
        assert_eq!(slice.status, 0, "{}", slice.printed);
        assert_eq!(slice.printed, want, "the kept scheduled session");
        // The region-start environment carries the same bindings, and the
        // values are the pin's: `llStringLength` counts UTF-16 code units
        // (`LSLSystemAPI.cs` 15568, `str?.Length`), so the astral character
        // is 2 — the engine's own table counts code points — and
        // `iwReverseString` reverses the units (15788-15792). The probe the
        // review ran through `region_start` faulted with "runtime error"
        // before the registration; a wrong body would say 1 or fault.
        // The third say is a lone high surrogate, and the outbox carries
        // the pin's bytes for it: `iwInt2Char(55296)` leaves the engine as
        // the three-byte lone-surrogate encoding, and the say record
        // converts it to the one U+FFFD .NET's UTF-8 encoder writes — the
        // byte the strings recording's `i2c.surro` say pins. Without the
        // conversion the consumer's lossy read would expand the encoding
        // into three U+FFFDs, and the scene chat would carry them where
        // the pin carries one.
        const REGION_START_STRINGS: &[u8] = b"default {\
            state_entry() {\
                llSay(0, (string)llStringLength(\"\xF0\x9F\x98\x80\"));\
                llSay(0, iwReverseString(\"ab\"));\
                llSay(0, iwInt2Char(55296));\
            }\
        }";
        let start = thread
            .region_start(
                item(341),
                asset(341),
                REGION_START_STRINGS,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished, "the region start ran to its end");
        assert_eq!(
            start.says,
            vec![
                HostSay {
                    channel: 0,
                    message: b"2".to_vec(),
                },
                HostSay {
                    channel: 0,
                    message: b"ba".to_vec(),
                },
                HostSay {
                    channel: 0,
                    message: b"\xEF\xBF\xBD".to_vec(),
                },
            ],
            "the region-start script called the string bindings"
        );
        thread.stop().unwrap();
    }

    /// The region-start environment carries the nine base64 and URL
    /// bindings too (`populate_start` reaches `register_pure`, whose
    /// generated entries carry the nine), so a script that
    /// starts with a region calls them the way a default script does —
    /// the review's carry-up note. The deprecated XOR binding's sleep
    /// write belongs to a run's record: the region-start context is a
    /// StartRecord, which keeps no sleep, so the write checks the
    /// context's kind tag and records nothing there; the binding still
    /// answers with the pin's values, both recorded in
    /// `fixtures/script-oracle/base64.txt` (`sleep.two`'s `AAAH` and
    /// `esc.words`' `a%20b`), and the run reaches its end.
    #[test]
    fn a_region_start_script_calls_the_xor_base64_binding() {
        const REGION_START_XOR: &[u8] = b"default {\
            state_entry() {\
                llSay(0, llXorBase64Strings(\"YWJj\", \"YWJk\"));\
                llSay(0, llEscapeURL(\"a b\"));\
            }\
        }";
        let mut thread = ScriptThread::start().unwrap();
        let start = thread
            .region_start(
                item(342),
                asset(342),
                REGION_START_XOR,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished, "the region start ran to its end");
        assert_eq!(
            start.says,
            vec![
                HostSay {
                    channel: 0,
                    message: b"AAAH".to_vec(),
                },
                HostSay {
                    channel: 0,
                    message: b"a%20b".to_vec(),
                },
            ],
            "the region-start script called the base64 and URL bindings"
        );
        thread.stop().unwrap();
    }

    // The region-start sources are test literals. The expected event shape is
    // the fixture `fixtures/region-start/start.txt`, checked below.
    const REGION_START_BOTH: &[u8] = b"default {\
        state_entry() { llSay(0, \"entered\"); }\
        changed(integer change) { llSay(1, (string)change); }\
    }";
    const REGION_START_ENTRY_ONLY: &[u8] = b"default { state_entry() { llSay(0, \"entered\"); } }";
    const REGION_START_WITH_REZ: &[u8] = b"default {\
        state_entry() { llSay(0, \"entered\"); }\
        on_rez(integer param) { llSay(2, \"rez\"); }\
        changed(integer change) { llSay(1, (string)change); }\
    }";
    /// The rez-start script (Q450b): the three handlers, the `on_rez`
    /// saying the load's parameter back, so the parameter rides the says and
    /// the post order reads off them.
    const REGION_START_REZ_SCRIPT: &[u8] = b"default {\
        state_entry() { llSay(0, \"entered\"); }\
        on_rez(integer param) { llSay(2, \"rez \" + (string)param); }\
        changed(integer change) { llSay(1, (string)change); }\
    }";

    /// One region-start test item id. The pin registers the interpreter by
    /// item id, so every test that holds a session uses its own id.
    fn item(id: u128) -> Uuid {
        Uuid::from_u128(id)
    }

    /// One region-start test asset id, apart from every test item id. The
    /// engine does not read it; a kill test names the asset its recording
    /// shouts (Q336).
    fn asset(id: u128) -> Uuid {
        Uuid::from_u128(0x9000_0000_0000_0000_0000_0000_0000_0000 + id)
    }

    /// The longest a test waits for the scheduler loop to hand over a note.
    const NOTE_WAIT: Duration = Duration::from_secs(20);

    /// The routing a region-start test hands the script thread: no stored
    /// choice, on a region with the shipped ini's layout (Phlox the default,
    /// both engines loaded, no saved state). Its sources carry no
    /// `//YEngine:` header, so a compile failure stays an ordinary error.
    fn test_routing() -> StartRouting {
        StartRouting {
            object: Uuid::nil(),
            flags: 0,
            layout: crate::routing::EngineLayout::from_region("InWorldz.Phlox", true, true),
        }
    }

    /// A sink that drops every note.
    fn none() -> RegionSink {
        Box::new(|_| {})
    }

    /// A sink that hands every note to the test.
    fn channel_sink() -> (RegionSink, Receiver<RegionNote>) {
        let (tx, rx) = mpsc::channel();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        (sink, rx)
    }

    fn say(channel: i32, message: &[u8]) -> HostSay {
        HostSay {
            channel,
            message: message.to_vec(),
        }
    }

    /// The first `count` says the sink was handed, in order. A ran-event
    /// trace (P4.6) may ride in between: these tests carry the says.
    fn collect_says(notes: &Receiver<RegionNote>, count: usize) -> Vec<HostSay> {
        let mut says = Vec::new();
        while says.len() < count {
            match notes.recv_timeout(NOTE_WAIT) {
                Ok(RegionNote::Says(more)) => says.extend(more),
                Ok(RegionNote::Ran(_)) => {}
                Ok(RegionNote::Fault(fault)) => panic!("the session faulted: {fault}"),
                Ok(RegionNote::Killed { message }) => panic!("the script was killed: {message}"),
                Err(error) => panic!("only {} says arrived: {error}", says.len()),
            }
        }
        says
    }

    /// Nothing more reaches the sink but a ran-event trace (P4.6): every
    /// say was handed over once.
    fn assert_quiet(notes: &Receiver<RegionNote>) {
        loop {
            match notes.recv_timeout(Duration::from_millis(100)) {
                Ok(RegionNote::Ran(_)) => {}
                Ok(note) => panic!("an extra note reached the sink: {note:?}"),
                Err(_) => break,
            }
        }
    }

    /// The count `ferroan-diag` carries for one limit id and action, 0 when it
    /// has not been hit. The tests read the counter and not a log line because
    /// they share one process and run in parallel, so a count proves more than
    /// a line's presence does.
    fn limit_hits(id: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(prefix.as_str()))
            .and_then(|count| count.trim().parse::<u64>().ok())
            .unwrap_or(0)
    }

    /// The largest `observed` `ferroan-diag` has logged for one limit id, 0 when
    /// it has not been hit. Unlike [`limit_hits`], which reads a counter and is
    /// therefore immune to the shared process, this reads a ring line, and it is
    /// for the one id whose claim is the readout's *unit* rather than its
    /// occurrence. The maximum keeps a parallel run's line from deciding it:
    /// every line this id produces carries the same unit.
    fn limit_observed(id: &str) -> u64 {
        let marker = format!("limit {id} ");
        ferroan_diag::render()
            .lines()
            .filter(|line| line.contains(marker.as_str()))
            .filter_map(|line| line.split("observed=").nth(1))
            .filter_map(|rest| rest.split(' ').next())
            .filter_map(|text| text.parse::<u64>().ok())
            .max()
            .unwrap_or(0)
    }

    /// The held record once the scheduler loop has finished the start.
    fn wait_finished(thread: &ScriptThread, id: Uuid) -> RegionStart {
        let until = Instant::now() + NOTE_WAIT;
        loop {
            let state = thread
                .region_state(id)
                .unwrap()
                .expect("the session is held");
            if state.finished {
                return state;
            }
            assert!(Instant::now() < until, "the start never finished");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_region_start_runs_state_entry_then_changed() {
        let mut thread = ScriptThread::start().unwrap();
        let start = thread
            .region_start(
                item(1),
                asset(1),
                REGION_START_BOTH,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.queued_state_entry);
        assert!(start.queued_changed);
        assert!(start.ran_state_entry);
        assert!(start.ran_changed);
        assert!(!start.says_truncated);
        assert!(start.finished);
        assert_eq!(start.sleep, 0.0);
        assert_eq!(
            start.says,
            vec![
                HostSay {
                    channel: 0,
                    message: b"entered".to_vec(),
                },
                HostSay {
                    channel: 1,
                    message: b"1024".to_vec(),
                },
            ]
        );
        thread.stop().unwrap();
    }

    #[test]
    fn a_region_start_posts_changed_only_when_the_state_has_it() {
        let mut thread = ScriptThread::start().unwrap();
        let start = thread
            .region_start(
                item(2),
                asset(2),
                REGION_START_ENTRY_ONLY,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.queued_state_entry);
        assert!(!start.queued_changed);
        assert!(start.ran_state_entry);
        assert!(!start.ran_changed);
        assert_eq!(start.says.len(), 1);
        assert_eq!(start.says[0].channel, 0);
        assert_eq!(start.says[0].message, b"entered");
        thread.stop().unwrap();
    }

    /// A service lane host call parks the script (P4.21): the call records its
    /// request and suspends the handler, so the drive stops with the session
    /// lane-owned and the says before the call are the drive's whole output.
    /// The body holds the call until the test releases it, so the parked state
    /// is observed rather than raced. This is the park half of the lane; the
    /// answer half (the lane runs the call and the resume pushes the value) is
    /// exercised by the recording match below.
    #[test]
    fn a_lane_call_parks_the_script() {
        use crate::lane::{LaneAnswer, LaneKind, LaneOutcome};
        use std::sync::atomic::Ordering;
        let mut thread = ScriptThread::start().unwrap();
        let entered = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let released = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // A failed assert below unwinds while the body still spins, and
        // `ScriptThread`'s drop joins the lane workers, so the guard releases
        // the body first: declared after `thread`, it drops before it. A
        // regression then fails red instead of hanging the join — the match
        // harness's `GateGuard` (events.rs) is the same pattern.
        struct ReleaseOnDrop(Arc<std::sync::atomic::AtomicBool>);
        impl Drop for ReleaseOnDrop {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let _release_guard = ReleaseOnDrop(Arc::clone(&released));
        let body_entered = Arc::clone(&entered);
        let body_released = Arc::clone(&released);
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(move |_args| {
                        body_entered.store(true, Ordering::SeqCst);
                        while !body_released.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        Ok(LaneOutcome {
                            value: LaneAnswer::String(b"First User".to_vec()),
                            delay_ms: 0,
                            event: None,
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"default {\
            state_entry() {\
                llSay(0, \"ask\");\
                llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                llSay(0, \"never\");\
            }\
        }";
        let start = thread
            .region_start(
                item(100),
                asset(100),
                source,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.lane_parked, "the lane call did not park the script");
        assert!(!start.finished, "a parked script has not finished");
        assert_eq!(
            start.says,
            vec![HostSay {
                channel: 0,
                message: b"ask".to_vec(),
            }],
            "the says before the park are the drive's whole output"
        );
        // The worker holds the call until the test releases it.
        let until = Instant::now() + NOTE_WAIT;
        while !entered.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < until,
                "the service worker did not take the call"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        // The session is held but off both lists while the lane owns it.
        assert!(thread.region_state(item(100)).unwrap().is_some());
        released.store(true, Ordering::SeqCst);
        thread.stop().unwrap();
    }

    /// An inbound request that arrives while a service call owns the session
    /// queues behind it instead of waking it (Q844a, P4.21): the pin's
    /// `ProcessEventQueue` appends the event to the script's one queue and
    /// starts one only for a script in `RuntimeState.Status.Waiting`, queueing
    /// every other state's including one inside a syscall
    /// (`PhloxExecutionScheduler.cs` 1846-1868 at Pin10 `7dbaf74dd6`). The
    /// listen post's park branch states the rule and this follows it. The
    /// review's repro posted a request during `llRequestSimulatorData` and
    /// read the fault "the session is not parked in a lane call" with both the
    /// reply and the event lost: the post put a lane-held session back on the
    /// run queue, and the next drive took a lane call the lane had already
    /// taken. The park here is held by a body the test releases, so the
    /// queue readout is the observation and the answer's resume is what
    /// delivers the event.
    #[test]
    fn an_inbound_request_queues_behind_a_lane_call() {
        use crate::lane::{LaneAnswer, LaneKind, LaneOutcome};
        use std::sync::atomic::Ordering;
        let mut thread = ScriptThread::start().unwrap();
        let entered = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let released = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // The same guard `a_lane_call_parks_the_script` declares: a failed
        // assert unwinds while the body still spins, and `ScriptThread`'s drop
        // joins the lane workers, so the release runs first and the regression
        // fails red instead of hanging the join.
        struct ReleaseOnDrop(Arc<std::sync::atomic::AtomicBool>);
        impl Drop for ReleaseOnDrop {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let _release_guard = ReleaseOnDrop(Arc::clone(&released));
        let body_entered = Arc::clone(&entered);
        let body_released = Arc::clone(&released);
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(move |_args| {
                        body_entered.store(true, Ordering::SeqCst);
                        while !body_released.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        Ok(LaneOutcome {
                            value: LaneAnswer::String(b"First User".to_vec()),
                            delay_ms: 0,
                            event: None,
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"default {\
            state_entry() {\
                llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
            }\
            http_request(key id, string method, string body) {\
                llSay(0, \"http \" + body);\
            }\
        }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(101),
                asset(101),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.lane_parked, "the lane call did not park the script");
        let until = Instant::now() + NOTE_WAIT;
        while !entered.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < until,
                "the service worker did not take the call"
            );
            std::thread::sleep(Duration::from_millis(1));
        }

        thread
            .post_http_request(
                item(101),
                HttpRequestPost {
                    request_id: b"37333733-0000-4000-8000-00000000000C".to_vec(),
                    method: b"POST".to_vec(),
                    body: b"while parked".to_vec(),
                },
            )
            .unwrap();

        // The session is still held — a post that woke it takes the drive to a
        // lane holding no call, and the session closes on that fault — and the
        // request waits on the session's own queue under the name the
        // recording spells it.
        let state = thread
            .session_state(item(101))
            .expect("the readout")
            .expect("the lane-held session survived the post");
        assert_eq!(
            state.queue,
            ["HTTP_REQUEST"],
            "the request is not queued on the session's own queue"
        );
        // Nothing but the drive's own trace reached the sink while the lane
        // held the session: a post that woke it faults the session, and the
        // fault is the first note the sink would carry.
        while let Ok(note) = notes.try_recv() {
            assert!(
                matches!(note, RegionNote::Ran(_)),
                "the post woke a session the lane holds: {note:?}"
            );
        }

        released.store(true, Ordering::SeqCst);
        let says = collect_says(&notes, 1);
        assert_eq!(
            says[0].message, b"http while parked",
            "the resumed session did not deliver the request that waited behind the call"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// The reset from outside a drive releases the park a lane call holds
    /// (Q850). [`a_lane_call_parks_the_script`] parks a script and releases the
    /// call with no reset in between, and the lane's own test does the same at
    /// the lane; this holds a park across [`ScriptThread::region_reset`], which
    /// destroys the frame the call was made in. Both halves of the release are
    /// witnessed: the lane's park goes with `Lane::unpark`, and the engine's own
    /// record of the park goes with the reset (`run_session_reset` in
    /// `executor.cpp`), without which the next drive reports a park no instance
    /// holds, the call cannot be taken and the session closes on a fault instead
    /// of running its fresh `state_entry`.
    ///
    /// The call is made from `touch_start` and not from `state_entry`, so the
    /// reset's fresh `state_entry` does not park a second call of its own: the
    /// park this row is about is the one the destroyed handler holds. The
    /// readings are the lane's and the session's — `parked` 1 before the reset
    /// and 0 after, the session still held and no longer parked, the fresh
    /// `state_entry` run, and the answer the worker posts afterwards counted
    /// stale with no sweep post and no late drop, which is what `Lane`'s guard
    /// does for a return whose script is no longer parked in the call the return
    /// names. A reset that ran only the scheduler's half leaves the lane's park
    /// standing; one that ran only the lane's half loses the session on the park
    /// the engine still claims.
    #[test]
    fn a_reset_from_outside_releases_a_parked_lane_call() {
        use crate::lane::{LaneAnswer, LaneKind, LaneOutcome};
        use std::sync::atomic::Ordering;
        let mut thread = ScriptThread::start().unwrap();
        // The clock is held at one reading, as the recording harness holds its
        // own: the reset's fresh `state_entry` is pumped by hand below and the
        // lane's service deadline, 35 s out, cannot answer the call first.
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        let (sink, notes) = channel_sink();
        let entered = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let released = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // The body holds the call until the test releases it, and a failed
        // assert above unwinds while it still spins, so the guard releases it
        // first: declared after `thread`, it drops before `ScriptThread`'s drop
        // joins the lane workers.
        struct ReleaseOnDrop(Arc<std::sync::atomic::AtomicBool>);
        impl Drop for ReleaseOnDrop {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let _release_guard = ReleaseOnDrop(Arc::clone(&released));
        let body_entered = Arc::clone(&entered);
        let body_released = Arc::clone(&released);
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(move |_args| {
                        body_entered.store(true, Ordering::SeqCst);
                        while !body_released.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        Ok(LaneOutcome {
                            value: LaneAnswer::String(b"First User".to_vec()),
                            delay_ms: 0,
                            event: None,
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"default {\
            state_entry() {\
                llSay(0, \"entered\");\
            }\
            touch_start(integer n) {\
                llSay(0, \"ask\");\
                llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                llSay(0, \"never\");\
            }\
        }";
        let item = item(102);
        let start = thread
            .region_start(
                item,
                asset(102),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(!start.lane_parked, "the start made no lane call");
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        // The touch parks the script in the call. `region_post` answers after
        // the drive has run, so the park is there when it returns.
        thread.region_post(item, RegionEvent::TouchStart).unwrap();
        let until = Instant::now() + NOTE_WAIT;
        while !entered.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < until,
                "the service worker did not take the call"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        let stats = thread.lane_stats().unwrap();
        assert_eq!(stats.parked, 1, "the touch did not park the script");
        assert_eq!(stats.outstanding, 1, "the lane holds no call to park in");
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"ask")]);
        // The reset from outside a drive, on a session the lane owns.
        assert!(
            thread.region_reset(item).unwrap(),
            "the thread did not hold the session to reset"
        );
        assert_eq!(
            thread.lane_stats().unwrap().parked,
            0,
            "the reset left the lane's park standing"
        );
        // The session is still held and no longer parked: the reset destroyed
        // the frame the call was made in, and a park the engine's record still
        // claimed would close the session on a call nothing can take.
        let state = thread.region_state(item).unwrap();
        assert_eq!(
            state.map(|held_state| held_state.lane_parked),
            Some(false),
            "the reset left the session's own park standing, or lost the session"
        );
        // The pump runs the fresh `state_entry` the reset posted, as the pin's
        // `ResetNow` puts the script back on the run queue (892-900).
        let report = thread.set_region_clock(Some(t0)).unwrap();
        assert!(
            !report.capped,
            "the drain hit a cap after {} passes and {} drives",
            report.passes, report.drives
        );
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        // The answer arrives after the reset and finds no park for itself, so
        // the guard drops it and counts it, and the fresh instance runs nothing
        // more of the destroyed handler.
        released.store(true, Ordering::SeqCst);
        let until = Instant::now() + NOTE_WAIT;
        loop {
            let stats = thread.lane_step().unwrap();
            if stats.stale_returns_dropped == 1 {
                assert_eq!(stats.sweep_posts, 0, "the deadline answered the call");
                assert_eq!(
                    stats.late_answer_dropped, 0,
                    "the worker's answer was late, not the reset's doing"
                );
                break;
            }
            assert!(
                Instant::now() < until,
                "the late answer was not dropped as stale: {stats:?}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A service call whose body never returns must not hold region shutdown
    /// (P4.21). The stop join waits [`LANE_JOIN_WAIT`] for the workers
    /// together, reports the ones still inside a body on `script.lane-join` and
    /// abandons them, which detaches the thread instead of leaking it. The pin
    /// waits for nothing at all — `PhloxExecutionScheduler.Stop()` is an empty
    /// body whose comment says the lanes "need no stop"
    /// (`PhloxExecutionScheduler.cs` 1382-1384) — and gives its own thread join
    /// one 5000 ms (`PhloxMasterScheduler.cs` 97). This drives the real
    /// shutdown path: `ScriptThread::stop`, whose join is the script thread's
    /// last act.
    #[test]
    fn a_lane_worker_stuck_in_a_body_does_not_hold_the_stop() {
        use crate::lane::{LANE_JOIN_WAIT, LaneAnswer, LaneKind, LaneOutcome};
        use std::sync::atomic::Ordering;
        let mut thread = ScriptThread::start().unwrap();
        let entered = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let released = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // The body holds the call until the test releases it, so a worker is
        // still inside it when the stop begins. The guard releases it on an
        // unwind too, declared after `thread` so it drops first.
        struct ReleaseOnDrop(Arc<std::sync::atomic::AtomicBool>);
        impl Drop for ReleaseOnDrop {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let _release_guard = ReleaseOnDrop(Arc::clone(&released));
        let body_entered = Arc::clone(&entered);
        let body_released = Arc::clone(&released);
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(move |_args| {
                        body_entered.store(true, Ordering::SeqCst);
                        while !body_released.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        Ok(LaneOutcome {
                            value: LaneAnswer::String(Vec::new()),
                            delay_ms: 0,
                            event: None,
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"default {\
            state_entry() {\
                llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
            }\
        }";
        thread
            .region_start(
                item(104),
                asset(104),
                source,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        // Wait until a worker is inside the body, so the stop below waits for
        // a live thread rather than finding an idle lane.
        let until = Instant::now() + NOTE_WAIT;
        while !entered.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < until,
                "the service worker did not take the call"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        // The bound this test waits for is the one docs/LIMITS.md publishes for
        // script.lane-join. Pinning the literal is what stops the constant and
        // the row drifting apart, which an assertion written against the
        // constant itself could not do.
        assert_eq!(LANE_JOIN_WAIT, Duration::from_millis(5_000));
        let before = limit_hits("script.lane-join", "drop");
        let started = Instant::now();
        thread.stop().unwrap();
        let elapsed = started.elapsed();
        released.store(true, Ordering::SeqCst);
        // The slack is scheduling jitter only — the wait is deadline-based, so
        // it returns at the bound — and is small enough that a budget doubled
        // or tripled here fails rather than staying green.
        assert!(
            elapsed < LANE_JOIN_WAIT + Duration::from_secs(2),
            "the stop waited {elapsed:?} for a worker stuck in a body; the published bound for script.lane-join is 5,000 ms"
        );
        assert!(
            limit_hits("script.lane-join", "drop") > before,
            "the abandoned worker must report on script.lane-join"
        );
        // The bound is a wait, so the readout must carry the wait that crossed
        // it and not the headcount it abandoned: `configured=5000 observed=1`
        // pairs a millisecond budget with a count and reads as nowhere near the
        // limit. `regex.match-timeout`'s row publishes the same convention.
        let budget =
            u64::try_from(LANE_JOIN_WAIT.as_millis()).expect("the budget is a count of ms");
        let observed = limit_observed("script.lane-join");
        assert!(
            observed >= budget,
            "the join reported observed={observed} against a {budget} ms budget: the readout must carry the wait that crossed the bound, not the count of workers it abandoned"
        );
    }

    /// A body that panics must not strand the lane (P4.21). The pin catches the
    /// exception and posts it as the call's fault (`RunServiceCall` 1183-1187,
    /// 1195); a body that unwound instead would take its worker with it before
    /// the worker gives its slot back, so four panicking service bodies would
    /// leave `service_workers` at the cap of four and every later call would
    /// queue with no worker to take it. Five calls, one past that cap, are the
    /// probe: all five must fault their session, and the fifth is the one that
    /// proves the slot came back.
    #[test]
    fn a_panicking_lane_body_faults_the_session_and_releases_its_worker() {
        use crate::lane::{LaneAnswer, LaneFault, LaneKind, LaneOutcome, LaneRegistration};
        let mut thread = ScriptThread::start().unwrap();
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(|_args| -> Result<LaneOutcome, LaneFault> {
                        panic!("the lane body is broken")
                    }),
                },
            )
            .unwrap();
        let source = b"default {\
            state_entry() {\
                llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
            }\
        }";
        let faults = Arc::new(Mutex::new(Vec::<String>::new()));
        let collect = {
            let faults = Arc::clone(&faults);
            move || -> RegionSink {
                let faults = Arc::clone(&faults);
                Box::new(move |note: RegionNote| {
                    if let RegionNote::Fault(message) = note
                        && let Ok(mut guard) = faults.lock()
                    {
                        guard.push(message);
                    }
                })
            }
        };
        for index in 0..5u128 {
            thread
                .region_start(
                    item(200 + index),
                    asset(200 + index),
                    source,
                    executor::CHANGED_REGION_START,
                    true,
                    collect(),
                    test_routing(),
                    None,
                )
                .unwrap();
        }
        let until = Instant::now() + NOTE_WAIT;
        let seen = loop {
            let count = match faults.lock() {
                Ok(guard) => guard.len(),
                Err(poison) => poison.into_inner().len(),
            };
            if count >= 5 {
                break count;
            }
            assert!(
                Instant::now() < until,
                "only {count} of the five panicking bodies faulted their session; a \
                 body that unwound strands its worker's slot and the fifth call \
                 waits for a worker the cap will not start"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(seen, 5, "every panicking body must fault its session");
        let messages = match faults.lock() {
            Ok(guard) => guard.clone(),
            Err(poison) => poison.into_inner().clone(),
        };
        assert!(
            messages
                .iter()
                .all(|message| message.contains("the lane body is broken")),
            "every fault must carry the panic's text: {messages:?}"
        );
        thread.stop().unwrap();
    }

    /// Drives one lane call whose body answers with `value` and posts an event
    /// whose key and data are `event`, and returns the fault the answer closes
    /// the session with. The body answers at once, so the test waits on the
    /// scheduler's apply rather than on a gate.
    fn lane_answer_fault(value: Vec<u8>, event: Option<(Vec<u8>, Vec<u8>)>, item: Uuid) -> String {
        use crate::lane::{LaneAnswer, LaneEvent, LaneKind, LaneOutcome, LaneRegistration};
        let mut thread = ScriptThread::start().unwrap();
        let body_value = value;
        let body_event = event;
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(move |_| {
                        Ok(LaneOutcome {
                            value: LaneAnswer::String(body_value.clone()),
                            delay_ms: 0,
                            event: body_event.as_ref().map(|(key, data)| LaneEvent {
                                key: key.clone(),
                                data: data.clone(),
                            }),
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"default {\
            state_entry() {\
                llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                llSay(0, \"never\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item,
                asset(item.as_u128()),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        // A refused answer faults the session instead of resuming the handler,
        // so the `llSay` after the call never runs and the script is not left
        // parked on an answer that will not land.
        let until = Instant::now() + NOTE_WAIT;
        loop {
            assert!(
                Instant::now() < until,
                "a refused lane answer must fault the session"
            );
            match notes.recv_timeout(Duration::from_millis(20)) {
                Ok(RegionNote::Fault(message)) => {
                    thread.stop().unwrap();
                    return message;
                }
                Ok(RegionNote::Says(says)) => {
                    panic!("a refused lane answer must not resume the handler: {says:?}");
                }
                // The ran trace is not this test's subject, as the region's
                // own delivery ignores it (P4.6).
                Ok(RegionNote::Ran(_)) => {}
                Ok(RegionNote::Killed { message }) => {
                    panic!("the session was killed instead of faulting: {message}");
                }
                Err(RecvTimeoutError::Disconnected) => {
                    panic!("the session closed without a fault note");
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// A lane answer whose value is above [`executor::LANE_ANSWER_BYTES`] is
    /// refused before the shim copies it, reported on `script.lane-answer-bytes`
    /// and turned into a session fault (P4.21). The pin caps no piece of a
    /// deferred answer and carries the result by reference, so there is no pin
    /// bound to inherit; Ferroan copies the pieces into the session record and
    /// the queued events, and this is the bound on that copy. One byte over is
    /// the mutation this catches: without the check the answer is stored, the
    /// handler resumes and says "never".
    #[test]
    fn an_oversized_lane_answer_is_refused_before_it_is_copied() {
        // The published literal, not the constant under test: only it catches
        // the Rust constant and the C++ macro moving together, which is the
        // drift `script.lane-answer-bytes` would then report a `configured`
        // value for that neither side enforces nor docs/LIMITS.md publishes.
        assert_eq!(executor::LANE_ANSWER_BYTES, 131_072);
        let before = limit_hits("script.lane-answer-bytes", "refuse");
        let over = 131_072 + 1;
        let message = lane_answer_fault(vec![b'x'; over], None, item(105));
        assert!(
            message.contains("the lane answer value exceeds the byte cap"),
            "the fault must name the refused piece, got {message:?}"
        );
        assert!(
            limit_hits("script.lane-answer-bytes", "refuse") > before,
            "the refused answer must report on script.lane-answer-bytes"
        );
    }

    /// The same bound on the query key of the dataserver event an answer
    /// carries: one byte over is refused before the event is queued.
    #[test]
    fn an_oversized_lane_event_key_is_refused_before_it_is_copied() {
        // The published literal, not the constant under test: only it catches
        // the Rust constant and the C++ macro moving together, which is the
        // drift `script.lane-answer-bytes` would then report a `configured`
        // value for that neither side enforces nor docs/LIMITS.md publishes.
        assert_eq!(executor::LANE_ANSWER_BYTES, 131_072);
        let before = limit_hits("script.lane-answer-bytes", "refuse");
        let over = 131_072 + 1;
        let message = lane_answer_fault(
            b"answer".to_vec(),
            Some((vec![b'k'; over], b"data".to_vec())),
            item(106),
        );
        assert!(
            message.contains("the lane event key exceeds the byte cap"),
            "the fault must name the refused piece, got {message:?}"
        );
        assert!(
            limit_hits("script.lane-answer-bytes", "refuse") > before,
            "the refused event must report on script.lane-answer-bytes"
        );
    }

    /// The same bound on the answer text of the dataserver event, with the
    /// value and the key both inside the cap so the event piece is the one the
    /// shim refuses.
    #[test]
    fn an_oversized_lane_event_data_is_refused_before_it_is_copied() {
        // The published literal, not the constant under test: only it catches
        // the Rust constant and the C++ macro moving together, which is the
        // drift `script.lane-answer-bytes` would then report a `configured`
        // value for that neither side enforces nor docs/LIMITS.md publishes.
        assert_eq!(executor::LANE_ANSWER_BYTES, 131_072);
        let before = limit_hits("script.lane-answer-bytes", "refuse");
        let over = 131_072 + 1;
        let message = lane_answer_fault(
            b"answer".to_vec(),
            Some((b"key".to_vec(), vec![b'd'; over])),
            item(107),
        );
        assert!(
            message.contains("the lane event data exceeds the byte cap"),
            "the fault must name the refused piece, got {message:?}"
        );
        assert!(
            limit_hits("script.lane-answer-bytes", "refuse") > before,
            "the refused event must report on script.lane-answer-bytes"
        );
    }

    /// The bound's other side: a piece at exactly [`executor::LANE_ANSWER_BYTES`]
    /// is not refused, so the cap is `>` and not `>=`. The answer then reaches
    /// the engine, which is where it stops: 131072 bytes is the script's whole
    /// memory budget, so the engine refuses the value with its own "not enough
    /// memory". That refusal is the engine's bound and not this one — what the
    /// two texts together prove is that the shim stored the answer instead of
    /// refusing it, which is the difference `>` and `>=` make.
    ///
    /// The test reads the fault text and not the counter, because the counter
    /// is process-global and the three refusal probes share this limit id: in a
    /// parallel run another probe's hit lands between this test's two reads, so
    /// an exact count is not observable from one test. That is why the refusal
    /// probes assert a delta and this one asserts the text, which only its own
    /// answer can produce.
    #[test]
    fn a_lane_answer_at_the_byte_cap_is_not_refused() {
        use crate::lane::{LaneAnswer, LaneKind, LaneOutcome};
        // The published literal, not the constant under test, for the reason
        // the three refusal probes above give.
        assert_eq!(executor::LANE_ANSWER_BYTES, 131_072);
        let mut thread = ScriptThread::start().unwrap();
        let value = vec![b'x'; 131_072];
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(move |_| {
                        Ok(LaneOutcome {
                            value: LaneAnswer::String(value.clone()),
                            delay_ms: 0,
                            event: None,
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"default {\
            state_entry() {\
                llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                llSay(0, \"never\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item(108),
                asset(108),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let until = Instant::now() + NOTE_WAIT;
        let mut answered = false;
        while Instant::now() < until {
            match notes.recv_timeout(Duration::from_millis(20)) {
                Ok(RegionNote::Fault(message)) => {
                    assert!(
                        !message.contains("exceeds the byte cap"),
                        "a piece at the cap must not be refused by the bound, got {message:?}"
                    );
                    assert!(
                        message.contains("not enough memory"),
                        "the shim must have stored the answer for the engine to \
                         refuse it, got {message:?}"
                    );
                    answered = true;
                    break;
                }
                Ok(RegionNote::Says(says)) => {
                    panic!("the engine must refuse a value at its whole memory budget: {says:?}");
                }
                // The ran trace is not this test's subject, as the region's
                // own delivery ignores it (P4.6).
                Ok(RegionNote::Ran(_)) => {}
                Ok(RegionNote::Killed { message }) => {
                    panic!("the script was killed instead of the engine refusing: {message}");
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    panic!("the session closed without a note");
                }
            }
        }
        assert!(
            answered,
            "the session must answer within the wait, got {answered}"
        );
        thread.stop().unwrap();
    }

    /// A lane call's answer resumes the parked handler: the continuation
    /// pushes the value, the handler runs on, and the says after the call
    /// reach the sink (P4.21). This is the resume half of the lane without
    /// the deadline or the gate; the recording match exercises both.
    #[test]
    fn a_lane_answer_resumes_the_parked_script() {
        use crate::lane::{LaneAnswer, LaneKind, LaneOutcome};
        let mut thread = ScriptThread::start().unwrap();
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(|_args| {
                        Ok(LaneOutcome {
                            value: LaneAnswer::String(b"First User".to_vec()),
                            delay_ms: 0,
                            event: None,
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"default {\
            state_entry() {\
                llSay(0, \"ask\");\
                string n = llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                llSay(0, \"got [\" + n + \"]\");\
                llSay(0, \"done\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item(101),
                asset(101),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let says = collect_says(&notes, 3);
        assert_eq!(
            says,
            vec![say(0, b"ask"), say(0, b"got [First User]"), say(0, b"done"),],
            "the answer did not resume the handler with the value"
        );
        thread.stop().unwrap();
    }

    /// A listen posted while the lane owns the session waits in the posted
    /// queue instead of waking the run queue (P4.21 over P4.6). The pin's
    /// admission starts an event only for a script in
    /// `RuntimeState.Status.Waiting`; every other state, including one
    /// inside a syscall, takes the final `else` and is queued with
    /// `QueueEvent` (`PhloxExecutionScheduler.cs` 1846-1868), and the event
    /// runs when the script resumes. Waking a parked session instead gives
    /// `drive_held` a lane call the lane already took, which the take
    /// refuses and the drive then faults the session with, losing the
    /// pending answer and the queued listen together.
    #[test]
    fn a_listen_posted_to_a_lane_parked_session_waits_for_the_answer() {
        use crate::lane::{LaneAnswer, LaneKind, LaneOutcome};
        use std::sync::atomic::Ordering;
        let mut thread = ScriptThread::start().unwrap();
        let entered = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let released = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // The body holds the call until the test releases it, so the park
        // is observed rather than raced. The guard releases it on an unwind
        // too, declared after `thread` so it drops first: a regression then
        // fails red instead of hanging the join, as
        // `a_lane_call_parks_the_script` does.
        struct ReleaseOnDrop(Arc<std::sync::atomic::AtomicBool>);
        impl Drop for ReleaseOnDrop {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let _release_guard = ReleaseOnDrop(Arc::clone(&released));
        let body_entered = Arc::clone(&entered);
        let body_released = Arc::clone(&released);
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(move |_args| {
                        body_entered.store(true, Ordering::SeqCst);
                        while !body_released.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        Ok(LaneOutcome {
                            value: LaneAnswer::String(b"First User".to_vec()),
                            delay_ms: 0,
                            event: None,
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"default {\
            state_entry() {\
                llSay(0, \"ask\");\
                string n = llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                llSay(0, \"got [\" + n + \"]\");\
            }\
            listen(integer channel, string name, key id, string message) {\
                llSay(0, \"heard \" + message);\
            }\
        }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(103),
                asset(103),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.lane_parked, "the lane call did not park the script");
        let until = Instant::now() + NOTE_WAIT;
        while !entered.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < until,
                "the service worker did not take the call"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        // The post lands while the lane owns the session: the event joins
        // the queue and the session stays parked and held.
        thread
            .post_listen(item(103), 7, b"tester", [0x74; 16], b"hello")
            .unwrap();
        let state = thread
            .session_state(item(103))
            .unwrap()
            .expect("the parked session must survive the post");
        assert_eq!(
            state.queue,
            vec!["LISTEN"],
            "the posted listen must wait in the queue while the lane owns the session"
        );
        // Releasing the body resumes the handler; the queued listen runs
        // after it, as the pin runs a queued event on the next drive.
        released.store(true, Ordering::SeqCst);
        let says = collect_says(&notes, 3);
        assert_eq!(
            says,
            vec![
                say(0, b"ask"),
                say(0, b"got [First User]"),
                say(0, b"heard hello"),
            ],
            "the queued listen must run after the resumed handler"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// One handler makes two lane calls, each answer carrying a dataserver
    /// event (P4.21): both events arrive, in answer order. The pin queues
    /// every event the body posts to the script's own event queue; one slot
    /// on the session record would lose the first event when the handler
    /// parks on the second call before the first dispatches — the mutation
    /// that keeps only the newest event fails this test (only the `dsB` say
    /// arrives).
    #[test]
    fn two_lane_calls_keep_both_dataserver_events() {
        use crate::lane::{LaneAnswer, LaneEvent, LaneKind, LaneOutcome};
        use std::sync::atomic::Ordering;
        // The two recorded keys' raw 16 bytes: a270 and b270.
        let key_a: Vec<u8> = vec![
            0x5a, 0x5a, 0x5a, 0x5a, 0x00, 0x00, 0x40, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
            0xa2, 0x70,
        ];
        let key_b: Vec<u8> = vec![
            0x5a, 0x5a, 0x5a, 0x5a, 0x00, 0x00, 0x40, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
            0xb2, 0x70,
        ];
        let mut thread = ScriptThread::start().unwrap();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let body_calls = Arc::clone(&calls);
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(move |_args| {
                        // The calls park one at a time, so the counter is
                        // the call's own index: the first answers with the
                        // a270 key and the second with the b270 key, and
                        // each posts that key's dataserver event.
                        let (value, event) = if body_calls.fetch_add(1, Ordering::SeqCst) == 0 {
                            (
                                LaneAnswer::Key(key_a.clone()),
                                LaneEvent {
                                    key: key_a.clone(),
                                    data: b"one".to_vec(),
                                },
                            )
                        } else {
                            (
                                LaneAnswer::Key(key_b.clone()),
                                LaneEvent {
                                    key: key_b.clone(),
                                    data: b"two".to_vec(),
                                },
                            )
                        };
                        Ok(LaneOutcome {
                            value,
                            delay_ms: 0,
                            event: Some(event),
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"key gA = NULL_KEY;\
            key gB = NULL_KEY;\
            default {\
            state_entry() {\
                llSay(0, \"ask\");\
                gA = llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                gB = llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000b270\", 1);\
                llSay(0, \"done\");\
            }\
            dataserver(key query_id, string data) {\
                if (query_id == gA) llSay(0, \"dsA [\" + data + \"]\");\
                if (query_id == gB) llSay(0, \"dsB [\" + data + \"]\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item(102),
                asset(102),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let says = collect_says(&notes, 4);
        assert_eq!(
            says,
            vec![
                say(0, b"ask"),
                say(0, b"done"),
                say(0, b"dsA [one]"),
                say(0, b"dsB [two]"),
            ],
            "both dataserver events must arrive, in answer order"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    // ── The service door (Q273a) ──────────────────────────────────────────────

    use crate::service::{
        EMAIL_POST_BYTES, EmailSend, KvDoorError, ServiceDoor, ServiceDoorSource, ServiceHost,
        ServiceMail,
    };

    /// A test prim id, apart from every test item id.
    fn prim(id: u128) -> Uuid {
        Uuid::from_u128(0x273a_0000_0000_0000_0000_0000_0000_0000 + id)
    }

    /// The routing of a region start on one part: the session's owner is that
    /// part, which is what the prim-wide post resolves.
    fn routing_at(object: Uuid) -> StartRouting {
        StartRouting {
            object,
            flags: 0,
            layout: crate::routing::EngineLayout::from_region("InWorldz.Phlox", true, true),
        }
    }

    /// What the three short texts of a [`FixedDoor`] mail carry together: the
    /// time, the sender and the subject, which `EMAIL_POST_BYTES` counts in the
    /// same total as the message. Derived from the literals the door answers
    /// with rather than written as a number, so the two cannot drift apart the
    /// way the cap test's own comment once did.
    const FIXED_HEAD_BYTES: usize =
        b"1700000000".len() + b"sender@example.com".len() + b"subj".len();

    /// What a fixed door answers. The message is chosen by the host, so a test
    /// tells one prim's post from another's and one item's door from another's
    /// by the line that comes back.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum FixedMail {
        /// One message per prim.
        ByPrim,
        /// One message per item.
        ByItem,
        /// A mail whose four texts are one byte past `EMAIL_POST_BYTES`.
        Oversize,
        /// A mail whose four texts total exactly `EMAIL_POST_BYTES`: the bound's
        /// own cap, which the post admits and the packed wire reaches without
        /// crossing.
        AtCap,
    }

    /// A door source over fixed mails, recording the host every door was boxed
    /// for. The region's own source is `ferroan-region`'s; this one answers
    /// without a module so the post is the only thing under test.
    struct FixedSource {
        asked: Arc<std::sync::Mutex<Vec<ServiceHost>>>,
        mail: FixedMail,
        /// Held by every door until the test opens it, so that no answer — and
        /// therefore no prim-wide post — fires at a prim whose sessions are not
        /// all held yet. `None` leaves the doors ungated, which is right for one
        /// caller, or for callers on different prims that a test starts in two
        /// phases.
        gate: Option<Arc<Gate>>,
    }

    /// A gate a test opens once every session of a prim is registered.
    ///
    /// The post is prim-wide and fires on the lane's own threads, which under a
    /// loaded host outrun the registrations on a test's thread: a caller answered
    /// before the prim's other sessions are held posts at a prim that is not yet
    /// whole, and the scripts registered after it never see the mail. Holding the
    /// *answer* — not the script, and not the registration — until the test has
    /// held every session closes that window without touching what is under test.
    ///
    /// The wait is bounded. A door that blocked forever would keep a lane worker
    /// out of the pool for the rest of the test binary's run, contaminating every
    /// later lane test; a test that fails its own counts on a timed-out gate is
    /// the better signal.
    struct Gate {
        open: std::sync::Mutex<bool>,
        released: std::sync::Condvar,
    }

    impl Gate {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                open: std::sync::Mutex::new(false),
                released: std::sync::Condvar::new(),
            })
        }

        /// Holds one caller until the test opens the gate, or until the wait runs
        /// out, whichever comes first.
        fn hold(&self) {
            let mut open = self
                .open
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let until = Instant::now() + Duration::from_secs(10);
            while !*open {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                let (next, _) = self
                    .released
                    .wait_timeout(open, left)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                open = next;
            }
        }

        /// Opens the gate, releasing every caller waiting on it.
        fn release(&self) {
            let mut open = self
                .open
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *open = true;
            self.released.notify_all();
        }
    }

    impl FixedSource {
        fn new(mail: FixedMail) -> (Arc<Self>, Arc<std::sync::Mutex<Vec<ServiceHost>>>) {
            let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
            (
                Arc::new(Self {
                    asked: Arc::clone(&asked),
                    mail,
                    gate: None,
                }),
                asked,
            )
        }

        /// A source whose doors hold on a gate, with the gate handed back so the
        /// test can open it once every session of the prim is registered.
        fn gated(
            mail: FixedMail,
        ) -> (
            Arc<Self>,
            Arc<std::sync::Mutex<Vec<ServiceHost>>>,
            Arc<Gate>,
        ) {
            let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
            let gate = Gate::new();
            (
                Arc::new(Self {
                    asked: Arc::clone(&asked),
                    mail,
                    gate: Some(Arc::clone(&gate)),
                }),
                asked,
                gate,
            )
        }
    }

    impl ServiceDoorSource for FixedSource {
        fn door(&self, host: ServiceHost) -> Arc<dyn ServiceDoor> {
            Arc::new(FixedDoor {
                host,
                asked: Arc::clone(&self.asked),
                mail: self.mail,
                gate: self.gate.clone(),
            })
        }
    }

    struct FixedDoor {
        host: ServiceHost,
        asked: Arc<std::sync::Mutex<Vec<ServiceHost>>>,
        mail: FixedMail,
        gate: Option<Arc<Gate>>,
    }

    impl ServiceDoor for FixedDoor {
        fn host(&self) -> ServiceHost {
            self.host
        }

        fn email_next(&self, _sender: &[u8], _subject: &[u8]) -> Option<ServiceMail> {
            // The gate, when there is one: a caller whose answer is held here
            // has not posted yet, so the prim's other callers can still be
            // registered before the post fires.
            if let Some(gate) = &self.gate {
                gate.hold();
            }
            self.asked
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(self.host);
            let message: Vec<u8> = match self.mail {
                FixedMail::ByPrim => {
                    if self.host.prim == prim(1) {
                        b"from a".to_vec()
                    } else {
                        b"from b".to_vec()
                    }
                }
                FixedMail::ByItem => {
                    if self.host.item == item(1) {
                        b"first".to_vec()
                    } else {
                        b"second".to_vec()
                    }
                }
                // The three short texts carry `FIXED_HEAD_BYTES` bytes, so this
                // mail's four together are one byte past the bound
                // (`service.rs`'s own unit test holds the cap and the byte
                // below it).
                FixedMail::Oversize => vec![b'x'; EMAIL_POST_BYTES - FIXED_HEAD_BYTES + 1],
                // The bound's own cap: the four texts together are exactly
                // `EMAIL_POST_BYTES`, so the packed wire is exactly
                // `FERROAN_EXECUTOR_EMAIL_POST_BYTES + kEmailWireOverhead` and
                // the boundary accepts it at its limit. The message's two ends
                // carry different bytes, so a wire that reached the handler
                // whole is told from one that was cut at either end.
                FixedMail::AtCap => {
                    let mut message = vec![b'x'; EMAIL_POST_BYTES - FIXED_HEAD_BYTES];
                    let last = message.len() - 1;
                    message[0] = b'a';
                    message[last] = b'z';
                    message
                }
            };
            Some(ServiceMail {
                time: b"1700000000".to_vec(),
                sender: b"sender@example.com".to_vec(),
                subject: b"subj".to_vec(),
                message,
                num_left: 2,
            })
        }

        fn account_email(&self, _id: Uuid) -> Option<Vec<u8>> {
            None
        }

        fn email_send(&self, _request: &crate::service::EmailSend) -> Option<&'static str> {
            // This door holds a mail to read and no module to send through;
            // Q370's send proofs build their own.
            None
        }
    }

    /// A script that makes the yielding call and says its tag's two lines.
    fn mail_source(tag: &str) -> Vec<u8> {
        format!(
            "default {{\n\
             state_entry() {{ llGetNextEmail(\"\", \"\"); llSay(0, \"{tag} asked\"); }}\n\
             email(string t, string a, string s, string m, integer n) {{\n\
             llSay(0, \"{tag} mail \" + m);\n\
             }}\n\
             }}"
        )
        .into_bytes()
    }

    /// A script of the prim that takes the event and says its tag's two lines,
    /// and makes no call of its own: the line it says can only come from the
    /// prim-wide post.
    fn hearer_source(tag: &str) -> Vec<u8> {
        format!(
            "default {{\n\
             state_entry() {{ llSay(0, \"{tag} ready\"); }}\n\
             email(string t, string a, string s, string m, integer n) {{\n\
             llSay(0, \"{tag} mail \" + m);\n\
             }}\n\
             }}"
        )
        .into_bytes()
    }

    /// A script of the prim with no `email` handler: the post reaches it and the
    /// engine drops the event, so it says its ready line and nothing more.
    fn silent_source(tag: &str) -> Vec<u8> {
        format!("default {{\nstate_entry() {{ llSay(0, \"{tag} quiet\"); }}\n}}").into_bytes()
    }

    /// A script that makes the call and says what the message itself was: its
    /// length, its first byte, its middle byte and its last byte, and `numLeft`.
    /// The message is ASCII, so each slice is one UTF-16 code unit and
    /// `llGetSubString` — which slices over code units (15588-15601) — reads the
    /// byte the wire carried at that index, and `llStringLength` (15568) counts
    /// the same bytes.
    fn cap_source() -> Vec<u8> {
        let middle = (EMAIL_POST_BYTES - FIXED_HEAD_BYTES) / 2;
        format!(
            "default {{\n\
             state_entry() {{ llGetNextEmail(\"\", \"\"); llSay(0, \"asked\"); }}\n\
             email(string t, string a, string s, string m, integer n) {{\n\
             llSay(0, \"cap \" + (string)llStringLength(m) + \" \" + \
             llGetSubString(m, 0, 0) + \" \" + llGetSubString(m, {middle}, {middle}) + \" \" + \
             llGetSubString(m, -1, -1) + \" \" + (string)n);\n\
             }}\n\
             }}"
        )
        .into_bytes()
    }

    /// A sink that records every say's text into one list shared by every
    /// session of a test, so the says of several sessions land in one order.
    fn recording_sink(notes: Arc<std::sync::Mutex<Vec<String>>>) -> RegionSink {
        Box::new(move |note| {
            let mut notes = notes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        notes.push(String::from_utf8_lossy(&say.message).into_owned());
                    }
                }
                RegionNote::Fault(message) => notes.push(format!("FAULT:{message}")),
                // The ran trace is not this test's subject, as `events.rs`'s
                // own sink drops it, and a kill closes the session so it reports
                // as the fault it is.
                RegionNote::Ran(_) => {}
                RegionNote::Killed { message } => notes.push(format!("FAULT:{message}")),
            }
        })
    }

    /// Waits for one particular line to be recorded. A session's first frame
    /// says something, and until it has the session is not held, so this is how
    /// a test orders its own starts against the script thread.
    fn said(notes: &Arc<std::sync::Mutex<Vec<String>>>, line: &str) {
        let until = Instant::now() + NOTE_WAIT;
        loop {
            let seen = notes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .iter()
                .any(|recorded| recorded == line);
            if seen {
                return;
            }
            assert!(
                Instant::now() < until,
                "{line:?} never arrived, so the session that says it never ran"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The recorded lines once `count` of them are there, and then the window
    /// that proves nothing more arrives. The absence a dropped or a
    /// cross-prim post leaves is only evidence after a wait, as every other
    /// quiet assertion in this file makes.
    fn settled(notes: &Arc<std::sync::Mutex<Vec<String>>>, count: usize) -> Vec<String> {
        let until = Instant::now() + NOTE_WAIT;
        loop {
            let seen = notes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len();
            if seen >= count {
                break;
            }
            if Instant::now() >= until {
                let arrived = notes
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .clone();
                panic!("only {seen} of {count} lines arrived: {arrived:?}");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let window = Instant::now() + Duration::from_millis(300);
        loop {
            let seen = notes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len();
            assert_eq!(
                seen, count,
                "a line arrived after the {count}: {seen} recorded, so a post reached a script it should not have"
            );
            if Instant::now() >= window {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        notes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// The prim-wide post of Q273a, end to end through the real path: a region
    /// start boxes the session's door, the script's yielding call parks in the
    /// production body, the worker takes the mail, and the script thread posts
    /// it to every held session of the caller's part. The pin does the same
    /// (`LSLSystemAPI.cs` 15461-15470 and `PhloxEngine.DrainPrimLane`
    /// 2022-2058, which post to every LSLText item of the part), and the third
    /// script of the prim — no `email` handler — is posted and dropped
    /// (`PhloxExecutionScheduler.cs` 1811).
    #[test]
    fn the_mail_reaches_every_script_of_the_prims_and_no_other() {
        let (source, asked) = FixedSource::new(FixedMail::ByPrim);
        let mut thread = ScriptThread::start().unwrap();
        thread.set_service_source(source).unwrap();
        let notes: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));

        let a_driver = mail_source("a");
        let a_hearer = hearer_source("a");
        let a_silent = silent_source("a");
        let b_driver = mail_source("b");
        let b_hearer = hearer_source("b");

        // Every session of a prim is held, and has run, before any script of
        // that prim can make its call. The post is prim-wide and fires on the
        // lane's own threads, which under a loaded host outrun the registrations
        // on this one: a caller answered before the prim's other sessions are
        // held posts at a prim that is not yet whole, and the scripts registered
        // after it never see the mail. That is how this test first failed — one
        // "a mail from a" instead of two, the hearer's — with eight of nine
        // lines and no implementation wrong. The pin cannot hit this: it rezzes
        // the prim's scripts and only then pumps (`PhloxEngine.DrainPrimLane`
        // walks the whole task inventory of a prim that is already complete).
        for (id, part, src, line) in [
            (12u128, prim(1), &a_hearer, "a ready"),
            (13, prim(1), &a_silent, "a quiet"),
            (22, prim(2), &b_hearer, "b ready"),
        ] {
            thread
                .region_start(
                    item(id),
                    asset(id),
                    src,
                    executor::CHANGED_REGION_START,
                    true,
                    recording_sink(Arc::clone(&notes)),
                    routing_at(part),
                    None,
                )
                .unwrap();
            said(&notes, line);
        }

        // The two callers, each on a prim that is already whole.
        for (id, part, src) in [(11u128, prim(1), &a_driver), (21, prim(2), &b_driver)] {
            thread
                .region_start(
                    item(id),
                    asset(id),
                    src,
                    executor::CHANGED_REGION_START,
                    true,
                    recording_sink(Arc::clone(&notes)),
                    routing_at(part),
                    None,
                )
                .unwrap();
        }

        let says = settled(&notes, 9);
        let mut sorted = says.clone();
        sorted.sort();
        // The caller is a script of the prim too, so each post reaches it as
        // well as the hearer: the pin's `DrainPrimLane` walks the whole task
        // inventory and skips nobody (`PhloxEngine.cs` 2035-2041).
        let mut want: Vec<String> = [
            "a asked",
            "a mail from a",
            "a mail from a",
            "a quiet",
            "a ready",
            "b asked",
            "b mail from b",
            "b mail from b",
            "b ready",
        ]
        .iter()
        .map(|line| (*line).to_owned())
        .collect();
        want.sort();
        assert_eq!(
            sorted, want,
            "the prim-wide post did not reach exactly the scripts the pin names: {says:?}"
        );
        // Each prim's post carries that prim's mail and not the other's, which
        // the sorted list above already excludes; the doors were boxed once per
        // caller, for that caller's own part and item.
        let doors = asked
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut items: Vec<(Uuid, Uuid)> =
            doors.iter().map(|host| (host.prim, host.item)).collect();
        items.sort();
        assert_eq!(
            items,
            vec![(prim(1), item(11)), (prim(2), item(21))],
            "the two callers' doors were not boxed for their own part and item"
        );
        thread.stop().unwrap();
    }

    /// Every session of one prim gets its own door, so two scripts that make the
    /// call are answered by two bodies over two host facts and not by one entry
    /// the thread-level registration map would have had them fight over. Each
    /// post is prim-wide, so each script says both mails.
    ///
    /// Both callers are on one prim, so the source's gate holds each answer
    /// until the test has registered both: without it the first caller's post can
    /// fire before the second session is held, and the four mail lines become
    /// three. That is the same race the prim-wide test orders away by starting in
    /// two phases, and here the two callers are the subject of the test, so they
    /// cannot be split across phases.
    #[test]
    fn each_script_of_a_prim_is_boxed_its_own_door() {
        let (source, asked, gate) = FixedSource::gated(FixedMail::ByItem);
        let mut thread = ScriptThread::start().unwrap();
        thread.set_service_source(source).unwrap();
        let notes: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        let first = mail_source("one");
        let second = mail_source("two");
        for (id, src) in [(1u128, &first), (2, &second)] {
            thread
                .region_start(
                    item(id),
                    asset(id),
                    src,
                    executor::CHANGED_REGION_START,
                    true,
                    recording_sink(Arc::clone(&notes)),
                    routing_at(prim(7)),
                    None,
                )
                .unwrap();
        }
        // Both sessions are held, so the prim is whole and the two posts can
        // fire at all of it.
        gate.release();

        // Two callers each say their own "asked", and each of the two posts
        // reaches both scripts, so four mail lines: two of each.
        let says = settled(&notes, 6);
        let mut mails: Vec<String> = says
            .iter()
            .filter(|line| line.contains(" mail "))
            .cloned()
            .collect();
        mails.sort();
        assert_eq!(
            mails,
            vec![
                "one mail first".to_owned(),
                "one mail second".to_owned(),
                "two mail first".to_owned(),
                "two mail second".to_owned(),
            ],
            "the two scripts did not each get their own door's mail prim-wide: {says:?}"
        );
        let doors = asked
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut items: Vec<Uuid> = doors.iter().map(|host| host.item).collect();
        items.sort();
        assert_eq!(
            items,
            vec![item(1), item(2)],
            "the two calls were not answered by two doors over two items"
        );
        thread.stop().unwrap();
    }

    /// The bound on the post: a mail whose four texts are past
    /// `EMAIL_POST_BYTES` is dropped and reported, never cut, and the caller is
    /// still resumed — the drop is the event's, not the answer's. The pin cuts
    /// nothing on this path, so the divergence is the drop itself and
    /// `docs/found/Q273a.md` records it.
    #[test]
    fn a_mail_past_the_post_bound_is_dropped_and_reported() {
        // The bound's counter is read by the no-source probe and moved by the
        // bound's own count test in `service.rs`; the series guard keeps their
        // windows apart from this one's drop (`service::bound_series`).
        let _series = crate::service::bound_series::take();
        let (source, _asked) = FixedSource::new(FixedMail::Oversize);
        let mut thread = ScriptThread::start().unwrap();
        thread.set_service_source(source).unwrap();
        let notes: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        let before = limit_hits(ferroan_diag::SCRIPT_EMAIL_POST, "drop");
        let driver = mail_source("a");
        let hearer = hearer_source("a");
        for (id, src) in [(41u128, &driver), (42, &hearer)] {
            thread
                .region_start(
                    item(id),
                    asset(id),
                    src,
                    executor::CHANGED_REGION_START,
                    true,
                    recording_sink(Arc::clone(&notes)),
                    routing_at(prim(4)),
                    None,
                )
                .unwrap();
        }

        let mut says = settled(&notes, 2);
        // The hearer's line and the caller's arrive in whichever order the two
        // sessions are driven, and the caller's only after the lane answers, so
        // the pair is compared as a set.
        says.sort();
        assert_eq!(
            says,
            vec!["a asked".to_owned(), "a ready".to_owned()],
            "the dropped mail still left the two scripts where they were: {says:?}"
        );
        assert_eq!(
            limit_hits(ferroan_diag::SCRIPT_EMAIL_POST, "drop"),
            before + 1,
            "the dropped mail did not report on script.email-post-bytes"
        );
        thread.stop().unwrap();
    }

    /// The bound's own cap, driven end to end through the real path. A mail
    /// whose four texts total exactly `EMAIL_POST_BYTES` is admitted, packed
    /// into a wire of exactly `FERROAN_EXECUTOR_EMAIL_POST_BYTES +
    /// kEmailWireOverhead` bytes, and accepted by the boundary *at* its limit:
    /// `email_wire_fits` refuses a buffer longer than that, so one byte either
    /// side of the agreement between the two constants would lose this line.
    /// Nothing else probes it — the drop test above never packs a wire, and
    /// every replayed mail is tens of bytes. This is also the only reachable
    /// probe of that agreement: a mail past the cap cannot reach the boundary
    /// at all, because the post refuses it first, so the boundary's refusal
    /// path is defence in depth rather than something a test can drive.
    #[test]
    fn a_mail_at_the_post_bound_reaches_its_handler_whole() {
        let (source, _asked) = FixedSource::new(FixedMail::AtCap);
        let mut thread = ScriptThread::start().unwrap();
        thread.set_service_source(source).unwrap();
        let notes: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        thread
            .region_start(
                item(51),
                asset(51),
                &cap_source(),
                executor::CHANGED_REGION_START,
                true,
                recording_sink(Arc::clone(&notes)),
                routing_at(prim(5)),
                None,
            )
            .unwrap();

        // The caller's own line and the mail's arrive in whichever order the
        // two frames are driven, so the pair is compared as a set, as the drop
        // test above does.
        let mut says = settled(&notes, 2);
        says.sort();
        let length = EMAIL_POST_BYTES - FIXED_HEAD_BYTES;
        assert_eq!(
            says,
            vec!["asked".to_owned(), format!("cap {length} a x z 2")],
            "the mail at the bound did not reach its handler whole"
        );
        thread.stop().unwrap();
    }

    /// The lane event cap at its boundary: a handler that makes
    /// [`executor::LANE_EVENTS`] + 1 lane calls, each answer carrying a
    /// dataserver event, keeps the first 64 events in answer order and
    /// drops the 65th when its answer arrives — the pin's event queue drops
    /// an incoming ordinary event when full — and the drop reports on
    /// `script.lane-events` as a drop, the answer itself landing.
    #[test]
    fn the_lane_event_cap_drops_the_sixty_fifth_event() {
        use crate::lane::{LaneAnswer, LaneEvent, LaneKind, LaneOutcome};
        use std::sync::atomic::Ordering;
        let mut thread = ScriptThread::start().unwrap();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let body_calls = Arc::clone(&calls);
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::Void,
                    body: Arc::new(move |_args| {
                        // The calls park one at a time, so the counter is
                        // the call's own index; each answer carries that
                        // index as the event's data.
                        let index = body_calls.fetch_add(1, Ordering::SeqCst);
                        Ok(LaneOutcome {
                            value: LaneAnswer::Void,
                            delay_ms: 0,
                            event: Some(LaneEvent {
                                key: vec![
                                    0x5a, 0x5a, 0x5a, 0x5a, 0x00, 0x00, 0x40, 0x00, 0x80, 0x00,
                                    0x00, 0x00, 0x00, 0x00, 0xa2, 0x70,
                                ],
                                data: index.to_string().into_bytes(),
                            }),
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"default {\
            state_entry() {\
                integer i;\
                for (i = 0; i < 65; i++) {\
                    llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                }\
                llSay(0, \"done\");\
            }\
            dataserver(key query_id, string data) {\
                llSay(0, \"ds \" + data);\
            }\
        }";
        let (sink, notes) = channel_sink();
        // The counter is process-global and every test in the binary shares it,
        // so the drop is read as a delta and not as an exact count: an exact 1
        // fails the moment a second test exercises the same bound.
        let drops_before = limit_hits("script.lane-events", "drop");
        thread
            .region_start(
                item(103),
                asset(103),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        // The published cap, not the constant under test: the same shape as the
        // stop probe pinning LANE_JOIN_WAIT to the 5,000 ms docs/LIMITS.md
        // publishes. A test that reads its own expectation from the constant
        // stays green at any cap the Rust constant and the C++ macro are moved
        // to together, and the shim's queue is the C++ macro, so only the
        // literal catches that drift end to end.
        assert_eq!(executor::LANE_EVENTS, 64);
        let mut expected = vec![say(0, b"done")];
        for index in 0..64 {
            expected.push(say(0, format!("ds {index}").as_bytes()));
        }
        let says = collect_says(&notes, expected.len());
        assert_eq!(
            says, expected,
            "the cap must keep the first 64 events, in answer order"
        );
        // The 65th event was dropped at its answer, never dispatched.
        assert_quiet(&notes);
        assert!(
            limit_hits("script.lane-events", "drop") > drops_before,
            "the dropped event must report on script.lane-events"
        );
        thread.stop().unwrap();
    }

    /// The lane event queue's retained bytes at their boundary (P4.21). The
    /// per-piece cap does not bound what the queue holds together: 64 queued
    /// events with two pieces each at [`executor::LANE_ANSWER_BYTES`] are
    /// 16 MiB for one session and about 1 GiB across the [`REGION_HELD`] held
    /// sessions. So the shim keeps a running total of every queued event's key
    /// and data lengths and drops the event that would carry it above
    /// [`executor::LANE_EVENT_BYTES`], reporting on `script.lane-event-bytes`
    /// with the total that event would have made.
    ///
    /// The bound is the pin's own worst case for its 64-event queue and not one
    /// script's memory, so the sizes here straddle it. Each event is a 16-byte
    /// key and 65,536 bytes of data, 65,552 together: 15 of them are 983,280
    /// and inside the 1,048,576 total, the 16th would carry it to 1,048,832 —
    /// 256 bytes over — and is dropped, and the 17th would make the same total
    /// again and is dropped with it. The count cap of 64 is nowhere near, so
    /// what bites is the byte bound and not the count bound. The mutation that
    /// drops the aggregate check delivers all seventeen and fails at
    /// `assert_quiet`, which sees the sixteenth and seventeenth says arrive
    /// after the sixteen this expects; the mutation that puts the old 131,072
    /// total back fails the next test at its 32nd say, and the one that removes
    /// the give-back fails the one after that, whose 17th say never arrives.
    #[test]
    fn the_lane_event_byte_cap_drops_the_event_that_crosses_it() {
        use crate::lane::{LaneAnswer, LaneEvent, LaneKind, LaneOutcome};
        // The query key's raw 16 bytes, as the pin's dataserver query id is
        // posted beside the answer (`LSLSystemAPI.cs` 19545).
        let key: Vec<u8> = vec![
            0x5a, 0x5a, 0x5a, 0x5a, 0x00, 0x00, 0x40, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
            0xa2, 0x70,
        ];
        // 65,536 bytes of data. The engine holds that much — a piece at the
        // whole 131,072 budget faults the session with `not enough memory`, as
        // the per-piece cap's own boundary test records — so one event is 65,552
        // and 15 of them are inside the total while the 16th is not.
        let data = vec![b'x'; 65_536];
        let mut thread = ScriptThread::start().unwrap();
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::Void,
                    body: Arc::new(move |_args| {
                        Ok(LaneOutcome {
                            value: LaneAnswer::Void,
                            delay_ms: 0,
                            event: Some(LaneEvent {
                                key: key.clone(),
                                data: data.clone(),
                            }),
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        // The handler says a counter and not the answer, so the says stay
        // inside the drive's 131,072 message-byte outbox (`script.start-says`)
        // while still naming every event that dispatched, in order.
        let source = b"integer gSeen;\
            default {\
            state_entry() {\
                integer i;\
                for (i = 0; i < 17; i++) {\
                    llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                }\
                llSay(0, \"done\");\
            }\
            dataserver(key query_id, string data) {\
                gSeen++;\
                llSay(0, \"ds \" + (string)gSeen);\
            }\
        }";
        let (sink, notes) = channel_sink();
        let drops_before = limit_hits("script.lane-event-bytes", "drop");
        thread
            .region_start(
                item(109),
                asset(109),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        // The published cap, not the constant under test, as the count cap's
        // probe does: only the literal catches the Rust constant and the C++
        // macro being moved together.
        assert_eq!(executor::LANE_EVENT_BYTES, 1_048_576);
        let mut expected = vec![say(0, b"done")];
        for index in 1..=15 {
            expected.push(say(0, format!("ds {index}").as_bytes()));
        }
        let says = collect_says(&notes, expected.len());
        assert_eq!(
            says, expected,
            "only the events inside the retained-byte total may dispatch"
        );
        // The 16th and 17th events were dropped at their answers, never
        // dispatched. The answers themselves landed, as the pin's full queue
        // leaves the call answered.
        assert_quiet(&notes);
        assert!(
            limit_hits("script.lane-event-bytes", "drop") > drops_before,
            "the dropped event must report on script.lane-event-bytes"
        );
        // The readout carries the aggregate that crossed the bound and not the
        // bound: 983280 bytes retained plus the 65552 the dropped event would
        // have added. A readout of `configured + 1`, as the count cap's is,
        // would say nowhere near the limit.
        assert_eq!(
            limit_observed("script.lane-event-bytes"),
            1_048_832,
            "the readout must carry the retained total the event would have made"
        );
        thread.stop().unwrap();
    }

    /// Every dataserver answer the pin delivers from one script's own key-value
    /// calls dispatches, at the pin's own maximum answer size (P4.21). The pin
    /// bounds its event queue by count alone — `MAX_EVENT_QUEUE_SIZE` 64,
    /// `Source/InWorldz.Phlox/VM/RuntimeState.cs` 23, 477-484 — and sizes a
    /// script's whole saved state for that queue beside its memory budget
    /// (`MaxCarriedStateBytes` `(MAX_EVENT_QUEUE_SIZE + 1) * MAX_MEMORY`,
    /// `Source/Phlox.ScriptEngine/PhloxEngine.cs` 1648-1653), so a total of one
    /// script's 131,072 bytes is below what the pin's queue holds and drops
    /// answers the pin delivers.
    ///
    /// The script makes [`executor::LANE_EVENTS`] calls, each answered with the
    /// pin's own key-value answer shape: `"1,"` on a value at the
    /// `MAX_EXPERIENCE_VALUE_BYTES` 4,095 maximum (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
    /// 20571, 20596), so 4,097 bytes beside the 16-byte query key and 263,232
    /// for the whole queue. The handler says a counter and not the answer,
    /// because the drive's outbox stops at 131,072 message bytes
    /// (`script.start-says`) and 64 says of a 4,100-byte answer would truncate
    /// it and lose the very events this counts.
    ///
    /// 64 says arriving is the proof that nothing was dropped, because a dropped
    /// event never dispatches and so never says; the drop counter is not
    /// asserted here, being process-global and shared with the boundary test
    /// above, which reports on the same id. The sizes are proved by mutation,
    /// not by the test: putting the old 131,072 total back fails this at the
    /// 32nd event — 31 answer 127,503 bytes and the 32nd would make 131,616 —
    /// and an answer smaller than the pin's maximum would not. Order is the
    /// queue's own FIFO, and `the_lane_event_cap_drops_the_sixty_fifth_event`
    /// proves it with answers whose data names them.
    #[test]
    fn the_lane_event_byte_cap_keeps_every_answer_the_pin_delivers() {
        use crate::lane::{LaneAnswer, LaneEvent, LaneKind, LaneOutcome};
        // The query key's raw 16 bytes.
        let key: Vec<u8> = vec![
            0x5a, 0x5a, 0x5a, 0x5a, 0x00, 0x00, 0x40, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
            0xa2, 0x70,
        ];
        let mut thread = ScriptThread::start().unwrap();
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::Void,
                    body: Arc::new(move |_args| {
                        // The pin's answer: "1," on the stored value
                        // (`LSLSystemAPI.cs` 20596), the value at the 4,095-byte
                        // maximum the store allows (:20571).
                        let mut data = Vec::with_capacity(2 + 4_095);
                        data.extend_from_slice(b"1,");
                        data.extend(std::iter::repeat_n(b'x', 4_095));
                        Ok(LaneOutcome {
                            value: LaneAnswer::Void,
                            delay_ms: 0,
                            event: Some(LaneEvent {
                                key: key.clone(),
                                data,
                            }),
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"integer gSeen;\
            default {\
            state_entry() {\
                integer i;\
                for (i = 0; i < 64; i++) {\
                    llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                }\
                llSay(0, \"done\");\
            }\
            dataserver(key query_id, string data) {\
                gSeen++;\
                llSay(0, \"ds \" + (string)gSeen);\
            }\
        }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item(113),
                asset(113),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        // The published cap, not the constant under test, as the other two
        // byte-bound tests do: only the literal catches the Rust constant and
        // the C++ macro being moved together.
        assert_eq!(executor::LANE_EVENT_BYTES, 1_048_576);
        let mut expected = vec![say(0, b"done")];
        for index in 1..=64 {
            expected.push(say(0, format!("ds {index}").as_bytes()));
        }
        let says = collect_says(&notes, expected.len());
        assert_eq!(
            says, expected,
            "every one of the pin's 64 answers must dispatch, in answer order"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// The retained-byte total goes back down when an event dispatches, so the
    /// bound is on what the queue holds at once and not on what the session
    /// ever saw (P4.21). Without that, one session that filled its total would
    /// keep every later event dropped for the rest of its life, which is not
    /// the pin's queue and not a bound anyone would publish.
    ///
    /// The script fills the total to just under the bound with 15 events of
    /// 65,552 bytes (983,280 of the 1,048,576), and the first one's dataserver
    /// handler makes a sixteenth lane call whose answer posts another 65,552-byte
    /// event while the other 14 are still queued. That sixteenth fits only
    /// because the first was given back when its handler parked on the call: the
    /// 14 still queued are 917,728 and the new event makes 983,280, inside the
    /// bound, while with the first event's bytes still standing the total would
    /// be 1,048,832 and the event dropped, so the seventeenth say never arrives.
    #[test]
    fn a_dispatched_lane_event_gives_its_bytes_back() {
        use crate::lane::{LaneAnswer, LaneEvent, LaneKind, LaneOutcome};
        // The two keys' raw 16 bytes: a270 and b270.
        let key_a: Vec<u8> = vec![
            0x5a, 0x5a, 0x5a, 0x5a, 0x00, 0x00, 0x40, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
            0xa2, 0x70,
        ];
        let key_b: Vec<u8> = vec![
            0x5a, 0x5a, 0x5a, 0x5a, 0x00, 0x00, 0x40, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
            0xb2, 0x70,
        ];
        let data = vec![b'x'; 65_536];
        let mut thread = ScriptThread::start().unwrap();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let body_calls = Arc::clone(&calls);
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::Void,
                    body: Arc::new(move |_args| {
                        // The calls park one at a time, so the counter is the
                        // call's own index: the 15 the start makes are 0..14 and
                        // the handler's own call is 15.
                        let key =
                            if body_calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 15 {
                                key_a.clone()
                            } else {
                                key_b.clone()
                            };
                        Ok(LaneOutcome {
                            value: LaneAnswer::Void,
                            delay_ms: 0,
                            event: Some(LaneEvent {
                                key,
                                data: data.clone(),
                            }),
                            email: None,
                        })
                    }),
                },
            )
            .unwrap();
        let source = b"integer gSeen;\
            default {\
            state_entry() {\
                integer i;\
                for (i = 0; i < 15; i++) {\
                    llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                }\
                llSay(0, \"done\");\
            }\
            dataserver(key query_id, string data) {\
                gSeen++;\
                llSay(0, \"ds \" + (string)gSeen);\
                if (gSeen == 1) { llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000b270\", 1); }\
            }\
        }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item(110),
                asset(110),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let mut expected = vec![say(0, b"done")];
        for index in 1..=16 {
            expected.push(say(0, format!("ds {index}").as_bytes()));
        }
        let says = collect_says(&notes, expected.len());
        assert_eq!(
            says, expected,
            "the event posted after the first dispatched must fit the freed bytes"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A name no body answers faults the session, and the fault is the route
    /// that owns the name's (P4.21, Q484b's move). `script_main` builds the lane
    /// with no registrations. Q445's review FIX seats the six key-value names
    /// per session at admission whether or not the start carries facts —
    /// `a_facts_less_session_answers_the_pin_s_no_store_codes_on_the_six_key_value_names`
    /// drives them — so `llReadKeyValue` no longer faults here, and the
    /// mechanics tests that drove a stand-in under the six names ride
    /// `llRequestSimulatorData`, the pin's own `Defer` call Q460 seats. Q484b
    /// (P4.G9.10b) then took the last of the two, `llRequestUsername`: the row
    /// owns the function, so `populate_start` no longer registers it as a lane
    /// placeholder (`executor.cpp` 12465's comment names the omission and the
    /// table ordering that makes it necessary) and the name resolves to the
    /// scene call (`src/bindings/request_username.cpp`, id 48403) whose frame
    /// thread answers it. A thread with no scene bridge is the pin's host-less
    /// run, and the answer the pin's own convention gives there is the bridge's
    /// refusal. The session closes and no say reaches the sink: the handler is
    /// not resumed, so the `llSay` after the call never runs.
    ///
    /// What the two routes differ on is the sink's one reading, and the
    /// difference is asserted here rather than assumed. The lane's refusal
    /// parks the session first, so the session is held when the fault lands and
    /// `close_faulted` reports it to the region as a `RegionNote::Fault`; the
    /// scene route's refusal is a kill at the call inside the first drive
    /// (`executor.rs`'s `ferroan_scene_call`, which writes its text and returns
    /// `SCENE_INTERNAL`), the session never becomes held, `close_faulted` finds
    /// nothing to remove and returns without a note, and the region is told by
    /// the start's own `Err` alone — the sink's sender simply goes away. So a
    /// `Fault` note here would mean the name took the lane's route and not the
    /// scene one, and the sender's disconnection is the reading that proves it
    /// did. Either way no say is admitted, which is the half the two routes
    /// share.
    #[test]
    fn a_lane_call_with_no_registered_body_faults_the_session() {
        let id = 112u128;
        let function = "llRequestUsername";
        let key = "5a5a5a5a-0000-4000-8000-00000000a270";
        let mut thread = ScriptThread::start().unwrap();
        let source = format!(
            "default {{ state_entry() {{ {function}(\"{key}\"); llSay(0, \"never\"); }} }}"
        );
        let (sink, notes) = channel_sink();
        let error = thread
            .region_start(
                item(id),
                asset(id),
                source.as_bytes(),
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .expect_err("a name no body answers must fault the session");
        match &error {
            ScheduleError::Engine(message) => assert!(
                message.contains("scene call without a host"),
                "the fault must be the scene route's own, got {message:?}"
            ),
            other => panic!("the session must close with the route's fault, got {other:?}"),
        }
        // The killing route's reading: the call dies inside the first drive, so
        // the session was never held, `close_faulted` has nothing to remove and
        // reports no note, and the sink's sender goes away with it. A
        // `RegionNote::Fault` here would mean the name took the lane's route.
        match notes.recv_timeout(NOTE_WAIT) {
            Err(RecvTimeoutError::Disconnected) => {}
            Ok(RegionNote::Fault(message)) => panic!(
                "the scene route kills at the call and must report no note, but {function} \
                 reported {message:?}"
            ),
            Ok(other) => panic!("no say may reach the sink, got {other:?}"),
            Err(error) => panic!("{function} left a sender alive with nothing to read: {error}"),
        }
        assert_quiet(&notes);
        // The session is gone, not held with a call nothing will answer.
        assert!(
            thread.region_state(item(id)).unwrap().is_none(),
            "a faulted call must leave nothing held"
        );
        thread.stop().unwrap();
    }

    /// A session the region started without gate facts — a rootless link
    /// member, the frame's shape for a part whose root no layer holds —
    /// answers the six key-value names with the pin's codes instead of closing
    /// the session (Q445's review FIX): the pin resolves its adapter and the
    /// item's experience at the call and carries no path that kills a script
    /// on these calls — `KeyValueRequest` (LSLSystemAPI.cs 20535-20559)
    /// answers `0,12` with no store and `0,5` without an experience, and the
    /// Sync family (20443-20517) takes the owner fallback or answers the
    /// null-adapter wrappers' codes `0,13`/`0,14`/`0,15` (20712-20745). The
    /// thread seats the six bodies per session at admission whether or not the
    /// start carries facts, over the session's own door with a nil experience
    /// id. This run drives the recording's own no-store script through a
    /// thread with no service supply and expects the recording's no-store
    /// lines (`fixtures/script-oracle/key-value.txt`: `answer create
    /// 302c3132` = "0,12", `said 0 736c6320302c3133` = "slc 0,13", the
    /// "slr 0,14" and "slu 0,15" beside it): the wiki names answer `0,12`,
    /// the SL names the null-adapter codes, the handler finishes, and the
    /// session survives — the fault that used to close it is gone.
    #[test]
    fn a_facts_less_session_answers_the_pin_s_no_store_codes_on_the_six_key_value_names() {
        let mut thread = ScriptThread::start().unwrap();
        // No `set_service_source`: the region started without the supply and
        // every session boxes the no-services door, the shape the region's
        // own install failure falls back to.
        let source = include_str!("../../../fixtures/script-oracle/key-value-no-store.lsl");
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item(113),
                asset(113),
                source.as_bytes(),
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .expect("the six bodies must be seated without facts and the start must not fault");
        let says = collect_says(&notes, 8);
        assert_eq!(
            says,
            vec![
                say(0, b"slc 0,13"),
                say(0, b"slr 0,14"),
                say(0, b"slu 0,15"),
                say(0, b"asked"),
                say(0, b"create 4 0,12 2"),
                say(0, b"read 4 0,12 2"),
                say(0, b"update 4 0,12 2"),
                say(0, b"update3 4 0,12 2"),
            ],
            "the recording's no-store section, answered through the seated bodies"
        );
        assert_quiet(&notes);
        assert!(
            thread.region_state(item(113)).unwrap().is_some(),
            "the session must survive the calls the pin serves"
        );
        thread.stop().unwrap();
    }

    /// The same session with a key-value store behind its door: the wiki names
    /// answer the pin's no-experience code `0,5` (the recording's
    /// no-experience section: `answer create 302c35` → "create 3 0,5 5"), and
    /// the SL names take the owner fallback the pin's Sync family makes
    /// (20448-20451) — the recording's "slc 1,1", "slr 1,1" and "slu 1,2" —
    /// over the facts-less session's nil host owner. The pin reads
    /// `m_host.OwnerID` at the call; a session the frame started without facts
    /// carries no owner for the fallback to take, so the writes land in the
    /// nil namespace — the divergence `docs/found/Q445.md` records, witnessed
    /// here by the door's namespace log: every reach the fallback made asked
    /// for the nil id, and the answers are the pin's own.
    #[test]
    fn a_facts_less_session_answers_the_pin_s_no_experience_code_and_the_nil_owner_fallback() {
        let seen: Arc<std::sync::Mutex<Vec<Uuid>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut thread = ScriptThread::start().unwrap();
        thread
            .set_service_source(Arc::new(KvStoreSource {
                seen: Arc::clone(&seen),
            }))
            .unwrap();
        let source = include_str!("../../../fixtures/script-oracle/key-value-no-experience.lsl");
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item(114),
                asset(114),
                source.as_bytes(),
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .expect("the six bodies must be seated without facts and the start must not fault");
        let says = collect_says(&notes, 8);
        assert_eq!(
            says,
            vec![
                say(0, b"slc 1,1"),
                say(0, b"slr 1,1"),
                say(0, b"slu 1,2"),
                say(0, b"asked"),
                say(0, b"create 3 0,5 5"),
                say(0, b"read 3 0,5 5"),
                say(0, b"update 3 0,5 5"),
                say(0, b"update3 3 0,5 5"),
            ],
            "the recording's no-experience answers: the wiki form at 0,5, the SL forms over the fallback namespace"
        );
        assert_quiet(&notes);
        let namespaces = seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        assert!(
            !namespaces.is_empty(),
            "the SL owner fallback must have reached the store"
        );
        assert!(
            namespaces.iter().all(|namespace| namespace.is_nil()),
            "the facts-less session carries no owner, so the owner fallback asks the nil namespace for every reach: {namespaces:?}"
        );
        thread.stop().unwrap();
    }

    /// One store row: the namespace and key a reach asks for, and the value
    /// the store holds for it.
    type KvRows = std::collections::BTreeMap<(Uuid, Vec<u8>), Vec<u8>>;

    /// A service source whose doors hold a key-value store, for the
    /// facts-less admission tests: every reach records the namespace it was
    /// asked for, so a test witnesses where the SL owner fallback's writes
    /// land. The store mirrors the pin's status order the row's own tests
    /// mirror (`key_value.rs`'s FakeStore): a create of an existing key
    /// answers `exists`, an update of a missing key answers `missing`, and a
    /// checked update whose stored value is not the original answers
    /// `mismatch`.
    struct KvStoreSource {
        seen: Arc<std::sync::Mutex<Vec<Uuid>>>,
    }

    impl ServiceDoorSource for KvStoreSource {
        fn door(&self, host: ServiceHost) -> Arc<dyn ServiceDoor> {
            Arc::new(KvStoreDoor {
                host,
                seen: Arc::clone(&self.seen),
                data: std::sync::Mutex::new(KvRows::new()),
            })
        }
    }

    struct KvStoreDoor {
        host: ServiceHost,
        seen: Arc<std::sync::Mutex<Vec<Uuid>>>,
        data: std::sync::Mutex<KvRows>,
    }

    impl KvStoreDoor {
        /// One reach of the store, recorded by the namespace it asked for.
        fn record(&self, experience: Uuid) {
            self.seen
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(experience);
        }
    }

    impl ServiceDoor for KvStoreDoor {
        fn host(&self) -> ServiceHost {
            self.host
        }

        fn email_next(&self, _sender: &[u8], _subject: &[u8]) -> Option<ServiceMail> {
            None
        }

        fn account_email(&self, _id: Uuid) -> Option<Vec<u8>> {
            None
        }

        fn email_send(&self, _request: &EmailSend) -> Option<&'static str> {
            // A key-value double never sends: the pin's missing-module return.
            None
        }

        fn kv_has_store(&self) -> bool {
            true
        }

        fn kv_size(&self, experience: Uuid) -> Result<i64, KvDoorError> {
            self.record(experience);
            let data = self
                .data
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            Ok(data
                .iter()
                .filter(|((namespace, _), _)| *namespace == experience)
                .map(|((_, key), value)| (key.len() + value.len()) as i64)
                .sum())
        }

        fn kv_get(&self, experience: Uuid, key: &[u8]) -> Result<Option<Vec<u8>>, KvDoorError> {
            self.record(experience);
            Ok(self
                .data
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&(experience, key.to_vec()))
                .cloned())
        }

        fn kv_create(
            &self,
            experience: Uuid,
            key: &[u8],
            value: &[u8],
        ) -> Result<String, KvDoorError> {
            self.record(experience);
            let mut data = self
                .data
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if data.contains_key(&(experience, key.to_vec())) {
                return Ok("exists".to_owned());
            }
            data.insert((experience, key.to_vec()), value.to_vec());
            Ok("success".to_owned())
        }

        fn kv_update(
            &self,
            experience: Uuid,
            key: &[u8],
            value: &[u8],
            check: bool,
            original: &[u8],
        ) -> Result<String, KvDoorError> {
            self.record(experience);
            let mut data = self
                .data
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match data.get(&(experience, key.to_vec())) {
                None => Ok("missing".to_owned()),
                Some(stored) if check && stored != original => Ok("mismatch".to_owned()),
                Some(_) => {
                    data.insert((experience, key.to_vec()), value.to_vec());
                    Ok("success".to_owned())
                }
            }
        }
    }

    /// The production path today (Q273a, first-pass check 4): no frame calls
    /// `set_service_source` yet (`docs/found/Q273a.md`, bullet 1), so every
    /// production region start boxes [`no_services_door`], and the pin's answer
    /// with no `IEmailModule` on the scene is `llGetNextEmail` returning without
    /// posting (`LSLSystemAPI.cs` 15456-15457 at Pin10 `7dbaf74dd6`). The test
    /// above proves the opposite for a name no body answers — that start faults
    /// with the route that owns the name's own message — so
    /// this one proves the door the no-source start boxes is what keeps
    /// `llGetNextEmail` off that path. It drives the real region-start path on a
    /// thread with no source and asserts the pin's facts: the caller parks in
    /// the lane, the body answers the missing-module return, the session
    /// resumes and says its line; no script of the prim is posted an `email`
    /// event; and nothing reports on `script.email-post-bytes`. Removing the
    /// `map_or_else(|| no_services_door(host), ...)` arm at the start leaves the
    /// function unregistered, the first drive's park faults the session, and
    /// this test reddens on the start's own error.
    #[test]
    fn a_no_source_start_resumes_without_posting_or_reporting() {
        // The bound's counter is read here and moved by two other tests in this
        // binary; the series guard keeps their windows apart from this one's
        // absence check (`service::bound_series`).
        let _series = crate::service::bound_series::take();
        let mut thread = ScriptThread::start().unwrap();
        // No `set_service_source`: this is the thread a production region start
        // boxes today.
        let notes: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        let before = limit_hits(ferroan_diag::SCRIPT_EMAIL_POST, "drop");
        let driver = mail_source("nod");
        let hearer = hearer_source("nod");

        // The hearer is held and run before the caller, the ordering the
        // prim-wide post needs and `the_mail_reaches_every_script_of_the_prims_and_no_other`
        // establishes: a mail that existed would reach both, and the hearer's
        // line is the evidence none did.
        thread
            .region_start(
                item(71),
                asset(71),
                &hearer,
                executor::CHANGED_REGION_START,
                true,
                recording_sink(Arc::clone(&notes)),
                routing_at(prim(8)),
                None,
            )
            .unwrap();
        said(&notes, "nod ready");
        thread
            .region_start(
                item(72),
                asset(72),
                &driver,
                executor::CHANGED_REGION_START,
                true,
                recording_sink(Arc::clone(&notes)),
                routing_at(prim(8)),
                None,
            )
            .expect("the no-source start must not fault the session");

        // The two lines and nothing else: the caller resumed past the call and
        // said its line, and neither script was posted an `email` event — the
        // hearer's handler would have said "nod mail" and the caller's "nod
        // mail" — and the settle window proves no third line arrives. The
        // exact two-line match is what excludes a fault too: `recording_sink`
        // records one as "FAULT:...", which is neither of these lines, and a
        // faulted session is not held for the reads below.
        let lines = settled(&notes, 2);
        let mut sorted = lines.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            vec!["nod asked".to_owned(), "nod ready".to_owned()],
            "the no-source prim said different lines than the pin's return without a post: {lines:?}"
        );

        // Both sessions are held, neither was handed a posted event, and
        // neither queue holds one: the call answered the pin's missing-module
        // return, which is `None` on `LaneOutcome::email` and no post, and not
        // the lane's fault, which would have left nothing held.
        for id in [71u128, 72] {
            let held = thread
                .region_state(item(id))
                .expect("the held state reads")
                .expect("the session is held");
            assert_eq!(
                held.head_outcome,
                HeadOutcome::Stays,
                "the session of item {id} was handed a posted event"
            );
            let read = thread
                .session_state(item(id))
                .expect("the session state reads")
                .expect("the session is held");
            assert!(
                read.queue.is_empty(),
                "the posted queue of item {id} holds an event"
            );
        }

        // Nothing reported on the bound: no mail was admitted, so none was
        // dropped past it.
        assert_eq!(
            limit_hits(ferroan_diag::SCRIPT_EMAIL_POST, "drop"),
            before,
            "the no-source path reported on script.email-post-bytes"
        );
        thread.stop().unwrap();
    }

    /// A deadline sweep must not crowd the command channel (P4.21). The lane's
    /// wake travels the channel the callers' reserved
    /// commands do and occupies no `script.command-queue` slot, so a sweep that
    /// answers every expired call at once used to put one uncounted wake ahead
    /// of the next callers, and a region start behind them was refused on
    /// `script.command-queue` with no bound reached.
    ///
    /// The arithmetic the test turns on is [`REGION_HELD`] against the places
    /// the channel holds: a script parks in one call at a time, so 64 held
    /// sessions are 64 outstanding calls and one sweep answers all of them. The
    /// channel is [`JOB_SLOTS`] places plus its one wake slot, 66, and an
    /// uncoalesced sweep queues one wake per answered call — 64 of them — so 64
    /// wakes plus the three reserved commands below are 67 and the last command
    /// is refused. That is the state this test must not be able to pass in, and
    /// it is why there are three senders and not two: with two, 64 wakes plus 2
    /// commands fill the 66 places exactly and the test stays green with the
    /// coalescing and the sweep's rouse both reverted.
    ///
    /// It drives the real path. 64 sessions park in a service call whose body
    /// holds it, the injected clock passes the deadline, and a sweep answers
    /// every one of them — the thread's own loop pass may run it before the
    /// test's step command is taken, which is the shape that used to hang. Each
    /// resumed script says one message and the sink is a one-place channel the
    /// test does not read yet, so the script thread stops inside the drive with
    /// the wakes still queued — the state the first caller meets. The step and
    /// three reserved commands go in at once under one budget, and all four
    /// must come back.
    #[test]
    fn a_deadline_sweep_does_not_crowd_out_a_reserved_command() {
        use crate::lane::{LaneAnswer, LaneClock, LaneKind, LaneOutcome, LaneRegistration};
        use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

        // The held-session bound is the most calls one sweep can answer, and it
        // is exactly one short of the channel's capacity: the sweep's wakes
        // fill every place but one. The assert is the canary for that, so a
        // moved bound fails here rather than quietly voiding the test.
        assert_eq!(
            REGION_HELD,
            JOB_SLOTS - 1,
            "the held-session bound is what one sweep can answer at once, and \
             it is one short of the channel's places"
        );
        let held = REGION_HELD;
        let cell = Arc::new(AtomicU64::new(0));
        let mut thread = ScriptThread::start_with_lane_clock(LaneClock::Injected {
            cell: Arc::clone(&cell),
        })
        .expect("the script thread starts");
        // Every body holds its call, so all 64 are outstanding and unfinished
        // when the sweep runs. A failed assert below unwinds while the bodies
        // still spin, and `ScriptThread`'s drop joins the lane workers, so the
        // guard releases them first: declared after `thread`, it drops before
        // it, as the park test's guard does.
        let released = Arc::new(AtomicBool::new(false));
        struct ReleaseOnDrop(Arc<AtomicBool>);
        impl Drop for ReleaseOnDrop {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let _release_guard = ReleaseOnDrop(Arc::clone(&released));
        let gate = Arc::clone(&released);
        thread
            .lane_register(
                "llRequestSimulatorData",
                LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::String(Vec::new()),
                    body: Arc::new(move |_args| {
                        while !gate.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        Ok(LaneOutcome {
                            value: LaneAnswer::String(Vec::new()),
                            delay_ms: 0,
                            event: None,
                            email: None,
                        })
                    }),
                },
            )
            .expect("the body registers");
        // A one-place sink. A drive with nothing to say hands over nothing, so
        // the 64 starts that park before their `llSay` reach no sink; the 64
        // resumes do, and the second one stops the script thread inside the
        // drive with the wakes still queued.
        let (note_tx, note_rx) = mpsc::sync_channel::<RegionNote>(1);
        // Held in a slot so the drain below can take the receiver out and drop
        // it: dropping the only receiver is what disconnects the channel and lets
        // a script thread parked in the one-place send return from it, which is
        // the only way out of the deadlock the drain's budget reports.
        let mut note_rx = Some(note_rx);
        let source = b"default {\
            state_entry() {\
                llRequestSimulatorData(\"5a5a5a5a-0000-4000-8000-00000000a270\", 1);\
                llSay(0, \"back\");\
            }\
        }";
        for index in 0..held {
            let note_tx = note_tx.clone();
            let sink: RegionSink = Box::new(move |note| {
                let _ = note_tx.send(note);
            });
            let id = 400 + u128::try_from(index).expect("the test index fits a u128");
            thread
                .region_start(
                    item(id),
                    asset(id),
                    source,
                    executor::CHANGED_REGION_START,
                    true,
                    sink,
                    test_routing(),
                    None,
                )
                .expect("the parked start opens");
        }
        // The deadline the lane publishes and the recording matches: 35 s
        // (`ServiceCallTimeoutMs` 199), as a literal so a constant moved on both
        // sides at once does not move the test with it.
        cell.store(35_000, Ordering::SeqCst);
        // The step and the three stats commands go in under one budget, and
        // the step is not unconditional. The thread's loop pass reads the
        // injected clock every pass - the pin's `WorkLoop` steps the deadlines
        // every pass (`PhloxMasterScheduler.cs` `WorkLoop`). A thread already
        // parked in its wait is woken by the step command itself, and the
        // command arm sweeps before it drives, which is safe; the hang needs
        // the thread caught mid-pass: preempted after the 64th start's reply
        // and before its next loop-top clock read, a store landing in that gap
        // lets the loop-top sweep run first - the resumes drive, the thread
        // stops inside a resume drive's note send, and every queued command
        // waits behind that send. A wait outside the budget then never reports:
        // the receiver is never dropped, the thread never returns, and CI times
        // out instead of failing - the hang every run carried after the sweep
        // test landed, and the loaded-runner shape of the thirteen-minute stall
        // the round's own record first charged to the machine. The drain is
        // what carries the resumes through; the budget reports instead of
        // hanging if a command does not come back, and drops the receiver first
        // so the scope cannot hang on the very deadlock it is reporting.
        let (drained, wanted, accepted, step, answered_count) = std::thread::scope(|scope| {
            let mut senders = Vec::new();
            // A shared reference, so each `move` closure below takes its own copy
            // of the borrow rather than moving the thread into the first one.
            let held = &thread;
            let answered = Arc::new(AtomicUsize::new(0));
            let (step_tx, step_rx) = mpsc::channel();
            let step_answered = Arc::clone(&answered);
            let step_thread = scope.spawn(move || {
                let result = held.lane_step();
                step_answered.fetch_add(1, Ordering::SeqCst);
                let _ = step_tx.send(result);
            });
            for _ in 0..3 {
                let answered = Arc::clone(&answered);
                senders.push(scope.spawn(move || {
                    let ok = held.lane_stats().is_ok();
                    answered.fetch_add(1, Ordering::SeqCst);
                    ok
                }));
            }
            // The step plus the three reserved commands: four waits the budget
            // carries. A command comes back with its answer only once the
            // script thread has finished the drive and reached its command
            // queue - a refused submit returns at once - so a command still
            // running is the signal that notes are still to come.
            let wanted = senders.len() + 1;
            std::thread::sleep(Duration::from_millis(200));
            let rx = note_rx.take().expect("the scope holds the note receiver");
            // Let the drive finish, so an accepted command can be answered. This
            // is the drain the test has always used - receive until the channel
            // goes quiet - and in the normal case it is the whole of the wait:
            // the commands are through by then and the loop below does not run.
            let mut drained = 0usize;
            while rx.recv_timeout(Duration::from_millis(50)).is_ok() {
                drained += 1;
            }
            // The quiet gap is also the hole, so carry on while any command is
            // still waiting, under a budget that reports instead of hanging.
            let budget = Duration::from_secs(30);
            let start = Instant::now();
            while start.elapsed() < budget && answered.load(Ordering::SeqCst) != wanted {
                if rx.recv_timeout(Duration::from_millis(20)).is_ok() {
                    drained += 1;
                }
            }
            let stalled = answered.load(Ordering::SeqCst) != wanted;
            if stalled {
                // Dropping the only receiver disconnects the channel and the
                // sink already ignores a failed send, so a parked thread returns
                // from it and reaches the queued commands rather than holding
                // the scope open on the deadlock this is reporting.
                drop(rx);
            }
            step_thread.join().expect("the step thread panicked");
            let accepted = senders
                .into_iter()
                .map(|sender| sender.join().expect("the sender thread panicked"))
                .collect::<Vec<bool>>();
            let step = step_rx
                .recv()
                .expect("the step thread handed its result over");
            let answered_count = answered.load(Ordering::SeqCst);
            (drained, wanted, accepted, step, answered_count)
        });
        if answered_count != wanted {
            panic!(
                "only {} of the {} reserved commands were answered after {} drained \
                 notes and the 30 s budget: the script thread never reached its \
                 command queue",
                answered_count, wanted, drained
            );
        }
        let swept = step.expect("the lane steps");
        assert_eq!(swept.service_timeout_ms, 35_000);
        assert_eq!(
            swept.sweep_posts,
            u64::try_from(held).expect("the held count fits a u64"),
            "the sweep did not answer every expired call"
        );
        assert_eq!(swept.outstanding, 0, "the sweep left calls outstanding");
        assert_eq!(
            accepted,
            vec![true, true, true],
            "a reserved command was refused behind the sweep's wakes"
        );
        released.store(true, Ordering::SeqCst);
        thread.stop().expect("the thread stops");
    }

    #[test]
    fn a_region_start_never_runs_on_rez() {
        let mut thread = ScriptThread::start().unwrap();
        let start = thread
            .region_start(
                item(3),
                asset(3),
                REGION_START_WITH_REZ,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.ran_state_entry);
        assert!(start.ran_changed);
        assert!(!start.queued_on_rez, "a region start posts no on_rez");
        assert!(!start.ran_on_rez);
        assert_eq!(start.says.len(), 2);
        assert!(start.says.iter().all(|say| say.message != b"rez"));
        thread.stop().unwrap();
    }

    /// One rez start through the async entry, waited for: the async form's
    /// `post_on_rez` and `start_parameter` are the rez's two load facts
    /// (Q450b), which the synchronous wrappers pass as false and 0.
    fn rez_start(
        thread: &ScriptThread,
        item: Uuid,
        asset: Uuid,
        source: &[u8],
        change: i32,
        post_on_rez: bool,
        start_parameter: i32,
    ) -> RegionStart {
        let (reply, rx) = mpsc::channel();
        thread
            .region_start_async(
                item,
                asset,
                source,
                change,
                post_on_rez,
                start_parameter,
                true,
                false,
                none(),
                test_routing(),
                None,
                None,
                None,
                Box::new(move |result| {
                    let _ = reply.send(result);
                }),
            )
            .unwrap();
        rx.recv().unwrap().unwrap()
    }

    /// The agent-inventory rez's load (Q450b): `state_entry`, then `on_rez`
    /// with the load's start parameter — the post order
    /// (`PhloxExecutionScheduler.cs` 536-549 at Pin10) — and no changed:
    /// `ArrivalChange`'s default for `NewRez` is 0 (619-638), so the pin
    /// posts no changed even with the handler. The parameter rides the
    /// event, and the script says it back.
    #[test]
    fn a_rez_start_runs_on_rez_after_state_entry_with_the_parameter() {
        let mut thread = ScriptThread::start().unwrap();
        let start = rez_start(
            &thread,
            item(121),
            asset(121),
            REGION_START_REZ_SCRIPT,
            0,
            true,
            7,
        );
        assert!(start.queued_state_entry);
        assert!(start.queued_on_rez);
        assert!(!start.queued_changed);
        assert!(start.ran_state_entry);
        assert!(start.ran_on_rez);
        assert!(!start.ran_changed);
        assert!(start.finished);
        assert_eq!(start.sleep, 0.0);
        assert_eq!(
            start.says,
            vec![
                HostSay {
                    channel: 0,
                    message: b"entered".to_vec(),
                },
                HostSay {
                    channel: 2,
                    message: b"rez 7".to_vec(),
                },
            ],
            "the pin's post order, and the load's parameter on the event"
        );
        thread.stop().unwrap();
    }

    /// The post the load raises carries no handler gate (`PhloxExecutionScheduler.cs`
    /// 542-549): a state without `on_rez` still gets the post, and the
    /// delivery drops it where no handler takes it (ProcessEventQueue's
    /// FindEventHandler null, ~1810). The record holds the drop as the
    /// queued-without-ran pair — the post went out, nothing ran — as the
    /// pin's trace never runs a dropped event.
    #[test]
    fn a_rez_start_drops_the_on_rez_post_the_state_does_not_handle() {
        let mut thread = ScriptThread::start().unwrap();
        let start = rez_start(
            &thread,
            item(122),
            asset(122),
            REGION_START_ENTRY_ONLY,
            0,
            true,
            0,
        );
        assert!(start.queued_on_rez, "the load posts on_rez regardless");
        assert!(!start.ran_on_rez, "the drop leaves no ran entry");
        assert!(start.ran_state_entry);
        assert_eq!(start.says.len(), 1);
        assert_eq!(start.says[0].message, b"entered");
        thread.stop().unwrap();
    }

    /// The two posts together: a load that carries both the `on_rez` post and
    /// a non-zero arrival change runs `on_rez` before the changed — the
    /// pin's comment at 536-541 gives the order — and the changed carries
    /// the arrival change. The two doors Ferroan has do not combine these
    /// (a rez's change is 0, a region start posts no `on_rez`); the engine
    /// takes them as the pin's load would, and the order reads off the says.
    #[test]
    fn a_rez_start_runs_on_rez_before_the_arrival_changed() {
        let mut thread = ScriptThread::start().unwrap();
        let start = rez_start(
            &thread,
            item(123),
            asset(123),
            REGION_START_REZ_SCRIPT,
            executor::CHANGED_REGION_START,
            true,
            0,
        );
        assert!(start.queued_on_rez);
        assert!(start.queued_changed);
        assert!(start.ran_on_rez);
        assert!(start.ran_changed);
        assert_eq!(
            start.says,
            vec![
                HostSay {
                    channel: 0,
                    message: b"entered".to_vec(),
                },
                HostSay {
                    channel: 2,
                    message: b"rez 0".to_vec(),
                },
                HostSay {
                    channel: 1,
                    message: b"1024".to_vec(),
                },
            ],
            "state_entry, then on_rez, then the arrival changed"
        );
        thread.stop().unwrap();
    }

    /// The state change inside `state_entry` (Q450b's recording's
    /// `rez-state-change` section): the pin's `OnStateChange` clears the
    /// script's queue and drops the pending posts with it
    /// (`PhloxExecutionScheduler.cs` 3082-3113), so the `on_rez` post goes
    /// with them — dropped, never run — and the new state's `state_entry` is
    /// what runs. The new state carries the `on_rez` handler on purpose: the
    /// pin drops the post at `StateChangePrep`, before the state the script
    /// entered matters, so a start that kept the post owed across the state
    /// change would run it under the new state's handler and say the `rez`
    /// line this test must not hold — with no handler in the new state the
    /// handler-bit drop would answer alike and the test would prove nothing.
    #[test]
    fn a_rez_start_state_change_takes_the_on_rez_post_with_it() {
        // The state declaration is a global statement (`LSL.g4` 37-47:
        // `stateDef` sits beside `default`, and a state block holds event
        // defs only), and the change inside the handler is the
        // `stateChangeStmt` at 93.
        let source = b"default {\
            state_entry() { llSay(0, \"entered\"); state other; }\
            on_rez(integer param) { llSay(2, \"rez \" + (string)param); }\
        }\
        state other { state_entry() { llSay(0, \"other-entry\"); } on_rez(integer param) { llSay(2, \"rez \" + (string)param); } }";
        let mut thread = ScriptThread::start().unwrap();
        let start = rez_start(&thread, item(124), asset(124), source, 0, true, 0);
        assert!(start.queued_on_rez, "the load posted it");
        assert!(!start.ran_on_rez, "the state change took it");
        assert!(start.ran_state_entry);
        assert!(start.finished);
        assert_eq!(
            start.says,
            vec![
                HostSay {
                    channel: 0,
                    message: b"entered".to_vec(),
                },
                HostSay {
                    channel: 0,
                    message: b"other-entry".to_vec(),
                },
            ],
            "the departing state's entry and the new state's, and no on_rez"
        );
        thread.stop().unwrap();
    }

    #[test]
    fn a_paused_region_start_runs_nothing_and_keeps_its_events() {
        let mut thread = ScriptThread::start().unwrap();
        let start = thread
            .region_start(
                item(4),
                asset(4),
                REGION_START_BOTH,
                executor::CHANGED_REGION_START,
                false,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.queued_state_entry);
        assert!(start.queued_changed);
        assert!(!start.ran_state_entry);
        assert!(!start.ran_changed);
        assert!(start.says.is_empty());
        // The paused instance stays held with its queued events, so a
        // later start has the session to resume.
        assert!(thread.region_state(item(4)).unwrap().is_some());
        thread.stop().unwrap();
    }

    /// A region start whose compile refuses a script the region routes to
    /// YEngine is the refusal (D125, Q294): the header route and the saved
    /// choice in the item's flags each answer `ScheduleError::Refused` naming
    /// the part, the item and the reason on one line, and nothing is held.
    /// The same refusal on a Phlox route, and a run failure after the
    /// compile on a YEngine route, stay ordinary errors.
    #[test]
    fn a_yengine_routed_compile_refusal_is_refused_on_the_region_start() {
        let mut thread = ScriptThread::start().unwrap();
        let part = Uuid::from_u128(0x2940);
        let routing = |flags: u32| StartRouting {
            object: part,
            flags,
            layout: crate::routing::EngineLayout::from_region("InWorldz.Phlox", true, true),
        };
        let headed = b"//YEngine:\nyoption arrays\ninteger x = 1;\ndefault { state_entry() { } }\n";
        let plain = b"yoption arrays\ninteger x = 1;\ndefault { state_entry() { } }\n";
        // `ScriptEngineChoices` code 1, YEngine, saved in bits 25 to 27.
        for (id, source, flags) in [(40u128, &headed[..], 0u32), (41, &plain[..], 1 << 25)] {
            let error = thread
                .region_start(
                    item(id),
                    asset(id),
                    source,
                    executor::CHANGED_REGION_START,
                    true,
                    none(),
                    routing(flags),
                    None,
                )
                .unwrap_err();
            let ScheduleError::Refused(refusal) = error else {
                panic!("item {id}: expected the refusal, got {error:?}");
            };
            assert_eq!(refusal.route, crate::routing::YENGINE_ONLY_ROUTE);
            assert!(
                refusal.message.contains(&format!("object={part}")),
                "{}",
                refusal.message
            );
            assert!(
                refusal.message.contains(&format!("item={}", item(id))),
                "{}",
                refusal.message
            );
            assert!(refusal.message.contains("reason="), "{}", refusal.message);
            assert!(
                !refusal.message.chars().any(char::is_control),
                "{}",
                refusal.message
            );
            assert!(thread.region_state(item(id)).unwrap().is_none());
        }
        // No header and no saved choice: the Phlox default takes it.
        let phlox = thread
            .region_start(
                item(42),
                asset(42),
                plain,
                executor::CHANGED_REGION_START,
                true,
                none(),
                routing(0),
                None,
            )
            .unwrap_err();
        assert!(matches!(phlox, ScheduleError::Engine(_)), "{phlox:?}");
        // A YEngine route whose source compiles and then faults in its first
        // drive: a run failure, not a compile refusal.
        let fault = thread
            .region_start(
                item(43),
                asset(43),
                b"//YEngine:\nrecurse() { recurse(); } default { state_entry() { recurse(); } }",
                executor::CHANGED_REGION_START,
                true,
                none(),
                routing(0),
                None,
            )
            .unwrap_err();
        assert!(matches!(fault, ScheduleError::Engine(_)), "{fault:?}");
        thread.stop().unwrap();
    }

    #[test]
    fn a_region_start_refuses_a_source_the_engine_refuses() {
        let mut thread = ScriptThread::start().unwrap();
        let error = thread
            .region_start(
                item(5),
                asset(5),
                b"this is not LSL",
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap_err();
        assert!(matches!(error, ScheduleError::Engine(_)), "{error}");
        // The refused start left nothing held: the session closed with the
        // refusal.
        assert!(thread.region_state(item(5)).unwrap().is_none());
        let paused = thread
            .region_start(
                item(6),
                asset(6),
                b"this is not LSL",
                executor::CHANGED_REGION_START,
                false,
                none(),
                test_routing(),
                None,
            )
            .unwrap_err();
        assert!(matches!(paused, ScheduleError::Engine(_)), "{paused}");
        assert!(thread.region_state(item(6)).unwrap().is_none());
        thread.stop().unwrap();
    }

    #[test]
    fn an_oversize_region_start_is_refused_before_it_is_queued() {
        let mut thread = ScriptThread::start().unwrap();
        let source = vec![b'a'; (CHUNK_BYTES as usize) + 1];
        let error = thread
            .region_start(
                item(7),
                asset(7),
                &source,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap_err();
        assert!(matches!(error, ScheduleError::Chunk));
        thread.stop().unwrap();
    }

    /// The listen-post caps refuse before the copy, and both are the
    /// delivered-text bound the limits table records
    /// (`script.listen-text-bytes`, tied to [`POST_LISTEN_NAME_BYTES`] and
    /// [`POST_MESSAGE_BYTES`] in `events.rs`), reported on the `listen-post`
    /// route, and an over-long one is refused before the command is queued. The
    /// engine boundary refuses the same caps.
    #[test]
    fn an_oversize_listen_post_is_refused_before_it_is_queued() {
        let mut thread = ScriptThread::start().unwrap();
        let long_name = vec![b'a'; POST_LISTEN_NAME_BYTES + 1];
        let error = thread
            .post_listen(item(240), 7, &long_name, [0x74; 16], b"hi")
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("name exceeds the cap")),
            "the over-long name was not refused by the name cap: {error}"
        );
        let long_message = vec![b'b'; POST_MESSAGE_BYTES + 1];
        let error = thread
            .post_listen(item(240), 7, b"tester", [0x74; 16], &long_message)
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("message exceeds the cap")),
            "the over-long message was not refused by the message cap: {error}"
        );
        thread.stop().unwrap();
    }

    /// The remote-data post caps refuse before the queue (Q443): the channel
    /// and the message id at the key cap and the data at the data cap — the
    /// bounds the limits table records (`script.remote-data-post-bytes`),
    /// reported on the `remote-data-post` route — and a kind the pin does not
    /// post is refused without a readout, as the not-held refusal is. The
    /// engine boundary refuses the same caps on the drive's read.
    #[test]
    fn an_oversize_remote_data_post_is_refused_before_it_is_queued() {
        let mut thread = ScriptThread::start().unwrap();
        let long_channel = vec![b'a'; POST_KEY_BYTES + 1];
        let error = thread
            .post_remote_data(
                item(245),
                RemoteDataPost {
                    kind: 2,
                    channel: long_channel,
                    message_id: b"msg".to_vec(),
                    idata: 0,
                    sdata: b"s".to_vec(),
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("channel exceeds the cap")),
            "the over-long channel was not refused by the key cap: {error}"
        );
        let long_message = vec![b'b'; POST_KEY_BYTES + 1];
        let error = thread
            .post_remote_data(
                item(245),
                RemoteDataPost {
                    kind: 2,
                    channel: b"ch".to_vec(),
                    message_id: long_message,
                    idata: 0,
                    sdata: b"s".to_vec(),
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("message id exceeds the cap")),
            "the over-long message id was not refused by the key cap: {error}"
        );
        let long_sdata = vec![b'c'; POST_DATA_BYTES + 1];
        let error = thread
            .post_remote_data(
                item(245),
                RemoteDataPost {
                    kind: 3,
                    channel: b"ch".to_vec(),
                    message_id: b"msg".to_vec(),
                    idata: 0,
                    sdata: long_sdata,
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("data exceeds the cap")),
            "the over-long data was not refused by the data cap: {error}"
        );
        let error = thread
            .post_remote_data(
                item(245),
                RemoteDataPost {
                    kind: 4,
                    channel: b"ch".to_vec(),
                    message_id: b"msg".to_vec(),
                    idata: 0,
                    sdata: b"s".to_vec(),
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("kind is not one the pin posts")),
            "the unknown kind was not refused: {error}"
        );
        thread.stop().unwrap();
    }

    /// The caps at their recorded sizes (Q443): docs/LIMITS.md's
    /// `script.remote-data-post-bytes` row holds 64-byte keys and 8,192-byte
    /// data, and this test pins those numbers by literal — a bound test
    /// built from the constant itself follows the constant up and down and
    /// kills no mutation of it. A post at a cap is accepted (the item is not
    /// held, so the command loop drops it as the pin's pump drops an
    /// unregistered item's post, `XmlRequest.cs` 121-126), and one byte past
    /// each cap is refused on that cap's own text.
    #[test]
    fn the_remote_data_post_caps_hold_at_their_recorded_sizes() {
        let mut thread = ScriptThread::start().unwrap();
        for (channel, message_id, sdata) in [
            (vec![b'a'; 64], b"msg".to_vec(), b"s".to_vec()),
            (b"ch".to_vec(), vec![b'b'; 64], b"s".to_vec()),
            (b"ch".to_vec(), b"msg".to_vec(), vec![b'c'; 8192]),
        ] {
            thread
                .post_remote_data(
                    item(245),
                    RemoteDataPost {
                        kind: 2,
                        channel,
                        message_id,
                        idata: 0,
                        sdata,
                    },
                )
                .unwrap_or_else(|error| panic!("a post at the recorded cap was refused: {error}"));
        }
        for (channel, message_id, sdata, needle) in [
            (
                vec![b'a'; 65],
                b"msg".to_vec(),
                b"s".to_vec(),
                "channel exceeds the cap",
            ),
            (
                b"ch".to_vec(),
                vec![b'b'; 65],
                b"s".to_vec(),
                "message id exceeds the cap",
            ),
            (
                b"ch".to_vec(),
                b"msg".to_vec(),
                vec![b'c'; 8193],
                "data exceeds the cap",
            ),
        ] {
            let error = match thread.post_remote_data(
                item(245),
                RemoteDataPost {
                    kind: 2,
                    channel,
                    message_id,
                    idata: 0,
                    sdata,
                },
            ) {
                Ok(()) => panic!("the byte-past-cap post was accepted: the cap moved"),
                Err(error) => error,
            };
            assert!(
                matches!(&error, ScheduleError::Engine(text) if text.contains(needle)),
                "the byte-past-cap post was not refused on its own cap: {error}"
            );
        }
        thread.stop().unwrap();
    }

    /// The link-message text cap at its recorded size (Q243):
    /// docs/LIMITS.md's `script.link-message-bytes` row holds 1,048,576 bytes,
    /// the script-chunk buffer bound, and this test pins that number by literal
    /// — a bound test built from the constant itself follows the constant up and
    /// down and kills no mutation of it. The pin caps no link-message text:
    /// `llMessageLinked` builds its `EventParams` from the caller's string
    /// (`LSLSystemAPI.cs` 3076-3089 at Pin10) and the engine's script memory
    /// limit is the only ceiling it has, so this is Ferroan's own bound on the
    /// copy the frame makes once per posted prim. A post at the cap is accepted
    /// (the item is not held, so the command loop drops it as the pin's pump
    /// drops an unregistered item's post, `XmlRequest.cs` 121-126), one byte
    /// past the cap is refused before the command queues on its own text, and
    /// the refusal reports on `script.link-message-bytes` with the length that
    /// would have been copied. The `id`'s key text is the post's second bound,
    /// on its own id: the key text cap the scene boundary enforces where the
    /// call crosses it (`script.scene-key-bytes`, 64 bytes), enforced here on
    /// every post the thread takes — a key at the cap accepted, one byte past
    /// it refused before the command queues and reported on that id.
    #[test]
    fn the_link_message_text_cap_holds_at_its_recorded_size() {
        assert_eq!(POST_LINK_TEXT_BYTES, 1_048_576);
        let mut thread = ScriptThread::start().unwrap();
        thread
            .post_link_message(
                item(243),
                LinkMessagePost {
                    sender_link: 1,
                    num: 42,
                    text: Arc::from(vec![b'h'; 1_048_576]),
                    key: Arc::from(b"42424242-4242-4242-4242-424242424242".to_vec()),
                },
            )
            .unwrap_or_else(|error| panic!("a post at the recorded cap was refused: {error}"));
        let before = limit_hits("script.link-message-bytes", "refuse");
        let error = thread
            .post_link_message(
                item(243),
                LinkMessagePost {
                    sender_link: 1,
                    num: 42,
                    text: Arc::from(vec![b'h'; 1_048_577]),
                    key: Arc::from(b"42424242-4242-4242-4242-424242424242".to_vec()),
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("link_message text exceeds the cap")),
            "the byte-past-cap post was not refused on its own cap: {error}"
        );
        assert!(
            limit_hits("script.link-message-bytes", "refuse") > before,
            "the refused post must report on script.link-message-bytes"
        );
        // The key text's own bound: at the cap accepted, a byte past it refused
        // before the command queues and reported on script.scene-key-bytes.
        let at_cap = vec![b'k'; POST_KEY_BYTES];
        thread
            .post_link_message(
                item(243),
                LinkMessagePost {
                    sender_link: 1,
                    num: 42,
                    text: Arc::from(b"hello".to_vec()),
                    key: Arc::from(at_cap.clone()),
                },
            )
            .unwrap_or_else(|error| panic!("a post at the key cap was refused: {error}"));
        let mut over_cap = at_cap;
        over_cap.push(b'k');
        let key_before = limit_hits("script.scene-key-bytes", "refuse");
        let error = thread
            .post_link_message(
                item(243),
                LinkMessagePost {
                    sender_link: 1,
                    num: 42,
                    text: Arc::from(b"hello".to_vec()),
                    key: Arc::from(over_cap),
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("link_message key text exceeds the cap")),
            "the key-past-cap post was not refused on its own cap: {error}"
        );
        assert!(
            limit_hits("script.scene-key-bytes", "refuse") > key_before,
            "the refused key post must report on script.scene-key-bytes"
        );
        thread.stop().unwrap();
    }

    /// The linkset-data text cap at its recorded size (Q440):
    /// docs/LIMITS.md's `script.linkset-data-bytes` row holds 1,048,576 bytes,
    /// the script-chunk buffer bound, and this test pins that number by literal
    /// — a bound test built from the constant itself follows the constant up and
    /// down and kills no mutation of it. The pin caps no linkset-data text:
    /// `llLinksetDataWrite` hands the caller's strings straight to
    /// `LinksetData.AddOrUpdate` (`LSLSystemAPI.cs` 17156-17183 at Pin10) and
    /// the engine's script memory limit is the only ceiling it has, so this is
    /// Ferroan's own bound on the `Arc` copy the fan-out makes once per post
    /// (the copy every item's event carries a reference to,
    /// `fan_out_linkset_data`). A post at the cap is accepted (the item is not
    /// held, so the command loop drops it as the pin's pump drops an
    /// unregistered item's post), one byte past the cap is refused before the
    /// command queues, and the refusal reports on `script.linkset-data-bytes`
    /// with the length that would have been copied. The name is refused first,
    /// then the value, as [`ScriptThread::post_linkset_data`] checks them in
    /// that order.
    #[test]
    fn the_linkset_data_text_cap_holds_at_its_recorded_size() {
        assert_eq!(POST_LINKSET_BYTES, 1_048_576);
        let mut thread = ScriptThread::start().unwrap();
        thread
            .post_linkset_data(
                item(440),
                LinksetDataPost {
                    action: 1,
                    name: Arc::from(vec![b'n'; 1_048_576]),
                    value: Arc::from(vec![b'v'; 1_048_576]),
                },
            )
            .unwrap_or_else(|error| panic!("a post at the recorded cap was refused: {error}"));
        let before = limit_hits("script.linkset-data-bytes", "refuse");
        let error = thread
            .post_linkset_data(
                item(440),
                LinksetDataPost {
                    action: 1,
                    name: Arc::from(vec![b'n'; 1_048_577]),
                    value: Arc::from(vec![b'v'; 16]),
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("linkset_data name exceeds the cap")),
            "the byte-past-cap post was not refused on its name cap: {error}"
        );
        let error = thread
            .post_linkset_data(
                item(440),
                LinksetDataPost {
                    action: 1,
                    name: Arc::from(vec![b'n'; 16]),
                    value: Arc::from(vec![b'v'; 1_048_577]),
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("linkset_data value exceeds the cap")),
            "the byte-past-cap post was not refused on its value cap: {error}"
        );
        assert!(
            limit_hits("script.linkset-data-bytes", "refuse") > before,
            "the refused post must report on script.linkset-data-bytes"
        );
        thread.stop().unwrap();
    }

    /// A link message posted behind a busy handler's sleep leaves with the
    /// reset that wakes it as a dropped `LINK_MESSAGE` completion, under its
    /// own ran code and never run (Q243's kind meeting Q245's queue clear).
    /// The pin keeps one `EventQueue` per script and clears it whatever its
    /// kind, signalling every queued `PostedEvent` on the way
    /// (`RuntimeState.cs` 410-423 at Pin10), so a message still queued when
    /// the script resets leaves without its handler running and the trace
    /// carries the drop.
    ///
    /// This is the merge round's own proof. `clear_session_queues` enumerates
    /// the kinds the posted queue held when Q245 wrote it, and this row added
    /// the seventh to the enum without touching that match, so git merged the
    /// two texts cleanly — the two-sided identity holds for this file — and
    /// the combination was the one non-exhaustive pattern the compile gate
    /// caught. The arm in that match is the re-applied half of the merge; a
    /// wrong variant there names the wrong code in the dropped list and this
    /// test goes red, which no other test in the workspace does.
    ///
    /// The shape is the one `a_reset_drops_the_posted_listen_queued_behind_the_sleep`
    /// uses in `crates/ferroan-scripting/tests/reset_run.rs`, and the reason
    /// for it is the head the drive delivers: a message posted while the
    /// session waits in its start's sleep becomes that drive's head, and the
    /// engine consumes it as delivered or dropped before Q245's clear runs, so
    /// nothing is left for the clear to drop. A drive word that puts the
    /// handler to sleep first leaves the message in the queue for the reset.
    #[test]
    fn a_reset_drops_the_posted_link_message_queued_behind_the_sleep() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSay(0, \"entered\"); }\
            listen(integer channel, string name, key id, string message) {\
                if (message == \"go\") { llSleep(0.3); llResetScript(); }\
            }\
            link_message(integer sender_num, integer num, string str, key id) {\
                llSay(0, \"got \" + (string)num);\
            }\
        }";
        let id = item(2431);
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                id,
                asset(2431),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        // The drive word puts the handler to sleep, and the reset it wakes
        // into is what clears the queues.
        thread
            .post_listen(id, 7, b"tester", [0x74; 16], b"go")
            .unwrap();
        let until = Instant::now() + NOTE_WAIT;
        loop {
            let state = thread
                .session_state(id)
                .unwrap()
                .expect("the session is held");
            if state.runstate == RunState::Sleeping {
                break;
            }
            assert!(Instant::now() < until, "the handler never slept: {state:?}");
            std::thread::sleep(Duration::from_millis(2));
        }
        thread
            .post_link_message(
                id,
                LinkMessagePost {
                    sender_link: 1,
                    num: 42,
                    text: Arc::from(b"hello".to_vec()),
                    key: Arc::from(b"42424242-4242-4242-4242-424242424242".to_vec()),
                },
            )
            .unwrap();
        let held = thread
            .session_state(id)
            .unwrap()
            .expect("the session is held");
        assert_eq!(
            held.queue,
            vec!["LINK_MESSAGE"],
            "the message did not queue behind the sleep"
        );
        // The sleep wakes into the reset, whose clear hands the drop over on
        // its own note before the drive's, and the fresh state's entry then
        // runs. Drain until the drop is seen and the channel goes quiet.
        let mut ran: Vec<(RanEvent, bool)> = Vec::new();
        let mut says: Vec<HostSay> = Vec::new();
        let deadline = Instant::now() + NOTE_WAIT;
        let mut idle = 0u32;
        while !ran.contains(&(RanEvent::LinkMessage, false)) || idle < 10 {
            assert!(
                Instant::now() < deadline,
                "the reset never handed over the drop: {ran:?}"
            );
            match notes.recv_timeout(Duration::from_millis(20)) {
                Ok(RegionNote::Says(more)) => {
                    says.extend(more);
                    idle = 0;
                }
                Ok(RegionNote::Ran(entries)) => {
                    ran.extend(entries);
                    idle = 0;
                }
                Ok(RegionNote::Fault(text)) => panic!("the session faulted: {text}"),
                Ok(RegionNote::Killed { message }) => panic!("the script was killed: {message}"),
                Err(RecvTimeoutError::Timeout) => idle += 1,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        assert!(
            ran.contains(&(RanEvent::LinkMessage, false)),
            "the queued message did not leave with the reset's clear as a dropped LINK_MESSAGE completion: {ran:?}"
        );
        assert!(
            !ran.contains(&(RanEvent::LinkMessage, true)),
            "the queued message ran instead of leaving with the clear: {ran:?}"
        );
        assert!(
            !says.iter().any(|line| line.message.starts_with(b"got")),
            "the queued message reached its handler: {says:?}"
        );
        assert_eq!(
            says,
            vec![say(0, b"entered")],
            "the reset's fresh state did not run its own entry alone"
        );
        let after = thread
            .session_state(id)
            .unwrap()
            .expect("the session is held");
        assert!(
            after.queue.is_empty(),
            "the posted queue still holds {:?} after the clear",
            after.queue
        );
        thread.stop().unwrap();
    }

    /// A linkset-data event posted behind a busy handler's sleep leaves with
    /// the reset that wakes it as a dropped `LINKSET_DATA` completion, under
    /// its own ran code and never run (Q440's kind meeting Q245's queue
    /// clear). The pin keeps one `EventQueue` per script and clears it
    /// whatever its kind, signalling every queued `PostedEvent` on the way
    /// (`RuntimeState.cs` 410-423 at Pin10), so an event still queued when
    /// the script resets leaves without its handler running and the trace
    /// carries the drop.
    ///
    /// This is the reset arm's own proof, and the link-message test above
    /// states why the arm needs one: `clear_session_queues` names each kind's
    /// ran event itself, a wrong variant there — `SessionPost::LinksetData(_)
    /// => RanEvent::LinkMessage` — would name the wrong code in the dropped
    /// list and pass every other test in the workspace. The shape is the
    /// link-message test's, for the reason its doc gives: a drive word that
    /// puts the handler to sleep first leaves the event in the queue for the
    /// reset.
    #[test]
    fn a_reset_drops_the_posted_linkset_data_queued_behind_the_sleep() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {
            state_entry() { llSay(0, \"entered\"); }
            listen(integer channel, string name, key id, string message) {
                if (message == \"go\") { llSleep(0.3); llResetScript(); }
            }
            linkset_data(integer action, string name, string value) {
                llSay(0, \"got \" + (string)action + \" \" + name);
            }
        }";
        let id = item(4401);
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                id,
                asset(4401),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        // The drive word puts the handler to sleep, and the reset it wakes
        // into is what clears the queues.
        thread
            .post_listen(id, 7, b"tester", [0x74; 16], b"go")
            .unwrap();
        let until = Instant::now() + NOTE_WAIT;
        loop {
            let state = thread
                .session_state(id)
                .unwrap()
                .expect("the session is held");
            if state.runstate == RunState::Sleeping {
                break;
            }
            assert!(Instant::now() < until, "the handler never slept: {state:?}");
            std::thread::sleep(Duration::from_millis(2));
        }
        thread
            .post_linkset_data(
                id,
                LinksetDataPost {
                    action: 1,
                    name: Arc::from(b"alpha".to_vec()),
                    value: Arc::from(b"one".to_vec()),
                },
            )
            .unwrap();
        let held = thread
            .session_state(id)
            .unwrap()
            .expect("the session is held");
        assert_eq!(
            held.queue,
            vec!["LINKSET_DATA"],
            "the event did not queue behind the sleep"
        );
        // The sleep wakes into the reset, whose clear hands the drop over on
        // its own note before the drive's, and the fresh state's entry then
        // runs. Drain until the drop is seen and the channel goes quiet.
        let mut ran: Vec<(RanEvent, bool)> = Vec::new();
        let mut says: Vec<HostSay> = Vec::new();
        let deadline = Instant::now() + NOTE_WAIT;
        let mut idle = 0u32;
        while !ran.contains(&(RanEvent::LinksetData, false)) || idle < 10 {
            assert!(
                Instant::now() < deadline,
                "the reset never handed over the drop: {ran:?}"
            );
            match notes.recv_timeout(Duration::from_millis(20)) {
                Ok(RegionNote::Says(more)) => {
                    says.extend(more);
                    idle = 0;
                }
                Ok(RegionNote::Ran(entries)) => {
                    ran.extend(entries);
                    idle = 0;
                }
                Ok(RegionNote::Fault(text)) => panic!("the session faulted: {text}"),
                Ok(RegionNote::Killed { message }) => panic!("the script was killed: {message}"),
                Err(RecvTimeoutError::Timeout) => idle += 1,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        assert!(
            ran.contains(&(RanEvent::LinksetData, false)),
            "the queued event did not leave with the reset's clear as a dropped LINKSET_DATA completion: {ran:?}"
        );
        assert!(
            !ran.contains(&(RanEvent::LinksetData, true)),
            "the queued event ran instead of leaving with the clear: {ran:?}"
        );
        assert!(
            !says.iter().any(|line| line.message.starts_with(b"got")),
            "the queued event reached its handler: {says:?}"
        );
        assert_eq!(
            says,
            vec![say(0, b"entered")],
            "the reset's fresh state did not run its own entry alone"
        );
        let after = thread
            .session_state(id)
            .unwrap()
            .expect("the session is held");
        assert!(
            after.queue.is_empty(),
            "the posted queue still holds {:?} after the clear",
            after.queue
        );
        thread.stop().unwrap();
    }

    /// A posted `remote_data` event reaches the held session's handler with
    /// its arguments (Q443): the pin's pump posts the module's completed
    /// requests to the one script they are for (`XmlRequest.cs` 55-112 at
    /// Pin10), and the delivery runs the handler the state declares with the
    /// six arguments the engine's event carries (`builtins.txt` 1644: type,
    /// channel, message id, the empty sender, the integer and the data). The
    /// event makes the session runnable, as the listen post does, and the
    /// queue empties on the outcome.
    #[test]
    fn a_posted_remote_data_event_reaches_its_handler() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSay(0, \"entered\"); }\
            remote_data(integer event_type, key channel, key message_id, string sender, integer idata, string sdata) {\
                llSay(0, (string)event_type + \"|\" + (string)channel + \"|\" + (string)message_id + \"|\" + sender + \"|\" + (string)idata + \"|\" + sdata);\
            }\
        }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(246),
                asset(246),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished);
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        thread
            .post_remote_data(
                item(246),
                RemoteDataPost {
                    kind: 2,
                    channel: b"ch-1".to_vec(),
                    message_id: b"msg-1".to_vec(),
                    idata: 42,
                    sdata: b"sdata-1".to_vec(),
                },
            )
            .unwrap();
        // The handler says its six arguments, the empty sender between two
        // bars. The start's say already left the channel, so this collects
        // the handler's alone.
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(0, b"2|ch-1|msg-1||42|sdata-1")],
            "the posted event did not reach its handler with its arguments"
        );
        assert_quiet(&notes);
        let state = thread
            .session_state(item(246))
            .unwrap()
            .expect("the session is held");
        assert!(
            state.queue.is_empty(),
            "the delivered event stayed in the posted queue"
        );
        assert_eq!(state.runstate, RunState::Waiting);
        thread.stop().unwrap();
    }

    /// A post to an item the thread does not hold is dropped, not refused:
    /// the pin's `PostScriptEvent` answers false when the item is not
    /// registered and the pump ignores the answer (`XmlRequest.cs` 121-126
    /// at Pin10), so a script removed between the module's drain and the
    /// post loses the event with no readout (Q443).
    #[test]
    fn a_remote_data_post_to_a_gone_item_is_dropped() {
        let mut thread = ScriptThread::start().unwrap();
        thread
            .post_remote_data(
                item(247),
                RemoteDataPost {
                    kind: 1,
                    channel: b"ch".to_vec(),
                    message_id: b"msg".to_vec(),
                    idata: 0,
                    sdata: Vec::new(),
                },
            )
            .unwrap();
        // The drop is silent: no session was made, and the thread still
        // serves the next command.
        assert!(thread.region_state(item(247)).unwrap().is_none());
        thread
            .region_start(
                item(247),
                asset(247),
                REGION_START_ENTRY_ONLY,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(thread.region_state(item(247)).unwrap().is_some());
        thread.stop().unwrap();
    }

    /// The http-response post caps refuse before the queue (Q372): the
    /// request id at the key cap and the body at the body cap — the bounds
    /// the limits table records (`script.http-response-post-bytes`), reported
    /// on the `http-response-post` route. The engine boundary refuses the same
    /// caps on the drive's read.
    #[test]
    fn an_oversize_http_response_post_is_refused_before_it_is_queued() {
        let mut thread = ScriptThread::start().unwrap();
        let long_id = vec![b'a'; POST_KEY_BYTES + 1];
        let error = thread
            .post_http_response(
                item(248),
                HttpResponsePost {
                    request_id: long_id,
                    status: 200,
                    body: b"body".to_vec(),
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("request id exceeds the cap")),
            "the over-long id was not refused by the id cap: {error}"
        );
        let long_body = vec![b'b'; POST_HTTP_BODY_BYTES + 1];
        let error = thread
            .post_http_response(
                item(248),
                HttpResponsePost {
                    request_id: b"11111111-1111-1111-1111-111111111372".to_vec(),
                    status: 200,
                    body: long_body,
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("body exceeds the cap")),
            "the over-long body was not refused by the body cap: {error}"
        );
        thread.stop().unwrap();
    }

    /// A posted `http_response` event reaches the held session's handler with
    /// its arguments (Q372): the pin's pump posts every completed request to
    /// the prim's scripts with the request id's text, the status, the empty
    /// metadata list and the body (`HttpRequest.cs` 94-100 at Pin10, the
    /// declaration at builtins.txt 1645: key, integer, list, string), and the
    /// delivery runs the handler the state declares with those four arguments.
    /// The event makes the session runnable, as the remote-data post does, and
    /// the queue empties on the outcome.
    #[test]
    fn a_posted_http_response_event_reaches_its_handler() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSay(0, \"entered\"); }\
            http_response(key request_id, integer status, list metadata, string body) {\
                llSay(0, (string)request_id + \"|\" + (string)status + \"|\" + (string)llGetListLength(metadata) + \"|\" + body);\
            }\
        }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(249),
                asset(249),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished);
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        thread
            .post_http_response(
                item(249),
                HttpResponsePost {
                    request_id: b"11111111-1111-1111-1111-111111111372".to_vec(),
                    status: 200,
                    body: b"body-1".to_vec(),
                },
            )
            .unwrap();
        // The handler says its four arguments: the key read back as its text,
        // the status, the metadata list's length — the empty list the pin's
        // own post builds (HttpRequest.cs 98) — and the body. The start's say
        // already left the channel, so this collects the handler's alone.
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(0, b"11111111-1111-1111-1111-111111111372|200|0|body-1")],
            "the posted event did not reach its handler with its arguments"
        );
        assert_quiet(&notes);
        let state = thread
            .session_state(item(249))
            .unwrap()
            .expect("the session is held");
        assert!(
            state.queue.is_empty(),
            "the delivered event stayed in the posted queue"
        );
        assert_eq!(state.runstate, RunState::Waiting);
        thread.stop().unwrap();
    }

    /// An http-response post to an item the thread does not hold is dropped,
    /// not refused: the pin's pump posts through `PostObjectEvent`, which
    /// answers false when the item is not registered and the pump moves on
    /// (`HttpRequest.cs` 102-110 at Pin10), so a script removed between the
    /// module's drain and the post loses the event with no readout (Q372).
    #[test]
    fn an_http_response_post_to_a_gone_item_is_dropped() {
        let mut thread = ScriptThread::start().unwrap();
        thread
            .post_http_response(
                item(250),
                HttpResponsePost {
                    request_id: b"11111111-1111-1111-1111-111111111372".to_vec(),
                    status: 200,
                    body: Vec::new(),
                },
            )
            .unwrap();
        // The drop is silent: no session was made, and the thread still
        // serves the next command.
        assert!(thread.region_state(item(250)).unwrap().is_none());
        thread
            .region_start(
                item(250),
                asset(250),
                REGION_START_ENTRY_ONLY,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(thread.region_state(item(250)).unwrap().is_some());
        thread.stop().unwrap();
    }

    /// A posted event the current state has no handler for is dropped, not
    /// run, and the queue moves on the outcome (P4.6): the pin's delivery
    /// drops an event `FindEventHandler` finds no handler for
    /// (`PhloxExecutionScheduler.cs` 1811). The recording's script carries
    /// both handlers, so this is the outcome the recording cannot reach —
    /// the session keeps its place, the queue empties, nothing is said and
    /// no event ran (P4.6's self-review).
    #[test]
    fn a_posted_event_without_a_handler_is_dropped() {
        let mut thread = ScriptThread::start().unwrap();
        // The state has no listen handler: nothing answers the posted event.
        let source = b"default { state_entry() { llSay(0, \"entered\"); } }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(244),
                asset(244),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished);
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        // The start's own trace may ride in between; the channel holds
        // nothing else once the start settles.
        while let Ok(note) = notes.try_recv() {
            assert!(
                matches!(note, RegionNote::Ran(_)),
                "the start handed over {note:?}"
            );
        }
        // The posted event joins the queue and makes the session runnable;
        // the scheduler drives it before the next command, so the read-back
        // below is the post-drop state.
        thread
            .post_listen(item(244), 7, b"tester", [0x74; 16], b"hello")
            .unwrap();
        let state = thread
            .session_state(item(244))
            .unwrap()
            .expect("the session is held");
        assert!(
            state.queue.is_empty(),
            "the dropped event stayed in the posted queue"
        );
        assert_eq!(state.runstate, RunState::Waiting);
        if let Ok(note) = notes.try_recv() {
            panic!("the dropped event handed a note over: {note:?}");
        }
        thread.stop().unwrap();
    }

    /// A land post carries its ground position to the handler (Q272): the
    /// pin posts each of the three land kinds with the prim's position as
    /// its only argument and an empty detect record (`PhloxEngine.cs`
    /// 1292-1310 at Pin10 7dbaf74dd6: `PostObjectEvent`, `new object[] {
    /// detobj.posVector }` and `s_emptyDetectParams`), and the shim's head
    /// pushes that vector into the handler. The P4.19m recording's land
    /// script ignores its argument, so the recording compare cannot kill a
    /// broken push; this test reads the vector back. The handler floors
    /// each component times ten and says the three integers, so a zeroed,
    /// doubled, sign-flipped or swapped vector answers something else:
    /// `[1.5, -2.5, 3.5]` says `15/-25/35` and nothing near it. The
    /// stringification is the int recording's (`int.txt`'s third say,
    /// `llFloor(-2.5)` recorded as `-3`): the floor pushes a native
    /// integer and `(string)` renders it plainly.
    #[test]
    fn a_land_collision_carries_its_ground_position_to_its_handler() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSay(0, \"entered\"); }\
            land_collision(vector pos) {\
                llSay(0, (string)(llFloor(pos.x * 10.0)) + \"/\" + (string)(llFloor(pos.y * 10.0)) + \"/\" + (string)(llFloor(pos.z * 10.0)));\
            }\
        }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(27207),
                asset(27207),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished);
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        thread
            .post_object(
                item(27207),
                ObjectPost {
                    event: ObjectEvent::LandCollision,
                    grab_update: false,
                    pos: [1.5, -2.5, 3.5],
                    detect: DetectVars::empty(),
                },
            )
            .unwrap();
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(0, b"15/-25/35")],
            "the land post's position did not reach its handler"
        );
        assert_quiet(&notes);
        let state = thread
            .session_state(item(27207))
            .unwrap()
            .expect("the session is held");
        assert!(
            state.queue.is_empty(),
            "the delivered event stayed in the posted queue"
        );
        assert_eq!(state.runstate, RunState::Waiting);
        thread.stop().unwrap();
    }

    /// The queue-depth publication the frame's `llHTTPRequest` handler reads for
    /// its pressure sleep: what the drive was handed less the head the drive
    /// delivers, the pin's reading of its scheduler queue once
    /// `ProcessEventQueue` has taken the delivered event out (`PhloxExecutionScheduler.cs`
    /// 1810-1813 — the handler lookup and the no-handler skip both run after the
    /// pop, and 1819 reads the count the queue is left with). The self-review's
    /// check 4 named the gap: the park's own run supplies its figures through the
    /// public `note_queue_depth` seam, and `the_queue_depths_follow_the_sessions`
    /// reads the map's lifecycle and no drive, so a publication that handed the
    /// drive its whole list — dropping the head it is about to deliver — passed
    /// the workspace. This run posts three events to one held session, lets the
    /// thread's own drives deliver them, and reads the depth the last drive
    /// published: the queue left empty, where the drive's whole list would leave
    /// one behind.
    #[test]
    fn the_published_depth_is_what_is_left_after_the_head_the_drive_delivers() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSay(0, \"entered\"); }\
            land_collision(vector pos) { llSay(0, \"hit\"); }\
        }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(37271),
                asset(37271),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished);
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);

        // Three events to the one held session, delivered by the thread's own
        // drives — the publication is the drive's, not the test's, and this is
        // the shape the handler reads: a prim whose queue holds the events that
        // are still waiting when its script calls.
        for _ in 0..3 {
            thread
                .post_object(
                    item(37271),
                    ObjectPost {
                        event: ObjectEvent::LandCollision,
                        grab_update: false,
                        pos: [0.0, 0.0, 0.0],
                        detect: DetectVars::empty(),
                    },
                )
                .unwrap();
        }
        assert_eq!(
            collect_says(&notes, 3),
            vec![say(0, b"hit"), say(0, b"hit"), say(0, b"hit")],
            "the three posts did not each reach the handler"
        );
        assert_quiet(&notes);
        let state = thread
            .session_state(item(37271))
            .unwrap()
            .expect("the session is held");
        assert!(
            state.queue.is_empty(),
            "the delivered events stayed in the posted queue"
        );
        assert_eq!(state.runstate, RunState::Waiting);
        assert_eq!(
            thread
                .shared_runtime()
                .queue_depth(SessionId::Item(item(37271))),
            Some(0),
            "the publication left the head the drive delivered in the depth, so \
             the handler's park reads a queue the pin has already been popped"
        );
        thread.stop().unwrap();
    }

    /// The dataserver post's cap (Q375): the answer's text is refused
    /// before the command queues, on `script.dataserver-post-bytes`. The
    /// pin's fan-out posts the text whole (`PhloxEngine.cs` 2137-2163 at
    /// Pin10) and the bound is Ferroan's own — above sixteen times the
    /// largest line a notecard reader answers — so only a segment of an
    /// over-bound card's line is refused.
    #[test]
    fn an_oversize_dataserver_post_is_refused_before_it_is_queued() {
        let mut thread = ScriptThread::start().unwrap();
        let long_data = vec![b'a'; POST_DATASERVER_BYTES + 1];
        let error = thread
            .post_dataserver(
                item(248),
                DataserverPost {
                    other_script: false,
                    key: [0x71; 16],
                    data: long_data,
                },
            )
            .unwrap_err();
        assert!(
            matches!(&error, ScheduleError::Engine(text)
                if text.contains("dataserver data exceeds the cap")),
            "the over-long answer was not refused by the cap: {error}"
        );
        thread.stop().unwrap();
    }

    /// The engine sleep's float error, recovered — the review round's
    /// sign-off on this row's ceil-to-round move, re-measured: the host
    /// writes the pause's whole milliseconds through the engine's
    /// float-seconds field (`static_cast<float>(sleep_ms) / 1000.0f`,
    /// `executor.cpp` 2841), so the field reads four of the five values a
    /// hair above their integer and one below; the round recovers the pin's
    /// exact integer for every pause the rows carry — `ScriptSleep` adds
    /// `(ulong)ms` to `NextWakeup` (`LSLSystemAPI.cs` 248 at Pin10) — while
    /// a ceil would answer 2, 15, 26, 51 and 101 for 1, 15, 25, 50 and
    /// 100 ms. The raw `llSleep` fractions, which the pin truncates out of
    /// a float product (`(int)(sec * 1000)`, 2824), read back the same
    /// whole numbers under the round for the values measured here
    /// (`.scratch/logs/sleep-arithmetic-q375.log`, quoted in
    /// docs/found/Q375.md).
    #[test]
    fn sleep_ms_recovers_the_pins_exact_integer_for_every_pause_the_rows_carry() {
        for ms in [1u32, 15, 25, 50, 100] {
            // The host's write, mirrored: whole milliseconds over 1000.0f,
            // the cast the way `static_cast<float>` writes it.
            assert_eq!(
                sleep_ms((ms as f32) / 1000.0f32),
                u64::from(ms),
                "the {ms} ms pause did not recover its integer"
            );
        }
        for (sec, ms) in [
            (0.1f32, 100u64),
            (0.05, 50),
            (0.025, 25),
            (0.015, 15),
            (0.001, 1),
            (600.0, 600000),
        ] {
            assert_eq!(
                sleep_ms(sec),
                ms,
                "the {sec} s llSleep did not recover its integer"
            );
        }
    }

    /// The posted `dataserver` event reaches its handler with both of its
    /// arguments (Q375): the query key as the engine's compact key — the
    /// script's `(string)` renders it back to its canonical text — and the
    /// answer's text, as the pin's fan-out posts them (`PhloxEngine.cs`
    /// 2137-2163: the event's arguments are the queryId and the data).
    #[test]
    fn a_posted_dataserver_event_reaches_its_handler() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSay(0, \"entered\"); }\
            dataserver(key query_id, string data) {\
                llSay(0, (string)query_id + \"|\" + data);\
            }\
        }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(248),
                asset(248),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished);
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        thread
            .post_dataserver(
                item(248),
                DataserverPost {
                    other_script: false,
                    // The key renders as the canonical text below: fourteen
                    // zero bytes and 03 75, the tail of the test's UUID.
                    key: {
                        let mut key = [0u8; 16];
                        key[14] = 0x03;
                        key[15] = 0x75;
                        key
                    },
                    data: b"line one".to_vec(),
                },
            )
            .unwrap();
        // The start's say already left the channel, so this collects the
        // handler's alone.
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(0, b"00000000-0000-0000-0000-000000000375|line one")],
            "the posted event did not reach its handler with its arguments"
        );
        assert_quiet(&notes);
        let state = thread
            .session_state(item(248))
            .unwrap()
            .expect("the session is held");
        assert!(
            state.queue.is_empty(),
            "the delivered event stayed in the posted queue"
        );
        assert_eq!(state.runstate, RunState::Waiting);
        thread.stop().unwrap();
    }

    /// A dataserver post to an item the thread does not hold is dropped,
    /// not refused: the pin's fan-out posts through `PostScriptEvent`,
    /// which answers false when the item is not registered and the fan-out
    /// moves on (`PhloxEngine.cs` 2155-2163 at Pin10), so a script removed
    /// between the fetch answer and the post loses the event with no
    /// readout (Q375).
    #[test]
    fn a_dataserver_post_to_a_gone_item_is_dropped() {
        let mut thread = ScriptThread::start().unwrap();
        thread
            .post_dataserver(
                item(249),
                DataserverPost {
                    other_script: true,
                    key: [0x71; 16],
                    data: b"answer".to_vec(),
                },
            )
            .unwrap();
        // The drop is silent: no session was made, and the thread still
        // serves the next command.
        assert!(thread.region_state(item(249)).unwrap().is_none());
        thread
            .region_start(
                item(249),
                asset(249),
                REGION_START_ENTRY_ONLY,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(thread.region_state(item(249)).unwrap().is_some());
        thread.stop().unwrap();
    }

    /// A dataserver post the current state has no handler for is dropped,
    /// not run, and the queue moves on the outcome (Q375): the pin's
    /// delivery drops an event `FindEventHandler` finds no handler for
    /// (`PhloxExecutionScheduler.cs` 1811), as the drive's head branch
    /// does for the new kind.
    #[test]
    fn a_dataserver_post_without_a_handler_is_dropped() {
        let mut thread = ScriptThread::start().unwrap();
        // The state has no dataserver handler: nothing answers the post.
        let source = b"default { state_entry() { llSay(0, \"entered\"); } }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(250),
                asset(250),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished);
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        // The start's own trace may ride in between; the channel holds
        // nothing else once the start settles.
        while let Ok(note) = notes.try_recv() {
            assert!(
                matches!(note, RegionNote::Ran(_)),
                "the start handed over {note:?}"
            );
        }
        // The posted event joins the queue and makes the session runnable;
        // the scheduler drives it before the next command, so the read-back
        // below is the post-drop state.
        thread
            .post_dataserver(
                item(250),
                DataserverPost {
                    other_script: false,
                    key: [0x71; 16],
                    data: b"answer".to_vec(),
                },
            )
            .unwrap();
        let state = thread
            .session_state(item(250))
            .unwrap()
            .expect("the session is held");
        assert!(
            state.queue.is_empty(),
            "the dropped event stayed in the posted queue"
        );
        assert_eq!(state.runstate, RunState::Waiting);
        if let Ok(note) = notes.try_recv() {
            panic!("the dropped event handed a note over: {note:?}");
        }
        thread.stop().unwrap();
    }

    /// The fetch-failure shout reaches the session's sink (Q375): the pin
    /// runs `ShoutError` on the thread pool's own thread — on DEBUG_CHANNEL,
    /// with no pause and no event (`LSLSystemAPI.cs` 426, 437, through 658-663)
    /// — and the session hears it through the same sink its calls' says ride.
    /// The note is the say itself: the debug channel and the exact text, and
    /// nothing the shout queues or sleeps.
    #[test]
    fn a_posted_shout_reaches_its_session_sink() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default { state_entry() { llSay(0, \"entered\"); } }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(251),
                asset(251),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished);
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"entered")]);
        thread
            .post_shout(
                item(251),
                "Script error: Notecard 'card' could not be found.".to_owned(),
            )
            .unwrap();
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(
                DEBUG_CHANNEL,
                b"Script error: Notecard 'card' could not be found."
            )],
            "the shout did not reach the session's sink on the debug channel"
        );
        assert_quiet(&notes);
        let state = thread
            .session_state(item(251))
            .unwrap()
            .expect("the session is held");
        assert!(
            state.queue.is_empty(),
            "the shout queued an event: {:?}",
            state.queue
        );
        assert_eq!(
            state.runstate,
            RunState::Waiting,
            "the shout left the session asleep or runnable"
        );
        thread.stop().unwrap();
    }

    /// A shout posted to an item the thread does not hold is dropped, not
    /// refused (Q375): the session's fetch died with the script, and the
    /// pin's shout — which names only the card — has nowhere to land either.
    /// The drop is silent and the thread still serves the next command.
    #[test]
    fn a_posted_shout_to_a_gone_item_is_dropped() {
        let mut thread = ScriptThread::start().unwrap();
        thread
            .post_shout(
                item(252),
                "Script error: Notecard 'card' could not be found.".to_owned(),
            )
            .unwrap();
        assert!(thread.region_state(item(252)).unwrap().is_none());
        thread
            .region_start(
                item(252),
                asset(252),
                REGION_START_ENTRY_ONLY,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(thread.region_state(item(252)).unwrap().is_some());
        thread.stop().unwrap();
    }

    /// The started instance stays held by item id after its start
    /// finishes, as the pin keeps the interpreter in `m_AllScripts`
    /// (PhloxExecutionScheduler.cs:372). A second fresh start of the same
    /// item is refused: the pin registers one interpreter per item id.
    #[test]
    fn a_region_start_keeps_the_instance_by_item_id() {
        let mut thread = ScriptThread::start().unwrap();
        thread
            .region_start(
                item(8),
                asset(8),
                REGION_START_ENTRY_ONLY,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        let kept = thread.region_state(item(8)).unwrap();
        assert!(kept.is_some(), "the started script stays held");
        assert!(kept.unwrap().finished);
        let again = thread.region_start(
            item(8),
            asset(8),
            REGION_START_ENTRY_ONLY,
            executor::CHANGED_REGION_START,
            true,
            none(),
            test_routing(),
            None,
        );
        assert!(matches!(again, Err(ScheduleError::Engine(_))), "{again:?}");
        // The held session survived the refused second start.
        assert!(thread.region_state(item(8)).unwrap().is_some());
        thread.stop().unwrap();
    }

    /// A state change in `state_entry` drops the posted `changed` and runs
    /// the new state's `state_entry`, as the pin's `OnStateChange` does
    /// (PhloxExecutionScheduler.cs:3082-3113: drop the pending events,
    /// post the new state's entry). The engine's `nextState()` resets the
    /// pending events to the new state's `state_entry` alone
    /// (slua Script.cpp nextState).
    #[test]
    fn a_state_change_drops_the_posted_changed_and_runs_the_new_state() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSay(0, \"first\"); state second; }\
            changed(integer change) { llSay(1, (string)change); }\
        }\
        state second {\
            state_entry() { llSay(0, \"second-entry\"); }\
            changed(integer change) { llSay(1, (string)change); }\
        }";
        let start = thread
            .region_start(
                item(9),
                asset(9),
                source,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.ran_state_entry);
        assert!(
            !start.ran_changed,
            "the state change dropped the posted changed"
        );
        assert_eq!(
            start.says,
            vec![
                HostSay {
                    channel: 0,
                    message: b"first".to_vec(),
                },
                HostSay {
                    channel: 0,
                    message: b"second-entry".to_vec(),
                },
            ],
            "the new state's entry ran and the changed never did"
        );
        assert!(start.finished);
        thread.stop().unwrap();
    }

    /// A sleep the start leaves parks the session on the thread's own sleep
    /// heap instead of resuming it, as the pin schedules sleeping scripts
    /// (PhloxExecutionScheduler.cs:1564 CheckSleepingScripts). The thread's
    /// scheduler loop drives the parked session to its end with no further
    /// call, and every say reaches the sink once.
    #[test]
    fn a_sleep_parks_the_start_and_the_scheduler_drives_it() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSay(0, \"a\"); llSleep(0.01); llSay(0, \"b\"); }\
        }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(10),
                asset(10),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert_eq!(start.says, vec![say(0, b"a")]);
        assert!(!start.finished, "the sleep parks the start");
        assert!(
            start.sleep > 0.009 && start.sleep <= 0.011,
            "{}",
            start.sleep
        );
        assert_eq!(collect_says(&notes, 2), vec![say(0, b"a"), say(0, b"b")]);
        let driven = wait_finished(&thread, item(10));
        assert_eq!(driven.sleep, 0.0);
        assert_eq!(driven.says, vec![say(0, b"b")], "the resumed drive's says");
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A `changed` handler that sleeps runs once: the resume finishes the
    /// handler the posted `changed` started and consumes that post, so the
    /// pin's order (`entry`, `a`, `b`) is the whole of it.
    #[test]
    fn a_sleeping_changed_handler_runs_once() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSay(0, \"entry\"); }\
            changed(integer change) { llSay(0, \"a\"); llSleep(0.01); llSay(0, \"b\"); }\
        }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(13),
                asset(13),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.ran_state_entry);
        assert!(!start.ran_changed, "the changed handler is asleep");
        assert_eq!(
            collect_says(&notes, 3),
            vec![say(0, b"entry"), say(0, b"a"), say(0, b"b")]
        );
        let driven = wait_finished(&thread, item(13));
        assert!(driven.ran_changed);
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A start whose first drive ends at the slice cap, with no sleep, goes
    /// on the thread's own run queue and the scheduler loop drives it to its
    /// end with no further call.
    #[test]
    fn a_long_start_is_driven_to_its_end_by_the_scheduler() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { integer i; integer n; for (i = 0; i < 10000000; i++) { n += i; } llSay(0, \"done\"); }\
            changed(integer change) { llSay(1, (string)change); }\
        }";
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(14),
                asset(14),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        // The slice cap stopped the first drive. A loaded host can also make
        // a window overrun three times its quanta, and the engine then adds
        // a punishment sleep (slua Script.cpp tryYield); either way the
        // start is not finished and the scheduler loop must finish it.
        assert!(!start.finished, "the first drive did not finish the start");
        assert!(start.says.is_empty());
        assert_eq!(
            collect_says(&notes, 2),
            vec![say(0, b"done"), say(1, b"1024")]
        );
        let driven = wait_finished(&thread, item(14));
        assert!(driven.ran_state_entry);
        assert!(driven.ran_changed);
        assert_quiet(&notes);
        // A drive that stopped at the slice cap left the delay readout.
        assert!(
            ferroan_diag::metrics().contains("script.region-start-slices"),
            "the slice cap left no readout"
        );
        thread.stop().unwrap();
    }

    /// The frozen reading the capped-drain test holds. Nonzero, as the
    /// recording's harness freezes at its own t0.
    const PUMP_T0: u64 = 5_000;

    /// A start that never runs to its end keeps the frozen drain runnable, so
    /// the drain stops at [`REGION_PUMP_PASSES`] and reports the cap instead of
    /// spinning the script thread inside one command; the session stays held
    /// and unfinished, and the thread's own passes go on driving it.
    ///
    /// The script's start never finishes: every state's `state_entry` asks for
    /// another state, so a state change is still pending when each drive's
    /// slices run out and the session goes back on the run queue. An endless
    /// loop holds the session the same way, but since Q630a it costs the host
    /// only the interpreter work of the slice budget: the work clock advances
    /// on safepoint reads, so a window overrun breaks the handler at the
    /// first safepoint past the window — the engine's own yield — and the
    /// slowness punishment's three-times charge (slua `Script.cpp` `tryYield`)
    /// is one no ordinary script draws under a read-stepped clock. The state
    /// ping-pong's handlers are tiny, so every pass stays cheap on any host.
    #[test]
    fn a_frozen_drain_stops_at_the_pass_cap() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { state ping; }\
        }\
        state ping {\
            state_entry() { state pong; }\
        }\
        state pong {\
            state_entry() { state ping; }\
        }";
        let (sink, notes) = channel_sink();
        thread.set_region_clock(Some(PUMP_T0)).unwrap();
        let start = thread
            .region_start(
                item(241),
                asset(241),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(
            !start.finished,
            "the first drive finished a start that never ends"
        );
        let report = thread.set_region_clock(Some(PUMP_T0)).unwrap();
        assert!(
            report.capped,
            "the drain stopped after {} passes with the session still runnable",
            report.passes
        );
        assert_eq!(
            report.passes, REGION_PUMP_PASSES,
            "the drain did not stop at the bound"
        );
        // The bound's readout: a capped drain always leaves one.
        assert!(
            ferroan_diag::metrics().contains("script.region-pump-passes"),
            "the capped drain left no readout"
        );
        // Nothing was lost by stopping: the session is still held — a fault
        // or a kill would have taken it out of the map — and its start is
        // still unfinished, so the thread's own passes carry on with it.
        let state = thread
            .region_state(item(241))
            .unwrap()
            .expect("the session is held");
        assert!(!state.finished, "the capped drain finished the start");
        thread.stop().unwrap();
        assert_quiet(&notes);
    }

    /// A pass is not a unit of work: it drives every runnable session once,
    /// so the pass bound alone scales with the sessions the drain faces — at
    /// [`REGION_HELD`] busy ones, 256 passes are 16,384 drives, minutes of
    /// the script thread inside one `set_region_clock` command with
    /// `region_start`, `post_listen`, `derez` and `stop` queued behind it.
    /// [`REGION_PUMP_DRIVES`] is the work half of the bound, and this pins
    /// its boundary: four never-ending sessions reach it at about a quarter of
    /// the pass cap, so the drain that stopped is the one bounded by work and
    /// the readout names it.
    ///
    /// Every session staying runnable is what made the pass count exact, and
    /// the count is no longer asserted. Each drive of each leaves its start
    /// unfinished, so each goes back on the run queue and a pass runs four
    /// drives; but a session the engine parked (a window that overran three
    /// times its quanta, slua `Script.cpp` `tryYield`) leaves the run queue
    /// partway and makes the passes uneven, which has been observed once — 137
    /// passes against 128 expected, 4 × 101 + 3 × 36 = 512 drives, one session
    /// short for 36 of them. The script's windows are open for microseconds, as
    /// in the pass-cap test above, so this is rare rather than impossible, and
    /// rare is enough to turn a required check into a load-sensitive one. What
    /// the assertion below holds to is the half the engine cannot take away: no
    /// pass drives more sessions than there are. The exact count is recorded
    /// here rather than asserted, and the two bounds that stopped the drain are
    /// the ones asserted.
    #[test]
    fn a_frozen_drain_stops_at_the_drive_cap() {
        const SESSIONS: u128 = 4;
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { state ping; }\
        }\
        state ping {\
            state_entry() { state pong; }\
        }\
        state pong {\
            state_entry() { state ping; }\
        }";
        let (tx, notes) = mpsc::channel::<RegionNote>();
        thread.set_region_clock(Some(PUMP_T0)).unwrap();
        for id in 0..SESSIONS {
            let sender = tx.clone();
            let sink: RegionSink = Box::new(move |note| {
                let _ = sender.send(note);
            });
            let start = thread
                .region_start(
                    item(250 + id),
                    asset(250 + id),
                    source,
                    executor::CHANGED_REGION_START,
                    true,
                    sink,
                    test_routing(),
                    None,
                )
                .unwrap();
            assert!(
                !start.finished,
                "the first drive finished a start that never ends"
            );
        }
        let report = thread.set_region_clock(Some(PUMP_T0)).unwrap();
        assert!(
            report.capped,
            "the drain ran {} passes and {} drives with sessions still runnable",
            report.passes, report.drives
        );
        assert_eq!(
            report.drives, REGION_PUMP_DRIVES,
            "the drain did not stop at the work bound"
        );
        // Bounded, not pinned: a pass drives every *runnable* session once, so
        // no pass can drive more than `SESSIONS` of them and `drives` cannot
        // exceed `passes * SESSIONS`. The equality this replaces also assumed
        // the converse — that every pass drives all four — and the engine can
        // take that away by parking a session, which is why the doc above names
        // the observed 137. The average the two bounds beside it leave is still
        // four drives per pass while the sessions stay runnable, and no fewer
        // than two across the whole cap, since 512 drives inside a 256-pass cap
        // cannot be fewer.
        let budget = report.passes.saturating_mul(SESSIONS as u64);
        assert!(
            report.drives <= budget,
            "the drain ran {} passes for {} drives, over the budget of {} at {} \
             sessions per pass",
            report.passes,
            report.drives,
            budget,
            SESSIONS
        );
        assert!(
            report.passes < REGION_PUMP_PASSES,
            "the pass bound stopped this drain, not the work bound"
        );
        // The bound's readout: a capped drain always leaves one.
        assert!(
            ferroan_diag::metrics().contains("script.region-pump-drives"),
            "the capped drain left no readout"
        );
        // Nothing was lost by stopping: every session is still held, and a
        // fault or a kill would have taken it out of the map.
        for id in 0..SESSIONS {
            let state = thread
                .region_state(item(250 + id))
                .unwrap()
                .expect("the session is held");
            assert!(!state.finished, "the capped drain finished a start");
        }
        thread.stop().unwrap();
        assert_quiet(&notes);
    }

    /// The most common timer script: `state_entry` arms the timer, and the
    /// pin arms it inside the call — `llSetTimerEvent` reaches `SetTimer`
    /// on every invocation (`LSLSystemAPI.cs` 2802-2819,
    /// `PhloxExecutionScheduler.cs` 1231-1256). The region start applies
    /// the first drive's request itself: the next drive's `begin_drive`
    /// clears the recorded request in the shim, so a start that lost it
    /// would never tick (P4.6's review fix).
    #[test]
    fn a_timer_armed_in_state_entry_fires() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSetTimerEvent(1.0); }\
            timer() { llSay(0, \"tick\"); }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        let start = thread
            .region_start(
                item(242),
                asset(242),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.ran_state_entry);
        assert_eq!(start.timer_request, Some(1.0));
        assert!(start.finished);
        // The start armed the timer at its own clock reading: the applied
        // interval, the handle, the armed-at reading and the heap's wake.
        let state = thread
            .session_state(item(242))
            .unwrap()
            .expect("the session is held");
        assert_eq!(state.interval_ms, 1000);
        assert_eq!(state.handles, 1);
        assert_eq!(state.armed_at, Some(t0));
        assert_eq!(state.wake, Some(t0 + 1000));
        // The fire: the frozen clock past the wake delivers the timer
        // event, the handler says, and the delivery re-arms at its reading.
        thread.set_region_clock(Some(t0 + 1000)).unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"tick")]);
        let state = thread
            .session_state(item(242))
            .unwrap()
            .expect("the session is held");
        assert_eq!(state.handles, 1);
        assert_eq!(state.armed_at, Some(t0 + 1000));
        assert_eq!(state.wake, Some(t0 + 2000));
        // The re-armed timer ticks again at its next wake: the fire
        // consumed the handle and the wake, and the delivery re-armed at
        // its own reading.
        thread.set_region_clock(Some(t0 + 2000)).unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"tick")]);
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// `StartAfterStop`'s sleeping arm (`PhloxExecutionScheduler.cs`
    /// 2121-2124): a script the owner stops mid-`llSleep` and starts again
    /// waits out the rest of that sleep at the absolute wake it already had,
    /// and does not go back on the run queue. The stop's
    /// `UnregisterFromNotifications` (3247-3271) takes the standard-sleep
    /// handle off the heap and leaves `st.NextWakeup` alone, and the start
    /// re-tracks that value with `TrackSleep` (3424-3435).
    ///
    /// Each of the three assertions below fails on an implementation that
    /// drops the rest: without it the start enqueues, the next drive's
    /// `region_continue` zeroes the engine's sleep on the premise that the
    /// host served it, and the rest of the sleep is finished at once, so
    /// "b" arrives with the start instead of 30 ms after it.
    #[test]
    fn a_start_after_a_stop_waits_out_the_rest_of_the_sleep() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSay(0, \"a\"); llSleep(0.05); llSay(0, \"b\"); }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread
            .region_start(
                item(260),
                asset(260),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        // The start said "a" and parked in the 50 ms sleep the host armed at
        // its own clock reading.
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"a")]);
        assert_quiet(&notes);
        let state = thread
            .session_state(item(260))
            .unwrap()
            .expect("the session is held");
        assert_eq!(state.runstate, RunState::Sleeping);
        assert_eq!(state.wake, Some(t0 + 50));

        // The clock moves 10 ms into the sleep before the owner's stop is
        // asked for: `ChangeEnabledStatus` (774-783) only records the
        // request, and the pass that applies it reads the clock then. After
        // it the session is off both lists.
        thread.set_region_clock(Some(t0 + 10)).unwrap();
        assert!(thread.region_set_enabled(item(260), false).unwrap());
        thread.set_region_clock(Some(t0 + 10)).unwrap();
        let state = thread
            .session_state(item(260))
            .unwrap()
            .expect("the session is held");
        assert_eq!(state.runstate, RunState::Waiting);
        assert_eq!(state.wake, None);

        // The owner starts it again at 20 ms. The rest of the sleep comes
        // back at the deadline the stop kept, and the session is not queued.
        assert!(thread.region_set_enabled(item(260), true).unwrap());
        thread.set_region_clock(Some(t0 + 20)).unwrap();
        let state = thread
            .session_state(item(260))
            .unwrap()
            .expect("the session is held");
        assert_eq!(state.runstate, RunState::Sleeping);
        assert_eq!(state.wake, Some(t0 + 50));
        assert_quiet(&notes);

        // 40 ms in, still not due.
        thread.set_region_clock(Some(t0 + 40)).unwrap();
        assert_quiet(&notes);

        // The sleep's own deadline says it.
        thread.set_region_clock(Some(t0 + 60)).unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"b")]);
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// `StartAfterStop`'s timer arm (2110-2114) with
    /// `ResumeTimerWithTimeLeft` (3009-3017): a script the owner stops with
    /// a timer armed comes back with the time that timer had left, and
    /// `TimerLastScheduledOn` moves back as if the timer had been scheduled
    /// that long ago, so the phase survives the pause.
    /// `ApplyEnableDisable` 2066-2068 keeps the figure — `TimerTimeLeft`
    /// (2087-2094) — and `UnregisterFromNotifications` takes the handle off
    /// the heap with the rest.
    ///
    /// The last two assertions fail on an implementation that keeps no time
    /// left: `interval_ms` survives the disarm and nothing re-arms it, so the
    /// handle stays at 0 and the timer is silent until the script calls
    /// `llSetTimerEvent` again. The `armed_at` assertion is the pin's own
    /// point in moving the mark back — Halcyon left it at the old value,
    /// which counts the first pause again on a second one (3005-3008).
    #[test]
    fn a_start_after_a_stop_brings_the_timer_back_with_its_time_left() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSetTimerEvent(1.0); }\
            timer() { llSay(0, \"tick\"); }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread
            .region_start(
                item(261),
                asset(261),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert_quiet(&notes);
        let state = thread
            .session_state(item(261))
            .unwrap()
            .expect("the session is held");
        assert_eq!(state.handles, 1);
        assert_eq!(state.armed_at, Some(t0));
        assert_eq!(state.wake, Some(t0 + 1000));

        // The clock moves 400 ms in before the owner's stop is asked for, so
        // the pass that applies it reads that reading and `TimerTimeLeft`
        // (2093) takes its `now` off the same clock: the timer had 600 ms
        // left, and the interval survives the disarm.
        thread.set_region_clock(Some(t0 + 400)).unwrap();
        assert!(thread.region_set_enabled(item(261), false).unwrap());
        thread.set_region_clock(Some(t0 + 400)).unwrap();
        let state = thread
            .session_state(item(261))
            .unwrap()
            .expect("the session is held");
        assert_eq!(state.interval_ms, 1000);
        assert_eq!(state.handles, 0);
        assert_eq!(state.armed_at, None);
        assert_eq!(state.wake, None);

        // The owner starts it again at the same reading: the timer comes back
        // with its 600 ms, at the wake it would have fired at anyway, and the
        // mark is moved back by the 400 ms the stop took.
        assert!(thread.region_set_enabled(item(261), true).unwrap());
        thread.set_region_clock(Some(t0 + 400)).unwrap();
        let state = thread
            .session_state(item(261))
            .unwrap()
            .expect("the session is held");
        assert_eq!(state.handles, 1);
        assert_eq!(state.wake, Some(t0 + 1000));
        assert_eq!(state.armed_at, Some(t0));

        // The phase is the pin's: the timer fires at its original wake.
        thread.set_region_clock(Some(t0 + 1000)).unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"tick")]);
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// `ApplyEnableDisable`'s last act — `script.SetScriptEventFlags()`
    /// (`PhloxExecutionScheduler.cs` 2074) — which Q859's review FIX 2 gives a
    /// door: the subscription word the frame's grab path reads moves with the
    /// owner's checkbox in **both** directions, and a stop takes it to zero
    /// rather than leaving the last drive's word standing.
    ///
    /// The word is the one `Scene::holds_anytouch`
    /// (`crates/ferroan-scene/src/frame/scene_grab.rs` 881–889) ORs over a
    /// group's items and tests against [`SharedRuntime::ANYTOUCH`], and the
    /// gate it stands behind is `GrabMovement`'s
    /// (`SceneObjectGroup.cs` 4929–4934): a group whose scripts subscribe the
    /// touch trio is refused the hand. Without the publication on the stop, a
    /// script the owner stopped kept holding its object still — the drag went
    /// on being refused on the strength of a subscription the owner had turned
    /// off — and the same word came back on the start, so the two halves are
    /// measured together here.
    ///
    /// The three assertions fail on an implementation that publishes only at
    /// the drive's start: the stop takes the session off the run queue, so no
    /// drive runs for it and the word the start's drive published is the word
    /// the frame goes on reading.
    #[test]
    fn a_stop_clears_the_published_subscription_and_a_start_restores_it() {
        let mut thread = ScriptThread::start().unwrap();
        // All three of the trio, so the declared word is `ANYTOUCH` exactly and
        // the compare below is an equality and not a subset. `touch_start`
        // alone would answer `ANYTOUCH` at the frame's test and no more, which
        // would let a mask that lost `touch` pass.
        let source = b"default {\
            touch_start(integer n) { llSay(0, \"start\"); }\
            touch(integer n) { llSay(0, \"touch\"); }\
            touch_end(integer n) { llSay(0, \"end\"); }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread
            .region_start(
                item(285),
                asset(285),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        let held = [item(285)];
        assert_eq!(
            runtime.subscription_mask(&held),
            SharedRuntime::ANYTOUCH,
            "the region start published no touch subscription for a script declaring the trio"
        );
        assert_quiet(&notes);

        // The owner's stop. `ProcessEnableDisable` runs before the pass's
        // timeslices (1363), so the publication lands here and the drive guard
        // at [`drive_held`] 3754 takes nothing after it.
        assert!(thread.region_set_enabled(item(285), false).unwrap());
        thread.set_region_clock(Some(t0)).unwrap();
        assert_eq!(
            runtime.subscription_mask(&held),
            0,
            "a stopped script kept the subscription its last drive published"
        );
        assert_quiet(&notes);

        // And the owner's start puts the word back, without waiting on a drive:
        // 2074 runs on the way in as well as on the way out.
        assert!(thread.region_set_enabled(item(285), true).unwrap());
        thread.set_region_clock(Some(t0)).unwrap();
        assert_eq!(
            runtime.subscription_mask(&held),
            SharedRuntime::ANYTOUCH,
            "a started script published no touch subscription"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A parcel-paused session stays paused for its lifetime: the scheduler
    /// never drives it, so nothing it queued runs and nothing reaches the
    /// sink, as the pin keeps the parcel flag on the script and removes it
    /// from the run queue (`PhloxExecutionScheduler.cs` 2782).
    #[test]
    fn a_paused_start_is_never_driven() {
        let mut thread = ScriptThread::start().unwrap();
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(15),
                asset(15),
                REGION_START_BOTH,
                executor::CHANGED_REGION_START,
                false,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.paused);
        // Another session that runs and sleeps keeps the scheduler loop
        // going past the paused one.
        let busy = b"default { state_entry() { llSleep(0.02); llSay(0, \"busy\"); } }";
        let (busy_sink, busy_notes) = channel_sink();
        thread
            .region_start(
                item(16),
                asset(16),
                busy,
                executor::CHANGED_REGION_START,
                true,
                busy_sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert_eq!(collect_says(&busy_notes, 1), vec![say(0, b"busy")]);
        std::thread::sleep(Duration::from_millis(50));
        assert_quiet(&notes);
        let kept = thread.region_state(item(15)).unwrap().unwrap();
        assert!(kept.paused);
        assert!(!kept.ran_state_entry);
        assert!(!kept.ran_changed);
        assert!(kept.says.is_empty());
        thread.stop().unwrap();
    }

    /// A parcel-paused start folds no execution time. The pin's slice that
    /// never ran carries none, so the start's fold is guarded by the run flag
    /// exactly as the pin's slice-end write is guarded by `!terminated`
    /// (`PhloxExecutionScheduler.cs` 1467-1471, which Q772's three fold sites
    /// mirror): a paused start compiled and queued, ran nothing, and what it
    /// spent is not a completed slice's. The item still holds its mark — the
    /// session is held paused, not refused — so the totals answer it with
    /// `running` 1 and `time_s` exactly 0, and the running sibling beside it
    /// is the control that makes that zero mean something: the same reading on
    /// an item whose drive did run is positive, so the zero is the guard's and
    /// not a mark nobody reads or a fold that lands on zero whatever runs.
    #[test]
    fn a_parcel_paused_start_folds_no_execution_time() {
        let mut thread = ScriptThread::start().unwrap();
        let paused = item(772);
        let running = item(773);
        for (id, part, run) in [(paused, asset(772), false), (running, asset(773), true)] {
            thread
                .region_start(
                    id,
                    part,
                    REGION_START_ENTRY_ONLY,
                    executor::CHANGED_REGION_START,
                    run,
                    none(),
                    test_routing(),
                    None,
                )
                .unwrap();
        }
        // Read before the stop: it retires every mark.
        let runtime = thread.shared_runtime();
        let held = runtime.script_totals(&[paused]);
        assert_eq!(held.running, 1, "the paused item holds its mark");
        assert_eq!(
            held.time_s, 0.0,
            "a parcel-paused start ran no slice, so it folds no execution time"
        );
        let drove = runtime.script_totals(&[running]);
        assert_eq!(drove.running, 1, "the control item holds its mark too");
        assert!(
            drove.time_s > 0.0,
            "the control: a drive that ran folds its wall-clock elapsed, so the \
             zero above is the guard's and not a reading nobody takes"
        );
        thread.stop().unwrap();
    }

    /// A held continue drive folds its own elapsed, and the figure moves. The
    /// pin charges the timeslice a drive runs (`PhloxExecutionScheduler.cs`
    /// 1467-1471), so a session the scheduler wakes off its sleep heap and
    /// drives again does not read the execution time it read before the wake.
    ///
    /// The assertion is that the reading *moved*, not that it rose. The fold is
    /// `_execMs * 0.9 + ms * 0.1` (`Interpreter.cs` 143-150), which exceeds the
    /// old figure only when the new drive's elapsed is larger than it — a
    /// continue shorter than what the start had accumulated lowers it — so a
    /// direction or a magnitude would pin nothing. What the fold guarantees is
    /// inequality: `exec_ms` has no writer but [`SharedRuntime::note_drive`],
    /// so a figure that did not move is a site that folded nothing, and the
    /// two readings are equal only if the continue's elapsed happens to equal
    /// the accumulated figure to the bit.
    #[test]
    fn a_held_continue_drive_moves_the_execution_time() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(775);
        // The start's drive parks the script on the sleep heap, so the drive
        // that resumes it is a separate one the scheduler runs later — after
        // `region_start` has returned and the first reading is taken. The
        // sleep is long enough that the reading cannot race the wake.
        let source = b"default { state_entry() { llSleep(0.2); llSay(0, \"woke\"); } }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item_id,
                asset(775),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        let before = runtime.script_totals(&[item_id]).time_s;
        assert!(before > 0.0, "the start's completed drive folded");
        // The say is handed over after the drive's fold, so the reading taken
        // once it arrives carries the continue's elapsed.
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"woke")]);
        let after = runtime.script_totals(&[item_id]).time_s;
        assert_ne!(
            after.to_bits(),
            before.to_bits(),
            "the held continue drive folded its elapsed into the decaying average"
        );
        thread.stop().unwrap();
    }

    /// A delivered event's drive folds its own elapsed and moves the same
    /// reading, for the same reason: the pin runs a delivered event in a
    /// timeslice and writes the slice's stopwatch at its end
    /// (`PhloxExecutionScheduler.cs` 1467-1471), and `run_delivery` is the
    /// drive that runs it. The inequality carries the same weight as the
    /// continue's — see that test for why neither direction nor magnitude can
    /// stand in for it.
    #[test]
    fn a_delivered_event_drive_moves_the_execution_time() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(776);
        let source = b"default {\
            state_entry() { }\
            touch_start(integer count) { llSay(0, \"touched\"); }\
        }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item_id,
                asset(776),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        let before = runtime.script_totals(&[item_id]).time_s;
        assert!(before > 0.0, "the start's completed drive folded");
        // The post is the delivery's own entry: `region_post` answers after
        // `post_region_event` has run the drive, and the say the handler makes
        // is handed over after that drive's fold, so either arrival proves the
        // fold happened.
        thread
            .region_post(item_id, RegionEvent::TouchStart)
            .unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"touched")]);
        let after = runtime.script_totals(&[item_id]).time_s;
        assert_ne!(
            after.to_bits(),
            before.to_bits(),
            "the delivered event's drive folded its elapsed into the decaying average"
        );
        thread.stop().unwrap();
    }

    /// A drive the scheduler runs that faults closes the session and hands
    /// the reason to the sink once.
    #[test]
    fn a_fault_after_a_sleep_reaches_the_sink_and_closes_the_session() {
        let mut thread = ScriptThread::start().unwrap();
        let source =
            b"recurse() { recurse(); } default { state_entry() { llSleep(0.01); recurse(); } }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item(17),
                asset(17),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let note = notes.recv_timeout(NOTE_WAIT).unwrap();
        assert!(matches!(note, RegionNote::Fault(_)), "{note:?}");
        assert!(thread.region_state(item(17)).unwrap().is_none());
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A faulted drive retires the item's run-time mark with its session, so
    /// the four codes answer it as one the engine no longer holds: `running` 0
    /// and `time_s` 0, the folded elapsed gone with it (Q510's retirement, the
    /// accounting field Q772 adds to the same mark). A mark that outlived its
    /// session would make code 9 count a script the engine dropped and codes
    /// 12 and 10001 read a dead session's figures.
    ///
    /// This is also the reason the fold's `is_ok()` guards at the continue
    /// and delivery sites — and the document arm's `Err` half, which the
    /// document arm's own fault path retires the mark after — carry no
    /// assertion of their own (docs/found/Q772.md, the 15 December entry on
    /// the unobservable fold guards): a guard's whole job is to skip the
    /// fold of a drive that faulted, and the fault paths remove the mark a
    /// statement or two after the guard would have written to it. `exec_ms`
    /// has exactly one reader — [`SharedRuntime::script_totals`] — so no
    /// observation distinguishes a faulted drive that folded from one that
    /// did not, and no test can make either guard red. The folds themselves
    /// are not unobservable and are pinned:
    /// [`a_held_continue_drive_moves_the_execution_time`] and
    /// [`a_delivered_event_drive_moves_the_execution_time`] move the reading
    /// through those two sites,
    /// [`a_parcel_paused_start_folds_no_execution_time`] pins the start
    /// site's observable `run` guard, and the document arm's guards — the
    /// run flag on the fresh fallback and the Running flag on a planned
    /// document — are pinned by
    /// `a_document_start_folds_only_when_its_drive_runs` and
    /// `a_refused_document_fresh_start_folds_its_first_drive` in
    /// `tests/variables_restore.rs`. What no test can do is turn the
    /// `is_ok()` half of any of the four sites red.
    #[test]
    fn a_faulted_drive_retires_the_item_s_run_time_mark() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(774);
        // The start's drive sleeps, so the drive that faults is the resumed
        // one the scheduler runs off the sleep heap, through `close_faulted`
        // and not the start's own fault arm.
        let source =
            b"recurse() { recurse(); } default { state_entry() { llSleep(0.01); recurse(); } }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item_id,
                asset(774),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        // The start's completed drive folded before the sleep, so the mark is
        // not born empty and the zero below is the retirement's doing.
        let before = thread.shared_runtime().script_totals(&[item_id]);
        assert_eq!(
            before.running, 1,
            "the start holds its mark before the fault"
        );
        assert!(
            before.time_s > 0.0,
            "the start's completed drive folded, so the figure below is not a zero nothing wrote"
        );
        let note = notes.recv_timeout(NOTE_WAIT).unwrap();
        assert!(matches!(note, RegionNote::Fault(_)), "{note:?}");
        let after = thread.shared_runtime().script_totals(&[item_id]);
        assert_eq!(after.running, 0, "the faulted session's mark is retired");
        assert_eq!(after.time_s, 0.0, "and the elapsed it folded goes with it");
        assert!(thread.region_state(item_id).unwrap().is_none());
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A head that is not the object post clears the published array (Q494).
    /// The pin's timer, listen, remote-data and dataserver posts carry no
    /// detect data, so the running event such a drive delivers holds a posted
    /// event with an empty `DetectVars` and every `llDetected*` read answers
    /// the invalid record (`GetDetect`, `LSLSystemAPI.cs` 5196-5199). The
    /// touch's array stands from its own drive until the next head replaces
    /// it, so the pair of readings below is the whole claim: the record before
    /// the tick and nothing after it. Every other test this row adds posts
    /// object heads only, so an arm that left the last touch's records readable
    /// from `timer` would keep all of them green.
    #[test]
    fn a_non_object_head_clears_the_published_detect_array() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(777);
        let source = b"default {\
            state_entry() { llSetTimerEvent(1.0); }\
            touch_start(integer count) { llSay(0, \"touched\"); }\
            timer() { llSay(0, \"tick\"); }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread
            .region_start(
                item_id,
                asset(777),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        // The start's drive runs through `region_open` and not `drive_held`,
        // so nothing is published yet: a session that has delivered no event
        // answers the invalid record, which is the pin's `RunningEvent` before
        // its first delivery.
        assert_eq!(
            runtime.detect(SessionId::Item(item_id)),
            None,
            "the start published an array before any post"
        );
        thread
            .post_object(
                item_id,
                ObjectPost {
                    event: ObjectEvent::TouchStart,
                    grab_update: false,
                    pos: [30.25, 61.5, 44.75],
                    detect: DetectVars::one(DetectRecord {
                        key: "00000000-0000-0000-0000-000000000494".to_owned(),
                        ..DetectRecord::default()
                    }),
                },
            )
            .unwrap();
        let report = thread.set_region_clock(Some(t0)).unwrap();
        assert!(
            !report.capped,
            "the drain hit a cap after {} passes and {} drives",
            report.passes, report.drives
        );
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"touched")]);
        let touched = runtime
            .detect(SessionId::Item(item_id))
            .expect("the touch's drive published one");
        assert_eq!(touched.len(), 1, "the touch's record is not published");
        assert_eq!(
            touched.key(0),
            "00000000-0000-0000-0000-000000000494",
            "the published array is not the post's own"
        );
        // The tick: the timer's own drive, whose head carries no detect data,
        // so the array the touch published is replaced by the empty one.
        thread.set_region_clock(Some(t0 + 1000)).unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"tick")]);
        let ticked = runtime
            .detect(SessionId::Item(item_id))
            .expect("the timer's drive published one");
        assert!(
            ticked.is_empty(),
            "the timer head left the touch's {} record(s) standing",
            ticked.len()
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// The thread's own teardown retires the published array (Q494):
    /// `Command::Stop` runs `SharedRuntime::clear` before the loop breaks and
    /// before `stop` joins the thread, and the frame holds an `Arc` of this
    /// runtime after the thread is gone — so a clear that left the arrays
    /// standing would answer a touch from a session no thread drives any more.
    /// The publication before the stop is what makes the reading mean
    /// something: without it the answer would be `None` whether or not `clear`
    /// removed anything. The `forget` half of the pair, the one a faulted or
    /// derezzed session takes, is driven through its own route by
    /// [`a_faulted_drive_retires_the_item_s_run_time_mark`], which calls the
    /// same `forget` body that retires both maps.
    #[test]
    fn a_stopped_thread_retires_the_published_detect_array() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(778);
        let source = b"default {\
            state_entry() { }\
            touch_start(integer count) { llSay(0, \"touched\"); }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread
            .region_start(
                item_id,
                asset(778),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        thread
            .post_object(
                item_id,
                ObjectPost {
                    event: ObjectEvent::TouchStart,
                    grab_update: false,
                    pos: [30.25, 61.5, 44.75],
                    detect: DetectVars::one(DetectRecord {
                        key: "00000000-0000-0000-0000-000000000494".to_owned(),
                        ..DetectRecord::default()
                    }),
                },
            )
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"touched")]);
        let runtime = thread.shared_runtime();
        assert_eq!(
            runtime
                .detect(SessionId::Item(item_id))
                .expect("the touch's drive published one")
                .len(),
            1,
            "the touch's record is published before the stop"
        );
        thread.stop().unwrap();
        assert_eq!(
            runtime.detect(SessionId::Item(item_id)),
            None,
            "the stopped thread left the session's records standing"
        );
        assert_quiet(&notes);
    }

    /// A drive with no head in hand leaves the previous array standing
    /// (Q494). The pin sets `RunningEvent` when a handler starts and clears
    /// it nowhere but a reset and a restore, so a script that parks inside a
    /// touch handler and is resumed off the sleep heap still reads the event
    /// it parked on — `GetDetect` reads `RunningEvent?.DetectVars`
    /// (`LSLSystemAPI.cs` 5196-5199) and nothing between the park and the
    /// resume replaces the event. The touch's record is therefore still what
    /// the session answers after the resume drive runs, and an arm that
    /// published the empty array on a headless drive would lose it. Every
    /// other test this row adds reads during an object head's drive, after a
    /// non-object head, or before any publication at all, so all of them
    /// would stay green.
    #[test]
    fn a_parked_handler_keeps_the_array_its_event_published() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(779);
        let source = b"default {\
            state_entry() { }\
            touch_start(integer count) {\
                llSay(0, \"touched\");\
                llSleep(0.2);\
                llSay(0, \"woke\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread
            .region_start(
                item_id,
                asset(779),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        thread
            .post_object(
                item_id,
                ObjectPost {
                    event: ObjectEvent::TouchStart,
                    grab_update: false,
                    pos: [30.25, 61.5, 44.75],
                    detect: DetectVars::one(DetectRecord {
                        key: "00000000-0000-0000-0000-000000000494".to_owned(),
                        ..DetectRecord::default()
                    }),
                },
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        // The touch's own drive: it publishes the post's record, says, and
        // parks on the sleep with the posted queue empty behind it.
        thread.set_region_clock(Some(t0)).unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"touched")]);
        let parked = runtime
            .detect(SessionId::Item(item_id))
            .expect("the touch's drive published one");
        assert_eq!(parked.len(), 1, "the touch's record is not published");
        // The resume drive, which has no head: the queue is empty behind the
        // parked handler, so the arm publishes nothing and the record above
        // is still what the session answers.
        thread.set_region_clock(Some(t0 + 1000)).unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"woke")]);
        let resumed = runtime
            .detect(SessionId::Item(item_id))
            .expect("the resume drive published nothing and the touch's array stands");
        assert_eq!(resumed.len(), 1, "the park lost the touch's record");
        assert_eq!(
            resumed.key(0),
            "00000000-0000-0000-0000-000000000494",
            "the resume drive answered a different record"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// The batch one `on_damage` post carries: the count the handler reads and
    /// the length `llAdjustDamage`'s number is checked against
    /// (`PhloxEngine.cs` 1882, `LSLSystemAPI.cs` 20149). It writes nothing —
    /// both tests below read what the handoff decides, not the amount a write
    /// lands — and the trait is imported here rather than at the module's head
    /// because no non-test code in this file names it: `post_damage` takes the
    /// post, which carries the hook as an `Arc<dyn …>`.
    struct Batch;

    impl crate::events::DamageAdjust for Batch {
        fn len(&self) -> usize {
            1
        }

        fn adjust(&self, _index: usize, _amount: f32) {}
    }

    /// A bridge that answers nothing, installed so the drives below run under a
    /// scene-call context (Q432c). Neither test's script makes a scene call, so
    /// the answer is never read; what the bridge is for is the context itself.
    /// [`drive_context`] installs none without one — `bridge?` and `owner?` both
    /// short-circuit it — and [`crate::executor::ferroan_adjust_damage`] reads
    /// the session off that context, so a thread with no bridge answers every
    /// `llAdjustDamage` from its "no drive runs" arm and shouts whatever the
    /// handoff holds. Both tests would then be green for a reason that has
    /// nothing to do with the handoff.
    struct NoSceneCalls;

    impl SceneBridge for NoSceneCalls {
        fn call(&self, _call: crate::scene::SceneCall) -> crate::scene::SceneAnswer {
            crate::scene::SceneAnswer::Value(crate::scene::SceneValue::Void)
        }
    }

    /// A delivered sweep publishes the records it built and posts the count its
    /// event carries (Q845). The pin's `SensorSweep` hands `detected.ToArray()`
    /// to `PostScriptEvent` as the post's detect array (`SensorRepeat.cs` 246 at
    /// Pin10 `7dbaf74dd6`), `PhloxEngine.PostScriptEvent` converts it into the
    /// posted event's `DetectVars` through `ConvertDetectParams`
    /// (`PhloxEngine.cs` 1784 and 1790), and `GetDetect` reads that array
    /// afterwards (`LSLSystemAPI.cs` 5196-5199) — so the sweep's records are
    /// what the session answers from the moment the handler runs, and the one
    /// integer argument the handler reads is the array's own length
    /// (`new object[] { detected.Count }`, `SensorRepeat.cs` 245).
    ///
    /// Both halves are read, and the script says the count out loud so the
    /// argument is witnessed and not inferred: a head that carried the wrong
    /// count or no count at all would say `sensor 0` or refuse to run, and an
    /// arm that published nothing would leave the session answering the empty
    /// array the kinds without detect data publish. The records themselves are
    /// read off the runtime, where the frame's `llDetected*` handler reads them
    /// — this crate holds no scene, so the test cannot make the script read them
    /// itself, and the binding's own route is Q493's and Q510's.
    ///
    /// **The post carries two records and not one**, and that is the review's
    /// own finding rather than a preference. The captured hit carries one
    /// (`fixtures/script-oracle/sensors.txt` 23, `detects 1`, its record at 24)
    /// because the scene's second viewer stands 182 m from the prim — 87.5 east
    /// and 160 north of 12.5 40 23 at 4, against the far viewer's 100 200 23 at
    /// 6 — and the repeater's range is 20 (10 and 16), so a one-record post
    /// cannot tell the count's two candidate implementations apart: a handler
    /// argument read as the array's length and one returned as a constant `1`
    /// both say `sensor 1`, and the review round confirmed a constant at the
    /// delivery arm left every sensor test green. Two records make the count
    /// depend on the array, and both keys are the fixture's own scene's — the
    /// near viewer at 5 and the far one at 6 — with record 0 carrying the name
    /// the fixture's `detect 0` line records (24, its hex
    /// `7465737466697273746e616d6520746573746c6173746e616d65` spelling out
    /// `testfirstname testlastname`). Record 1's name is left at the default
    /// because the fixture records no name for the far viewer and inventing one
    /// would put an unsourced value where a reader would look for a source.
    #[test]
    fn a_delivered_sensor_publishes_the_records_the_sweep_built() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(845);
        let source = b"default {\
            state_entry() { }\
            sensor(integer count) {\
                llSay(0, \"sensor \" + (string)count);\
            }\
            no_sensor() {\
                llSay(0, \"no_sensor\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 8_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        // Before the start, for the reason the damage tests state: every drive
        // runs under the bridge, and the one this installs answers nothing.
        thread.set_scene_bridge(Arc::new(NoSceneCalls)).unwrap();
        thread
            .region_start(
                item_id,
                asset(845),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        // The fixture's own hit, `sensors.txt` 24: the near viewer, agent type
        // 1, at the position the line records.
        let near = DetectRecord {
            key: "00000000-0000-0000-0000-000000003333".to_owned(),
            name: "testfirstname testlastname".to_owned(),
            kind: crate::detect::DETECT_TYPE_AGENT,
            pos: [12.5, 50.0, 23.0],
            ..DetectRecord::default()
        };
        // The fixture's far viewer, `sensors.txt` 6, which the 20 m repeater at
        // 10 leaves out of the captured hit and which stands here in for the
        // second record the count has to add up to.
        let far = DetectRecord {
            key: "00000000-0000-0000-0000-000000004444".to_owned(),
            kind: crate::detect::DETECT_TYPE_AGENT,
            ..DetectRecord::default()
        };
        thread
            .post_sensor(
                item_id,
                SensorPost {
                    event: SensorEvent::Sensor,
                    detect: DetectVars::many(vec![near, far]),
                },
            )
            .unwrap();
        // The sweep's own drive: the head reaches its handler, which says the
        // count the head carries, and the records stand behind it.
        thread.set_region_clock(Some(t0)).unwrap();
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(0, b"sensor 2")],
            "the delivered sensor handler did not read the count the post carries"
        );
        let published = runtime
            .detect(SessionId::Item(item_id))
            .expect("the sweep's drive published one");
        assert_eq!(
            published.len(),
            2,
            "the sweep's {} record(s) are not what its post carried",
            published.len()
        );
        assert_eq!(
            published.key(0),
            "00000000-0000-0000-0000-000000003333",
            "the published record is not the sweep's own"
        );
        assert_eq!(
            published.key(1),
            "00000000-0000-0000-0000-000000004444",
            "the published record's second is not the sweep's own"
        );
        assert_eq!(
            published.name(0),
            "testfirstname testlastname",
            "the published record's name is not the sweep's own"
        );
        assert_eq!(
            published.pos(0),
            [12.5, 50.0, 23.0],
            "the published record's position is not the one the fixture's hit carries"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A `no_sensor` post carries no count and publishes the array it rides
    /// (Q845). The pin posts the empty argument array for this event
    /// (`SensorRepeat.cs` 208 and 239, `new object[0]`) whatever the detect array the
    /// post carries holds, and that array is empty for a scripted object's own
    /// sweep but the bot's one record when a bot scripts it (`NoSensorDetect`,
    /// 253-256). So the count is the event's and not the array's length: the
    /// handler takes no argument, and the records still publish.
    ///
    /// This is the half [`a_delivered_sensor_publishes_the_records_the_sweep_built`]
    /// cannot see, because both of its posts have a count equal to their array's
    /// length: a `count()` that read the length for both events would stay green
    /// there and answer 1 here, where the pin pushes nothing.
    ///
    /// **The bot's record's key is the nil UUID and not the scanner's**, which is
    /// the review's finding and the pin's own shape read to the end.
    /// `NoSensorDetect` (253-256) builds `new BotDetectParams { BotID = bot.UUID }`
    /// and sets nothing else, `BotDetectParams` adds one field to the shared
    /// `DetectParams` (`PhloxEngine.cs` 2472-2475), and that constructor's `Key`
    /// is `UUID.Zero` (`Helpers.cs` 103-105). `ConvertDetectParams` then copies
    /// the two independently — `Key` at 2486, `BotID` at 2507 — so at the pin a
    /// bot's miss publishes a record whose key is nil and whose bot id names the
    /// scanner, and `llDetectedKey(0)` answers the nil key. A test that put the
    /// scanner's own UUID in `key` would have made that call answer the scanner,
    /// which is the one answer the pin does not give.
    ///
    /// The scanner's identity is **deferred, not dropped**, and named here with
    /// the field that owes it: `DetectRecord` (`crates/ferroan-scripting/src/detect.rs`
    /// 243) carries sixteen fields and no bot id, which is the gap
    /// [docs/found/Q562.md](../../../docs/found/Q562.md)'s sixth bullet records
    /// for `iwDetectedBot` — the one call that reads `DetectVars[0].BotID` — and
    /// that call has no binding behind it yet
    /// (`crates/ferroan-scripting/slua-patch/ossl-builtins.txt` 88). Adding a
    /// seventeenth field to a
    /// shared detect record for a binding nothing reads, and charging it a text
    /// cap of its own under `docs/limits/`, is a row of its own; the review
    /// offered it as this one's alternative and it is declined here on that
    /// ground. What is *not* declined is the published key, which is asserted
    /// below rather than left to the length alone.
    #[test]
    fn a_no_sensor_post_carries_no_count_and_publishes_the_array_it_rides() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(846);
        let source = b"default {\
            state_entry() { }\
            sensor(integer count) {\
                llSay(0, \"sensor \" + (string)count);\
            }\
            no_sensor() {\
                llSay(0, \"no_sensor\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 9_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread.set_scene_bridge(Arc::new(NoSceneCalls)).unwrap();
        thread
            .region_start(
                item_id,
                asset(846),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        // The bot's own record, the one shape a `no_sensor` post carries that is
        // not empty: a bot scripting the sweep is the host, and `NoSensorDetect`
        // answers a one-record array for it. Its key is the nil UUID because
        // that is all `BotDetectParams { BotID = bot.UUID }` leaves the shared
        // record (`SensorRepeat.cs` 253-256 into `Helpers.cs` 103-105); the
        // scanner's own key rides the `BotID` field `DetectRecord` does not
        // carry, and the deferral is stated above.
        let bot = DetectRecord {
            key: "00000000-0000-0000-0000-000000000000".to_owned(),
            ..DetectRecord::default()
        };
        let post = SensorPost {
            event: SensorEvent::NoSensor,
            detect: DetectVars::one(bot),
        };
        // Read before the post moves the record into the queue: the count is the
        // event's and not the array's length, and the pin pushes `new object[0]`
        // for this event whatever array the post carries.
        assert_eq!(
            post.count(),
            0,
            "a no_sensor post answered a count the pin's empty object[] does not carry"
        );
        thread.post_sensor(item_id, post).unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(0, b"no_sensor")],
            "the delivered no_sensor handler did not run with no argument"
        );
        let published = runtime
            .detect(SessionId::Item(item_id))
            .expect("the sweep's drive published one");
        assert_eq!(
            published.len(),
            1,
            "the post's own detect array did not publish, so a bot's no_sensor \
             reads the empty one"
        );
        // The key is read and not only the length, because the length is the
        // same for the right record and the wrong one: a record carrying the
        // scanner's key publishes one too, and answers `llDetectedKey(0)` with
        // the scanner where the pin answers the nil UUID.
        assert_eq!(
            published.key(0),
            "00000000-0000-0000-0000-000000000000",
            "a bot's miss published a key that is not the nil UUID the pin's \
             `BotDetectParams` leaves `Key` at"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A miss the state cannot run takes no slot, so the hit behind it is not
    /// crowded out (Q845). The pin asks the question at
    /// `PhloxExecutionScheduler.cs` 1811-1813 — `FindEventHandler` null, the
    /// event discarded — and that sits *above* the depth cap at 1828, so a
    /// crowd of misses costs the pin nothing it has to remember and the hit
    /// behind them is queued and run. Ferroan asked it at the delivery point
    /// only, where the post had already taken a slot, and the review measured
    /// the consequence on a sleeping script that defined `sensor` and not
    /// `no_sensor`: 64 misses filled all [`EVENT_QUEUE_DEPTH`] slots and the
    /// hit behind them was dropped.
    ///
    /// The script sleeps, which is what makes the queue observable at all: a
    /// session the heap holds is not driven between the posts, so the 64 misses
    /// are still there when the hit arrives and the hit is the 65th post the
    /// cap would have to refuse. Under the old admission the misses queue, the
    /// hit is dropped, the sleep ends, 64 heads reach the delivery point and
    /// each is dropped there for want of a `no_sensor` handler — the script says
    /// nothing at all and [`collect_says`] fails on "only 0 says arrived".
    ///
    /// Both ends of the queue are read, not only the say: the misses' absence
    /// is the rule and the hit's presence is its cost. The hit carries the
    /// fixture's near viewer (`fixtures/script-oracle/sensors.txt` 5) as its
    /// one record, so the count the handler says is 1 and the record's key is
    /// the one the captured hit carries (24).
    #[test]
    fn a_miss_the_state_cannot_run_does_not_crowd_out_the_hit_behind_it() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(848);
        // `sensor` and no `no_sensor`: the state has no handler for the miss,
        // which is the whole of the case.
        let source = b"default {\
            state_entry() { llSay(0, \"armed\"); llSleep(5.0); }\
            sensor(integer count) {\
                llSay(0, \"sensor \" + (string)count);\
            }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 10_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread.set_scene_bridge(Arc::new(NoSceneCalls)).unwrap();
        thread
            .region_start(
                item_id,
                asset(848),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"armed")]);
        assert_quiet(&notes);
        // Asleep in the 5 s the host armed, so no drive runs between posts.
        let state = thread
            .session_state(item_id)
            .unwrap()
            .expect("the session is held");
        assert_eq!(state.runstate, RunState::Sleeping);
        assert!(
            state.queue.is_empty(),
            "the session was already carrying {} queued kind(s) before the sweep",
            state.queue.len()
        );

        // The crowd: [`EVENT_QUEUE_DEPTH`] misses, the cap exactly. A state with
        // no handler for them is not offered a slot, so the queue stays empty
        // and the 65th post below is not the one the cap would refuse.
        //
        // The crowd travels in two observed halves, because a crowd of the cap
        // is also [`COMMAND_QUEUE`] long and those are two bounds that happen to
        // hold the same number. A post reserves a command slot and the thread
        // releases it only when it dequeues the command — `release_slot` on the
        // receive side, just above the `match` — so [`EVENT_QUEUE_DEPTH`] posts
        // the thread has not reached leave no slot for the read that would
        // observe them, and the read comes back [`ScheduleError::Backlog`]
        // instead of an empty queue. That is measured, not imagined: on this
        // clean tree the burst-then-read shape failed 8 times in 20 standalone
        // release runs and once in 10 debug runs, every time at that read, and
        // the two red gate legs — release and release with overflow checks —
        // both failed on it while the debug leg passed by luck.
        //
        // A read blocks until the thread answers it, and the channel is FIFO for
        // this test's one producer, so the thread must have dequeued the whole
        // half before it answers: each half's read leaves the command queue
        // drained and the next half free to go. The halves are an artefact of
        // the second bound; what the assertions witness is the first.
        let miss = || SensorPost {
            event: SensorEvent::NoSensor,
            detect: DetectVars::empty(),
        };
        let halves = [
            EVENT_QUEUE_DEPTH / 2,
            EVENT_QUEUE_DEPTH - EVENT_QUEUE_DEPTH / 2,
        ];
        assert!(
            halves.iter().all(|count| *count < COMMAND_QUEUE),
            "a half of the crowd is not under the command queue, so the read that \
             observes it would itself be the command the backlog refuses"
        );
        let mut posted = 0;
        for (index, count) in halves.into_iter().enumerate() {
            for _ in 0..count {
                thread.post_sensor(item_id, miss()).unwrap();
            }
            posted += count;
            let state = match thread.session_state(item_id) {
                Ok(Some(state)) => state,
                Ok(None) => panic!("the session is not held after miss half {}", index + 1),
                Err(err) => panic!(
                    "the read after miss half {} came back {err}: that half took \
                     every command slot before the thread reached one",
                    index + 1
                ),
            };
            assert!(
                state.queue.is_empty(),
                "{} of the {} misses posted so far, every one of them a kind the \
                 state has no handler for, took a posted slot each, so the hit \
                 behind them is the post the depth cap refuses",
                state.queue.len(),
                posted
            );
        }

        // The hit, and the queue holding exactly it.
        thread
            .post_sensor(
                item_id,
                SensorPost {
                    event: SensorEvent::Sensor,
                    detect: DetectVars::one(DetectRecord {
                        key: "00000000-0000-0000-0000-000000003333".to_owned(),
                        kind: crate::detect::DETECT_TYPE_AGENT,
                        ..DetectRecord::default()
                    }),
                },
            )
            .unwrap();
        let state = thread
            .session_state(item_id)
            .unwrap()
            .expect("the session is held");
        assert_eq!(
            state.queue,
            vec!["SENSOR"],
            "the hit is not the one event the queue holds"
        );

        // The sleep ends and the hit is delivered: the handler says the count
        // its post carries, which is the witness that the hit was queued at all.
        thread.set_region_clock(Some(t0 + 5_000)).unwrap();
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(0, b"sensor 1")],
            "the hit behind the crowd of misses was not delivered"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A sweep that arrives while the owner has the script stopped is dropped at
    /// admission and the start does not hear it (Q845). The pin discards an
    /// outside event for a script that is not `Enabled` at
    /// `PhloxExecutionScheduler.cs` 1803 — and `Enabled` is the persisted flag
    /// conjoined with the parcel rule (`RuntimeState.cs` 347-353), which here is
    /// `general_enable` and `paused` as one conjunction — above the handler
    /// question at 1811-1813 and above the depth cap at 1828. Ferroan checked
    /// only that the item was held, and since a stop takes the session off the
    /// run queue and the sleep heap
    /// (`apply_enable_disable`'s own 2065-2068 arm) but clears no posted event,
    /// the review's measurement was a miss queued during the stop, still in the
    /// queue after it, and its handler saying "stale miss" once the owner
    /// started the script again.
    ///
    /// The queue is read while the script is stopped and again after the start,
    /// and the sink is read for nothing at all: the first is the rule and the
    /// second is what the rule buys. A termination is not part of `Enabled` and
    /// is not gated here, for the reason `Command::PostSensor`'s arm states.
    #[test]
    fn a_stop_drops_the_sweep_and_a_start_does_not_hear_it() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(849);
        let source = b"default {\
            state_entry() { llSay(0, \"armed\"); }\
            sensor(integer count) {\
                llSay(0, \"sensor\");\
            }\
            no_sensor() {\
                llSay(0, \"stale miss\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 11_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread.set_scene_bridge(Arc::new(NoSceneCalls)).unwrap();
        thread
            .region_start(
                item_id,
                asset(849),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"armed")]);
        assert_quiet(&notes);

        // The owner stops it, and the clock pass applies the request:
        // `ChangeEnabledStatus` 774-783 records it and
        // `ProcessEnableDisable` 2038-2075 turns the flag on the next pass, so
        // the flag is off only from here.
        assert!(thread.region_set_enabled(item_id, false).unwrap());
        thread.set_region_clock(Some(t0)).unwrap();

        // One miss arrives during the stop. The state has a `no_sensor`
        // handler, so this is the enabled rule alone that has to take it.
        thread
            .post_sensor(
                item_id,
                SensorPost {
                    event: SensorEvent::NoSensor,
                    detect: DetectVars::empty(),
                },
            )
            .unwrap();
        let state = thread
            .session_state(item_id)
            .unwrap()
            .expect("the session is held");
        assert!(
            state.queue.is_empty(),
            "the stopped session queued {} kind(s): a stop clears no posted \
             event, so the start would run it",
            state.queue.len()
        );

        // The owner starts it again. A start runs no `state_entry`
        // (`StartAfterStop` 2104-2135), so the only thing that could be said
        // now is the stale miss.
        assert!(thread.region_set_enabled(item_id, true).unwrap());
        thread.set_region_clock(Some(t0)).unwrap();
        assert_quiet(&notes);
        let state = thread
            .session_state(item_id)
            .unwrap()
            .expect("the session is held");
        assert!(
            state.queue.is_empty(),
            "the restarted session is carrying {} queued kind(s)",
            state.queue.len()
        );
        thread.stop().unwrap();
    }

    /// The sensor post's own bound, read where the frame's sweep will read it
    /// (Q845). [`ScriptThread::post_sensor`] refuses a post before the command
    /// queues when its detect records cross [`POST_DETECT_RECORDS`], or when one
    /// record's key, owner, group or name crosses its cap, and the refusal
    /// reports on `script.sensor-post-detect` and not on the object post's
    /// `script.object-post-detect`. The three tests above post well-formed
    /// posts, so none of them fails when the `validate_sensor_post` call leaves
    /// `post_sensor`, when a cap is lifted, or when the readout is reported
    /// under the touch's id instead of the sweep's; this one fails on each of
    /// those three.
    ///
    /// The numbers below are the published bounds and not the constants under
    /// test, for the reason the lane-answer tests state: only a literal catches
    /// a constant moving, and a constant that moves leaves
    /// `docs/limits/script.sensor-post-detect.md` publishing a number neither
    /// side enforces. The pin's own count bound sits under all of them —
    /// `SensorMaxResults`, 32 by default, `SensorRepeat.cs` 53 at Pin10
    /// `7dbaf74dd6`, the break out of the detection loop at 232-233 — and it
    /// bounds no record's text, `DetectParams.Populate` filling a key, an owner,
    /// a group and a name from the presence or part it read (`Helpers.cs`
    /// 191-253), so the four text caps are Ferroan's own and this test is the
    /// only place in the crate that reads them.
    ///
    /// The readout's route is read and not only its counter: the two ids are
    /// different counters *and* different routes in the line, so a sensor post
    /// reported under the touch's id moves neither of the sensor's two and the
    /// line names the other id. The object id's own counter is not delta-checked
    /// here because another test in this binary refuses an object post past the
    /// same shared walk while this one runs, and a delta across that race would
    /// be a flaky witness rather than a true one.
    ///
    /// The last post is at the count bound and is admitted, so a walk that
    /// refused everything would not leave the five above green; that post is the
    /// shape the frame's own sweep sends, at the pin's 32 or under.
    #[test]
    fn an_over_cap_sensor_post_is_refused_before_the_command_queues() {
        assert_eq!(POST_DETECT_RECORDS, 64);
        assert_eq!(POST_DETECT_KEY_BYTES, 64);
        assert_eq!(POST_DETECT_NAME_BYTES, 255);
        let mut thread = ScriptThread::start().unwrap();
        // Only this test drives the id, so its delta is its own without a lock,
        // the shape the chat-cut counter takes in `permissions.rs`.
        let before = limit_hits(SCRIPT_SENSOR_POST_DETECT, "refuse");
        let item_id = item(847);
        // The record count, one past the bound. This is the id's first report in
        // the process, so the ring keeps its line and the route is read off it.
        over_cap_post(
            &thread,
            item_id,
            SensorPost {
                event: SensorEvent::Sensor,
                detect: DetectVars::many(vec![DetectRecord::default(); 64 + 1]),
            },
        );
        assert!(
            ferroan_diag::render().contains(
                "limit script.sensor-post-detect hard refuse \
                 configured=64 observed=65 route=sensor-post"
            ),
            "the refused sweep left no readout naming its own id and the sweep's route"
        );
        // Each of the four text fields on its own, one byte past its cap, with
        // the other three inside theirs so the field refused is the one named.
        for over in [
            DetectRecord {
                key: "k".repeat(64 + 1),
                ..DetectRecord::default()
            },
            DetectRecord {
                owner: "o".repeat(64 + 1),
                ..DetectRecord::default()
            },
            DetectRecord {
                group: "g".repeat(64 + 1),
                ..DetectRecord::default()
            },
            DetectRecord {
                name: "n".repeat(255 + 1),
                ..DetectRecord::default()
            },
        ] {
            over_cap_post(
                &thread,
                item_id,
                SensorPost {
                    event: SensorEvent::NoSensor,
                    detect: DetectVars::one(over),
                },
            );
        }
        assert_eq!(
            limit_hits(SCRIPT_SENSOR_POST_DETECT, "refuse"),
            before + 5,
            "the five refusals did not each report on script.sensor-post-detect"
        );
        // The bound's other side: a post at the count bound and inside every
        // text cap is admitted, so the cap is `>` and not `>=`. The item holds
        // no session, so the command the post queues is dropped on the loop and
        // nothing reaches a script.
        thread
            .post_sensor(
                item_id,
                SensorPost {
                    event: SensorEvent::Sensor,
                    detect: DetectVars::many(vec![DetectRecord::default(); 64]),
                },
            )
            .expect("a post at the bound was refused");
        assert_eq!(
            limit_hits(SCRIPT_SENSOR_POST_DETECT, "refuse"),
            before + 5,
            "the post at the bound reported a refusal"
        );
        thread.stop().unwrap();
    }

    /// One post [`ScriptThread::post_sensor`] must refuse: the answer is the
    /// cap's engine error and not a queueing failure or a success, which is what
    /// separates a refused bound from a post the thread would not take.
    fn over_cap_post(thread: &ScriptThread, item: Uuid, post: SensorPost) {
        let error = thread.post_sensor(item, post).unwrap_err();
        assert!(
            matches!(error, ScheduleError::Engine(_)),
            "the sensor post's refusal is not the cap's: {error}"
        );
    }

    /// A delivery clears the damage handoff the last damage head published
    /// (Q474). The pin's `RunningEvent` is the event being run and
    /// `llAdjustDamage` shouts unless it is the `on_damage`
    /// (`LSLSystemAPI.cs` 20143-20147), so a handler started through
    /// [`run_delivery`] never reads a handoff an earlier `on_damage` head left
    /// standing: `drive_held` publishes one per posted head and nothing clears
    /// it when the handler finishes, which is the pin's own shape —
    /// `RunningEvent` is set where a handler starts and cleared nowhere but a
    /// reset and a restore (`RuntimeState.cs` 429).
    ///
    /// Both the state and what it decides are read. The handoff is the pair the
    /// refusal keys on, and the shout is what the delivered handler actually
    /// hears, in the recording's own words: `adjust-outside` in
    /// `fixtures/script-oracle/damage-health.txt` carries this same
    /// `DEBUG_CHANNEL` line before its script's own `after`. The delivery takes
    /// the immediate route because the source sets no event floor, so
    /// [`RegionDelay::holds`] is false and `post_region_event` starts the event
    /// itself rather than queueing it; a floor would reach this function through
    /// [`min_delay_wake`] and [`drain_held`] instead, with the same clear.
    #[test]
    fn a_delivered_event_clears_the_damage_handoff() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(781);
        let source = b"default {\
            state_entry() { }\
            on_damage(integer count) { }\
            touch_start(integer count) {\
                llAdjustDamage(0, 1.0);\
                llSay(0, \"after\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 6_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        // Before the start: the command's own order is what puts every drive
        // under the bridge, and the handoff is read off that context.
        thread.set_scene_bridge(Arc::new(NoSceneCalls)).unwrap();
        thread
            .region_start(
                item_id,
                asset(781),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        thread
            .post_damage(
                item_id,
                DamagePost {
                    kind: DamageEventKind::OnDamage,
                    count: 1,
                    hook: Some(Arc::new(Batch)),
                    done: None,
                },
            )
            .unwrap();
        // The damage drive. Its handler runs and finishes, and the handoff
        // stands behind it: that is the state this test is about, not a leak,
        // so the first assertion is that it is there to clear.
        thread.set_region_clock(Some(t0)).unwrap();
        assert_eq!(
            runtime
                .damage(SessionId::Item(item_id))
                .map(|handoff| handoff.kind),
            Some(DamageEventKind::OnDamage),
            "the on_damage head's drive published no handoff for the delivery \
             to clear"
        );
        // The delivery. `region_post` answers after `post_region_event` has run
        // the drive, so the says below are already in the channel here.
        thread
            .region_post(item_id, RegionEvent::TouchStart)
            .unwrap();
        assert_eq!(
            runtime
                .damage(SessionId::Item(item_id))
                .map(|handoff| handoff.kind),
            None,
            "the delivered touch left the on_damage handoff standing, so its \
             handler reads a running event the pin is not running"
        );
        assert_eq!(
            collect_says(&notes, 2),
            vec![
                say(
                    DEBUG_CHANNEL,
                    b"Script error: llAdjustDamage: only valid inside an on_damage handler",
                ),
                say(0, b"after"),
            ],
            "the delivered handler's llAdjustDamage did not take the pin's refusal"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A state change inside a drive moves the published word at the change and
    /// not at the next drive's start (Q859). The pin writes the new state's
    /// flags to the part in `StateChange` itself — `XMRInstBackend.cs` 609,
    /// `m_Part.SetScriptEvents(m_ItemID, GetStateEventFlags(stateCode))` — and
    /// the scene thread reads them back off the part's aggregate
    /// (`SceneObjectPart.cs` 5451-5465) whenever it asks, so a script that
    /// changes state and then goes idle leaves the frame on the new word. The
    /// frame's grab path reads that word, and a word one state behind decides a
    /// drag against the pin: a group whose old state declared `touch_start` and
    /// whose new one does not still holds still, and the reverse lets a drag
    /// through a group the pin refuses.
    ///
    /// Both drives that deliver a handler are measured, because they are not the
    /// same function and each publishes at its own `if drive.state_changed`. The
    /// `touch_start` parks in a sleep, so its change lands in the drive
    /// [`drive_held`] resumes; the `changed` that follows runs to its change
    /// inside the drive [`run_delivery`] starts. The words are read off
    /// [`SharedRuntime::subscription_mask`], the aggregate the frame reads, and
    /// not off the session: the gap is between what the engine holds and what
    /// the thread published.
    #[test]
    fn a_state_change_inside_a_drive_moves_the_published_word() {
        // `LSLEventBit::StateEntry`, the bit a state declaring `state_entry`
        // always carries: the engine's registry is `LSLBuiltins.h`'s
        // `LUAU_LSL_EVENTS` in file order from 1 (`state_entry` first, so bit 0)
        // and `LSLEventBit::name` is `1 << (LSLEvent::name - 1)`. `slua-patch/
        // ll-builtins.txt` appends `ll*` names and replaces no event registry,
        // so the enum's order is the runtime's — the same order
        // [`crate::events::ObjectEvent::index`] hardcodes for the touch trio.
        // The last phase's expectation is that bit and nothing else: `three`
        // declares no event handler, so its word is the entry's alone, and a
        // word still carrying the touch trio or `two`'s `changed` bit is the old
        // state's word standing.
        const STATE_ENTRY_BIT: u64 = 1;
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(783);
        // `default` declares `touch_start`, so its word carries the three touch
        // bits `session_subscription_mask` implies from `touch`. `two` declares
        // `changed` and no touch handler and `three` declares no event handler,
        // so the first change must take the touch trio out and the second must
        // take `changed` out with them and leave the entry bit standing.
        let source = b"default {\
            state_entry() { }\
            touch_start(integer count) {\
                llSleep(0.3);\
                state two;\
            }\
        }\
        state two {\
            state_entry() { llSay(0, \"two\"); }\
            changed(integer mask) {\
                if (mask == 8) { state three; }\
            }\
        }\
        state three {\
            state_entry() { llSay(0, \"three\"); }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 8_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread.set_scene_bridge(Arc::new(NoSceneCalls)).unwrap();
        thread
            .region_start(
                item_id,
                asset(783),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        assert_ne!(
            runtime.subscription_mask(&[item_id]) & SharedRuntime::ANYTOUCH,
            0,
            "the region start published no touch word, or this proves nothing"
        );

        // The touch parks: the handler sleeps before it changes state, so the
        // drive that delivered it reports no change and the word stands.
        thread
            .region_post(item_id, RegionEvent::TouchStart)
            .unwrap();
        assert_ne!(
            runtime.subscription_mask(&[item_id]) & SharedRuntime::ANYTOUCH,
            0,
            "a drive that changed no state moved the word"
        );

        // The sleep is served and the scheduler resumes the handler, whose next
        // statement changes state: the word must follow it in that drive.
        thread.set_region_clock(Some(t0 + 400)).unwrap();
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(0, b"two")],
            "the resumed handler did not reach the new state's entry"
        );
        assert_eq!(
            runtime.subscription_mask(&[item_id]) & SharedRuntime::ANYTOUCH,
            0,
            "a state change inside drive_held's drive left the old word standing"
        );

        // The same fact on the drive `region_post` starts itself.
        thread
            .region_post(item_id, RegionEvent::Changed(8))
            .unwrap();
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(0, b"three")],
            "the delivered handler did not change state"
        );
        assert_eq!(
            runtime.subscription_mask(&[item_id]),
            STATE_ENTRY_BIT,
            "a state change inside run_delivery's drive left the old word standing"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A resumed handler keeps the handoff the head that started it published
    /// (Q474), which is the other half of the same fact
    /// [`a_parked_handler_keeps_the_array_its_event_published`] states for the
    /// detect array: the pin's `RunningEvent` is still the parked event's when
    /// the sleep serves, because `CheckSleepingScripts` puts the script back on
    /// the run queue with `RunningEvent` untouched
    /// (`PhloxExecutionScheduler.cs` 1588-1589 at Pin10) and `DoEvent` sets it
    /// only at the next handler's start (`RuntimeState.cs` 468).
    ///
    /// This is the witness for leaving [`drive_held`] alone. The clear the
    /// self-review asked for went into [`run_delivery`] and not into
    /// `drive_held`'s head match: publishing `None` unconditionally there would
    /// drop the handoff out from under a parked `on_damage` handler, and its
    /// second `llAdjustDamage` — still inside the running event the pin is
    /// running — would shout where the pin answers. Both halves are read: the
    /// handoff still standing after the resume, and the handler's own words,
    /// which carry no refusal.
    #[test]
    fn a_parked_damage_handler_keeps_the_handoff_its_head_published() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(782);
        let source = b"default {\
            state_entry() { }\
            on_damage(integer count) {\
                llAdjustDamage(0, 1.0);\
                llSleep(0.2);\
                llAdjustDamage(0, 1.0);\
                llSay(0, \"done\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 7_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        // Before the start, for the reason the test above states.
        thread.set_scene_bridge(Arc::new(NoSceneCalls)).unwrap();
        thread
            .region_start(
                item_id,
                asset(782),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        thread
            .post_damage(
                item_id,
                DamagePost {
                    kind: DamageEventKind::OnDamage,
                    count: 1,
                    hook: Some(Arc::new(Batch)),
                    done: None,
                },
            )
            .unwrap();
        // The damage drive, which runs the handler to its sleep. The call
        // before the park is inside the running event and says nothing; the
        // session is asleep and the channel is quiet when the drive ends.
        thread.set_region_clock(Some(t0)).unwrap();
        assert_quiet(&notes);
        assert_eq!(
            runtime
                .damage(SessionId::Item(item_id))
                .map(|handoff| handoff.kind),
            Some(DamageEventKind::OnDamage),
            "the on_damage head's drive published no handoff for the resume to \
             keep"
        );
        // The resume drive, which has no head: the queue is empty behind the
        // parked handler, so `drive_held`'s match is skipped and the handoff
        // above is still what the session answers.
        thread.set_region_clock(Some(t0 + 1000)).unwrap();
        assert_eq!(
            runtime
                .damage(SessionId::Item(item_id))
                .map(|handoff| handoff.kind),
            Some(DamageEventKind::OnDamage),
            "the resume drive dropped the handoff out from under the parked handler"
        );
        assert_eq!(
            collect_says(&notes, 1),
            vec![say(0, b"done")],
            "the resumed handler's second llAdjustDamage took the pin's refusal"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A touch posted while a handler is parked does not replace the array
    /// the parked event published (Q494, the first-pass review's check 4).
    /// The pin's `RunningEvent` is still the parked event's when the sleep
    /// serves: `CheckSleepingScripts` puts the script back on the run queue
    /// with `RunningEvent` untouched (`PhloxExecutionScheduler.cs`
    /// 1588-1589), and `DoEvent` sets it only at the next handler's start
    /// (`RuntimeState.cs` 468) — so the resumed handler's `llDetected*`
    /// reads answer the parked event's records and not the queued event's.
    /// The publication keys off the engine's own handler-in-flight flag, the
    /// same flag the drive's delivery point tests: a drive that resumes a
    /// parked handler delivers no head, so it publishes nothing and the
    /// parked event's array stands. The handler sleeps a second time so the
    /// resume drive does not reach its delivery point and the queued touch
    /// is not delivered in it — the claim is about the resumed handler's
    /// array, and the queued touch's own delivery reading the parked array
    /// is residual gap (3) in `docs/found/Q494.md`, which this row records
    /// and does not close. Read by key, as the tests above do, so a different
    /// record cannot pass.
    #[test]
    fn a_parked_handler_keeps_the_array_its_event_published_with_a_post_behind_it() {
        let mut thread = ScriptThread::start().unwrap();
        let item_id = item(780);
        let source = b"default {\
            state_entry() { }\
            touch_start(integer count) {\
                llSay(0, \"touched\");\
                llSleep(0.2);\
                llSay(0, \"resumed\");\
                llSleep(0.2);\
                llSay(0, \"done\");\
            }\
        }";
        let (sink, notes) = channel_sink();
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        thread
            .region_start(
                item_id,
                asset(780),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        let runtime = thread.shared_runtime();
        // The first touch, and the drive that publishes its record and parks
        // on the sleep with the posted queue empty behind it.
        thread
            .post_object(
                item_id,
                ObjectPost {
                    event: ObjectEvent::TouchStart,
                    grab_update: false,
                    pos: [30.25, 61.5, 44.75],
                    detect: DetectVars::one(DetectRecord {
                        key: "00000000-0000-0000-0000-000000000494".to_owned(),
                        ..DetectRecord::default()
                    }),
                },
            )
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"touched")]);
        let parked = runtime
            .detect(SessionId::Item(item_id))
            .expect("the touch's drive published one");
        assert_eq!(parked.key(0), "00000000-0000-0000-0000-000000000494");
        // The second touch, posted while the first handler is parked: it
        // becomes the resume drive's head.
        thread
            .post_object(
                item_id,
                ObjectPost {
                    event: ObjectEvent::TouchStart,
                    grab_update: false,
                    pos: [31.25, 62.5, 45.75],
                    detect: DetectVars::one(DetectRecord {
                        key: "00000000-0000-0000-0000-000000000495".to_owned(),
                        ..DetectRecord::default()
                    }),
                },
            )
            .unwrap();
        // The resume drive: the parked handler resumes and says, then sleeps
        // again, so the drive parks before its delivery point and the queued
        // touch waits. The publication is suppressed — a handler is in
        // flight — so the parked event's array is still what the session
        // answers, and the resumed handler's reads answer it.
        thread.set_region_clock(Some(t0 + 1000)).unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"resumed")]);
        let resumed = runtime
            .detect(SessionId::Item(item_id))
            .expect("the parked event's array stands");
        assert_eq!(
            resumed.key(0),
            "00000000-0000-0000-0000-000000000494",
            "the resume drive answered the queued event's record"
        );
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A resumed drive that says and then faults hands the say on first,
    /// once, then the fault: the pin's `llSay` publishes the message inside
    /// the call (`LSLSystemAPI.cs` 1542), so the later fault does not take
    /// it back.
    #[test]
    fn a_fault_after_a_resumed_say_delivers_the_say_then_the_fault() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"recurse() { recurse(); } default { state_entry() { llSleep(0.01); llSay(0, \"before\"); recurse(); } }";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item(18),
                asset(18),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        match notes.recv_timeout(NOTE_WAIT).unwrap() {
            RegionNote::Says(says) => assert_eq!(says, vec![say(0, b"before")]),
            other => panic!("the say did not come first: {other:?}"),
        }
        let note = notes.recv_timeout(NOTE_WAIT).unwrap();
        assert!(matches!(note, RegionNote::Fault(_)), "{note:?}");
        assert!(thread.region_state(item(18)).unwrap().is_none());
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// A clear takes the minimum-delay wake's release mark with the head it
    /// was set for (Q844a). The mark exempts the next drive's first handler
    /// start from arming the floor, and a head the queue has already dropped
    /// has no release to honour, so a mark left standing would exempt a later,
    /// unrelated event's first start instead. No pass reaches that orphan —
    /// the wake's nudge and the drive that delivers are consecutive in one —
    /// so the invariant is witnessed here on the clear itself and not end to
    /// end, and the test says so rather than implying a run it does not drive.
    #[test]
    fn a_clear_takes_the_wake_release_mark_with_the_head() {
        let account = ScriptAccount::new();
        let clock = RegionClock {
            sim_fps: account.region_fps(),
            time_dilation: account.region_time_dilation(),
        };
        let (session, state, _drive) = executor::region_open(
            // A driven fresh start, not a held one: `true` is `run` and the
            // `false` after it is `held_fresh` (Q878).
            b"default { state_entry() { } }",
            executor::CHANGED_REGION_START,
            false,
            0,
            true,
            false,
            clock,
            None,
            None,
        )
        .unwrap();
        let mut held = RegionHeld {
            session,
            held_id: 1,
            paused: false,
            general_enable: true,
            // Not a member of the pin's `m_HeldFresh`: this session was opened
            // driven, so it owes no held-fresh enable (Q878).
            held_fresh: false,
            terminated: None,
            pending_enable: None,
            enable_seq: 0,
            asset: asset(61),
            owner: None,
            local: None,
            sink: none(),
            state,
            facts: None,
            posted: PostedQueue::new(),
            timer: TimerState::default(),
            stopped: None,
            delay: DelayState::new(),
            // The mark [`min_delay_wake`] sets when it nudges an idle
            // session's posted queue runnable.
            wake_delivery: true,
            touch: TouchState::default(),
            posted_log: PostedLog::default(),
            pending_post: None,
            pending_damage: None,
            throttle: ResetThrottle::default(),
        };
        assert!(
            held.posted.push(SessionPost::Timer),
            "the queue admits one post"
        );
        let dropped = clear_session_queues(&mut held);
        assert_eq!(
            dropped,
            vec![(RanEvent::Timer, false)],
            "the clear reports the post it dropped"
        );
        assert!(held.posted.is_empty(), "the clear emptied the posted queue");
        assert!(
            !held.wake_delivery,
            "the clear took the wake's release with the head it released"
        );
    }

    /// A start whose first drive says and then faults hands the say to the
    /// sink once before the start answers with the fault.
    #[test]
    fn a_fault_after_a_say_in_the_start_delivers_the_say_first() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"recurse() { recurse(); } default { state_entry() { llSay(0, \"before\"); recurse(); } }";
        let (sink, notes) = channel_sink();
        let error = thread
            .region_start(
                item(19),
                asset(19),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap_err();
        assert!(matches!(error, ScheduleError::Engine(_)), "{error}");
        match notes.recv_timeout(NOTE_WAIT).unwrap() {
            RegionNote::Says(says) => assert_eq!(says, vec![say(0, b"before")]),
            other => panic!("the say did not reach the sink: {other:?}"),
        }
        assert!(thread.region_state(item(19)).unwrap().is_none());
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    /// `GetScriptRunning`'s own order (924-939), held where the command loop's
    /// serialisation cannot reach it: a start or stop asked for and not yet
    /// applied answers first, over the flag's own value, which is the pin's
    /// "A start or stop asked for and not yet applied answers first".
    ///
    /// The window is closed from outside a drive — the loop takes one command
    /// per pass and [`process_enable_disable`] applies a request before it drops
    /// the entry — so a read taken through [`ScriptThread::region_lifecycle`]
    /// always sees the applied flag and no test that drives a thread can see
    /// anything else. The pin's harness reaches the window by stopping its
    /// scheduler and pumping `DoWork` by hand
    /// (`Tests/InWorldz.Phlox.Tests/SchedulerHarness`), which is the same place
    /// this test reaches it. Each of the four arms below fails on an
    /// implementation that reads the flag alone, that reads the pending entry
    /// alone, or that reads neither.
    #[test]
    fn a_pending_enable_answers_before_the_flags_own_value() {
        let account = ScriptAccount::new();
        let clock = RegionClock {
            sim_fps: account.region_fps(),
            time_dilation: account.region_time_dilation(),
        };
        let held = |general_enable: bool, pending: Option<(bool, u64)>| {
            // A driven fresh start, not a held one: `true` is `run` and the
            // `false` after it is `held_fresh` (Q878).
            let (session, state, _drive) = executor::region_open(
                b"default { state_entry() { llSay(0, \"up\"); } }",
                executor::CHANGED_REGION_START,
                false,
                0,
                true,
                false,
                clock,
                None,
                None,
            )
            .unwrap();
            RegionHeld {
                session,
                held_id: 1,
                paused: false,
                general_enable,
                held_fresh: false,
                terminated: None,
                pending_enable: pending,
                enable_seq: 0,
                asset: asset(1),
                owner: None,
                local: None,
                sink: Box::new(|_note| {}),
                state,
                facts: None,
                posted: PostedQueue::new(),
                timer: TimerState::default(),
                stopped: None,
                delay: DelayState::new(),
                wake_delivery: false,
                touch: TouchState::default(),
                posted_log: PostedLog::default(),
                pending_post: None,
                pending_damage: None,
                throttle: ResetThrottle::default(),
            }
        };

        // The flag on and a stop asked for: the read answers the request.
        assert!(
            !held(true, Some((false, 7))).running(),
            "a stop asked for and not applied did not answer first"
        );
        // The flag off and a start asked for: the read answers the request.
        assert!(
            held(false, Some((true, 8))).running(),
            "a start asked for and not applied did not answer first"
        );
        // No request outstanding: the read is the flag, both ways.
        assert!(held(true, None).running(), "a running flag read as stopped");
        assert!(
            !held(false, None).running(),
            "a stopped flag read as running"
        );
    }

    /// The pin applies a whole batch of start and stop requests before any
    /// script runs, and a batch whose last request is a stop leaves the script
    /// stopped and silent (Q509a's review FIX 1).
    ///
    /// `ProcessEnableDisable` drains `m_EnableDisableQueue` whole inside one
    /// `DoWork` pass, between `CheckSleepingScripts` and `DoTimeslices`
    /// (`PhloxExecutionScheduler.cs` 1363 and 2010-2036), and
    /// `ChangeEnabledStatus` enqueues under the queue's own lock (774-783).
    /// Two `llSetScriptState` calls inside one handler therefore both reach the
    /// queue before the pass applies either, and the script ends where the last
    /// of them asked. Ferroan's loop took one command per pass and ran its
    /// drives between them, so the pair's start was applied *and driven* before
    /// its stop was taken out of the channel.
    ///
    /// The target below is the shape that makes the difference an extra say. It
    /// was stopped and then reset while stopped, which runs the reset and puts
    /// the owner's flag back off while leaving the fresh `state_entry` on the
    /// script's own queue (`ResetNow` 860 and 884, with the join gated on `Enabled`
    /// at 892-900, ported at [`apply_reset`]'s `joined`). A start of it then
    /// takes [`start_after_stop`]'s arm and the queued entry runs — one more
    /// line than the pin's batch allows, because the pin applies the stop again
    /// before any drive and takes the session back off the lists.
    ///
    /// The batch is held open the way the pin holds it: the loop is parked
    /// inside one command, both requests are queued while it is parked, and the
    /// release lets it take them together. [`ScriptThread::park_until`] is the
    /// seam the command-queue bounds above use, and it is what makes the pair
    /// one batch rather than a race between the two submits — which is the
    /// whole of the difference, the two requests being in the channel before
    /// the first is taken either way in production, both riding in from one
    /// drive the thread is blocked inside.
    ///
    /// The barrier is [`ScriptThread::region_lifecycle`], which rides the same
    /// channel behind the pair: its answer means both were taken and applied,
    /// so the quiet assertion after it reads a finished pass and not a thread
    /// still working.
    #[test]
    fn one_batch_of_start_and_stop_leaves_a_stopped_target_silent() {
        let mut thread = ScriptThread::start().unwrap();
        // The count climbs with the entry, so a second entry is a second line
        // and not the first line said twice: the reset below takes it back to
        // zero, and the two lines are told apart by their count.
        let source = b"integer n = 0;\n\
                      default\n\
                      {\n\
                      state_entry()\n\
                      {\n\
                      n = n + 1;\n\
                      llSay(0, \"n \" + (string)n);\n\
                      }\n\
                      }\n";
        let (sink, notes) = channel_sink();
        thread
            .region_start(
                item(71),
                asset(71),
                source,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"n 1")]);

        // The two figures the three reads below turn on, lifted out of the
        // answer so the assertion's own message can still print it.
        let figures = |thread: &ScriptThread| {
            let life = thread.region_lifecycle(item(71)).unwrap();
            (
                life.as_ref().is_some_and(|life| life.running),
                life.as_ref().is_some_and(|life| life.terminated),
                life,
            )
        };

        // Stopped. The read is the barrier that says the stop rode the channel
        // and was recorded against a session, and it is the pin's own answer
        // for a request not yet applied: `GetScriptRunning` (924-939) puts the
        // pending request ahead of the applied flag, and [`RegionHeld::running`]
        // answers it the same way. The window holds the pass that applies the
        // batch off while the batch stands, so this read is not by itself the
        // apply; the silence below is what waits the apply out.
        thread.queue_region_set_enabled(item(71), false).unwrap();
        let (running, _terminated, life) = figures(&thread);
        assert!(!running, "the stop did not take: {life:?}");

        // The reset of a stopped script: it runs, the flag goes back off, and
        // the fresh `state_entry` waits on the script's own queue.
        thread.queue_region_reset(item(71)).unwrap();
        let (running, terminated, life) = figures(&thread);
        assert!(
            !running && !terminated,
            "the reset of a stopped script left {life:?}"
        );
        assert_quiet(&notes);

        // The batch, both requests queued while the loop is parked.
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        thread
            .park_until(entered_tx, release_rx)
            .expect("the loop parked");
        entered_rx.recv().expect("the park announced");
        thread.queue_region_set_enabled(item(71), true).unwrap();
        thread.queue_region_set_enabled(item(71), false).unwrap();
        release_tx.send(()).expect("the loop was released");

        let (running, _terminated, life) = figures(&thread);
        assert!(
            !running,
            "the batch's last request was a stop and the script reads running: {life:?}"
        );
        // The apply runs on the script thread while this waits, so the silence
        // below is the applied script's and not merely the recorded request's:
        // the batch's start arm posts a fresh `state_entry` (2054) and its stop
        // arm takes the session off the run queue (2065) before any drive of
        // either could say it.
        assert_quiet(&notes);
        thread.stop().unwrap();
    }

    // Q509a's review FIX 1 to FIX 3, the three probes the review ran, kept next
    // to the start-then-stop witness above. All three ride the one cause the
    // manager's ruling of 29 December names: the `RegionSetEnabled` arm used to
    // empty the whole command channel, handling each request it found and moving
    // everything else into an inbox. A request therefore ran ahead of the
    // commands behind it, an admission was deferred past the stop of the session
    // it was to create, a save was dropped with the inbox when a shutdown ended
    // the thread, and every reservation the drain released was released while
    // its command was still held. The loop now holds its own pass off behind a
    // standing batch — the window — and takes the channel's own commands in the
    // channel's own order through the ordinary match, so an admission between two
    // requests has run before the batch is applied, a save is answered in its
    // place, a stop ends the thread where it stands in the channel, and nothing
    // is deferred at all.

    /// A session's source for the three probes: these scripts exist to be
    /// admitted, saved and stopped, not to speak, so a note reaching the sink is
    /// always an extra one and no probe is carried by what its own source says.
    const BATCH_PROBE_QUIET: &[u8] = b"default { state_entry() { } }";

    /// The longest a probe waits for the loop to announce a park it was asked
    /// for. The loop takes a command between passes, so a park that does not
    /// arrive is a loop not taking commands, and an unbounded wait would hang the
    /// run instead of reporting it.
    const PARK_WAIT: Duration = Duration::from_secs(10);

    /// The parks a probe asks for and their releases. [`ScriptThread`] joins its
    /// thread when it is dropped, so a probe that panicked with a park still held
    /// would hang the run instead of reporting the failure — the reason the save
    /// probe releases its gate before its assertions (`tests/thread_save.rs`). A
    /// probe declares this after the thread it guards, so it drops first and lets
    /// the parks go before that join.
    struct ParkReleases {
        parks: Vec<Option<(Receiver<()>, Sender<()>)>>,
    }

    impl ParkReleases {
        /// Ask the loop to park inside one command and keep both ends. The
        /// announcement is not awaited here: a park asked for behind another park
        /// cannot announce until the first is released, so a probe that waited
        /// for it now would sit out [`PARK_WAIT`] and then report a park that was
        /// never coming.
        fn queue(&mut self, thread: &ScriptThread) -> usize {
            let (entered_tx, entered_rx) = mpsc::channel();
            let (release, release_rx) = mpsc::channel();
            thread
                .park_until(entered_tx, release_rx)
                .expect("the park was accepted");
            self.parks.push(Some((entered_rx, release)));
            self.parks.len() - 1
        }

        /// Wait for the park at `index` to announce that the loop is inside it.
        fn entered(&self, index: usize) {
            let (entered, _) = self.parks[index].as_ref().expect("the park was queued");
            entered
                .recv_timeout(PARK_WAIT)
                .expect("the loop never reached the park");
        }

        /// Let the park at `index` go on.
        fn release(&mut self, index: usize) {
            let (_, release) = self.parks[index].take().expect("the park was queued");
            release.send(()).expect("the loop was released");
        }
    }

    impl Drop for ParkReleases {
        fn drop(&mut self) {
            for park in &mut self.parks {
                if let Some((_, release)) = park.take() {
                    let _ = release.send(());
                }
            }
        }
    }

    /// A stop queued behind its target's own asynchronous start survives that
    /// start (Q509a's review FIX 1).
    ///
    /// Three submissions ride in while the loop is parked inside one command: an
    /// enable request for another item — the request that opens the batch, and so
    /// the window that holds the loop's pass off — the target's asynchronous
    /// start, and then the target's stop. The pin applies its whole
    /// enable/disable queue at `DoWork` 1363 and only then timeslices at 1370, so
    /// nothing runs between the queue's entries, and a load that is still queued
    /// when the batch is applied is not waited for: `ApplyEnableDisable` returns
    /// at 2041 for an item `m_AllScripts` holds no interpreter for, and the
    /// `finally` at 2028-2034 spends the request's pending mark whether the entry
    /// applied or passed. The window keeps that order and takes the channel's own
    /// commands in the channel's own order, so the target's admission has run by
    /// the time its stop is recorded and [`record_enable`] finds the session
    /// instead of passing the no-session exit the drain reached before the
    /// admission ran.
    ///
    /// The start's completion is awaited before the reading, so the probe cannot
    /// pass on a thread that never admitted the target: surviving the admission
    /// is the claim. The read is the pin's `GetScriptRunning` (924-939), which a
    /// pending request answers first, so it reads false whether the window has
    /// applied the stop or is still holding it off.
    #[test]
    fn a_stop_queued_behind_an_async_start_survives_its_admission() {
        let mut thread = ScriptThread::start().unwrap();
        // The other item's session is what opens the batch: a request for an
        // item this thread holds no session for records no entry, and with no
        // entry the loop opens no window and takes none of it.
        let (sink, _notes) = channel_sink();
        thread
            .region_start(
                item(70),
                asset(70),
                BATCH_PROBE_QUIET,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .expect("the other item's session started");
        let mut parks = ParkReleases { parks: Vec::new() };
        let first = parks.queue(&thread);
        parks.entered(first);

        // The three submissions, in the order the review ran them.
        thread
            .queue_region_set_enabled(item(70), false)
            .expect("the other item's request was accepted");
        let (done_tx, done_rx) = mpsc::channel();
        let (target_sink, _target_notes) = channel_sink();
        thread
            .region_start_async(
                item(71),
                asset(71),
                BATCH_PROBE_QUIET,
                executor::CHANGED_REGION_START,
                false,
                0,
                true,
                // Not held fresh (Q878): the probe's target is an ordinary
                // session the admission builds and runs, which is the admission
                // the stop queued behind it has to survive.
                false,
                target_sink,
                test_routing(),
                None,
                None,
                None,
                Box::new(move |result| {
                    let _ = done_tx.send(result);
                }),
            )
            .expect("the target's start was accepted");
        thread
            .queue_region_set_enabled(item(71), false)
            .expect("the target's stop was accepted");
        parks.release(first);

        let started = done_rx.recv_timeout(NOTE_WAIT).expect(
            "the target's start never completed, so the stop was never tested against an \
             admission that ran",
        );
        assert!(
            started.is_ok(),
            "the target's start was refused: {:?}",
            started.err()
        );
        let life = thread
            .region_lifecycle(item(71))
            .expect("the lifecycle read was answered");
        assert!(
            !life.as_ref().is_some_and(|life| life.running),
            "the stop queued behind its target's start was lost, and the target reads: {life:?}"
        );
        thread.stop().unwrap();
    }

    /// A shutdown queued behind an accepted save does not discard it (Q509a's
    /// review FIX 2).
    ///
    /// The save contract at [`ScriptThread::save_scripts_within`] keeps the
    /// command queued with its writer beside it when the wait expires, so a stop
    /// whose script was merely slow still lands its state and only a drive that
    /// never returns lands nothing. The drain broke that contract from the other
    /// side: it moved the save into the inbox and then exited at the shutdown
    /// queued behind it, dropping the inbox and with it the writer, so the
    /// payloads were lost without ever being offered. The window answers the save
    /// in its place — it is earlier in the channel than the stop — and the stop
    /// then ends the thread where it stands.
    #[test]
    fn a_shutdown_behind_an_accepted_save_still_lands_it() {
        let mut thread = ScriptThread::start().unwrap();
        let (sink, _notes) = channel_sink();
        thread
            .region_start(
                item(72),
                asset(72),
                BATCH_PROBE_QUIET,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .expect("the script loaded");
        let mut parks = ParkReleases { parks: Vec::new() };
        let first = parks.queue(&thread);
        parks.entered(first);

        // A state change, then the save with its writer, then the shutdown.
        thread
            .queue_region_set_enabled(item(72), false)
            .expect("the state change was accepted");
        let (writer_tx, writer_rx) = mpsc::channel();
        let write: Box<dyn FnOnce(Vec<SavedScript>) + Send> = Box::new(move |entries| {
            let _ = writer_tx.send(entries);
        });
        // Far shorter than any drive here: the loop is parked, so the save
        // cannot be answered and the wait gives up, which is the state the
        // review found the drain dropping.
        let given_up = thread.save_scripts_within(Duration::from_millis(200), Some(write));
        thread
            .submit(Command::Stop)
            .expect("the shutdown was accepted");
        parks.release(first);

        assert!(
            matches!(given_up, BoundedSave::GivenUp),
            "the save answered inside its bound while the loop was parked, so the case the \
             review ran was never reached"
        );
        let entries = writer_rx
            .recv_timeout(NOTE_WAIT)
            .expect("the writer never landed the payloads the accepted save owed");
        assert_eq!(entries.len(), 1, "the save wrote {} rows", entries.len());
        assert_eq!(entries[0].item, item(72));
        assert_eq!(entries[0].asset, asset(72));
        thread.stop().unwrap();
    }

    /// The commands behind a standing batch stay charged to the command queue
    /// (Q509a's review FIX 3).
    ///
    /// The review parked the loop immediately after it had moved 63 ordinary
    /// commands into its inbox and found it would take 64 more before reporting a
    /// full queue, leaving 127 waiting: the drain released each reservation while
    /// retaining the command, and its receive loop kept draining a channel its
    /// producers continued to refill. The bound is `script.command-queue`
    /// (`docs/limits/script.command-queue.md`) and deferred work is charged to
    /// it. The loop now holds no command of its own — a command is taken up out
    /// of the channel and its slot released there — so the queue is full before
    /// the loop takes anything, and after the loop has taken the request and the
    /// second park the 63 behind them are still charged: exactly one more
    /// submission has room and the next is the bound's own refusal.
    #[test]
    fn commands_behind_a_standing_batch_stay_charged_to_the_bound() {
        let mut thread = ScriptThread::start().unwrap();
        // A session, so the request below records a batch entry and opens the
        // window the 63 stand behind.
        let (sink, _notes) = channel_sink();
        thread
            .region_start(
                item(73),
                asset(73),
                BATCH_PROBE_QUIET,
                executor::CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .expect("the session started");
        let mut parks = ParkReleases { parks: Vec::new() };
        let first = parks.queue(&thread);
        parks.entered(first);

        // The request, then the second park ahead of the 63, then the 63 ordinary
        // commands. The queue is full at the channel's own depth and the next
        // submission is the bound's refusal, which is the control the rest of the
        // probe reads against.
        thread
            .queue_region_set_enabled(item(73), false)
            .expect("the request was accepted");
        let second = parks.queue(&thread);
        let accepted = (0..COMMAND_QUEUE as u64 - 1)
            .map(|id| {
                let (reply, _rx) = mpsc::channel();
                thread.submit(Command::Enqueue { id, reply }).is_ok()
            })
            .count();
        let (reply, _rx) = mpsc::channel();
        let full = thread
            .submit(Command::Enqueue {
                id: COMMAND_QUEUE as u64,
                reply,
            })
            .is_err();

        // The first park releases: the loop takes the request, which opens the
        // window, and then the second park, which is ahead of the 63 in the
        // channel. It is now parked inside the window with all 63 in flight and
        // still charged to the bound.
        parks.release(first);
        parks.entered(second);
        let room = {
            let (reply, _rx) = mpsc::channel();
            thread.submit(Command::Enqueue { id: 900, reply }).is_ok()
        };
        let (reply, _rx) = mpsc::channel();
        let refused = thread.submit(Command::Enqueue { id: 901, reply }).is_err();
        parks.release(second);
        thread.stop().unwrap();

        assert_eq!(
            accepted,
            COMMAND_QUEUE - 1,
            "the commands behind the batch were not all accepted while the queue was full"
        );
        assert!(
            full,
            "the bound took a command while the queue was already full"
        );
        assert!(
            room,
            "the bound left no room for the one command the queue's depth allows"
        );
        assert!(
            refused,
            "a command behind a standing batch was taken without its reservation being \
             charged to the bound, so the bound read a queue that was not full"
        );
    }

    /// A sleep's deadline is taken when the drive that slept returns, not
    /// at the start of the scheduler pass: the pin sets `NextWakeup` from
    /// `Clock.Now` at the sleep (`LSLSystemAPI.cs` 248,
    /// `PhloxExecutionScheduler.cs` 3076). In this pass the session ahead
    /// takes 300 ms (its sink is slow) before the second session runs and
    /// asks for a 200 ms sleep; the wake still lies the whole sleep after
    /// that drive, not on the next pass.
    #[test]
    fn a_sleep_deadline_starts_when_its_drive_returns() {
        let account = ScriptAccount::new();
        let clock = RegionClock {
            sim_fps: account.region_fps(),
            time_dilation: account.region_time_dilation(),
        };
        let open = |source: &[u8]| {
            // A driven fresh start, not a held one: `true` is `run` and the
            // `false` after it is `held_fresh` (Q878).
            let (session, state, _drive) = executor::region_open(
                source,
                executor::CHANGED_REGION_START,
                false,
                0,
                true,
                false,
                clock,
                None,
                None,
            )
            .unwrap();
            assert!(state.sleep > 0.0, "the first drive did not sleep");
            (session, state)
        };
        let (slow_session, slow_state) =
            open(b"default { state_entry() { llSleep(0.01); llSay(0, \"slow\"); } }");
        let (session, state) = open(
            b"default { state_entry() { llSleep(0.01); llSay(0, \"a\"); llSleep(0.2); llSay(0, \"b\"); } }",
        );
        let slow_sink: RegionSink = Box::new(|note| {
            if matches!(note, RegionNote::Says(_)) {
                std::thread::sleep(Duration::from_millis(300));
            }
        });
        let (sink, notes) = channel_sink();
        let mut started = HashMap::new();
        started.insert(
            item(40),
            RegionHeld {
                session: slow_session,
                held_id: 1,
                paused: false,
                general_enable: true,
                held_fresh: false,
                terminated: None,
                pending_enable: None,
                enable_seq: 0,
                asset: asset(40),
                owner: None,
                local: None,
                sink: slow_sink,
                state: slow_state,
                facts: None,
                posted: PostedQueue::new(),
                timer: TimerState::default(),
                stopped: None,
                delay: DelayState::new(),
                wake_delivery: false,
                touch: TouchState::default(),
                posted_log: PostedLog::default(),
                pending_post: None,
                pending_damage: None,
                throttle: ResetThrottle::default(),
            },
        );
        started.insert(
            item(41),
            RegionHeld {
                session,
                held_id: 2,
                paused: false,
                general_enable: true,
                held_fresh: false,
                terminated: None,
                pending_enable: None,
                enable_seq: 0,
                asset: asset(41),
                owner: None,
                local: None,
                sink,
                state,
                facts: None,
                posted: PostedQueue::new(),
                timer: TimerState::default(),
                stopped: None,
                delay: DelayState::new(),
                wake_delivery: false,
                touch: TouchState::default(),
                posted_log: PostedLog::default(),
                pending_post: None,
                pending_damage: None,
                throttle: ResetThrottle::default(),
            },
        );
        // Both sleeps were served: both sessions are runnable, the slow one
        // first.
        let mut host = Host {
            running: vec![1, 2],
            sleeping: Vec::new(),
            waiting: Vec::new(),
            collect_min_delay: false,
            fired_min_delay: Vec::new(),
        };
        let epoch = Instant::now();
        // No call is deferred on this lane, so no worker is started and the
        // test has nothing to join.
        let mut lane = Lane::new(
            LaneCore::new(Arc::new(|| true)),
            LaneMode::Auto,
            LaneClock::Monotonic { epoch },
        );
        // The runtime shares the lane's epoch, so the readings `region_work`
        // takes sit on the same basis `region_clock` bounds them with (Q510).
        let runtime = SharedRuntime::new(epoch);
        let pass_start = region_clock(epoch);
        region_work(
            &mut lane,
            &mut started,
            &mut host,
            &account,
            None,
            &runtime,
            &[],
        );
        let pass_end = region_clock(epoch);
        assert_eq!(collect_says(&notes, 1), vec![say(0, b"a")]);
        let ready = host.next_wake().expect("the second session slept");
        assert!(
            ready >= pass_start + 300 + 200,
            "the wake at {ready} ms does not leave the sleep after the drive (pass {pass_start}..{pass_end} ms)"
        );
        assert!(
            ready <= pass_end + 201,
            "the wake at {ready} ms is later than the pass end {pass_end} ms plus the sleep"
        );
    }

    /// A fired timer's waiting entry is stale once a sleep holds the
    /// script (P4.6's review nit): the tick pushed the id when the timer
    /// wake expired, the fired event now rides the plain sleep's pending
    /// mark, and the holding branch of `enqueue` clears the id so it stops
    /// counting in other scripts' heap reservations while the sleep holds
    /// it. An expired minimum-delay wake with no event queued stays: its
    /// reservation is what keeps it ineligible.
    #[test]
    fn a_fired_timer_beside_a_sleep_leaves_no_stale_waiting_entry() {
        let mut host = Host {
            running: Vec::new(),
            sleeping: vec![
                Entry {
                    id: 1,
                    ready_on: 100,
                    wake: Wake::None,
                    pending_event: false,
                },
                Entry {
                    id: 1,
                    ready_on: 50,
                    wake: Wake::Timer,
                    pending_event: false,
                },
                Entry {
                    id: 2,
                    ready_on: 10,
                    wake: Wake::MinDelay,
                    pending_event: false,
                },
            ],
            waiting: Vec::new(),
            // The injected-clock lists' reading of a fired minimum-delay
            // wake: the entry goes on the waiting list, as this test reads
            // (P4.10 gives the region sessions' heap its own collection).
            collect_min_delay: false,
            fired_min_delay: Vec::new(),
        };
        // The pass at 50: script 1's timer wake and script 2's minimum
        // delay both expire; both ids go on the waiting list, as a fired
        // non-plain wake does.
        let (_, fired, _fired_touch, error) = host.tick(50);
        assert_eq!(fired, vec![1]);
        assert!(error.is_none());
        assert!(host.waiting(1));
        assert!(host.waiting(2));
        // Script 1's fired event is posted: its plain sleep holds the
        // script, the pending mark rides the sleep, and the stale waiting
        // entry goes.
        host.enqueue(1).unwrap();
        assert!(!host.waiting(1), "the stale waiting entry stayed");
        assert!(
            host.waiting(2),
            "the expired minimum delay lost its reservation"
        );
        assert!(
            host.sleeping
                .iter()
                .any(|entry| entry.id == 1 && entry.wake == Wake::None && entry.pending_event)
        );
        assert!(host.running.is_empty());
    }

    /// A start that faults at runtime leaves nothing held: the session
    /// closes with the fault, as the pin's engine drops a faulted script.
    #[test]
    fn a_faulting_start_leaves_nothing_held() {
        let mut thread = ScriptThread::start().unwrap();
        // Unbounded recursion overflows the engine's stack and faults. The
        // source compiles: the fault is the run's, not the compiler's.
        let source = b"recurse() { recurse(); } default { state_entry() { recurse(); } }";
        let error = thread
            .region_start(
                item(11),
                asset(11),
                source,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap_err();
        assert!(matches!(error, ScheduleError::Engine(_)), "{error}");
        assert!(thread.region_state(item(11)).unwrap().is_none());
        thread.stop().unwrap();
    }

    /// The held cap refuses the 65th session before the engine opens it,
    /// with the `script.region-held` readout. A finished script stays
    /// held, so the cap counts the pin's registered interpreters.
    #[test]
    fn the_region_held_cap_refuses_the_sixty_fifth_script() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default { state_entry() { } }";
        for id in 0..REGION_HELD as u128 {
            thread
                .region_start(
                    item(1_000 + id),
                    asset(1_000 + id),
                    source,
                    executor::CHANGED_REGION_START,
                    false,
                    none(),
                    test_routing(),
                    None,
                )
                .unwrap_or_else(|error| panic!("start {id} refused: {error}"));
        }
        let error = thread
            .region_start(
                item(2_000),
                asset(2_000),
                source,
                executor::CHANGED_REGION_START,
                false,
                none(),
                test_routing(),
                None,
            )
            .unwrap_err();
        assert!(matches!(error, ScheduleError::Held), "{error}");
        thread.stop().unwrap();
    }

    /// One drive's say outbox stops at the 128-say cap: the 129th say of the
    /// drive is dropped, `says_truncated` tells the caller the outbox is
    /// not the whole set, and the run itself is not refused.
    #[test]
    fn the_start_record_stops_at_the_say_cap() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { integer i; for (i = 0; i < 129; i++) { llSay(0, \"x\"); } }\
        }";
        let start = thread
            .region_start(
                item(12),
                asset(12),
                source,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.says_truncated);
        // The literal pins the 128 docs/LIMITS.md states for
        // `script.start-says`, not whatever the constant says.
        assert_eq!(start.says.len(), 128);
        assert!(start.ran_state_entry);
        assert!(start.finished);
        thread.stop().unwrap();
    }

    #[test]
    fn the_region_start_matches_the_pin_extract() {
        let text = include_str!("../../../fixtures/region-start/start.txt");
        let digest = include_str!("../../../fixtures/region-start/start.sha256");
        assert_eq!(sha256(text.as_bytes()), digest.trim());
        // The numbers the start path uses, read from the fixture.
        let bit = fixture_value(text, "arrival-change CHANGED_REGION_START = ");
        assert_eq!(bit, i64::from(executor::CHANGED_REGION_START));
        assert_eq!(executor::CHANGED_REGION_START, 0x400);
        assert_eq!(fixture_value(text, "lsl-item-type "), 10);
        // The gates the start path follows, as the pin states them.
        for rule in [
            "rule if (invItem != null && !invItem.ScriptRunning)",
            "rule if (req.PostOnRez)",
            "rule (int)SupportedEventList.Events.CHANGED) != null",
            "rule EvaluateParcelRule(req.ItemID);",
            "rule sog.CreateScriptInstances(0, false, DefaultScriptEngine, 0);",
            "rule RegionStart = 0,",
        ] {
            assert!(text.contains(rule), "{rule}");
        }
        assert!(text.contains("events state_entry changed"));
        assert!(text.contains("on-rez posted only if req.PostOnRez"));
        assert!(text.contains("changed-posted only when the state has changed()"));
        assert!(text.contains("parcel-pause PauseForParcel: Pause, never stop or reset"));
    }

    fn fixture_value(text: &str, prefix: &str) -> i64 {
        let line = text
            .lines()
            .find(|line| line.starts_with(prefix))
            .unwrap_or_else(|| panic!("missing {prefix}"));
        let tail = &line[prefix.len()..];
        let digits = tail.trim_end();
        digits
            .parse()
            .unwrap_or_else(|_| panic!("bad value in {line}"))
    }

    #[test]
    fn a_full_command_queue_is_refused() {
        let thread = ScriptThread::start().unwrap();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        thread
            .submit(Command::Hold {
                entered: entered_tx,
                release: release_rx,
            })
            .unwrap();
        entered_rx.recv().unwrap();
        for id in 0..COMMAND_QUEUE as u64 {
            let (reply, _rx) = mpsc::channel();
            thread.submit(Command::Enqueue { id, reply }).unwrap();
        }
        let rejected = thread.enqueue(u64::try_from(COMMAND_QUEUE).unwrap());
        let _ = release_tx.send(());
        assert!(matches!(rejected, Err(ScheduleError::Backlog)));
    }

    #[test]
    fn a_full_command_queue_refuses_the_script_before_the_copy() {
        let mut thread = ScriptThread::start().unwrap();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        thread
            .submit(Command::Hold {
                entered: entered_tx,
                release: release_rx,
            })
            .unwrap();
        entered_rx.recv().unwrap();
        for id in 0..COMMAND_QUEUE as u64 {
            let (reply, _rx) = mpsc::channel();
            thread.submit(Command::Enqueue { id, reply }).unwrap();
        }
        let script = thread.run_script(b"print('x')", false);
        let huge = vec![b'a'; (CHUNK_BYTES as usize) + 1];
        let oversize = thread.eval(&huge);
        let copies = Copies::default();
        COUNT_SOURCE.with(|slot| *slot.borrow_mut() = Some(Arc::clone(&copies)));
        let quanta = thread.run_quanta(b"return 1", 0.001, 0.005);
        let began = thread.begin_script(1, b"return 1", 0.001, 0.005);
        COUNT_SOURCE.with(|slot| *slot.borrow_mut() = None);
        assert_eq!(copies.load(std::sync::atomic::Ordering::Relaxed), 0);
        let _ = release_tx.send(());
        let accepted = thread.eval(b"return 7");
        assert!(matches!(script, Err(ExecError::Backlog)));
        assert!(matches!(quanta, Err(ScheduleError::Backlog)));
        assert!(matches!(began, Err(ScheduleError::Backlog)));
        assert!(matches!(oversize, Err(ExecError::Chunk)));
        assert_eq!(
            accepted.expect("eval uses the mailbox, not the command queue"),
            7
        );
        thread.stop().unwrap();
    }

    #[test]
    fn a_full_mailbox_refuses_before_the_copy() {
        let copies = Copies::default();
        let worker = std::sync::Arc::new(ScriptThread::start().unwrap());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        worker.park_until(entered_tx, release_rx).unwrap();
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();

        let (done_tx, done_rx) = mpsc::channel();
        let mut joins = Vec::new();
        for index in 0..4 {
            let worker = std::sync::Arc::clone(&worker);
            let done_tx = done_tx.clone();
            let copies = Arc::clone(&copies);
            joins.push(std::thread::spawn(move || {
                COUNT_SOURCE.with(|slot| *slot.borrow_mut() = Some(copies));
                let source = b"return 1";
                let result = if index == 0 {
                    worker.eval(source).map(|_| ())
                } else if index == 1 {
                    worker.memory_host(source).map(|_| ())
                } else if index == 2 {
                    worker.memory_pair(source).map(|_| ())
                } else {
                    worker.memory_fault(source).map(|_| ())
                };
                let _ = done_tx.send(matches!(result, Err(ExecError::Mailbox)));
            }));
        }
        drop(done_tx);

        let mut refused = 0;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while refused < 3 {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                break;
            }
            match done_rx.recv_timeout(left) {
                Ok(true) => refused += 1,
                Ok(false) => panic!("a caller finished while the worker was parked"),
                Err(_) => break,
            }
        }
        assert_eq!(refused, 3);
        let copies_deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while copies.load(std::sync::atomic::Ordering::Relaxed) < 1 {
            if std::time::Instant::now() >= copies_deadline {
                break;
            }
            std::thread::yield_now();
        }
        assert_eq!(copies.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert!(
            done_rx
                .recv_timeout(std::time::Duration::from_millis(50))
                .is_err()
        );

        let huge = vec![b'a'; (CHUNK_BYTES as usize) + 1];
        assert!(matches!(worker.eval(&huge), Err(ExecError::Chunk)));
        // Admitted request; the overlong source is what the boundary refuses.
        assert!(matches!(
            worker.memory_grow(crate::MEMORY_LIMIT_BYTES, &huge),
            Err(ExecError::Chunk)
        ));

        drop(release_tx);
        assert!(
            !done_rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
        );
        for join in joins {
            join.join().unwrap();
        }
    }

    /// The conformance name bound fires at the ownership boundary (P4.28a4
    /// re-review): an overlong name is refused on the calling thread, before
    /// the queued command exists and before any source copy. The test
    /// observes the ordering, not just the message: the worker is held inside
    /// `Hold`, and the refused call runs on a caller thread that counts the
    /// source copies its call makes, the way the mailbox refusal test counts
    /// them. A boundary refusal comes back inside the timeout with no copies;
    /// a call that slipped past the boundary reaches the queue behind the
    /// held worker and cannot come back before the hold ends, so the test
    /// releases the hold, joins the caller and fails — removing the boundary
    /// call from `ScriptThread::run_conformance` turns this test red without
    /// hanging it.
    #[cfg(feature = "conformance")]
    #[test]
    fn an_overlong_conformance_name_is_refused_before_the_command_is_built() {
        let worker = std::sync::Arc::new(ScriptThread::start().unwrap());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        worker.park_until(entered_tx, release_rx).unwrap();
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();

        let copies = Copies::default();
        let (done_tx, done_rx) = mpsc::channel();
        let caller = {
            let worker = std::sync::Arc::clone(&worker);
            let copies = std::sync::Arc::clone(&copies);
            let done_tx = done_tx.clone();
            std::thread::spawn(move || {
                let counted = std::sync::Arc::clone(&copies);
                COUNT_SOURCE.with(|slot| *slot.borrow_mut() = Some(copies));
                // 257 bytes: one past the 256-byte cap.
                let long_name = "n".repeat(257);
                let result =
                    worker.run_conformance(b"return \"OK\"\n", &long_name, ConformanceCase::Value);
                let count = counted.load(std::sync::atomic::Ordering::Relaxed);
                let _ = done_tx.send((result, count));
            })
        };

        let (result, count) = match done_rx.recv_timeout(std::time::Duration::from_secs(5)) {
            Ok(pair) => pair,
            Err(_) => {
                // The call did not come back while the worker was held: it
                // reached the queue, which is the violation. Release the hold
                // so the caller can finish, join it, and fail with what the
                // queued call copied.
                drop(release_tx);
                let _ = caller.join();
                let detail = match done_rx.try_recv() {
                    Ok((_, count)) => format!("the queued call copied {count} source slice(s)"),
                    Err(_) => "the queued call never answered".to_owned(),
                };
                panic!("the overlong name reached the script thread's queue: {detail}");
            }
        };
        caller.join().unwrap();
        match result {
            Err(ExecError::Engine(message)) => assert!(
                message.contains("name is too long"),
                "the refusal is the name bound: {message}"
            ),
            Ok(_) => panic!("the overlong name must not run"),
            Err(other) => panic!("the refusal must be the name bound, not the queue: {other:?}"),
        }
        assert_eq!(
            count, 0,
            "a caller refused at the boundary copies no source"
        );

        // The refusal took no slot and broke nothing: releasing the hold
        // leaves the thread running a conformance call afterwards. The retry
        // absorbs the moment between the hold's release and the worker's
        // next command.
        drop(release_tx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let run = loop {
            match worker.run_conformance(b"return \"OK\"\n", "after.lua", ConformanceCase::Value) {
                Ok(run) => break run,
                Err(ExecError::Mailbox) if std::time::Instant::now() < deadline => {
                    std::thread::yield_now();
                }
                Err(other) => panic!("the thread runs after the refusal: {other:?}"),
            }
        };
        assert_eq!(run.value(), b"OK");
    }

    #[test]
    fn a_second_chunk_is_still_the_engine_refusal() {
        let worker = ScriptThread::start().unwrap();
        assert_eq!(worker.eval(b"return 40 + 2").unwrap(), 42);
        match worker.eval(b"return 1") {
            Err(ExecError::Engine(message)) => {
                assert!(
                    message.contains("already ran"),
                    "unexpected engine text {message}"
                );
            }
            other => panic!("expected the engine refusal, got {other:?}"),
        }
    }

    /// Q255 first-pass review fix: the boundary operation enforces the
    /// request itself. The public entry refuses an oversize request before a
    /// slot or a copy, so this test puts the request on the command path
    /// directly — the way [`Command::Grow`] carries it — and requires the
    /// boundary operation to refuse it on the script thread, before the
    /// native call. The `ExecError::Memory` variant is produced only by
    /// `admit_memory_grow`, so if the boundary operation dropped its
    /// admission check the pin's probe would run and reply `Ok`, failing
    /// this test. The grow source is the pin's resize probe from
    /// `fixtures/script-memory`, written by `tools/memory-oracle` at the pin;
    /// the refusal itself is the boundary this row adds, with no C#
    /// counterpart.
    #[test]
    fn the_boundary_operation_refuses_an_oversize_request_that_skipped_the_entry() {
        let mut thread = ScriptThread::start().unwrap();
        let grow_src = include_bytes!("../../../fixtures/script-memory/grow.lua");
        // Bypass `ScriptThread::memory_grow`'s entry refusal and send the
        // oversize request the way the command path carries it.
        let error = thread
            .submit_source(grow_src, |source, reply| Command::Grow {
                requested: u64::MAX,
                source,
                reply,
            })
            .unwrap_err();
        assert!(matches!(error, ExecError::Memory), "{error}");
        // The refusal happened on the script thread, at the boundary.
        assert_eq!(thread.ran_on(), thread.id());
        thread.stop().unwrap();
    }

    #[test]
    fn the_memory_account_runs_beside_a_parked_script() {
        let mut thread = ScriptThread::start().unwrap();
        let first = b"print(tostring(ll.GetMemoryLimit()))\nlocal total = 0\nfor i = 1, 80 do\n    total += i\nend\nprint(\"two\")\n";
        let opened = thread.begin_script(1, first, 0.001, 0.005).unwrap();
        assert_eq!(opened.status, 1, "{}", opened.printed);
        thread.sleep(1, 10, Wake::None).unwrap();

        let host = include_bytes!("../../../fixtures/script-memory/host.lua");
        let account = thread.memory_host(host).unwrap();
        assert_eq!(account.limit, 131_072);
        assert_eq!(thread.ran_on(), thread.id());
        assert!(matches!(
            thread.resume_script(1),
            Err(ScheduleError::Parked)
        ));

        let due = thread.tick(10).unwrap();
        assert_eq!(due.running, vec![1]);
        let mut again = thread.resume_script(1).unwrap();
        let mut steps = 0;
        while again.status == 1 && steps < 32 {
            again = thread.resume_script(1).unwrap();
            steps += 1;
        }
        assert_eq!(again.status, 0, "{}", again.printed);
        assert_eq!(
            again.printed.matches("131072").count(),
            1,
            "{}",
            again.printed
        );
        assert!(again.printed.contains("two"), "{}", again.printed);
        thread.stop().unwrap();
    }

    #[test]
    fn a_sleeping_script_resumes_only_when_the_wake_is_due() {
        let mut thread = ScriptThread::start().unwrap();
        let first = b"print(\"one\")\nlocal total = 0\nfor i = 1, 80 do\n    total += i\nend\nprint(\"two\")\n";
        let opened = thread.begin_script(1, first, 0.001, 0.005).unwrap();
        assert_eq!(opened.status, 1, "{}", opened.printed);
        thread.sleep(1, 10, Wake::None).unwrap();
        let early = thread.tick(9).unwrap();
        assert!(early.running.is_empty());
        assert_eq!(early.sleeping.len(), 1);
        assert_eq!(early.sleeping[0].id, 1);
        assert!(matches!(
            thread.resume_script(1),
            Err(ScheduleError::Parked)
        ));

        let mut other = thread
            .begin_script(2, b"print(\"bee\")\n", 0.001, 0.005)
            .unwrap();
        let mut steps = 0;
        while other.status == 1 && steps < 8 {
            other = thread.resume_script(2).unwrap();
            steps += 1;
        }
        assert_eq!(other.status, 0);
        assert!(other.printed.contains("bee"));
        let still = thread.tick(9).unwrap();
        assert!(still.running.is_empty());
        assert_eq!(still.sleeping.len(), 1);

        let due = thread.tick(10).unwrap();
        assert_eq!(due.running, vec![1]);
        assert!(due.sleeping.is_empty());
        let mut again = thread.resume_script(1).unwrap();
        steps = 0;
        while again.status == 1 && steps < 32 {
            again = thread.resume_script(1).unwrap();
            steps += 1;
        }
        assert_eq!(again.status, 0, "{}", again.printed);
        assert!(again.printed.contains("one"), "{}", again.printed);
        assert!(again.printed.contains("two"), "{}", again.printed);
        let gone = thread.tick(11).unwrap();
        assert!(gone.running.is_empty());
        assert!(gone.sleeping.is_empty());
        assert!(matches!(
            thread.resume_script(1),
            Err(ScheduleError::Engine(_))
        ));
        thread.stop().unwrap();
    }

    #[test]
    fn an_expired_minimum_delay_stays_parked_until_an_event_or_a_plain_wake() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"print(\"one\")\nlocal total = 0\nfor i = 1, 80 do\n    total += i\nend\nprint(\"two\")\n";
        let opened = thread.begin_script(3, source, 0.001, 0.005).unwrap();
        assert_eq!(opened.status, 1, "{}", opened.printed);
        thread.sleep(3, 10, Wake::MinDelay).unwrap();
        let due = thread.tick(10).unwrap();
        assert!(due.running.is_empty());
        assert!(due.sleeping.is_empty());
        assert!(matches!(
            thread.resume_script(3),
            Err(ScheduleError::Parked)
        ));

        thread.sleep(4, 1, Wake::Timer).unwrap();
        thread.sleep(5, 1, Wake::Touch).unwrap();
        let dropped = thread.tick(1).unwrap();
        assert!(dropped.running.is_empty());
        assert!(dropped.sleeping.is_empty());
        assert!(matches!(
            thread.resume_script(4),
            Err(ScheduleError::Parked)
        ));
        assert!(matches!(
            thread.resume_script(5),
            Err(ScheduleError::Parked)
        ));

        thread.enqueue(3).unwrap();
        let queued = thread.tick(2).unwrap();
        assert_eq!(queued.running, vec![3]);
        assert!(matches!(
            thread.resume_script(5),
            Err(ScheduleError::Parked)
        ));
        let resumed = thread.resume_script(3).unwrap();
        assert_eq!(resumed.status, 1, "{}", resumed.printed);

        thread.sleep(4, 20, Wake::None).unwrap();
        let early = thread.tick(19).unwrap();
        assert!(!early.running.contains(&4));
        assert!(early.sleeping.iter().any(|entry| entry.id == 4));
        assert!(matches!(
            thread.resume_script(4),
            Err(ScheduleError::Parked)
        ));
        let plain = thread.tick(20).unwrap();
        assert!(plain.running.contains(&4));
        assert!(plain.sleeping.iter().all(|entry| entry.id != 4));
        assert!(matches!(
            thread.resume_script(5),
            Err(ScheduleError::Parked)
        ));
        thread.stop().unwrap();
    }

    #[test]
    fn an_event_queued_during_minimum_delay_runs_at_expiry() {
        let thread = ScriptThread::start().unwrap();
        let source = b"local t = 0 for i = 1, 800 do t += i end";
        assert_eq!(
            thread.begin_script(3, source, 0.001, 0.005).unwrap().status,
            1
        );
        thread.sleep(3, 10, Wake::MinDelay).unwrap();
        thread.enqueue(3).unwrap();
        assert!(thread.tick(9).unwrap().running.is_empty());
        assert!(matches!(
            thread.resume_script(3),
            Err(ScheduleError::Parked)
        ));
        assert_eq!(thread.tick(10).unwrap().running, vec![3]);
        thread.resume_script(3).unwrap();
    }

    #[test]
    fn expired_minimum_delays_leave_room_for_a_plain_wake() {
        let thread = ScriptThread::start().unwrap();
        for id in 0..SLEEP_HEAP as u64 {
            thread.sleep(id, 1, Wake::MinDelay).unwrap();
        }
        assert!(thread.tick(1).unwrap().sleeping.is_empty());
        let id = SLEEP_HEAP as u64;
        assert!(matches!(
            thread.sleep(id, 2, Wake::MinDelay),
            Err(ScheduleError::Heap)
        ));
        let source = b"local t = 0 for i = 1, 800 do t += i end";
        assert_eq!(
            thread
                .begin_script(id, source, 0.001, 0.005)
                .unwrap()
                .status,
            1
        );
        thread.sleep(id, 3, Wake::None).unwrap();
        assert_eq!(thread.tick(3).unwrap().running, vec![id]);
        thread.resume_script(id).unwrap();
    }

    /// The sleep heap's cap counts scripts, not entries (P4.6's review
    /// fix, the boundary half): 32 scripts carrying both kinds fill the
    /// 64-entry heap, the 33rd script's wakes still join, 64 distinct
    /// scripts refuse the 65th, and a script the heap holds keeps one wake
    /// per kind at the boundary.
    #[test]
    fn the_sleep_heap_cap_counts_scripts_not_entries() {
        let mut thread = ScriptThread::start().unwrap();
        // 32 scripts × two kinds: 64 entries on a 64-entry heap.
        for id in 0..32u64 {
            thread.sleep(id, 1, Wake::Timer).unwrap();
            thread.sleep(id, 2, Wake::None).unwrap();
        }
        // The 33rd script's timer arm and plain sleep join: 32 distinct
        // scripts are on the heap, under the cap the row in
        // docs/LIMITS.md describes.
        thread.sleep(32, 3, Wake::Timer).unwrap();
        thread.sleep(32, 4, Wake::None).unwrap();
        // Fill to 64 distinct scripts.
        for id in 33..64u64 {
            thread.sleep(id, 5, Wake::None).unwrap();
        }
        // The cap's boundary: the 65th distinct script is refused, on both
        // kinds — the readout's count is the scripts, not the entries.
        assert!(matches!(
            thread.sleep(64, 6, Wake::None),
            Err(ScheduleError::Heap)
        ));
        assert!(matches!(
            thread.sleep(64, 6, Wake::Timer),
            Err(ScheduleError::Heap)
        ));
        // A script the heap holds keeps one wake per kind at the boundary:
        // its touch wake joins.
        thread.sleep(32, 7, Wake::Touch).unwrap();
        thread.stop().unwrap();
    }

    /// The review's scenario end to end (P4.6): 32 held sessions each
    /// sleeping with an armed timer hold 64 entries for 32 scripts, and a
    /// 33rd session's timer arm and its `llSleep` both join — inside the
    /// region-held bound. Before the fix the entry count refused both
    /// silently: the arm left the timer unarmed and the sleep fell back to
    /// the run queue, skipped.
    #[test]
    fn the_sleep_heap_refuses_no_session_inside_the_region_bound() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"default {\
            state_entry() { llSetTimerEvent(1.0); llSleep(5.0); }\
        }";
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        for k in 0..32u128 {
            thread
                .region_start(
                    item(300 + k),
                    asset(300 + k),
                    source,
                    executor::CHANGED_REGION_START,
                    true,
                    none(),
                    test_routing(),
                    None,
                )
                .unwrap_or_else(|error| panic!("session {k} refused: {error}"));
        }
        // The 33rd session: its first drive armed the timer (the region
        // start applies it) and its sleep holds the session.
        thread
            .region_start(
                item(332),
                asset(332),
                source,
                executor::CHANGED_REGION_START,
                true,
                none(),
                test_routing(),
                None,
            )
            .unwrap_or_else(|error| panic!("session 32 refused: {error}"));
        let state = thread
            .session_state(item(332))
            .unwrap()
            .expect("the session is held");
        assert_eq!(state.interval_ms, 1000);
        assert_eq!(
            state.handles, 1,
            "the 33rd session's timer arm was refused inside the region bound"
        );
        assert_eq!(state.armed_at, Some(t0));
        assert_eq!(
            state.runstate,
            RunState::Sleeping,
            "the 33rd session's sleep was refused inside the region bound"
        );
        assert_eq!(
            state.wake,
            Some(t0 + 1000),
            "the heap's earliest wake is not the armed timers'"
        );
        thread.stop().unwrap();
    }

    #[test]
    fn a_finished_or_failed_first_slice_leaves_the_run_queue() {
        let mut thread = ScriptThread::start().unwrap();
        thread.enqueue(9).unwrap();
        let done = thread
            .begin_script(9, b"print(\"nine\")\n", 0.001, 1.0)
            .unwrap();
        assert_eq!(done.status, 0, "{}", done.printed);
        let finished = thread.tick(0).unwrap();
        assert!(!finished.running.contains(&9));
        assert!(finished.sleeping.is_empty());

        thread.enqueue(10).unwrap();
        let failed = thread.begin_script(10, b"function(\n", 0.001, 1.0);
        assert!(matches!(failed, Err(ScheduleError::Engine(_))));
        let broken = thread.tick(0).unwrap();
        assert!(
            !broken.running.contains(&10),
            "parse error stayed runnable: {:?}",
            broken.running
        );

        let source = b"print(\"one\")\nlocal total = 0\nfor i = 1, 80 do\n    total += i\nend\nprint(\"two\")\n";
        thread.enqueue(1).unwrap();
        let opened = thread.begin_script(1, source, 0.001, 0.005).unwrap();
        assert_eq!(opened.status, 1, "{}", opened.printed);
        let duplicate = thread.begin_script(1, b"print(\"no\")\n", 0.001, 1.0);
        assert!(matches!(duplicate, Err(ScheduleError::Engine(_))));
        let kept = thread.tick(0).unwrap();
        assert!(kept.running.contains(&1));
        let again = thread.resume_script(1).unwrap();
        assert_eq!(again.status, 1, "{}", again.printed);
        assert!(!again.printed.contains("no"), "{}", again.printed);
        thread.stop().unwrap();
    }

    #[test]
    fn a_retained_script_stops_at_the_run_queue() {
        let mut thread = ScriptThread::start().unwrap();
        let source = b"print(\"one\")\nlocal total = 0\nfor i = 1, 80 do\n    total += i\nend\nprint(\"two\")\n";
        for id in 1..=RUN_QUEUE as u64 {
            let slice = thread.begin_script(id, source, 0.001, 0.005).unwrap();
            assert_eq!(slice.status, 1, "id {id} {}", slice.printed);
        }
        assert!(matches!(
            thread.begin_script((RUN_QUEUE as u64) + 1, source, 0.001, 0.005),
            Err(ScheduleError::Run)
        ));
        let mut done = thread.resume_script(1).unwrap();
        let mut steps = 0;
        while done.status == 1 && steps < 32 {
            done = thread.resume_script(1).unwrap();
            steps += 1;
        }
        assert_eq!(done.status, 0, "{}", done.printed);
        let admitted = thread
            .begin_script((RUN_QUEUE as u64) + 1, source, 0.001, 0.005)
            .unwrap();
        assert_eq!(admitted.status, 1, "{}", admitted.printed);
        thread.stop().unwrap();
    }

    #[test]
    fn park_and_wake_match_the_pin_fixture() {
        let header = include_str!("../../../fixtures/park-wake/header.txt");
        let source = include_bytes!("../../../fixtures/park-wake/source.lua");
        let replay = include_str!("../../../fixtures/park-wake/replay.txt");
        let digest = include_str!("../../../fixtures/park-wake/digest.sha256");
        let mut body = Vec::new();
        body.extend_from_slice(header.as_bytes());
        body.extend_from_slice(source);
        body.extend_from_slice(replay.as_bytes());
        assert_eq!(sha256(&body), digest.trim());

        let parsed = parse_header(header);
        assert_eq!(parsed.heap, SLEEP_HEAP);
        assert_eq!(parsed.run, RUN_QUEUE);
        assert_eq!(parsed.resumes, crate::executor::QUANTA_RESUMES);
        assert_eq!(parsed.due, "ready_on<=now");
        assert_eq!(
            parsed.policy,
            vec![
                ("none", "returns"),
                ("timer", "drops"),
                ("touch", "drops"),
                ("mindelay", "drops"),
            ]
        );

        let mut thread = ScriptThread::start().unwrap();
        play(&thread, replay);
        let run = thread
            .run_quanta(source, parsed.clock_step, parsed.quanta)
            .unwrap();
        assert_eq!(run.first_status, parsed.first_status);
        assert_eq!(run.yield_due, parsed.yield_due);
        assert_eq!(run.handler_active, parsed.handler_active);
        assert!(run.preemptions >= parsed.min_preemptions);
        assert_eq!(run.sleep, parsed.sleep);
        assert_eq!(run.printed, parsed.printed);
        thread.stop().unwrap();

        let mut heap = ScriptThread::start().unwrap();
        for id in 1..=parsed.heap as u64 {
            heap.sleep(id, id, Wake::None).unwrap();
        }
        assert!(matches!(
            heap.sleep(parsed.heap as u64 + 1, 1, Wake::None),
            Err(ScheduleError::Heap)
        ));
        heap.stop().unwrap();

        let mut queued = ScriptThread::start().unwrap();
        for id in 1..=parsed.run as u64 {
            queued.enqueue(id).unwrap();
        }
        assert!(matches!(
            queued.enqueue(parsed.run as u64 + 1),
            Err(ScheduleError::Run)
        ));
        queued.stop().unwrap();

        let mut clock = ScriptThread::start().unwrap();
        assert!(matches!(
            clock.run_quanta(source, f64::NAN, parsed.quanta),
            Err(ScheduleError::Clock)
        ));
        assert!(matches!(
            clock.run_quanta(source, parsed.clock_step, f64::INFINITY),
            Err(ScheduleError::Clock)
        ));
        clock.stop().unwrap();
    }

    struct Header {
        heap: usize,
        run: usize,
        resumes: u32,
        clock_step: f64,
        quanta: f64,
        first_status: i32,
        yield_due: bool,
        handler_active: bool,
        min_preemptions: i32,
        sleep: f32,
        printed: String,
        due: String,
        policy: Vec<(&'static str, &'static str)>,
    }

    fn parse_header(text: &str) -> Header {
        let mut heap = None;
        let mut run = None;
        let mut resumes = None;
        let mut clock_step = None;
        let mut quanta = None;
        let mut first = None;
        let mut yield_due = None;
        let mut handler_active = None;
        let mut min_preemptions = None;
        let mut sleep = None;
        let mut printed = None;
        let mut due = None;
        let mut statuses = Vec::new();
        let mut policy = Vec::new();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            match parts.next() {
                Some("heap") => heap = parts.next().and_then(|s| s.parse().ok()),
                Some("run") => run = parts.next().and_then(|s| s.parse().ok()),
                Some("resumes") => resumes = parts.next().and_then(|s| s.parse().ok()),
                Some("clock_step") => clock_step = parts.next().and_then(|s| s.parse().ok()),
                Some("quanta") => quanta = parts.next().and_then(|s| s.parse().ok()),
                Some("first") => first = parts.next().map(str::to_owned),
                Some("yield_due") => yield_due = parts.next().map(|s| s == "1"),
                Some("handler_active") => handler_active = parts.next().map(|s| s == "1"),
                Some("min_preemptions") => {
                    min_preemptions = parts.next().and_then(|s| s.parse().ok())
                }
                Some("sleep") => sleep = parts.next().and_then(|s| s.parse().ok()),
                Some("printed") => printed = parts.next().map(str::to_owned),
                Some("due") => due = parts.next().map(str::to_owned),
                Some("status") => {
                    let name = parts.next().map(str::to_owned);
                    let code = parts.next().and_then(|s| s.parse().ok());
                    if let (Some(name), Some(code)) = (name, code) {
                        statuses.push((name, code));
                    }
                }
                Some("policy") => {
                    let wake = parts.next().map(str::to_owned);
                    let action = parts.next().map(str::to_owned);
                    if let (Some(wake), Some(action)) = (wake, action) {
                        policy.push((wake, action));
                    }
                }
                _ => {}
            }
        }
        let first = first.expect("first");
        let first_status = statuses
            .into_iter()
            .find_map(|(name, code)| (name == first).then_some(code))
            .expect("status");
        let policy_static = policy
            .iter()
            .map(|(wake, action)| {
                let wake = match wake.as_str() {
                    "none" => "none",
                    "timer" => "timer",
                    "touch" => "touch",
                    "mindelay" => "mindelay",
                    other => panic!("wake {other}"),
                };
                let action = match action.as_str() {
                    "returns" => "returns",
                    "drops" => "drops",
                    other => panic!("action {other}"),
                };
                (wake, action)
            })
            .collect();
        Header {
            heap: heap.expect("heap"),
            run: run.expect("run"),
            resumes: resumes.expect("resumes"),
            clock_step: clock_step.expect("clock_step"),
            quanta: quanta.expect("quanta"),
            first_status,
            yield_due: yield_due.expect("yield_due"),
            handler_active: handler_active.expect("handler_active"),
            min_preemptions: min_preemptions.expect("min_preemptions"),
            sleep: sleep.expect("sleep"),
            printed: printed.expect("printed"),
            due: due.expect("due"),
            policy: policy_static,
        }
    }

    fn play(thread: &ScriptThread, replay: &str) {
        let mut lines = replay.lines();
        while let Some(line) = lines.next() {
            let mut parts = line.split_whitespace();
            let command = parts.next().unwrap_or("").to_owned();
            match command.as_str() {
                "enqueue" => {
                    let id: u64 = parts.next().unwrap().parse().unwrap();
                    let result = thread.enqueue(id);
                    assert_eq!(lines.next(), Some(verdict(&result)));
                }
                "sleep" => {
                    let id: u64 = parts.next().unwrap().parse().unwrap();
                    let ready: u64 = parts.next().unwrap().parse().unwrap();
                    let wake = wake(parts.next().unwrap());
                    let result = thread.sleep(id, ready, wake);
                    assert_eq!(lines.next(), Some(verdict(&result)));
                }
                "tick" => {
                    let now: u64 = parts.next().unwrap().parse().unwrap();
                    let schedule = thread.tick(now).unwrap();
                    let running = running_line(&schedule.running);
                    let sleeping = sleeping_line(&schedule.sleeping);
                    assert_eq!(lines.next(), Some(running.as_str()));
                    assert_eq!(lines.next(), Some(sleeping.as_str()));
                }
                "" => {}
                _ => panic!("command {line}"),
            }
        }
    }

    fn verdict(result: &Result<(), ScheduleError>) -> &'static str {
        match result {
            Ok(()) => "ok",
            Err(ScheduleError::Heap | ScheduleError::Run) => "full",
            Err(other) => panic!("schedule {other}"),
        }
    }

    fn wake(name: &str) -> Wake {
        match name {
            "none" => Wake::None,
            "timer" => Wake::Timer,
            "touch" => Wake::Touch,
            "mindelay" => Wake::MinDelay,
            other => panic!("wake {other}"),
        }
    }

    fn running_line(ids: &[u64]) -> String {
        let mut line = String::from("running");
        for id in ids {
            line.push(' ');
            line.push_str(&id.to_string());
        }
        line
    }

    fn sleeping_line(entries: &[Sleeping]) -> String {
        let mut line = String::from("sleeping");
        for entry in entries {
            line.push(' ');
            line.push_str(&entry.id.to_string());
            line.push(' ');
            line.push_str(&entry.ready_on.to_string());
            line.push(' ');
            line.push_str(wake_name(entry.wake));
        }
        line
    }

    fn wake_name(wake: Wake) -> &'static str {
        match wake {
            Wake::None => "none",
            Wake::Timer => "timer",
            Wake::Touch => "touch",
            Wake::MinDelay => "mindelay",
        }
    }

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}
