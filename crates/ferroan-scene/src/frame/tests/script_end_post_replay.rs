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
//! store's own `the_batch_is_handed_over_once_and_put_back_at_the_front` calls
//! `push_script_ends` directly and never exercises the drain's shipping path,
//! so deleting the arm left every test green.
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
//! - the first drain posts and is refused, reported through
//!   `script.command-queue`;
//! - a **second** drain is refused too, which is the direct witness that the
//!   first put the end back: `drain_script_ends` answers before it posts when
//!   the list is empty, so a drain that dropped the end instead of keeping it
//!   would raise no second refusal and this assertion goes red;
//! - once the worker is released and has worked through the queue, the session
//!   is **still held** — a refusal ended nothing;
//! - a third drain posts, the store's list is empty afterwards, and the
//!   session is gone from the thread's own record, so the end that survived
//!   the refusal was applied and not merely retained.
//!
//! The bound the put-back is merged under is witnessed separately, in the
//! store's own `the_put_back_is_merged_under_the_bound`, which needs no thread.
//! What neither run does is a viewer's message: that is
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
use ferroan_scripting::{
    COMMAND_QUEUE, EngineLayout, RegionSink, ScheduleError, ScriptThread, StartRouting, StatsError,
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

/// One admitted part holding one LSL row, and the row's local id.
fn one_script_scene() -> (Scene, u32) {
    let mut part = xml::blank_part();
    part.uuid = Uuid::from_u128(PART);
    let mut script = xml::blank_item(1);
    script.item_id = Uuid::from_u128(ITEM);
    script.inv_type = crate::INV_TYPE_LSL;
    script.asset_type = ASSET_TYPE_LSL_TEXT;
    part.items.push(script);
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
        .root_of_uuid(Uuid::from_u128(PART))
        .expect("the part is in the scene");
    (scene, root)
}

/// Hold one region-start session for `ITEM` on `thread`, and answer whether
/// the thread holds it. The start is admitted and the item is held before the
/// run parks anything, so the hold is the state a departure ends.
fn hold_one(thread: &ScriptThread) {
    let sink: RegionSink = Box::new(|_note| {});
    let routing = StartRouting {
        object: Uuid::from_u128(PART),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    };
    let started = thread.region_start(
        Uuid::from_u128(ITEM),
        Uuid::from_u128(ASSET),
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
            .session_state(Uuid::from_u128(ITEM))
            .expect("the thread answers")
            .is_some(),
        "the item is held before the end"
    );
}

/// The `refuse` counter `ferroan_diag` keeps for one limit id, read out of the
/// same metrics text the region's status serves. Other tests in this binary
/// raise `script.command-queue` too — the scripting crate's own queue tests do
/// — so the reading is a delta and never an absolute.
fn command_queue_refusals(text: &str) -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{}\",action=\"refuse\"}} ",
        ferroan_diag::SCRIPT_COMMAND_QUEUE
    );
    text.lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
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
fn a_refused_post_keeps_the_end_and_a_later_iteration_applies_it() {
    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    hold_one(&thread);

    let (mut scene, root) = one_script_scene();
    scene.script_clock.thread = Some(Arc::clone(&thread));
    let item = Uuid::from_u128(ITEM);
    assert_eq!(
        scene.objects.remove_task_items(root, &[item]),
        1,
        "the contents door removed the row and recorded its end"
    );

    let release = park_and_fill(&thread);

    // The first drain: the two frame-side releases run, the post is refused and
    // the end goes back on the store's list.
    let before = ferroan_diag::metrics();
    drain_script_ends(&mut scene);
    let refused =
        command_queue_refusals(&ferroan_diag::metrics()) - command_queue_refusals(&before);
    assert_eq!(refused, 1, "the drain posted once and was refused once");

    // The second drain is refused too, which is the direct witness that the
    // first kept the end: an empty list answers before the post, so a drain
    // that dropped the end instead of putting it back raises no refusal here.
    let before = ferroan_diag::metrics();
    drain_script_ends(&mut scene);
    assert_eq!(
        command_queue_refusals(&ferroan_diag::metrics()) - command_queue_refusals(&before),
        1,
        "the end the first drain could not post is still on the list"
    );

    // Let the worker go and work through the queue. The session is still held:
    // a refusal ended nothing, and the fillers named no session.
    release.send(()).expect("the worker is released");
    assert!(
        session_held(&thread, item),
        "the refused end did not end the session"
    );

    // The later iteration: the queue has room, the post is admitted, and the
    // end that survived the refusal is the one applied.
    drain_script_ends(&mut scene);
    assert!(
        scene.objects.take_script_ends().is_empty(),
        "the list is empty once the post was admitted"
    );
    assert!(
        !session_held(&thread, item),
        "the retried post ended the session on the thread's own record"
    );
}
