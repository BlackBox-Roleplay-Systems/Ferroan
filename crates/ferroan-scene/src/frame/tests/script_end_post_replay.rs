// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q841 (P4.20c): the drain's refused post, driven against a real script
//! thread whose command queue is full.
//!
//! `frame/script_ends.rs`'s `drain_script_ends` posts the ends the store
//! recorded through `ScriptThread::end_scripts`, the command channel's
//! non-blocking send, and a full queue comes back `StatsError::Backlog`. That
//! arm is the only thing that keeps an end from being dropped while the script
//! thread takes no command at all, and nothing else in the tree drove it: the
//! store's own `the_batch_is_handed_over_once_and_a_refusal_owes_the_sweep`
//! calls the store's doors directly and never exercises the drain's shipping
//! path, so deleting the arm left every test green.
//!
//! The run here is the real one at every step. A real `ScriptThread` holds a
//! real region-start session, the worker is parked inside one command by the
//! crate's `test-hooks` hook (`ScriptThread::hold_worker`, the same seam the
//! scripting crate's own `a_full_command_queue_is_refused` uses), the command
//! queue is filled to `COMMAND_QUEUE` with real posts, and the drain is the
//! production function over a scene whose store holds a real end recorded by
//! the store's real contents door. What the run witnesses, and what a wrong
//! implementation does instead:
//!
//! - the first drain takes the end off the list, cannot post it, marks the item
//!   let go and owes one retirement sweep. The list is **empty** afterwards,
//!   which is the witness that the refused batch was not retained: a drain that
//!   put it back leaves a row here, and a drain that dropped the end leaves the
//!   mark and the session below standing;
//! - a **second** drain over the still-full queue owes the sweep again and
//!   retains nothing, so the end waits rather than being posted or dropped while
//!   the thread takes nothing at all;
//! - once the worker is released and has worked through the queue, the session
//!   is **still held** and the mark still stands — a refusal ended nothing;
//! - a third drain posts the owed sweep, nothing is owed afterwards, the session
//!   is gone from the thread's own record and the mark is off, so the end that
//!   survived the refusal was applied and not merely owed.
//!
//! The second run,
//! `repeated_departures_against_a_refusing_queue_end_once_capacity_returns`, is
//! the review's own bound: three departures against the same refusing queue, each
//! a different item id, and the cleanup once capacity returns. It witnesses both
//! halves — the store retains no rows and owes one sweep however many departures
//! arrive while the queue refuses, and every one of the three sessions ends with
//! its mark off once the queue takes that one sweep. A retained backlog grows
//! instead: each refusal put its whole batch back ahead of whatever was recorded
//! since, so the list held every id that had departed, each retry copied all of
//! them, and the figure reported the length without bounding it.
//!
//! Every reading is of the store's own list and of the runtime's own mark cell,
//! through the `cfg(test)` `pending_script_ends` and `retire_sweep_owed`
//! read-outs, and not of a counter. `ferroan_diag`'s refusal counts are
//! process-global and every other test in this binary shares them, so an exact
//! delta read would be a race against them; the list and the marks belong to this
//! run alone. The premise the run stands on — that the queue is full at the
//! moment the drain posts — is `park_and_fill`'s own probe, read off the thread
//! and not off a counter either.
//!
//! The second run, `a_retired_item_refuses_a_late_listen`, is the review's own
//! reproduction and needs the same harness: a script that removed its own item
//! and then called `llListen` on the surviving prim. It is the refused post
//! that makes the reading deterministic, because a refused post leaves the mark
//! standing while the queue is full, where an admitted one clears it when the
//! worker handles the batch — and in production the call cannot arrive after
//! that, `end_session` having taken the session off the run queue. The mark
//! itself is read off the runtime the scene holds, which is the script thread's
//! own cell and not a copy.
//!
//! The third run, `a_retired_item_refuses_a_late_regex_listen`, is the review's
//! second point on the same mark and the same harness. `osListenRegex` is the
//! other door that registers, and the pin reaches its `AddSavedListen` at
//! 14063 only after the gate, the null host, the key and both patterns
//! (14056-14062 at Pin10 `7dbaf74dd6`), so the run reads the order as well as
//! the refusal: a retired item's pattern that does not compile still answers
//! the pin's -1 beside its shout, and a valid one answers 0 and registers
//! nothing.
//!
//! The fourth run, `a_row_the_thread_never_held_is_let_go_with_no_record`, is the
//! sweep's own case and the one an itemised post never reaches: two rows leave
//! the same part in one departure, the thread holds a session for one and was
//! never started for the other. Q841's review FIX A changed what the second row
//! costs. The pin marks every row it raises `RemoveScript` for and clears the
//! mark in the `finally` of every unload it performs
//! (`PhloxScriptLoader.cs` 425-441 at Pin10 `7dbaf74dd6`), whether or not the
//! engine held an interpreter, and the set used to carry every departure it saw
//! — which is how a queue that refuses every post grew it with each one. The set
//! is now the record of admitted items and not of departures, so a row that
//! never had a session is kept nowhere, the frame's late-listen door stays open
//! on an id with no session to guard, and the held row's mark still comes off
//! with its unload.
//!
//! The fifth run, `the_retained_set_holds_admitted_items_only_across_refusals`,
//! is the review's own growth measured rather than argued: the queue parked and
//! full, fresh ids that were never admitted going over repeated refusals, and the
//! set read after every one. It stays at nothing however many refusals arrive.
//! Then the admitted items go, the set equals their number and no more, and once
//! capacity returns every one of them is retired and every mark is cleared — the
//! bound costs nothing, which is the other half of the review's point.
//!
//! The sixth run, `a_queued_load_that_was_let_go_is_ended_and_not_run`, is the
//! race the record has to close: the poster of a load records
//! the admission before the queue takes it, so an item let go while its load
//! still waits is kept, and the end that survived the refusal ends it. Without
//! the record the id would be let go with nothing kept, the load would then be
//! admitted and the session would run with its timers, its listens and its taken
//! controls — this row's own fault, and the one a bound on the set could not
//! fix without dropping an end.
//!
//! The seventh run, `a_routing_less_restore_is_admitted_and_can_be_let_go`, is
//! the other half of the same record: a restore outside a region restart seats
//! no host and refuses its scene calls (Q432c), but it holds a session all the
//! same, and the run-time mark it publishes is what `let_go` reads. The pin's
//! restored script keeps its host for its life, so the mark belongs to it from
//! the moment it comes back whatever routing it came back with.
//!
//! What a refusal leaves on the store is witnessed separately, in the store's own
//! `the_readout_reports_the_batch_and_a_refusal_owes_one_sweep`, which needs no
//! thread. What none of these runs does is a viewer's message: that is
//! `crates/ferroan-region/tests/script_ends_with_object.rs`, and this is the
//! half of the drain it cannot reach, because a frame whose script thread is
//! taking commands never sees a refusal.

use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::{Scene, object_scene};
use crate::culling;
use crate::frame::script_ends::drain_script_ends;
use crate::stored_scene::ASSET_TYPE_LSL_TEXT;
use crate::xml;
use ferroan_config::Config;
use ferroan_scripting::scene_ids::{SCENE_LISTEN, SCENE_OS_LISTEN_REGEX};
use ferroan_scripting::{
    COMMAND_QUEUE, EngineLayout, OS_LISTEN_REGEX_MESSAGE, OS_LISTEN_REGEX_NAME, OsslGate,
    RegionNote, RegionSink, SceneAnswer, SceneArgs, SceneCall, SceneOwner, SceneValue,
    ScheduleError, ScriptThread, ScriptUnload, SessionId, StartRouting, StatsError,
};
use uuid::Uuid;

/// A script that does nothing. The session is held by the start itself, as the
/// pin holds the interpreter in `m_AllScripts`, and no line is said, so the
/// run's verdicts read off the thread's own record and not off a sink.
const SOURCE: &[u8] = b"default { state_entry() { } }";

/// A script that says one line from its `state_entry`, and the line. The
/// review's FIX 3 witness needs a load whose first slice is *observable*: a
/// queued load taken up after the object left must be loaded and held and say
/// nothing, and the control run below says the same source with nothing let go,
/// so the silence is a verdict and not an empty sink.
const SPEAKING_SOURCE: &[u8] = b"default { state_entry() { llSay(0, \"after exit\"); } }";
const SPEAK_LINE: &[u8] = b"after exit";

