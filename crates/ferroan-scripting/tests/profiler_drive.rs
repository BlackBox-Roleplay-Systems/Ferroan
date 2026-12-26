// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q509b (P4.G12.12c) the event-boundary sample, driven through the production
//! drive.
//!
//! The pin folds the profiler peak at three points and nowhere else: at the
//! event boundary — `PhloxExecutionScheduler.StartEvent`'s `// Event boundary`
//! call at Pin10 `7dbaf74dd6`, reached from the event queue's pop for a script
//! whose run state is `Waiting` — and inside `llScriptProfiler` and
//! `llGetSPMaxMemory`. Ferroan carries the boundary fold as one call site in
//! `drive_region_start`, at a handler start of a drive whose work is a posted
//! event (`posted_drive`), because the pin's one sampling start is the pop and
//! not a drain: a load's own burst and an open drive fold nothing between their
//! handlers, which the recording's `sp_drop` line witnesses as a fold that does
//! not happen.
//!
//! Nothing else in the item witnesses that call site. The runtime and entry
//! tests reach `SharedRuntime::sample_memory_peak` and
//! `ferroan_sample_memory_peak` directly from Rust, so the drive's own
//! `if (posted_drive) { ... }` block is not on their path at all; the recording
//! only ever shows a boundary that does not fold. These two tests drive the call site
//! through the engine instead — a real session on the script thread's bound
//! engine, posted through [`ScriptThread::region_post`], the entry the region's
//! delivery runs — and read the peak back off the session's runtime mark with
//! `SharedRuntime::memory_peak` at a zero reading, which folds nothing and so
//! answers the standing figure.
//!
//! The peak is a high-water mark of the engine's live VM bytes
//! (`Script::getUsedMemory`, the reachable-allocation count beside the charged
//! bytecode) and this engine's figure does not fall within a run, so the
//! witness is a figure that moves rather than one that falls: `state_entry`
//! turns profiling on, which resets the peak to the usage at that instant, and
//! then holds a hoard that leaves the usage well above it. The open drive that
//! ran `state_entry` folds nothing, so the peak standing after the start is the
//! small figure and the posted drive's handler start folds the hoard's.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use ferroan_scripting::{
    CHANGED_REGION_START, EngineLayout, RegionEvent, RegionNote, RegionSink, SceneAnswer,
    SceneBridge, SceneCall, ScriptThread, SessionId, StartRouting,
};
use uuid::Uuid;

/// The hoard's shape: 400 strings of 64 characters, some 30 kB of live Lua
/// bytes held in one list — far above any figure the engine's own bookkeeping
/// moves between the two readings below, and far under the 131072-byte limit
/// the engine charges against, so the script is never killed for it.
const HOARD_CHUNK: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
const HOARD_COUNT: i32 = 400;

/// The margin the two readings are separated by. The hoard stands some 30 kB
/// above the figure the open drive leaves, and that figure is the one
/// `llScriptProfiler(1)` reset the peak to, so a posted drive's fold clears this
/// by a wide margin and one that folds nothing, or folds at the wrong handler,
/// does not.
const FOLD_MARGIN: i32 = 10_000;

/// The hoard's own LSL, spliced into both scripts at the `HOARD` marker so the
/// chunk and the count are stated once and the margin is a figure about one
/// shape.
fn hoard() -> String {
    format!(
        "integer i;\n\
         string chunk;\n\
         for (i = 0; i < {HOARD_COUNT}; ++i) {{\n\
         chunk = \"{HOARD_CHUNK}\";\n\
         keep += [chunk + (string)i];\n\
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
/// — `hoarded`'s `state_entry` — after the usage has moved. A drive whose
/// sample ran once and not at every handler start it makes leaves the peak at
/// the first handler's figure; the pin's flag is the drive's and not the
/// slice's, so the second start folds the hoarded figure too.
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

/// The scene-call answerer a run with no frame behind it carries.
///
/// The start installs the drive context only when it carries a bridge and an
/// owner, and the drive context is what the profiler entries and the boundary
/// sample read, so a run started without a bridge folds nothing at all and both
/// readings here answer zero. These two scripts make no scene call: one that did
/// arrives here and is refused, the honest answer for a run with no frame behind
/// it.
struct NoFrame;

impl SceneBridge for NoFrame {
    fn call(&self, _call: SceneCall) -> SceneAnswer {
        SceneAnswer::Failed("a run with no frame answers no scene call".into())
    }
}

/// One session on one thread: the thread, the notes it handed over, and the
/// item both readings are taken for.
struct Session {
    thread: ScriptThread,
    notes: Receiver<RegionNote>,
    item: Uuid,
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
        let source = template.replace("HOARD", &hoard());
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
    /// pop, which is the drive `posted_drive` is about.
    fn touch(&self) {
        self.thread
            .region_post(self.item, RegionEvent::TouchStart)
            .unwrap();
    }

    /// Drain the notes, failing on anything but the two benign shapes: a say
    /// this session's scripts never make, and a fault or a kill, either of
    /// which would leave the peak answering for a session the engine stopped.
    fn take_notes(&self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(_) | RegionNote::Ran(_) => {}
                other => panic!("the session handed {other:?}"),
            }
        }
    }
}

/// The boundary sample folds at a posted drive's handler start, and the open
/// drive that ran the same script folds nothing.
///
/// Delete the drive's `if (posted_drive) { ... }` block and both readings are
/// the figure `llScriptProfiler(1)` reset the peak to, so the inequality below
/// goes red. Fold at every handler start instead and the open drive's own second
/// handler — `changed`, after the hoard — raises the first reading to the hoarded
/// figure and the inequality still fails, which is the pin's `sp_drop` line read
/// at the engine rather than at the recording. A sample latched to once per drive
/// leaves this one green, because the posted drive starts a single handler; the
/// test below is the one that refuses it.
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

/// The flag is the drive's and not the slice's: a posted drive folds at every
/// handler start it makes, not only at the first.
///
/// The hoard here is built inside the posted handler, which then changes state,
/// so the same drive starts `hoarded`'s `state_entry` after the usage has moved.
/// A sample taken once per drive leaves the peak at the first handler's figure,
/// which stands no margin above the one the open drive left; the pin's flag is
/// read once before the slice loop and not cleared by a delivery, so the second
/// start folds the hoarded figure.
#[test]
fn a_posted_drive_folds_at_every_handler_start_it_makes() {
    let mut session = Session::start(STATE_CHANGE_SCRIPT, 0x0000_509b_0002);
    let open = session.peak();
    assert!(open > 0, "the start's profiler call folded nothing: {open}");

    session.touch();
    let posted = session.peak();

    assert!(
        posted > open + FOLD_MARGIN,
        "the posted drive's second handler start did not fold the hoarded usage: \
         open {open}, posted {posted}"
    );
    session.thread.stop().unwrap();
}
