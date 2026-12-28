// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q245 (P4.11) Reset and state change: the recording's run on Ferroan, the
//! row's pass rule.
//!
//! `fixtures/script-oracle/reset.txt` is the SchedulerHarness recording
//! (P4.19g): a real Phlox engine at the pin ran the four scripts in
//! `fixtures/script-oracle/reset.lsl` on a frozen clock moved by hand. Its four
//! sections — state-change, timer, globals-reset, reset-storm — record what the
//! engine did when a script changed state, when a timer met a state change, when
//! `llResetScript` cleared a queue and a global, and when the sixth reset in one
//! clock second tripped the throttle's 5 s sleep.
//!
//! This test runs the same scripts on the script thread's bound engine under the
//! same stimuli and clock steps, and compares every recorded line with the live
//! state and the notes the drives handed over. The harness's chat drives ride
//! [`ScriptThread::post_listen`], the touches ride [`ScriptThread::region_post`],
//! the frozen clock and pump are [`ScriptThread::set_region_clock`]'s freeze and
//! drain, and the engine read-backs are [`ScriptThread::session_state`] and
//! [`ScriptThread::region_delay`]. The expected values are the recording's lines,
//! not the C# the plan cites.
//!
//! The pass rule the row names — "a match against the SchedulerHarness recording
//! on P4.19g" — is this file: each section's observed lines must equal its
//! recorded lines, in order, exactly.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, DocumentStart, EngineLayout, ListenLimits, ListenManager,
    RegionEvent, RegionNote, RegionSink, RunState, SceneAnswer, SceneBridge, SceneCall, SceneOwner,
    SceneValue, ScriptThread, SessionId, SessionState, StartRouting, scene_ids::SCENE_LISTEN,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const RECORDING: &str = include_str!("../../../fixtures/script-oracle/reset.txt");
const LSL: &str = include_str!("../../../fixtures/script-oracle/reset.lsl");

/// The frozen clock's reading a section starts at. The recording's sections
/// record offsets from their own harness reading; the run freezes here at a
/// nonzero reading so an offset proves itself, as the timer run does.
const T0: u64 = 5_000;

/// The driving channel the recording's chat lines ride (every script listens
/// on 7) and the sender the harness's `Drive` uses.
const CHANNEL: i32 = 7;
const DRIVER: &[u8] = b"tester";
const DRIVER_KEY: [u8; 16] = [0x74; 16];

/// The routing these starts carry: no stored choice, on a region with the
/// shipped ini's layout. None of the reset scripts carries a `//YEngine:`
/// header, so the routing never decides anything here.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The four scripts behind the reset.lsl `// == <name> ==` marker lines, in
/// order, as `(name, source)`.
fn scripts_from_lsl() -> Vec<(String, String)> {
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut name = String::new();
    let mut body = String::new();
    for line in LSL.lines() {
        if let Some(rest) = line.strip_prefix("// == ") {
            if !name.is_empty() {
                parts.push((std::mem::take(&mut name), std::mem::take(&mut body)));
            }
            name = rest
                .strip_suffix(" ==")
                .expect("a marker ends with the name")
                .to_owned();
            continue;
        }
        if !name.is_empty() {
            body.push_str(line);
            body.push('\n');
        }
    }
    parts.push((name, body));
    parts
}

/// The script whose name is `name`, from the LSL the recording hashes.
fn script(name: &str) -> String {
    scripts_from_lsl()
        .into_iter()
        .find(|(part, _)| part == name)
        .map(|(_, source)| source)
        .unwrap_or_else(|| panic!("the LSL holds no {name} script"))
}

/// One recorded section: its name and every line it holds, in the recorded
/// order. The lines are kept raw — the run builds the same lines and compares
/// them whole, so the match is against the recording's text, not a model of it.
#[derive(Debug)]
struct Section {
    name: String,
    lines: Vec<String>,
}

/// The recorded run: its header and its four sections.
#[derive(Debug)]
struct Recording {
    pin: String,
    engine: String,
    scripts: Vec<(String, String)>,
    sections: Vec<Section>,
}

impl Recording {
    fn parse() -> Recording {
        let mut pin = None;
        let mut engine = None;
        let mut scripts: Vec<(String, String)> = Vec::new();
        let mut sections: Vec<Section> = Vec::new();
        let mut current: Option<Section> = None;
        for line in RECORDING.lines() {
            if let Some(rest) = line.strip_prefix("script ") {
                let (name, sha) = rest.split_once(' ').expect("a script line has a hash");
                scripts.push((name.to_owned(), sha.to_owned()));
            } else if let Some(name) = line.strip_prefix("section ") {
                if let Some(section) = current.take() {
                    sections.push(section);
                }
                current = Some(Section {
                    name: name.to_owned(),
                    lines: Vec::new(),
                });
            } else if let Some(rest) = line.strip_prefix("engine ") {
                engine = Some(rest.to_owned());
            } else if let Some(rest) = line.strip_prefix("pin ") {
                pin = Some(rest.to_owned());
            } else if !line.is_empty() {
                let section = current.get_or_insert_with(|| Section {
                    name: String::new(),
                    lines: Vec::new(),
                });
                section.lines.push(line.to_owned());
            }
        }
        if let Some(section) = current.take() {
            sections.push(section);
        }
        Recording {
            pin: pin.expect("the recording names no pin").to_owned(),
            engine: engine.expect("the recording names no engine").to_owned(),
            scripts,
            sections,
        }
    }

    fn section(&self, name: &str) -> &[String] {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
            .lines
            .as_slice()
    }
}

/// The region event's name as the recording's queue lines spell it.
fn event_name(event: &RegionEvent) -> &'static str {
    match event {
        RegionEvent::TouchStart => "TOUCH_START",
        RegionEvent::Changed(_) => "CHANGED",
    }
}

/// The scene-call bridge the recording's scripts' `llListen` rides (Q366). The
/// region frame installs one at startup and every scene call runs through it
/// (Q432c); a run with no frame installs one of its own, and without one the
/// generated binding's `scene_invoke` is refused with "scene call without a
/// host" and every script faults in its `state_entry` before it can say
/// `entry`. P4.6 (Q240) stood an `llListen` seam beside the timer binding so
/// `reset.lsl` could run before the listen manager existed, Q245 capped that
/// seam, and Q366 retired it with the four generated bindings, so the session's
/// `active_listens` — the count `listens armed` and `listens after` read — is
/// now fed by the answers the manager gives: `ferroan_session_listen_armed`
/// counts the registrations answered with a positive handle. This bridge
/// answers from a real [`ListenManager`], the manager the frame's own handlers
/// own, so the count rides the real path and not a stand-in's. It answers
/// `llListen` alone: the four scripts arm no other scene call, and anything
/// else arriving is refused rather than answered from nowhere.
struct ListenBridge(Mutex<ListenManager>);

impl ListenBridge {
    fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(
            ListenManager::new(ListenLimits::default()),
        )))
    }
}

impl SceneBridge for ListenBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        let mut listens = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (Some(item), Some(channel)) = (call.item, call.args.ints.first()) else {
            return SceneAnswer::Failed("llListen arrived without its item or its channel".into());
        };
        if call.func != SCENE_LISTEN || call.args.texts.len() != 3 {
            return SceneAnswer::Failed("a run with no frame answers only llListen".into());
        }
        let host = match call.owner {
            SceneOwner::Part(host) => host,
            SceneOwner::Local(_) => Uuid::nil(),
        };
        SceneAnswer::Value(SceneValue::Int(listens.add(
            item,
            host,
            *channel,
            &String::from_utf8_lossy(&call.args.texts[0]),
            Uuid::parse_str(&String::from_utf8_lossy(&call.args.texts[1])).unwrap_or_default(),
            &String::from_utf8_lossy(&call.args.texts[2]),
        )))
    }

    /// The release the drive makes at a script end the pin releases on (Q366's
    /// review FIX), over the manager this bridge answers `llListen` from: the
    /// frame's own bridge sends the release to the frame's thread, and this one
    /// holds the registrations itself, so it applies them here. Without it a run
    /// with no frame would release nothing at its reset and its state change and
    /// would not be the production path's.
    fn release_listens(&self, item: Option<Uuid>, forget: bool) {
        let Some(item) = item else {
            return;
        };
        let mut listens = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if forget {
            listens.forget(item);
        } else {
            listens.remove_all(item);
        }
    }
}

/// One section's run: the thread, its sink, and the collected says, event
/// completions and throttle warnings. The commands that drive a session are
/// synchronous, but one drain's return is not a synchronization point: the
/// completing drive hands its says and its ran note over microseconds apart
/// and can run around the pump's reply, so a single quiet-channel pass can
/// catch the one and miss the other — the miss the listen-cap harness
/// recorded under load. The notes are therefore collected by a bounded
/// pump-and-drain wait ([`Run::settle`]), the shape that harness adopted.
struct Run {
    thread: ScriptThread,
    notes: Receiver<RegionNote>,
    item: Uuid,
    now: u64,
    /// The channel-0 says, in order — the recording's `said` lines and the
    /// `entry`/`tick` counts.
    said: Vec<String>,
    /// The event completions, in order, as `EVENT ran` / `EVENT dropped`.
    events: Vec<String>,
    /// The throttle warnings: the debug-channel says carrying the pin's
    /// "too frequently" phrase.
    warned: usize,
}

