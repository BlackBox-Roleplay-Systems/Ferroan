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
//!   `ApplyEnableDisable`'s stop arm (2062-2075): one of two scripts in a prim
//!   is stopped and the other keeps running. A rule that stopped every script
//!   in the prim, or that stopped the session instead of its runs, is red here.
//! * **`state_entry` runs again after the reset** —
//!   [`a_reset_of_a_running_script_runs_state_entry_again`] and
//!   [`a_stopped_script_reset_stays_stopped_and_a_start_runs_state_entry_once`],
//!   over `ResetNow` (841-902) and the pin's own
//!   `Tests/InWorldz.Phlox.Tests/StoppedScriptResetTests.cs`.
//! * **a pending enable answers first** — `GetScriptRunning`'s own order
//!   (924-940). Ferroan's command loop takes one command per pass and applies a
//!   request before it drops the entry, so a read taken from outside a drive
//!   always sees the applied flag; the window itself is held by the unit test
//!   beside [`RegionHeld::running`] in `src/thread.rs`, where a session can be
//!   read with a request recorded over a flag that disagrees with it, and by the
//!   pin's own harness, which stops its scheduler and pumps `DoWork` by hand.
//! * **a crashed script is reset and runs** —
//!   [`a_crashed_script_stays_terminated_and_a_reset_starts_it`], over
//!   `TerminateWithError` (3452-3476) and `ResetNow`'s `wasCrashed` arm
//!   (862-868), which is the route the SL wiki's crash monitor restarts one by.
//!
//! The kill's own readout is the decision Q799's brief settled: a script the
//! engine ended keeps its session, so `region_state` still answers it. That
//! changes what the recording Q336 replays holds, and
//! [`the_killed_session_still_answers_region_state`] is where the change is
//! written down.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, EngineLayout, RegionEvent, RegionNote, RegionSink,
    RegionStart, ScriptLifecycle, ScriptThread, StartRouting,
};
use uuid::Uuid;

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

/// The script every lifecycle test drives: a global that counts, said from
/// `state_entry` and moved on by a touch. The same shape the pin's own
/// `StoppedScriptResetTests.cs` uses, so a reset's fresh globals read `up 1`
/// and not `up 2` on either side.
const TALKER: &str = r#"integer n;
default {
    state_entry() { n = n + 1; llSay(0, "up " + (string)n); }
    touch_start(integer t) { n = n + 10; llSay(0, "n " + (string)n); }
}"#;

/// A script the engine ends with an error on a touch. `llModPow`'s zero
/// modulus throws on the pin's first statement (`LSLSystemAPI.cs` 1518-1527),
/// so the run state the script reaches is the one `TerminateWithError`
/// (3452-3476) writes. The call sits in `touch_start` and not in
/// `state_entry` because the session has to be held and driven once before the
/// kill: a start whose first drive faults has no session to keep, the open's
/// own record is dropped with it, and the kill leaves as the start's `Err`
/// alone. `docs/found/Q799.md` records that divergence.
const CRASHER: &str = r#"default {
    state_entry() { llSay(0, "crasher up"); }
    touch_start(integer t) {
        llSay(0, "touching");
        llModPow(1, 1, 0);
        llSay(0, "after");
    }
}"#;

/// The message the kill carries, which `TerminateWithError` records as the
/// script's `TerminatedReason` (3458): the .NET `DivideByZeroException` text
/// the pin's throw gives.
const CRASH_MESSAGE: &str = "Attempted to divide by zero.";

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
                true,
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
                RegionNote::Fault(message) => panic!("the session faulted without a kill: {message}"),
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
/// the sibling keeps running. `ApplyEnableDisable`'s stop arm (2062-2075) takes
/// the one script off the run queue and turns its own flag off; nothing here is
/// a property of the prim, so a rule that stopped both, or that stopped the
/// thread's whole held set, fails on the sibling's `n 11`.
#[test]
fn the_stopped_sibling_goes_quiet_and_its_sibling_keeps_running() {
    let mut thread = ScriptThread::start().unwrap();
    let mut first = Side::start(&thread, TALKER, 0x0799_0001);
    let mut second = Side::start(&thread, TALKER, 0x0799_0002);
    assert_eq!(first.said, vec!["up 1".to_owned()]);
    assert_eq!(second.said, vec!["up 1".to_owned()]);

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
        vec!["up 1".to_owned(), "n 11".to_owned()],
        "the sibling stopped with its stopped neighbour"
    );
    assert_eq!(
        second.said,
        vec!["up 1".to_owned()],
        "the stopped script spoke after its stop"
    );

    // The four reads. The stopped script is still loaded and still held, its
    // flag is off and its neighbour's is on. `IsParcelPaused` is false on both:
    // the parcel is not what stopped this one.
    let stopped = second.lifecycle(&thread);
    assert!(stopped.loaded, "a stopped script is not loaded");
    assert!(
        !stopped.running,
        "the stop did not answer through GetScriptRunning"
    );
    assert!(
        !stopped.general_enable,
        "the stop did not turn the owner's flag off"
    );
    assert!(!stopped.terminated, "a stop is not a termination");
    assert!(!stopped.parcel_paused, "a stop is not a parcel pause");
    let sibling = first.lifecycle(&thread);
    assert!(
        sibling.running && sibling.general_enable,
        "the sibling was stopped with its neighbour"
    );
    // The session stays held while it is stopped, as the pin's interpreter stays
    // in `m_AllScripts`: `IsLoaded` answers and the last record still reads.
    assert!(
        thread.region_state(second.item).unwrap().is_some(),
        "the stopped script's session was dropped"
    );
    thread.stop().unwrap();
}

