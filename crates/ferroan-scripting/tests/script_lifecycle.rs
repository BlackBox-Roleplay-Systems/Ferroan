// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q799 (P4.G12.12a) the script lifecycle: the four reads the pin's scheduler
//! answers about an item it runs, and the three acts that move them.
//!
//! Every fact here is the pin's, read off `Source/Phlox.ScriptEngine/
//! PhloxExecutionScheduler.cs` and `Source/InWorldz.Phlox/VM/RuntimeState.cs`
//! at Pin10 `7dbaf74dd6`, and each test names the method and the lines it is
//! held to. The four the row's evidence asks for, and where each comes from:
//!
//! * **the sibling goes quiet** —
//!   [`the_stopped_sibling_goes_quiet_and_its_sibling_keeps_running`], over
//!   `ApplyEnableDisable`'s stop arm (2061-2073): one of two scripts in a prim
//!   is stopped and the other keeps running. A rule that stopped every script
//!   in the prim, or that stopped the session instead of its runs, is red here.
//! * **`state_entry` runs again after the reset** —
//!   [`a_reset_of_a_running_script_runs_state_entry_again`] and
//!   [`a_stopped_script_reset_stays_stopped_and_a_start_runs_state_entry_once`],
//!   over `ResetNow` (841-903) and the pin's own
//!   `Tests/InWorldz.Phlox.Tests/StoppedScriptResetTests.cs`.
//! * **a pending enable answers first** — `GetScriptRunning`'s own order
//!   (924-939), captured as the `pending-enable` scenario. Ferroan's command loop
//!   takes one command per pass and applies a request before it drops the entry,
//!   so a read taken from outside a drive always sees the applied flag;
//!   [`an_applied_stop_answers_what_the_capture_applied_to`] holds the applied
//!   pair against the capture, and the window itself is held by the unit test
//!   beside [`RegionHeld::running`] in `src/thread.rs`, where a session can be
//!   read with a request recorded over a flag that disagrees with it, and by the
//!   pin's own harness, which stops its scheduler and pumps `DoWork` by hand.
//! * **a crashed script is reset and runs** —
//!   [`a_crashed_script_stays_terminated_and_a_reset_starts_it`], over
//!   `TerminateWithError` (3452-3478) and `ResetNow`'s `wasCrashed` arm
//!   (861-867), which is the route the SL wiki's crash monitor restarts one by.
//!
//! A fifth read is held beside them, because the capture had to grow to hold it:
//! [`a_parcel_pause_does_not_untick_the_owners_box`] over the parcel mask in
//! `GetScriptRunning` (938), which answers the owner's flag with the parcel bit
//! masked out while the scheduler's `Enabled` takes the whole hold. Without a
//! recorded `parcel-running` beside `parcel-enabled`, a `running()` that conjoined
//! the pause would pass every test here.
//!
//! The kill's own readout is the decision Q799's brief settled: a script the
//! engine ended keeps its session, so `region_state` still answers it. That
//! changes what the recording Q336 replays holds, and
//! [`the_killed_session_still_answers_region_state`] is where the change is
//! written down.
//!
//! No script source is written here. Each test compiles the bytes the pin ran:
//! `fixtures/region-trace/trace.txt` records every scenario's `source` line, and
//! [`trace_fixture`] hands it over, so a test and the capture cannot drift into
//! running different LSL. The tests then compare their reads against the same
//! scenario's recorded facts, and say which facts have no Ferroan counterpart —
//! the run queue and the item's stored `Running` flag are the pin's, and
//! `docs/tranquillity-bugs/` records why.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod trace_fixture;

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, EngineLayout, RegionEvent, RegionNote, RegionSink,
    RegionStart, SceneAnswer, SceneBridge, SceneCall, SceneOwner, ScriptLifecycle, ScriptThread,
    StartRouting,
};
use trace_fixture::{Scenario, scenario};
use uuid::Uuid;

/// The two readers only this binary needs, as inherent methods on the shared
/// scenario type. `trace_fixture` hands both binaries the same capture and the
/// same parser, and a method one of the two never calls is dead code in the
/// other, so these ride here: `region_trace.rs` reads facts and says, and this
/// binary reads the source the pin ran and the facts that have to be there.
impl Scenario {
    /// A recorded fact that has to be there: a scenario whose key went missing
    /// fails the test that reads it, and not silently compares against nothing.
    fn requires(&self, key: &str) -> &str {
        self.fact(key)
            .unwrap_or_else(|| panic!("the {} scenario records no {key}", self.name))
    }

    /// The source the pin ran, as the text the script thread compiles.
    fn source_text(&self) -> &str {
        std::str::from_utf8(&self.source).expect("the capture's source is UTF-8")
    }
}

/// The frozen clock's reading every run starts at, as `reset_outside_run.rs`
/// picks it: nonzero, so an offset proves itself.
const T0: u64 = 5_000;

