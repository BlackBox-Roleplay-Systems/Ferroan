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
//! Q878 (P4.G12.12a1) added five more, over the load's own hold, the stored flag
//! beside it and the two acts its review found unheld.
//! [`a_stored_item_whose_flag_is_off_is_held_and_runs_nothing_until_the_owner_ticks_the_box`]
//! holds the item whose flag is off against the capture's `stopped` scenario and
//! then spends the owed `state_entry` on the owner's tick
//! (`PhloxExecutionScheduler.cs` 395-405, 2049-2056);
//! [`a_reset_of_a_held_script_spends_its_membership_and_writes_no_flag`] holds
//! `ResetNow`'s spend at 858, which the stopped script's reset cannot show
//! because a stop never had the membership; and
//! [`the_kill_writes_the_items_flag_off_and_the_reset_that_answers_it_writes_it_on`]
//! holds the two acts the capture records a flag figure for — the kill at 3463 and
//! the crashed reset at 866. The third act, the restore of a stopped row (488), is
//! the save's and is held in `tests/thread_save.rs`.
//!
//! The review's two FIXes added the last two, and each needed its own capture
//! scenario because no existing one can witness it.
//! [`the_first_enable_of_a_held_script_spends_the_state_entry_and_no_arrival_changed`]
//! holds the held load's two arrival debts against `stopped-changed` — the pin's
//! load branch returns at 405 before the `on_rez` post (542-549) and the arrival
//! changed (563-583), and the held-fresh arm posts the `state_entry` alone
//! (2051-2056) — which `stopped` cannot show, its source having no `changed`
//! handler for a stale post to run through.
//! [`a_kill_in_the_load_s_own_first_slice_writes_the_items_flag_off_too`] holds
//! the kill the load's *own* first slice ends against `crashed-in-entry`, the
//! other door from the kill above: no session is inserted, so `close_faulted`'s
//! write is never reached and the fault arm makes it
//! (`PhloxExecutionScheduler.cs` 3463, whose comment at 3464-3468 says why the
//! write is not conditional on the script's age).
//! [`a_compilation_refusal_of_a_load_writes_no_item_flag`] is its other half —
//! the pin's `StateLoadFailed` arm (376-381) returns before `TerminateWithError`
//! and writes nothing, so a rule that wrote on every refused load is red here.
//! [`a_faulted_document_start_writes_the_items_flag_off_too`] is the same kill
//! through the other door, `Command::RegionStartDocument`, whose block the two
//! above leave undriven. The frame's own door over the same kill is
//! `crates/ferroan-scene`'s `frame/tests/held_region_start.rs`.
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
//! the run queue is the pin's, and `docs/tranquillity-bugs/` records why. The
//! item's stored `Running` flag had no counterpart until Q878, when the three
//! acts that move it began writing it through
//! [`ferroan_scripting::SceneBridge::set_item_running`]; the door the pin uses is
//! `PhloxEngine.SetItemRunningFlag` (`PhloxEngine.cs` 1000-1008).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod trace_fixture;

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, EngineLayout, RegionEvent, RegionNote, RegionSink,
    RegionStart, SceneAnswer, SceneBridge, SceneCall, SceneOwner, ScheduleError, ScriptLifecycle,
    ScriptThread, StartRouting,
};
use trace_fixture::{Scenario, lifetime_flag, lifetime_word, scenario};
use uuid::Uuid;

/// The frozen clock's reading every run starts at, as `reset_outside_run.rs`
/// picks it: nonzero, so an offset proves itself.
const T0: u64 = 5_000;