impl Run {
    /// The section's start: the frozen clock at [`T0`] and the script started,
    /// as the harness rezzes it and pumps until its start runs.
    fn start(source: &str, tag: u128) -> Run {
        Self::started(source, tag, true)
    }

    /// The parcel-paused variant: the same frozen clock, notes and pump, with
    /// the start's `run` flag off. That flag is this thread's one door onto a
    /// paused session — `RegionHeld` is born `paused: !run` beside
    /// `general_enable: true`, the pin's parcel hold sitting next to an owner's
    /// box that stays ticked — so a session started this way answers
    /// `IsParcelPaused` with `GetScriptRunning` still true, which is the other
    /// term of the gate
    /// [`a_throttled_reset_of_a_stopped_script_carries_its_sleep_to_the_start`]
    /// reaches by hand with the owner's checkbox.
    fn start_paused(source: &str, tag: u128) -> Run {
        Self::started(source, tag, false)
    }

    fn started(source: &str, tag: u128, run: bool) -> Run {
        let thread = ScriptThread::start().unwrap();
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let item = Uuid::from_u128(tag);
        let asset = Uuid::from_u128(tag.wrapping_add(0x0090_0000));
        thread.set_region_clock(Some(T0)).unwrap();
        thread.set_scene_bridge(ListenBridge::new()).unwrap();
        thread
            .region_start(
                item,
                asset,
                source.as_bytes(),
                CHANGED_REGION_START,
                run,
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
            warned: 0,
        };
        run.settle();
        run
    }

    /// The document-start variant: the same frozen clock, notes and pump,
    /// started through [`ScriptThread::region_start_document`] with
    /// `document` (the review's document arm, Q245). The first drive runs
    /// inside the call, so the returned record is that drive's report: the
    /// plan the read made, the refusal when there was one, and the shim's
    /// reset and timer observations for the drive.
    fn start_document(source: &str, document: &[u8], tag: u128) -> (Run, DocumentStart) {
        let thread = ScriptThread::start().unwrap();
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let item = Uuid::from_u128(tag);
        let asset = Uuid::from_u128(tag.wrapping_add(0x0090_0000));
        thread.set_region_clock(Some(T0)).unwrap();
        thread.set_scene_bridge(ListenBridge::new()).unwrap();
        let start = thread
            .region_start_document(
                item,
                asset,
                source.as_bytes(),
                document,
                CHANGED_REGION_START,
                true,
                sink,
                routing(),
                None,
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
            warned: 0,
        };
        run.settle();
        (run, start)
    }

    /// One chat line on the driving channel, as the harness's `Drive` says it.
    fn drive(&self, message: &str) {
        self.thread
            .post_listen(self.item, CHANNEL, DRIVER, DRIVER_KEY, message.as_bytes())
            .unwrap();
    }

    /// One `touch_start` post, as the harness's `PostEvent` posts it: the pin
    /// posts the detected count 1, which the post entry carries.
    fn touch(&self) {
        self.thread
            .region_post(self.item, RegionEvent::TouchStart)
            .unwrap();
    }

    /// The pump: settle the scheduler at the current reading and read the state
    /// back. The drain must converge — a capped drain would leave the comparison
    /// resting on a half-run session — and one converging drain is not a
    /// synchronization point, so [`Run::settle`] runs the rounds and this reads
    /// the state once they are done.
    fn pump(&mut self) -> SessionState {
        self.settle();
        self.state()
    }

    /// The bounded wait: pump-and-drain rounds until two consecutive rounds are
    /// quiet — the pump drove nothing and the drain collected no new note —
    /// under a deadline whose failure carries the partial `said` and `events`.
    /// The completing drive can run around a pump's reply and hand its two
    /// notes over microseconds apart (the listen-cap harness's recorded
    /// loaded-host miss: the say collected, the ran note missed), so a single
    /// pass over a quiet channel proves nothing; a round that drove or
    /// collected something is followed by another, and the queued resumes a
    /// round trip runs land their notes in a later round's drain. The sleep
    /// spaces the rounds as the listen-cap harness's does.
    fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut quiet_rounds = 0;
        loop {
            let report = self.thread.set_region_clock(Some(self.now)).unwrap();
            assert!(
                !report.capped,
                "the drain hit a cap after {} passes and {} drives",
                report.passes, report.drives
            );
            let seen = self.said.len() + self.events.len() + self.warned;
            self.drain_notes();
            let quiet =
                report.drives == 0 && self.said.len() + self.events.len() + self.warned == seen;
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
                "the session never settled within the bound: said {:?}, events {:?}",
                self.said,
                self.events
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The frozen clock to the recorded elapsed offset, and the pump at it.
    fn step_to(&mut self, elapsed: u64) -> SessionState {
        self.now = T0 + elapsed;
        self.pump()
    }

    fn state(&self) -> SessionState {
        self.thread
            .session_state(self.item)
            .unwrap()
            .expect("the session is held")
    }

    /// The window's held touch/changed events, front first.
    fn held(&self) -> Vec<RegionEvent> {
        self.thread
            .region_delay(self.item)
            .unwrap()
            .expect("the session is held")
            .held
    }

    fn drain_notes(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        if say.channel == DEBUG_CHANNEL {
                            let text = String::from_utf8_lossy(&say.message).into_owned();
                            if text.contains("too frequently") {
                                self.warned += 1;
                            } else {
                                // The pin's run of these scripts shouts on the
                                // debug channel nothing but the storm section's
                                // warning (the recording's `warned` lines), so
                                // any other debug say is a divergence — a script
                                // error, an unimplemented-call notice — and
                                // fails the section where it arrives instead of
                                // vanishing from the comparison.
                                panic!("the session shouted on the debug channel: {text}");
                            }
                            continue;
                        }
                        assert_eq!(
                            say.channel,
                            0,
                            "the script said off channel 0: {}",
                            String::from_utf8_lossy(&say.message)
                        );
                        self.said
                            .push(String::from_utf8(say.message).expect("the says are text"));
                    }
                }
                RegionNote::Ran(ran) => {
                    for (event, ran_ok) in ran {
                        self.events.push(format!(
                            "{event} {}",
                            if ran_ok { "ran" } else { "dropped" }
                        ));
                    }
                }
                other => panic!("the session handed {other:?}"),
            }
        }
    }

    fn said_count(&self, line: &str) -> usize {
        self.said.iter().filter(|said| *said == line).count()
    }

    fn ticks(&self) -> usize {
        self.said_count("tick")
    }
}

/// The recording is the pin's Phlox run of the four LSL scripts: the header
/// ties the run to the reference record, each script this run drives hashes to
/// its recorded line, and the four section names are the row's.
#[test]
fn the_recording_is_the_pins_run_of_these_scripts() {
    let rec = Recording::parse();
    assert_eq!(
        rec.pin, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "the recording is not of the project's Pin10"
    );
    assert_eq!(rec.engine, "InWorldz.Phlox");
    let parts = scripts_from_lsl();
    assert_eq!(
        parts.len(),
        rec.scripts.len(),
        "the LSL and the recording disagree on the script count"
    );
    for ((name, source), (recorded_name, sha)) in parts.iter().zip(&rec.scripts) {
        assert_eq!(
            name, recorded_name,
            "the LSL and recording name a script differently"
        );
        assert_eq!(
            sha256_hex(source.as_bytes()),
            *sha,
            "script {name} does not hash to the recording's line"
        );
    }
    let names: Vec<&str> = rec.sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["state-change", "timer", "globals-reset", "reset-storm"]
    );
}

/// The state change (`PhloxExecutionScheduler.OnStateChange`): the listens of
/// the state that left are released, the two touches waiting behind the 30 s
/// sleep are dropped with the queue and the waking touch runs, `state_exit` then
/// `state_entry` run, and the four says follow.
#[test]
fn the_state_change_section_matches_the_recording() {
    let rec = Recording::parse();
    let recorded = rec.section("state-change");
    let mut run = Run::start(&script("state-change"), 0x0245_0001);
    let mut observed: Vec<String> = Vec::new();

    // The start ran `state_entry`, which armed one listen and then slept 30 s.
    let state = run.pump();
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the start did not sleep"
    );
    observed.push(format!("listens armed {}", state.listens));

    // Three touches post behind the sleep and queue.
    run.touch();
    run.touch();
    run.touch();
    let held = run.held();
    observed.push(format!("queued {}", held.len()));
    for (index, event) in held.iter().enumerate() {
        observed.push(format!("queue {} {}", index + 1, event_name(event)));
    }

    // The 30 s sleep wakes into the first touch, which changes the state.
    run.step_to(30_000);
    let state = run.pump();
    assert_eq!(
        state.runstate,
        RunState::Waiting,
        "the state change never finished"
    );

    for event in &run.events {
        observed.push(format!("event {event}"));
    }
    for said in &run.said {
        observed.push(format!("said {said}"));
    }
    observed.push(format!("listens after {}", state.listens));
    observed.push(format!("queue after {}", run.held().len()));

    assert_eq!(
        observed, recorded,
        "section state-change does not match the recording"
    );
}

