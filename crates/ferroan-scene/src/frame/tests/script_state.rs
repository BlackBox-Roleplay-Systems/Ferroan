// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q509a's three name-taking script calls driven through [`Scene::scene_call`],
//! the door the three host bindings reach and the one
//! `Request::ScriptScene`'s handler runs (`frame.rs` 14278) on the direct-call
//! path, with no heightmap and no physics worker behind it — the two arguments
//! none of the three bodies reads. Every call below is addressed at the stored
//! part by the calling script's own session and names a script in that part's
//! own inventory, which is the whole of what separates this row from Q799's
//! checkbox: the pin's `FindInventoryItem` (`LSLSystemAPI.cs` 19519-19527)
//! matches the name and `AssetType.LSLText` and reads the item id off the row
//! it found, so the caller never holds the second script's id.
//!
//! The reference is `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10
//! `7dbaf74dd6` — `llResetOtherScript` 2837-2853 over
//! `ResetScriptOfAnyEngine` 2863-2886, `llGetScriptState` 2922-2939,
//! `llSetScriptState` 2941-2960, the shout pair `ScriptShoutError` 269-273 and
//! `ShoutError` 658-663 with its `ChatSleep` 258-261 — over the engine's
//! `PhloxEngine.cs` 999-1008 (`SetItemRunningFlag`), 2185-2192 (`HasScript`)
//! and 2401-2405 (`ApiResetScript`), and `PhloxExecutionScheduler.cs`
//! 130-138 and 774-783 (`m_PendingEnable`, `ChangeEnabledStatus`) and
//! 924-946 (`GetScriptRunning`, `IsTerminated`). The three signatures are the
//! pinned engine's own `builtins.txt` — 375, 207 and 457.
//!
//! What these add over the pure value-rule tests beside the handlers is the
//! shipped path: the three dispatch arms, the handler bodies behind them, the
//! name scan over a stored inventory, the stored flag's write and the read that
//! falls back to it, the trigger the stop raises, and the queued reset's
//! observable — a real LSL script's own count, said on every `state_entry` and
//! on every touch, taken back to zero by the reset and held by the stop. What
//! they are not is a witness of the pin: every expected figure is read off the
//! C# and asserted here, so a handler that answers the pin's number for the
//! wrong reason still passes.
//!
//! Two things stay pending and are not claimed here ([docs/found/Q509a.md]). The
//! immediacy the pin's `m_PendingEnable` carries — `llGetScriptState` and
//! `llResetOtherScript` answering the state the caller asked for in the same
//! breath — is asserted below over a live script thread, where the thread may
//! or may not have applied the queued request by the time the next call reads
//! it; the deterministic witness of that window is the oracle's own recording
//! at the pin, whose `StoppedScriptResetTests.cs` 291-323, 325-345 and 347-368
//! hold it without a thread to race. And the live two-server comparison and a
//! real viewer stay pending, as Q799's does: `tools/bot/` has no door that can
//! put an LSL script into a rezzed object's inventory.
//!
//! [docs/found/Q509a.md]: ../../../../../docs/found/Q509a.md

use super::*;
use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, RegionEvent, RegionNote, RegionSink, SceneArgs,
    StartRouting,
};
use std::sync::mpsc::{self, Receiver};

/// The row's fixed ids, a block no other test on this row uses.
const STATE_PART: u128 = 0x509_0001;
/// The calling script's own item, whose name the calls below name.
const STATE_CALLER: u128 = 0x509_0011;
/// The second script, the one the calls name.
const STATE_CALLEE: u128 = 0x509_0012;
/// A third script no case starts: the item the script thread publishes no
/// lifecycle for, so the read falls back to its stored flag and the pin's third
/// arm (`LSLSystemAPI.cs` 2936-2938) is the one that answers.
const STATE_IDLE: u128 = 0x509_0013;
/// The fourth script, which one case ends with a run-time error: the item the
/// crash monitor's restart is for.
const STATE_CRASHER: u128 = 0x509_0014;
/// An item in the part which is not a script: the name is there and the type is
/// not, which is the miss the scan answers for on its own.
const STATE_NOTECARD: u128 = 0x509_0021;
const STATE_ASSET: u128 = 0x509_0031;

/// The local id `object_scene` hands the one part of the one group: it allocates
/// 1, 2, 3, … in part order across the groups (`frame.rs` 41521-41534), and
/// `cube_group` builds a group of one.
const STATE_LOCAL: u32 = 1;