/// The bound the settle waits under. Every run here is a handful of drives, and
/// a run that never settles is a failure to report and not a slow machine.
const SETTLE: Duration = Duration::from_secs(30);

/// The routing these starts carry: no stored choice, on a region with the
/// shipped ini's layout. Neither script carries a `//YEngine:` header, so the
/// routing never decides anything here.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// The message the kill carries, which `TerminateWithError` records as the
/// script's `TerminatedReason` (3461): the .NET `DivideByZeroException` text the
/// pin's throw gives. The capture records only that the kill's shout went out
/// (`killed-shout yes`), because the shout carries the item's random asset id;
/// the message itself is held here and nowhere in the fixture.
const CRASH_MESSAGE: &str = "Attempted to divide by zero.";

/// The capture's `yes`/`no` token as the boolean a Ferroan read answers.
fn pin_bool(trace: &Scenario, key: &str) -> bool {
    match trace.requires(key) {
        "yes" => true,
        "no" => false,
        other => panic!("the capture's {key} fact is neither yes nor no: {other}"),
    }
}

/// The capture's `True`/`False` token, as `SchedulerHarness.StatusOf` spells the
/// scheduler's `GeneralEnable`.
fn pin_flag(trace: &Scenario, key: &str) -> bool {
    match trace.requires(key) {
        "True" => true,
        "False" => false,
        other => panic!("the capture's {key} fact is neither True nor False: {other}"),
    }
}

/// The capture's says on one channel, as the text Ferroan's sink hands over:
/// the pin's `SaidOn` and the session's sink record the same thing, so the two
/// lists are compared and not merely counted.
fn pin_says(trace: &Scenario, channel: i32) -> Vec<String> {
    trace
        .says()
        .into_iter()
        .filter(|say| say.channel == channel)
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect()
}

/// The capture's integer fact, as a count.
fn pin_count(trace: &Scenario, key: &str) -> usize {
    trace
        .requires(key)
        .parse()
        .unwrap_or_else(|error| panic!("the capture's {key} fact is not a count: {error}"))
}

/// How many of a session's says begin with a prefix: the capture's `runs`,
/// `reset-runs` and `started-runs` counted the same way.
fn said_count(said: &[String], prefix: &str) -> usize {
    said.iter().filter(|text| text.starts_with(prefix)).count()
}

/// One item on one thread: the identity the scheduler keys it by, the notes it
/// hands over, and what those notes said. The shape `reset_outside_run.rs`
/// gives its section, with the thread passed in rather than owned so a second
/// item can join the same thread — the prim's two scripts, which is what "the
/// sibling" means.
struct Side {
    item: Uuid,
    notes: Receiver<RegionNote>,
    said: Vec<String>,
    shouted: Vec<String>,
    killed: Vec<String>,
}

impl Side {
    /// The item's start: rezzed and run, as the harness does with the item's
    /// Running flag ticked, then settled so the first drive has run.
    fn start(thread: &ScriptThread, source: &str, tag: u128) -> Side {
        Side::start_on(thread, source, tag, true)
    }

    /// The same start on a parcel that does not allow scripts. `region_start`'s
    /// `run` is the parcel's answer and nothing else: the session is compiled and
    /// queued and the owner's flag is born on, which is the pair the capture's
    /// `parcel-paused` scenario records beside its `local-disable Parcel`.
    fn start_paused(thread: &ScriptThread, source: &str, tag: u128) -> Side {
        Side::start_on(thread, source, tag, false)
    }

    fn start_on(thread: &ScriptThread, source: &str, tag: u128, run: bool) -> Side {
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let item = Uuid::from_u128(tag);
        thread.set_region_clock(Some(T0)).unwrap();
        thread
            .region_start(
                item,
                Uuid::from_u128(tag.wrapping_add(0x0799_0000)),
                source.as_bytes(),
                CHANGED_REGION_START,
                run,
                sink,
                routing(),
                None,
            )
            .unwrap();
        let mut side = Side {
            item,
            notes: rx,
            said: Vec::new(),
            shouted: Vec::new(),
            killed: Vec::new(),
        };
        side.settle(thread);
        side
    }

