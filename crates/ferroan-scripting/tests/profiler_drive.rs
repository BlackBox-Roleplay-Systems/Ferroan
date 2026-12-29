// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q509b (P4.G12.12c) the event-boundary sample, driven through the production
//! drive.
//!
//! The pin folds the profiler peak at three points and nowhere else: at the
//! event boundary — `PhloxExecutionScheduler.StartEvent`'s `// Event boundary`
//! call at Pin10 `7dbaf74dd6` — and inside `llScriptProfiler` and
//! `llGetSPMaxMemory`. `StartEvent`'s one call site is the event queue's pop
//! for a script whose run state is `Waiting` (1847-1858). Anything else the
//! queue reaches is `QueueEvent`'d (1866-1868) and delivered later by
//! `TransitionToWait`'s drain (1542-1545) or `DeliverNextQueuedEvent`
//! (2203-2204), both of which call `DoEvent` and sample nothing, and `DoEvent`
//! sets `Running` (RuntimeState.cs 467) so the next pop of the same pass
//! queues too.
//!
//! Ferroan carries the boundary fold as one call site in `drive_region_start`,
//! taken at a handler start the pin reaches with the script `Waiting`: the
//! drive's first start, which needs no handler in flight *and* a posted
//! delivery the host made from the scheduler's own pop rather than out of the
//! session's held window, and the first handler of a state change, whose
//! `StateChangePrep` sets `Waiting` again (RuntimeState.cs 529). It is not
//! taken at a resume, and not at a start the pin reaches from a drain — which
//! includes a drain that begins a drive of its own, where nothing is in flight
//! either and the window's queue is the only thing that tells the two apart.
//! The recording witnesses the drain half — its
//! `sp_drop` line is an open drive's `changed` after the `state_entry` that
//! turned profiling on and stored a large global, and the pin answers the peak
//! with nothing stored (`fixtures/script-oracle/script-profiler.lsl` 127) —
//! and the tests here witness the rest through the engine.
//!
//! Nothing else in the item witnesses that call site. The runtime and entry
//! tests reach `SharedRuntime::sample_memory_peak` and
//! `ferroan_sample_memory_peak` directly from Rust, so the drive's own
//! `if (start_event_pending) { ... }` block is not on their path at all; the
//! recording only ever shows a boundary that does not fold. These tests drive
//! the call site through the engine instead — a real session on the script
//! thread's bound engine, posted through [`ScriptThread::region_post`], the
//! entry the region's delivery runs — and read the peak back off the session's
//! runtime mark with `SharedRuntime::memory_peak` at a zero reading, which
//! folds nothing and so answers the standing figure. A script cannot witness a
//! boundary fold from inside, because `llGetSPMaxMemory` folds on its own
//! reading, so the witness is always that external read.
//!
//! The peak is a high-water mark of the engine's live VM bytes
//! (`Script::getUsedMemory`, the reachable-allocation count beside the charged
//! bytecode) and this engine's figure does not fall within a run, so every
//! witness here is a figure that moves rather than one that falls:
//! `state_entry` turns profiling on, which resets the peak to the usage at
//! that instant, and then holds a hoard that leaves the usage well above it.
//! What each test reads is which handler start folded that hoard, and which
//! did not.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use ferroan_scripting::{
    CHANGED_REGION_START, EngineLayout, RanEvent, RegionEvent, RegionNote, RegionSink, RegionStart,
    SceneAnswer, SceneBridge, SceneCall, ScriptThread, SessionId, StartRouting,
};
use uuid::Uuid;

/// The hoard's shape: strings of 64 characters held in one list — some 75 live
/// Lua bytes a chunk, so the counts below stand tens of kilobytes above any
/// figure the engine's own bookkeeping moves between two readings, and far
/// under the 131072-byte limit the engine charges against, so a script is never
/// killed for it.
const HOARD_CHUNK: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
const HOARD_COUNT: i32 = 400;

/// The two hoards of the state-exit test, named for the handlers that hold
/// them. The first is what the touching handler holds when it asks for the
/// change; the second is what the departing state's `state_exit` adds before
/// the new state's first handler would start. Together they stand well over
/// 40 kB, which is the difference the test reads.
const HOARD_TOUCH_COUNT: i32 = 250;
const HOARD_EXIT_COUNT: i32 = 450;

/// The margin the readings that must move are separated by. A hoard stands
/// some 30 kB above the figure the `llScriptProfiler(1)` call reset the peak
/// to, and that figure is the one a start that folds nothing leaves, so a fold
/// clears this by a wide margin and one that does not happen — or happens at
/// the wrong handler — does not.
const FOLD_MARGIN: i32 = 10_000;

/// The tolerance the state-exit test's two sessions are compared within. The
/// two scripts differ by one handler's declaration and nothing else that the
/// engine charges, so their peaks agree to well under a kilobyte; the
/// difference the test refuses is the second hoard, some 34 kB.
const DRAIN_TOLERANCE: i32 = 8_192;

/// How long the state-exit-behind-a-sleep test waits for its session to
/// settle. The sleep is 400 ms and the timer that posts the head behind it
/// fires at 50 ms, so the wait is eight times the sleep and a session that
/// never settles is a hang the test reports rather than one it waits for.
const SETTLE_WAIT: Duration = Duration::from_secs(10);