/// The timer across two state changes
/// (`PhloxExecutionScheduler.FindEventHandler` / `CheckAndResetTimer`): an
/// armed timer carries into a state that has `timer()` and is re-armed there,
/// and is dropped from a state that has none.
#[test]
fn the_timer_section_matches_the_recording() {
    let rec = Recording::parse();
    let recorded = rec.section("timer");
    let mut run = Run::start(&script("timer"), 0x0245_0002);
    let mut observed: Vec<String> = Vec::new();

    // The start armed one timer handle.
    let state = run.pump();
    assert_eq!(
        state.runstate,
        RunState::Waiting,
        "the timer script never started"
    );
    observed.push(format!("timers armed {}", state.handles));

    // One 250 ms step is exactly one 0.2 s tick.
    run.step_to(250);
    assert_eq!(run.ticks(), 1, "the armed timer did not tick once");
    observed.push(format!("ticks after arm {}", run.ticks()));

    // The state that has timer() keeps the armed timer: it is re-armed, and
    // the next 250 ms step ticks the carried timer.
    run.drive("d:keep");
    run.pump();
    let state = run.pump();
    observed.push(format!("timers kept {}", state.handles));
    run.step_to(500);
    assert_eq!(run.ticks(), 2, "the carried timer did not tick");
    observed.push(format!("ticks after keep {}", run.ticks()));

    // The state that has no timer() drops it: no handle survives, and a
    // 1000 ms step ticks nothing more.
    run.drive("d:drop");
    run.pump();
    let state = run.pump();
    observed.push(format!("timers dropped {}", state.handles));
    run.step_to(1500);
    run.pump();
    observed.push(format!("ticks after drop {}", run.ticks()));

    for event in &run.events {
        observed.push(format!("event {event}"));
    }

    assert_eq!(
        observed, recorded,
        "section timer does not match the recording"
    );
}

/// The reset (`LSLSystemAPI.OnScriptReset` / `PhloxExecutionScheduler.ResetNow`):
/// a global does not survive `llResetScript`, the touches waiting on the queue
/// are cleared with it without running, and one reset is not throttled.
#[test]
fn the_globals_reset_section_matches_the_recording() {
    let rec = Recording::parse();
    let recorded = rec.section("globals-reset");
    let mut run = Run::start(&script("globals-reset"), 0x0245_0003);
    let mut observed: Vec<String> = Vec::new();

    // The start said the global at its default.
    run.pump();
    observed.push(format!("said {}", run.said[0]));
    assert_eq!(
        run.said[0], "entry g 0",
        "the start did not say the default global"
    );

    // The listen handler sets the global to 42.
    run.drive("d:set");
    run.pump();
    observed.push(format!(
        "said {}",
        run.said.last().expect("d:set said nothing")
    ));
    assert_eq!(run.said.last().unwrap(), "set 42", "the global was not set");

    // The busy handler says it is busy, then sleeps 1 s into the reset.
    run.drive("d:go");
    run.pump();
    let state = run.pump();
    observed.push(format!(
        "said {}",
        run.said.last().expect("d:go said nothing")
    ));
    assert_eq!(
        run.said.last().unwrap(),
        "busy",
        "the busy handler did not run"
    );
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the busy handler did not sleep"
    );

    // Two touches post behind the sleep and queue.
    run.touch();
    run.touch();
    let held = run.held();
    observed.push(format!("queued {}", held.len()));
    for (index, event) in held.iter().enumerate() {
        observed.push(format!("queue {} {}", index + 1, event_name(event)));
    }
    let queued = held.len();

    // The 1 s sleep wakes into the reset, which clears the two touches and
    // starts the state again with the global back at its default.
    run.step_to(1000);
    run.pump();
    let state = run.pump();
    observed.push(format!("cleared {queued}"));
    observed.push(format!(
        "said {}",
        run.said.last().expect("the reset said nothing")
    ));
    assert_eq!(
        run.said.last().unwrap(),
        "entry g 0",
        "the reset did not start the state with the default global"
    );
    observed.push(format!("touched {}", run.said_count("touched")));
    observed.push(format!("reset-sleeps {}", state.reset_sleeps));

    for event in &run.events {
        observed.push(format!("event {event}"));
    }

    assert_eq!(
        observed, recorded,
        "section globals-reset does not match the recording"
    );
}

/// The reset throttle (`LSLSystemAPI.ThrottleScriptResets`): more than five
/// resets in one clock second and the sixth sleeps 5 s before its fresh
/// `state_entry`, with one warning on the debug channel.
#[test]
fn the_reset_storm_section_matches_the_recording() {
    let rec = Recording::parse();
    let recorded = rec.section("reset-storm");
    let mut run = Run::start(&script("reset-storm"), 0x0245_0004);
    let mut observed: Vec<String> = Vec::new();

    // Before the storm: the start ran, and no reset was throttled.
    run.pump();
    let before = run.state();
    assert_eq!(
        before.reset_sleeps, 0,
        "the storm script slept before the storm"
    );
    observed.push(format!("reset-sleeps before {}", before.reset_sleeps));

    // Five resets in the frozen second: each runs a fresh state_entry, none is
    // throttled.
    for index in 1..=5 {
        run.drive("d:reset");
        run.pump();
        assert_eq!(
            run.said_count("entry"),
            index + 1,
            "reset {index} did not run a fresh state_entry"
        );
        assert_eq!(
            run.state().reset_sleeps,
            0,
            "reset {index} was throttled before the sixth"
        );
    }

    // The sixth in the same frozen second trips the throttle: it sleeps 5 s,
    // warns once, and its fresh state_entry waits for the sleep.
    run.drive("d:reset");
    run.pump();
    let state = run.pump();
    assert_eq!(state.reset_sleeps, 1, "the sixth reset was not throttled");
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the throttled script is awake"
    );
    observed.push("resets 6".to_owned());
    observed.push("throttled-at 6".to_owned());
    observed.push(format!("reset-sleeps {}", state.reset_sleeps));
    observed.push(format!("runstate {}", state.runstate.name()));
    observed.push(format!(
        "wake {}",
        state.wake.expect("the throttled script has no wake") - state.now
    ));
    observed.push(format!(
        "warned {}",
        if run.warned == 1 { "yes" } else { "no" }
    ));
    observed.push(format!("warned-count {}", run.warned));
    observed.push(format!("entries {}", run.said_count("entry")));

    // The sleep lasts the full 5 s: one millisecond short it is still asleep,
    // and at the full 5 s the fresh state_entry runs.
    run.step_to(4999);
    run.pump();
    assert_eq!(
        run.state().runstate,
        RunState::Sleeping,
        "the script woke before the 5 s were up"
    );
    assert_eq!(
        run.said_count("entry"),
        6,
        "state_entry ran before the 5 s were up"
    );
    run.step_to(5000);
    run.pump();
    assert_eq!(
        run.said_count("entry"),
        7,
        "the script never woke from the throttle"
    );
    observed.push(format!("entries after wake {}", run.said_count("entry")));

    assert_eq!(
        observed, recorded,
        "section reset-storm does not match the recording"
    );
}

/// The throttle counts per engine-clock second, not cumulatively
/// (`LSLSystemAPI.ThrottleScriptResets`: `m_resetSecond`/`m_resetCount`). The
/// storm recording drives six resets in one frozen second, which a cumulative
/// counter would also throttle, so it cannot tell the two apart. This drives
/// three resets in one second and three in the next: six in total, but never
/// more than five in one second, so a per-second count sleeps nothing where a
/// cumulative one would sleep on the sixth.
#[test]
fn the_throttle_counts_per_second_not_cumulatively() {
    let mut run = Run::start(&script("reset-storm"), 0x0245_0005);
    run.pump();
    assert_eq!(
        run.state().reset_sleeps,
        0,
        "the storm script slept before any reset"
    );

    // Three resets in the first frozen second.
    for _ in 0..3 {
        run.drive("d:reset");
        run.pump();
    }
    assert_eq!(
        run.state().reset_sleeps,
        0,
        "three resets in one second were throttled"
    );
    assert_eq!(
        run.said_count("entry"),
        4,
        "the first second's resets did not each run a fresh state_entry"
    );

    // Three more in the next second: the count begins again, so nothing sleeps.
    run.step_to(1000);
    for _ in 0..3 {
        run.drive("d:reset");
        run.pump();
    }
    assert_eq!(
        run.state().reset_sleeps,
        0,
        "six resets across two seconds were throttled; the count is not per second"
    );
    assert_eq!(
        run.said_count("entry"),
        7,
        "the second second's resets did not each run a fresh state_entry"
    );
    assert_eq!(run.warned, 0, "a reset storm across two seconds warned");
}