    /// The bounded wait: pump-and-drain rounds until two consecutive rounds are
    /// quiet, under a deadline whose failure carries the partial trace. One
    /// drain's return is not a synchronization point, for the reason
    /// `reset_outside_run.rs` gives.
    fn settle(&mut self, thread: &ScriptThread) {
        let deadline = Instant::now() + SETTLE;
        let mut quiet_rounds = 0;
        loop {
            let report = thread.set_region_clock(Some(T0)).unwrap();
            assert!(
                !report.capped,
                "the drain hit a cap after {} passes and {} drives",
                report.passes, report.drives
            );
            let seen = self.said.len() + self.shouted.len() + self.killed.len();
            self.drain();
            let quiet = report.drives == 0
                && self.said.len() + self.shouted.len() + self.killed.len() == seen;
            if quiet {
                quiet_rounds += 1;
                if quiet_rounds >= 2 {
                    break;
                }
            } else {
                quiet_rounds = 0;
            }
            assert!(
                Instant::now() < deadline,
                "the session never settled within the bound: said {:?}, killed {:?}",
                self.said,
                self.killed
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Forgets what the session has said and shouted, so the window a test
    /// compares is the one the capture recorded. The pin's
    /// `SchedulerHarness.ClearSaid` does the same to its `Said` and `SaidOn`
    /// lists, and the capture's `said` lines are always taken after one.
    fn clear_said(&mut self) {
        self.said.clear();
        self.shouted.clear();
    }

    fn drain(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        let text = String::from_utf8_lossy(&say.message).into_owned();
                        if say.channel == DEBUG_CHANNEL {
                            self.shouted.push(text);
                        } else {
                            assert_eq!(say.channel, 0, "the script spoke off channel 0");
                            self.said.push(text);
                        }
                    }
                }
                RegionNote::Killed { message } => self.killed.push(message),
                // The ran trace is not this row's subject: an event completion
                // says nothing about the four reads or the three acts.
                RegionNote::Ran(_) => {}
                RegionNote::Fault(message) => {
                    panic!("the session faulted without a kill: {message}")
                }
            }
        }
    }

    /// One `touch_start`, as the harness's `PostEvent` posts it.
    fn touch(&mut self, thread: &ScriptThread) {
        thread
            .region_post(self.item, RegionEvent::TouchStart)
            .unwrap();
        self.settle(thread);
    }

    /// The pin's `ChangeEnabledStatus` (774-783): ask for the item's session to
    /// be started or stopped, and let the next pass apply it.
    fn set_enabled(&mut self, thread: &ScriptThread, enable: bool) {
        assert!(
            thread.region_set_enabled(self.item, enable).unwrap(),
            "the thread held no session for {}",
            self.item
        );
        self.settle(thread);
    }

    /// `ResetNow` through the queued route Q850 built.
    fn reset(&mut self, thread: &ScriptThread) -> bool {
        let reset = thread.region_reset(self.item).unwrap();
        self.settle(thread);
        reset
    }

    /// `GetScriptRunning`, `IsTerminated`, `IsParcelPaused` and `IsLoaded`
    /// (924-961) over the session, and the owner's flag beside them.
    fn lifecycle(&self, thread: &ScriptThread) -> ScriptLifecycle {
        thread
            .region_lifecycle(self.item)
            .unwrap()
            .expect("the session is held")
    }

    /// The record of the session's last drive, `region_state`'s own answer.
    fn state(&self, thread: &ScriptThread) -> Option<RegionStart> {
        thread.region_state(self.item).unwrap()
    }

    fn last_said(&self) -> Option<&str> {
        self.said.last().map(String::as_str)
    }
}