/// The iteration count [`SLICE_CAP_SCRIPT`]'s loop runs, and the band it sits
/// in. The handler has to end on the drive's **last** slice for the head
/// queued behind it to be left there, and a drive is `kRegionStartSlices` 8
/// windows of `kRegionStartWorkQuanta` work-clock reads each
/// (`docs/limits/script.region-start-slices.md`), so the handler's completion
/// has to land inside one window out of eight. The band is therefore about an
/// eighth of the drive's budget wide and no wider can be, and the count below
/// is measured against both of its edges rather than placed in the middle of
/// them by eye. Measured at the tip this test was written on, on the one
/// source below and the hoard of `HOARD_COUNT` chunks, reading the peak after
/// the queued event is delivered:
///
/// | iterations | the drive that resumed the handler | peak after the delivery |
/// | ---------- | ----------------------------------- | ----------------------- |
/// | 54,000     | ends inside the drive               | held                    |
/// | 55,000     | ends inside the drive               | held                    |
/// | 55,250     | ends inside the drive               | held                    |
/// | **55,500** | **ends at the cap, the head left**  | **folded**              |
/// | 60,000     | ends at the cap, the head left      | folded                  |
/// | 63,500     | ends at the cap, the head left      | folded                  |
/// | 63,750     | ends inside the drive               | held                    |
/// | 64,000     | the handler still in flight         | held                    |
/// | 65,000     | the handler still in flight         | held                    |
///
/// The low edge is therefore between 55,250 and 55,500 and the high one
/// between 63,500 and 63,750 in the debug profile, and the release profile and
/// the release profile under `-C overflow-checks=on` read the same two edges
/// to within 250 iterations on each side. `SLICE_LOOP_COUNT` sits 8 percent
/// above the low edge and 6 percent below the high one, and it is the count
/// the independent review measured the rise at on 27 December 2026.
///
/// The margins are what keep the test from reddening on the wrong thing: a
/// count on an edge would flip on any change to the compiled loop's safepoint
/// density rather than on the carry. They are not wide enough to carry it
/// alone, which is why the test reads the drives' completions as well as the
/// peak — outside the band the peak holds for a different reason, the head
/// having been delivered inside the drive or the handler having been still in
/// flight at the cap, and a reading that only said the peak held would pass
/// either way. The completions say which of the three happened.
const SLICE_LOOP_COUNT: usize = 60_000;

/// One hoard of `count` chunks, spliced into a script at a `HOARD*` marker.
/// `suffix` names the loop's two locals, so a script can hold two hoards in
/// two handlers of one state without declaring either twice.
fn hoard_n(count: i32, suffix: &str) -> String {
    format!(
        "integer i{suffix};\n\
         string chunk{suffix};\n\
         for (i{suffix} = 0; i{suffix} < {count}; ++i{suffix}) {{\n\
         chunk{suffix} = \"{HOARD_CHUNK}\";\n\
         keep += [chunk{suffix} + (string)i{suffix}];\n\
         }}"
    )
}

/// The script the first test drives. `state_entry` turns profiling on — the
/// pin's reset-on-from-off puts the peak at the usage of that instant — and
/// then holds the hoard, so every figure the engine answers after that point
/// stands above the peak the start left. `changed` is the open drive's second
/// handler start and holds nothing: it is the handler an unconditional boundary
/// sample would fold at, after the hoard, and so it is what tells the pin's pop
/// apart from a sample at every handler start. `touch_start` is the posted
/// drive's handler and holds nothing either, so the figure the peak answers
/// after the post is the boundary sample's and not the handler's own.
const HOARD_SCRIPT: &str = r#"
list keep;

default {
    state_entry() {
        llScriptProfiler(1);
        HOARD
    }

    changed(integer change) {
    }

    touch_start(integer count) {
    }
}
"#;

/// The second script: the hoard is built inside the posted handler instead, and
/// the handler changes state, so the same posted drive starts a second handler
/// — `hoarded`'s `state_entry` — after the usage has moved. The departing state
/// has no `state_exit`, so that second handler is the first of the two the
/// change posted and the pin's next pop starts it through `StartEvent`.
const STATE_CHANGE_SCRIPT: &str = r#"
list keep;

default {
    state_entry() {
        llScriptProfiler(1);
    }

    touch_start(integer count) {
        HOARD
        state hoarded;
    }
}

state hoarded {
    state_entry() {
    }
}
"#;

/// The same change made from the load's own drive rather than from a posted
/// handler. `state_entry` turns profiling on, holds the hoard and asks for the
/// change; `StateChangePrep` leaves the script `Waiting`, so the pin's next pop
/// starts the new state's first handler through `StartEvent` and folds the
/// global the change was made from. The globals survive the change — the
/// nulling is `Reset`'s, not `StateChangePrep`'s (RuntimeState.cs 440-444, 529)
/// — so what the fold reads is the hoard.
const STATE_CHANGE_OUT_OF_LOAD: &str = r#"
list keep;

default {
    state_entry() {
        llScriptProfiler(1);
        HOARD
        state hoarded;
    }

    changed(integer change) {
    }
}

state hoarded {
    state_entry() {
    }
}
"#;