/// A throttled reset of a script the owner stopped still writes the throttle's
/// wake, and the start takes it up again.
///
/// The pin puts the sleep and the join on different sides of one gate.
/// `ResetNow`'s `script.Reset()` runs `OnScriptReset`, whose last statement is
/// `ThrottleScriptResets` (`LSLSystemAPI.cs` 691-697), and the sixth and later
/// reset of one engine-clock second runs `ScriptSleep(5000)` (867-890) — which
/// writes `NextWakeup` and `RunState = Sleeping` with no condition on the
/// script's state (241-250). Only the join is gated: 892-900 takes `TrackSleep`
/// or `AddToRunQueue` inside `script.ScriptState.Enabled`, the flag conjoined
/// with the parcel rule (`RuntimeState.cs` 347-353). So a stopped script's
/// throttled reset leaves it off both lists with the wake written, and
/// `StartAfterStop`'s `Sleeping` arm (2121-2124) re-tracks that figure when the
/// owner ticks Running again — which is what carries the throttle's five
/// seconds past the stop.
///
/// No recording section reaches it: the four scripts of `reset.txt` are all
/// running when they reset, and the pin's own throttle tests
/// (`ScriptCleanupTests.cs` 1168-1245) flood a running script too. This drives
/// the case off the pin's lines, as
/// [`the_throttle_counts_per_second_not_cumulatively`] drives the count.
#[test]
fn a_throttled_reset_of_a_stopped_script_carries_its_sleep_to_the_start() {
    let mut run = Run::start(&script("reset-storm"), 0x0245_000e);
    run.pump();
    assert_eq!(run.said_count("entry"), 1, "the start ran nothing");

    // The owner's checkbox off, `ApplyEnableDisable`'s stop arm (2061-2073).
    assert!(
        run.thread.region_set_enabled(run.item, false).unwrap(),
        "the thread held no session for the stop"
    );
    run.pump();
    assert_eq!(run.said_count("entry"), 1, "the stop ran something");

    // Six resets from outside a drive in one frozen second, the route Q850
    // built: the sixth trips the throttle and warns once.
    for index in 1..=6 {
        assert!(
            run.thread.region_reset(run.item).unwrap(),
            "the door refused reset {index} of a stopped script"
        );
        run.pump();
    }
    let state = run.state();
    assert_eq!(state.reset_sleeps, 1, "the sixth reset was not throttled");
    assert_eq!(run.warned, 1, "the throttled reset did not warn once");
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "a throttled reset of a stopped script wrote no wake"
    );
    assert_eq!(
        state.wake,
        Some(run.now.saturating_add(5000)),
        "the wake is not the throttle's five seconds"
    );
    assert_eq!(
        run.said_count("entry"),
        1,
        "a reset of a stopped script ran a state_entry"
    );

    // The start takes the wake up: the state_entry waits behind the throttle's
    // five seconds and runs at the full five, as `StartAfterStop`'s `Sleeping`
    // arm re-tracks the figure the reset wrote.
    assert!(
        run.thread.region_set_enabled(run.item, true).unwrap(),
        "the thread held no session for the start"
    );
    run.pump();
    assert_eq!(
        run.said_count("entry"),
        1,
        "the start ran the state_entry inside the throttle's sleep"
    );
    run.step_to(4999);
    run.pump();
    assert_eq!(
        run.said_count("entry"),
        1,
        "the script woke before the five seconds were up"
    );
    run.step_to(5000);
    run.pump();
    assert_eq!(
        run.said_count("entry"),
        2,
        "the script never woke from the throttle's sleep"
    );
}

/// The other term of the same gate: a throttled reset of a script the *parcel*
/// pauses writes the wake too.
///
/// [`a_throttled_reset_of_a_stopped_script_carries_its_sleep_to_the_start`]
/// stops a session with the owner's checkbox, the pin's `LocalDisable`. The
/// parcel is the other half of `Enabled` (`RuntimeState.cs` 347-353) and
/// Ferroan's one hold bit, born `!run` beside an owner's flag that stays on,
/// so the two terms are separate doors here and the gate has to be right for
/// both. This drives the second: the session is started not running, the
/// lifecycle reads name the case — `IsParcelPaused` true beside
/// `GetScriptRunning` true, the pin's 924-961 — and six resets in one frozen
/// second leave the wake written and the session's own `state_entry` queued and
/// unrun as it was from the start.
///
/// The join half is the same gate and the same mutation the stopped test
/// reddens. What this thread does not expose is run-queue membership, so the
/// witness here is the wake the pre-fix guard returned before writing: a
/// paused session is not driven whether it is queued or not, and saying so is
/// stronger than pretending the queue is observable.
#[test]
fn a_throttled_reset_of_a_parcel_paused_script_writes_its_wake() {
    let mut run = Run::start_paused(&script("reset-storm"), 0x0245_000f);
    run.pump();
    assert_eq!(run.said_count("entry"), 0, "a paused script ran its start");
    let lifecycle = run
        .thread
        .region_lifecycle(run.item)
        .unwrap()
        .expect("the session is held");
    assert!(
        lifecycle.parcel_paused,
        "the session is not the parcel's hold"
    );
    assert!(
        lifecycle.general_enable && lifecycle.running,
        "the owner's box is not left ticked, so this is the stopped case again"
    );

    // Six resets from outside a drive in one frozen second, as above.
    for index in 1..=6 {
        assert!(
            run.thread.region_reset(run.item).unwrap(),
            "the door refused reset {index} of a parcel-paused script"
        );
        run.pump();
    }
    let state = run.state();
    assert_eq!(state.reset_sleeps, 1, "the sixth reset was not throttled");
    assert_eq!(run.warned, 1, "the throttled reset did not warn once");
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "a throttled reset of a parcel-paused script wrote no wake"
    );
    assert_eq!(
        state.wake,
        Some(run.now.saturating_add(5000)),
        "the wake is not the throttle's five seconds"
    );
    assert_eq!(
        run.said_count("entry"),
        0,
        "a reset of a parcel-paused script ran a state_entry"
    );
}