/// The ids of the run, in the row's 0x841 block and past every id the
/// region's end-to-end run and the store's own tests already carry, so no two
/// runs in the tree share one.
const PART: u128 = 0x841_000B;
const ITEM: u128 = 0x841_0208;
const ASSET: u128 = 0x841_0308;
/// The id the fillers name. No session is ever held for it, so each filler is
/// dropped by `end_session`'s own "an item the thread does not hold" arm, as
/// the pin's `PostScriptEvent` drops one.
const FILLER: u128 = 0x841_0209;

/// The bound on the worker reaching the park and on the queue taking a read.
/// Both are a thread hand-off and not a wait for work: the parked worker is
/// already inside its command, and the fillers are 64 drops.
const BOUND: Duration = Duration::from_secs(30);

/// One admitted part holding one LSL row, and the row's local id. The two ids
/// are parameters so the runs below carry their own block (Q841's review asks
/// for the second door's own reproduction), and no two runs in the tree share
/// one.
fn one_script_scene(part_id: u128, item_id: u128) -> (Scene, u32) {
    script_rows_scene(part_id, &[item_id])
}

/// One admitted part holding `items` LSL rows, in the order given, and the
/// part's local id. The sustained-refusal run departs each row in turn, and
/// `remove_task_items` removes a row the part's contents actually hold: a row
/// the part never held records no end, so a one-row scene would make the second
/// and third departures vacuous.
fn script_rows_scene(part_id: u128, items: &[u128]) -> (Scene, u32) {
    let mut part = xml::blank_part();
    part.uuid = Uuid::from_u128(part_id);
    for item_id in items {
        let mut script = xml::blank_item(1);
        script.item_id = Uuid::from_u128(*item_id);
        script.inv_type = crate::INV_TYPE_LSL;
        script.asset_type = ASSET_TYPE_LSL_TEXT;
        part.items.push(script);
    }
    let scene = object_scene(
        vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }],
        culling::settings(true, true, 5000.0, 32.0),
    );
    let root = scene
        .objects
        .root_of_uuid(Uuid::from_u128(part_id))
        .expect("the part is in the scene");
    (scene, root)
}

/// Hold one region-start session for the row on `thread`, and answer whether
/// the thread holds it. The start is admitted and the item is held before the
/// run parks anything, so the hold is the state a departure ends.
fn hold_one(thread: &ScriptThread, part_id: u128, item_id: u128, asset_id: u128) {
    let sink: RegionSink = Box::new(|_note| {});
    let routing = StartRouting {
        object: Uuid::from_u128(part_id),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    };
    let started = thread.region_start(
        Uuid::from_u128(item_id),
        Uuid::from_u128(asset_id),
        SOURCE,
        0,
        true,
        sink,
        routing,
        None,
    );
    assert!(started.is_ok(), "the region start is admitted: {started:?}");
    assert!(
        thread
            .session_state(Uuid::from_u128(item_id))
            .expect("the thread answers")
            .is_some(),
        "the item is held before the end"
    );
}