/// The five names the part carries and the one it does not.
const CALLER_NAME: &str = "caller";
const CALLEE_NAME: &str = "callee";
const IDLE_NAME: &str = "idle";
const CRASHER_NAME: &str = "crasher";
const NOTECARD_NAME: &str = "notes";
const MISSING_NAME: &str = "nosuch";

/// The frozen clock's reading every run starts at, as Q799's harness picks it.
const T0: u64 = 5_000;

/// The bound the settle waits under. Every run here is a handful of drives, and
/// a run that never settles is a failure to report and not a slow machine.
const SETTLE: Duration = Duration::from_secs(30);

/// The script the row counts with, the one Q799's `script_control.rs` counts
/// with: one integer, said on every `state_entry` and on every touch. A stop
/// holds it, a start carries it on and a reset takes it back to zero, so the
/// three are three different lines and not one fact read twice. It is repeated
/// here rather than shared because the two files hold different scenes and
/// different id blocks, and a helper borrowed across them would tie this row's
/// evidence to another row's.
const COUNTER: &str = concat!(
    "integer n = 0;\n",
    "default\n",
    "{\n",
    "    state_entry()\n",
    "    {\n",
    "        llSay(0, \"n \" + (string)n);\n",
    "    }\n",
    "    touch_start(integer number)\n",
    "    {\n",
    "        n = n + 1;\n",
    "        llSay(0, \"n \" + (string)n);\n",
    "    }\n",
    "}\n",
);

/// The script the crash case ends with a run-time error: `llModPow(1, 1, 0)`
/// divides by zero, which is the call the pin's own capture ends a script with
/// (`fixtures/region-trace/trace.txt` 79's `crashed-then-reset`, whose facts
/// 80-93 are `killed-terminated yes`, `killed-running no` and
/// `restart-running yes`). The line after it never runs, which is the pin's
/// `killed-line-after no`, and the script is held with its reason standing
/// rather than dropped — Q799's `TerminateWithError` port
/// (`crates/ferroan-scripting/src/thread.rs` 4512-4586, `close_faulted`'s kill arm).
const CRASHER: &str = concat!(
    "default\n",
    "{\n",
    "    state_entry()\n",
    "    {\n",
    "        llSay(0, \"crasher up\");\n",
    "    }\n",
    "    touch_start(integer num)\n",
    "    {\n",
    "        llSay(0, \"touching\");\n",
    "        llModPow(1, 1, 0);\n",
    "        llSay(0, \"after\");\n",
    "    }\n",
    "}\n",
);

/// One stored LSL item under a name the three calls can find: the type the pin's
/// `FindInventoryItem` matches (`LSLSystemAPI.cs` 19524, `kvp.Value.Type ==
/// type` with `type` `(int)AssetType.LSLText`), and the stored `ScriptRunning`
/// flag `llSetScriptState` writes and `llGetScriptState`'s third arm reads.
fn state_item(item: u128, name: &str) -> crate::objects::InventoryItem {
    let mut script = crate::xml::blank_item(1);
    script.item_id = Uuid::from_u128(item);
    script.asset_id = Uuid::from_u128(STATE_ASSET);
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.name = name.to_owned();
    script
}

/// The item that is not a script. Its type is the notecard's on both columns the
/// pin reads — `AssetType.Notecard` on the item's `Type` and `InventoryType`
/// beside it, the same 7, as `notecard.rs` 120-124 and 2384-2385 record — so the
/// scan's type test refuses it whatever the name, which is the difference between
/// this miss and the one below with a name no row carries.
fn state_note(item: u128, name: &str) -> crate::objects::InventoryItem {
    let mut note = state_item(item, name);
    note.inv_type = crate::notecard::INV_TYPE_NOTECARD;
    note.asset_type = crate::notecard::ASSET_TYPE_NOTECARD;
    note
}

