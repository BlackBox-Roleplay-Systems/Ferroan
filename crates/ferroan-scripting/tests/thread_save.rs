// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Saves and restores held scripts through the script thread, the region
//! stop's save half and the restart's restore half, end to end on the real
//! path (P4.27a).
//!
//! The script thread owns the engine: a save runs on its command loop, which
//! only runs between execute calls, so a script still inside an execute call
//! waits until that call returns and the payload is read from a resting
//! script. A script asleep inside a handler keeps the handler in flight and
//! the sleep in the payload; restoring it onto the item's own source resumes
//! it inside that handler, not at `state_entry` again. The payload is the
//! executor state only (sleep, memory limit, fault, the state registers and
//! the thread blob); host state is P4.27b and is not carried here.
//!
//! Q802 (P4.27c) adds the stop's bounded save — `save_scripts_within`, the
//! region stop's 5 s join (`PhloxMasterScheduler.cs` 93-97) — and the
//! restore's completion form, `restore_script_async`, the shape the frame's
//! restart arm rides so a parked drive cannot deadlock the loop that owes it
//! an answer. The tests at the file's end cover both halves' answers: the
//! free loop, the stopped thread, the bound that runs out with the wait given up,
//! its writer landing the state, and the restore that returns while the loop is parked.
//!
//! Q878 (P4.G12.12a1) adds the third act that writes an item's stored Running
//! flag, and it is the restore's: the row comes out of the region database with
//! the flag at its default true because the database never stores it
//! (`PhloxExecutionScheduler.cs` 485-488 at Pin10 `7dbaf74dd6`), so a row whose
//! lifecycle says stopped has the flag written off behind it (488) or the
//! session is correctly frozen while the viewer's checkbox still reads running.
//! [`a_stopped_scripts_saved_row_restores_frozen`] holds it over a recording
//! bridge, reading the figure a stopped row carries out of
//! `fixtures/region-trace/trace.txt`'s `stopped` scenario rather than writing it
//! here, and beside the positive control that restores the same payload fresh.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod trace_fixture;

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_scripting::scene_ids::SCENE_GET_TIME;
use ferroan_scripting::{
    BoundedSave, CHANGED_REGION_START, DEFAULT_MEMORY_LIMIT, EngineLayout, HostSay, RegionNote,
    RegionSink, STATE_BYTES, SavedLifecycle, SavedScript, SceneAnswer, SceneBridge, SceneCall,
    SceneValue, ScheduleError, ScriptThread, SharedRuntime, StartRouting,
};
use trace_fixture::{lifetime_flag, lifetime_word, scenario};
use uuid::Uuid;

/// The longest a test waits for the script thread's scheduler loop.
const WAIT: Duration = Duration::from_secs(30);

/// The window that proves nothing more arrived: a say is handed over once.
const SETTLE: Duration = Duration::from_millis(200);

/// The sleep long enough that the save lands while the script is still
/// asleep inside its handler, on a shared machine.
const SLEEP: &str = "0.3";

/// The window that proves a frozen restore schedules nothing (Q799): longer
/// than [`SLEEP`], so a restore born enabled would have woken inside it and
/// said the second string.
const FROZEN: Duration = Duration::from_millis(900);

/// The part's local id a routed restore carries (Q878, P4.G12.12a1). The write
/// the restore owes names the part it belongs to — `PhloxEngine.cs` 1002 at
/// Pin10 `7dbaf74dd6` — and an unrouted restore has none to name, which the
/// frame's guard refuses before the door does.
const RESTORE_LOCAL: u32 = 0x0878;

/// The engine's kill message, which the pin records as the script's
/// `TerminatedReason` (`RuntimeState.cs` 342, `SerializedRuntimeState.cs` tag
/// 26) and saves with the row. `crashed-then-reset` in
/// `fixtures/region-trace/trace.txt` records the figures the row carries:
/// `killed-terminated yes`, `killed-general-enable False`,
/// `killed-running no`.
const CRASH_MESSAGE: &str = "Attempted to divide by zero.";

/// One test asset id, apart from every test item id. The engine does not
/// read it; the pin's kill shout names it, and a restored script killed
/// mid-handler shouts it the same way (Q336).
fn asset(id: u128) -> Uuid {
    Uuid::from_u128(0x9000_0000_0000_0000_0000_0000_0000_0000 + id)
}

fn source(body: &str) -> Vec<u8> {
    format!("default {{ state_entry() {body} }}").into_bytes()
}

/// A sink that hands every note to the test.
fn channel_sink() -> (RegionSink, Receiver<RegionNote>) {
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    (sink, rx)
}

/// The routing these starts carry, as the script thread's own tests do: no
/// stored choice, on a region with the shipped ini's layout (Phlox the
/// default, both engines loaded, no saved state). The saved sources carry
/// no `//YEngine:` header, so the routing selects nothing and every start
/// stays on Phlox, exactly as before the merge.
fn test_routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// Every say that reaches the sink until `count` have, then the settle
/// window, which must add no say and no fault: each say is handed over once.
/// A ran-event trace (P4.6) may ride in anywhere — this test carries the
/// says, and the trace is the timer run's and the region trace's comparison.
fn says_then_settle(notes: &Receiver<RegionNote>, count: usize) -> Vec<HostSay> {
    let mut says = Vec::new();
    while says.len() < count {
        match notes.recv_timeout(WAIT) {
            Ok(RegionNote::Says(more)) => says.extend(more),
            Ok(RegionNote::Ran(_)) => {}
            Ok(RegionNote::Fault(fault)) => panic!("the session faulted: {fault}"),
            Ok(RegionNote::Killed { message }) => {
                panic!("the session was killed: {message}")
            }
            Err(error) => panic!("only {} says arrived: {error}", says.len()),
        }
    }
    let until = Instant::now() + SETTLE;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match notes.recv_timeout(left) {
            Ok(RegionNote::Ran(_)) => {}
            Ok(note) => panic!("a note arrived inside the settle window: {note:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                break;
            }
        }
    }
    says
}

/// The held record once the scheduler loop has finished the session.
fn wait_finished(thread: &ScriptThread, item: Uuid) -> ferroan_scripting::RegionStart {
    let until = Instant::now() + WAIT;
    loop {
        let state = thread
            .region_state(item)
            .unwrap()
            .expect("the session is held");
        if state.finished {
            return state;
        }
        assert!(Instant::now() < until, "the session never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A bridge whose first scene call stands in the drive until the test
/// releases it — the window Q802's bounded save names, a script still inside
/// an execute call holding the command loop — and whose later calls answer at
/// once, so a script that reads the time twice cannot wedge the thread the
/// test is about to stop. `llGetTime` is the call (Q510's binding answers it
/// through the bridge, as `int_conv.rs`'s kill bridge does); the released
/// answer is the pin's fresh-script reading, and any other call is a shape
/// these tests do not run and answers the refusal.
struct BlockingBridge {
    gate: Mutex<Option<Receiver<()>>>,
}

impl SceneBridge for BlockingBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        let gate = self
            .gate
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(gate) = gate {
            let _ = gate.recv();
        }
        if call.func == SCENE_GET_TIME {
            SceneAnswer::Value(SceneValue::Float(0.0))
        } else {
            SceneAnswer::Failed(format!("the blocking bridge has no {}", call.func).into())
        }
    }
}

/// One write to an item's stored Running flag, as the script thread's door
/// recorded it (Q878, P4.G12.12a1): the part's local id, the item, and the flag.
/// The pin's door is `PhloxEngine.SetItemRunningFlag`
/// (`PhloxEngine.cs` 1000-1008 at Pin10 `7dbaf74dd6`), which looks the part up at
/// 1002, refuses a null one or an unchanged flag at 1004 and writes at 1005.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FlagWrite {
    local: Option<u32>,
    item: Uuid,
    running: bool,
}

/// A bridge that records the flag writes and answers nothing else.
///
/// `call` refuses for [`BlockingBridge`]'s reason, with one narrowing: the script
/// [`a_stopped_scripts_saved_row_restores_frozen`] runs makes no scene call at
/// all, so nothing here can reach it. The override stands in for the frame's own,
/// whose real half is `ferroan-scene`'s `FrameBridge`; `crates/ferroan-scene`
/// holds that over a stored row, including the null part this recorder's `None`
/// would stand for and the frame's guard for it.
#[derive(Default)]
struct FlagRecorder {
    writes: Mutex<Vec<FlagWrite>>,
}

impl FlagRecorder {
    /// Every write recorded so far, in order.
    fn writes(&self) -> Vec<FlagWrite> {
        self.writes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl SceneBridge for FlagRecorder {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        SceneAnswer::Failed(format!("the flag recorder has no {}", call.func).into())
    }

    fn set_item_running(&self, local: Option<u32>, item: Uuid, running: bool) {
        self.writes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(FlagWrite {
                local,
                item,
                running,
            });
    }
}

/// A script asleep inside a handler resumes inside that handler.
///
/// `state_entry` says `a`, sleeps, and would say `b`. The save captures the
/// handler in flight and the sleep; the restore parks the new session on the
/// sleep heap, and when the wake passes the scheduler resumes it inside
/// `state_entry`, after the sleep — so the restored session says `b` and
/// never says `a` again. The original session says `a` then `b`.
#[test]
fn a_script_asleep_inside_a_handler_resumes_inside_that_handler() {
    let src = source(&format!(
        "{{ llSay(0, \"a\"); llSleep({SLEEP}); llSay(0, \"b\"); }}"
    ));
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28601);
    let (sink, notes) = channel_sink();