/// Whether the thread still holds `ITEM`, read once the command queue has room
/// for the read. A refusal of the read itself is not an answer: the worker is
/// still working through the fillers, and a refused read reserves no slot, so
/// the read is retried until the bound.
fn session_held(thread: &ScriptThread, item: Uuid) -> bool {
    let started = Instant::now();
    loop {
        match thread.session_state(item) {
            Ok(state) => return state.is_some(),
            Err(ScheduleError::Backlog) => {}
            Err(other) => panic!("the thread stopped answering while the run waited: {other}"),
        }
        assert!(
            started.elapsed() < BOUND,
            "the command queue never took a read of the session"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Park the worker inside one command and fill the command queue with real
/// posts, so the next one comes back refused the way a wedged thread refuses
/// it. The returned sender is the release: the caller sends on it when it wants
/// the worker back, and dropping it ends the hold the same way.
fn park_and_fill(thread: &ScriptThread) -> mpsc::Sender<()> {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    thread
        .hold_worker(entered_tx, release_rx)
        .expect("the hold is admitted on the mailbox, not the command queue");
    entered_rx
        .recv_timeout(BOUND)
        .expect("the worker reaches the park");
    // The fillers name an item the thread holds no session for, so the decision
    // the frame's drain would make for each of them is `unmarked` and that is
    // what they carry (Q841's review FIX 1). The probe names `ITEM`, whose
    // session this run holds, so its decision is `marked`; the post is refused
    // either way and the two words only say which end the frame meant.
    let filler = ScriptUnload::unmarked(Uuid::from_u128(FILLER));
    for _ in 0..COMMAND_QUEUE {
        thread
            .end_scripts(&[filler])
            .expect("the fillers are admitted while the queue has room");
    }
    assert!(
        matches!(
            thread.end_scripts(&[ScriptUnload::marked(Uuid::from_u128(ITEM))]),
            Err(StatsError::Backlog)
        ),
        "the queue is full at {COMMAND_QUEUE}, so the post is refused"
    );
    release_tx
}

/// What `park_with_queued_load` hands back. `release` is the worker's release,
/// as `park_and_fill`'s sender is; `notes` is the load's own sink, which the
/// review's FIX 3 witness reads; `done` is the load's completion, which is the
/// barrier `load_outcome` reads behind the notes.
struct QueuedLoad {
    release: mpsc::Sender<()>,
    notes: mpsc::Receiver<RegionNote>,
    done: mpsc::Receiver<Result<(), ScheduleError>>,
}

/// The load's completion, then every note its sink was handed. The completion
/// runs on the script thread at the end of the start's own command, behind that
/// command's `hand_says`, so a note the load made is already in `notes` by the
/// time this returns: the read is a barrier and not a wait, and an empty `notes`
/// is a verdict rather than a timeout that expired.
fn load_outcome(queued: &QueuedLoad) -> (Result<(), ScheduleError>, Vec<RegionNote>) {
    let done = queued
        .done
        .recv_timeout(BOUND)
        .expect("the queued load's completion runs");
    let mut notes = Vec::new();
    while let Ok(note) = queued.notes.try_recv() {
        notes.push(note);
    }
    (done, notes)
}

/// Whether a note carries the probe line — the one say [`SPEAKING_SOURCE`]
/// makes from its `state_entry`.
fn says_probe_line(note: &RegionNote) -> bool {
    match note {
        RegionNote::Says(says) => says.iter().any(|say| say.message.as_slice() == SPEAK_LINE),
        _ => false,
    }
}

/// Park the worker, put one **posted load** on the command queue while the
/// queue still has room, and then fill the rest of the queue with real posts, so
/// the load waits its turn behind fillers the worker has not taken and the next
/// post comes back refused. This is the shape the review's fourth witness needs:
/// an item whose load is queued and whose end arrives before the thread takes
/// the load up. The channel is a FIFO the worker drains in order, so the load is
/// the first command taken after the release. `source` is the load's script: the
/// silent [`SOURCE`] for the runs that read the thread's own record, and
/// [`SPEAKING_SOURCE`] for the two the review's FIX 3 asks for, which read what
/// the script said.
fn park_with_queued_load(
    thread: &ScriptThread,
    part_id: u128,
    item: u128,
    asset: u128,
    source: &[u8],
) -> QueuedLoad {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    thread
        .hold_worker(entered_tx, release_rx)
        .expect("the hold is admitted on the mailbox, not the command queue");
    entered_rx
        .recv_timeout(BOUND)
        .expect("the worker reaches the park");
    let (notes_tx, notes_rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = notes_tx.send(note);
    });
    let (done_tx, done_rx) = mpsc::channel();
    let routing = StartRouting {
        object: Uuid::from_u128(part_id),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    };
    // The poster records the admission inside this call, ahead of the queue
    // taking the command, which is what the run below reads.
    thread
        .region_start_async(
            Uuid::from_u128(item),
            Uuid::from_u128(asset),
            source,
            0,
            true,
            0,
            true,
            sink,
            routing,
            None,
            None,
            None,
            Box::new(move |result| {
                let _ = done_tx.send(result.map(|_| ()));
            }),
        )
        .expect("the load is posted while the queue has room");
    // One slot went to the load, so one fewer filler fills the queue.
    // As in `park_and_fill`: the fillers name an item the thread holds no
    // session for, so each carries the `unmarked` decision the frame's drain
    // would have made for it (Q841's review FIX 1).
    let filler = ScriptUnload::unmarked(Uuid::from_u128(FILLER));
    for _ in 1..COMMAND_QUEUE {
        thread
            .end_scripts(&[filler])
            .expect("the fillers are admitted while the queue has room");
    }
    assert!(
        matches!(thread.end_scripts(&[filler]), Err(StatsError::Backlog)),
        "the queue is full at {COMMAND_QUEUE}, so the post is refused"
    );
    QueuedLoad {
        release: release_tx,
        notes: notes_rx,
        done: done_rx,
    }
}

#[test]
fn a_refused_post_owes_one_sweep_and_a_later_iteration_applies_it() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    hold_one(&thread, PART, ITEM, ASSET);

    let (mut scene, root) = one_script_scene(PART, ITEM);
    // Both halves of the frame's script state, as `frame/run.rs` sets them
    // together: the thread the drain posts to and the runtime cell the drain
    // marks on. The mark is what a refused post leaves behind, so a run that set
    // only the thread would have the drain mark nothing and the sweep retire
    // nothing.
    scene.script_clock.thread = Some(Arc::clone(&thread));
    scene.script_runtime = Some(thread.shared_runtime());
    let item = Uuid::from_u128(ITEM);
    assert_eq!(
        scene.objects.remove_task_items(root, &[item]),
        1,
        "the contents door removed the row and recorded its end"
    );

    // The premise the whole run turns on: the drain empties this list before it
    // posts, so anything still in it afterwards was retained. The list holds this
    // end and nothing else before any drain runs, and no sweep is owed yet.
    assert_eq!(
        scene.objects.pending_script_ends(),
        [(root, item)],
        "the contents door recorded the end and no other"
    );
    assert!(
        !scene.objects.retire_sweep_owed(),
        "nothing is owed before a drain runs"
    );

    let release = park_and_fill(&thread);

    // The first drain: the item is marked let go and the two frame-side releases
    // run, the post is refused, and the batch is not put back — one sweep is owed
    // instead, and the mark is the record of the end that sweep retires.
    drain_script_ends(&mut scene);
    assert!(
        scene.objects.pending_script_ends().is_empty(),
        "the refused batch is not retained on the store's list"
    );
    assert!(
        scene.objects.retire_sweep_owed(),
        "the refusal leaves one retirement sweep owed"
    );
    assert!(
        thread.shared_runtime().has_let_go(item),
        "the end is marked before the post, which is what the sweep reads"
    );

    // The second drain finds the queue still full and owes the sweep again: the
    // end waits rather than being posted or dropped while the thread takes
    // nothing at all, and the list stays empty rather than growing.
    drain_script_ends(&mut scene);
    assert!(
        scene.objects.pending_script_ends().is_empty(),
        "a second drain over a full queue retains nothing on the list"
    );
    assert!(
        scene.objects.retire_sweep_owed(),
        "a second drain over a full queue leaves the sweep owed"
    );

    // Let the worker go and work through the queue. The session is still held:
    // the refusal ended nothing, the fillers named no session, and the sweep has
    // not been posted because no drain has run since the queue took room.
    release.send(()).expect("the worker is released");
    assert!(
        session_held(&thread, item),
        "the refused end did not end the session"
    );

    // The later iteration: the queue has room, the owed sweep is admitted, and
    // the end that survived the refusal is the one applied — retired from the
    // mark and not from a list the store retained. The read is behind the sweep
    // on the same channel, so it cannot answer before the worker has handled it.
    drain_script_ends(&mut scene);
    assert!(
        !scene.objects.retire_sweep_owed(),
        "the sweep was admitted, so nothing is owed"
    );
    assert!(
        !session_held(&thread, item),
        "the sweep ended the session on the thread's own record"
    );
    assert!(
        !thread.shared_runtime().has_let_go(item),
        "the sweep's unload took the mark off, as the pin's does"
    );
}

/// The ids of the sustained-refusal run's three departures, in the row's 0x841
/// block and past every id the other runs carry, so no two runs in the tree
/// share one. Each round departs a **different** item, which is the shape the
/// review names: departed objects free scene capacity, so successive admissions
/// and removals add new ids while every previous departure is still pending.
const ROUND_PART: u128 = 0x841_0013;
const ROUND_ITEMS: [u128; 3] = [0x841_0212, 0x841_0213, 0x841_0214];
const ROUND_ASSET: u128 = 0x841_0310;

/// The review's second point on the same arm, driven end to end: three
/// departures against a command queue that refuses every one, and the cleanup
/// once capacity returns.
///
/// What a retained backlog does instead is grow: each refusal put its whole batch
/// back on the store's list ahead of whatever was recorded since, so the list
/// held every id that had departed while the queue refused, each retry copied all
/// of them, and the figure reported the length without bounding it. The run
/// witnesses the other half — that the bound costs nothing: every one of the
/// three sessions ends, and every mark comes off, once the queue takes the one
/// sweep the refusals left owed.
#[test]
fn repeated_departures_against_a_refusing_queue_end_once_capacity_returns() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    for item in ROUND_ITEMS {
        hold_one(&thread, ROUND_PART, item, ROUND_ASSET);
    }

    let (mut scene, root) = script_rows_scene(ROUND_PART, &ROUND_ITEMS);
    scene.script_clock.thread = Some(Arc::clone(&thread));
    scene.script_runtime = Some(thread.shared_runtime());

    // The queue is full before the first departure, and stays full: the worker is
    // parked inside one command and the fillers have not been taken up.
    let release = park_and_fill(&thread);

    for (round, item_id) in ROUND_ITEMS.iter().enumerate() {
        let item = Uuid::from_u128(*item_id);
        assert_eq!(
            scene.objects.remove_task_items(root, &[item]),
            1,
            "round {round}: the contents door removed the row and recorded its end"
        );
        drain_script_ends(&mut scene);
        assert!(
            scene.objects.pending_script_ends().is_empty(),
            "round {round}: the refused batch left no rows on the store's list"
        );
        assert!(
            scene.objects.retire_sweep_owed(),
            "round {round}: the refusal left one sweep owed, and it is still one"
        );
        // The mark stands, and only an unload takes one off, so this also says
        // that no batch or sweep has been handled since: the session is still
        // there, however many departures have arrived. It cannot be read off the
        // thread while the queue refuses a read, and the mark is the same record
        // the sweep will retire from.
        assert!(
            thread.shared_runtime().has_let_go(item),
            "round {round}: the end is marked and nothing has retired it"
        );
    }

    // Capacity returns: the worker is released and works through the fillers.
    release.send(()).expect("the worker is released");
    // Every session is still held at the moment the queue takes a read again —
    // the refusals ended nothing, the fillers named no session, and no sweep has
    // been posted because no drain has run since the queue took room.
    for item_id in ROUND_ITEMS {
        assert!(
            session_held(&thread, Uuid::from_u128(item_id)),
            "a refused departure ended the session of {item_id:#x} without retiring it"
        );
    }

    // Now the sweep. The queue takes it, and every one of the three ends and
    // every mark comes off; each read below is behind the sweep on the same
    // channel, so none can answer before the worker has retired all three.
    drain_until_sweep_settled(&mut scene);
    assert!(
        !scene.objects.retire_sweep_owed(),
        "the sweep was admitted, so nothing is owed"
    );
    assert!(
        scene.objects.pending_script_ends().is_empty(),
        "the cleanup left nothing waiting on the store"
    );
    for item_id in ROUND_ITEMS {
        let item = Uuid::from_u128(item_id);
        assert!(
            !session_held(&thread, item),
            "the sweep did not end the session of {item_id:#x}"
        );
        assert!(
            !thread.shared_runtime().has_let_go(item),
            "the sweep's unload left the mark of {item_id:#x} standing"
        );
    }
}