/// The scene the row's cases run on: one stored part holding four scripts and a
/// notecard, and the script thread installed as the frame's own start installs
/// one — both seats the production region fills (`run.rs` 575), because the
/// handlers read the frame's start door out of the first and the published
/// lifecycles out of the second.
///
/// `chat_throttle` is the region's `ChatThrottle` key and nothing else here reads
/// it, so the two values the miss's pause takes are both built rather than
/// assumed.
fn state_scene(chat_throttle: bool) -> (Scene, Arc<ScriptThread>) {
    let mut group = cube_group(STATE_PART, 9);
    group.parts[0]
        .items
        .push(state_item(STATE_CALLER, CALLER_NAME));
    group.parts[0]
        .items
        .push(state_item(STATE_CALLEE, CALLEE_NAME));
    group.parts[0].items.push(state_item(STATE_IDLE, IDLE_NAME));
    group.parts[0]
        .items
        .push(state_item(STATE_CRASHER, CRASHER_NAME));
    group.parts[0]
        .items
        .push(state_note(STATE_NOTECARD, NOTECARD_NAME));
    let mut scene = object_scene(
        vec![group],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.chat_throttle = chat_throttle;
    let thread = Arc::new(ScriptThread::start().expect("the script thread started"));
    scene.script_clock.thread = Some(Arc::clone(&thread));
    scene.script_runtime = Some(thread.shared_runtime());
    (scene, thread)
}

/// One call, its arguments in the slots the marker's `args` letters fill: `s`
/// for the name and `i` for the running flag, addressed at the stored part by
/// the calling script's own session — the session the binding's `scene_invoke`
/// fills from the drive it runs in.
fn state_call(func: i32, name: &str, run: Option<i32>) -> SceneCall {
    SceneCall {
        func,
        owner: SceneOwner::Part(Uuid::from_u128(STATE_PART)),
        session: SessionId::Item(Uuid::from_u128(STATE_CALLER)),
        item: None,
        args: SceneArgs {
            texts: vec![name.as_bytes().to_vec()],
            ints: run.into_iter().collect(),
            ..SceneArgs::default()
        },
    }
}

/// Send one call and answer it, the way the frame thread answers the script
/// thread's request.
fn state_answer(scene: &mut Scene, call: &SceneCall) -> SceneAnswer {
    scene.scene_call(call, None, None)
}

/// The miss shout the three bodies run: the pin's `"Script error: "` ahead of
/// the body each names at 2845, 2931 and 2949, cut as `ShoutError` (658-663)
/// cuts the whole line.
fn miss_shout(call: &str, name: &str) -> String {
    format!("Script error: {call}: script '{name}' not found")
}

/// The stored `ScriptRunning` flag one of the part's items carries, read back
/// off the store the way `llGetScriptState`'s third arm reads it
/// (`LSLSystemAPI.cs` 2936-2938, `return item.ScriptRunning ? 1 : 0;`). This is
/// the read that witnesses `llSetScriptState`'s flag write on its own, and not
/// through the call that made it.
fn stored_running(scene: &Scene, name: &str) -> bool {
    let part = scene
        .objects
        .script_part(STATE_LOCAL)
        .expect("the part is stored");
    part.items
        .iter()
        .find(|item| item.name == name)
        .unwrap_or_else(|| panic!("the part holds no item named {name}"))
        .running
}

/// One script on the thread: the identity the scheduler keys it by, the notes it
/// hands over, what those notes said, and what the engine ended it with.
struct Rig {
    item: Uuid,
    notes: Receiver<RegionNote>,
    said: Vec<String>,
    /// The engine's message for each session the region ended, which the crash
    /// case collects and the counting cases must not have.
    killed: Vec<String>,
    /// Whether a kill is this rig's subject. A kill in a counting case is a
    /// failure and panics there, as it did in Q799's harness before the crash
    /// case needed the same rig to tolerate one.
    expects_kills: bool,
}

impl Rig {
    /// The counting script, rezzed and run and settled so the first drive has
    /// run: `state_entry` has said the count it begins at.
    fn counter(thread: &ScriptThread, item: u128) -> Rig {
        Rig::run(thread, item, COUNTER, false)
    }

    /// The script the crash case ends, rezzed and run and settled: `state_entry`
    /// has said it is up. It is not touched here, because the touch is what ends
    /// it.
    fn crasher(thread: &ScriptThread, item: u128) -> Rig {
        Rig::run(thread, item, CRASHER, true)
    }

    /// One script rezzed and run, then settled.
    fn run(thread: &ScriptThread, item: u128, source: &str, expects_kills: bool) -> Rig {
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        thread
            .set_region_clock(Some(T0))
            .expect("the clock was set");
        thread
            .region_start(
                Uuid::from_u128(item),
                Uuid::from_u128(STATE_ASSET),
                source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                StartRouting {
                    object: Uuid::from_u128(STATE_PART),
                    flags: 0,
                    layout: shipped_layout(),
                },
                None,
            )
            .expect("the script started");
        let mut rig = Rig {
            item: Uuid::from_u128(item),
            notes: rx,
            said: Vec::new(),
            killed: Vec::new(),
            expects_kills,
        };
        rig.settle(thread);
        rig
    }

    /// The bounded wait: pump-and-drain rounds until two consecutive rounds are
    /// quiet, under a deadline whose failure carries what the session said.
    fn settle(&mut self, thread: &ScriptThread) {
        let deadline = Instant::now() + SETTLE;
        let mut quiet_rounds = 0;
        loop {
            let report = thread.set_region_clock(None).expect("the clock was set");
            assert!(
                !report.capped,
                "the drain hit a cap after {} passes and {} drives",
                report.passes, report.drives
            );
            let seen = self.said.len();
            self.drain();
            let quiet = report.drives == 0 && self.said.len() == seen;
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
                "the session never settled within the bound: said {:?}",
                self.said
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// One touch, as the pin's `TouchStart` post reaches the session.
    fn touch(&mut self, thread: &ScriptThread) {
        thread
            .region_post(self.item, RegionEvent::TouchStart)
            .expect("the touch posted");
        self.settle(thread);
    }

    /// The last line the session said.
    fn last(&self) -> Option<&str> {
        self.said.last().map(String::as_str)
    }

    fn drain(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        if say.channel == DEBUG_CHANNEL {
                            // The engine's own shout, which the kill carries
                            // and the script does not say
                            // (`kill_shout`,
                            // `crates/ferroan-scripting/src/thread.rs`
                            // 3793-3801).
                            continue;
                        }
                        assert_eq!(say.channel, 0, "the session spoke off channel 0");
                        self.said
                            .push(String::from_utf8_lossy(&say.message).into_owned());
                    }
                }
                // The ran trace is not this row's subject.
                RegionNote::Ran(_) => {}
                RegionNote::Fault(message) => panic!("the session faulted: {message}"),
                RegionNote::Killed { message } => {
                    assert!(self.expects_kills, "the session was killed: {message}");
                    self.killed.push(message);
                }
            }
        }
    }
}