    let start = thread
        .region_start(
            item,
            asset(9),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();
    assert_eq!(
        start.says,
        vec![HostSay {
            channel: 0,
            message: b"a".to_vec(),
        }],
        "the start stops at the sleep"
    );
    assert!(start.sleep > 0.0, "the engine holds the script");
    assert!(!start.finished, "the sleep parks the start");

    // The save runs on the command loop, between execute calls: the script
    // is resting, asleep inside its handler.
    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the one held script is saved");
    assert_eq!(saved[0].item, item, "the saved script is the held item");
    assert!(!saved[0].state.is_empty(), "the payload is not empty");

    // The restore rebuilds the instance from the payload onto the item's own
    // source, and the scheduler drives it from where the payload left it.
    let item2 = Uuid::from_u128(0x28602);
    let (sink2, notes2) = channel_sink();
    let restored = thread
        .restore_script(
            item2,
            asset(1),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            None,
            sink2,
            None,
        )
        .unwrap();
    assert!(
        restored.sleep > 0.0,
        "the restored script keeps the sleep: {}",
        restored.sleep
    );
    assert!(
        !restored.finished,
        "the restored script keeps the handler in flight"
    );

    // The original finishes: `a` (before the sleep) then `b` (after it).
    let held = wait_finished(&thread, item);
    assert!(held.finished);
    let says = says_then_settle(&notes, 2);
    assert_eq!(
        says.iter().map(|s| s.message.clone()).collect::<Vec<_>>(),
        vec![b"a".to_vec(), b"b".to_vec()],
        "the original says a then b"
    );

    // The restored session resumes inside the handler: it says `b`, and it
    // never restarts at `state_entry` (which would say `a` again).
    let held2 = wait_finished(&thread, item2);
    assert!(held2.finished, "the restored session finishes");
    let says2 = says_then_settle(&notes2, 1);
    assert_eq!(
        says2.iter().map(|s| s.message.clone()).collect::<Vec<_>>(),
        vec![b"b".to_vec()],
        "the restored session resumes inside the handler, after the sleep"
    );

    thread.stop().unwrap();
}

/// Every note inside [`FROZEN`], which a frozen restore must not produce.
fn no_notes(notes: &Receiver<RegionNote>) {
    let until = Instant::now() + FROZEN;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        match notes.recv_timeout(left) {
            // A ran-event trace (P4.6) may ride in anywhere; this test carries
            // the says and the trace belongs to another run.
            Ok(RegionNote::Ran(_)) => {}
            Ok(note) => panic!("a frozen restore produced a note: {note:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                return;
            }
        }
    }
}

/// The session's says and the kill's message, which `TerminateWithError`
/// records and the row saves (`PhloxExecutionScheduler.cs` 3452-3478). The
/// says are the script's own, which ran before the call that ended it, and the
/// kill shout rides with them.
fn wait_killed(notes: &Receiver<RegionNote>) -> (Vec<HostSay>, String) {
    let mut says = Vec::new();
    let until = Instant::now() + WAIT;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "the session was never killed");
        match notes.recv_timeout(left) {
            Ok(RegionNote::Killed { message }) => return (says, message),
            Ok(RegionNote::Ran(_)) => {}
            Ok(RegionNote::Says(more)) => says.extend(more),
            Ok(note) => panic!("an unexpected note arrived before the kill: {note:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("the session was never killed")
            }
        }
    }
}