/// Park the worker again with the command queue exactly one slot short of full.
///
/// This is the state the sweep-precedence run below needs, and the only one that
/// can decide anything: with the queue full both of the drain's posts are
/// refused and the choice between them is invisible, and with the queue clear
/// both are admitted and the choice is invisible again. With one slot free the
/// single post the drain makes is the one that reaches the thread, and the other
/// comes back refused — so which post the drain makes is the whole of the
/// verdict.
///
/// The caller releases the first hold before calling this, so the worker works
/// through the fillers already on the channel and then parks inside the hold
/// posted here. The park is waited for rather than assumed: the fillers below
/// are command-slot posts and are refused while the old fillers still hold the
/// queue, so posting them before the park would fill the run's premise with
/// refusals instead.
fn repark_with_one_slot_free(thread: &ScriptThread) -> mpsc::Sender<()> {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    thread
        .hold_worker(entered_tx, release_rx)
        .expect("the second hold is admitted on the mailbox, not the command queue");
    entered_rx
        .recv_timeout(BOUND)
        .expect("the worker reaches the second park behind the fillers");
    // As in `park_and_fill`: the fillers name an item the thread holds no
    // session for, so each carries the `unmarked` decision the frame's drain
    // would have made for it (Q841's review FIX 1).
    let filler = ScriptUnload::unmarked(Uuid::from_u128(FILLER));
    for n in 0..COMMAND_QUEUE - 2 {
        thread
            .end_scripts(&[filler])
            .unwrap_or_else(|error| panic!("filler {n} was not admitted: {error:?}"));
    }
    // The last one is the premise and not another filler: it is admitted because
    // the queue is one short of `COMMAND_QUEUE`, and it leaves the queue at
    // `COMMAND_QUEUE - 1` with the one slot below the bound free.
    thread.end_scripts(&[filler]).unwrap_or_else(|error| {
        panic!(
            "the queue was not one slot short of full at {}: {error:?}",
            COMMAND_QUEUE - 1
        )
    });
    release_tx
}

/// The ids of the sweep-precedence run: one part, three rows, the first two
/// departing either side of the witness drain and the third never departing, so
/// a run that left a session behind would be read off the record and not only
/// off the queue.
const SWEEP_PART: u128 = 0x841_0019;
const SWEEP_ITEMS: [u128; 3] = [0x841_0280, 0x841_0281, 0x841_0282];
const SWEEP_ASSET: u128 = 0x841_0316;

/// Q841's fifth review's FIX 2, driven through the drain: an owed sweep takes
/// the one slot the batch would have taken, and the batch it skips is carried by
/// the sweep rather than dropped.
///
/// The review's finding is that the sweep retry "competes for queue space on
/// every frame". It does: the batch and the sweep each cost one slot of the same
/// channel, the batch is posted first, and on a queue that frees a slot every
/// now and then the fresh batch takes every one of them and the sweep is
/// refused forever. The departures recorded in between stand in the record with
/// no session and no posting behind them, which is the 512 the review counted,
/// and the per-item figure cannot bound them because the figure is per item.
///
/// So the run builds the state the finding needs and reads the one thing that
/// decides it. The queue is filled to the bound and a departure is refused for
/// real, which is what puts the sweep on the store's flag; the worker is then
/// re-parked with the queue exactly one slot short of full; and a second,
/// distinct item departs. What the drain posts with one slot to give is the
/// whole of the verdict, and two readings say which it posted:
///
/// * the store's flag. An admitted sweep clears it and a refused one owes it
///   again, so `retire_sweep_owed` answering false says the sweep reached the
///   thread. On the code before the fix the batch takes the slot, the sweep is
///   refused and the flag is still owed.
/// * the record's owed figures. The skipped batch's end is recorded as owed
///   before the sweep is posted, so both departures are owed; on the code before
///   the fix the batch carries the second end and it is owed nothing, because an
///   end whose batch is still queued is answered by that batch and not by the
///   sweep.
///
/// The second half is the cost of the swap: once the worker runs, both sessions
/// end and both marks come off, so the end the drain did not post was carried and
/// not lost. The pin reaches no such trade, `m_PendingUnloads` taking every
/// request and never dropping one (`PhloxScriptLoader.cs` 277-284 at Pin10
/// `7dbaf74dd6`), so what is witnessed here is Ferroan's own bound and its cost.
#[test]
fn an_owed_sweep_takes_the_one_slot_a_batch_would_have_taken() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    let runtime = thread.shared_runtime();
    for item in SWEEP_ITEMS {
        hold_one(&thread, SWEEP_PART, item, SWEEP_ASSET);
    }
    let (mut scene, root) = script_rows_scene(SWEEP_PART, &SWEEP_ITEMS);
    scene.script_clock.thread = Some(Arc::clone(&thread));
    scene.script_runtime = Some(Arc::clone(&runtime));

    // The refusal that puts the sweep on the store's flag, through the drain's
    // own door and not by setting it by hand: the queue is full, the batch naming
    // the first departure comes back refused, and the drain owes the sweep.
    let release = park_and_fill(&thread);
    let first = Uuid::from_u128(SWEEP_ITEMS[0]);
    let second = Uuid::from_u128(SWEEP_ITEMS[1]);
    assert_eq!(
        scene.objects.remove_task_items(root, &[first]),
        1,
        "the contents door removed the first row and recorded its end"
    );
    drain_script_ends(&mut scene);
    assert!(
        scene.objects.retire_sweep_owed(),
        "the refusal left one retirement sweep owed"
    );
    assert!(
        runtime.has_let_go(first),
        "the first departure is marked and owed to the sweep"
    );
    assert_eq!(
        runtime.let_go_owed_marks(),
        [(first, 1)],
        "the first departure is owed to the sweep alone"
    );

    // Capacity returns for exactly one command and then stops.
    release.send(()).expect("the worker is released");
    let release = repark_with_one_slot_free(&thread);

    // The witness: a second, distinct item departs against a queue that can
    // admit one post and no more, with the sweep already owed.
    assert_eq!(
        scene.objects.remove_task_items(root, &[second]),
        1,
        "the contents door removed the second row and recorded its end"
    );
    drain_script_ends(&mut scene);
    assert!(
        scene.objects.pending_script_ends().is_empty(),
        "the drain left nothing waiting on the store's list"
    );
    assert!(
        !scene.objects.retire_sweep_owed(),
        "the owed sweep did not take the one slot the queue offered, so the \
         batch did: the sweep is refused again and the record keeps growing"
    );
    let mut owed = runtime.let_go_owed_marks();
    owed.sort_unstable();
    assert_eq!(
        owed,
        [(first, 1), (second, 1)],
        "the end the sweep carried was not recorded as owed, so a batch was \
         posted beside it and the two compete for one slot"
    );
    let mut standing = runtime.let_go_marks();
    standing.sort_unstable();
    assert_eq!(
        standing,
        vec![first, second],
        "both departures still stand in the record: nothing has run"
    );

    // The cost of the swap, read once the worker runs the fillers and the sweep.
    release.send(()).expect("the worker is released");
    assert!(
        !session_held(&thread, first),
        "the sweep did not end the session of {first:#x}, which is the end the \
         drain skipped the batch for"
    );
    assert!(
        !session_held(&thread, second),
        "the sweep did not end the session of {second:#x}"
    );
    assert!(
        runtime.let_go_marks().is_empty(),
        "{} let-go entries stand after the sweep answered every one of them",
        runtime.let_go_marks().len()
    );
    assert!(
        !scene.objects.retire_sweep_owed(),
        "the sweep was admitted, so nothing is owed"
    );
    // The third row never departed, so it is still held and the run retired
    // exactly the two ends it recorded.
    assert!(
        session_held(&thread, Uuid::from_u128(SWEEP_ITEMS[2])),
        "the sweep retired an item that never departed"
    );
}

/// The sweep's own case, and the one an itemised post never reaches: an item the
/// region let go whose inventory row never had a session, because its script
/// never ran. Both rows leave the same part in the one departure below, so one
/// sweep carries both.
const SWEPT_PART: u128 = 0x841_0014;
const SWEPT_HELD: u128 = 0x841_0215;
const SWEPT_NEVER: u128 = 0x841_0216;
const SWEPT_ASSET: u128 = 0x841_0311;