/// The row's own evidence, first: one of two scripts in a prim is stopped, and
/// the sibling keeps running. `ApplyEnableDisable`'s stop arm (2061-2073) takes
/// the one script off the run queue and turns its own flag off; nothing here is
/// a property of the prim, so a rule that stopped both, or that stopped the
/// thread's whole held set, fails on the sibling's `n 11`.
#[test]
fn the_stopped_sibling_goes_quiet_and_its_sibling_keeps_running() {
    let trace = scenario("sibling-stopped");
    let source = trace.source_text();
    let mut thread = ScriptThread::start().unwrap();
    let mut first = Side::start(&thread, source, 0x0799_0001);
    let mut second = Side::start(&thread, source, 0x0799_0002);
    assert_eq!(first.said, vec!["entered".to_owned()]);
    assert_eq!(second.said, vec!["entered".to_owned()]);

    // The viewer's Running box unticked on the second script: the general
    // enable the checkbox changes and nothing else (Q799's decision 3). The
    // item's own stored flag is left alone, and that door is Q509a's.
    second.set_enabled(&thread, false);

    // A touch on the stopped script reaches it and runs nothing; a touch on the
    // sibling runs its handler.
    first.touch(&thread);
    second.touch(&thread);

    assert_eq!(
        first.said,
        vec!["entered".to_owned(), "touched".to_owned()],
        "the sibling stopped with its stopped neighbour"
    );
    assert_eq!(
        second.said,
        vec!["entered".to_owned()],
        "the stopped script spoke after its stop"
    );

    // The four reads, each against the capture's own answer for the same act.
    let stopped = second.lifecycle(&thread);
    let sibling = first.lifecycle(&thread);
    assert!(stopped.loaded, "a stopped script is not loaded");
    assert_eq!(
        stopped.running,
        pin_bool(&trace, "stopped-running"),
        "the stop did not answer through GetScriptRunning"
    );
    assert_eq!(
        stopped.general_enable,
        pin_flag(&trace, "stopped-general-enable"),
        "the stop did not turn the owner's flag off"
    );
    assert_eq!(
        sibling.running,
        pin_bool(&trace, "sibling-running"),
        "the sibling was stopped with its neighbour"
    );
    assert!(sibling.general_enable, "the sibling's enable went off");
    assert!(!stopped.terminated, "a stop is not a termination");
    assert!(!stopped.parcel_paused, "a stop is not a parcel pause");

    // The stimulus: the pin drops it on the stopped script and runs it on the
    // sibling, and the capture's one say is the sibling's.
    assert_eq!(
        second.said.iter().any(|text| text == "touched"),
        pin_bool(&trace, "stopped-stimulus-ran")
    );
    assert_eq!(
        first.said.iter().any(|text| text == "touched"),
        pin_bool(&trace, "sibling-stimulus-ran")
    );
    assert_eq!(pin_says(&trace, 0), vec!["touched".to_owned()]);

    // The session stays held while it is stopped, as the pin's interpreter stays
    // in `m_AllScripts`: `IsLoaded` answers and the last record still reads.
    assert_eq!(
        thread.region_state(second.item).unwrap().is_some(),
        pin_bool(&trace, "stopped-interpreter"),
        "the stopped script's session was dropped"
    );

    // Two of the capture's facts have no Ferroan counterpart and are not
    // compared: `stopped-on-run-queue` and `sibling-on-run-queue`, which read
    // the scheduler's run queue that `ScriptLifecycle` does not carry, and
    // `stopped-item-flag` and `sibling-item-flag`, the item's stored `Running`
    // flag, which lives in the scene's inventory and not on the script thread.
    // `docs/tranquillity-bugs/` records the flag's two doors.
    thread.stop().unwrap();
}

/// `ResetNow` on a script that is running (841-903): the engine's half runs, the
/// globals go back and a fresh `state_entry` runs once over them, so the count
/// reads `up 1` and not `up 2`. This is the pin's
/// `ViewerResetOfARunningScriptStillRestartsIt`.
#[test]
fn a_reset_of_a_running_script_runs_state_entry_again() {
    let trace = scenario("reset-while-running");
    let source = trace.source_text();
    let mut thread = ScriptThread::start().unwrap();
    let mut run = Side::start(&thread, source, 0x0799_0010);
    assert_eq!(run.last_said(), Some("up 1"));
    run.touch(&thread);
    assert_eq!(run.last_said(), Some("n 11"));
    assert!(run.lifecycle(&thread).running);

    // The capture clears its lists before the reset, so the window it records is
    // the reset's own: one `state_entry` over globals that went back to zero.
    run.clear_said();
    assert!(
        run.reset(&thread),
        "the door answered false for a held session"
    );

    assert_eq!(
        run.said,
        pin_says(&trace, 0),
        "the reset did not run a fresh state_entry over the script's own globals"
    );
    assert_eq!(
        said_count(&run.said, "up "),
        pin_count(&trace, "runs"),
        "the reset ran its state_entry more than once"
    );
    let lifecycle = run.lifecycle(&thread);
    assert_eq!(
        lifecycle.running,
        pin_bool(&trace, "running"),
        "a reset of a running script left it stopped"
    );
    assert_eq!(lifecycle.general_enable, pin_flag(&trace, "general-enable"));
    assert!(!lifecycle.terminated);
    assert!(run.killed.is_empty());
    thread.stop().unwrap();
}

