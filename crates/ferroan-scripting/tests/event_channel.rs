// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q432d's frame-to-script event channel (need 5): the `changed` and
//! `control` kinds a session's posted queue carries beside the timer,
//! listen and remote-data kinds, and the drive's delivery point hands them
//! to the handler with the pin's arguments.
//!
//! The channel's seams are [`ScriptThread::post_changed`] and
//! [`ScriptThread::post_control`] — the posts the frame's write fan-out and
//! the viewer's control wiring use — with the pump and read-backs the timer
//! replay's harness uses ([`ScriptThread::set_region_clock`]'s freeze and
//! drain, [`ScriptThread::session_state`]'s queue phrase).
//!
//! Each test names the pin behavior it pins. The pin fires
//! `TriggerScriptChangedEvent(Changed.SCALE)` from the Scale setter and
//! Phlox posts it to every `LSLText` item of the prim
//! (`SceneObjectPart.cs` 1273 and 4751-4756, `PhloxEngine.cs` 1216); the
//! pin's `SendControlsToScripts` posts the agent's key and the held and
//! edge words per registered script (`ScenePresence.cs` 6679-6740), the
//! handler reading them as `control(key id, integer level, integer edge)`
//! (`builtins.txt` 1629); a control whose edge word is zero is not queued
//! while a control waits (`PhloxExecutionScheduler.cs` 1860-1865, Halcyon's
//! client-spam rule); and an event the current state has no handler for is
//! dropped, as the pin's `FindEventHandler` null drops it
//! (`PhloxExecutionScheduler.cs` 1811).
//!
//! The queue's own rules — admission, retention, `has_control` — are unit
//! tested in `src/events.rs`; this file is the wire end to end: post, queue,
//! drive, handler arguments, ran trace. A changed head pushes the mask its
//! post carries, not the start's own: the first test's script says the
//! start's mask (1024) at the start and the posted mask (8) after it, and
//! an implementation that pushed the wrong source for the head says 1024
//! twice.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc::{self, Receiver};

use ferroan_scripting::{
    CHANGED_REGION_START, ControlPost, EngineLayout, RegionNote, RegionSink, RunState,
    ScriptThread, SessionState, StartRouting,
};
use uuid::Uuid;

/// The frozen clock's reading a section starts at, as the timer replay's is.
const T0: u64 = 5_000;

/// The routing these starts carry: no stored choice, on a region with the
/// shipped ini's layout, as the timer replay's is.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

const CHANGED_SCRIPT: &str = r#"default
{
    state_entry()
    {
        llSay(0, "entry");
    }
    changed(integer c)
    {
        llSay(0, "changed " + (string)(c));
    }
}
"#;

const CONTROL_SCRIPT: &str = r#"default
{
    state_entry()
    {
        llSay(0, "entry");
    }
    control(key id, integer held, integer change)
    {
        llSay(0, (string)(id) + " " + (string)(held) + " " + (string)(change));
    }
}
"#;

const SLEEP_CONTROL_SCRIPT: &str = r#"default
{
    state_entry()
    {
        llSleep(1.0);
        llSay(0, "awake");
    }
    control(key id, integer held, integer change)
    {
        llSay(0, (string)(id) + " " + (string)(held) + " " + (string)(change));
    }
}
"#;

const PLAIN_SCRIPT: &str = r#"default
{
    state_entry()
    {
        llSay(0, "entry");
    }
}
"#;

const BOTH_SCRIPT: &str = r#"default
{
    state_entry()
    {
        llSay(0, "entry");
    }
    changed(integer c)
    {
        llSay(0, "changed " + (string)(c));
    }
    control(key id, integer held, integer change)
    {
        llSay(0, "control " + (string)(held) + " " + (string)(change));
    }
}
"#;

/// One run: the thread, its sink, and the collected says and ran events.
/// Every command that can drive a session is synchronous, and the drive
/// hands its notes over before its reply, so the notes of a pump are all in
/// the channel when the pump returns (the timer replay's harness's own
/// guarantee).
struct Run {
    thread: ScriptThread,
    notes: Receiver<RegionNote>,
    item: Uuid,
    now: u64,
    said: Vec<String>,
    events: Vec<String>,
}

impl Run {
    /// The start: the frozen clock at [`T0`] and the script started with the
    /// region-start changed posted, as the frame's region start posts it.
    fn start(tag: u128, script: &str) -> Run {
        let thread = ScriptThread::start().unwrap();
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let item = Uuid::from_u128(tag);
        let asset = Uuid::from_u128(tag.wrapping_add(0x0090_0000));
        thread.set_region_clock(Some(T0)).unwrap();
        thread
            .region_start(
                item,
                asset,
                script.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                routing(),
                None,
            )
            .unwrap();
        let mut run = Run {
            thread,
            notes: rx,
            item,
            now: T0,
            said: Vec::new(),
            events: Vec::new(),
        };
        run.drain_notes();
        run
    }