/// Q841's review FIX A turned this run's verdict on its second row around. The
/// pin marks every row it raises `RemoveScript` for and clears it in the
/// `finally` of every unload it performs (`PhloxScriptLoader.cs` 425-441 at
/// Pin10 `7dbaf74dd6`), whether or not the engine held an interpreter, and the
/// set Ferroan keeps with it used to carry every departure it saw — which is how
/// a queue that refuses every post grew the set with each one, an id nothing can
/// ever retire except by a sweep that finds no session to end. The set is now
/// the record of admitted items and not of departures (`SharedRuntime::let_go`),
/// so the row that never had a session is kept nowhere: the frame's two releases
/// still run for it and the door on its id stays open, and there is no mark for
/// the sweep to clear.
#[test]
fn a_row_the_thread_never_held_is_let_go_with_no_record() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    // One of the two rows gets a session; the other is a row the store holds and
    // the thread was never started for.
    hold_one(&thread, SWEPT_PART, SWEPT_HELD, SWEPT_ASSET);

    let (mut scene, root) = script_rows_scene(SWEPT_PART, &[SWEPT_HELD, SWEPT_NEVER]);
    scene.script_clock.thread = Some(Arc::clone(&thread));
    scene.script_runtime = Some(thread.shared_runtime());
    let held = Uuid::from_u128(SWEPT_HELD);
    let never = Uuid::from_u128(SWEPT_NEVER);

    // The queue refuses, so both ends go as the sweep and neither is put back:
    // the drain lets both items go before it posts anything, and the sweep reads
    // what it kept from the runtime and not from the list.
    let release = park_and_fill(&thread);
    assert_eq!(
        scene.objects.remove_task_items(root, &[held, never]),
        2,
        "both rows left the part's contents and recorded an end"
    );
    drain_script_ends(&mut scene);
    assert!(
        scene.objects.retire_sweep_owed(),
        "the refusal left one sweep owed"
    );
    assert!(
        scene.objects.pending_script_ends().is_empty(),
        "neither row is retained on the store's list"
    );
    assert!(
        thread.shared_runtime().has_let_go(held),
        "the row the thread holds is admitted, so its end is kept"
    );
    assert!(
        !thread.shared_runtime().has_let_go(never),
        "the row the thread never held is not admitted, so nothing is kept for it"
    );
    assert!(
        thread
            .shared_runtime()
            .runtime_s(SessionId::Item(never))
            .is_none(),
        "and the departure left no admission record behind either"
    );

    // Capacity returns and the sweep is admitted. The held session ends and its
    // mark comes off with it; the row that was never kept has nothing to end and
    // nothing to clear, which the run reads as what it always was: no record.
    release.send(()).expect("the worker is released");
    drain_until_sweep_settled(&mut scene);
    assert!(
        !session_held(&thread, held),
        "the sweep ended the session it held"
    );
    assert!(
        !thread.shared_runtime().has_let_go(held),
        "the held row's mark came off with its unload"
    );
    assert!(
        thread.shared_runtime().let_go_marks().is_empty(),
        "the sweep left the set empty, both rows included"
    );
}