/// A state change into a state with no `state_entry` handler: the pin posts
/// STATE_ENTRY unconditionally at the change (`OnStateChange`,
/// `PhloxExecutionScheduler.cs` 3102-3110), and the post's delivery drops it
/// for want of a handler (ProcessEventQueue's FindEventHandler null,
/// 1810-1812) with the completion firing, as it does the STATE_EXIT a
/// departing state without the handler wants. The recording's four scripts
/// never reach that drop — every `STATE_ENTRY` line in `reset.txt` is a ran
/// completion — so this bound drives it: `default` carries a `state_entry`
/// and no `state_exit`, and the state it changes into has no `state_entry`.
/// The trace must carry both drops in the pin's order, and the session must
/// still run afterwards: the bare state's own touch delivers.
#[test]
fn the_state_entry_drop_of_a_handlerless_state_is_recorded() {
    let source = "\
default {
    state_entry() {
        llSay(0, \"entry\");
    }
    touch_start(integer n) {
        llSay(0, \"touch\");
        state bare;
    }
}
state bare {
    touch_start(integer n) {
        llSay(0, \"bare\");
    }
}
";
    let mut run = Run::start(source, 0x0245_0006);
    assert_eq!(
        run.events,
        vec!["STATE_ENTRY ran".to_string()],
        "the start's completion is not the trace's first"
    );
    run.touch();
    run.pump();
    assert_eq!(
        run.said,
        vec!["entry".to_string(), "touch".to_string()],
        "the change's drive did not say the handler's line"
    );
    assert_eq!(
        run.events,
        vec![
            "STATE_ENTRY ran".to_string(),
            "TOUCH_START ran".to_string(),
            "STATE_EXIT dropped".to_string(),
            "STATE_ENTRY dropped".to_string(),
        ],
        "the change's drops are not the pin's completion order"
    );
    // The session keeps running after the drops: the bare state's own touch
    // delivers, with its completion the trace's last.
    run.touch();
    run.pump();
    assert_eq!(
        run.said,
        vec!["entry".to_string(), "touch".to_string(), "bare".to_string(),],
        "the bare state's touch did not run"
    );
    assert_eq!(
        run.events.last().map(String::as_str),
        Some("TOUCH_START ran"),
        "the bare state's touch completion is not the trace's last"
    );
}

/// A reset in the first drive: a script whose `state_entry` calls
/// `llResetScript` makes the region start's initial drive report the reset,
/// and the start's own branch then runs `apply_reset` for a session that was
/// never scheduled — `host.forget` for the id nothing registered, the
/// throttle count, and the re-enqueue (or the throttle's sleep) are what put
/// it back for its fresh `state_entry`, as `ResetNow`'s scheduler half does
/// wherever the reset ran (`PhloxExecutionScheduler.cs` 841-902,
/// `LSLSystemAPI.ThrottleScriptResets` 867-890). No recording section reaches
/// this branch — every recorded reset rides chat or touch — so this bound
/// drives it: the script resets unconditionally in `state_entry`, and the
/// six resets in the frozen second end where the storm's do, with the
/// throttle's 5 s sleep the frozen clock never wakes. The entries count is
/// what pins the branch: the start's reset is the first of the six the
/// throttle counts, so the sleep lands after the sixth entry, while a start
/// that stalled the session would say "entry" once and one that did not count
/// the start's reset would sleep after the seventh.
#[test]
fn a_reset_in_the_first_drive_counts_and_requeues_like_resetnow() {
    let source = "\
default {
    state_entry() {
        llSay(0, \"entry\");
        llResetScript();
    }
}
";
    let mut run = Run::start(source, 0x0245_0007);
    let state = run.pump();
    assert_eq!(
        run.said_count("entry"),
        6,
        "the first drive's reset did not run five fresh state_entries before the throttle"
    );
    assert_eq!(
        state.reset_sleeps, 1,
        "the sixth reset in the frozen second did not sleep"
    );
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the throttled script is awake"
    );
    assert_eq!(
        state.wake.expect("the throttled script has no wake") - state.now,
        5000,
        "the throttle's sleep is not the pin's 5 s"
    );
    assert_eq!(run.warned, 1, "the throttled reset did not warn once");
}

/// The reset releases the session's listens (`LSLSystemAPI.OnScriptReset`
/// 691-696 calls `ReleaseScriptResources(ScriptEnd.Reset)`, which at 807-811
/// runs `listens?.Remove(m_itemID)` for every end but the unload's `Forget`;
/// the doc bullet at 785 lists listens first among "every end"), and the
/// fresh state's own `llListen` arms the count again. The recording never
/// reads the count across a reset — the state-change section's `listens
/// armed`/`listens after` are the state change's release — so this bound
/// drives the reset's own release on the recorded storm script, whose
/// `state_entry` arms one listen and whose listen handler resets: each of
/// the five unthrottled resets releases the count and the fresh
/// `state_entry` re-arms it, so the count reads 1 after each; and the
/// sixth, throttled into its 5 s sleep before the fresh `state_entry` runs,
/// is the window the release shows — the reset has run, the new
/// `state_entry` has not, and `SessionState.listens` reads 0. A drain
/// converges an unthrottled reset through its re-enqueue into the fresh
/// `state_entry` in one pump, so without that window the release would not
/// be observable; removing the reset branch's zeroing (`executor.cpp`'s
/// `active_listens = 0`, the engine half of `ReleaseScriptResources`)
/// leaves the count climbing — 2, 3, … through the loop and 6 at the
/// window — and reddens this test.
#[test]
fn the_reset_releases_the_listens_the_fresh_state_rearms() {
    let mut run = Run::start(&script("reset-storm"), 0x0245_0008);

    // The start ran the state_entry, which armed one listen.
    let state = run.pump();
    assert_eq!(state.listens, 1, "the start did not arm its listen");

    // Five resets in the frozen second: each release zeroes the count and
    // the fresh state_entry's own llListen arms it again, so the count never
    // drifts past the one registration.
    for index in 1..=5 {
        run.drive("d:reset");
        run.pump();
        assert_eq!(
            run.said_count("entry"),
            index + 1,
            "reset {index} did not run a fresh state_entry"
        );
        assert_eq!(
            run.state().listens,
            1,
            "reset {index} did not release the listen and let the fresh state re-arm it"
        );
    }

    // The sixth in the same frozen second trips the throttle: it sleeps 5 s
    // before its fresh state_entry, which is the window the pin's release
    // shows — the count reads 0 while the reset has run and the new
    // state_entry waits behind the sleep.
    run.drive("d:reset");
    run.pump();
    let state = run.pump();
    assert_eq!(state.reset_sleeps, 1, "the sixth reset was not throttled");
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the throttled script is awake"
    );
    assert_eq!(
        run.said_count("entry"),
        6,
        "the sixth reset's fresh state_entry ran before its sleep"
    );
    assert_eq!(
        state.listens, 0,
        "the reset did not release the session's listens"
    );

    // The wake runs the fresh state_entry, which arms its listen again.
    run.step_to(5000);
    run.pump();
    assert_eq!(
        run.said_count("entry"),
        7,
        "the fresh state_entry did not run at the wake"
    );
    assert_eq!(
        run.state().listens,
        1,
        "the fresh state_entry did not re-arm the listen"
    );
}

/// The throttle's shout is once an hour (`LSLSystemAPI.ThrottleScriptResets`
/// 867-891: the count rides the engine clock, but the warning gate is
/// `DateTime.UtcNow > m_resetWarned.AddMinutes(60)` at 875-883, the shout at
/// 881 and the gate's own clock move at 882 — the pin's wall clock). Ferroan
/// carries the gate as the session's monotonic `Instant` (`RESET_WARN_EVERY`,
/// an hour), so no test waits the hour — but `last_warned` is the session's
/// own, and a second storm inside the hour reaches the suppression branch
/// with the real instant: the first storm's sixth reset warns once, and the
/// second storm's sixth reset sleeps again without shouting, the pin's
/// silence. A throttle that shouted every storm reddens this at `warned`.
/// The re-warn after the full hour stays undriven: it needs the gate's
/// instant moved, a seam the row does not add for a branch the recording
/// never reaches (`docs/found/Q245.md`).
#[test]
fn the_second_storm_inside_the_hour_warns_nothing() {
    let mut run = Run::start(&script("reset-storm"), 0x0245_0009);
    run.pump();

    // Storm one: five unthrottled resets, then the sixth throttles and warns.
    for _ in 1..=5 {
        run.drive("d:reset");
        run.pump();
    }
    run.drive("d:reset");
    run.pump();
    assert_eq!(run.warned, 1, "the first storm's sixth reset did not warn");
    let state = run.pump();
    assert_eq!(
        state.reset_sleeps, 1,
        "the first storm's sixth reset did not sleep"
    );

    // The wake runs the sixth reset's fresh state_entry.
    run.step_to(5000);
    run.pump();
    assert_eq!(
        run.said_count("entry"),
        7,
        "the first storm's sixth state_entry did not run at the wake"
    );

    // Storm two in the next frozen second: its sixth reset throttles and
    // sleeps again, and the hour gate silences the second shout.
    for _ in 1..=5 {
        run.drive("d:reset");
        run.pump();
    }
    run.drive("d:reset");
    run.pump();
    let state = run.pump();
    assert_eq!(
        state.reset_sleeps, 2,
        "the second storm's sixth reset did not sleep"
    );
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the second storm's throttled script is awake"
    );
    assert_eq!(
        run.said_count("entry"),
        12,
        "the second storm's entries are not the start plus eleven"
    );
    assert_eq!(
        run.warned, 1,
        "the second storm warned again inside the hour"
    );
}

// ── The independent review's FIXes ────────────────────────────────────────
//
// The recording carries neither behaviour: its scripts never read the run
// time after a reset, and never say the handle a listen after one answered
// with, so a seam that left the run-time mark at the region start, or left
// the listen counter running across a release, would match every recorded
// line. The tests here are grounded on the pin's own lines instead and
// driven through the same production path the recording's run uses — a real
// `llListen`, `llResetScript` and `state` script on the script thread's bound
// engine, the drives riding `post_listen` and the clock moved by hand.

/// The script these tests drive: every state that arms a listen says the
/// handle `llListen` answered with, and the `default` state's listener resets
/// or changes state on the recording's two drive words. No global and no
/// sleep, so a fresh `state_entry` runs in the same drain as its trigger and
/// the read-backs see the state the drive left.
const HANDLE_SCRIPT: &str = r#"
default {
    state_entry() {
        integer h;
        h = llListen(7, "", NULL_KEY, "");
        llSay(0, "entry h=" + (string)h);
    }
    listen(integer channel, string name, key id, string message) {
        if (message == "d:reset") llResetScript();
        else if (message == "d:change") state other;
    }
}
state other {
    state_entry() {
        integer h;
        h = llListen(7, "", NULL_KEY, "");
        llSay(0, "other h=" + (string)h);
    }
}
"#;