/// The pin's `ARunningScriptStartedAfterAResetWhileStoppedRunsStateEntryOnce`: a
/// reset of a stopped script resets it and leaves it stopped — no
/// `state_entry` — and the tick of Running then runs the queued one once, from
/// fresh globals. `ResetNow`'s `wasStopped` arm (857-890) is the first half and
/// `ApplyEnableDisable`'s enable arm (2043-2060) the second.
#[test]
fn a_stopped_script_reset_stays_stopped_and_a_start_runs_state_entry_once() {
    let trace = scenario("reset-while-stopped");
    let source = trace.source_text();
    let mut thread = ScriptThread::start().unwrap();
    let mut run = Side::start(&thread, source, 0x0799_0020);
    run.touch(&thread);
    assert_eq!(run.last_said(), Some("n 11"));

    run.set_enabled(&thread, false);
    let stopped = run.lifecycle(&thread);
    assert!(stopped.loaded, "a stopped script is not loaded");
    assert_eq!(
        stopped.general_enable,
        pin_flag(&trace, "stopped-general-enable"),
        "the stop did not take"
    );
    assert!(!stopped.running, "the stop did not answer running");

    // The capture clears its lists before the reset, so `reset-runs` counts only
    // what the reset itself ran: nothing, because a reset does not start a
    // stopped script.
    run.clear_said();
    assert!(run.reset(&thread), "the door answered false");
    assert!(
        run.said.is_empty(),
        "a reset of a stopped script ran a state_entry: {:?}",
        run.said
    );
    assert_eq!(
        said_count(&run.said, "up "),
        pin_count(&trace, "reset-runs"),
        "the reset of a stopped script ran a state_entry"
    );
    let after = run.lifecycle(&thread);
    assert!(
        !after.running && !after.general_enable,
        "a reset of a stopped script started it"
    );
    assert!(!after.terminated, "a reset of a stopped one terminated it");

    run.set_enabled(&thread, true);
    assert_eq!(
        run.said,
        pin_says(&trace, 0),
        "the start did not run the state_entry the reset queued, once, over \
         the globals the reset cleared"
    );
    assert_eq!(
        said_count(&run.said, "up "),
        pin_count(&trace, "started-runs")
    );
    let started = run.lifecycle(&thread);
    assert_eq!(
        started.running,
        pin_bool(&trace, "started-running"),
        "the start did not answer running"
    );
    assert_eq!(
        started.general_enable,
        pin_flag(&trace, "started-general-enable")
    );
    thread.stop().unwrap();
}

/// The capture's `pending-enable`, and the half of it Ferroan has no readout
/// for. `ChangeEnabledStatus` (774-783) records the request and wakes the
/// scheduler; the apply is `ProcessEnableDisable` (2038-2075) on the scheduler
/// thread, and `GetScriptRunning` (924-939) looks the request up before the
/// flag's own value — "this thread applies a request before it drops the entry,
/// so a read that finds no entry sees the applied flag". The harness opens that
/// window because it stops the master thread and pumps `DoWork` by hand.
///
/// Ferroan's command loop takes one command per pass and applies a request
/// inside `region_work` before the next command is taken, so a read from outside
/// a drive always sees the applied pair: `pending-running` and
/// `pending-general-enable` have no counterpart here. The window itself is held
/// by the unit test beside `RegionHeld::running` in `src/thread.rs`, which builds
/// a session with a request recorded over a flag that disagrees with it. What
/// this test holds is the applied pair, against the capture's — and the pair that
/// discriminates is `general_enable`, `True` before the apply and `False` after.
#[test]
fn an_applied_stop_answers_what_the_capture_applied_to() {
    let trace = scenario("pending-enable");
    let source = trace.source_text();
    let mut thread = ScriptThread::start().unwrap();
    let mut run = Side::start(&thread, source, 0x0799_0050);
    assert_eq!(run.said, vec!["entered".to_owned()]);
    assert!(run.lifecycle(&thread).running);

    run.set_enabled(&thread, false);

    let applied = run.lifecycle(&thread);
    assert_eq!(
        applied.running,
        pin_bool(&trace, "applied-running"),
        "the applied stop did not answer as the capture's"
    );
    assert_eq!(
        applied.general_enable,
        pin_flag(&trace, "applied-general-enable"),
        "the applied stop did not turn the owner's flag off"
    );
    assert!(!applied.terminated, "a stop is not a termination");
    assert!(applied.loaded, "a stopped script is not loaded");
    thread.stop().unwrap();
}