/// The lifecycle read once the session answers it.
fn wait_lifecycle(
    thread: &ScriptThread,
    item: Uuid,
    settled: impl Fn(&ferroan_scripting::ScriptLifecycle) -> bool,
) -> ferroan_scripting::ScriptLifecycle {
    let until = Instant::now() + WAIT;
    loop {
        let lifecycle = thread
            .region_lifecycle(item)
            .unwrap()
            .expect("the session is held");
        if settled(&lifecycle) {
            return lifecycle;
        }
        assert!(Instant::now() < until, "the lifecycle never settled");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Q799's FIX 5, the owner's half: a stop's row carries the flag off, and the
/// restore is born with it, so a region restart does not run a script the
/// owner had stopped.
///
/// The pin saves the enable on a stop for exactly this — a stop calls
/// `ScriptChanged` because "a stopped script never runs again to get itself
/// saved" (`PhloxExecutionScheduler.cs` 2072) — and reads it back to restore
/// the row frozen: "nothing goes on the run queue or the sleep heap and its
/// timer is not armed. Its RunState, frame and timer's time left are kept for
/// StartAfterStop" (440-445), the flag pushed off the item so the viewer's
/// checkbox agrees with it (483-489). The region's database never stores the
/// flag, which is why the figure has to ride the row.
///
/// The positive control is the same payload restored with a fresh figure: it
/// resumes inside the handler and says `b`, so the payload, the source and the
/// scheduling are all live and the lifecycle figure is the only difference.
///
/// Q878 (P4.G12.12a1) adds the write 483-489 describes, and with it the third of
/// the three acts that move the item's stored Running flag. The row came out of
/// the region database with the flag at its default true because the database
/// never stores it — 485-487 in as many words — so the restore writes it off
/// behind the frozen session or the checkbox still reads running. The two figures
/// the stopped row carries are read out of `fixtures/region-trace/trace.txt`'s
/// `stopped` scenario rather than written here, so the row this test saves and
/// the row the pin's own harness stopped are compared and not merely described.
///
/// The frozen restore carries a routing with a local id, which an unrouted one
/// does not: the write names the part it belongs to (`PhloxEngine.cs` 1002), and
/// a session with no part is the pin's null part, which the door refuses at 1004
/// and the frame's guard refuses before it. A restore outside a region restart
/// therefore writes nothing, as it should.
#[test]
fn a_stopped_scripts_saved_row_restores_frozen() {
    let src = source(&format!(
        "{{ llSay(0, \"a\"); llSleep({SLEEP}); llSay(0, \"b\"); }}"
    ));
    let recorder = Arc::new(FlagRecorder::default());
    let bridge: Arc<dyn SceneBridge> = recorder.clone();
    let mut thread = ScriptThread::start().unwrap();
    thread.set_scene_bridge(Arc::clone(&bridge)).unwrap();
    let item = Uuid::from_u128(0x28801);
    let (sink, _notes) = channel_sink();
    let start = thread
        .region_start(
            item,
            asset(20),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();
    assert!(start.sleep > 0.0, "the start stops at the sleep");

    // The owner stops it through the door the viewer's Running box uses. The
    // request is recorded and applied on the command loop's next pass, so the
    // read is polled rather than taken once.
    assert!(
        thread.region_set_enabled(item, false).unwrap(),
        "the session was there to stop"
    );
    let stopped = wait_lifecycle(&thread, item, |lifecycle| !lifecycle.general_enable);
    assert!(!stopped.running, "a stopped script is not running");
    assert!(!stopped.terminated, "a stop carries no reason");
    // A stop is not one of the three acts that write the row, and the capture
    // says so: `sibling-stopped`'s `stopped-item-flag yes` is a stop that left
    // the flag where it was, and `reset-while-stopped`'s three `*-item-flag`
    // facts agree.
    assert!(
        recorder.writes().is_empty(),
        "a stop wrote the item's flag: {:?}",
        recorder.writes()
    );

    // The save writes the figure the row carries beside the payload, and the
    // figure is the capture's: `stopped` records `general-enable=False`, which is
    // what a row the owner stopped carries.
    let stopped_row = scenario("stopped");
    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the one held script is saved");
    assert_eq!(
        saved[0].lifecycle,
        SavedLifecycle {
            general_enable: lifetime_flag(&stopped_row, "general-enable"),
            terminated: None,
        },
        "the row does not carry the flag the capture's stopped item carries"
    );

    // The restart restores the row frozen: held, born stopped, and nothing on
    // any list for the scheduler to drive.
    let frozen_item = Uuid::from_u128(0x28802);
    let (sink2, notes2) = channel_sink();
    let restored = thread
        .restore_script(
            frozen_item,
            asset(21),
            &src,
            &saved[0].state,
            saved[0].lifecycle.clone(),
            saved[0].sleep_rest_ms,
            sink2,
            Some(ferroan_scripting::RestoreRouting {
                object: Uuid::from_u128(0x28804),
                facts: None,
                local: Some(RESTORE_LOCAL),
            }),
        )
        .unwrap();
    assert!(
        restored.sleep > 0.0,
        "the payload still holds the sleep: {}",
        restored.sleep
    );
    let frozen = thread
        .region_lifecycle(frozen_item)
        .unwrap()
        .expect("the frozen session is held");
    assert!(
        !frozen.general_enable,
        "the restore is born with the row's flag"
    );
    assert!(!frozen.running, "a frozen restore is not running");
    // The payload's sleep is not put back either: the pin restores a stopped
    // row frozen, "nothing goes on the run queue or the sleep heap and its
    // timer is not armed" (`PhloxExecutionScheduler.cs` 440-445), so the
    // session is on no scheduler list and never resumes to say `b`.
    let frozen_state = thread
        .session_state(frozen_item)
        .unwrap()
        .expect("the frozen session is held");
    assert_eq!(
        frozen_state.runstate.name(),
        lifetime_word(&stopped_row, "run-state"),
        "a frozen restore is not on the scheduler list the capture's stopped \
         item is on"
    );
    no_notes(&notes2);

    // The third act, and the one the region's database cannot give: the row came
    // out with the flag at its default true because no column stores it, so the
    // restore writes it off behind the frozen session or the viewer's checkbox
    // still reads running (483-491, the write at 488).
    assert_eq!(
        recorder.writes(),
        vec![FlagWrite {
            local: Some(RESTORE_LOCAL),
            item: frozen_item,
            running: false,
        }],
        "the restore of a stopped row did not write the item's flag off"
    );

    // The positive control.
    let live_item = Uuid::from_u128(0x28803);
    let (sink3, notes3) = channel_sink();
    thread
        .restore_script(
            live_item,
            asset(22),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            None,
            sink3,
            None,
        )
        .unwrap();
    assert_eq!(
        thread
            .session_state(live_item)
            .unwrap()
            .expect("the control session is held")
            .runstate,
        ferroan_scripting::RunState::Sleeping,
        "the fresh control parks the payload's sleep on the heap"
    );
    let says = says_then_settle(&notes3, 1);
    assert_eq!(
        says.iter().map(|s| s.message.clone()).collect::<Vec<_>>(),
        vec![b"b".to_vec()],
        "the same payload with a fresh figure resumes inside the handler"
    );
    // A fresh row writes nothing: the flag it restores with is the one the item
    // already carries, and the door refuses an unchanged flag (1004).
    assert_eq!(
        recorder.writes().len(),
        1,
        "the fresh control wrote the item's flag: {:?}",
        recorder.writes()
    );

    thread.stop().unwrap();
}

/// Q859's review FIX, the restore half: the word a region restart publishes
/// for a restored row is the row's own **effective** subscription and not the
/// one its source declares, so a script the owner stopped before the save
/// comes back advertising nothing and the group it sits in is draggable from
/// the first frame of the restart.
///
/// The pin's restore runs through the load path, whose
/// `interp.SetScriptEventFlags()` (`PhloxExecutionScheduler.cs` 374) sits after
/// the state came back out of the payload and so reads the row's own
/// `GeneralEnable`, and `LSLSystemAPI.cs` 562-569 answers zero when that flag
/// is off. Ferroan's frame reads the published word through
/// [`SharedRuntime::subscription_mask`] and refuses a grab for a group whose
/// mask carries `ANYTOUCH`, so a restore that published the declared word
/// anyway would leave a stopped row's group holding still for a script nobody
/// is running, while the viewer's Running checkbox above it reads off.
///
/// The source declares all three of the touch handlers and nothing else, so
/// the declared word is `SharedRuntime::ANYTOUCH` exactly: the frozen
/// assertion below cannot pass on a source that declares nothing, and the live
/// control cannot pass on a restore that publishes nothing at all.
///
/// Both restores are routed, and the routing is a constant between them and
/// not the thing under test: the zero below is the row's own flag. An unrouted
/// restore seats a run-time mark all the same (Q841's review FIX A), the
/// session being held either way, so `publish_subscription` writes into it
/// there too and an unrouted pair would answer the same two words.
#[test]
fn a_restored_row_publishes_the_subscription_its_own_enable_allows() {
    let src = b"default {\
        touch_start(integer n) { llSay(0, \"start\"); }\
        touch(integer n) { llSay(0, \"touch\"); }\
        touch_end(integer n) { llSay(0, \"end\"); }\
    }"
    .to_vec();
    let mut thread = ScriptThread::start().unwrap();
    let runtime = thread.shared_runtime();
    let item = Uuid::from_u128(0x28820);
    let (sink, notes) = channel_sink();
    thread
        .region_start(
            item,
            asset(30),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();
    assert_eq!(
        runtime.subscription_mask(&[item]),
        SharedRuntime::ANYTOUCH,
        "the declared word is the touch trio and nothing else"
    );
    no_notes(&notes);

    // The owner stops it through the door the viewer's Running box uses, and
    // the save writes the row with the flag off.
    assert!(
        thread.region_set_enabled(item, false).unwrap(),
        "the session was there to stop"
    );
    let stopped = wait_lifecycle(&thread, item, |lifecycle| !lifecycle.general_enable);
    assert!(!stopped.general_enable, "the stop took");
    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the one held script is saved");
    assert!(
        !saved[0].lifecycle.general_enable,
        "the row carries the stop"
    );

    // The restart restores that row onto a routed item, which is the shape the
    // frame's own restart arm rides.
    let frozen_item = Uuid::from_u128(0x28821);
    let (sink2, notes2) = channel_sink();
    thread
        .restore_script(
            frozen_item,
            asset(31),
            &src,
            &saved[0].state,
            saved[0].lifecycle.clone(),
            saved[0].sleep_rest_ms,
            sink2,
            Some(ferroan_scripting::RestoreRouting {
                object: Uuid::from_u128(0x28822),
                facts: None,
                local: None,
            }),
        )
        .unwrap();
    assert_eq!(
        runtime.subscription_mask(&[frozen_item]),
        0,
        "a stopped row restores advertising no subscription"
    );
    no_notes(&notes2);

    // The positive control: the same payload, the same routing and a live
    // figure, so the zero above is the row's flag and not the routing or the
    // source.
    let live_item = Uuid::from_u128(0x28823);
    let (sink3, _notes3) = channel_sink();
    thread
        .restore_script(
            live_item,
            asset(32),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            None,
            sink3,
            Some(ferroan_scripting::RestoreRouting {
                object: Uuid::from_u128(0x28824),
                facts: None,
                local: None,
            }),
        )
        .unwrap();
    assert_eq!(
        runtime.subscription_mask(&[live_item]),
        SharedRuntime::ANYTOUCH,
        "an enabled row restores with its declared word"
    );

    thread.stop().unwrap();
}

/// Q509a's review FIX gave the restore arm its own publication site, and this
/// is its run: the cell the three name-taking calls read carries the restored
/// row's own figures, so a stopped row comes back answering stopped and the
/// read does not fall through to the item's stored flag.
///
/// The pin's read of a named item is the scheduler's and not the item's:
/// `GetScriptRunning` answers the pending request or `ScriptState.GeneralEnable`
/// (`PhloxExecutionScheduler.cs` 924-939), and the engine's door to it reads
/// the scheduler (`PhloxEngine.cs` 2185-2192, `HasScript`). Ferroan's thread
/// is blocked inside the scene call and cannot be asked, so the frame answers
/// from [`SharedRuntime::lifecycle`] and the restore arm publishes the row's
/// enable and termination into it the way every other figure-moving site does.
/// A restore that published nothing would leave the frame's stored-flag
/// fallback answering for an item the engine does hold: the row came out of
/// the region database with the flag at its default true because the database
/// never stores it (`PhloxExecutionScheduler.cs` 483-489), so the fallback
/// reads true for a row saved stopped, and true is the figure a crash monitor
/// polls.
///
/// The positive control is the same payload restored with a fresh figure, so
/// the stopped answers below are the row's and not the restore arm publishing
/// nothing at all. Both restores are routed, the routing being a constant
/// between them and not the thing under test.
#[test]
fn a_restored_row_publishes_the_lifecycle_figures_its_own_row_carries() {
    let src = b"default {\
        touch_start(integer n) { llSay(0, \"start\"); }\
        touch(integer n) { llSay(0, \"touch\"); }\
        touch_end(integer n) { llSay(0, \"end\"); }\
    }"
    .to_vec();
    let mut thread = ScriptThread::start().unwrap();
    let runtime = thread.shared_runtime();
    let item = Uuid::from_u128(0x28840);
    let (sink, notes) = channel_sink();
    thread
        .region_start(
            item,
            asset(50),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();
    no_notes(&notes);

    // The owner stops it through the door the viewer's Running box uses, and
    // the save writes the row with the flag off.
    assert!(
        thread.region_set_enabled(item, false).unwrap(),
        "the session was there to stop"
    );
    let stopped = wait_lifecycle(&thread, item, |lifecycle| !lifecycle.general_enable);
    assert!(!stopped.running, "a stopped script is not running");
    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the one held script is saved");
    assert!(
        !saved[0].lifecycle.general_enable,
        "the row carries the stop"
    );

    // The restart restores that row onto a routed item, which is the shape the
    // frame's own restart arm rides.
    let frozen_item = Uuid::from_u128(0x28841);
    let (sink2, _notes2) = channel_sink();
    thread
        .restore_script(
            frozen_item,
            asset(51),
            &src,
            &saved[0].state,
            saved[0].lifecycle.clone(),
            saved[0].sleep_rest_ms,
            sink2,
            Some(ferroan_scripting::RestoreRouting {
                object: Uuid::from_u128(0x28842),
                facts: None,
                local: None,
            }),
        )
        .unwrap();
    let published = runtime
        .lifecycle(ferroan_scripting::SessionId::Item(frozen_item))
        .expect("the restore arm publishes the restored session's lifecycle");
    assert!(published.loaded, "a restored session is loaded");
    assert!(
        !published.general_enable,
        "the published flag is the row's own, not the item's stored one"
    );
    assert!(
        !published.running,
        "the published read answers the row: a stopped script is not running"
    );
    assert!(
        !published.terminated,
        "the stop the row carries is not a reason"
    );

    // The positive control: the same payload, the same routing and a live
    // figure, so the answers above are the row's and not the restore arm
    // writing one constant for every restore.
    let live_item = Uuid::from_u128(0x28843);
    let (sink3, _notes3) = channel_sink();
    thread
        .restore_script(
            live_item,
            asset(52),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            None,
            sink3,
            Some(ferroan_scripting::RestoreRouting {
                object: Uuid::from_u128(0x28844),
                facts: None,
                local: None,
            }),
        )
        .unwrap();
    let published_live = runtime
        .lifecycle(ferroan_scripting::SessionId::Item(live_item))
        .expect("the enabled restore publishes too");
    assert!(published_live.loaded, "the control's session is loaded");
    assert!(
        published_live.general_enable && published_live.running,
        "an enabled row restores publishing its live figure: {published_live:?}"
    );
    assert!(
        !published_live.terminated,
        "the control carries no reason: {published_live:?}"
    );

    thread.stop().unwrap();
}

/// Q799's review FIX, the restored sleeper with time still to serve: a row
/// saved 200 ms into a 300 ms sleep carries the 100 ms it has not served, and
/// the owner's start arms the sleep at the restoring clock's reading plus that
/// remainder instead of running the script on.
///
/// The pin saves the wake's remainder, clamped at the capture time when the
/// wake has passed (`SerializedRuntimeState.cs` 228-236) and rebased onto the
/// restoring process's clock in `ToRuntimeState` (317-320,
/// `relativeNextWakeup = currentTickCount + (NextWakeup - StateCapturedOn)`,
/// clamped at zero); its restore tracks that wake for an enabled row
/// (`PhloxExecutionScheduler.cs` 456-462) and a stopped row's stays in the
/// state for `StartAfterStop` 2121-2124 to re-track when the owner ticks
/// Running (440-445: "Its RunState, frame and timer's time left are kept for
/// `StartAfterStop`").
///
/// These are the review's own probe figures: the sleep begins at 10 000 ms and
/// is due at 10 300 ms, and the row is saved and restored at 10 100 ms, so the
/// pin's rule gives 10 300 ms. The engine's payload cannot give it — its sleep
/// field is the whole 300 ms duration and is never counted down — so an
/// implementation that adds the payload's figure to the restoring reading
/// schedules 10 400 ms and this test's `sleep_rest_ms` and `wake` assertions
/// are both red. The run at the end is red on an implementation that keeps no
/// rest across the restore at all: the enable queues the session, the next
/// drive's `region_continue` clears the engine's sleep on the premise that the
/// host served it, and `b` arrives with the start.
///
/// The expired half of the same rule — a wake that passed before the save — is
/// `a_restored_stopped_sleeper_whose_wake_passed_is_due_at_once`.
#[test]
fn a_restored_stopped_sleeper_waits_out_its_rebased_wake() {
    let src = source(&format!(
        "{{ llSay(0, \"a\"); llSleep({SLEEP}); llSay(0, \"b\"); }}"
    ));
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28811);
    let (sink, _notes) = channel_sink();
    // The stop's own reading, with the sleep armed 300 ms past it.
    let stopped_at = 10_000u64;
    thread.set_region_clock(Some(stopped_at)).unwrap();
    let start = thread
        .region_start(
            item,
            asset(31),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();
    assert!(start.sleep > 0.0, "the start stops at the sleep");
    assert_eq!(
        thread
            .session_state(item)
            .unwrap()
            .expect("the session is held")
            .wake,
        Some(stopped_at + 300),
        "the start arms the sleep at its own reading"
    );

    // The owner stops it, and the clock moves on before the save: the region
    // down and up is the gap the pin's rebase exists for. 100 ms of the 300 ms
    // sleep is served by then, which is the review probe's 10 100 ms reading.
    assert!(
        thread.region_set_enabled(item, false).unwrap(),
        "the session was there to stop"
    );
    let later = 10_100u64;
    thread.set_region_clock(Some(later)).unwrap();

    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the one held script is saved");
    assert!(
        !saved[0].lifecycle.general_enable,
        "the stop's flag is what the row carries"
    );
    // The figure the save keeps is the sleep's *remainder*, read off the stop's
    // own kept deadline, and not the payload's whole 300 ms duration: 10 300
    // due, 10 100 served, 200 left.
    assert_eq!(
        saved[0].sleep_rest_ms,
        Some(200),
        "the row carries the sleep's remaining time at the capture"
    );

    // The restart restores the row frozen, off every list, and nothing is said.
    let restored_item = Uuid::from_u128(0x28812);
    let (sink2, notes2) = channel_sink();
    let restored = thread
        .restore_script(
            restored_item,
            asset(32),
            &src,
            &saved[0].state,
            saved[0].lifecycle.clone(),
            saved[0].sleep_rest_ms,
            sink2,
            None,
        )
        .unwrap();
    assert!(
        restored.sleep > 0.0,
        "the payload still holds the sleep: {}",
        restored.sleep
    );
    assert_eq!(
        thread
            .session_state(restored_item)
            .unwrap()
            .expect("the frozen session is held")
            .runstate,
        ferroan_scripting::RunState::Waiting,
        "a frozen restore is on no scheduler list"
    );
    no_notes(&notes2);

    // The owner ticks Running. The rest of the sleep comes back at the rebased
    // deadline, the session is not queued, and nothing is said.
    assert!(
        thread.region_set_enabled(restored_item, true).unwrap(),
        "the restored session was there to start"
    );
    thread.set_region_clock(Some(later)).unwrap();
    let armed = thread
        .session_state(restored_item)
        .unwrap()
        .expect("the restored session is held");
    assert_eq!(
        armed.runstate,
        ferroan_scripting::RunState::Sleeping,
        "the start arms the sleep it kept instead of queueing the session"
    );
    assert_eq!(
        armed.wake,
        Some(later + 200),
        "the wake is the row's remaining sleep added to the restoring reading: \
         10 100 restored, 200 left, 10 300 due — not the payload's whole 300 ms \
         duration, which would schedule 10 400"
    );
    no_notes(&notes2);

    // The sleep's own deadline says it: the restored handler resumes after the
    // sleep and says `b`, and never says `a` again.
    thread.set_region_clock(Some(later + 400)).unwrap();
    let says = says_then_settle(&notes2, 1);
    assert_eq!(
        says.iter().map(|s| s.message.clone()).collect::<Vec<_>>(),
        vec![b"b".to_vec()],
        "the restored sleeper resumes inside the handler when its wake falls due"
    );
    assert_eq!(
        thread
            .session_state(item)
            .unwrap()
            .expect("the stopped original is still held")
            .runstate,
        ferroan_scripting::RunState::Waiting,
        "the restore's start left the stopped original alone"
    );

    thread.stop().unwrap();
}

/// Q799's review FIX on its enabled half, and the save side's other reading:
/// the row a session the owner never stopped leaves when the region goes down
/// with it asleep, and the wake the restart gives back.
///
/// Every restore above that carries a remainder restores a stopped or a
/// terminated row, so each reaches `start_after_stop`'s kept figure and none
/// reaches `schedule_held`. This one restores an enabled row, which is the
/// production restart case for a sleeping script — the region down and up with
/// the owner's flag still on — and the figure it carries comes off the sleep
/// heap rather than off `RegionHeld::stopped`.
///
/// The pin keeps one `NextWakeup`, saves its remainder clamped at the capture
/// (`SerializedRuntimeState.cs` 228-236), rebases it on the restoring clock
/// (317-320) and tracks it for an enabled row
/// (`PhloxExecutionScheduler.cs` 456-462). The engine's payload cannot give
/// that figure: its sleep field is the whole 300 ms duration and nothing counts
/// it down (`Executor/src/Script.cpp` 224, 321, 696, 886 and 923). So an
/// implementation that drops the row's figure on this path and adds the
/// payload's duration to the restoring reading schedules 10 400 and the wake
/// assertion below is red; one that ignores a remainder here altogether queues
/// the session instead, whose next drive's `region_continue` clears the
/// engine's sleep on the premise that the host served it, so the run at the end
/// says `b` with the start.
#[test]
fn a_restored_running_sleeper_wakes_on_the_heap_s_remainder() {
    let src = source(&format!(
        "{{ llSay(0, \"a\"); llSleep({SLEEP}); llSay(0, \"b\"); }}"
    ));
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28831);
    let (sink, _notes) = channel_sink();
    // The start's own reading with the sleep armed 300 ms past it, and the
    // owner's flag never leaves it on.
    let asleep_at = 10_000u64;
    thread.set_region_clock(Some(asleep_at)).unwrap();
    let start = thread
        .region_start(
            item,
            asset(51),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();
    assert!(start.sleep > 0.0, "the start stops at the sleep");
    let asleep = thread
        .session_state(item)
        .unwrap()
        .expect("the session is held");
    assert_eq!(
        asleep.runstate,
        ferroan_scripting::RunState::Sleeping,
        "the start leaves the session asleep on the heap"
    );
    assert_eq!(
        asleep.wake,
        Some(asleep_at + 300),
        "the start arms the sleep at its own reading"
    );

    // 100 ms of the 300 ms sleep is served by the time the region goes down,
    // which is the review probe's 10 100 ms reading, and the save runs on the
    // session the owner left enabled.
    let later = 10_100u64;
    thread.set_region_clock(Some(later)).unwrap();
    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the one held script is saved");
    assert!(
        saved[0].lifecycle.general_enable,
        "the owner never stopped it, so the row carries the enable"
    );
    assert_eq!(
        saved[0].sleep_rest_ms,
        Some(200),
        "the row carries the sleep heap's remainder — 10 300 due at the capture \
         10 100 — and not the payload's whole 300 ms duration"
    );

    // The restart restores the row born enabled, the arm that puts a session on
    // the lists from its payload rather than from a stop's kept figure. It runs
    // on a second thread, and not on this one, for two reasons: the region that
    // saved the row is the region that went down with it, and
    // `SessionState::wake` answers the sleep heap's earliest wake rather than
    // the session's. The original still sleeps on this thread's heap at
    // 10 300, and would answer that figure whether the restore scheduled its
    // own remainder or the payload's whole 300 ms duration — the rebased wake
    // *is* the original's deadline — so a wake read here would witness nothing.
    let mut restart = ScriptThread::start().unwrap();
    restart.set_region_clock(Some(later)).unwrap();
    let restored_item = Uuid::from_u128(0x28832);
    let (sink2, notes2) = channel_sink();
    let restored = restart
        .restore_script(
            restored_item,
            asset(52),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            saved[0].sleep_rest_ms,
            sink2,
            None,
        )
        .unwrap();
    assert!(
        restored.sleep > 0.0,
        "the payload still holds the sleep: {}",
        restored.sleep
    );
    let armed = restart
        .session_state(restored_item)
        .unwrap()
        .expect("the restored session is held");
    assert_eq!(
        armed.runstate,
        ferroan_scripting::RunState::Sleeping,
        "the enabled restore parks the row on the sleep heap"
    );
    assert_eq!(
        armed.wake,
        Some(later + 200),
        "the wake is the heap's remainder added to the restoring reading: \
         10 100 restored, 200 left, 10 300 due — not the payload's whole 300 ms \
         duration, which would schedule 10 400"
    );
    no_notes(&notes2);

    // The sleep's own deadline says it: the restored handler resumes after the
    // sleep and says `b`, and never says `a` again.
    restart.set_region_clock(Some(later + 400)).unwrap();
    let says = says_then_settle(&notes2, 1);
    assert_eq!(
        says.iter().map(|s| s.message.clone()).collect::<Vec<_>>(),
        vec![b"b".to_vec()],
        "the restored sleeper resumes inside the handler when its wake falls due"
    );

    restart.stop().unwrap();
    thread.stop().unwrap();
}

/// Q799's review FIX, the expired half: a row saved after the sleep's wake
/// passed carries **zero** remaining time, not the payload's whole duration,
/// and the owner's start does not buy the script a further sleep.
///
/// The pin clamps the capture: `NextWakeup` in the past becomes
/// `StateCapturedOn` (`SerializedRuntimeState.cs` 228-236), so the rebase at
/// 317-320 adds nothing and `StartAfterStop` 2121-2124 tracks a wake that is
/// already due. The engine's payload still answers the whole 300 ms here, so
/// an implementation that keeps no remainder across a save of a stopped
/// session falls back to that duration and schedules the sleep 300 ms past the
/// restore. The region clock stays frozen at the restoring reading for the rest
/// of the test, so the difference is not a matter of waiting long enough: the
/// correct wake is due *at* that reading and the drive that follows the start
/// resumes the handler, while the payload's duration keeps the script asleep at
/// a clock that never moves.
///
/// The `sleep_rest_ms` figure is the other half of the witness: `Some(0)` is
/// what the clamp leaves, and `None` — what a save that reads only the sleep
/// heap leaves for a session the owner stopped, the stop having taken its wake
/// off the heap — sends the restore to the payload's duration instead.
#[test]
fn a_restored_stopped_sleeper_whose_wake_passed_is_due_at_once() {
    let src = source(&format!(
        "{{ llSay(0, \"a\"); llSleep({SLEEP}); llSay(0, \"b\"); }}"
    ));
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28821);
    let (sink, _notes) = channel_sink();
    // The sleep begins at 10 000 ms and is due at 10 300 ms.
    let stopped_at = 10_000u64;
    thread.set_region_clock(Some(stopped_at)).unwrap();
    let start = thread
        .region_start(
            item,
            asset(41),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();
    assert!(start.sleep > 0.0, "the start stops at the sleep");

    // The owner stops it, and the save runs 1 900 ms later — past the wake.
    assert!(
        thread.region_set_enabled(item, false).unwrap(),
        "the session was there to stop"
    );
    let later = 12_000u64;
    thread.set_region_clock(Some(later)).unwrap();

    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the one held script is saved");
    assert_eq!(
        saved[0].sleep_rest_ms,
        Some(0),
        "the clamp leaves zero remaining time for a wake that passed before the \
         save, not the payload's whole 300 ms duration"
    );

    // The restart restores the row frozen and the owner ticks Running.
    let restored_item = Uuid::from_u128(0x28822);
    let (sink2, notes2) = channel_sink();
    thread
        .restore_script(
            restored_item,
            asset(42),
            &src,
            &saved[0].state,
            saved[0].lifecycle.clone(),
            saved[0].sleep_rest_ms,
            sink2,
            None,
        )
        .unwrap();
    no_notes(&notes2);

    // The owner ticks Running at the reading the row was saved at. The wake the
    // clamp left is already due there, so the drive that follows the start
    // resumes the handler and says `b`; a row that bought the payload's whole
    // duration is asleep until 12 300 on a clock frozen at 12 000, and says
    // nothing at all here.
    assert!(
        thread.region_set_enabled(restored_item, true).unwrap(),
        "the restored session was there to start"
    );
    thread.set_region_clock(Some(later)).unwrap();
    let says = says_then_settle(&notes2, 1);
    assert_eq!(
        says.iter().map(|s| s.message.clone()).collect::<Vec<_>>(),
        vec![b"b".to_vec()],
        "an expired sleep is served at once instead of repeating its duration"
    );

    thread.stop().unwrap();
}

/// Q799's FIX 5, the engine's half: a kill's row carries the reason, and the
/// restored session is born terminated, so a region restart neither runs a
/// script the engine killed nor hides why it is stopped. A reset is the way
/// back, which is the pin's own route (`ResetNow`'s crashed arm 861-867, and
/// the capture's `restart-running yes`).
#[test]
fn a_killed_scripts_saved_row_restores_terminated_until_a_reset() {
    // The crash lands on a later drive, not the start's own: the engine frees
    // the instance when a first drive returns the kill code, so a script that
    // ends inside its `state_entry` never reaches the held set at all — the
    // window the entry records and the brief left open. The sleep parks the
    // start, and the call that ends it runs on the drive that resumes it,
    // which is `TerminateWithError`'s own shape (3452-3478).
    let src = source(&format!(
        "{{ llSay(0, \"up\"); llSleep({SLEEP}); llModPow(1, 1, 0); }}"
    ));
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28804);
    let (sink, notes) = channel_sink();
    thread
        .region_start(
            item,
            asset(23),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();

    let (said, message) = wait_killed(&notes);
    assert_eq!(
        message, CRASH_MESSAGE,
        "the kill carried the engine's message"
    );
    assert_eq!(
        said.first().map(|s| s.message.clone()),
        Some(b"up".to_vec()),
        "the script's own say ran before the call that ended it"
    );
    let killed = wait_lifecycle(&thread, item, |lifecycle| lifecycle.terminated);
    assert!(!killed.general_enable, "a kill turns the owner's flag off");
    assert!(!killed.running, "a terminated script is not running");

    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the killed session is still held and saved");
    assert_eq!(
        saved[0].lifecycle,
        SavedLifecycle {
            general_enable: false,
            terminated: Some(CRASH_MESSAGE.to_owned()),
        },
        "the row carries the reason the pin's tag 26 carries"
    );

    // The restart restores the row terminated.
    let frozen_item = Uuid::from_u128(0x28805);
    let (sink2, notes2) = channel_sink();
    thread
        .restore_script(
            frozen_item,
            asset(24),
            &src,
            &saved[0].state,
            saved[0].lifecycle.clone(),
            saved[0].sleep_rest_ms,
            sink2,
            None,
        )
        .unwrap();
    let frozen = thread
        .region_lifecycle(frozen_item)
        .unwrap()
        .expect("the frozen session is held");
    assert!(
        frozen.terminated,
        "the restored session is born terminated, as IsTerminated answers"
    );
    assert!(!frozen.running, "a terminated restore is not running");
    no_notes(&notes2);

    // The reset clears the reason, turns the flag on and re-queues, and the
    // fresh `state_entry` runs — which ends in the same call, so the kill
    // arrives again. The say is the witness that the script ran at all.
    assert!(
        thread.region_reset(frozen_item).unwrap(),
        "the session was there to reset"
    );
    let restarted = wait_lifecycle(&thread, frozen_item, |lifecycle| !lifecycle.terminated);
    assert!(restarted.running, "the reset starts a terminated script");

    let until = Instant::now() + WAIT;
    let mut said = Vec::new();
    while said.is_empty() {
        let left = until.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "the reset's state_entry never ran");
        match notes2.recv_timeout(left) {
            Ok(RegionNote::Says(more)) => said.extend(more),
            Ok(RegionNote::Ran(_)) | Ok(RegionNote::Killed { .. }) => {}
            Ok(note) => panic!("an unexpected note arrived: {note:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("the reset's state_entry never said anything")
            }
        }
    }
    assert_eq!(
        said.iter().map(|s| s.message.clone()).collect::<Vec<_>>(),
        vec![b"up".to_vec()],
        "the reset ran a fresh state_entry"
    );

    thread.stop().unwrap();
}

/// The owner's tick of Running on a script the engine ended is the pin's own
/// restart route, and it is not the reset door.
///
/// `ApplyEnableDisable` answers an enable on a terminated script with
/// `ResetNow` and returns — "Ticking Running on a crashed script starts it
/// fresh, never from its dead frame" (`PhloxExecutionScheduler.cs` 2045-2046)
/// — and `ChangeEnabledStatus` (774-783) enqueues that request rather than
/// applying it, so the route is the queue the pass drains between its wake
/// handling and its drives. Both of this file's and the lifecycle test's
/// terminated sessions restart through `region_reset`, which calls `reset_held`
/// directly and never passes the arm, so the arm's own route had no witness:
/// an enable falling through to `apply_enable_disable` would turn the owner's
/// flag on, leave the reason standing and be refused by the drive's guard, and
/// the session would read running while it said nothing at all.
///
/// The kill lands on a later drive, for the reason the test above gives, and
/// the fresh `state_entry` ends in the same call, so the say is the witness
/// that the enable ran a script rather than only relabelling one.
#[test]
fn an_enable_on_a_terminated_script_restarts_it_through_the_reset() {
    let src = source(&format!(
        "{{ llSay(0, \"up\"); llSleep({SLEEP}); llModPow(1, 1, 0); }}"
    ));
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28806);
    let (sink, notes) = channel_sink();
    thread
        .region_start(
            item,
            asset(25),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();

    let (_, message) = wait_killed(&notes);
    assert_eq!(
        message, CRASH_MESSAGE,
        "the kill carried the engine's message"
    );
    let killed = wait_lifecycle(&thread, item, |lifecycle| lifecycle.terminated);
    assert!(!killed.general_enable, "a kill turns the owner's flag off");
    assert!(!killed.running, "a terminated script is not running");

    // The owner ticks Running. The request is recorded on the session and
    // applied on a later pass, which is the whole of what this door does.
    assert!(
        thread.region_set_enabled(item, true).unwrap(),
        "the session was there to ask about"
    );

    let restarted = wait_lifecycle(&thread, item, |lifecycle| !lifecycle.terminated);
    assert!(
        restarted.general_enable,
        "the reset an enable reaches turned the owner's flag back on"
    );
    assert!(
        restarted.running,
        "a terminated script an owner enables runs, and reads running"
    );

    let until = Instant::now() + WAIT;
    let mut said = Vec::new();
    while said.is_empty() {
        let left = until.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "the enable's reset never ran a fresh state_entry"
        );
        match notes.recv_timeout(left) {
            Ok(RegionNote::Says(more)) => said.extend(more),
            Ok(RegionNote::Ran(_)) | Ok(RegionNote::Killed { .. }) => {}
            Ok(note) => panic!("an unexpected note arrived: {note:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("the enable's reset never said anything")
            }
        }
    }
    assert_eq!(
        said.iter().map(|s| s.message.clone()).collect::<Vec<_>>(),
        vec![b"up".to_vec()],
        "the enable ran a fresh state_entry"
    );

    thread.stop().unwrap();
}

/// Region stop saves every script's thread, and each restores on its own.
///
/// Both scripts sleep inside `state_entry`, so both are held mid-handler when
/// the save runs, and each carries a local the engine keeps on the thread's
/// stack. The payloads are the scripts' own: each restores onto its own
/// source, resumes inside the handler after the sleep, and says the local its
/// own thread held — a payload with the other script's stack would say the
/// other script's number.
#[test]
fn save_scripts_saves_every_held_scripts_thread() {
    let src_a = source(&format!(
        "{{ integer tag = 101; llSleep({SLEEP}); llSay(0, (string)tag); }}"
    ));
    let src_b = source(&format!(
        "{{ integer tag = 202; llSleep({SLEEP}); llSay(0, (string)tag); }}"
    ));
    let mut thread = ScriptThread::start().unwrap();
    let item_a = Uuid::from_u128(0x28603);
    let item_b = Uuid::from_u128(0x28601);

    let (sink_a, _notes_a) = channel_sink();
    let (sink_b, _notes_b) = channel_sink();
    thread
        .region_start(
            item_a,
            asset(10),
            &src_a,
            CHANGED_REGION_START,
            true,
            sink_a,
            test_routing(),
            None,
        )
        .unwrap();
    thread
        .region_start(
            item_b,
            asset(11),
            &src_b,
            CHANGED_REGION_START,
            true,
            sink_b,
            test_routing(),
            None,
        )
        .unwrap();

    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 2, "both held scripts are saved");
    let items: Vec<Uuid> = saved.iter().map(|s| s.item).collect();
    let mut sorted = items.clone();
    sorted.sort();
    assert_eq!(items, sorted, "the saved scripts come back sorted by item");
    assert!(
        saved.iter().all(|s| !s.state.is_empty()),
        "each payload is not empty"
    );
    assert_ne!(
        saved[0].state, saved[1].state,
        "the two payloads carry the scripts' own stacks"
    );

    // Each restores onto its own source and keeps its own handler and local.
    let item_a2 = Uuid::from_u128(0x28604);
    let item_b2 = Uuid::from_u128(0x28605);
    let payload_a = saved.iter().find(|s| s.item == item_a).unwrap();
    let payload_b = saved.iter().find(|s| s.item == item_b).unwrap();

    let (sink_a2, notes_a2) = channel_sink();
    let (sink_b2, notes_b2) = channel_sink();
    thread
        .restore_script(
            item_a2,
            asset(2),
            &src_a,
            &payload_a.state,
            SavedLifecycle::fresh(),
            None,
            sink_a2,
            None,
        )
        .unwrap();
    thread
        .restore_script(
            item_b2,
            asset(3),
            &src_b,
            &payload_b.state,
            SavedLifecycle::fresh(),
            None,
            sink_b2,
            None,
        )
        .unwrap();

    wait_finished(&thread, item_a2);
    wait_finished(&thread, item_b2);
    let says_a = says_then_settle(&notes_a2, 1);
    let says_b = says_then_settle(&notes_b2, 1);
    assert_eq!(
        says_a[0].message,
        b"101".to_vec(),
        "the first payload resumes with its own local"
    );
    assert_eq!(
        says_b[0].message,
        b"202".to_vec(),
        "the second payload resumes with its own local"
    );

    thread.stop().unwrap();
}

/// A save submitted while the thread is actively driving a long script is
/// taken at a drive boundary and restores cleanly.
///
/// The script thread takes commands between passes of its scheduler loop, so
/// this save — submitted at once, racing the loop's drives — is read from a
/// resting script. The ordering is the loop's own and is not what this test
/// forces: the shim's in-execution guard is a backstop for a mid-call save
/// that the loop already rules out, and no test here can drive it. What this
/// test proves is the consistency the real path produces — the payload
/// restores, the restored session is held, and both the original and the
/// restored script reach rest without a fault.
#[test]
fn a_save_while_the_thread_is_busy_restores_cleanly() {
    let src = source(
        "{ integer i; integer n; for (i = 0; i < 20000000; i++) { n += i; } llSay(0, \"done\"); }",
    );
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28606);
    let (sink, notes) = channel_sink();
    thread
        .region_start(
            item,
            asset(12),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();

    // Submitted at once, so it races the scheduler's drives.
    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the held script is saved");
    assert!(!saved[0].state.is_empty(), "the payload is not empty");

    let item2 = Uuid::from_u128(0x28607);
    let (sink2, notes2) = channel_sink();
    thread
        .restore_script(
            item2,
            asset(4),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            None,
            sink2,
            None,
        )
        .unwrap();
    assert!(
        thread.region_state(item2).unwrap().is_some(),
        "the restored session is held"
    );

    // Both the original and the restored session reach rest without a fault.
    let held = wait_finished(&thread, item);
    assert!(held.finished, "the original finishes");
    let held2 = wait_finished(&thread, item2);
    assert!(held2.finished, "the restored session finishes");

    // Drain both sinks; a fault would panic here, which is the point.
    let _ = says_then_settle(&notes, 1);
    let _ = says_then_settle(&notes2, 1);

    thread.stop().unwrap();
}

/// A restored item takes the item's place in the held set: a second restore
/// of a held item is refused as the held item, and the same payload restores
/// onto an item the thread does not hold.
#[test]
fn restore_refuses_an_item_already_held() {
    let src = source("{ llSay(0, \"once\"); }");
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28608);
    let (sink, _notes) = channel_sink();
    thread
        .region_start(
            item,
            asset(13),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();
    let saved = thread.save_scripts().unwrap();

    let (sink2, _notes2) = channel_sink();
    let error = thread
        .restore_script(
            item,
            asset(5),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            None,
            sink2,
            None,
        )
        .expect_err("the held item's restore is refused");
    assert_eq!(
        error,
        ScheduleError::Engine("the item is already held on the script thread".to_owned()),
        "the refusal is the held-item one, not an unrelated failure"
    );

    // The positive control: the same payload onto an item the thread does not
    // hold restores, so the refusal above is about the held item and not the
    // payload.
    let other = Uuid::from_u128(0x2860a);
    let (sink3, _notes3) = channel_sink();
    thread
        .restore_script(
            other,
            asset(6),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            None,
            sink3,
            None,
        )
        .expect("an item the thread does not hold restores");

    thread.stop().unwrap();
}

/// Both buffers are bounded before the bytes are copied, on their limit ids.
#[test]
fn restore_refuses_a_source_or_state_past_its_cap() {
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28609);
    let state = vec![0u8; 16];

    let long_source = vec![b'x'; 1_048_577];
    let error = thread
        .restore_script(
            item,
            asset(7),
            &long_source,
            &state,
            SavedLifecycle::fresh(),
            None,
            channel_sink().0,
            None,
        )
        .expect_err("the source is past the chunk cap");
    assert_eq!(
        error,
        ScheduleError::Chunk,
        "the source refusal is the chunk cap"
    );

    let long_state = vec![0u8; STATE_BYTES as usize + 1];
    let error = thread
        .restore_script(
            item,
            asset(8),
            b"default {}",
            &long_state,
            SavedLifecycle::fresh(),
            None,
            channel_sink().0,
            None,
        )
        .expect_err("the state is past the cap");
    assert_eq!(
        error,
        ScheduleError::Saved,
        "the state refusal is the saved cap"
    );

    thread.stop().unwrap();
}

/// The payload's bytes with their u32 memory-limit field set to `limit`,
/// the layout walk validated: the two `EXEC` fingerprints and their zero
/// required-features words, then the core section's u32 length, the f32
/// sleep and the u32 limit — the order `Script::restoreState` reads
/// (`Executor/src/Script.cpp` 726 at the pin). A payload that is not this
/// layout fails here rather than patching the wrong bytes.
fn with_memory_limit(payload: &[u8], limit: u32) -> Vec<u8> {
    assert_eq!(&payload[0..4], b"EXEC", "the base fingerprint tag");
    assert_eq!(&payload[20..24], b"EXEC", "the concrete fingerprint tag");
    assert_eq!(payload[12..20], [0u8; 8], "the base required features");
    assert_eq!(payload[32..40], [0u8; 8], "the concrete required features");
    let core_len = usize::try_from(u32::from_le_bytes(payload[40..44].try_into().unwrap()))
        .expect("a length fits a usize");
    assert!(
        44 + core_len <= payload.len() && 52 <= 44 + core_len,
        "the memory-limit field is inside the core section"
    );
    let mut out = payload.to_vec();
    out[48..52].copy_from_slice(&limit.to_le_bytes());
    out
}

/// The `script.restored-memory` refusal count in this process's diag.
fn restored_memory_refusals() -> u64 {
    const PREFIX: &str =
        "ferroan_limit_hits_total{limit=\"script.restored-memory\",action=\"refuse\"}";
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(PREFIX))
        .and_then(|rest| rest.trim().parse().ok())
        .unwrap_or(0)
}