/// FIX 1 — `RuntimeState.cs` 446 and 565-569 (`Reset` ends in `ResetRuntime`,
/// which moves `StartTimeOnSimulator` to the clock's reading now),
/// `Interpreter.cs` 122-127 and `LSLSystemAPI.cs` 691-697, 867-890 (that runs
/// before `OnScriptReset`'s throttle), and `RuntimeState.cs` 520-537
/// (`StateChangePrep` never calls `ResetRuntime`). So a reset's run time
/// starts again at the reset moment while a state change leaves the mark
/// where the start put it. The frame answers `llGetTime` from exactly this
/// mark — `scene_get_time` reads `SharedRuntime::runtime_s` — so the reading
/// below is the script's own answer, and `runtime.rs`'s tests and
/// `time_replay.rs`'s engine-read compares tie the arithmetic to the pin.
#[test]
fn a_reset_restarts_the_run_time_and_a_state_change_does_not() {
    let mut run = Run::start(HANDLE_SCRIPT, 0x0245_0008);
    let runtime = run.thread.shared_runtime();
    let id = SessionId::Item(run.item);

    // The start published the mark at the frozen reading: a fresh script's
    // run time is exactly 0, as the pin's fresh `RuntimeState` is.
    run.pump();
    assert_eq!(
        runtime.runtime_s(id),
        Some(0.0),
        "the fresh script's run time is not 0"
    );

    // Two engine-clock seconds: the span `TotalRuntime` reads off the start's
    // mark, and the one a reset has to move past.
    run.step_to(2_000);
    assert_eq!(
        runtime.runtime_s(id),
        Some(2.0),
        "the span before the reset is not the clock's move"
    );

    // The reset moves the mark to the reset moment, before any throttle
    // sleep, so the fresh `state_entry`'s run time starts again at 0.
    run.drive("d:reset");
    run.pump();
    assert_eq!(
        runtime.runtime_s(id),
        Some(0.0),
        "the reset left the run time running from the region start"
    );

    // The span then measures from the reset, not from the region start.
    run.step_to(3_500);
    assert_eq!(
        runtime.runtime_s(id),
        Some(1.5),
        "the span after the reset does not measure from the reset"
    );

    // A state change leaves the mark alone, so the same span is still the
    // one the reset started. Restarting it here too would read 0.
    run.drive("d:change");
    run.pump();
    assert_eq!(
        runtime.runtime_s(id),
        Some(1.5),
        "the state change moved the run-time mark"
    );
}

/// The fresh `state_entry` lines the handle script says, counted: every state
/// that arms a listen says one, and a reset's or a state change's fresh state
/// says another, so the count is how many starts the run has been through.
fn entry_lines(run: &Run) -> usize {
    run.said
        .iter()
        .filter(|said| said.starts_with("entry h="))
        .count()
}

/// FIX 1's throttled half — the consequence the review names. The pin's
/// `ResetRuntime` runs inside the reset and before the throttle's
/// `ScriptSleep(5000)` (`LSLSystemAPI.cs:885`, reached from `OnScriptReset`
/// at `691-697`), so the sleep is run time the fresh `state_entry` reads:
/// `llGetTime` there is about 5 s, the sleep's own length. A mark left at the
/// region start answers the clock's whole move instead — 7.0 at this wake,
/// and 2.0 in the window the sleep opens, where the pin's readings are 5.0
/// and 0.0.
#[test]
fn a_throttled_reset_reads_its_sleep_as_run_time() {
    let mut run = Run::start(HANDLE_SCRIPT, 0x0245_0009);
    let runtime = run.thread.shared_runtime();
    let id = SessionId::Item(run.item);
    run.pump();

    // Two engine-clock seconds before the storm, so the mark the start
    // published is two seconds behind and every reading below tells the two
    // marks apart.
    run.step_to(2_000);
    assert_eq!(
        runtime.runtime_s(id),
        Some(2.0),
        "the span before the storm is not the clock's move"
    );

    // Five resets in the frozen second, none throttled, each running a fresh
    // `state_entry`; then the sixth, which trips the throttle's 5 s sleep.
    for _ in 1..=5 {
        run.drive("d:reset");
        run.pump();
    }
    assert_eq!(
        entry_lines(&run),
        6,
        "the five unthrottled resets did not each run a fresh state_entry"
    );
    run.drive("d:reset");
    run.pump();
    let state = run.pump();
    assert_eq!(state.reset_sleeps, 1, "the sixth reset was not throttled");
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the throttled script is awake"
    );

    // The mark moved at the sixth reset, before the sleep opened: the run
    // time in that window is 0, not the 2 s the storm started with.
    assert_eq!(
        runtime.runtime_s(id),
        Some(0.0),
        "the throttled reset did not restart the run time before its sleep"
    );

    // One millisecond short of the sleep the script is still asleep, and at
    // the full 5 s its fresh `state_entry` runs and reads the sleep as run
    // time — the pin's `llGetTime` after a throttled reset.
    run.step_to(6_999);
    run.pump();
    assert_eq!(
        entry_lines(&run),
        6,
        "state_entry ran before the 5 s were up"
    );
    run.step_to(7_000);
    run.pump();
    assert_eq!(
        entry_lines(&run),
        7,
        "the script never woke from the throttle"
    );
    assert_eq!(
        runtime.runtime_s(id),
        Some(5.0),
        "the fresh state_entry of a throttled reset does not read the sleep as run time"
    );
}

/// FIX 2 — `PhloxListenManager.cs` 272-276 and 371-373: `Add` numbers a
/// listen from 1 and skips the handles the script still holds, and both
/// `OnScriptReset` and `OnStateChange` run `ReleaseScriptResources`, whose
/// `Remove(itemID)` drops the item's whole dictionary. So the handle after a
/// reset or a state change is 1 again, not the next number the session's
/// counter had reached (`LSLSystemAPI.cs` 691-704, 807-811).
///
/// Q366 retired P4.6's counting seam, which is the handle this run read before:
/// the seam handed one out per call from `record.listen_handles` and the drive
/// loop zeroed that counter on a reset and on a state change, so the
/// renumbering was the seam's own. What answers here is the bridge's
/// [`ListenManager`], and the release behind it is real: the drive's two sites
/// call the frame's bridge (Q366's review FIX) and [`ListenBridge::release_listens`]
/// applies the pin's `Remove(UUID)` to the manager this bridge holds, so the
/// item's registrations are gone before the fresh state arms its own.
/// `HANDLE_SCRIPT` arms one set of filters in every state, so for this script
/// the release and `Add`'s reuse branch (`PhloxListenManager.cs` 244-253)
/// coincide on the same handle and this test does not tell them apart;
/// `a_reset_and_a_state_change_drop_what_the_fresh_state_does_not_rearm` is
/// the test that does. The session's count is the seam's observation re-homed
/// and the one the recording reads: `ferroan_session_listen_armed` counts the
/// answers, the drive loop zeroes it on a reset and a state change, and
/// `listens armed 1` and `listens after 0` are those readings.
#[test]
fn a_reset_and_a_state_change_renumber_the_listens_from_one() {
    let mut run = Run::start(HANDLE_SCRIPT, 0x0245_0007);
    run.pump();
    assert_eq!(
        run.said,
        vec!["entry h=1".to_string()],
        "the fresh script's first listen is not handle 1"
    );
    assert_eq!(run.state().listens, 1, "the start armed no listen");

    // The clock moves, so nothing here can ride on a still one.
    run.step_to(2_000);

    // The reset releases the session's count and the manager's registrations,
    // and the fresh state arms its own: the item holds nothing when `Add` runs,
    // so the free-handle scan answers 1 (272-276) and the count starts again at
    // 1 rather than running on from the release.
    run.drive("d:reset");
    run.pump();
    assert_eq!(
        run.said[1], "entry h=1",
        "the listen after the reset is not the lowest free handle"
    );
    assert_eq!(
        run.state().listens,
        1,
        "the reset did not release the listen and let the fresh state re-arm it"
    );

    // The state change does the same through `OnStateChange`, into the new
    // state's own `state_entry`.
    run.drive("d:change");
    run.pump();
    assert_eq!(
        run.said[2], "other h=1",
        "the listen after the state change is not the lowest free handle"
    );
    assert_eq!(
        run.state().listens,
        1,
        "the state change did not release the listen and let the new state re-arm it"
    );
    assert_eq!(
        run.said.len(),
        3,
        "the run said more than the three listens: {:?}",
        run.said
    );
}

/// The script of the release the reuse branch cannot stand in for: `default`
/// arms two filters, a `listen` arm adds a third the fresh state does not
/// repeat, and a fourth is the probe. The names and messages are all distinct,
/// so no two registrations reuse each other and `Add`'s reuse branch
/// (`PhloxListenManager.cs` 244-253) can never answer the probe's handle with a
/// kept one.
const RENEW_SCRIPT: &str = r#"
default {
    state_entry() {
        llSay(0, "a=" + (string)llListen(7, "first", NULL_KEY, "a"));
        llSay(0, "b=" + (string)llListen(8, "second", NULL_KEY, "b"));
    }
    listen(integer channel, string name, key id, string message) {
        if (message == "d:extra") {
            llSay(0, "c=" + (string)llListen(9, "third", NULL_KEY, "c"));
        } else if (message == "d:reset") {
            llResetScript();
        } else if (message == "d:change") {
            state other;
        } else if (message == "d:probe") {
            llSay(0, "d=" + (string)llListen(10, "fourth", NULL_KEY, "d"));
        }
    }
}
state other {
    state_entry() {
        llSay(0, "e=" + (string)llListen(11, "fifth", NULL_KEY, "e"));
    }
}
"#;