    /// The pump: drain the scheduler at the current reading and read the
    /// state back. The drain must converge — a capped drain would leave the
    /// comparison resting on a half-run session.
    fn pump(&mut self) -> SessionState {
        let report = self.thread.set_region_clock(Some(self.now)).unwrap();
        assert!(
            !report.capped,
            "the drain hit a cap after {} passes and {} drives",
            report.passes, report.drives
        );
        let state = self
            .thread
            .session_state(self.item)
            .unwrap()
            .expect("the session is held");
        self.drain_notes();
        state
    }

    fn drain_notes(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        assert_eq!(
                            say.channel,
                            0,
                            "the script said off channel 0: {:?}",
                            String::from_utf8_lossy(&say.message)
                        );
                        self.said
                            .push(String::from_utf8(say.message).expect("the says are text"));
                    }
                }
                RegionNote::Ran(ran) => {
                    // A completion the pin dropped without running it is not a
                    // "ran" line (Q245): the note carries the event and whether
                    // its handler ran, so the trace takes the completed ones
                    // only, as `touchcollision.rs`'s `push_trace` does. The
                    // handlerless drop below is what that guard is for.
                    for (event, ran_ok) in ran {
                        if ran_ok {
                            self.events.push(format!("{event} ran"));
                        }
                    }
                }
                other => panic!("the session handed {other:?}"),
            }
        }
    }
}

/// The posted `changed` event reaches the handler with its own mask: the
/// start's own changed runs first with the start's mask (1024,
/// `CHANGED_REGION_START`), and the posted one rides the queue's head with
/// the mask its post carries (8, the pin's `Changed.SCALE`). The head
/// pushing the start's mask instead says 1024 twice.
#[test]
fn a_posted_changed_event_reaches_the_handler_with_its_mask() {
    let mut run = Run::start(0x432d_0101, CHANGED_SCRIPT);
    assert_eq!(
        run.said,
        ["entry", "changed 1024"],
        "the start did not run its entry and its own changed mask"
    );
    run.thread
        .post_changed(run.item, 8)
        .expect("the changed post was refused");
    let state = run.pump();
    assert!(
        state.queue.is_empty(),
        "the posted changed still waits: {:?}",
        state.queue
    );
    assert_eq!(
        run.said,
        ["entry", "changed 1024", "changed 8"],
        "the handler did not get the posted mask"
    );
    assert_eq!(
        run.events,
        ["STATE_ENTRY ran", "CHANGED ran", "CHANGED ran"],
        "the ran trace is not the entry and the two changed events"
    );
}

/// The posted `control` event reaches the handler with the agent's key and
/// the two flag words, as the pin's `SendControlsToScripts` posts them: the
/// key formats back to its hyphenated text (`llsl.cpp` 480-499), and the
/// held and edge words ride as integers — 0x20 and 0x10 say "32 16".
#[test]
fn a_posted_control_event_reaches_the_handler_with_key_and_flags() {
    let mut run = Run::start(0x432d_0102, CONTROL_SCRIPT);
    assert_eq!(run.said, ["entry"], "the start did not run its entry");
    let agent = Uuid::from_u128(0x432d_000a_1111_2222_3333_4444_5555_6666);
    run.thread
        .post_control(
            run.item,
            ControlPost {
                agent: *agent.as_bytes(),
                held: 0x20,
                changed: 0x10,
            },
        )
        .expect("the control post was refused");
    let state = run.pump();
    assert!(
        state.queue.is_empty(),
        "the posted control still waits: {:?}",
        state.queue
    );
    assert_eq!(
        run.said,
        vec!["entry".to_string(), format!("{agent} 32 16")],
        "the handler did not get the agent's key and the held and edge words"
    );
    assert_eq!(
        run.events,
        ["STATE_ENTRY ran", "CONTROL ran"],
        "the ran trace is not the entry and the control"
    );
}