/// `ResetNow` on a script that is running (841-902): the engine's half runs, the
/// globals go back and a fresh `state_entry` runs once over them, so the count
/// reads `up 1` and not `up 2`. This is the pin's
/// `ViewerResetOfARunningScriptStillRestartsIt`.
#[test]
fn a_reset_of_a_running_script_runs_state_entry_again() {
    let mut thread = ScriptThread::start().unwrap();
    let mut run = Side::start(&thread, TALKER, 0x0799_0010);
    assert_eq!(run.last_said(), Some("up 1"));
    run.touch(&thread);
    assert_eq!(run.last_said(), Some("n 11"));
    assert!(run.lifecycle(&thread).running);

    assert!(run.reset(&thread), "the door answered false for a held session");

    assert_eq!(
        run.said,
        vec!["up 1".to_owned(), "n 11".to_owned(), "up 1".to_owned()],
        "the reset did not run a fresh state_entry over the script's own globals"
    );
    let lifecycle = run.lifecycle(&thread);
    assert!(
        lifecycle.running,
        "a reset of a running script left it stopped"
    );
    assert!(!lifecycle.terminated);
    assert!(run.killed.is_empty());
    thread.stop().unwrap();
}

/// The pin's `ARunningScriptStartedAfterAResetWhileStoppedRunsStateEntryOnce`: a
/// reset of a stopped script resets it and leaves it stopped — no
/// `state_entry` — and the tick of Running then runs the queued one once, from
/// fresh globals. `ResetNow`'s `wasStopped` arm (857-890) is the first half and
/// `ApplyEnableDisable`'s enable arm (2050-2060) the second.
#[test]
fn a_stopped_script_reset_stays_stopped_and_a_start_runs_state_entry_once() {
    let mut thread = ScriptThread::start().unwrap();
    let mut run = Side::start(&thread, TALKER, 0x0799_0020);
    run.touch(&thread);
    assert_eq!(run.last_said(), Some("n 11"));

    run.set_enabled(&thread, false);
    let stopped = run.lifecycle(&thread);
    assert!(!stopped.running && !stopped.general_enable, "the stop did not take");
    assert!(stopped.loaded, "a stopped script is not loaded");

    assert!(run.reset(&thread), "the door answered false");
    assert_eq!(
        run.said,
        vec!["up 1".to_owned(), "n 11".to_owned()],
        "a reset of a stopped script ran a state_entry"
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
        vec!["up 1".to_owned(), "n 11".to_owned(), "up 1".to_owned()],
        "the start did not run the state_entry the reset queued, once, over \
         the globals the reset cleared"
    );
    assert!(
        run.lifecycle(&thread).running,
        "the start did not answer running"
    );
    thread.stop().unwrap();
}

/// The engine's kill and the reset that answers it. `TerminateWithError`
/// (3452-3476) writes the run state, turns the flag off, records the reason and
/// leaves the interpreter in `m_AllScripts`; `ResetNow`'s `wasCrashed` arm
/// (862-868) clears the reason, turns the flag on and re-queues, which is the
/// route the SL wiki's crash monitor restarts a crashed script by.
#[test]
fn a_crashed_script_stays_terminated_and_a_reset_starts_it() {
    let mut thread = ScriptThread::start().unwrap();
    let mut run = Side::start(&thread, CRASHER, 0x0799_0030);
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

    // Decision 1: the session the engine ended keeps its place, so the four
    // reads answer it.
    let ended = run.lifecycle(&thread);
    assert!(ended.loaded, "a terminated script is not loaded");
    assert!(ended.terminated, "IsTerminated does not answer the kill");
    assert!(
        !ended.running && !ended.general_enable,
        "TerminateWithError's flag is still on"
    );

    assert!(run.reset(&thread), "the door answered false");
    assert_eq!(
        run.said,
        vec![
            "crasher up".to_owned(),
            "touching".to_owned(),
            "crasher up".to_owned(),
        ],
        "the reset of a crashed script did not run it again"
    );
    let restarted = run.lifecycle(&thread);
    assert!(
        !restarted.terminated,
        "the reset left the termination reason standing"
    );
    assert!(
        restarted.running && restarted.general_enable,
        "the reset of a crashed script left it stopped"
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
    let mut thread = ScriptThread::start().unwrap();
    let mut run = Side::start(&thread, CRASHER, 0x0799_0040);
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