/// The row's reset: a script named in the caller's own prim is restarted whatever
/// state it is in, and the caller beside it is left alone.
///
/// The count is the witness on three counts. A reset runs `ResetNow`
/// (`PhloxExecutionScheduler.cs` 841-903), which re-initialises the globals, so
/// the callee's count returns to zero and not to the number it was touched up
/// to; the caller's count carries on from where it was, which is what says the
/// reset named the second script and not the first; and the answer is the pin's
/// `void`, which is all `llResetOtherScript` returns
/// (`builtins.txt` 375).
#[test]
fn a_reset_of_a_second_script_takes_its_count_back_to_zero() {
    let (mut scene, thread) = state_scene(true);
    let mut caller = Rig::counter(&thread, STATE_CALLER);
    let mut callee = Rig::counter(&thread, STATE_CALLEE);
    caller.touch(&thread);
    callee.touch(&thread);
    callee.touch(&thread);
    assert_eq!(caller.said, vec!["n 0".to_owned(), "n 1".to_owned()]);
    assert_eq!(
        callee.said,
        vec!["n 0".to_owned(), "n 1".to_owned(), "n 2".to_owned()],
        "the count climbs with the touches"
    );

    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_RESET_OTHER_SCRIPT, CALLEE_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Void),
        "llResetOtherScript answers the pin's void"
    );
    callee.settle(&thread);
    assert_eq!(
        callee.last(),
        Some("n 0"),
        "the reset ran `state_entry` again and the second script's count began at zero"
    );
    assert_eq!(
        caller.said.len(),
        2,
        "the reset named the second script, so the caller said nothing new"
    );
    caller.touch(&thread);
    assert_eq!(
        caller.last(),
        Some("n 2"),
        "and the caller runs on from its own count"
    );
}