/// The part's local id Q878's held runs carry (P4.G12.12a1). Nonzero, and not
/// the `None` the synchronous starts pass, so a run that answered `None` for a
/// session with a part is red: the pin's door reads it as
/// `GetSceneObjectPart(localId)` (`PhloxEngine.cs` 1002 at Pin10
/// `7dbaf74dd6`) and a null part writes nothing (1004).
const HELD_LOCAL: Option<u32> = Some(0x0878);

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

    /// A plain running start that carries the part's local id (Q878, P4.G12.12a1).
    /// [`Self::start`] is the same start without one, and the synchronous form
    /// passes `None` for the local id and for the hold, so a run that has to
    /// witness a flag write rides [`ScriptThread::region_start_async`] instead.
    fn start_carried(thread: &ScriptThread, source: &str, tag: u128, local: Option<u32>) -> Side {
        Side::start_with(thread, source, tag, true, false, local)
    }

    /// Q878's loaded-and-held start: the item whose stored Running flag is off,
    /// which the pin's scheduler loads and holds without starting
    /// (`PhloxExecutionScheduler.cs` 395-405 at Pin10 `7dbaf74dd6`, the flag read
    /// at 397 inside the load's fresh-start branch, reached only once the item's
    /// script instance exists). `hold` is a second figure and not `run`'s, as the
    /// pin reads the two separately — the flag at 397 and the parcel rule at 404
    /// — so this passes `run: true, hold: true` and the parcel allows scripts,
    /// which is the pair the capture's `stopped` scenario records.
    fn start_held(thread: &ScriptThread, source: &str, tag: u128, local: Option<u32>) -> Side {
        Side::start_with(thread, source, tag, true, true, local)
    }

    /// `local` is the part's local id the session carries from the admission
    /// (Q372's review FIX), and the figure the flag's own door reads as
    /// `GetSceneObjectPart(localId)` (`PhloxEngine.cs` 1002): a session with no
    /// local id writes no flag, as the pin's null part does.
    fn start_with(
        thread: &ScriptThread,
        source: &str,
        tag: u128,
        run: bool,
        hold: bool,
        local: Option<u32>,
    ) -> Side {
        let (side, result) = Side::start_outcome(thread, source, tag, run, hold, local);
        // `done` runs on this thread once the command is queued, whichever way the
        // start goes (Q432c), and a refusal of the admission itself came back as
        // the `Err` above — so the record is the outcome the pin's load answered,
        // and a start that was refused is a refusal this file must see rather than
        // one `settle` would report as a missing session.
        let start = result.expect("the load answered a refusal, which this start did not ask for");
        if hold {
            // The pair the pin's branch turns on: the load posts the owed
            // `state_entry` (395-405, the post landing in the session's pending
            // bits as `region_open` with the drive refused reports it) and no
            // drive ran it.
            assert!(
                start.queued_state_entry && !start.ran_state_entry,
                "the held start did not owe the state_entry it left unrun: {start:?}"
            );
        }
        side
    }

    /// The carried door with the load's answer handed over instead of unwrapped,
    /// for the one start in this file whose answer *is* a failure: a kill in the
    /// load's own first slice ends the script before the load returns, and
    /// [`ScriptThread::region_start_async`]'s `done` carries the engine's error
    /// rather than a session's record (`Command::RegionStart`'s fault arm,
    /// `src/thread.rs`). Everything else here reads the record, so the unwrap
    /// stays where the record is expected.
    fn start_outcome(
        thread: &ScriptThread,
        source: &str,
        tag: u128,
        run: bool,
        hold: bool,
        local: Option<u32>,
    ) -> (Side, Result<RegionStart, ScheduleError>) {
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let (done_tx, done_rx) = mpsc::channel();
        let item = Uuid::from_u128(tag);
        thread.set_region_clock(Some(T0)).unwrap();
        thread
            .region_start_async(
                item,
                Uuid::from_u128(tag.wrapping_add(0x0878_0000)),
                source.as_bytes(),
                CHANGED_REGION_START,
                false,
                0,
                run,
                hold,
                sink,
                routing(),
                None,
                local,
                None,
                Box::new(move |result| {
                    let _ = done_tx.send(result);
                }),
            )
            .unwrap();
        let result = done_rx.recv().expect("the thread sent the start's record");
        let mut side = Side {
            item,
            notes: rx,
            said: Vec::new(),
            shouted: Vec::new(),
            killed: Vec::new(),
        };
        // The held start owes its `state_entry` and runs nothing, so the settle is
        // quiet by construction; it is still run, because a drive that did run
        // would leave a say in the buffer and the tests compare the says. A killed
        // start's settle is not quiet — the kill's say and shout are in the buffer
        // — and is run for the same reason.
        side.settle(thread);
        (side, result)
    }

    /// Q878's review FIX 2: the load that ends without a session. A plain running
    /// start carrying the part's local id whose source ends in the load's *own*
    /// first slice — the capture's `crashed-in-entry` scenario calls the engine's
    /// divide-by-zero inside `state_entry`, and a source the compiler refuses ends
    /// one step earlier. Both reach `Command::RegionStart`'s fault arm with no
    /// session inserted, and the answer is the engine's error rather than a
    /// session's record, so it is handed over and not unwrapped.
    fn start_ended(
        thread: &ScriptThread,
        source: &str,
        tag: u128,
        local: Option<u32>,
    ) -> (Side, ScheduleError) {
        let (side, result) = Side::start_outcome(thread, source, tag, true, false, local);
        match result {
            Ok(start) => panic!("the load answered a session's record: {start:?}"),
            Err(error) => (side, error),
        }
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

/// One write to the item's stored Running flag the bridge below recorded, in the
/// order it landed (Q878, P4.G12.12a1). The three figures are the door's own: the
/// part's local id, the item, and the flag — `PhloxEngine.SetItemRunningFlag`
/// (`PhloxEngine.cs` 1000-1008 at Pin10 `7dbaf74dd6`) reads the part at 1002,
/// refuses a null one or an unchanged flag at 1004, writes at 1005 and persists
/// at 1006.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FlagCall {
    local: Option<u32>,
    item: Uuid,
    running: bool,
}

/// The bridge Q878's three runs install: it records the item's flag writes *and*
/// the control calls [`ControlsBridge`] records, and answers nothing else.
///
/// Both, because the flag alone cannot tell the two arms of `ApplyEnableDisable`'s
/// enable apart. Ferroan's owed `state_entry` is not a post — the load leaves it
/// in the session's pending bits and the held-fresh arm (2051-2056) queues the
/// session rather than posting — so a tick that took the wrong arm would say the
/// same as one that took the right one, and a run that compared only says would
/// be vacuous. What the arms differ in is the last line: `StartAfterStop` ends
/// with `script.OnScriptInjected(false)` (2133-2134) and so retakes what the stop
/// let go, while the held-fresh arm raises nothing at all. The retake is therefore
/// the witness that the membership was spent, and it is the one
/// [`ControlsBridge`] already holds.
///
/// `call` refuses for that bridge's reason: no script here makes a scene call, and
/// none of the three acts that write the flag is raised from a drive —
/// `TerminateWithError` (3463), `ResetNow`'s crashed arm (866) and the restore of
/// a stopped row (488) all run on the scheduler's own thread. The overrides stand
/// in for the frame's own, whose real one is `ferroan-scene`'s `FrameBridge`;
/// `crates/ferroan-scene` holds that half over a stored row.
#[derive(Default)]
struct ActBridge {
    writes: Mutex<Vec<FlagCall>>,
    calls: Mutex<Vec<ControlCall>>,
}