/// The parcel's pause and the owner's box are two reads and the pin keeps them
/// apart. `GetScriptRunning` (924-939) answers the owner's flag with the parcel bit
/// masked out — `on && (LocalDisable & ~LocalDisableFlag.Parcel) == None` at 938,
/// over the flag enum at `RuntimeState.cs` 305-335 — and the comment above it at
/// 921-922 gives the reason: a pause by the parcel is not the owner's, so it does
/// not untick the box, while any other hold (`StateLoadFailed`, `CrossingWait`)
/// does. `IsParcelPaused`
/// (949-954) is the bit itself, and the scheduler's `Enabled`
/// (`RuntimeState.cs` 347-353), which is the flag conjoined with the *whole* hold
/// and gates the drives, is a third read again.
///
/// The capture records all three for one script: `parcel-running yes` beside
/// `parcel-enabled False` and `local-disable Parcel`, with `general-enable=True` in
/// the lifetime line and nothing said. A `running()` that conjoined `!self.paused` —
/// the wrong reading of `Enabled` as the owner's box — answers `false` here, and a
/// read that took the parcel bit for a hold it does not mask answers `false` too.
/// Ferroan carries the parcel as the only hold bit it has, so the masked hold is
/// empty for every session and the answer is the pending request or the flag
/// (`RegionHeld::running` in `src/thread.rs`); a second hold bit joins that mask
/// rather than the flag. The refusal of a stimulus while the pause stands is held in
/// `region_trace.rs`'s `a_paused_start_matches_the_trace_outcome`, over the capture's
/// empty `said` and `queued-events 1`, which is also why this scenario records no
/// stimulus of its own.
#[test]
fn a_parcel_pause_does_not_untick_the_owners_box() {
    let trace = scenario("parcel-paused");
    let source = trace.source_text();
    let mut thread = ScriptThread::start().unwrap();
    let run = Side::start_paused(&thread, source, 0x0799_0060);

    let lifecycle = run.lifecycle(&thread);
    let lifetime = trace.requires("lifetime");
    assert!(
        lifetime.contains("interpreter=created"),
        "the capture does not record the held interpreter: {lifetime}"
    );
    assert!(
        lifetime.contains("general-enable=True"),
        "the capture does not record the owner's flag on: {lifetime}"
    );
    assert_eq!(
        trace.requires("local-disable"),
        "Parcel",
        "the capture does not record the parcel's hold"
    );
    assert_eq!(
        trace.requires("parcel-enabled"),
        "False",
        "the capture's Enabled is not the conjoined hold"
    );

    assert!(
        lifecycle.loaded,
        "IsLoaded does not answer the held interpreter"
    );
    assert_eq!(
        lifecycle.running,
        pin_bool(&trace, "parcel-running"),
        "the parcel's pause unticked the owner's box"
    );
    assert!(
        lifecycle.general_enable,
        "the owner's flag went off with the parcel's pause"
    );
    assert!(
        !lifecycle.terminated,
        "a parcel pause is not a termination: the capture records no reason"
    );
    assert_eq!(
        trace.requires("parcel-terminated"),
        "-",
        "the capture records a termination reason for a paused script"
    );
    assert!(run.said.is_empty(), "the paused script says nothing");
    thread.stop().unwrap();
}

/// The engine's kill and the reset that answers it. `TerminateWithError`
/// (3452-3478) writes the run state, turns the flag off, records the reason and
/// leaves the interpreter in `m_AllScripts`; `ResetNow`'s `wasCrashed` arm
/// (861-867) clears the reason, turns the flag on and re-queues, which is the
/// route the SL wiki's crash monitor restarts a crashed script by.
#[test]
fn a_crashed_script_stays_terminated_and_a_reset_starts_it() {
    let trace = scenario("crashed-then-reset");
    let source = trace.source_text();
    let mut thread = ScriptThread::start().unwrap();
    let mut run = Side::start(&thread, source, 0x0799_0030);
    assert_eq!(run.said, vec!["crasher up".to_owned()]);

    run.touch(&thread);
    assert_eq!(
        run.said,
        vec!["crasher up".to_owned(), "touching".to_owned()],
        "the script ran past the call that ends it"
    );
    assert_eq!(
        run.killed,
        vec![CRASH_MESSAGE.to_owned()],
        "the kill did not carry the engine's message"
    );
    assert!(
        run.shouted
            .iter()
            .any(|shout| shout.contains(CRASH_MESSAGE)),
        "the kill's shout, carrying the engine's message, is not among {:?}",
        run.shouted
    );
    assert_eq!(!run.shouted.is_empty(), pin_bool(&trace, "killed-shout"));
    assert_eq!(
        run.said.iter().any(|text| text == "after"),
        pin_bool(&trace, "killed-line-after"),
        "the line after the call that ends the script ran"
    );

    // Decision 1: the session the engine ended keeps its place, so the four
    // reads answer it, each against the capture's answer for the same kill.
    let ended = run.lifecycle(&thread);
    assert!(ended.loaded, "a terminated script is not loaded");
    assert_eq!(
        ended.terminated,
        pin_bool(&trace, "killed-terminated"),
        "IsTerminated does not answer the kill"
    );
    assert_eq!(
        ended.running,
        pin_bool(&trace, "killed-running"),
        "the ended script still answers as running"
    );
    assert_eq!(
        ended.general_enable,
        pin_flag(&trace, "killed-general-enable"),
        "TerminateWithError's flag is still on"
    );
    assert_eq!(
        thread.region_state(run.item).unwrap().is_some(),
        pin_bool(&trace, "killed-interpreter"),
        "the ended script's session was dropped"
    );

    // The capture clears its lists before the reset, so `restart-runs` and its
    // one say are the reset's own.
    run.clear_said();
    assert!(run.reset(&thread), "the door answered false");
    assert_eq!(
        run.said,
        pin_says(&trace, 0),
        "the reset of a crashed script did not run it again"
    );
    assert_eq!(
        said_count(&run.said, "crasher up"),
        pin_count(&trace, "restart-runs")
    );
    let restarted = run.lifecycle(&thread);
    assert_eq!(
        restarted.terminated,
        pin_bool(&trace, "restart-terminated"),
        "the reset left the termination reason standing"
    );
    assert_eq!(
        restarted.running,
        pin_bool(&trace, "restart-running"),
        "the reset of a crashed script left it stopped"
    );
    assert_eq!(
        restarted.general_enable,
        pin_flag(&trace, "restart-general-enable")
    );
    thread.stop().unwrap();
}