/// Run the drain until the owed sweep is no longer owed, or the bound expires.
/// A sweep posted while the queue is still full comes back refused and is owed
/// again, so the run repeats it rather than reading a refusal as the answer; the
/// bound is the same one every other wait in this file uses, and it bounds a
/// thread hand-off and not work.
fn drain_until_sweep_settled(scene: &mut Scene) {
    let started = Instant::now();
    while scene.objects.retire_sweep_owed() {
        drain_script_ends(scene);
        assert!(
            started.elapsed() < BOUND,
            "the command queue never took the retirement sweep"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// One `llListen` on the part's item, in the shape the generated arm builds and
/// the same one `script_end_releases.rs` raises: the channel as the one integer
/// and the name, the key and the message as the three texts
/// (`LSLSystemAPI.cs` 5324-5330 at Pin10 `7dbaf74dd6`).
fn listen_call(channel: i32) -> SceneCall {
    SceneCall {
        func: SCENE_LISTEN,
        owner: SceneOwner::Part(Uuid::from_u128(PART)),
        session: SessionId::Item(Uuid::from_u128(ITEM)),
        item: Some(Uuid::from_u128(ITEM)),
        args: SceneArgs {
            texts: vec![Vec::new(), Vec::new(), Vec::new()],
            ints: vec![channel],
            ..SceneArgs::default()
        },
    }
}

/// The handle the door answered, which is the pin's own `int` from `Add` — and
/// 0 from `AddSavedListen`'s `IsOurs()` refusal (5344).
fn handle(answer: SceneAnswer) -> i32 {
    match answer {
        SceneAnswer::Value(SceneValue::Int(value)) => value,
        other => panic!("llListen answered {other:?}, not a handle"),
    }
}

/// Q841's review reproduction: a script whose item has left its prim calls
/// `llListen` on the surviving part before its unload runs, and the call is
/// refused with the pin's 0 instead of registering a listen the ending session
/// never revisits.
#[test]
fn a_retired_item_refuses_a_late_listen() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    hold_one(&thread, PART, ITEM, ASSET);

    let (mut scene, root) = one_script_scene(PART, ITEM);
    scene.script_clock.thread = Some(Arc::clone(&thread));
    // The runtime the drain marks through and the door reads back is the
    // thread's own cell, installed here as `frame/run.rs` installs it when the
    // frame starts its thread.
    scene.script_runtime = Some(thread.shared_runtime());
    let item = Uuid::from_u128(ITEM);

    // The listen a live script raises, through the production door.
    assert!(
        handle(scene.scene_listen(&listen_call(73))) >= 1,
        "a live item registers its listen"
    );
    assert_eq!(scene.listens.listen_count(), 1);

    assert_eq!(
        scene.objects.remove_task_items(root, &[item]),
        1,
        "the contents door removed the row and recorded its end"
    );
    let release = park_and_fill(&thread);

    // The drain: the item is let go, the two releases run, and the post is
    // refused, so the batch and the mark both stand.
    drain_script_ends(&mut scene);
    assert_eq!(
        scene.listens.listen_count(),
        0,
        "the drain forgot the listen the live script raised"
    );
    assert!(
        thread.shared_runtime().has_let_go(item),
        "the item is let go while its post is refused"
    );

    // The late call, which is the review's own: the same item, the same part,
    // after the release. The pin answers 0 (`LSLSystemAPI.cs` 5344) and so does
    // this door, and the manager holds nothing — a registration that landed
    // here would outlive the session, because `end_session` forgets the
    // run queue, the lane, the HTTP door and the run-time mark and never
    // revisits the listens.
    assert_eq!(
        handle(scene.scene_listen(&listen_call(73))),
        0,
        "a let-go item registers no listen"
    );
    assert_eq!(
        scene.listens.listen_count(),
        0,
        "the refusal registered nothing"
    );

    // The mark survives the retry, so a second drain over the still-full queue
    // refuses the call again rather than opening the door while the batch
    // waits.
    drain_script_ends(&mut scene);
    assert_eq!(
        handle(scene.scene_listen(&listen_call(73))),
        0,
        "the mark stands across a refused retry"
    );

    // Let the worker go and work through the queue, then post the batch that
    // survived: the unload runs and the mark comes off, as the pin's
    // `PerformUnload` clears it (`PhloxScriptLoader.cs` 437-441). The item's
    // row is gone from the store, so nothing registers a listen for it again
    // here; what is read is the cell the drain wrote.
    release.send(()).expect("the worker is released");
    assert!(
        session_held(&thread, item),
        "the refused end did not end the session"
    );
    drain_script_ends(&mut scene);
    assert!(
        scene.objects.pending_script_ends().is_empty(),
        "the post was admitted, so nothing is waiting on the list"
    );
    // Admitted is not applied: the handler runs on the script thread, so the run
    // waits on the thread's own record. `session_state` rides the same command
    // queue in order, so its answer is the point at which the `EndScripts` above
    // has run — and that command takes the mark off in the same iteration, after
    // `end_session`, as the pin's `PerformUnload` clears it in the `finally` of
    // the unload it ran (425-441 at Pin10 `7dbaf74dd6`).
    assert!(
        !session_held(&thread, item),
        "the retried post ended the session on the thread's own record"
    );
    assert!(
        !thread.shared_runtime().has_let_go(item),
        "the unload took the mark off the item"
    );
}

/// The regex run's own block of ids, past every id above: the review asks for
/// the second listen door's own reproduction and no two runs share an id.
const REGEX_PART: u128 = 0x841_0012;
const REGEX_ITEM: u128 = 0x841_0210;
const REGEX_ASSET: u128 = 0x841_0309;
/// The key filter the run registers under. It is a filter and not the item: the
/// pin parses it as its own key and answers -1 when it does not parse
/// (`LSLSystemAPI.cs` 14060 at Pin10 `7dbaf74dd6`).
const REGEX_FILTER: u128 = 0x841_0211;
/// The run's channel, past the two `script_end_releases.rs` carries.
const REGEX_CHANNEL: i32 = 74;
/// A pattern the pin's `ScriptRegex.Create` compiles, which `IsMatch("")`
/// accepts (14061).
const REGEX_PATTERN: &str = "[0-9]+";
/// The gate the run carries. A hand-built scene's is the bare one, whose threat
/// maximum is the pin's default `VeryLow` and so refuses the `TlLow` call
/// (14058) — the gate's own answer and not the retirement's, which would make
/// the run read the wrong refusal. The one key the Q366 replay's ini carries
/// for this name opens it, exactly as a region whose `[OSSL]` section names it
/// does.
const REGEX_INI: &str = "[OSSL]\nAllow_osListenRegex = true\n";

/// One `osListenRegex` on the run's item, in the shape the generated arm
/// builds: the name, the key and the message as the three texts and the channel
/// and the bitfield as the two integers (`LSLSystemAPI.cs` 14056-14064 at
/// Pin10 `7dbaf74dd6`).
fn regex_listen_call(name: &str, bits: i32) -> SceneCall {
    SceneCall {
        func: SCENE_OS_LISTEN_REGEX,
        owner: SceneOwner::Part(Uuid::from_u128(REGEX_PART)),
        session: SessionId::Item(Uuid::from_u128(REGEX_ITEM)),
        item: Some(Uuid::from_u128(REGEX_ITEM)),
        args: SceneArgs {
            texts: vec![
                name.as_bytes().to_vec(),
                Uuid::from_u128(REGEX_FILTER).to_string().into_bytes(),
                Vec::new(),
            ],
            ints: vec![REGEX_CHANNEL, bits],
            ..SceneArgs::default()
        },
    }
}

/// The handle the door answered, which is the pin's own `int` from `Add` — and
/// 0 from `AddSavedListen`'s `IsOurs()` refusal (5344), which `osListenRegex`
/// reaches at 14063.
fn regex_handle(answer: SceneAnswer) -> i32 {
    match answer {
        SceneAnswer::Value(SceneValue::Int(value)) => value,
        other => panic!("osListenRegex answered {other:?}, not a handle"),
    }
}

/// The pin's refusal for a pattern that does not compile: -1 beside the shout
/// (14061-14062 over `ShoutError` 658-663), which `ValueDelayed` carries.
fn regex_shouted(answer: SceneAnswer) -> (i32, String) {
    match answer {
        SceneAnswer::ValueDelayed { value, shout, .. } => {
            let SceneValue::Int(value) = value else {
                panic!("osListenRegex answered {value:?}, not a handle");
            };
            (
                value,
                shout.expect("the shout the pin raises beside the -1"),
            )
        }
        other => panic!("osListenRegex answered {other:?}, not the pin's shout"),
    }
}

/// Q841's review FIX on the second listen door: a script whose item has left
/// its prim calls `osListenRegex` on the surviving part before its unload runs,
/// and the call answers the pin's 0 instead of registering a regex listen the
/// ending session never revisits.
///
/// The pin's order is the run's order (`LSLSystemAPI.cs` 14056-14064 at Pin10
/// `7dbaf74dd6`): the gate, then the null host's -1, then the key's -1, then
/// each pattern the bitfield names, and only then `AddSavedListen` (14063),
/// whose `IsOurs()` guard (5344) answers 0 for a released item. So the run
/// reads both halves of that order — a retired item whose pattern does not
/// compile still gets the pin's -1 beside its shout, because the validation
/// runs before the guard, and a retired item with a valid pattern gets the 0
/// and no registration. A door that took the retirement check first would
/// answer 0 to the invalid pattern too, and a door that took no check at all
/// would answer a handle and leave the registration behind the session.
#[test]
fn a_retired_item_refuses_a_late_regex_listen() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    hold_one(&thread, REGEX_PART, REGEX_ITEM, REGEX_ASSET);

    let (mut scene, root) = one_script_scene(REGEX_PART, REGEX_ITEM);
    scene.ossl = Arc::new(
        OsslGate::new(&Config::parse(REGEX_INI).expect("the gate's ini parses"))
            .expect("the gate reads"),
    );
    scene.script_clock.thread = Some(Arc::clone(&thread));
    // The runtime the drain marks through and the door reads back is the
    // thread's own cell, installed here as `frame/run.rs` installs it when the
    // frame starts its thread.
    scene.script_runtime = Some(thread.shared_runtime());
    let item = Uuid::from_u128(REGEX_ITEM);

    // The registration a live script raises, through the production door, with
    // the bitfield naming the pattern the pin compiles (14061).
    assert!(
        regex_handle(
            scene.scene_os_listen_regex(&regex_listen_call(REGEX_PATTERN, OS_LISTEN_REGEX_NAME))
        ) >= 1,
        "a live item registers its regex listen"
    );
    assert_eq!(scene.listens.listen_count(), 1);

    assert_eq!(
        scene.objects.remove_task_items(root, &[item]),
        1,
        "the contents door removed the row and recorded its end"
    );
    let release = park_and_fill(&thread);

    // The drain: the item is let go, the two releases run, and the post is
    // refused, so the batch and the mark both stand.
    drain_script_ends(&mut scene);
    assert_eq!(
        scene.listens.listen_count(),
        0,
        "the drain forgot the listen the live script raised"
    );
    assert!(
        thread.shared_runtime().has_let_go(item),
        "the item is let go while its post is refused"
    );

    // The late call the review names: the same item, the same part, after the
    // release. The pin reaches `AddSavedListen` at 14063 and answers 0 under
    // its `IsOurs()` guard (5344), and so does this door, and the manager holds
    // nothing — a registration that landed here would outlive the session,
    // because `end_session` forgets the run queue, the lane, the HTTP door and
    // the run-time mark and never revisits the listens.
    assert_eq!(
        regex_handle(
            scene.scene_os_listen_regex(&regex_listen_call(REGEX_PATTERN, OS_LISTEN_REGEX_NAME))
        ),
        0,
        "a let-go item registers no regex listen"
    );
    assert_eq!(
        scene.listens.listen_count(),
        0,
        "the refusal registered nothing"
    );
    // Both bits at once, so the message filter's own validation is not what
    // refused the call above.
    assert_eq!(
        regex_handle(scene.scene_os_listen_regex(&regex_listen_call(
            REGEX_PATTERN,
            OS_LISTEN_REGEX_NAME | OS_LISTEN_REGEX_MESSAGE
        ))),
        0,
        "a let-go item registers no regex listen under either bit"
    );
    assert_eq!(
        scene.listens.listen_count(),
        0,
        "the second refusal registered"
    );

    // The order the pin keeps: the patterns are validated before the guard, so
    // a retired item's pattern that does not compile still answers the pin's -1
    // beside its shout (14061-14062) and not the 0.
    let (value, shout) = regex_shouted(
        scene.scene_os_listen_regex(&regex_listen_call("(unclosed", OS_LISTEN_REGEX_NAME)),
    );
    assert_eq!(
        value, -1,
        "an invalid pattern answered {value} beside no shout, not the pin's -1"
    );
    assert!(
        shout.contains("Name regex is invalid."),
        "the shout the pin raises beside the -1 is missing: {shout}"
    );
    assert_eq!(
        scene.listens.listen_count(),
        0,
        "the pin's own refusal registered nothing either"
    );

    // The mark survives the retry, so a second drain over the still-full queue
    // refuses the call again rather than opening the door while the batch waits.
    drain_script_ends(&mut scene);
    assert_eq!(
        regex_handle(
            scene.scene_os_listen_regex(&regex_listen_call(REGEX_PATTERN, OS_LISTEN_REGEX_NAME))
        ),
        0,
        "the mark stands across a refused retry"
    );

    // Let the worker go and work through the queue, then post the batch that
    // survived: the unload runs and the mark comes off, as the pin's
    // `PerformUnload` clears it (`PhloxScriptLoader.cs` 437-441).
    release.send(()).expect("the worker is released");
    assert!(
        session_held(&thread, item),
        "the refused end did not end the session"
    );
    drain_script_ends(&mut scene);
    assert!(
        scene.objects.pending_script_ends().is_empty(),
        "the post was admitted, so nothing is waiting on the list"
    );
    assert!(
        !session_held(&thread, item),
        "the retried post ended the session on the thread's own record"
    );
    assert!(
        !thread.shared_runtime().has_let_go(item),
        "the unload took the mark off the item"
    );
}

/// The review's own growth, measured rather than argued (Q841's FIX A): the
/// queue parked and full, departures arriving for ids the thread never admitted,
/// and the retained set read after every one. Before the fix the set carried
/// every departure the frame saw, so a queue that refuses every post grew it
/// with each one and the figure reported the length without bounding it. The set
/// is now bounded on the way in by the sessions the thread holds, which already
/// carry their own limit (`REGION_HELD`), and adds no bound and no limit id of
/// its own. How many entries **stand** is a different question and this run does
/// not read it: an entry outlives both the session and the posting, because
/// nothing but an unload lowers the count, so a carrier a queue refuses leaves it
/// standing and only a sweep answers it — which is Q841's fifth review's FIX 2,
/// and `an_owed_sweep_takes_the_one_slot_a_batch_would_have_taken` below is that
/// run.
///
/// The run is the review's two halves in one. Fresh ids go over repeated
/// refusals and the set does not grow — it stays empty, which is the sharper
/// reading of "does not grow" and the one a set that keeps an unadmitted id
/// fails. Then the admitted items go, the set equals their number and no more,
/// and once capacity returns every one of them is retired, every admission
/// record is cleared and the set is empty: the bound costs nothing, which is the
/// other half of the review's point.
const SET_PART: u128 = 0x841_0015;
/// The three rows the thread holds a session for, held before anything is
/// parked, as `hold_one` holds them.
const SET_HELD: [u128; 3] = [0x841_0220, 0x841_0221, 0x841_0222];
/// The eight rows the part's contents hold and the thread was never started
/// for. Each departs once against the refusing queue, and eight is past the
/// batch's own figure so the run cannot pass by way of a batch that fits.
const SET_FRESH: [u128; 8] = [
    0x841_0230, 0x841_0231, 0x841_0232, 0x841_0233, 0x841_0234, 0x841_0235, 0x841_0236, 0x841_0237,
];
const SET_ASSET: u128 = 0x841_0312;

#[test]
fn the_retained_set_holds_admitted_items_only_across_refusals() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    let runtime = thread.shared_runtime();
    for item in SET_HELD {
        hold_one(&thread, SET_PART, item, SET_ASSET);
    }
    let mut rows: Vec<u128> = SET_HELD.to_vec();
    rows.extend_from_slice(&SET_FRESH);
    let (mut scene, root) = script_rows_scene(SET_PART, &rows);
    scene.script_clock.thread = Some(Arc::clone(&thread));
    scene.script_runtime = Some(Arc::clone(&runtime));

    // The queue is full before the first departure and stays full: the worker is
    // parked inside one command and the fillers have not been taken up.
    let release = park_and_fill(&thread);

    // The first half: ids that were never admitted, over repeated refusals.
    for (round, item_id) in SET_FRESH.iter().enumerate() {
        let item = Uuid::from_u128(*item_id);
        assert_eq!(
            scene.objects.remove_task_items(root, &[item]),
            1,
            "round {round}: the contents door removed the row and recorded its end"
        );
        drain_script_ends(&mut scene);
        assert!(
            scene.objects.pending_script_ends().is_empty(),
            "round {round}: the refused batch left no rows on the store's list"
        );
        assert!(
            scene.objects.retire_sweep_owed(),
            "round {round}: the refusal left one sweep owed"
        );
        assert!(
            !runtime.has_let_go(item),
            "round {round}: a row the thread never held is kept by its departure"
        );
        let kept = runtime.let_go_marks();
        assert!(
            kept.is_empty(),
            "round {round}: the set grew to {kept:?} over a departure the thread never admitted"
        );
        assert!(
            runtime.runtime_s(SessionId::Item(item)).is_none(),
            "round {round}: the departure published an admission record of its own"
        );
    }

    // The second half: the admitted items go, and the set is exactly theirs and
    // no more.
    for (round, item_id) in SET_HELD.iter().enumerate() {
        let item = Uuid::from_u128(*item_id);
        assert_eq!(
            scene.objects.remove_task_items(root, &[item]),
            1,
            "admitted round {round}: the contents door removed the row and recorded its end"
        );
        drain_script_ends(&mut scene);
        assert!(
            runtime.has_let_go(item),
            "admitted round {round}: an admitted item's end is kept"
        );
    }
    let mut want: Vec<Uuid> = SET_HELD.iter().map(|id| Uuid::from_u128(*id)).collect();
    want.sort_unstable();
    let mut kept = runtime.let_go_marks();
    kept.sort_unstable();
    assert_eq!(
        kept, want,
        "the set holds the admitted items and nothing else"
    );

    // Capacity returns. The refusals ended nothing, so every session is still
    // held at the moment the queue takes a read again, and the one sweep the
    // refusals left owed applies every end: each session is retired, each
    // admission record is cleared, and the set is empty.
    release.send(()).expect("the worker is released");
    for item_id in SET_HELD {
        assert!(
            session_held(&thread, Uuid::from_u128(item_id)),
            "a refused departure ended the session of {item_id:#x} without retiring it"
        );
    }
    drain_until_sweep_settled(&mut scene);
    assert!(
        !scene.objects.retire_sweep_owed(),
        "the sweep was admitted, so nothing is owed"
    );
    for item_id in SET_HELD {
        let item = Uuid::from_u128(item_id);
        assert!(
            !session_held(&thread, item),
            "the sweep did not end the session of {item_id:#x}"
        );
        assert!(
            !runtime.has_let_go(item),
            "the sweep's unload left the mark of {item_id:#x} standing"
        );
        assert!(
            runtime.runtime_s(SessionId::Item(item)).is_none(),
            "the sweep left the admission record of {item_id:#x} standing"
        );
    }
    assert!(
        runtime.let_go_marks().is_empty(),
        "the set is empty once every admitted end has run"
    );
}