/// The control for the script above: the same script without the state change,
/// so its open drive runs the handlers the pin's drains reach and folds none of
/// them. Its peak is the figure `llScriptProfiler(1)` reset the peak to, and
/// the test's peak is that figure plus the hoard.
const STATE_CHANGE_OUT_OF_LOAD_CONTROL: &str = r#"
list keep;

default {
    state_entry() {
        llScriptProfiler(1);
        HOARD
    }

    changed(integer change) {
    }
}
"#;

/// The state-exit test's script. The touching handler holds the first hoard and
/// asks for the change, and the departing state's `state_exit` holds the second:
/// the pin's next pop starts `state_exit` through `StartEvent` and folds the
/// first, `DoEvent` leaves the script `Running`, and the new state's
/// `state_entry` is then queued behind it and delivered by the drain with no
/// sample. Both handler starts fall inside the one posted drive here, which is
/// what tells a flag that is the drive's apart from one that is the run state's.
const STATE_EXIT_SCRIPT: &str = r#"
list keep;

default {
    state_entry() {
        llScriptProfiler(1);
    }

    state_exit() {
        HOARD_EXIT
    }

    touch_start(integer count) {
        HOARD_TOUCH
        state hoarded;
    }

    changed(integer change) {
    }
}

state hoarded {
    state_entry() {
    }
}
"#;

/// The control: the same change out of the same handler, but the departing
/// state carries no `state_exit`, so the engine pends nothing for it and the
/// pin's next pop starts the new state's `state_entry` through `StartEvent`.
/// That start folds the first hoard, which is the figure both sessions must
/// answer.
const STATE_EXIT_SCRIPT_CONTROL: &str = r#"
list keep;

default {
    state_entry() {
        llScriptProfiler(1);
    }

    touch_start(integer count) {
        HOARD_TOUCH
        state hoarded;
    }

    changed(integer change) {
    }
}

state hoarded {
    state_entry() {
    }
}
"#;

/// The last test's script: a handler the drive parks, and a timer whose event
/// is posted while it is parked. The timer is armed by the load's own drive,
/// which completes, so the wake is on the heap before the touch parks the
/// session; it fires at 50 ms and the handler's sleep ends at 400 ms, so the
/// head is in the queue when the drive that resumes the handler is entered.
/// `timer()` disarms at once, so the re-arm a delivered timer event carries
/// does not post a second head behind the reading.
const TIMER_BEHIND_A_SLEEP: &str = r#"
list keep;

default {
    state_entry() {
        llScriptProfiler(1);
        llSetTimerEvent(0.05);
    }

    touch_start(integer count) {
        HOARD
        llSleep(0.4);
    }

    timer() {
        llSetTimerEvent(0.0);
    }

    changed(integer change) {
    }
}
"#;

/// The queued-event test's script. `state_entry` turns profiling on, holds the
/// hoard and then sleeps, so the load's own drive returns with the handler still
/// parked and the session unfinished — the moment a post is `QueueEvent`'d
/// rather than started. `touch_start` exists so the post has a handler to be
/// dropped for having none, and holds nothing: what the test reads is which
/// handler start folded the hoard the parked one left standing.
///
/// The sleep is longer than the 400 ms the timer test uses, by enough that the
/// post below is made against a session that is still parked on a loaded host: a
/// wake that fired first would deliver the touch at the pin's `Waiting` pop,
/// where the fold is the right answer, and the test would read red for the wrong
/// reason. The settle's ten-second cap leaves room for it.
const SLEEP_QUEUED_SCRIPT: &str = r#"
list keep;

default {
    state_entry() {
        llScriptProfiler(1);
        HOARD
        llSleep(2.0);
    }

    touch_start(integer count) {
    }
}
"#;

/// The slice-cap test's script, at the `SLICE_LOOP` count.
///
/// `state_entry` turns profiling on and holds nothing, so the peak standing
/// after the load is the figure the `llScriptProfiler(1)` reset put it at and
/// no later fold has moved. The touching handler sleeps, then holds the hoard,
/// then runs a counted loop. Each of the three is there for one reason: the
/// sleep parks the drive, so a post made against the parked session is the
/// pin's queued event and not a start; the hoard puts the usage tens of
/// kilobytes above the peak, which is what a fold would read; and the loop is
/// what carries the handler to the drive's last slice, the only way to leave a
/// head queued behind a handler that has run to its end. `changed` holds
/// nothing, so what the peak answers after the queued event is delivered is
/// the hoard's figure if that delivery folded and the load's figure if it did
/// not.
const SLICE_CAP_SCRIPT: &str = r#"
list keep;

default {
    state_entry() {
        llScriptProfiler(1);
    }

    touch_start(integer count) {
        llSleep(0.4);
        HOARD
        integer j;
        integer n;
        for (j = 0; j < SLICE_LOOP; ++j) { n += j; }
    }

    changed(integer change) {
    }
}
"#;