/// The pin's zero-change rule at the wire: a control whose edge word is zero
/// — the viewer repeating held keys, nothing new — is not queued while a
/// control already waits, and queues on its own once none does. The sleeping
/// script opens the window the rule reads: the session waits in the sleep
/// heap, so the posted controls wait in the queue undelivered and the queue
/// phrase shows what the admission took.
#[test]
fn a_zero_change_control_is_not_queued_while_one_waits() {
    let mut run = Run::start(0x432d_0103, SLEEP_CONTROL_SCRIPT);
    let agent = Uuid::from_u128(0x432d_000b_1111_2222_3333_4444_5555_6666);
    let state = run
        .thread
        .session_state(run.item)
        .unwrap()
        .expect("the started session is held");
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the start's sleep did not park the session"
    );
    run.thread
        .post_control(
            run.item,
            ControlPost {
                agent: *agent.as_bytes(),
                held: 4,
                changed: 2,
            },
        )
        .expect("the control post was refused");
    // The viewer repeating held keys while the first waits: neither queues.
    run.thread
        .post_control(
            run.item,
            ControlPost {
                agent: *agent.as_bytes(),
                held: 4,
                changed: 0,
            },
        )
        .expect("the control post was refused");
    run.thread
        .post_control(
            run.item,
            ControlPost {
                agent: *agent.as_bytes(),
                held: 4,
                changed: 0,
            },
        )
        .expect("the control post was refused");
    let state = run.thread.session_state(run.item).unwrap().expect("held");
    assert_eq!(
        state.queue,
        vec!["CONTROL"],
        "a zero-change control queued beside a waiting one: {:?}",
        state.queue
    );
    // The wake: the sleep served, the waiting control delivered, and the
    // next zero-change control — now with none waiting — queues and
    // delivers on its own.
    run.now = T0 + 1000;
    let state = run.pump();
    assert!(
        state.queue.is_empty(),
        "the delivered control still waits: {:?}",
        state.queue
    );
    run.thread
        .post_control(
            run.item,
            ControlPost {
                agent: *agent.as_bytes(),
                held: 4,
                changed: 0,
            },
        )
        .expect("the control post was refused");
    let _state = run.pump();
    assert_eq!(
        run.said,
        vec![
            "awake".to_string(),
            format!("{agent} 4 2"),
            format!("{agent} 4 0"),
        ],
        "the wake did not deliver exactly the waiting control and the one after it"
    );
}

/// An event the state has no handler for drops at delivery: the queue empties
/// on the reported outcome, the script says nothing more, and the ran trace
/// carries no entry for it — the pin's `FindEventHandler` null's own drop.
/// The start's own changed is the same shape: posted, and dropped for want
/// of a handler.
#[test]
fn an_event_without_a_handler_is_dropped_at_delivery() {
    let mut run = Run::start(0x432d_0104, PLAIN_SCRIPT);
    assert_eq!(run.said, ["entry"], "the start did not run its entry");
    run.thread
        .post_changed(run.item, 8)
        .expect("the changed post was refused");
    let state = run.pump();
    assert!(
        state.queue.is_empty(),
        "the dropped changed still waits: {:?}",
        state.queue
    );
    assert_eq!(
        run.said,
        ["entry"],
        "a handlerless script spoke after the drop"
    );
    assert_eq!(
        run.events,
        ["STATE_ENTRY ran"],
        "the ran trace carries an event the state has no handler for"
    );
    run.thread
        .post_control(
            run.item,
            ControlPost {
                agent: [0x74; 16],
                held: 1,
                changed: 2,
            },
        )
        .expect("the control post was refused");
    let state = run.pump();
    assert!(
        state.queue.is_empty(),
        "the dropped control still waits: {:?}",
        state.queue
    );
    assert_eq!(
        run.said,
        ["entry"],
        "a handlerless script spoke after the control drop"
    );
    assert_eq!(
        run.events,
        ["STATE_ENTRY ran"],
        "the dropped control joined the ran trace"
    );
}

/// The queue keeps the two new kinds in post order beside the older kinds:
/// the start's own changed runs first, then a changed posted before a
/// control delivers before it, and the ran trace carries all in that order.
#[test]
fn the_posted_queue_keeps_changed_and_control_in_post_order() {
    let mut run = Run::start(0x432d_0105, BOTH_SCRIPT);
    let agent = Uuid::from_u128(0x432d_000c_1111_2222_3333_4444_5555_6666);
    run.thread
        .post_changed(run.item, 8)
        .expect("the changed post was refused");
    run.thread
        .post_control(
            run.item,
            ControlPost {
                agent: *agent.as_bytes(),
                held: 1,
                changed: 2,
            },
        )
        .expect("the control post was refused");
    let state = run.pump();
    assert!(
        state.queue.is_empty(),
        "the posts still wait: {:?}",
        state.queue
    );
    assert_eq!(
        run.said,
        ["entry", "changed 1024", "changed 8", "control 1 2"],
        "the queue did not keep the post order"
    );
    assert_eq!(
        run.events,
        [
            "STATE_ENTRY ran",
            "CHANGED ran",
            "CHANGED ran",
            "CONTROL ran"
        ],
        "the ran trace is not the start's changed and the two posts in order"
    );
}