/// The race the admission record has to close, and the review's fourth witness:
/// an item whose load the poster has posted and the thread has not taken yet,
/// and whose object leaves in between.
///
/// The poster records the admission before the command queue takes the load, so
/// the frame's `let_go` reads a record and keeps the end. Without that record
/// the id would be let go with nothing kept, the load would then be taken up and
/// admitted, and the session would run with its timers, its listens and its
/// taken controls while the frame believed the end had been applied — the drain
/// having dropped the batch as a bound requires. A bound on the set could not
/// fix this without dropping an end, which is why the record is the fix and the
/// bound follows from it.
///
/// What the run reads is the whole of it: the record stands while the load
/// waits, the end survives the refusal, and once capacity returns the session
/// the load admitted is retired and nothing is left held. The load itself is
/// taken up — the queue took it, and refusing it would be the pin's own hazard,
/// a re-rezzed item whose unload has not run never starting — so the point is
/// that it is admitted into an end that is already owed.
///
/// The review's FIX 3 adds the script's own output to that witness. The row was
/// marked let go before the load reached the worker, and the pin drops a marked
/// item from the run queue before it executes (`PhloxExecutionScheduler.cs`
/// 1417 at Pin10 `7dbaf74dd6`), so the first slice does not run either: the
/// source below says one line from its `state_entry` and the run reads the sink
/// and finds it silent. `the_same_queued_load_speaks_where_nothing_was_let_go`
/// posts the same source with nothing let go and reads the line, which is what
/// makes the silence here a verdict and not an empty sink.
const QUEUED_PART: u128 = 0x841_0016;
const QUEUED_ITEM: u128 = 0x841_0240;
const QUEUED_ASSET: u128 = 0x841_0313;