/// The decision Q799's brief settled, held on its own: a script the engine ended
/// keeps its session, so `region_state` still answers the record of the drive
/// that ran before the kill, and the ended script runs nothing more. The
/// recording Q336 replays held the opposite — the session went with the kill —
/// and this is the test that says why.
#[test]
fn the_killed_session_still_answers_region_state() {
    let trace = scenario("crashed-then-reset");
    let source = trace.source_text();
    let mut thread = ScriptThread::start().unwrap();
    let mut run = Side::start(&thread, source, 0x0799_0040);
    let before = run.state(&thread).expect("the started session's record");
    assert!(before.finished, "the first drive did not run to its end");

    run.touch(&thread);
    assert!(!run.killed.is_empty(), "the script was never killed");

    let after = run
        .state(&thread)
        .expect("the ended script's session was dropped");
    assert_eq!(
        after, before,
        "the ended script stopped answering the record its last drive reported"
    );

    // It runs nothing while it is ended: a second touch reaches the session and
    // moves no say, and the drive guard takes nothing off the run queue.
    run.touch(&thread);
    assert_eq!(
        run.said,
        vec!["crasher up".to_owned(), "touching".to_owned()],
        "an ended script ran a handler"
    );
    thread.stop().unwrap();
}

/// The reads' and the acts' answers for an item the thread holds no session for:
/// the pin's four `false`s (924-961, each of which looks the item up in
/// `m_AllScripts` first) and the three doors' `None` or `false`.
#[test]
fn an_item_the_thread_holds_no_session_for_answers_the_pins_falses() {
    let mut thread = ScriptThread::start().unwrap();
    let absent = Uuid::from_u128(0x0799_dead_beef);
    assert_eq!(
        thread.region_lifecycle(absent).unwrap(),
        None,
        "an item the thread runs no session for answered as if it did"
    );
    assert!(
        !thread.region_set_enabled(absent, true).unwrap(),
        "a start asked for an item with no session answered as if it had one"
    );
    assert!(
        !thread.region_reset(absent).unwrap(),
        "a reset of an item with no session answered as if it had one"
    );
    assert!(thread.region_state(absent).unwrap().is_none());
    thread.stop().unwrap();
}

/// One control call the bridge below recorded, in the order it landed (Q799's
/// review FIX 3). The record is what tells the stop's release and the start's
/// retake apart, the same shape `reset_outside_run.rs`'s `BridgeCall` keeps for
/// the reset's two frame calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ControlCall {
    /// `ReleaseControlsOnUnload` (`LSLSystemAPI.cs` 761-773 at Pin10
    /// `7dbaf74dd6`), reached from `ApplyEnableDisable`'s disable arm through
    /// `OnScriptStopped` (2071, 720-725).
    Release { item: Option<Uuid> },
    /// `OnScriptInjected(false)`'s `Control` arm (910-936, the take at
    /// 927-932 over `TakeControlsInternal` 1323-1340), reached from
    /// `StartAfterStop`'s last line (2133).
    Retake {
        owner: SceneOwner,
        item: Option<Uuid>,
    },
}

/// A bridge that records the two control calls and answers nothing else.
///
/// `call` refuses with this row's text and stops the script if it is ever
/// reached: no script here makes a scene call, so one that did would be a drive
/// this test cannot read, and the pin's own convention for a call with no frame
/// behind it is the refusal. The two overrides stand in for the frame's own
/// calls — the real ones are `ferroan-scene`'s `FrameBridge`, and
/// `frame/tests/controls_state.rs` holds those end to end over a started region
/// script.
#[derive(Default)]
struct ControlsBridge {
    calls: Mutex<Vec<ControlCall>>,
}