/// The row's stop: a script named in the caller's own prim is stopped, its count
/// is held, and the stored flag the viewer's checkbox shows is written with it.
///
/// The stop writes two figures and the case reads both. The engine's is the one
/// `llGetScriptState` answers, and the read the same breath makes answers the
/// state the caller just asked for — the pin's `m_PendingEnable`
/// (`PhloxExecutionScheduler.cs` 134-138) — whether or not the thread has taken
/// the queued request up yet. The stored one is `SetItemRunningFlag`
/// (`PhloxEngine.cs` 999-1008), which the viewer's checkbox does not write, and
/// it is read back off the store rather than through the call that wrote it.
///
/// The start that follows carries the held count on, which is Q799's own
/// `StartAfterStop` and is here the second half of "stop": the three acts are
/// three different lines and not one fact read twice.
#[test]
fn a_stop_of_a_second_script_holds_its_count_and_writes_the_stored_flag() {
    let (mut scene, thread) = state_scene(true);
    let mut callee = Rig::counter(&thread, STATE_CALLEE);
    callee.touch(&thread);
    assert_eq!(callee.said, vec!["n 0".to_owned(), "n 1".to_owned()]);
    assert!(
        stored_running(&scene, CALLEE_NAME),
        "a stored script's flag begins on, as `blank_item` initialises it"
    );

    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_SET_SCRIPT_STATE, CALLEE_NAME, Some(0))
        ),
        SceneAnswer::Value(SceneValue::Void),
        "llSetScriptState answers the pin's void"
    );
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, CALLEE_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(0)),
        "the read made in the same breath answers the state the caller asked for"
    );
    assert!(
        !stored_running(&scene, CALLEE_NAME),
        "the stop wrote the stored flag the viewer's checkbox shows"
    );

    callee.settle(&thread);
    callee.touch(&thread);
    assert_eq!(
        callee.said.len(),
        2,
        "a stopped script says nothing and keeps its count"
    );
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, CALLEE_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(0)),
        "the read answers the same figure once the thread has applied the stop"
    );

    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_SET_SCRIPT_STATE, CALLEE_NAME, Some(1))
        ),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert!(
        stored_running(&scene, CALLEE_NAME),
        "the start wrote the stored flag back on"
    );
    callee.settle(&thread);
    callee.touch(&thread);
    assert_eq!(
        callee.last(),
        Some("n 2"),
        "the start carries the held count on"
    );
}

/// The row's own-name case: a script names the item it runs in and the scan
/// finds it, because the pin's walk is over the part's inventory and draws no
/// line between the caller's own row and another's
/// (`LSLSystemAPI.cs` 19519-19527, 2840, 2925 and 2944).
///
/// The read answers the engine's figure for the caller's own item, and the reset
/// takes the caller's own count back to zero — the shape the SL wiki's crash
/// monitor runs, a script restarting itself.
#[test]
fn a_script_naming_its_own_item_answers_the_read_and_is_reset_by_it() {
    let (mut scene, thread) = state_scene(true);
    let mut caller = Rig::counter(&thread, STATE_CALLER);
    caller.touch(&thread);
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, CALLER_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(1)),
        "the caller reads itself running"
    );

    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_RESET_OTHER_SCRIPT, CALLER_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Void)
    );
    caller.settle(&thread);
    assert_eq!(
        caller.last(),
        Some("n 0"),
        "the reset named the caller's own item and took its count back to zero"
    );
    // The item the thread holds no session for answers the stored flag, which is
    // the pin's third arm and the only figure this case can read without a
    // session: `HasScript` is false, so neither of the first two arms runs
    // (`LSLSystemAPI.cs` 2934-2938).
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, IDLE_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(1)),
        "an item no session is held for answers its stored flag"
    );
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_SET_SCRIPT_STATE, IDLE_NAME, Some(0))
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the stop of an item the thread holds nothing for still writes the flag"
    );
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, IDLE_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(0)),
        "and the read that follows answers the flag the write left"
    );
}

/// A name the part holds no script under: each of the three shouts the pin's own
/// line and delays the call by the chat throttle's 15 ms, and answers the zero
/// the pin's body returns after the shout.
///
/// The three answers differ only in the value and in the name inside the shout,
/// so a handler that spoke another call's line fails here by name. The pause is
/// the region's `ChatThrottle` and nothing else — `ChatSleep`
/// (`LSLSystemAPI.cs` 258-261) — so the second half of the case builds the scene
/// with the key off and holds the shout while the pause goes.
#[test]
fn a_missing_name_shouts_and_delays_on_each_of_the_three() {
    let (mut scene, _thread) = state_scene(true);
    for (func, call, want) in [
        (
            SCENE_GET_SCRIPT_STATE,
            "llGetScriptState",
            SceneValue::Int(0),
        ),
        (
            SCENE_RESET_OTHER_SCRIPT,
            "llResetOtherScript",
            SceneValue::Void,
        ),
        (SCENE_SET_SCRIPT_STATE, "llSetScriptState", SceneValue::Void),
    ] {
        assert_eq!(
            state_answer(&mut scene, &state_call(func, MISSING_NAME, Some(0))),
            SceneAnswer::ValueDelayed {
                value: want,
                sleep_ms: 15,
                shout: Some(miss_shout(call, MISSING_NAME)),
            },
            "{call} did not answer a name the part holds no script under"
        );
    }

    let (mut open, _thread) = state_scene(false);
    assert_eq!(
        state_answer(
            &mut open,
            &state_call(SCENE_GET_SCRIPT_STATE, MISSING_NAME, None)
        ),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Int(0),
            sleep_ms: 0,
            shout: Some(miss_shout("llGetScriptState", MISSING_NAME)),
        },
        "the miss paused with the region's chat throttle off"
    );
}