/// The cancelled-timer test's script, at the `SLICE_LOOP` count.
///
/// The touching handler arms a 50 ms timer before the 400 ms sleep, holds the
/// hoard, runs the counted loop and then cancels the timer, so the timer's wake
/// fires while the handler is parked and its event waits in the queue behind the
/// head the resuming drive is handed — the [`TIMER_BEHIND_A_SLEEP`] shape, with
/// the cancellation added. The loop carries the handler to the drive's last
/// slice, the same band [`SLICE_CAP_SCRIPT`] sits in, so the drive ends at the
/// cap with the queued timer still there and the handler's cancel request
/// recorded. `timer()` is empty and never runs: the pin's `SetTimer` removes the
/// pending timer event inside the call (PhloxExecutionScheduler.cs 1248 at
/// Pin10) and the host applies the request after the drive, so the event the cap
/// left is gone before any later drive reaches it. `changed` holds nothing, so
/// what the peak answers after each post is the hoard's figure if that delivery
/// folded and the load's figure if it did not.
const CANCELLED_TIMER_SCRIPT: &str = r#"
list keep;

default {
    state_entry() {
        llScriptProfiler(1);
    }

    touch_start(integer count) {
        llSetTimerEvent(0.05);
        llSleep(0.4);
        HOARD
        integer j;
        integer n;
        for (j = 0; j < SLICE_LOOP; ++j) { n += j; }
        llSetTimerEvent(0.0);
    }

    timer() {
    }

    changed(integer change) {
    }
}
"#;

/// The routing these starts carry: no stored choice, on a region with the
/// shipped ini's layout. None of these scripts carries a `//YEngine:` header,
/// so the routing never decides anything here.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// The scene-call answerer a run with no frame behind it carries.
///
/// The start installs the drive context only when it carries a bridge and an
/// owner, and the drive context is what the profiler entries and the boundary
/// sample read, so a run started without a bridge folds nothing at all and
/// every reading here answers zero. None of these scripts makes a scene call:
/// one that did arrives here and is refused, the honest answer for a run with
/// no frame behind it.
struct NoFrame;

impl SceneBridge for NoFrame {
    fn call(&self, _call: SceneCall) -> SceneAnswer {
        SceneAnswer::Failed("a run with no frame answers no scene call".into())
    }
}

/// One session on one thread: the thread, the notes it handed over, the
/// event completions those notes carried one drive at a time, and the item
/// every reading is taken for.
struct Session {
    thread: ScriptThread,
    notes: Receiver<RegionNote>,
    item: Uuid,
    drives: std::cell::RefCell<Vec<Vec<(RanEvent, bool)>>>,
}