/// A restored payload whose memory limit is above the engine default is
/// refused on `script.restored-memory`, on the real path: the engine's
/// `restoreState` applies the payload's own limit, and the restore entry
/// refuses the session before it is held. The same payload with its own
/// limit restores, so the refusal is the limit and not the patch.
#[test]
fn restore_refuses_a_payload_above_the_default_memory_limit() {
    let src = source("{ llSay(0, \"once\"); }");
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x2860b);
    let (sink, _notes) = channel_sink();
    thread
        .region_start(
            item,
            asset(14),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();
    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the held script is saved");

    let before = restored_memory_refusals();
    let raised_limit = DEFAULT_MEMORY_LIMIT as u32 * 2;
    let raised = with_memory_limit(&saved[0].state, raised_limit);
    let item2 = Uuid::from_u128(0x2860c);
    let (sink2, _notes2) = channel_sink();
    let error = thread
        .restore_script(
            item2,
            asset(15),
            &src,
            &raised,
            SavedLifecycle::fresh(),
            None,
            sink2,
            None,
        )
        .expect_err("the payload's limit is above the default");
    assert_eq!(
        error,
        ScheduleError::MemoryLimit,
        "the refusal is the memory-limit one, not an unrelated failure"
    );
    assert_eq!(
        restored_memory_refusals(),
        before + 1,
        "the refusal reports on script.restored-memory"
    );
    assert!(
        ferroan_diag::render().contains(&format!(
            "limit script.restored-memory hard refuse configured={DEFAULT_MEMORY_LIMIT} observed={raised_limit}"
        )),
        "the readout reports the payload's own limit"
    );
    assert!(
        thread.region_state(item2).unwrap().is_none(),
        "the refused session is not held"
    );

    // The positive control: the same payload with its own limit restores.
    let item3 = Uuid::from_u128(0x2860d);
    let (sink3, _notes3) = channel_sink();
    thread
        .restore_script(
            item3,
            asset(16),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            None,
            sink3,
            None,
        )
        .expect("the payload with the default limit restores");
    assert!(
        thread.region_state(item3).unwrap().is_some(),
        "the restored session is held"
    );

    thread.stop().unwrap();
}