impl ActBridge {
    /// Every flag write recorded so far, in order.
    fn writes(&self) -> Vec<FlagCall> {
        self.writes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Every control call recorded so far, in order.
    fn calls(&self) -> Vec<ControlCall> {
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl SceneBridge for ActBridge {
    fn call(&self, _call: SceneCall) -> SceneAnswer {
        SceneAnswer::Failed("a flag run with no frame makes no scene call".into())
    }

    fn set_item_running(&self, local: Option<u32>, item: Uuid, running: bool) {
        self.writes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(FlagCall {
                local,
                item,
                running,
            });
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

/// Q878's (P4.G12.12a1) first claim: a script whose stored Running flag is off
/// is loaded and held, and runs nothing. The capture's `stopped` scenario is the
/// pin's own witness — the source it ran, its `said` list empty, and its lifetime
/// line reading `general-enable=False run-state=Waiting` with the interpreter
/// created and the one script counted — and `PhloxExecutionScheduler.cs`
/// 395-405 at Pin10 `7dbaf74dd6` is where those figures come from: the flag is
/// read at 397 inside the load's fresh-start branch, reached only once the item's
/// script instance exists, the instance is kept with `GeneralEnable` off (401),
/// added to `m_HeldFresh` (402) and the parcel rule evaluated (404) before the
/// branch returns (405).
///
/// The second claim is the owner's tick. `ApplyEnableDisable`'s held-fresh arm
/// (2051-2056) spends the owed `state_entry` and puts the script on the run queue
/// unless it is already on it, and the membership comes off on the way through
/// (2049-2050). The third leg is the sharp one, and it is sharp on the retake and
/// not on the says: Ferroan's owed event is not a post, so a tick that took the
/// wrong arm would queue a session with nothing pending and say exactly what the
/// right arm says. What the two arms differ in is `StartAfterStop`'s last line,
/// `script.OnScriptInjected(false)` (2133-2134), which takes back the controls the
/// stop let go; the held-fresh arm raises nothing. So the stop in between raises
/// the release (2071, its gate open because the first tick turned the flag on) and
/// the tick after it, spent, raises the retake.
///
/// What the flag's own door is *not* asked for is held beside them. The load, the
/// tick and the stop each leave the row alone, which is why `SetItemRunningFlag`
/// has four callers and none of them is here — the forwarder (107),
/// `llSetScriptState` (2393) and the three acts (3463, 866, 488). The capture
/// agrees where it has a figure: `sibling-stopped`'s `stopped-item-flag yes` is a
/// stop that wrote nothing, as is `reset-while-stopped`'s stopped arm.
#[test]
fn a_stored_item_whose_flag_is_off_is_held_and_runs_nothing_until_the_owner_ticks_the_box() {
    let recorder = Arc::new(ActBridge::default());
    let bridge: Arc<dyn SceneBridge> = recorder.clone();
    let mut thread = ScriptThread::start().unwrap();
    thread.set_scene_bridge(Arc::clone(&bridge)).unwrap();

    let trace = scenario("stopped");
    let mut run = Side::start_held(&thread, trace.source_text(), 0x0878_0010, HELD_LOCAL);
    let item = run.item;
    let release = ControlCall::Release { item: Some(item) };
    let retake = ControlCall::Retake {
        owner: SceneOwner::Part(Uuid::nil()),
        item: Some(item),
    };

    // The hold: nothing ran, and the reads the capture recorded agree with it.
    assert!(run.said.is_empty(), "the held script said {:?}", run.said);
    let held = run.lifecycle(&thread);
    assert!(held.loaded, "the held start kept no interpreter");
    assert_eq!(
        held.general_enable,
        lifetime_flag(&trace, "general-enable"),
        "the held start's owner flag is not the capture's"
    );
    assert!(
        !held.running && !held.terminated && !held.parcel_paused,
        "the held script answers as running, terminated or paused: {held:?}"
    );
    let state = thread
        .session_state(item)
        .unwrap()
        .expect("the session is held");
    assert_eq!(
        state.runstate.name(),
        lifetime_word(&trace, "run-state"),
        "the held script's run state is not the capture's"
    );
    assert!(
        recorder.writes().is_empty(),
        "the held start wrote the item's flag: {:?}",
        recorder.writes()
    );
    assert!(
        recorder.calls().is_empty(),
        "the held start raised a control call: {:?}",
        recorder.calls()
    );

    // The tick spends the owed `state_entry`. The capture's `stopped` scenario
    // ends at the load and records no says, so this leg is held to the C# and not
    // to a figure: 2053-2054's post is one `state_entry`, and the source the
    // scenario ran says once. The held-fresh arm raises no control call, which is
    // the arm's own signature and the reason the third leg can tell the two apart.
    run.set_enabled(&thread, true);
    assert_eq!(
        run.said,
        vec!["entered".to_owned()],
        "the owner's tick did not spend the held script's owed state_entry once"
    );
    assert!(
        recorder.writes().is_empty(),
        "the tick wrote the item's flag: {:?}",
        recorder.writes()
    );
    assert!(
        recorder.calls().is_empty(),
        "the held-fresh arm raised a control call: {:?}",
        recorder.calls()
    );

    // The membership is spent, so the second tick takes `StartAfterStop` and not
    // the held-fresh arm. The stop in between is the pin's own and not a step
    // toward the witness: the script was running when it arrived, so 2061's gate
    // is open, it keeps its figures (2066-2068) and it lets the taken controls go
    // (2071). The start then takes them back (2133-2134), and the retake is what
    // the held-fresh arm would not have raised.
    //
    // The says are cleared first because this leg's third figure is an absence.
    // `StartAfterStop`'s `Waiting` arm delivers what the script's queue holds
    // (2119-2124) and holds nothing here — the first tick spent the only event —
    // so a second tick of the box runs nothing and says nothing, while the pin's
    // `state_entry` post stays behind at 2054, inside the arm this test has just
    // proved it left.
    run.clear_said();
    run.set_enabled(&thread, false);
    assert_eq!(
        recorder.calls(),
        vec![release],
        "the stop of a running script did not release the controls it took"
    );
    run.set_enabled(&thread, true);
    assert!(
        run.said.is_empty(),
        "the second tick ran a state_entry the pin does not post: {:?}",
        run.said
    );
    assert_eq!(
        recorder.calls(),
        vec![release, retake],
        "the second tick did not take the start-after-stop arm, so the \
         membership was not spent on the first"
    );
    assert!(
        recorder.writes().is_empty(),
        "a stop or a tick of the held script wrote the item's flag: {:?}",
        recorder.writes()
    );
    thread.stop().unwrap();
}

/// Q878's review FIX 1: the held load owes its `state_entry` and nothing the
/// arrival brought. The pin's load branch returns at
/// `PhloxExecutionScheduler.cs` 405 — before the `on_rez` post (542-549), the
/// attach post (556-560) and the arrival changed (563-583) — and the held-fresh
/// arm posts the `state_entry` alone when the owner ticks the box (2051-2056).
///
/// The `stopped` scenario cannot witness the difference, because its source has
/// no `changed` handler for a stale post to run through, so the capture grew
/// `stopped-changed`: `parcel-paused`'s state and handler, held instead of
/// paused, with the say on channel 0 and marked so a sink can read it. The
/// witness is the tick and not the load alone. A held start whose arrival
/// changed was queued and later dropped reads the same from outside as one
/// whose arrival changed was never queued, until something spends the queue —
/// and the only thing here that spends it is the tick. The capture's two
/// figures are the pair: `tick-runs 1`, the owed `state_entry` once, and
/// `tick-changed-runs 0`, the arrival changed never run. Ferroan before the fix
/// answered the second with `changed:1024`, `CHANGED_REGION_START` said by the
/// handler the load's own arrival had queued.
#[test]
fn the_first_enable_of_a_held_script_spends_the_state_entry_and_no_arrival_changed() {
    let recorder = Arc::new(ActBridge::default());
    let bridge: Arc<dyn SceneBridge> = recorder.clone();
    let mut thread = ScriptThread::start().unwrap();
    thread.set_scene_bridge(Arc::clone(&bridge)).unwrap();

    let trace = scenario("stopped-changed");
    let mut run = Side::start_held(&thread, trace.source_text(), 0x0878_0050, HELD_LOCAL);
    let item = run.item;

    // The hold: the load said nothing, which is the capture's own empty `said`
    // line, and the reads are the capture's `lifetime`.
    assert!(run.said.is_empty(), "the held script said {:?}", run.said);
    let held = run.lifecycle(&thread);
    assert!(held.loaded, "the held start kept no interpreter");
    assert_eq!(
        held.general_enable,
        lifetime_flag(&trace, "general-enable"),
        "the held start's owner flag is not the capture's"
    );
    assert!(
        !held.running && !held.terminated && !held.parcel_paused,
        "the held script answers as running, terminated or paused: {held:?}"
    );
    assert_eq!(
        thread
            .session_state(item)
            .unwrap()
            .expect("the session is held")
            .runstate
            .name(),
        lifetime_word(&trace, "run-state"),
        "the held script's run state is not the capture's"
    );
    assert!(
        recorder.writes().is_empty(),
        "the held start wrote the item's flag: {:?}",
        recorder.writes()
    );

    // The load's own record: the one post the pin owes, and the two it returns
    // before it posts.
    let start = run.state(&thread).expect("the held session answers");
    assert!(
        start.queued_state_entry,
        "the held load owes the state_entry the pin posts at 2054: {start:?}"
    );
    assert!(
        !start.queued_changed,
        "the held load owes an arrival changed the pin returns before it posts \
         (405 before 563-583): {start:?}"
    );
    assert!(
        !start.queued_on_rez,
        "the held load owes an on_rez the pin returns before it posts (405 \
         before 542-549): {start:?}"
    );

    // The tick spends the owed `state_entry` and nothing the load left behind.
    run.set_enabled(&thread, true);
    assert_eq!(
        run.said,
        vec!["entered".to_owned()],
        "the owner's tick did not spend the held script's owed state_entry once \
         and nothing else"
    );
    assert_eq!(
        said_count(&run.said, "entered"),
        pin_count(&trace, "tick-runs"),
        "the tick did not run the state_entry the capture counts once"
    );
    assert_eq!(
        said_count(&run.said, "changed:"),
        pin_count(&trace, "tick-changed-runs"),
        "the tick ran an arrival changed the capture says it never runs"
    );

    // The two reads the capture records after the tick, and the drive's own ran
    // list — the same witness from the record's side.
    let after = run.lifecycle(&thread);
    assert_eq!(
        after.running,
        pin_bool(&trace, "tick-running"),
        "the tick did not leave the script the capture says it is"
    );
    assert_eq!(
        after.general_enable,
        pin_flag(&trace, "tick-general-enable"),
        "the tick did not write the owner's flag the capture says it did"
    );
    let driven = run
        .state(&thread)
        .expect("the session answers after the tick");
    assert!(
        driven.ran_state_entry,
        "the tick ran no state_entry: {driven:?}"
    );
    assert!(
        !driven.ran_changed,
        "the tick ran a changed the capture never runs: {driven:?}"
    );

    // The arm's signature and the flag's door: the held-fresh arm raises no
    // control call, and no act here writes the item's flag (TB454).
    assert!(
        recorder.calls().is_empty(),
        "the held-fresh arm raised a control call: {:?}",
        recorder.calls()
    );
    assert!(
        recorder.writes().is_empty(),
        "the tick wrote the item's flag: {:?}",
        recorder.writes()
    );
    thread.stop().unwrap();
}

/// The held flag's tick on a session the parcel also pauses — the pair no
/// other start here builds, `run: false` being the parcel's answer and
/// `hold: true` the stored flag's, the two figures the pin reads separately
/// (397 and 404). The gate at the held-fresh arm is `AddToRunQueue`'s own
/// (3205-3206): a script the parcel pauses is never queued, whatever posts
/// it, and the pin has a door that queues it later, `ResumeForParcel`.
/// Ferroan has no counterpart to that door — a parcel-paused session stays
/// paused for its lifetime, as `thread.rs`'s `a_paused_start_is_never_driven`
/// holds against `PhloxExecutionScheduler.cs` 2782 — so the gate refuses the
/// queue outright, and the owed `state_entry` the load posted stays owed for
/// as long as the session lives.
///
/// No capture records the pair: `stopped` is the flag's figure and
/// `parcel-paused` the parcel's, and neither scenario holds both, so the
/// figures below are held to the C# and to the neighbor test's own. The tick
/// the unpaused held script answers with `entered` answers this pair with
/// silence and a flag written, because a parcel pause does not untick the
/// owner's box and the drive the tick would have queued is refused before it
/// is asked for. What the gate costs when deleted is not visible from here
/// or from any test, for the reason the gate's comment gives; this test pins
/// the pair's figures, not the gate's deletion.
#[test]
fn a_held_script_the_parcel_pauses_is_ticked_on_and_still_runs_nothing() {
    let mut thread = ScriptThread::start().unwrap();

    let trace = scenario("stopped");
    let mut run = Side::start_with(
        &thread,
        trace.source_text(),
        0x0878_0040,
        false,
        true,
        HELD_LOCAL,
    );
    let item = run.item;

    // The pair: the flag's figure holds it and the parcel's pauses it, and
    // the load owes the `state_entry` that `start_with` asserts unrun.
    let held = run.lifecycle(&thread);
    assert!(held.loaded, "the held start kept no interpreter");
    assert!(
        held.parcel_paused,
        "the start was not the held-and-paused pair this test names: {held:?}"
    );
    assert!(
        !held.general_enable && !held.running && !held.terminated,
        "the held start's flag is not the off figure the hold carries: {held:?}"
    );
    assert!(run.said.is_empty(), "the held script said {:?}", run.said);

    // The tick: the flag is written and the pause stands. The silence is the
    // pair's figure where the unpaused held script says `entered`, and the
    // reads are the whole of the witness — the pass that applied the request
    // is the thread's own, and its drive report goes nowhere.
    assert!(
        thread.region_set_enabled(item, true).unwrap(),
        "the thread held no session for {}",
        item
    );
    run.settle(&thread);
    let after = run.lifecycle(&thread);
    assert!(
        after.parcel_paused,
        "the tick of the box unticked the parcel's pause: {after:?}"
    );
    assert!(
        after.general_enable && after.running,
        "the tick did not write the owner's flag on a script the parcel pauses: {after:?}"
    );
    assert!(
        run.said.is_empty(),
        "the parcel-paused held script said {:?} after the tick",
        run.said
    );
    thread.stop().unwrap();
}

/// The hold's other half: `ResetNow` spends the membership at 858 — "a reset of a
/// held script owes it nothing more" — ahead of `script.Reset()` (859), so a reset
/// of a held script takes the stopped arm (860) and the fresh `state_entry` it
/// posts (884) goes on the script's own queue rather than the scheduler's. The
/// tick that follows takes `StartAfterStop`'s `Waiting` arm and delivers that one
/// event; an unspent membership would take the held-fresh arm instead, which
/// queues a session and raises nothing. The witness is again the retake and not
/// the say count, for the reason the test above gives, and the witness for the
/// stopped script's reset one step earlier —
/// [`a_stopped_script_reset_stays_stopped_and_a_start_runs_state_entry_once`],
/// over `reset-while-stopped` — is the same one event, with the load's own hold in
/// place of a stop and so with the membership the stop never had.
///
/// The flag's door is held to its negative here. 866's write sits inside
/// `wasCrashed` and after both state writes, so a reset of a script the owner
/// stopped and the engine did not end writes nothing. The capture leaves the same
/// figure standing: `reset-while-stopped`'s three `*-item-flag` facts are all
/// `yes`, because no act in that scenario moves the row.
#[test]
fn a_reset_of_a_held_script_spends_its_membership_and_writes_no_flag() {
    let recorder = Arc::new(ActBridge::default());
    let bridge: Arc<dyn SceneBridge> = recorder.clone();
    let mut thread = ScriptThread::start().unwrap();
    thread.set_scene_bridge(Arc::clone(&bridge)).unwrap();

    let trace = scenario("stopped");
    let mut run = Side::start_held(&thread, trace.source_text(), 0x0878_0020, HELD_LOCAL);
    let retake = ControlCall::Retake {
        owner: SceneOwner::Part(Uuid::nil()),
        item: Some(run.item),
    };

    assert!(run.reset(&thread), "the door answered false");
    assert!(
        run.said.is_empty(),
        "the reset of a held script ran it: {:?}",
        run.said
    );
    let after = run.lifecycle(&thread);
    assert!(
        !after.general_enable && !after.running,
        "the reset of a held script started it: {after:?}"
    );
    assert!(
        !after.terminated,
        "the reset of a held script terminated it"
    );
    assert!(
        recorder.writes().is_empty(),
        "the reset of a stopped, un-crashed script wrote the item's flag: {:?}",
        recorder.writes()
    );

    // The tick spends the one `state_entry` the reset posted, and only that one —
    // and it takes `StartAfterStop`, which is the spend's own signature.
    run.set_enabled(&thread, true);
    assert_eq!(
        run.said,
        vec!["entered".to_owned()],
        "the tick after a reset of a held script did not run its state_entry once"
    );
    assert_eq!(
        recorder.calls(),
        vec![retake],
        "the tick after a reset of a held script did not take the \
         start-after-stop arm, so the reset left the membership standing"
    );
    assert!(
        recorder.writes().is_empty(),
        "the tick wrote the item's flag: {:?}",
        recorder.writes()
    );
    thread.stop().unwrap();
}

/// Q878's flag writes, the two acts the capture witnesses. `TerminateWithError`
/// (3452-3478 at Pin10 `7dbaf74dd6`) turns the owner's flag off at 3460, records
/// the reason at 3461 and writes the item's flag at 3463 — the comment at
/// 3457-3459 gives the reason, that the viewer's checkbox has to follow the
/// engine or a script the region killed still reads as running. `ResetNow`'s
/// `wasCrashed` arm (861-867) then clears the reason at 864, turns the flag on at
/// 865 and writes the item's flag at 866, "fresh, and running again"; a tick of
/// the box reaches the same arm through `ApplyEnableDisable`'s first line (2046),
/// which is the route the SL wiki's crash monitor restarts one by.
///
/// Both figures are the capture's and not only this file's bridge:
/// `killed-item-flag no` and `restart-item-flag yes`, beside
/// `killed-general-enable False` and `restart-general-enable True`, so the write
/// and the flag it agrees with come from the same pin run. The write names the
/// part it belongs to, which is the session's own `local` and the door's
/// `GetSceneObjectPart(localId)` (1002); the null part that writes nothing is
/// held from the other side by the two tests above.
#[test]
fn the_kill_writes_the_items_flag_off_and_the_reset_that_answers_it_writes_it_on() {
    let recorder = Arc::new(ActBridge::default());
    let bridge: Arc<dyn SceneBridge> = recorder.clone();
    let mut thread = ScriptThread::start().unwrap();
    thread.set_scene_bridge(Arc::clone(&bridge)).unwrap();

    let trace = scenario("crashed-then-reset");
    let mut run = Side::start_carried(&thread, trace.source_text(), 0x0878_0030, HELD_LOCAL);
    let item = run.item;
    assert_eq!(run.said, vec!["crasher up".to_owned()]);
    assert!(
        recorder.writes().is_empty(),
        "a fresh start wrote the item's flag, which was already on: {:?}",
        recorder.writes()
    );

    run.touch(&thread);
    assert_eq!(
        run.killed,
        vec![CRASH_MESSAGE.to_owned()],
        "the kill did not carry the engine's message"
    );
    assert_eq!(
        recorder.writes(),
        vec![FlagCall {
            local: HELD_LOCAL,
            item,
            running: pin_bool(&trace, "killed-item-flag"),
        }],
        "the kill did not write the item's flag the capture recorded"
    );

    run.clear_said();
    assert!(run.reset(&thread), "the door answered false");
    assert_eq!(
        run.said,
        pin_says(&trace, 0),
        "the reset of a crashed script did not run it again"
    );
    assert_eq!(
        recorder.writes(),
        vec![
            FlagCall {
                local: HELD_LOCAL,
                item,
                running: pin_bool(&trace, "killed-item-flag"),
            },
            FlagCall {
                local: HELD_LOCAL,
                item,
                running: pin_bool(&trace, "restart-item-flag"),
            },
        ],
        "the reset of a crashed script did not write the flag back on"
    );
    thread.stop().unwrap();
}

/// Q878's review FIX 2: the kill inside the load's *own* first slice, which is a
/// different door from the one above. There the kill lands in a drive of a session
/// the thread already holds, and `close_faulted` (`src/thread.rs`) writes the
/// flag; here the engine ends the script during the load's first drive, so the
/// fault arm answers before `started.insert` ever runs and writes nothing on its
/// own. The pin does not make that distinction. `TerminateWithError`
/// (`PhloxExecutionScheduler.cs` 3452-3478 at Pin10 `7dbaf74dd6`) sets the run
/// state at 3455, the engine's flag at 3460, the reason at 3461 and the item's
/// inventory flag at 3463, and only then logs (3470) and shouts (3475) — and
/// 3464-3468 says why the write is not conditional on the script having run a
/// while: the crash branch returns before its `ScriptChanged`, so a death in the
/// first slice was never dirty and the next start would find the previous asset's
/// row.
///
/// The capture's `crashed-in-entry` is that source and those figures: `llModPow`
/// with a zero modulus called directly in `state_entry`, so the kill is the load's
/// own and not a touch's. `crashed-then-reset` cannot witness the difference —
/// its `state_entry` says one line and ends, and its kill waits for a touch —
/// which is the limitation the review named, and why `entry-line-ran yes` and
/// `killed-line-after no` are recorded beside the write rather than inferred
/// from a later drive.
///
/// Four of the capture's figures have no counterpart here and are named rather
/// than pinned. `killed-run-state Killed`, `killed-terminated yes`,
/// `killed-running no` and `killed-general-enable False` all describe the
/// interpreter the pin leaves in `m_AllScripts` — added at 371-372 before the
/// first drive, and `TerminateWithError` removes nothing from it — while
/// Ferroan's fault arm answers without inserting a session, so `region_state`,
/// `region_lifecycle` and `session_state` answer `None` for the item, which is
/// what the test holds and `docs/found/Q878.md` records. `killed-on-run-queue no`
/// needs no pinning: the pin leaves the killed script off its run queue, and
/// Ferroan never puts a session it did not insert on its own. The divergence is
/// the session's and not the flag's — 3463's write is what this test pins, and
/// the capture's `entry-item-flag-before yes` beside `killed-item-flag no` is
/// its before and after.
#[test]
fn a_kill_in_the_load_s_own_first_slice_writes_the_items_flag_off_too() {
    let recorder = Arc::new(ActBridge::default());
    let bridge: Arc<dyn SceneBridge> = recorder.clone();
    let mut thread = ScriptThread::start().unwrap();
    thread.set_scene_bridge(Arc::clone(&bridge)).unwrap();

    let trace = scenario("crashed-in-entry");
    let (run, error) = Side::start_ended(&thread, trace.source_text(), 0x0878_0060, HELD_LOCAL);
    let item = run.item;

    // The kill is the load's answer, and it carries the engine's message the same
    // way the later drive's does.
    assert!(
        matches!(error, ScheduleError::Engine(_)),
        "the first drive's kill answered something other than the engine's error: {error:?}"
    );
    assert_eq!(
        run.killed,
        vec![CRASH_MESSAGE.to_owned()],
        "the kill did not carry the engine's message"
    );
    assert_eq!(!run.shouted.is_empty(), pin_bool(&trace, "killed-shout"));
    assert!(
        run.shouted
            .iter()
            .any(|shout| shout.contains(CRASH_MESSAGE)),
        "the kill's shout, carrying the engine's message, is not among {:?}",
        run.shouted
    );

    // The load ran up to the call that ends it and no further, which is what makes
    // this the first slice's kill and not a later drive's.
    assert_eq!(
        run.said,
        vec!["crasher up".to_owned()],
        "the load's first slice did not say exactly the line before the kill"
    );
    assert!(
        pin_bool(&trace, "entry-line-ran"),
        "the capture does not record the line before the kill running"
    );
    assert_eq!(
        run.said.iter().any(|text| text == "after"),
        pin_bool(&trace, "killed-line-after"),
        "the line after the call that ends the script ran"
    );

    // The FIX: the write, before the shout, with the part the session carried.
    assert_eq!(
        recorder.writes(),
        vec![FlagCall {
            local: HELD_LOCAL,
            item,
            running: pin_bool(&trace, "killed-item-flag"),
        }],
        "the kill in the load's first slice did not write the item's flag the \
         capture recorded (PhloxExecutionScheduler.cs 3463)"
    );

    // The session's own divergence, stated rather than asserted against the pin:
    // the fault arm answers without inserting, so all three reads that would
    // answer it find nothing, and the capture's interpreter figures have no
    // counterpart here to be pinned against.
    assert!(
        thread.region_state(item).unwrap().is_none(),
        "the faulted load left a session behind, which no read here claims"
    );
    assert!(
        thread.region_lifecycle(item).unwrap().is_none(),
        "the faulted load answers a lifecycle it never inserted"
    );
    assert!(
        thread.session_state(item).unwrap().is_none(),
        "the faulted load answers a session state it never inserted"
    );
    thread.stop().unwrap();
}

/// The other half of FIX 2's "keeping compilation refusals distinct": a source the
/// compiler refuses never reaches a drive, so there is no kill and no write. The
/// pin's `StateLoadFailed` arm (376-381) sets the local disable, holds the run
/// state at `Waiting` and returns before `TerminateWithError` is ever reached,
/// and so writes no item flag — while Ferroan's `fault.killed` gate keeps the two
/// apart for the same reason. A rule that wrote on every refused load would pass
/// the test above and fail here.
#[test]
fn a_compilation_refusal_of_a_load_writes_no_item_flag() {
    let recorder = Arc::new(ActBridge::default());
    let bridge: Arc<dyn SceneBridge> = recorder.clone();
    let mut thread = ScriptThread::start().unwrap();
    thread.set_scene_bridge(Arc::clone(&bridge)).unwrap();

    // No capture records this: the pin's harness starts an item whose script
    // compiles, and a refused load is the region's own admission rather than a
    // scenario `tools/region-trace-oracle` can run. The figure held is the C#'s,
    // at 376-381.
    let (run, error) = Side::start_ended(
        &thread,
        "default { state_entry() { llNoSuchFunctionHere(); } }",
        0x0878_0061,
        HELD_LOCAL,
    );
    assert!(
        matches!(error, ScheduleError::Engine(_)),
        "the refused load answered something other than the engine's error: {error:?}"
    );
    assert!(
        run.said.is_empty() && run.killed.is_empty(),
        "a refused load ran a line or was killed rather than refused: said {:?}, killed {:?}",
        run.said,
        run.killed
    );
    assert!(
        recorder.writes().is_empty(),
        "a compilation refusal wrote the item's flag, which the pin's \
         StateLoadFailed arm (376-381) never does: {:?}",
        recorder.writes()
    );
    thread.stop().unwrap();
}

/// The document door's own write. FIX 2 put the kill's flag write in
/// `Command::RegionStart` and in `Command::RegionStartDocument`, and the two
/// witnesses above drive only the first arm: the second is the same code for the
/// same reason and had no run of its own, so deleting its block left every test
/// in this file green. This is that run.
///
/// A restored start runs on the script thread's document command, and a script
/// the engine ends inside its own first drive there is the pin's
/// `TerminateWithError` on a script with no saved state — the pin's reader
/// deletes the state file and runs the fresh default start
/// (`XMRInstCtor.cs` 376-440), which an empty document takes here as well — so
/// 3463's write is the same write, the gate on `fault.killed` the same gate, and
/// the order ahead of the shout the same.
///
/// No capture records a document start that faults: the pin's harness starts an
/// item whose saved state imports, and a faulted restore is the region's own.
/// The source is the capture's `crashed-in-entry` and the flag figure is its
/// `killed-item-flag no`; what no capture carries is held from the C#, at 3463
/// and 376-440.
#[test]
fn a_faulted_document_start_writes_the_items_flag_off_too() {
    let recorder = Arc::new(ActBridge::default());
    let bridge: Arc<dyn SceneBridge> = recorder.clone();
    let mut thread = ScriptThread::start().unwrap();
    thread.set_scene_bridge(Arc::clone(&bridge)).unwrap();

    let trace = scenario("crashed-in-entry");
    let item = Uuid::from_u128(0x0878_0062);
    let (tx, rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let (done_tx, done_rx) = mpsc::channel();
    thread.set_region_clock(Some(T0)).unwrap();
    thread
        .region_start_document_async(
            item,
            Uuid::from_u128(0x0878_0062u128.wrapping_add(0x0878_0000)),
            trace.source_text().as_bytes(),
            // No saved state: the pin's reader runs the fresh default start on
            // an empty or deleted state file, and so does this door.
            &[],
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            HELD_LOCAL,
            None,
            Box::new(move |result| {
                let _ = done_tx.send(result);
            }),
        )
        .expect("the document start was admitted");
    let error = done_rx
        .recv()
        .expect("the thread answered the document start")
        .expect_err("the crasher must end the document start");
    assert!(
        matches!(error, ScheduleError::Engine(_)),
        "the document start answered something other than the engine's error: {error:?}"
    );

    // The kill is the start's own and not a later drive's, and it carries the
    // engine's message the same way the plain door's does.
    let mut said = Vec::new();
    let mut shouted = Vec::new();
    let mut killed = Vec::new();
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(says) => {
                for say in says {
                    let text = String::from_utf8_lossy(&say.message).into_owned();
                    if say.channel == DEBUG_CHANNEL {
                        shouted.push(text);
                    } else {
                        assert_eq!(say.channel, 0, "the script spoke off channel 0");
                        said.push(text);
                    }
                }
            }
            RegionNote::Killed { message } => killed.push(message),
            RegionNote::Ran(_) => {}
            RegionNote::Fault(message) => {
                panic!("the document start faulted without a kill: {message}")
            }
        }
    }
    assert_eq!(
        killed,
        vec![CRASH_MESSAGE.to_owned()],
        "the document start did not carry the engine's message as its kill"
    );
    assert!(
        shouted.iter().any(|shout| shout.contains(CRASH_MESSAGE)),
        "the kill's shout, carrying the engine's message, is not among {shouted:?}"
    );

    // The FIX: the document arm's write, with the part the start carried, ahead
    // of the shout as 3463 is ahead of 3475.
    assert_eq!(
        recorder.writes(),
        vec![FlagCall {
            local: HELD_LOCAL,
            item,
            running: pin_bool(&trace, "killed-item-flag"),
        }],
        "the kill in a document start's first slice did not write the item's \
         flag the capture recorded (PhloxExecutionScheduler.cs 3463)"
    );
    assert_eq!(
        said,
        vec!["crasher up".to_owned()],
        "the document start did not run the load's own first slice"
    );

    // The session's divergence, held as the plain door's is: the fault arm
    // answers without inserting, so the reads that would answer a session find
    // nothing. `docs/found/Q878.md` records it.
    assert!(
        thread.region_state(item).unwrap().is_none(),
        "the faulted document start left a session behind, which no read here claims"
    );
    thread.stop().unwrap();
}