impl Session {
    /// The session rezzed and started, as the region frame rezzes it: a bridge
    /// on the thread first, so the start carries one, and the start drive runs
    /// inside the call.
    fn start(template: &str, tag: u128) -> Session {
        let thread = ScriptThread::start().unwrap();
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let item = Uuid::from_u128(tag);
        let asset = Uuid::from_u128(tag.wrapping_add(0x509b_0000));
        // The longest markers first: a bare `HOARD` would otherwise eat the
        // prefix of `HOARD_TOUCH` and `HOARD_EXIT`.
        let source = template
            .replace("HOARD_TOUCH", &hoard_n(HOARD_TOUCH_COUNT, "t"))
            .replace("HOARD_EXIT", &hoard_n(HOARD_EXIT_COUNT, "e"))
            .replace("HOARD", &hoard_n(HOARD_COUNT, ""))
            .replace("SLICE_LOOP", &SLICE_LOOP_COUNT.to_string());
        thread.set_scene_bridge(Arc::new(NoFrame)).unwrap();
        thread
            .region_start(
                item,
                asset,
                source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                routing(),
                None,
            )
            .unwrap();
        Session {
            thread,
            notes: rx,
            item,
            drives: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// The session's peak at a zero reading: the reader folds nothing at 0, so
    /// this answers the standing figure and not one this call raised.
    fn peak(&self) -> i32 {
        self.take_notes();
        self.thread
            .shared_runtime()
            .memory_peak(SessionId::Item(self.item), 0)
            .expect("the region start published the session's mark")
    }

    /// One touch, posted the way the region's delivery posts it: the entry the
    /// pin's `PostTouchEvent` feeds and the scheduler delivers from its queue's
    /// pop, which is the drive the boundary sample is about.
    fn touch(&self) {
        self.thread
            .region_post(self.item, RegionEvent::TouchStart)
            .unwrap();
    }

    /// Wait for the session's last drive to settle, as the region's pump does,
    /// and answer its report. A session the engine parked — on a sleep, or on
    /// the drive's slice cap — reports `finished` false until the drive that
    /// takes it to its end, which is the wait the timer-behind-a-sleep test
    /// needs; a session that never settles is a hang, not a slow answer.
    fn settle(&self) -> RegionStart {
        let deadline = Instant::now() + SETTLE_WAIT;
        loop {
            let state = self
                .thread
                .region_state(self.item)
                .expect("the region start published the session")
                .expect("the session is still held");
            if state.finished {
                self.take_notes();
                return state;
            }
            assert!(
                Instant::now() < deadline,
                "the session never settled: {:?}",
                state.ran
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Drain the notes, failing on anything but the two benign shapes: a say
    /// this session's scripts never make, and a fault or a kill, either of
    /// which would leave the peak answering for a session the engine stopped.
    /// A drive's completions are kept rather than dropped: they are the only
    /// outside record of which drive completed which event, and the cap test
    /// below reads that record.
    fn take_notes(&self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(_) => {}
                RegionNote::Ran(ran) => self.drives.borrow_mut().push(ran),
                other => panic!("the session handed {other:?}"),
            }
        }
    }

    /// The event completions the session has handed over so far, one entry
    /// per drive that completed an event, in the order the drives ran.
    fn drives(&self) -> Vec<Vec<(RanEvent, bool)>> {
        self.drives.borrow().clone()
    }

    /// One `changed`, posted the way the region posts a part's change: the
    /// command puts it on the session's posted queue and enqueues the session,
    /// whatever state the session is in, so a post made against a parked one
    /// is the pin's queued event and one made against an idle one is its pop.
    fn changed(&self) {
        self.thread.post_changed(self.item, 1).unwrap();
    }
}

/// The boundary sample folds at a posted drive's handler start, and the open
/// drive that ran the same script folds nothing.
///
/// Delete the drive's `if (start_event_pending) { ... }` block and both
/// readings are the figure `llScriptProfiler(1)` reset the peak to, so the
/// inequality below goes red. Fold at every handler start instead and the open
/// drive's own second handler — `changed`, after the hoard — raises the first
/// reading to the hoarded figure and the inequality still fails, which is the
/// pin's `sp_drop` line read at the engine rather than at the recording. The
/// posted drive here starts one handler and no state change follows it, so
/// this is the shape every reading of the flag agrees on; the three below are
/// the ones that tell the pin's run state apart from the drive.
#[test]
fn the_posted_drives_boundary_fold_is_what_the_open_drive_leaves() {
    let mut session = Session::start(HOARD_SCRIPT, 0x0000_509b_0001);

    // The open drive ran `state_entry`, which turned profiling on and then held
    // the hoard. The pin's drains sample nothing, so the peak standing here is
    // the usage of the `llScriptProfiler(1)` instant and nothing later.
    let open = session.peak();
    assert!(open > 0, "the start's profiler call folded nothing: {open}");

    session.touch();
    let posted = session.peak();

    assert!(
        posted > open + FOLD_MARGIN,
        "the posted drive's handler start did not fold the hoarded usage: \
         open {open}, posted {posted}"
    );
    session.thread.stop().unwrap();
}

/// A state change folds at the first handler of the state it changed into,
/// which is the pin's next pop and not a drain.
///
/// The hoard here is built inside the posted handler, which then changes state,
/// so the same drive starts `hoarded`'s `state_entry` after the usage has moved.
/// A sample taken once per drive and never re-armed leaves the peak at the
/// first handler's figure, which stands no margin above the one the open drive
/// left; the pin's `StateChangePrep` sets `Waiting` and its next pop starts the
/// change's first posted event through `StartEvent`. This script's departing
/// state has no `state_exit`, so that first event is the new `state_entry` —
/// the test below is the one that puts a `state_exit` between the two.
#[test]
fn a_state_change_folds_at_the_first_handler_of_the_new_state() {
    let mut session = Session::start(STATE_CHANGE_SCRIPT, 0x0000_509b_0002);
    let open = session.peak();
    assert!(open > 0, "the start's profiler call folded nothing: {open}");

    session.touch();
    let posted = session.peak();

    assert!(
        posted > open + FOLD_MARGIN,
        "the state change's first handler did not fold the hoarded usage: \
         open {open}, posted {posted}"
    );
    session.thread.stop().unwrap();
}

/// A state change out of the load folds too: the change is a `StartEvent` the
/// same drive reaches, and a flag latched to the drive it was entered with
/// misses it.
///
/// The pin's rule is the run state at the pop and not which drive the handler
/// shares, so this is the shape the latched flag drops. The control runs the
/// same script without the change, and its peak is the figure the profiler call
/// reset the peak to; the test's is that figure plus the hoard, folded at the
/// new state's `state_entry` — the first of the two events the change posted,
/// the departing state having no `state_exit` to take the pop first.
#[test]
fn a_state_change_out_of_the_load_folds_the_global_it_was_made_from() {
    let mut control = Session::start(STATE_CHANGE_OUT_OF_LOAD_CONTROL, 0x0000_509b_0003);
    let plain = control.peak();
    assert!(
        plain > 0,
        "the start's profiler call folded nothing: {plain}"
    );
    control.thread.stop().unwrap();

    let mut session = Session::start(STATE_CHANGE_OUT_OF_LOAD, 0x0000_509b_0004);
    let changed = session.peak();

    assert!(
        changed > plain + FOLD_MARGIN,
        "the state change out of the load did not fold the global it was made \
         from: control {plain}, changed {changed}"
    );
    session.thread.stop().unwrap();
}

/// A drain inside a posted drive folds nothing: the second start of a state
/// change is the pin's `DoEvent`, not its `StartEvent`.
///
/// The departing state's `state_exit` holds the second hoard, so the peak after
/// the drive is the first hoard's figure — folded at `state_exit`'s start, the
/// change's first posted event — and not the pair's, which is what a flag
/// latched to the drive answers when it folds at the new state's `state_entry`
/// too. The first half of the witness is that the departing handler's start did
/// fold, against the figure the open drive left; the second is the control, the
/// same change out of the same handler with no `state_exit` to take the pop, so
/// its new `state_entry` is that first event and both sessions must answer the
/// same figure.
#[test]
fn a_state_change_with_a_state_exit_folds_only_the_departing_states_handler() {
    let mut control = Session::start(STATE_EXIT_SCRIPT_CONTROL, 0x0000_509b_0005);
    let without_open = control.peak();
    assert!(
        without_open > 0,
        "the start's profiler call folded nothing: {without_open}"
    );
    control.touch();
    let without = control.peak();
    control.thread.stop().unwrap();

    let mut session = Session::start(STATE_EXIT_SCRIPT, 0x0000_509b_0006);
    let open = session.peak();
    assert!(open > 0, "the start's profiler call folded nothing: {open}");
    session.touch();
    let with = session.peak();

    assert!(
        with > open + FOLD_MARGIN,
        "the state change's first handler did not fold the hoarded usage: \
         open {open}, with a state exit {with}"
    );
    assert!(
        (with - without).abs() <= DRAIN_TOLERANCE,
        "the state change's second handler start folded what the pin's drain \
         leaves: without a state exit {without}, with one {with}"
    );
    session.thread.stop().unwrap();
}

/// A head the drive is handed behind a handler in flight is a drain's, and its
/// start folds nothing.
///
/// The touch parks the session on a sleep and the timer's event is posted while
/// it is parked, so the drive that resumes the handler is entered with a head
/// and a handler in flight — the pin queued that event because the script was
/// `Sleeping` and delivers it from `TransitionToWait`'s drain. A flag latched
/// to the drive from the head it was entered with folds at that start and reads
/// the hoard the parked handler holds; the pin's run state is `Running` there,
/// so the reading stays at the figure the delivered touch's own start took.
///
/// The margin that reading is judged against is not taken on trust. The script's
/// own timer and its sleep move the engine's count too, so an inequality against
/// a fixed margin could be read as a ceiling the session had reached rather
/// than as a fold that did not happen; one more posted drive follows it, which
/// is the pin's pop and does fold, and the figure it answers stands above the
/// delivered one by the hoard's own size whatever those readings added.
#[test]
fn a_head_delivered_behind_a_resumed_handler_folds_nothing() {
    let mut session = Session::start(TIMER_BEHIND_A_SLEEP, 0x0000_509b_0007);
    let open = session.peak();
    assert!(open > 0, "the start's profiler call folded nothing: {open}");

    session.touch();
    // The touch parks on the sleep with the hoard held. The settle waits for
    // the drive that resumes it and delivers the timer behind it.
    session.settle();
    let delivered = session.peak();

    assert!(
        delivered < open + FOLD_MARGIN,
        "the head delivered behind the resumed handler folded the parked \
         handler's hoard: open {open}, delivered {delivered}"
    );

    // The fold was available at that moment and did not happen: this drive is
    // entered with no handler in flight, so the pin's pop starts its handler
    // and the engine's count does not fall, and the figure it answers is the
    // hoard's. A reading that only said nothing moved could be the session's
    // own bookkeeping; this one says the margin was reachable.
    session.touch();
    session.settle();
    let folded = session.peak();
    assert!(
        folded > delivered + FOLD_MARGIN,
        "the hoard was no longer foldable after the delivery, so the reading \
         above witnessed no fold refused: delivered {delivered}, folded {folded}"
    );
    session.thread.stop().unwrap();
}

/// A touch the sleep parked behind is the pin's queued event, and the drain that
/// delivers it folds nothing.
///
/// The session is unfinished when the post arrives — `state_entry` turned
/// profiling on, held the hoard and parked on the sleep — so the pin queues it
/// against `Sleeping` (`ProcessEventQueue`'s else branch, 1862-1864 at Pin10)
/// rather than starting a handler for it, and the sleep's wake delivers it from
/// `TransitionToWait`'s drain, whose `DoEvent` (1542-1545) samples nothing. The
/// peak therefore stands at the `llScriptProfiler` reading the parked handler
/// left, and not at the hoard that handler was holding when it parked.
///
/// This is the shape a flag read off "no handler in flight" alone gets wrong.
/// By the time the window drains the sleep has been served and the session holds
/// nothing, so the drive that delivers the touch begins with no handler in
/// flight and looks exactly like the pin's `Waiting` pop — which it is not: the
/// event came out of the queue the pin fills only from its `QueueEvent`
/// branches. [`a_head_delivered_behind_a_resumed_handler_folds_nothing`] is the
/// other half of that distinction and passes either way, because there the
/// handler is still in flight when the drive is entered.
///
/// Delete the `posted_start_event` term from the drive's flag and the first
/// reading below rises above the parked one by the hoard, which is the red this
/// test exists for. Stop the deliver arm writing it and the second reading stops
/// rising instead, which is the other half of the same witness: the fold was
/// available at that moment, so a first reading that holds is a refusal and not
/// a session that had stopped growing.
#[test]
fn a_touch_queued_behind_a_sleep_folds_nothing() {
    let mut session = Session::start(SLEEP_QUEUED_SCRIPT, 0x0000_509b_0008);

    // The load's own drive ran `state_entry`, which turned profiling on — the
    // pin's reset-on-from-off puts the peak at the usage of that instant — held
    // the hoard and parked on the sleep. Nothing has folded since, so this is
    // the figure the parked handler left.
    let parked = session.peak();
    assert!(
        parked > 0,
        "the start's profiler call folded nothing: {parked}"
    );

    // The post is made while the session is unfinished, so it is the queued
    // event and not a start.
    session.touch();

    // The sleep's wake serves the parked handler, the drive finishes, and the
    // window drains behind it: the settle waits for that drive, as the region's
    // pump does.
    session.settle();
    let delivered = session.peak();

    assert!(
        delivered < parked + FOLD_MARGIN,
        "the queued touch's delivery folded the hoard the pin's drain leaves: \
         parked {parked}, delivered {delivered}"
    );

    // The fold was available at that moment and was refused, so the reading
    // above witnesses a refusal and not a session that had stopped growing. An
    // idle post outside the floor is the pin's `Waiting` pop, the one delivery
    // of the three that folds, and the engine's figure does not fall within a
    // run, so what it answers stands above the delivered one by the hoard's own
    // size whatever the sleep and the wake added.
    session.touch();
    let folded = session.peak();
    assert!(
        folded > delivered + FOLD_MARGIN,
        "the hoard was no longer foldable after the drain, so the reading above \
         witnessed no fold refused: delivered {delivered}, folded {folded}"
    );
    session.thread.stop().unwrap();
}

/// A head the slice cap left queued behind a handler that ran to its end on
/// the drive's last slice is the pin's queued event, and the drive that
/// delivers it folds nothing.
///
/// This is the placement the Q509b note leaves open, and the fourth the flag
/// has to read. The entry reads "no handler in flight" off the script's state,
/// and across a slice boundary that reading says nothing about when the head
/// was queued: the handler that ended on the previous drive's last slice is
/// gone, so the drive that picks the head up finds an idle script and reads
/// its start as the pin's `Waiting` pop. The pin does not — the event was
/// posted against `Running`, so `ProcessEventQueue`'s else branch queued it
/// (1866-1868 at Pin10) and its delivery comes from `TransitionToWait`'s drain
/// (1542-1545), whose `DoEvent` samples nothing.
///
/// [`a_head_delivered_behind_a_resumed_handler_folds_nothing`] is the shape
/// this one is entered with and
/// [`a_touch_queued_behind_a_sleep_folds_nothing`] the shape the window's drain
/// begins: both are right already, the first because a handler is in flight at
/// the entry, the second because the host carries the delivery's queue across
/// the boundary in `posted_start_event`. Nothing carried the decision across
/// the boundary *between* them, and this is the shape that falls in it.
///
/// Stop the cap from recording the head it leaves and the first reading below
/// rises above the parked one by the hoard, which is the red this test exists
/// for; stop the head's own pick from reading what the cap recorded and the
/// same reading rises. The second reading is the other half of the witness, as
/// in the two tests above: the fold was available at that moment and the
/// engine's figure does not fall within a run, so a first reading that holds
/// is a refusal and not a session that had stopped growing.
#[test]
fn a_head_left_by_the_slice_cap_folds_nothing() {
    let mut session = Session::start(SLICE_CAP_SCRIPT, 0x0000_509b_0009);

    // The load's drive ran `state_entry`, which turned profiling on — the
    // pin's reset-on-from-off puts the peak at the usage of that instant —
    // and held nothing, so this is the figure standing until a fold moves it.
    let open = session.peak();
    assert!(open > 0, "the start's profiler call folded nothing: {open}");

    // The touch is the pin's pop and its own start folds, at the usage of
    // that instant: the handler sleeps before it holds anything, so what it
    // folds is the figure above and not a hoard.
    session.touch();
    let parked = session.peak();
    assert!(
        parked < open + FOLD_MARGIN,
        "the touch's own start read above the figure the load left: open {open}, \
         parked {parked}"
    );

    // The post is made against the parked session, so it is queued and not
    // started.
    session.changed();

    // The wake resumes the handler, which holds the hoard and runs the loop;
    // the loop carries it to the drive's last slice and the head waits there.
    // The settle waits for the drive that delivers it.
    session.settle();
    let delivered = session.peak();

    assert!(
        delivered < parked + FOLD_MARGIN,
        "the head the slice cap left folded the hoard the cut handler held: \
         parked {parked}, delivered {delivered}"
    );

    // The shape the reading above is only meaningful for, read off the drives'
    // own completions rather than assumed: the drive that completed the touch
    // completed nothing else, so it ended at its cap with the head still
    // queued, and a later drive is the one that delivered it. Outside
    // `SLICE_LOOP_COUNT`'s band the peak holds for a different reason — the
    // head delivered inside the drive, or the handler still in flight at the
    // cap — and this is what tells the three apart.
    let drives = session.drives();
    let cut = drives
        .iter()
        .position(|ran| ran.iter().any(|(event, _)| *event == RanEvent::TouchStart))
        .expect("the touch's completion is among the drives handed over");
    assert_eq!(
        drives[cut],
        vec![(RanEvent::TouchStart, true)],
        "the drive that completed the touch did not end at the slice cap, so \
         the shape this test witnesses was not reached at {SLICE_LOOP_COUNT} \
         iterations: {drives:?}"
    );
    assert!(
        drives.get(cut + 1).is_some_and(|ran| {
            ran.iter()
                .any(|(event, ran_to_end)| *event == RanEvent::Changed && *ran_to_end)
        }),
        "no later drive completed the queued event: {drives:?}"
    );

    // The fold was available at that moment and was refused. This post is made
    // against a session that has settled, so it is the pin's pop — the one
    // delivery of the three that folds — and what it answers stands above the
    // delivered one by the hoard's own size whatever the sleep, the wake and
    // the loop added.
    session.changed();
    session.settle();
    let folded = session.peak();
    assert!(
        folded > delivered + FOLD_MARGIN,
        "the hoard was no longer foldable after the delivery, so the reading \
         above witnessed no fold refused: delivered {delivered}, folded {folded}"
    );
    session.thread.stop().unwrap();
}

/// A timer the handler cancelled on the drive's last slice leaves no carry, and
/// the next idle event folds.
///
/// This is the cancelled-timer case the Q875 review found, set in the same
/// slice-cap band [`a_head_left_by_the_slice_cap_folds_nothing`] witnesses. The
/// touching handler arms a timer, parks, holds the hoard, runs the counted loop
/// and cancels the timer, so the drive that resumes it ends at the cap with the
/// fired timer's event still queued and the cancel request recorded. The cap
/// records a carry for a head left behind a handler that ran to its end — but a
/// TIMER head the drive's own timer request dooms is retired, not carried: the
/// host applies that request right after the drive and removes the queued timer
/// with it, exactly as the pin's `SetTimer` removes the pending timer event
/// inside the call (PhloxExecutionScheduler.cs 1248 at Pin10) and as the head's
/// own pick would have at the REPLACED branch the cap ended before reaching. The
/// carry's head is gone before any later drive reaches it, so a carry left
/// standing would suppress the boundary fold at the next head the queue does
/// deliver.
///
/// The witness is the fold at the first post, and the band is what makes it the
/// cap's. A cancelled timer's event is removed rather than delivered, so unlike
/// the test above there is no later drive completing the queued head to read;
/// the drives' completions are consistent with the touch's drive ending at the
/// cap — `drives[cut]` holds the touch and nothing else, which an in-drive end
/// that ran the touch alone produces as well — so the reading that tells the cap
/// from the bands around it is the fold itself. Outside
/// `SLICE_LOOP_COUNT`'s band the handler ends inside the drive — the timer
/// replaced within it, no carry ever recorded — or is still in flight at the
/// cap, and in both the first post folds with no fix present, so the band the
/// count sits in is the witness's other half and is measured against both of its
/// edges as the table above [`SLICE_LOOP_COUNT`] records. Stop the cap from
/// retiring the doomed timer and the first reading below falls back to the load's
/// figure, which is the red this test exists for.
#[test]
fn a_cancelled_queued_timer_folds_the_next_event() {
    let mut session = Session::start(CANCELLED_TIMER_SCRIPT, 0x0000_509b_000a);

    // The load's drive ran `state_entry`, which turned profiling on — the
    // pin's reset-on-from-off puts the peak at the usage of that instant —
    // and held nothing, so this is the figure standing until a fold moves it.
    let open = session.peak();
    assert!(open > 0, "the start's profiler call folded nothing: {open}");

    // The touch arms the timer, sleeps, holds the hoard, runs the loop and
    // cancels the timer, ending at the drive's last slice with the queued timer
    // still there; the settle waits for that drive and the idle one behind it.
    // Nothing folded the hoard: the touch's own start read the pre-hoard figure
    // and its resumption is not a start, so the cap left the peak where the load
    // put it and the refusal below has a figure to refuse.
    session.touch();
    session.settle();
    let parked = session.peak();
    assert!(
        parked < open + FOLD_MARGIN,
        "the touch's drive folded the hoard at its cap, so the refusal below \
         would witness nothing: open {open}, parked {parked}"
    );

    // The shape the reading below is only meaningful for, read off the drives'
    // own completions: the drive that completed the touch completed nothing
    // else — the shape a carry stands over and the fix's retirement acts on. An
    // in-drive end that ran the touch alone reads the same, so the completions
    // are consistent with the cap without proving it; the fold below is the
    // reading that tells the cap from the bands around it.
    let drives = session.drives();
    let cut = drives
        .iter()
        .position(|ran| ran.iter().any(|(event, _)| *event == RanEvent::TouchStart))
        .expect("the touch's completion is among the drives handed over");
    assert_eq!(
        drives[cut],
        vec![(RanEvent::TouchStart, true)],
        "the drive that completed the touch did not end at the slice cap, so \
         the shape this test witnesses was not reached at {SLICE_LOOP_COUNT} \
         iterations: {drives:?}"
    );

    // The first post against the settled session is the pin's `Waiting` pop,
    // the one delivery of the three that folds (PhloxExecutionScheduler.cs
    // 1847-1858 and 3143 at Pin10). The cancelled timer left no carry to
    // suppress it, so the peak rises to the hoard the touch's handler held.
    session.changed();
    session.settle();
    let folded = session.peak();
    assert!(
        folded > parked + FOLD_MARGIN,
        "the cancelled timer left a carry that suppressed the next idle event's \
         sample: parked {parked}, folded {folded}"
    );

    // A second post folds too. The peak is a high-water mark the engine does not
    // lower within a run, so this reading stands at the hoard and confirms the
    // first fold was the session's and not a one-off the carry had spent.
    session.changed();
    session.settle();
    let folded_again = session.peak();
    assert!(
        folded_again > parked + FOLD_MARGIN,
        "the second idle event did not hold the fold: folded {folded}, \
         folded_again {folded_again}"
    );
    session.thread.stop().unwrap();
}