impl ControlsBridge {
    /// Every call recorded so far, in order.
    fn calls(&self) -> Vec<ControlCall> {
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl SceneBridge for ControlsBridge {
    fn call(&self, _call: SceneCall) -> SceneAnswer {
        SceneAnswer::Failed("a lifecycle run with no frame makes no scene call".into())
    }

    fn release_controls(&self, item: Option<Uuid>) {
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(ControlCall::Release { item });
    }

    fn retake_controls(&self, owner: SceneOwner, item: Option<Uuid>) {
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(ControlCall::Retake { owner, item });
    }
}

/// Q799's review FIX 3, the script thread's half: a stop releases the item's
/// taken controls and a start takes them again, each one a blocking round trip
/// to the frame, and neither happens for a script the parcel pauses.
///
/// The pin raises both from the scheduler, not from a drive: `ApplyEnableDisable`
///'s disable arm runs `api.OnScriptStopped` when the script was enabled
/// (`PhloxExecutionScheduler.cs` 2063 and 2071 at Pin10 `7dbaf74dd6`), whose
/// third leg is `ReleaseControlsOnUnload` (761-773), and `StartAfterStop` ends
/// with `script.OnScriptInjected(false)` (2133-2134) whose `Control` arm takes
/// the record's three words back (910-936). The pin's own comment on 2069-2070
/// states the pair: "the async handlers stop and taken controls are let go.
/// Their records stay, so a start takes them up again (StartAfterStop)."
///
/// Two gates are held beside the pair, because both are the pin's and neither is
/// visible from the frame's side alone: a second stop of a script already off
/// raises nothing (`else if (script.ScriptState.GeneralEnable)`, 2061), and a
/// stop or a start of a script the parcel pauses raises nothing either — the
/// first through `wasEnabled` (2063, 2071), the second through `StartAfterStop`'s
/// `if (!st.Enabled) return` (2108), which sits before the retake at 2133.
///
/// What this cannot hold is the frame's half: that the release really
/// unregisters and really recomputes the ignore union, that the retake really
/// re-registers the three words, and that the grant survives both. That is
/// `crates/ferroan-scene`'s, and `frame/tests/controls_state.rs` holds it over a
/// started region script whose `llTakeControls` ran for real.
#[test]
fn a_stop_releases_the_taking_scripts_controls_and_a_start_retakes_them() {
    let recorder = Arc::new(ControlsBridge::default());
    let bridge: Arc<dyn SceneBridge> = recorder.clone();
    let mut thread = ScriptThread::start().unwrap();
    thread.set_scene_bridge(Arc::clone(&bridge)).unwrap();

    // A born-running script: the take it would have made is the frame's business
    // and none of this run's, so what is held is the pair of calls the owner's
    // checkbox raises. The source is the capture's `stopped` scenario's own — a
    // plain `state_entry` and nothing else, which is what this run needs:
    // `Side::drain` holds every say to channel 0, and the capture's
    // `fresh-both`, whose name this run first reached for, has a `changed`
    // handler that says on channel 1, the fact `region_trace.rs` compares and
    // this file refuses. None of the scenario's recorded facts is read here.
    let trace = scenario("stopped");
    let mut run = Side::start(&thread, trace.source_text(), 0x0799_0070);
    let item = run.item;
    assert_eq!(
        recorder.calls(),
        Vec::<ControlCall>::new(),
        "a start of a script already running is not a start after a stop"
    );

    run.set_enabled(&thread, false);
    assert_eq!(
        recorder.calls(),
        vec![ControlCall::Release { item: Some(item) }],
        "the stop released the controls the script had taken"
    );

    // 2061: a second stop of a script already off changes nothing, and so
    // raises nothing.
    run.set_enabled(&thread, false);
    assert_eq!(
        recorder.calls().len(),
        1,
        "a second stop raised a second release"
    );

    run.set_enabled(&thread, true);
    assert_eq!(
        recorder.calls(),
        vec![
            ControlCall::Release { item: Some(item) },
            ControlCall::Retake {
                owner: SceneOwner::Part(Uuid::nil()),
                item: Some(item),
            },
        ],
        "the start took the controls back from the record the release kept"
    );
    thread.stop().unwrap();
}

/// The parcel's half of the same pair: neither call is raised for a script the
/// parcel pauses, on either side of the pair.
///
/// The stop's gate is the pin's `wasEnabled` — `st.Enabled` read before the flag
/// turned, the owner's flag conjoined with the parcel's (`RuntimeState.cs`
/// 347-353) — so a stop of a paused script raises no release, exactly as it keeps
/// no timer figure (`ApplyEnableDisable` 2066). The start's gate is
/// `StartAfterStop`'s `if (!st.Enabled) return` (2108), which sits before the
/// retake at 2133; the kept figure is spent by it the same way the pin spends
/// `m_StoppedTimerLeft` (2107). Without both, a parcel pause would let go of
/// controls the script never lost and take back controls nobody asked for.
#[test]
fn a_parcel_paused_script_releases_nothing_and_retakes_nothing() {
    let recorder = Arc::new(ControlsBridge::default());
    let bridge: Arc<dyn SceneBridge> = recorder.clone();
    let mut thread = ScriptThread::start().unwrap();
    thread.set_scene_bridge(Arc::clone(&bridge)).unwrap();

    let trace = scenario("parcel-paused");
    let mut run = Side::start_paused(&thread, trace.source_text(), 0x0799_0080);

    run.set_enabled(&thread, false);
    run.set_enabled(&thread, true);
    assert_eq!(
        recorder.calls(),
        Vec::<ControlCall>::new(),
        "a script the parcel pauses raised a control call"
    );
    assert!(
        run.lifecycle(&thread).parcel_paused,
        "the run was not the parcel-paused start this test names"
    );
    thread.stop().unwrap();
}