/// A name the part holds an item under which is not a script.
///
/// The answer is the miss's and not a refusal or a wrong figure: the pin's
/// `FindInventoryItem` matches the type as well as the name
/// (`LSLSystemAPI.cs` 19524), so a notecard named `notes` is the same miss as a
/// name no row carries, and the shout names the same line. The store is read to
/// show the item is there, which is what separates this case from the one above:
/// there the name is absent and here the type is.
#[test]
fn a_name_that_is_not_a_script_misses_on_its_type_and_not_on_its_name() {
    let (mut scene, _thread) = state_scene(true);
    assert!(
        stored_running(&scene, NOTECARD_NAME),
        "the notecard is in the part's inventory"
    );
    for (func, call) in [
        (SCENE_GET_SCRIPT_STATE, "llGetScriptState"),
        (SCENE_RESET_OTHER_SCRIPT, "llResetOtherScript"),
        (SCENE_SET_SCRIPT_STATE, "llSetScriptState"),
    ] {
        assert_eq!(
            state_answer(&mut scene, &state_call(func, NOTECARD_NAME, Some(0))),
            SceneAnswer::ValueDelayed {
                value: if func == SCENE_GET_SCRIPT_STATE {
                    SceneValue::Int(0)
                } else {
                    SceneValue::Void
                },
                sleep_ms: 15,
                shout: Some(miss_shout(call, NOTECARD_NAME)),
            },
            "{call} did not answer a name whose item is not a script as the miss"
        );
    }
    assert!(
        stored_running(&scene, NOTECARD_NAME),
        "the miss wrote no flag on the item it refused"
    );
}

/// The figure the script thread publishes answers ahead of the stored flag.
///
/// The two disagree here on purpose, and the disagreement is the state the pin's
/// own third arm exists for: an item whose engine figure is off while its stored
/// flag still reads on. The trigger door the region's detach path posts
/// (`Inbound::ScriptStopped`, which `scene_attachments.rs` 129 pushes) writes the
/// engine's figure alone — `Scene::script_stopped` reaches
/// `ChangeEnabledStatus` and `AttachmentsModule.OnScriptStopped`, and neither
/// writes `ScriptRunning` — so the read has to answer the engine's, which is
/// `GetScriptRunning`'s own arm ahead of the stored flag's
/// (`LSLSystemAPI.cs` 2934-2938, `PhloxEngine.cs` 2185-2192).
///
/// The gate behind it is the same figure read a second way: `llResetOtherScript`
/// leaves a stopped script alone (`LSLSystemAPI.cs` 2852). What this case
/// witnesses is the read and the publication, and not that gate on its own — a
/// build with the gate cut still passes here, five runs out of five, because the
/// stop and the reset ride one FIFO command channel (`ScriptThread::submit`,
/// `crates/ferroan-scripting/src/thread.rs` 5890-5901) in that order and
/// `ResetNow`'s own `wasStopped` arm (3307-3308, 3345) then leaves the stopped
/// script stopped. The pin carries that second arm too, and the two decline for
/// different reasons: this rig settles between the calls, so the thread has
/// applied the stop by the time the reset reaches it, while the recording drives
/// both inside one handler and so exercises the frame's own gate — cutting that
/// gate reddens `script_state_replay.rs`, whose target then says a third `up 1`
/// the pin does not. The pin's own tests for the window are
/// `StoppedScriptResetTests.cs`
/// 291-323, 325-345 and 347-368, and the module doc names why the recording and
/// not this case is the deterministic witness of it.
#[test]
fn the_published_figure_answers_ahead_of_the_stored_flag() {
    let (mut scene, thread) = state_scene(true);
    let mut callee = Rig::counter(&thread, STATE_CALLEE);
    callee.touch(&thread);
    assert_eq!(callee.said, vec!["n 0".to_owned(), "n 1".to_owned()]);

    apply(
        Inbound::ScriptStopped {
            local_id: STATE_LOCAL,
            item_id: callee.item,
        },
        &mut scene,
    );
    assert!(
        stored_running(&scene, CALLEE_NAME),
        "the trigger door writes no stored flag, so the two figures disagree"
    );
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, CALLEE_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(0)),
        "the read answers the engine's figure and not the stored flag's"
    );

    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_RESET_OTHER_SCRIPT, CALLEE_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the reset of a stopped script answers the pin's void"
    );
    callee.settle(&thread);
    callee.touch(&thread);
    assert_eq!(
        callee.said.len(),
        2,
        "a stopped script is left alone by the reset and says nothing on a touch"
    );
}