/// The bounded save of a free command loop answers the way the unbounded
/// save does: the held scripts' threads come back sorted and whole, and the
/// bound never runs out (Q802's stop save with the pin's own 5 s join,
/// `PhloxMasterScheduler.cs` 93-97).
#[test]
fn a_bounded_save_answers_when_the_command_loop_is_free() {
    let src = source(&format!(
        "{{ integer tag = 101; llSleep({SLEEP}); llSay(0, (string)tag); }}"
    ));
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28701);
    let (sink, _notes) = channel_sink();
    thread
        .region_start(
            item,
            asset(20),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();

    match thread.save_scripts_within(Duration::from_secs(30), None) {
        BoundedSave::Saved(entries) => {
            assert_eq!(entries.len(), 1, "the one held script is saved");
            assert_eq!(entries[0].item, item);
            assert_eq!(entries[0].asset, asset(20));
            assert!(!entries[0].state.is_empty(), "the payload is not empty");
        }
        BoundedSave::Refused(error) => panic!("the free loop refused the save: {error}"),
        BoundedSave::GivenUp => {
            panic!("the free loop crossed a 30 s bound and gave its save up")
        }
    }

    thread.stop().unwrap();
}

/// The bounded save of a stopped thread answers the refusal the caller's own
/// stop would: the command cannot be queued, and the error comes back as
/// `Refused` rather than a wait that crosses the bound (Q802's closed-thread
/// answer, the same error `save_scripts` returns).
#[test]
fn a_bounded_save_of_a_stopped_thread_is_refused() {
    let mut thread = ScriptThread::start().unwrap();
    thread.stop().unwrap();
    match thread.save_scripts_within(Duration::from_secs(30), None) {
        BoundedSave::Refused(_) => {}
        BoundedSave::Saved(entries) => panic!("a stopped thread saved {} entries", entries.len()),
        BoundedSave::GivenUp => {
            panic!("a stopped thread gave its save up at the bound instead of refusing it")
        }
    }
}

