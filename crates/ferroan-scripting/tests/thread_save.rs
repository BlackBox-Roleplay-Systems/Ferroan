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

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_scripting::scene_ids::SCENE_GET_TIME;
use ferroan_scripting::{
    BoundedSave, CHANGED_REGION_START, DEFAULT_MEMORY_LIMIT, EngineLayout, HostSay, RegionNote,
    RegionSink, STATE_BYTES, SavedScript, SceneAnswer, SceneBridge, SceneCall, SceneValue,
    ScheduleError, ScriptThread, StartRouting,
};
use uuid::Uuid;

/// The longest a test waits for the script thread's scheduler loop.
const WAIT: Duration = Duration::from_secs(30);

/// The window that proves nothing more arrived: a say is handed over once.
const SETTLE: Duration = Duration::from_millis(200);

/// The sleep long enough that the save lands while the script is still
/// asleep inside its handler, on a shared machine.
const SLEEP: &str = "0.3";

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
        .restore_script(item2, asset(1), &src, &saved[0].state, sink2, None)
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
        .restore_script(item_a2, asset(2), &src_a, &payload_a.state, sink_a2, None)
        .unwrap();
    thread
        .restore_script(item_b2, asset(3), &src_b, &payload_b.state, sink_b2, None)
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
        .restore_script(item2, asset(4), &src, &saved[0].state, sink2, None)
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
        .restore_script(item, asset(5), &src, &saved[0].state, sink2, None)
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
        .restore_script(other, asset(6), &src, &saved[0].state, sink3, None)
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
        .restore_script(item, asset(7), &long_source, &state, channel_sink().0, None)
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
        .restore_script(item2, asset(15), &src, &raised, sink2, None)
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
        .restore_script(item3, asset(16), &src, &saved[0].state, sink3, None)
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
        .restore_script(item3, asset(43), &src, &saved[0].state, sink3, None)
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