/// The crash the two gates are built around: a script the engine ended with a
/// run-time error is refused the start and answered by the reset.
///
/// The pin's two bodies split on one figure. `llSetScriptState` returns before
/// its trigger and before its flag write when the item is terminated
/// (`LSLSystemAPI.cs` 2951-2953, carrying the SL wiki's "Cannot be used to
/// restart a script that has encountered a run-time error"), and
/// `llResetOtherScript`'s gate is `llGetScriptState(name) == 0 &&
/// !IsScriptTerminated(item)` (2852), so the reason standing is what lets the
/// reset through where the read answers zero — the crash monitor's route, which
/// the pin's own comment at 2847-2851 names. Both figures come out of the
/// published lifecycle, and this is the one case that reads `terminated`
/// (`PhloxExecutionScheduler.cs` 942-946).
///
/// The kill itself is Q799's and not this row's: `crashed-then-reset` in
/// `fixtures/region-trace/trace.txt` 78-93 records it at the pin and
/// `crates/ferroan-scripting/tests/script_lifecycle.rs` 665 holds it, so the
/// case below starts from the ended session and reads only what the three calls
/// do to it.
#[test]
fn a_crashed_script_is_refused_the_start_and_answered_by_the_reset() {
    let (mut scene, thread) = state_scene(true);
    let mut crasher = Rig::crasher(&thread, STATE_CRASHER);
    assert_eq!(crasher.said, vec!["crasher up".to_owned()]);
    crasher.touch(&thread);
    assert_eq!(
        crasher.killed.len(),
        1,
        "the touch ended the script with a run-time error"
    );
    assert_eq!(
        crasher.last(),
        Some("touching"),
        "the line after the call that ends the script did not run"
    );

    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, CRASHER_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(0)),
        "the ended script answers as stopped, the capture's `killed-running no`"
    );
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_SET_SCRIPT_STATE, CRASHER_NAME, Some(1))
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the refused start still answers the pin's void"
    );
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, CRASHER_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(0)),
        "the refused start left the script ended"
    );

    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_RESET_OTHER_SCRIPT, CRASHER_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the reset of a crashed script answers the pin's void"
    );
    crasher.settle(&thread);
    assert_eq!(
        crasher
            .said
            .iter()
            .filter(|line| *line == "crasher up")
            .count(),
        2,
        "the reset ran `state_entry` again, which is how a crashed script comes back"
    );
    assert_eq!(
        crasher.killed.len(),
        1,
        "the restarted script did not end a second time"
    );
}

/// One call addressed at a part other than the row's own, the pin's `m_host`
/// being null: `SceneOwner::Part` of a UUID the stored map does not name leaves
/// [`Scene::scene_owner_local`] answering nothing, and `SceneOwner::Local` of an
/// id no part holds leaves [`StoredScene::script_part`] answering nothing. The
/// two are the handler's two source-part exits, and they are the two the pin's
/// first line covers.
fn state_call_at(owner: SceneOwner, func: i32, name: &str, run: Option<i32>) -> SceneCall {
    SceneCall {
        owner,
        ..state_call(func, name, run)
    }
}