/// The bound runs out when a script still inside an execute call holds the
/// command loop, and the wait is given up while the save is not (Q802's
/// crossing): the save stands in the queue behind the drive, the script's one
/// `llGetTime` scene call blocks the drive until the test releases it, and
/// `save_scripts_within` reports the crossing on `script.save-bound` and answers
/// `GivenUp` at the bound rather than waiting that drive out — the frame's exit
/// hook owes the region its reaping and its exit, and a script that never
/// returns to its command loop must not hold either. The command keeps its
/// writer, so the payloads the loop serializes when the drive finally returns
/// still reach the store the caller handed it: a give-up costs the wait, not
/// the state.
///
/// The save runs on its own thread because it answers at the bound from there.
/// The first reading is the give-up, taken while the drive still stands in the
/// bridge; the second is the writer's own payloads, arriving after the bound.
/// Both assertions follow the release, because `ScriptThread` joins its thread
/// when it is dropped and this thread is dropped before the gate sender
/// declared above it: a failure taken with the gate still held would hang the
/// run instead of reporting it.
#[test]
fn a_save_that_crossed_its_bound_gives_up_and_its_writer_lands_the_state() {
    let (gate_tx, gate_rx) = mpsc::sync_channel::<()>(1);
    let mut thread = Arc::new(ScriptThread::start().unwrap());
    thread
        .set_scene_bridge(Arc::new(BlockingBridge {
            gate: Mutex::new(Some(gate_rx)),
        }))
        .unwrap();

    // The first drive reads the time and stands in the bridge's call, so the
    // start's completion cannot run either; the async form is the one that
    // returns while the drive is in flight.
    let src = source("{ integer t = (integer)(llGetTime() * 0.0); llSay(0, (string)t); }");
    let item = Uuid::from_u128(0x28702);
    let (sink, _notes) = channel_sink();
    let (done_tx, done_rx) = mpsc::channel();
    thread
        .region_start_async(
            item,
            asset(21),
            &src,
            CHANGED_REGION_START,
            false,
            0,
            true,
            false,
            sink,
            test_routing(),
            None,
            None,
            None,
            Box::new(move |result| {
                let _ = done_tx.send(result);
            }),
        )
        .unwrap();

    // The save, from its own thread, with a bound far shorter than the wait
    // the parked drive costs, and with a writer that forwards the payloads here
    // the way the region's store takes them.
    let (answer_tx, answer_rx) = mpsc::channel();
    let (entries_tx, entries_rx) = mpsc::channel();
    let saver = {
        let thread = Arc::clone(&thread);
        std::thread::spawn(move || {
            let write: Box<dyn FnOnce(Vec<SavedScript>) + Send> =
                Box::new(move |entries: Vec<SavedScript>| {
                    let _ = entries_tx.send(entries);
                });
            let answer = thread.save_scripts_within(Duration::from_millis(200), Some(write));
            let _ = answer_tx.send(answer);
        })
    };

    // The bound ran out with the drive still in flight, so the save answers
    // `GivenUp` from its own thread instead of waiting that drive out. The
    // reading is taken here, with the drive standing in the bridge, and every
    // assertion follows the release.
    let answered_while_parked = answer_rx.recv_timeout(Duration::from_millis(1_000));

    // Release the bridge: the drive finishes, the command loop comes to the
    // save queued behind it, hands its payloads to the writer and answers the
    // start's completion on the worker. The release comes before the assertions
    // because `ScriptThread` joins its thread when it is dropped, and this
    // thread is dropped before the gate sender declared above it: a failure
    // taken with the gate still held would hang the run instead of reporting it.
    gate_tx.send(()).unwrap();

    match answered_while_parked {
        Ok(BoundedSave::GivenUp) => {}
        Ok(BoundedSave::Saved(entries)) => panic!(
            "the save answered {} entries inside its 200 ms bound, with the drive still in flight",
            entries.len()
        ),
        Ok(BoundedSave::Refused(error)) => {
            panic!("the parked loop refused the save instead of giving its wait up: {error}")
        }
        Err(_) => panic!(
            "the save never answered at its bound while its drive was still in flight, so the \
             frame worker's exit is gated on the script thread"
        ),
    }

    match entries_rx.recv_timeout(WAIT) {
        Ok(entries) => {
            assert_eq!(
                entries.len(),
                1,
                "the save that gave its wait up still wrote the held session"
            );
            assert_eq!(entries[0].item, item);
            assert_eq!(entries[0].asset, asset(21));
            assert!(!entries[0].state.is_empty(), "the payload is not empty");
        }
        Err(error) => {
            panic!("the writer never landed the payloads once its drive returned: {error}")
        }
    }

    done_rx
        .recv_timeout(WAIT)
        .expect("the start's completion ran once the drive finished")
        .expect("the start ran");

    saver.join().unwrap();
    let thread = Arc::get_mut(&mut thread).expect("the saver thread let the thread go");
    thread.stop().unwrap();
}