/// What the pin's `Remove(itemID)` drops and the reuse branch cannot catch
/// (Q366's review FIX): a registration whose filters differ from the fresh
/// state's. `Add` compares channel, host, key, bitfield, name and message
/// (`PhloxListenManager.cs` 244-253), so a kept registration that the fresh
/// state does not repeat is never reused — it stays in the item's dictionary,
/// takes the next free handle away from the state that follows it, and counts
/// toward the region's cap for the life of the region, which is the observable
/// the review names: at the cap every `llListen` and `osListenRegex` in the
/// region answers -1.
///
/// The handles are the witness and not the session's count. The drive loop
/// zeroes `active_listens` at both ends whatever the manager holds, so
/// `listens` reads the same under either implementation; the probe's handle is
/// the first reading that moves. A manager that released nothing answers
/// `d=4` and `e=4` here, one handle past the three the setup left, and the
/// region spends one of its 1000 for every such end forever.
#[test]
fn a_reset_and_a_state_change_drop_what_the_fresh_state_does_not_rearm() {
    let mut run = Run::start(RENEW_SCRIPT, 0x0245_000A);
    run.pump();
    assert_eq!(
        run.said,
        vec!["a=1".to_string(), "b=2".to_string()],
        "the setup did not arm two registrations from 1: {:?}",
        run.said
    );
    assert_eq!(
        run.state().listens,
        2,
        "the start armed neither registration"
    );

    // A third registration the fresh state does not repeat, held inside the
    // same state as the other two.
    run.step_to(1_000);
    run.drive("d:extra");
    run.pump();
    assert_eq!(
        run.said[2], "c=3",
        "the extra registration did not take the next free handle: {:?}",
        run.said
    );

    // The reset. The fresh state re-arms `a` and `b`, which the reuse branch
    // would hand back at 1 and 2 whether or not `c` left, so the probe below is
    // what reads the release: `c` is gone and the probe takes 3.
    run.drive("d:reset");
    run.pump();
    assert_eq!(
        run.said[3..5],
        vec!["a=1".to_string(), "b=2".to_string()],
        "the reset did not renumber the fresh state's own two: {:?}",
        run.said
    );
    run.drive("d:probe");
    run.pump();
    assert_eq!(
        run.said[5], "d=3",
        "the reset left a registration the fresh state does not rearm: {:?}",
        run.said
    );

    // The state change, into a state whose one registration differs from all
    // three the reset left. With the release the item holds nothing when it
    // runs, so `e` is 1; without it the item holds `a`, `b` and `c` and `e` is
    // the fourth handle.
    run.drive("d:change");
    run.pump();
    assert_eq!(
        run.said[6], "e=1",
        "the state change left the departing state's registrations: {:?}",
        run.said
    );
    assert_eq!(
        run.said.len(),
        7,
        "the run said more than the seven listens: {:?}",
        run.said
    );
}

// ── The posted half of the queue clear ──────────────────────────────────────
//
// The recording's globals-reset section posts its two touches behind the busy
// handler's sleep and the reset drops both, but those ride the minimum event
// delay's window. The pin keeps one `EventQueue` per script and its `Reset`
// signals every `PostedEvent` in that one queue and clears it whatever its
// kind (`RuntimeState.cs` 60, 420-423), the queue-full log naming DATASERVER
// and TOUCH_START together as kinds of it (`PhloxExecutionScheduler.cs` 1981)
// and `Dataserver.cs` 255 posting a dataserver answer through the same
// `PostObjectEvent` path as every other kind. No recording drives a reset with
// a timer, listen, remote-data, object or dataserver event queued — the
// recording's own `timers dropped 0` is the one place it speaks to the posted
// queue and it says nothing left there — so this test drives that half through
// the production path the section uses: a listen posted behind the same sleep
// leaves with the clear under its own ran code and never runs, the window's
// touch leaves with it too, and the window still drains first.

/// A listen posted behind a busy handler's sleep leaves with the reset that
/// wakes it as `LISTEN dropped`, and the window's touch leaves ahead of it.
#[test]
fn a_reset_drops_the_posted_listen_queued_behind_the_sleep() {
    let mut run = Run::start(&script("globals-reset"), 0x0245_000a);
    run.pump();

    // The busy handler says it is busy and sleeps 1 s into the reset, exactly
    // as the recording's section drives it.
    run.drive("d:go");
    run.pump();
    let state = run.pump();
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the busy handler did not sleep, so nothing can queue behind it"
    );

    // A touch and a listen post behind the sleep: the first rides the window,
    // the second the posted queue, and neither is delivered while the handler
    // sleeps. The script's listener answers neither word, so a delivery would
    // say nothing and the trace is the only place the difference shows.
    run.touch();
    run.drive("d:queued");
    let state = run.pump();
    let queued: Vec<&str> = run.held().iter().map(event_name).collect();
    assert_eq!(
        queued,
        vec!["TOUCH_START"],
        "the touch did not queue in the window behind the sleep"
    );
    assert_eq!(
        state.queue,
        vec!["LISTEN"],
        "the listen did not queue in the posted queue behind the sleep"
    );

    // The 1 s sleep wakes into the reset, which clears both queues.
    run.step_to(1000);
    run.pump();
    let state = run.pump();

    assert!(
        run.events.contains(&"LISTEN dropped".to_string()),
        "the posted listen did not leave with the clear as a dropped completion: {:?}",
        run.events
    );
    // Nothing in this run delivers a listen, so a `LISTEN ran` would be the
    // posted one arriving instead of leaving with the clear.
    assert!(
        !run.events.iter().any(|event| event == "LISTEN ran"),
        "the posted listen ran instead of being dropped: {:?}",
        run.events
    );
    let touch_at = run.events.iter().position(|e| e == "TOUCH_START dropped");
    let listen_at = run.events.iter().position(|e| e == "LISTEN dropped");
    assert!(
        matches!(touch_at, Some(t) if matches!(listen_at, Some(l) if t < l)),
        "the clear did not drain the window ahead of the posted queue, or the \
         touch did not leave with it: {:?}",
        run.events
    );
    assert!(
        state.queue.is_empty(),
        "the posted queue still holds {:?} after the clear",
        state.queue
    );
}

/// The script for the reset's timer half: `default` arms nothing, so a reset's
/// fresh `state_entry` leaves the timer alone and the read-back sees what the
/// reset did rather than what the new state armed. A drive word arms one.
///
/// The drive rides `post_listen`, the same injection the recording's harness
/// runs, and the script registers no listen of its own, so `SessionState`'s
/// `listens` reads 0 throughout and nothing below is about a listen. The
/// reset's listen release is another test's subject in this file, and a script
/// that armed one here would put that reading back before the read-back rather
/// than leaving it clear.
const TIMER_SCRIPT: &str = r#"
default {
    state_entry() {
        llSay(0, "entry idle");
    }
    listen(integer channel, string name, key id, string message) {
        if (message == "arm") {
            llSetTimerEvent(0.25);
            llSay(0, "armed");
        } else if (message == "d:reset") {
            llResetScript();
        }
    }
    timer() {
        llSay(0, "tick");
    }
}
"#;