/// A source part the store does not hold is the pin's null host, and the null
/// host answers rather than refuses (Q509a's review FIX 3).
///
/// Each of the three bodies opens `if (m_host == null) return;` — `return 0;`
/// from the getter (`LSLSystemAPI.cs` 2839, 2924 and 2943 at Pin10) — before
/// its name scan, so no script is named, no shout is raised and no exception
/// reaches the caller. Ferroan answered `SceneAnswer::Failed` at both of those
/// exits, and `Failed` is a script exception: `executor.rs` 8682 writes it to
/// the lane's error and returns `SCENE_THROW`, which ends the calling script.
/// A caller whose part the region had let go therefore died on the first of the
/// three calls where the pin's caller answered zero and carried on.
///
/// Both exits are built here rather than one, because they are different
/// failures of the same line: an owner UUID the stored map never allocated, and
/// a local id that resolves to nothing the store holds. The argument exits above
/// them stay refusals — the generated arm admitted the block's counts against
/// the marker's `s` and `i`, so a missing slot is the internal mismatch these
/// tests hold out and not a state the region can reach.
#[test]
fn a_source_part_the_store_does_not_hold_answers_the_pins_null_host() {
    let (mut scene, _thread) = state_scene(true);
    for (owner, where_from) in [
        (
            SceneOwner::Part(Uuid::from_u128(0x509_00F1)),
            "an owner UUID the stored map does not name",
        ),
        (
            SceneOwner::Local(0x509_00F2),
            "a local id no part holds",
        ),
    ] {
        for (func, call, want) in [
            (
                SCENE_GET_SCRIPT_STATE,
                "llGetScriptState",
                SceneAnswer::Value(SceneValue::Int(0)),
            ),
            (
                SCENE_RESET_OTHER_SCRIPT,
                "llResetOtherScript",
                SceneAnswer::Value(SceneValue::Void),
            ),
            (
                SCENE_SET_SCRIPT_STATE,
                "llSetScriptState",
                SceneAnswer::Value(SceneValue::Void),
            ),
        ] {
            assert_eq!(
                state_answer(
                    &mut scene,
                    &state_call_at(owner, func, CALLEE_NAME, Some(0))
                ),
                want,
                "{call} did not answer the pin's null host for {where_from}"
            );
        }
    }
    // The null host names no script, so it raises no shout: the pin's first
    // line returns ahead of `FindInventoryItem` (2839, 2924, 2943), and a
    // shout would put this case in the same place as the miss above.
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call_at(
                SceneOwner::Part(Uuid::from_u128(0x509_00F1)),
                SCENE_GET_SCRIPT_STATE,
                MISSING_NAME,
                None
            )
        ),
        SceneAnswer::Value(SceneValue::Int(0)),
        "the null host answered the miss's shout and delay instead of its zero"
    );
}

/// A reset the call completed is observable in the same breath (Q509a's review
/// FIX 2).
///
/// The pin's `llResetOtherScript` reaches `ResetScriptOfAnyEngine` →
/// `ApiResetScript` → `ResetNow` (`LSLSystemAPI.cs` 2852 and
/// `PhloxEngine.cs` 2401-2405) and `ResetNow` runs synchronously on the calling
/// thread: it clears the reason and puts the owner's flag back on for a crashed
/// script before it returns (`PhloxExecutionScheduler.cs` 861-867). A crash
/// monitor that reads the script, resets it and reads again in the same handler
/// therefore sees `0/1` — the review's figures, and the shape the SL wiki's
/// crash-monitor example runs.
///
/// Ferroan queues the reset instead and returns (`scene_script_state.rs`'s
/// `queue_region_reset`), because a reset runs the engine's listen release and
/// permission end back through this same bridge and a frame that waited for it
/// would wait behind its own answer. The next read then still saw the terminated
/// session and answered `0/0`. The fix keeps the two threads independent and
/// makes the completed reset observable: the frame publishes the figures
/// `ResetNow`'s two reachable arms leave — the reason cleared and the owner's
/// flag on — when the queue took the request, and the thread's own apply
/// republishes the same two, as the stop's publication does.
///
/// The gate is what makes this case the one that reads: a stopped script that
/// the engine did not end is left alone (2852) and never reaches the reset, so
/// the only scripts that get here are running and crashed, and both arms of
/// `ResetNow` leave `running` true.
#[test]
fn a_completed_reset_is_observable_in_the_same_breath() {
    let (mut scene, thread) = state_scene(true);
    let mut crasher = Rig::crasher(&thread, STATE_CRASHER);
    crasher.touch(&thread);
    assert_eq!(
        crasher.last(),
        Some("touching"),
        "the touch ended the script with a run-time error"
    );

    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, CRASHER_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(0)),
        "the ended script reads stopped before the reset"
    );
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_RESET_OTHER_SCRIPT, CRASHER_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the reset of a crashed script answers the pin's void"
    );
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, CRASHER_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(1)),
        "the read in the same handler answers the reset that just completed, \
         the pin's 0/1 and not Ferroan's 0/0"
    );

    // The thread's own apply lands on the same two figures, so the case holds
    // once it has run and the script is back up.
    crasher.settle(&thread);
    assert_eq!(
        state_answer(
            &mut scene,
            &state_call(SCENE_GET_SCRIPT_STATE, CRASHER_NAME, None)
        ),
        SceneAnswer::Value(SceneValue::Int(1)),
        "the applied reset leaves the script running"
    );
    assert_eq!(
        crasher
            .said
            .iter()
            .filter(|line| *line == "crasher up")
            .count(),
        2,
        "the reset ran `state_entry` again, which is how a crashed script comes back"
    );
}