/// The restore's completion form returns at once while the command loop is
/// parked, and `done` runs on the worker once it frees — the property the
/// frame's restart arm rides (Q802's deadlock fix: a loop blocked on the
/// restore's answer freezes the very thread that would answer, because the
/// command loop takes commands only between drive passes). The payload is
/// saved while the loop is still free; then a fresh start's drive is parked
/// in the bridge's blocking call; the restore's command queues behind it;
/// `restore_script_async` answers `Ok` without waiting and `done` has not
/// run; after the release the parked drive finishes and the restore's record
/// arrives on the worker.
#[test]
fn an_async_restore_returns_while_the_command_loop_is_parked() {
    // The payload, saved while the loop is free.
    let src = source(&format!(
        "{{ integer tag = 101; llSleep({SLEEP}); llSay(0, (string)tag); }}"
    ));
    let mut thread = ScriptThread::start().unwrap();
    let item_a = Uuid::from_u128(0x28703);
    let (sink_a, _notes_a) = channel_sink();
    thread
        .region_start(
            item_a,
            asset(30),
            &src,
            CHANGED_REGION_START,
            true,
            sink_a,
            test_routing(),
            None,
        )
        .unwrap();
    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the one held script's payload saves");

    // Park the loop: the bridge installed, a fresh start whose first drive
    // reads the time and stands in the call.
    let (gate_tx, gate_rx) = mpsc::sync_channel::<()>(1);
    thread
        .set_scene_bridge(Arc::new(BlockingBridge {
            gate: Mutex::new(Some(gate_rx)),
        }))
        .unwrap();
    let item_b = Uuid::from_u128(0x28704);
    let src_b = source("{ integer t = (integer)(llGetTime() * 0.0); llSay(0, (string)t); }");
    let (sink_b, _notes_b) = channel_sink();
    thread
        .region_start_async(
            item_b,
            asset(31),
            &src_b,
            CHANGED_REGION_START,
            false,
            0,
            true,
            false,
            sink_b,
            test_routing(),
            None,
            None,
            None,
            Box::new(|_| {}),
        )
        .unwrap();

    // The restore, on the completion form: it queues behind the parked drive
    // and returns at once.
    let item_c = Uuid::from_u128(0x28705);
    let (sink_c, _notes_c) = channel_sink();
    let (done_tx, done_rx) = mpsc::channel();
    let sent = thread.restore_script_async(
        item_c,
        asset(30),
        &src,
        &saved[0].state,
        SavedLifecycle::fresh(),
        None,
        sink_c,
        None,
        Box::new(move |result| {
            let _ = done_tx.send(result);
        }),
    );
    assert!(
        sent.is_ok(),
        "the restore's command queued while the loop was parked"
    );
    assert!(
        done_rx.try_recv().is_err(),
        "the restore answered while its command loop was still parked"
    );

    // Release the bridge: the parked drive finishes, the loop takes the
    // restore, and the record arrives on the worker.
    gate_tx.send(()).unwrap();
    done_rx
        .recv_timeout(WAIT)
        .expect("the restore's completion ran once the loop freed")
        .expect("the restore ran");

    thread.stop().unwrap();
}
/// What a region restart's restore seats, read where the frame reads it
/// (Q802).
///
/// The arm's `if let Some(routing)` guard (`thread.rs` 8044) does two things,
/// and this test carries two observations rather than one because the two
/// are observed by different means: the seat by what the script survives,
/// the mark by the accessor the frame's own run-time calls go through.
///
/// The service bodies. `llGetNextEmail`'s body is registered
/// unconditionally (`seat_service_bodies` calls `email_registrations`, boxing
/// `None` when the session carries no ask), and the lane's own note is that a
/// function with no registration faults the session (`lane.rs`) — so with the
/// seat call removed the script dies at the call, the session is retired, and
/// the say after it never arrives; that is where `wait_finished` below
/// surfaces it, as a held session that is no longer held. The thread boxes no
/// service source here, so the body answers the pin's missing-module return
/// and the session resumes: the same production path
/// `a_no_source_start_resumes_without_posting_or_reporting` proves for a
/// start, and the seat the restore owes is the one that start does not.
///
/// The run-time mark. `SharedRuntime::runtime_s` answers `None` when no mark
/// is held, so the mark and not a script's `llGetTime` is the observation: the
/// frame answers that call from the mark on its own thread
/// (`bindings/get_time.cpp` 11-16), and a thread-level bridge that answered
/// `SCENE_GET_TIME` itself would prove nothing about it. `script_main`
/// publishes one from three arms — `Command::RegionStart`,
/// `Command::RegionStartDocument` and `Command::Restore` — and a poster
/// records one ahead of the queue in `ScriptThread::post_admission`. The
/// restore's sits outside the routing test that seats the bodies, so a restore
/// answers `Some` with routing and `Some` without it (Q841's review FIX A):
/// the session is held either way and the `llGetTime` family answers from the
/// mark either way, so the admission record the frame's `let_go` reads to
/// decide whether an item is admitted has to say so either way. The unrouted
/// form is reached by tests only, the frame loop's one restore in
/// `script_save.rs` always routing, so the record becoming complete is not a
/// behaviour change on the grid. `docs/found/Q802.md` bullets 4 and 5 claim
/// this arm's two effects.
///
/// The script is the file's template with one call added between the sleep
/// and the final say: the save captures it asleep, the restore resumes it
/// after the sleep, and both the call and the say belong to the restored
/// session.
#[test]
fn a_routed_restore_seats_the_service_body_and_publishes_a_fresh_mark() {
    let src = source(&format!(
        "{{ llSay(0, \"a\"); llSleep({SLEEP}); llGetNextEmail(\"\", \"\"); llSay(0, \"asked\"); }}"
    ));
    let mut thread = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x28711);
    let (sink, _notes) = channel_sink();

    let start = thread
        .region_start(
            item,
            asset(41),
            &src,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .unwrap();
    assert!(start.sleep > 0.0, "the start stops at the sleep");

    // The save runs on the command loop, between execute calls: the script is
    // resting, asleep inside its handler, as the template above establishes.
    let saved = thread.save_scripts().unwrap();
    assert_eq!(saved.len(), 1, "the one held script is saved");
    assert!(!saved[0].state.is_empty(), "the payload is not empty");

    // The routed restore: the part the item lives in, with no gate facts and
    // no local id, both of which the arm documents as legal `None`s.
    let item2 = Uuid::from_u128(0x28712);
    let (sink2, notes2) = channel_sink();
    let restored = thread
        .restore_script(
            item2,
            asset(42),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            None,
            sink2,
            Some(ferroan_scripting::RestoreRouting {
                object: Uuid::from_u128(0x28713),
                facts: None,
                local: None,
            }),
        )
        .unwrap();
    assert!(
        restored.sleep > 0.0,
        "the restored script keeps the sleep: {}",
        restored.sleep
    );

    // The mark, through the accessor the frame reads: a region restart's
    // restore publishes one, before the first drive after the restore.
    let runtime = thread.shared_runtime();
    assert!(
        runtime
            .runtime_s(ferroan_scripting::SessionId::Item(item2))
            .is_some(),
        "the routed restore published the run-time mark the guard carries"
    );

    // The arm's other side: an unrouted restore of the same payload still seats
    // neither the service bodies nor an owner, its scene calls refused as they
    // always were (Q432c), and it publishes the mark too (Q841's review FIX A).
    // The session is held either way, so the admission record the frame's
    // `let_go` reads to decide whether an item is admitted has to say so either
    // way; a restore with no routing that published nothing would be let go
    // with no record and then held with nothing owed to end it. The synchronous
    // form waits for the completion, so the mark stands by the time this reads
    // it and the assertion is not a race against the command loop.
    let item3 = Uuid::from_u128(0x28714);
    let (sink3, _notes3) = channel_sink();
    thread
        .restore_script(
            item3,
            asset(43),
            &src,
            &saved[0].state,
            SavedLifecycle::fresh(),
            None,
            sink3,
            None,
        )
        .unwrap();
    assert!(
        runtime
            .runtime_s(ferroan_scripting::SessionId::Item(item3))
            .is_some(),
        "an unrouted restore holds the session and publishes the mark too, so \
         the frame can let the item go and be owed an end for it"
    );

    // The seat, observed where it shows: the restored session lives past the
    // call, so its body was registered and the lane did not fault it shut.
    let held2 = wait_finished(&thread, item2);
    assert!(held2.finished, "the restored session finishes");
    let says2 = says_then_settle(&notes2, 1);
    assert_eq!(
        says2.iter().map(|s| s.message.clone()).collect::<Vec<_>>(),
        vec![b"asked".to_vec()],
        "the restored session answered llGetNextEmail and said the line after \
         it: with no body seated the lane's fault closes the session before it"
    );

    thread.stop().unwrap();
}