/// FIX — the reset clears an armed timer, and the clearing is observable in all
/// four of the session's timer readings. The pin's `Reset` (`RuntimeState.cs`
/// 410-438) puts `NextWakeup` back to 0 (425), `TimerLastScheduledOn` to 0
/// (427) and `TimerInterval` to 0 (428) and clears `ActiveListens` (437), and
/// `ResetNow` (`PhloxExecutionScheduler.cs` 841-849) calls
/// `UnregisterFromNotifications` (3247-3271), which removes the item's timer
/// handle and deletes its sleep-heap entry (3258-3262). Ferroan's
/// `apply_reset` (`crates/ferroan-scripting/src/thread.rs` 2118-2165) does the
/// two halves separately: `host.forget` takes the session off the heap at 2125
/// and `held.timer = TimerState::default()` clears the state at 2126, and
/// `SessionState` reads the state back at 5877-5892 — `interval_ms` from
/// `held.timer.interval_ms` (5880), `handles` from `held.timer.armed` (5881),
/// `armed_at` (5882) and `wake` from the heap (5883).
///
/// The second half is the one no other test in this file reaches. The
/// recording's four scripts arm a timer only in the `timer` section, which
/// changes state and never resets, and the bound scripts arm listens and not
/// timers, so `held.timer` is always default by the time any of them resets and
/// deleting line 2126 leaves every one of them green. This test arms on a drive
/// word and resets from there, so the three state readings — interval, handle
/// count and the arm's clock reading — all have to come back empty.
#[test]
fn a_reset_clears_an_armed_timer() {
    let mut run = Run::start(TIMER_SCRIPT, 0x0245_000b);

    // A fresh script arms nothing: the pin's fresh `RuntimeState` holds
    // `TimerInterval = 0` and no timer handle.
    let fresh = run.pump();
    assert_eq!(fresh.interval_ms, 0, "a fresh script armed a timer");
    assert_eq!(fresh.handles, 0, "a fresh script holds a timer handle");
    assert!(
        fresh.armed_at.is_none(),
        "a fresh script carries an arm's clock reading"
    );

    // A drive word arms one at 250 ms, and the arm is observable in all four.
    run.drive("arm");
    let armed = run.pump();
    assert_eq!(
        armed.interval_ms, 250,
        "the armed timer's interval is not the 0.25 s the script asked for"
    );
    assert_eq!(armed.handles, 1, "the armed timer holds no handle");
    assert!(
        armed.armed_at.is_some(),
        "the armed timer carries no clock reading"
    );
    assert!(
        armed.wake.is_some(),
        "the armed timer put no wake on the sleep heap"
    );
    assert!(
        run.said.iter().any(|said| said == "armed"),
        "the arm never ran, so nothing below is about a timer: {:?}",
        run.said
    );

    // The reset clears all four. The interval, the handle and the arm's reading
    // are the state half at thread.rs 2126 and are what a stale `held.timer`
    // would leave behind; the wake is the heap half at 2125.
    run.drive("d:reset");
    let after = run.pump();
    assert_eq!(
        after.interval_ms, 0,
        "the reset left the timer interval at {} ms",
        after.interval_ms
    );
    assert_eq!(
        after.handles, 0,
        "the reset left the timer handle registered"
    );
    assert!(
        after.armed_at.is_none(),
        "the reset left the arm's clock reading at {:?}",
        after.armed_at
    );
    assert!(
        after.wake.is_none(),
        "the reset left a wake on the sleep heap at {:?}",
        after.wake
    );
}

/// The document start's storm script: the imported state's `changed`
/// resets, and the fresh default state's `state_entry` says and resets. The
/// document start's first drive runs `changed(CHANGED_REGION_START)` and
/// nothing else — the pin's reader posts the start event only when
/// `m_Running` (`XMRInstCtor.cs` 393-422) and the import posts no
/// `state_entry` — so the `changed` handler is the one the first drive's
/// reset rides, and the `state_entry` keeps the loop the throttle counts
/// running past the first drive, as the recording's storm script does on
/// the ordinary start.
const DOCUMENT_STORM_SCRIPT: &str = r#"
default {
    state_entry() {
        llSay(0, "entry");
        llResetScript();
    }
    changed(integer n) {
        llResetScript();
    }
}
"#;

/// The document start's timer script: the imported state's `changed` arms a
/// timer and resets in the same handler, so the first drive reports the
/// reset and the timer request together — the pair the review's FIX names,
/// the reset stop leaving `timer_requested` recorded.
const DOCUMENT_TIMER_SCRIPT: &str = r#"
default {
    state_entry() {
        llSay(0, "entry");
    }
    changed(integer n) {
        llSetTimerEvent(0.25);
        llResetScript();
    }
    timer() {
        llSay(0, "tick");
    }
}
"#;

/// The minimal document the pin's reader would accept and place: the
/// default state, running, no variables. The gates `plan_document` reads
/// are the root, the `Engine` attribute, the single `<ScriptState>` and
/// its `<Variables>` child (`XMRInstCtor.cs` 617-626, 802-808); the UUID
/// and Asset attributes ride as the pin's writer puts them and gate
/// nothing.
const DOCUMENT: &[u8] = b"<State Engine=\"XEngine\" UUID=\"00000000-0000-0000-0000-000000000245\" Asset=\"00000000-0000-0000-0000-000000000246\">\n\
<ScriptState>\n\
<State>default</State>\n\
<Running>true</Running>\n\
<Variables>\n\
</Variables>\n\
</ScriptState>\n\
</State>\n";

/// FIX (the 2026-12-16 review) — a reset inside the document start's own
/// first drive runs `ResetNow`'s scheduler half. The document arm is the
/// start path Q247's imported-state open landed on, and before the fix it
/// was the one start with no `state.reset` branch: the shim ran the
/// engine half inside the drive and reported it, but `apply_reset` — the
/// throttle count, the run queue or the throttle's sleep for the fresh
/// `state_entry` — never ran for that drive, and `schedule_held` took the
/// session instead. The pin's `ResetNow`
/// (`PhloxExecutionScheduler.cs` 841-902) counts the reset in
/// `OnScriptReset`'s `ThrottleScriptResets` (`LSLSystemAPI.cs` 691-697,
/// 867-890) wherever the reset ran and re-queues the script for its fresh
/// `state_entry`; skipping the count here leaves the document start's
/// first reset uncounted, so the throttle sleeps one reset later than the
/// pin: this script's storm says five entries and trips the throttle on
/// the sixth reset, and the uncounted-first-reset shape says six. The
/// drain converges either way — the observable is the count.
#[test]
fn a_reset_in_the_document_start_first_drive_counts_and_requeues_like_resetnow() {
    let (mut run, start) = Run::start_document(DOCUMENT_STORM_SCRIPT, DOCUMENT, 0x0245_000c);
    // The document read to a plan and the first drive ran the imported
    // state's changed(), which reset: the report carries the shim's reset
    // flag, so what follows is the document arm's own branch and not the
    // fresh-start fallback.
    assert!(
        start.plan.is_some(),
        "the document was refused, so the fresh start ran and this proves nothing"
    );
    assert!(
        start.failure.is_none(),
        "the document's refusal is not none: {:?}",
        start.failure
    );
    assert!(
        start.start.reset,
        "the document start's first drive did not report a reset"
    );

    let state = run.pump();
    assert_eq!(
        run.said_count("entry"),
        5,
        "the first drive's reset was not counted, so the throttle slept one reset late"
    );
    assert_eq!(
        state.reset_sleeps, 1,
        "the sixth reset in the frozen second did not sleep"
    );
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the throttled script is awake"
    );
    assert_eq!(
        state.wake.expect("the throttled script has no wake") - state.now,
        5000,
        "the throttle's sleep is not the pin's 5 s"
    );
    assert_eq!(run.warned, 1, "the throttled reset did not warn once");
}

/// FIX (the 2026-12-16 review) — a reset drive does not keep the timer
/// request the reset clears. The document start's first drive arms a timer
/// and resets in the same handler; the reset stop reports the reset but
/// leaves `timer_requested` recorded (`executor.cpp`), so the request is
/// applied above the branch and must not survive it. The pin's `Reset`
/// (`RuntimeState.cs` 410-438) zeroes `NextWakeup` (425),
/// `TimerLastScheduledOn` (427) and `TimerInterval` (428), and
/// `UnregisterFromNotifications` (`PhloxExecutionScheduler.cs`
/// 3247-3271) takes the timer handle and its sleep-heap entry with it;
/// `apply_reset` does the two halves the same way — `host.forget` off the
/// heap, `TimerState::default()` over the state — and all four readings
/// come back empty. The un-fixed shape arms the timer in
/// `apply_timer_request` and leaves it: `schedule_held` neither clears it
/// nor reports a sleep for it, and a settled session keeps its armed wake,
/// so the interval, the handle, the arm's reading and the heap entry all
/// survive the reset. The fresh `state_entry` running proves the session
/// went to the run queue, the scheduler half's re-queue, and not to a
/// slice-cap delay.
#[test]
fn the_document_start_reset_clears_the_timer_the_same_drive_armed() {
    let (mut run, start) = Run::start_document(DOCUMENT_TIMER_SCRIPT, DOCUMENT, 0x0245_000d);
    assert!(
        start.plan.is_some(),
        "the document was refused, so the fresh start ran and this proves nothing"
    );
    assert!(
        start.failure.is_none(),
        "the document's refusal is not none: {:?}",
        start.failure
    );
    assert!(
        start.start.reset,
        "the document start's first drive did not report a reset"
    );
    assert_eq!(
        start.start.timer_request,
        Some(0.25),
        "the first drive did not report the timer request the reset stop leaves recorded"
    );

    let state = run.pump();
    assert_eq!(
        run.said_count("entry"),
        1,
        "the fresh state_entry did not run after the reset re-queued the session: {:?}",
        run.said
    );
    assert_eq!(
        state.interval_ms, 0,
        "the reset left the timer interval at {} ms",
        state.interval_ms
    );
    assert_eq!(
        state.handles, 0,
        "the reset left the timer handle registered"
    );
    assert!(
        state.armed_at.is_none(),
        "the reset left the arm's clock reading at {:?}",
        state.armed_at
    );
    assert!(
        state.wake.is_none(),
        "the reset left a wake on the sleep heap at {:?}",
        state.wake
    );
    assert!(
        !run.said.iter().any(|said| said == "tick"),
        "the cleared timer fired: {:?}",
        run.said
    );
}