#[test]
fn a_queued_load_that_was_let_go_is_ended_and_not_run() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    let runtime = thread.shared_runtime();
    let (mut scene, root) = script_rows_scene(QUEUED_PART, &[QUEUED_ITEM]);
    scene.script_clock.thread = Some(Arc::clone(&thread));
    scene.script_runtime = Some(Arc::clone(&runtime));
    let item = Uuid::from_u128(QUEUED_ITEM);

    // The load is posted while the queue has room and waits behind fillers the
    // worker has not taken; the queue is full by the time the poster returns.
    let queued = park_with_queued_load(
        &thread,
        QUEUED_PART,
        QUEUED_ITEM,
        QUEUED_ASSET,
        SPEAKING_SOURCE,
    );

    // The poster's record, read before any departure: this is the admission the
    // thread has not taken yet, and it is what makes the end below keepable.
    // Whether the thread holds the session cannot be read here — the read is a
    // command, and the queue this run fills is what refuses it — and it does not
    // have to be: the worker is parked inside one command, so it has taken
    // nothing off the queue, and the first read of the session is taken after
    // the release below, behind the sweep.
    assert!(
        runtime.runtime_s(SessionId::Item(item)).is_some(),
        "the poster recorded no admission for the load it posted"
    );
    assert!(
        !runtime.has_let_go(item),
        "nothing is kept for the item before its object leaves"
    );

    assert_eq!(
        scene.objects.remove_task_items(root, &[item]),
        1,
        "the contents door removed the row and recorded its end"
    );
    drain_script_ends(&mut scene);
    assert!(
        scene.objects.pending_script_ends().is_empty(),
        "the refused batch left no rows on the store's list"
    );
    assert!(
        scene.objects.retire_sweep_owed(),
        "the refusal left one sweep owed"
    );
    assert!(
        runtime.has_let_go(item),
        "the item is let go while its load is still in the queue, and the end is kept"
    );
    assert_eq!(
        runtime.let_go_marks(),
        [item],
        "the set holds the one admitted item and nothing else"
    );

    // Capacity returns. The worker takes the load up and admits the session,
    // then works through the fillers, and the sweep the refusal left owed
    // retires it. Each read below is behind the sweep on the same channel, so
    // none can answer before the worker has handled it.
    queued.release.send(()).expect("the worker is released");

    // FIX 3's witness, read before the sweep because it is the load's own
    // answer and not the sweep's: the load was taken up after the object left,
    // so the pin's rule reaches its first slice and the session is admitted and
    // held into an end already owed and says nothing. The completion is the
    // barrier — it runs on the script thread at the end of the load's own
    // command, behind that command's `hand_says` — so the empty read is a
    // verdict and not a timeout that expired.
    let (done, notes) = load_outcome(&queued);
    assert!(
        done.is_ok(),
        "the queued load is admitted into an end already owed: {done:?}"
    );
    assert!(
        !notes.iter().any(says_probe_line),
        "a script the region let go spoke from its queued load: {notes:?}"
    );

    drain_until_sweep_settled(&mut scene);
    assert!(
        !scene.objects.retire_sweep_owed(),
        "the sweep was admitted, so nothing is owed"
    );
    assert!(
        !session_held(&thread, item),
        "the session the queued load admitted outlived the end that was owed for it"
    );
    assert!(
        !runtime.has_let_go(item),
        "the sweep's unload left the mark standing"
    );
    assert!(
        runtime.runtime_s(SessionId::Item(item)).is_none(),
        "the sweep left the admission record standing"
    );
    assert!(
        runtime.let_go_marks().is_empty(),
        "the set is empty once the queued load's end has run"
    );
}

/// The control for the run above, and the reason its silence is a verdict: the
/// same helper, the same speaking source and the same wedged queue, with no
/// departure between the post and the worker taking the load up. The session is
/// admitted and held and the line goes over the sink, so an empty sink in the
/// run above is the mark's doing and not a sink nobody read.
const CONTROL_PART: u128 = 0x841_0018;
const CONTROL_ITEM: u128 = 0x841_0260;
const CONTROL_ASSET: u128 = 0x841_0315;

#[test]
fn the_same_queued_load_speaks_where_nothing_was_let_go() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    let queued = park_with_queued_load(
        &thread,
        CONTROL_PART,
        CONTROL_ITEM,
        CONTROL_ASSET,
        SPEAKING_SOURCE,
    );
    queued.release.send(()).expect("the worker is released");
    let (done, notes) = load_outcome(&queued);
    assert!(done.is_ok(), "the queued load is admitted: {done:?}");
    assert!(
        notes.iter().any(says_probe_line),
        "the control's script said nothing, so the run above proves nothing: {notes:?}"
    );
    assert!(
        session_held(&thread, Uuid::from_u128(CONTROL_ITEM)),
        "the control's session is held, as the run above's was before its sweep"
    );
}

/// The other half of the admission record: a restore outside a region restart.
/// The Q802 path posts with the part's routing and seats the service bodies; a
/// restore with no routing seats neither and refuses its scene calls (Q432c),
/// and before FIX A it also published no mark, because the publication sat
/// inside the routing arm. The session is held either way — the pin's restored
/// script keeps its interpreter for its life — so the frame can let the item go
/// and the sweep can retire it, and both need the record the restore publishes.
///
/// The run reads the record where the fix put it, before any departure, and then
/// drives the whole path: the departure against a refusing queue, the end kept,
/// and the restored session retired once capacity returns.
const RESTORE_PART: u128 = 0x841_0017;
const RESTORE_SEED: u128 = 0x841_0250;
const RESTORE_ITEM: u128 = 0x841_0251;
const RESTORE_ASSET: u128 = 0x841_0314;

#[test]
fn a_routing_less_restore_is_admitted_and_can_be_let_go() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    let runtime = thread.shared_runtime();
    // One held session to save, so the restore carries a real payload and not an
    // empty one.
    hold_one(&thread, RESTORE_PART, RESTORE_SEED, RESTORE_ASSET);
    let saved = thread.save_scripts().expect("the held session saves");
    let seed = saved
        .iter()
        .find(|row| row.item == Uuid::from_u128(RESTORE_SEED))
        .expect("the save carries the held session");
    assert!(
        !seed.state.is_empty(),
        "the saved payload is empty, so the restore carries no state"
    );

    let item = Uuid::from_u128(RESTORE_ITEM);
    let sink: RegionSink = Box::new(|_note| {});
    let (reply, rx) = mpsc::channel();
    thread
        .restore_script_async(
            item,
            Uuid::from_u128(RESTORE_ASSET),
            SOURCE,
            &seed.state,
            // The row's own two lifecycle figures, passed the way the frame's
            // restart arm passes them (Q799): the save wrote both from the
            // held session, and a source with no sleep leaves the rest `None`.
            seed.lifecycle.clone(),
            seed.sleep_rest_ms,
            sink,
            None,
            Box::new(move |result| {
                let _ = reply.send(result);
            }),
        )
        .expect("the routing-less restore is posted");
    rx.recv_timeout(BOUND)
        .expect("the restore runs")
        .expect("the routing-less restore is admitted");
    // The direct witness of the fix on this door, read before any departure.
    assert!(
        runtime.runtime_s(SessionId::Item(item)).is_some(),
        "a restore with no routing publishes no admission record"
    );
    assert!(
        session_held(&thread, item),
        "the routing-less restore holds a session"
    );

    // The departure, against a queue that refuses the post, and the sweep that
    // ends the restored session once capacity returns.
    let (mut scene, root) = script_rows_scene(RESTORE_PART, &[RESTORE_ITEM]);
    scene.script_clock.thread = Some(Arc::clone(&thread));
    scene.script_runtime = Some(Arc::clone(&runtime));
    let release = park_and_fill(&thread);
    assert_eq!(
        scene.objects.remove_task_items(root, &[item]),
        1,
        "the contents door removed the row and recorded its end"
    );
    drain_script_ends(&mut scene);
    assert!(
        scene.objects.retire_sweep_owed(),
        "the refusal left one sweep owed"
    );
    assert!(
        runtime.has_let_go(item),
        "the routing-less restore's item is admitted, so its end is kept"
    );
    release.send(()).expect("the worker is released");
    drain_until_sweep_settled(&mut scene);
    assert!(
        !session_held(&thread, item),
        "the sweep did not end the restored session"
    );
    assert!(
        !runtime.has_let_go(item),
        "the sweep's unload left the mark standing"
    );
    assert!(
        runtime.runtime_s(SessionId::Item(item)).is_none(),
        "the sweep left the restored session's admission record standing"
    );
    assert!(
        runtime.let_go_marks().is_empty(),
        "the set is empty once the restored session's end has run"
    );
}
