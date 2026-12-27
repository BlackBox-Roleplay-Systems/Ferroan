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
//! The fourth run,
//! `a_sweep_clears_the_mark_of_an_item_the_thread_never_held`, is the sweep's own
//! case and the one an itemised post never reaches: two rows leave the same part
//! in one departure, the thread holds a session for one and was never started for
//! the other. The pin marks every row it raises `RemoveScript` for and clears the
//! mark in the `finally` of every unload it performs
//! (`PhloxScriptLoader.cs` 425-441 at Pin10 `7dbaf74dd6`), whether or not the
//! engine held an interpreter, so a sweep that cleared only the marks of the
//! sessions it held would leave the second row's mark standing and the frame's
//! late-listen door shut on an id the region may rez again.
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
    RegionSink, SceneAnswer, SceneArgs, SceneCall, SceneOwner, SceneValue, ScheduleError,
    ScriptThread, SessionId, StartRouting, StatsError,
};
use uuid::Uuid;

/// A script that does nothing. The session is held by the start itself, as the
/// pin holds the interpreter in `m_AllScripts`, and no line is said, so the
/// run's verdicts read off the thread's own record and not off a sink.
const SOURCE: &[u8] = b"default { state_entry() { } }";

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
    for _ in 0..COMMAND_QUEUE {
        thread
            .end_scripts(&[Uuid::from_u128(FILLER)])
            .expect("the fillers are admitted while the queue has room");
    }
    assert!(
        matches!(
            thread.end_scripts(&[Uuid::from_u128(ITEM)]),
            Err(StatsError::Backlog)
        ),
        "the queue is full at {COMMAND_QUEUE}, so the post is refused"
    );
    release_tx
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

/// The sweep's own case, and the one an itemised post never reaches: an item the
/// region let go whose inventory row never had a session, because its script
/// never ran. Both rows leave the same part in the one departure below, so one
/// sweep carries both and the second mark has no session to be taken with it.
const SWEPT_PART: u128 = 0x841_0014;
const SWEPT_HELD: u128 = 0x841_0215;
const SWEPT_NEVER: u128 = 0x841_0216;
const SWEPT_ASSET: u128 = 0x841_0311;

#[test]
fn a_sweep_clears_the_mark_of_an_item_the_thread_never_held() {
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
    // the drain writes both marks before it posts anything, and the sweep reads
    // them from the runtime and not from the list.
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
        "the row the thread holds is marked"
    );
    assert!(
        thread.shared_runtime().has_let_go(never),
        "the row the thread never held is marked too: the pin marks every row it raises a removal for"
    );

    // Capacity returns and the sweep is admitted. The held session ends and both
    // marks come off, the second having had no session to be taken with it.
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
        !thread.shared_runtime().has_let_go(never),
        "the sweep cleared the mark of the row it never held a session for"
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
