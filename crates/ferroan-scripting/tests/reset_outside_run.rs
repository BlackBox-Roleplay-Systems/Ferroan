// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q850 (P4.G12.12a0) A held script reset from outside a drive: the recording's
//! run on Ferroan, the row's pass rule.
//!
//! `fixtures/script-oracle/reset-outside.txt` is the SchedulerHarness recording:
//! a real Phlox engine at the pin raised the **queued** reset route — the one a
//! viewer's reset packet reaches, `PhloxEngine.ResetScript` (2407-2411) into
//! `PhloxExecutionScheduler.ResetScript` (785-790), applied by the next `DoWork`
//! pass through `ProcessResets` (3019-3031) and `ResetNow` (841-902) — five times,
//! on a script waiting, on one with a full event queue, on one asleep in the middle
//! of a handler, on one with a running timer and an open listen, and on one its
//! owner stopped. `reset.txt` (P4.19g) recorded the reset a script calls on
//! itself; this recording is the other route, and the two share `ResetNow`.
//!
//! This test runs the same two scripts from `reset-outside.lsl` on the script
//! thread's bound engine under the same stimuli and the same frozen clock, raises
//! [`ScriptThread::region_reset`] — Ferroan's queued route, the command that
//! reaches the script thread between two drives — and compares every recorded line
//! the replay can reach with the live read-backs and the notes the drives handed
//! over. The lines it cannot reach are named and counted by
//! [`unreached`], each with the row that will reach it.
//!
//! The mutation the row names — a reset that skips the engine's half — is red
//! here: [`the_engine_half_is_what_a_skipped_reset_loses`] drives the observables
//! the engine's half produces and the door's own answer, and a `region_reset`
//! that ran only the scheduler's half would leave the global at 42, the state at
//! the one that changed and no fresh `state_entry` run over either.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, EngineLayout, ListenLimits, ListenManager, RegionEvent,
    RegionNote, RegionSink, RegionStart, RunState, SceneAnswer, SceneBridge, SceneCall, SceneOwner,
    SceneValue, ScriptThread, SessionState, StartRouting, scene_ids::SCENE_LISTEN,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const RECORDING: &str = include_str!("../../../fixtures/script-oracle/reset-outside.txt");
const LSL: &str = include_str!("../../../fixtures/script-oracle/reset-outside.lsl");

/// The frozen clock's reading a section starts at, as `reset_run.rs` picks it:
/// nonzero, so an offset proves itself.
const T0: u64 = 5_000;

/// The driving channel the recording's chat lines ride (every script listens on
/// 7) and the sender the harness's `Drive` uses.
const CHANNEL: i32 = 7;
const DRIVER: &[u8] = b"tester";
const DRIVER_KEY: [u8; 16] = [0x74; 16];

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

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The two scripts behind the `// == <name> ==` marker lines, in order.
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

/// One recorded section: its name and every line it holds, in the recorded order.
#[derive(Debug)]
struct Section {
    name: String,
    lines: Vec<String>,
}

/// The recorded run: its header and its five sections.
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

    /// The recorded lines this replay reaches, in order — the comparison a
    /// section is held to.
    fn reached(&self, name: &str) -> Vec<String> {
        self.section(name)
            .iter()
            .filter(|line| unreached(name, line).is_none())
            .cloned()
            .collect()
    }
}

/// The recorded lines this replay does not reach, and the reason each one is out
/// of reach. Every line of the recording that is not named here is compared, so
/// the gap is a list with a row behind each entry and not a silent omission.
///
/// * `start-param` — the pin's `RuntimeState.StartParameter`, which
///   `RuntimeState.Reset` zeroes (438) and the rez alone sets
///   (`PhloxExecutionScheduler.cs` 368). Ferroan carries the rez's start
///   parameter on the session record for `on_rez`'s argument only
///   (`executor.cpp` 15836, 13798) and `region_start` passes 0; the readable the
///   pin has is `llGetStartParameter`, which is Q508's row and is not bound here.
///   The instance a reset forks therefore keeps what the session record keeps,
///   and nothing reads it: the divergence the pin's 438 closes is recorded in
///   `docs/found/Q850.md` for Q508 rather than papered over here.
/// * `after runstate Running` — the stopped section's after-reading. The pin's
///   `RuntimeState.Reset` puts `RunState` to `Running` (413) and `ResetNow`'s
///   `wasStopped` arm never puts it back, because a stopped script is not run
///   queued (892); Ferroan's [`RunState`] is the two-state read of a session the
///   thread holds and drives, and has no `Running`. The other four sections read
///   `runstate Waiting` after their reset, which this replay does reach.
/// * `after queued 1` — the same section, the same reason: the pin's `queued` is
///   its script's own `EventQueue`, and the one thing waiting on it after a
///   stopped script's reset is the fresh `state_entry` it queues at 884.
///   Ferroan's `queued` is the region's posted window, which `apply_reset`
///   empties (`clear_session_queues`) and which a state entry never enters, so
///   it reads 0 where the pin reads 1. The other four sections' queues hold
///   posted events on both sides and match.
/// * `general-enable` / `enabled` — the pin's owner-stopped flags
///   (`RuntimeState.GeneralEnable`, 112, and `Enabled`, 347-353), the state
///   `PhloxExecutionScheduler`'s fresh-start arm sets when the item's Running
///   flag is off (395-405). Ferroan has neither flag; its held-but-not-running
///   session is a start the region holds paused, and the running flag the pin's
///   `wasStopped` arm reads belongs to the script lifecycle, Q799.
/// * `queued-on-own-queue` / `run-queue` — the stopped section's two lines about
///   where the fresh `state_entry` waits. The pin queues it on the script's own
///   `EventQueue` (884) and leaves the script off the run queue (892); Ferroan's
///   readouts are the region's posted window and the sleep heap, and a held
///   paused session is driven by neither, so the pending `state_entry` has no
///   readout until Q799 gives the lifecycle one.
fn unreached(section: &str, line: &str) -> Option<&'static str> {
    // The field a reading names. The four `before`/`after` labelled lines carry
    // their label first; the stopped section's four own lines carry the field
    // first, so the two labels are dropped from the tokens either way.
    let mut tokens = line
        .split(' ')
        .filter(|token| !matches!(*token, "before" | "after"));
    let field = tokens.next()?;
    // Two gaps are the stopped section's after-reading alone: the pin reads its
    // run state as `Running` there (413, never put back) and its queue as the
    // one entry the fresh `state_entry` waits on (884). The other four sections
    // read both fields after their reset in a form this replay reaches.
    if section == "stopped" && line.starts_with("after ") && matches!(field, "runstate" | "queued")
    {
        return Some("Q799");
    }
    match field {
        "start-param" => Some("Q508"),
        "general-enable" | "enabled" | "queued-on-own-queue" | "run-queue" => Some("Q799"),
        _ => None,
    }
}

/// One frame call the engine half reached on the bridge, recorded by
/// [`ListenBridge`] as it lands: a release with the manager's count as it
/// found the item and left it, or a permission end with the call's owner and
/// item. The shim's own listen count cannot witness either — it reads 0
/// through a release whether or not the reset reached the bridge — so Q850's
/// review FIX reads the manager and this record instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BridgeCall {
    Release {
        item: Option<Uuid>,
        found: usize,
        left: usize,
    },
    End {
        owner: SceneOwner,
        item: Option<Uuid>,
    },
}

/// The scene-call bridge the recording's scripts' `llListen` rides (Q366), as
/// `reset_run.rs`'s: a real [`ListenManager`], so the session's `active_listens`
/// rides the path the frame's own handlers take and not a stand-in's. Every
/// frame call the reset reaches is recorded as it lands (Q850's review FIX):
/// the releases carry the count the manager held as found and left — one item
/// per run, so the whole-manager count is the item's — and the permission ends
/// carry the owner and item the call arrived with.
struct ListenBridge {
    listens: Mutex<ListenManager>,
    calls: Mutex<Vec<BridgeCall>>,
}

impl ListenBridge {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            listens: Mutex::new(ListenManager::new(ListenLimits::default())),
            calls: Mutex::new(Vec::new()),
        })
    }

    /// The registrations the manager holds — the frame's side of a reset,
    /// which the shim's `active_listens` zeroes through the release whether
    /// or not the reset reached the bridge.
    fn listen_count(&self) -> usize {
        self.listens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .listen_count()
    }

    fn calls(&self) -> Vec<BridgeCall> {
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl SceneBridge for ListenBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        let mut listens = self
            .listens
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

    /// The release the reset makes at a script end the pin releases on (Q366's
    /// review FIX), over the manager this bridge answers `llListen` from, and
    /// recorded as it lands with the count it found and left (Q850's review
    /// FIX).
    fn release_listens(&self, item: Option<Uuid>, forget: bool) {
        let mut listens = self
            .listens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let found = listens.listen_count();
        match item {
            Some(item) if forget => listens.forget(item),
            Some(item) => listens.remove_all(item),
            None => {}
        }
        let left = listens.listen_count();
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(BridgeCall::Release { item, found, left });
    }

    /// The permission end the reset reaches beside the release (Q850's review
    /// FIX), recorded with the owner and item the call carries. The trait's
    /// default is the no-op a reset without the drive's context answers — this
    /// override stands in for the frame's own end call, and the record is what
    /// tells the two apart.
    fn end_permissions(&self, owner: SceneOwner, item: Option<Uuid>) {
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(BridgeCall::End { owner, item });
    }
}

/// One section's run: the thread, its sink, and the collected says, event
/// completions and throttle warnings. The shape is `reset_run.rs`'s, and for the
/// same reason: one drain's return is not a synchronization point, so the notes
/// are collected by a bounded pump-and-drain wait.
struct Run {
    thread: ScriptThread,
    /// The bridge the thread answers scene calls through, held so the witness
    /// reads the frame's side of a reset: the manager's registrations and the
    /// calls the reset reached on the bridge (Q850's review FIX).
    bridge: Arc<ListenBridge>,
    notes: Receiver<RegionNote>,
    item: Uuid,
    now: u64,
    said: Vec<String>,
    events: Vec<String>,
    warned: usize,
}

impl Run {
    /// The section's start: the frozen clock at [`T0`] and the script rezzed and
    /// run, as the harness does with the item's Running flag ticked.
    fn start(source: &str, tag: u128) -> Run {
        Run::start_with(source, tag, true)
    }

    /// The start with the item's Running flag as given. `false` is the owner
    /// stopped: Ferroan holds the session paused and drives nothing, which is the
    /// observable the pin's fresh-start arm reaches for an unticked checkbox
    /// (`PhloxExecutionScheduler.cs` 395-405) — the flag itself is Q799's.
    fn start_with(source: &str, tag: u128, run: bool) -> Run {
        let thread = ScriptThread::start().unwrap();
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let item = Uuid::from_u128(tag);
        let asset = Uuid::from_u128(tag.wrapping_add(0x0850_0000));
        thread.set_region_clock(Some(T0)).unwrap();
        let bridge = ListenBridge::new();
        let dyn_bridge: Arc<dyn SceneBridge> = bridge.clone();
        thread.set_scene_bridge(dyn_bridge).unwrap();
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
            bridge,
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

    /// One chat line on the driving channel, as the harness's `Drive` says it.
    fn drive(&self, message: &str) {
        self.thread
            .post_listen(self.item, CHANNEL, DRIVER, DRIVER_KEY, message.as_bytes())
            .unwrap();
    }

    /// One `touch_start` post, as the harness's `PostEvent` posts it.
    fn touch(&self) {
        self.thread
            .region_post(self.item, RegionEvent::TouchStart)
            .unwrap();
    }

    /// The reset from outside a drive (Q850): [`ScriptThread::region_reset`], the
    /// queued route, and the pin's `ResetNow` bool as the answer — `true` when
    /// the thread held the session and reset it.
    fn reset(&mut self) -> bool {
        let reset = self.thread.region_reset(self.item).unwrap();
        self.settle();
        reset
    }

    /// The pump: settle the scheduler at the current reading and read the state.
    fn pump(&mut self) -> SessionState {
        self.settle();
        self.state()
    }

    /// The bounded wait: pump-and-drain rounds until two consecutive rounds are
    /// quiet, under a deadline whose failure carries the partial `said` and
    /// `events`.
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

    /// The report the thread keeps for the session —
    /// [`ScriptThread::region_state`], the lifetime readout — which is what an
    /// outside reset replaces (Q850). `state` above is the session's live
    /// readout and does not carry the hold's pause; this one does.
    fn report(&self) -> RegionStart {
        self.thread
            .region_state(self.item)
            .unwrap()
            .expect("the session is held")
    }

    /// The events the session's window holds, front first.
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

    /// How many `state_entry` handlers have run, as the recording's `entries`
    /// counts the tap's `STATE_ENTRY ran` lines.
    fn entries(&self) -> usize {
        self.events
            .iter()
            .filter(|event| *event == "STATE_ENTRY ran")
            .count()
    }

    /// The next wake against the frozen clock, 0 when the session holds none —
    /// the recording's `wake`, whose unsigned difference the C# guards the same
    /// way (`RuntimeState.NextWakeup` is 0 after a reset).
    fn wake(&self) -> u64 {
        let state = self.state();
        state.wake.map_or(0, |wake| wake.saturating_sub(state.now))
    }
}

/// The run's readings as the recording spells them, under one label: the eight
/// lines [`ResetOutsideRead`] writes on the C# side, minus `start-param`, the one
/// [`unreached`] names. `omit` drops further fields of one reading — the stopped
/// section's after-reading, whose run state and queue the pin reads in a form
/// this replay has no counterpart for.
fn readings(run: &Run, label: &str, omit: &[&str]) -> Vec<String> {
    let state = run.state();
    let every: [(&str, String); 7] = [
        (
            "runstate",
            format!("{label} runstate {}", state.runstate.name()),
        ),
        ("queued", format!("{label} queued {}", run.held().len())),
        ("timers", format!("{label} timers {}", state.handles)),
        (
            "timer-interval",
            format!("{label} timer-interval {}", state.interval_ms),
        ),
        ("listens", format!("{label} listens {}", state.listens)),
        ("entries", format!("{label} entries {}", run.entries())),
        ("wake", format!("{label} wake {}", run.wake())),
    ];
    every
        .into_iter()
        .filter(|(field, _)| !omit.contains(field))
        .map(|(_, line)| line)
        .collect()
}

/// The event trace and the says, in order, as every section ends with — a run of
/// one identical event collapsed to `<event> x<n>`, the recording's own rule, so
/// the sixty-four cleared touches are one fact and not sixty-four lines.
fn trace_and_says(run: &Run) -> Vec<String> {
    let events: Vec<String> = run
        .events
        .iter()
        .map(|event| format!("event {event}"))
        .collect();
    let mut lines: Vec<String> = Vec::new();
    let mut index = 0;
    while index < events.len() {
        let mut run_length = 1;
        while index + run_length < events.len() && events[index + run_length] == events[index] {
            run_length += 1;
        }
        lines.push(if run_length == 1 {
            events[index].clone()
        } else {
            format!("{} x{run_length}", events[index])
        });
        index += run_length;
    }
    for said in &run.said {
        lines.push(format!("said {said}"));
    }
    lines
}

/// The recording is the pin's Phlox run of the two LSL scripts: the header ties
/// the run to the reference record, each script this run drives hashes to its
/// recorded line, and the five section names are the row's.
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
        [
            "idle",
            "full-queue",
            "mid-handler",
            "timer-listen",
            "stopped"
        ]
    );
}

/// Every line the recording holds is either compared or named by
/// [`unreached`], and each named reason is a row this item defers to. A new line
/// kind in the recording therefore fails here instead of going uncompared.
#[test]
fn every_recorded_line_is_compared_or_named() {
    let rec = Recording::parse();
    let mut named: Vec<&str> = Vec::new();
    let mut compared = 0;
    for section in &rec.sections {
        for line in &section.lines {
            match unreached(&section.name, line) {
                Some(reason) => named.push(reason),
                None => compared += 1,
            }
        }
    }
    assert!(
        compared > 100,
        "only {compared} recorded lines are compared; the replay lost its reach"
    );
    // The gap list is exact, not a floor: a line that stops being unreachable
    // fails here until a section compares it, and a line that becomes
    // unreachable without a name fails here too.
    named.sort_unstable();
    let mut reasons: Vec<&str> = Vec::new();
    for reason in named.iter().copied() {
        if reasons.last().is_none_or(|last| *last != reason) {
            reasons.push(reason);
        }
    }
    assert_eq!(
        reasons,
        ["Q508", "Q799"],
        "the recording's unreachable lines carry reasons [`unreached`] does not name"
    );
    // Ten `start-param` lines — two in each of the five sections — and eight the
    // stopped section's alone: the two enabled flags before and after, the
    // run state its reset leaves at `Running`, and the two lines about where the
    // fresh `state_entry` waits.
    let q508 = named.iter().filter(|reason| **reason == "Q508").count();
    let q799 = named.len() - q508;
    assert_eq!(
        (q508, q799),
        (10, 8),
        "the gap counts moved: {q508} lines for Q508, {q799} for Q799"
    );
}

/// A script waiting (the recording's `idle`): a global set to 42 in a state that
/// is not the default one, and nothing queued, sleeping or armed. The reset from
/// outside puts the globals back, brings the state back to the default one and
/// runs its fresh `state_entry`, which re-arms the listen the state that left
/// released — so `listens` reads 0 before and 1 after, and the trace ends with
/// the `state_exit` the reset dropped and the two `state_entry` completions the
/// state change and the reset each posted.
#[test]
fn the_idle_section_matches_the_recording() {
    let rec = Recording::parse();
    let recorded = rec.reached("idle");
    let mut run = Run::start(&script("busy"), 0x0850_0001);

    let state = run.pump();
    assert_eq!(
        state.runstate,
        RunState::Waiting,
        "the idle script never settled after its start"
    );
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("entry g 0"),
        "the start did not say the default global"
    );

    run.drive("d:set");
    run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("set 42"),
        "the global was never set"
    );
    run.drive("d:state");
    let state = run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("other g 42"),
        "the state change never ran the state it changed to"
    );
    assert_eq!(
        state.runstate,
        RunState::Waiting,
        "the state that changed never settled"
    );

    let mut observed = vec!["route queued".to_owned()];
    observed.extend(readings(&run, "before", &[]));

    assert!(
        run.reset(),
        "the door answered false for a session the thread holds"
    );

    // The other direction of the read [`the_stopped_section_matches_the_recording`]
    // takes: a session the region runs holds no pause, and the report the reset
    // stores says so rather than keeping one it never had.
    assert!(
        !run.report().paused,
        "a running session's held report reads paused after its reset"
    );

    observed.extend(readings(&run, "after", &[]));
    observed.push(format!("reset-sleeps {}", run.state().reset_sleeps));
    observed.extend(trace_and_says(&run));

    assert_eq!(
        run.said.last().map(String::as_str),
        Some("entry g 0"),
        "the reset did not run the default state's fresh state_entry"
    );
    assert_eq!(
        observed, recorded,
        "section idle does not match the recording"
    );
}

/// A full event queue (the recording's `full-queue`): 64 `touch_start` posts —
/// the pin's `MAX_EVENT_QUEUE_DEPTH` of 64 (`PhloxExecutionScheduler.cs` 75
/// defines it, 1828 compares against it), which is also
/// [`ferroan_scripting::events::EVENT_RETAIN`]'s floor and the ordinary post's
/// own gate — waiting behind a handler that sleeps. The
/// reset empties the window with all 64 as dropped completions, runs none of
/// them, and does not wake the handler whose frame it destroyed.
#[test]
fn the_full_queue_section_matches_the_recording() {
    let rec = Recording::parse();
    let recorded = rec.reached("full-queue");
    let mut run = Run::start(&script("busy"), 0x0850_0002);

    run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("entry g 0"),
        "the queued script never started"
    );
    run.drive("d:set");
    run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("set 42"),
        "the global was never set"
    );
    run.drive("d:busy");
    let state = run.pump();
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the busy handler never slept"
    );
    assert_eq!(
        run.wake(),
        30_000,
        "the sleeping handler's wake is {} ms, not 30000",
        run.wake()
    );

    for _ in 0..64 {
        run.touch();
    }
    let queued = run.held().len();
    assert_eq!(
        queued, 64,
        "the window holds {queued} events, not the cap's 64"
    );

    let mut observed = vec!["route queued".to_owned()];
    observed.extend(readings(&run, "before", &[]));

    assert!(run.reset(), "the door answered false for a held session");

    observed.push(format!("cleared {queued}"));
    observed.extend(readings(&run, "after", &[]));
    observed.push(format!("reset-sleeps {}", run.state().reset_sleeps));
    observed.extend(trace_and_says(&run));

    assert_eq!(
        run.said_count("touched"),
        0,
        "a queued touch ran after the reset"
    );
    assert_eq!(
        run.said_count("awake"),
        0,
        "the sleeping handler woke after the reset"
    );
    assert_eq!(
        observed, recorded,
        "section full-queue does not match the recording"
    );
}

/// A session asleep in the middle of a handler (the recording's `mid-handler`):
/// the reset destroys the frame the handler was called in, which is what
/// `RuntimeState.Reset`'s `RunningEvent = null` (429) and `NextWakeup = 0` do,
/// and what `ResetNow` 896-899 then does with the script — it is not Sleeping
/// any more, so it goes to the run queue and not to the sleep heap. The clock
/// does not move for the wake, so the fresh `state_entry` running at all is the
/// proof the sleep was cancelled: `wake` reads 30000 before and 0 after, and
/// `awake` is never said.
#[test]
fn the_mid_handler_section_matches_the_recording() {
    let rec = Recording::parse();
    let recorded = rec.reached("mid-handler");
    let mut run = Run::start(&script("busy"), 0x0850_0003);

    run.pump();
    run.drive("d:set");
    run.pump();
    run.drive("d:busy");
    let state = run.pump();
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the busy handler never slept"
    );
    assert_eq!(
        run.wake(),
        30_000,
        "the sleeping handler's wake is {} ms, not 30000",
        run.wake()
    );
    assert!(
        run.held().is_empty(),
        "the mid-handler session had {} events waiting on it",
        run.held().len()
    );

    let mut observed = vec!["route queued".to_owned()];
    observed.extend(readings(&run, "before", &[]));

    assert!(run.reset(), "the door answered false for a held session");

    observed.extend(readings(&run, "after", &[]));
    observed.push(format!("reset-sleeps {}", run.state().reset_sleeps));
    observed.extend(trace_and_says(&run));

    assert_eq!(
        run.said_count("awake"),
        0,
        "the handler the reset destroyed woke anyway"
    );
    assert_eq!(
        observed, recorded,
        "section mid-handler does not match the recording"
    );
}

/// A running timer and an open listen (the recording's `timer-listen`). The
/// timer is armed in a state the default one does not have, so after the reset
/// the reading is the timer's absence and not a fresh arm:
/// `UnregisterFromNotifications` (849) takes the handle off the heap and
/// `RuntimeState.Reset` zeroes `TimerInterval` (428). One 250 ms step of the
/// hand-moved clock is exactly one 0.2 s tick before the reset, and a further
/// 1000 ms with a pump after it is no tick at all.
#[test]
fn the_timer_listen_section_matches_the_recording() {
    let rec = Recording::parse();
    let recorded = rec.reached("timer-listen");
    let mut run = Run::start(&script("ticking"), 0x0850_0004);

    run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("entry g 0"),
        "the timer script never started"
    );
    run.drive("d:set");
    run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("set 42"),
        "the global was never set"
    );
    run.drive("d:timer");
    let state = run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("ticking g 42"),
        "the state with the timer never ran"
    );
    assert_eq!(
        state.runstate,
        RunState::Waiting,
        "the state with the timer never settled"
    );
    assert_eq!(state.handles, 1, "the state with the timer armed no handle");
    assert_eq!(
        state.interval_ms, 200,
        "the armed timer's interval is {}, not 200",
        state.interval_ms
    );

    run.step_to(250);
    assert_eq!(
        run.ticks(),
        1,
        "one 250 ms step ticked {} times",
        run.ticks()
    );
    let ticks_before = run.ticks();

    let mut observed = vec!["route queued".to_owned()];
    observed.push(format!("ticks before reset {ticks_before}"));
    // Neither reading carries `wake` in this section, and the C# does not record
    // it either: the pin's `RuntimeState.NextWakeup` is the script's own sleep
    // wake and reads 0 while a timer is armed, its timer wake living in the
    // scheduler's notifications, where Ferroan's one sleep heap puts it. The two
    // engines would be reading different heaps, so the timer is carried by
    // `timers`, `timer-interval` and the two tick counts, and the wake line is
    // carried by the four sections whose only wake is a sleep.
    observed.extend(readings(&run, "before", &["wake"]));

    assert!(run.reset(), "the door answered false for a held session");

    observed.extend(readings(&run, "after", &["wake"]));
    run.step_to(1250);
    observed.push(format!("ticks after 1000 ms {}", run.ticks()));
    observed.push(format!("reset-sleeps {}", run.state().reset_sleeps));
    observed.extend(trace_and_says(&run));

    assert_eq!(
        run.ticks(),
        ticks_before,
        "the timer ticked {} times after the reset",
        run.ticks()
    );
    assert_eq!(
        observed, recorded,
        "section timer-listen does not match the recording"
    );
}

/// A script its owner stopped (the recording's `stopped`): rezzed with the
/// item's Running flag off, which the pin's fresh-start arm (395-405) loads and
/// holds — no `state_entry`, off the run queue. The reset of it is `ResetNow`'s
/// `wasStopped` arm (857-890): reset and stays stopped, the fresh `state_entry`
/// queued on the script's own queue (884) and the reset state saved (890).
///
/// What this replay holds is the part Ferroan reaches: nothing ran before the
/// reset and nothing runs after it, the session holds no listen, no timer and no
/// wake, and the door still answers `true` — the pin's `ResetNow` returns true
/// for an item it holds and stopped, and 841-842 is the only false. The two
/// enabled flags, the run state and the queue's pending entry are the
/// stopped section's own gaps, as [`unreached`] names each with Q799 behind it.
#[test]
fn the_stopped_section_matches_the_recording() {
    let rec = Recording::parse();
    let recorded = rec.reached("stopped");
    let mut run = Run::start_with(&script("busy"), 0x0850_0005, false);

    run.pump();
    assert!(
        run.said.is_empty(),
        "a stopped script said {:?} before its reset",
        run.said
    );
    assert_eq!(
        run.entries(),
        0,
        "a stopped script ran state_entry before its reset"
    );
    assert_eq!(
        run.state().runstate,
        RunState::Waiting,
        "a stopped script is not the read of a run state this replay reaches"
    );
    // The report the thread keeps reads the session as the region holds it —
    // not run, so paused. This is Ferroan's counterpart of the pin's two flag
    // lines, which [`unreached`] gives to Q799 (`RuntimeState.GeneralEnable`,
    // 112, and `Enabled`, 347-353), and it is the one fact an outside reset
    // must not clear: `RuntimeState.Reset` (410-447) touches neither
    // `LocalDisable` nor the parcel's flag, and `ResetNow` puts the owner's
    // `GeneralEnable` back off for a stopped script (861-862).
    assert!(
        run.report().paused,
        "a stopped session's held report did not read paused before its reset"
    );

    let mut observed = vec!["route queued".to_owned()];
    observed.extend(readings(&run, "before", &[]));

    assert!(
        run.reset(),
        "the door answered false for a stopped session the thread holds"
    );

    // The reset replaces the stored report, and the pause comes with it: the
    // engine has no reading of the hold, so `executor::region_reset` writes
    // `paused: false` and `reset_held` carries the hold's own over. Read back
    // here, because nothing else in this section does — the comparison above
    // reads `SessionState`, the posted window and the notes, and a report that
    // dropped the pause would leave every one of them unchanged.
    assert!(
        run.report().paused,
        "the outside reset dropped the held report's pause, so the lifetime \
         readout claims a session the region holds not-run is running: the pin \
         keeps a stopped script stopped through its reset (RuntimeState.cs \
         410-447, ResetNow 861-862)"
    );

    // The pin's after-reading opens with `runstate Running` (413, never put
    // back) and reads its queue as 1 — the fresh `state_entry` on the script's
    // own queue (884). Neither has a counterpart here, so both are left out of
    // the comparison and named by [`unreached`].
    observed.extend(readings(&run, "after", &["runstate", "queued"]));
    observed.push(format!("reset-sleeps {}", run.state().reset_sleeps));
    observed.extend(trace_and_says(&run));

    assert!(
        run.said.is_empty(),
        "a stopped script ran its state_entry after its reset: {:?}",
        run.said
    );
    assert_eq!(
        observed, recorded,
        "section stopped does not match the recording"
    );
}

/// The mutation the row names: a reset that skips the engine's half. The
/// observables it produces, on one stimulus — the global back at its default, the
/// state back at the default one, the fresh `state_entry` run over both, the
/// handler whose frame it destroyed never waking, the listen the fresh state
/// re-arms, and the door's own answer. Every one of them comes from
/// `run_session_reset` in `executor.cpp`, the one C++ function both reset routes
/// call. The scheduler's half alone (`apply_reset`) clears a queue, forgets a
/// timer, counts the throttle and re-queues the session, and leaves the instance
/// it reset untouched: no fresh `state_entry` is posted, so the last say stays
/// `busy`, and the global the instance still holds is 42, so a re-queue that ran
/// one anyway would say `entry g 42`. Both are red here, and so is `awake`.
#[test]
fn the_engine_half_is_what_a_skipped_reset_loses() {
    let mut run = Run::start(&script("busy"), 0x0850_0006);

    run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("entry g 0"),
        "the script never started"
    );
    // The global at 42, then a handler asleep with sixty-four touches waiting on
    // the window behind it: the reset has an instance to reset, a state to put
    // back and a queue to empty.
    run.drive("d:set");
    run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("set 42"),
        "the global was never set"
    );
    run.drive("d:busy");
    let state = run.pump();
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the busy handler never slept"
    );
    assert_eq!(
        run.entries(),
        1,
        "the setup ran {} state_entries",
        run.entries()
    );
    for _ in 0..64 {
        run.touch();
    }
    assert_eq!(
        run.held().len(),
        64,
        "the window holds {} events, not 64",
        run.held().len()
    );

    assert!(run.reset(), "the door did not answer for a held session");

    // What the scheduler's half alone — `apply_reset`: the queue clear with its
    // drops, the timer's forgetting, the throttle and the re-queue — would leave
    // here. It does not touch the instance, so no fresh `state_entry` is posted
    // and the last say stays `busy`; and had one been posted by the re-queue
    // alone, the global the reset never cleared would read 42 and the line would
    // be `entry g 42`. Both are red, and so is the handler's: its frame is
    // destroyed by the engine's half, so `awake` is never said.
    assert_eq!(
        run.entries(),
        2,
        "the engine's half ran {} state_entries in total, not 2",
        run.entries()
    );
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("entry g 0"),
        "the reset did not run the default state's fresh state_entry over the \
         script's own globals"
    );
    assert_eq!(
        run.said_count("entry g 0"),
        2,
        "the fresh state_entry said the global {} times, not twice",
        run.said_count("entry g 0")
    );
    assert_eq!(
        run.said_count("awake"),
        0,
        "the handler whose frame the reset destroyed woke anyway"
    );
    assert!(
        run.held().is_empty(),
        "the queue survived the outside reset: {} held",
        run.held().len()
    );
    assert_eq!(
        run.state().listens,
        1,
        "the fresh state_entry did not re-arm the listen"
    );
}

/// The door's own answer, the one thing the five sections take for granted: a
/// reset of an item the thread holds no session for is not an error and changes
/// nothing — `false`, the same answer every held-session command gives for an id
/// it does not hold — while the session it does hold answers `true` and is
/// reset. The pin's `ResetNow` returns the same bool
/// (`PhloxExecutionScheduler.cs` 841), and the region's caller reads it to
/// tell a script that was there from one that was not.
#[test]
fn a_reset_answers_false_for_an_item_the_thread_holds_no_session_for() {
    let mut run = Run::start(&script("busy"), 0x0850_0007);
    run.pump();
    let absent = Uuid::from_u128(0x0850_dead_beef);
    assert!(
        !run.thread.region_reset(absent).unwrap(),
        "an id the thread holds no session for answered as if it had been reset"
    );
    assert!(
        run.thread.region_reset(run.item).unwrap(),
        "the session the thread holds was not reset"
    );
    run.settle();
    assert_eq!(
        run.entries(),
        2,
        "the held session's reset did not run its fresh state_entry"
    );
}

/// The witness script the shim's counter cannot satisfy (Q850's review FIX),
/// inline because the recording hashes the fixture's scripts. The default state
/// listens with the recording's empty filter and says the handle it got;
/// `state witnessed` listens on the same channel with a filter the default
/// state does not repeat, so a reset whose release never lands leaves that
/// registration in the manager and the fresh state's own listen stacks a second
/// registration beside it — `ListenManager::add` hands a handle back only to a
/// registration with an equal filter, so the stack takes handle 2 — while a
/// release that landed leaves the manager empty and the fresh listen the only
/// registration, at the handle the release freed: handle 1.
const WITNESS_LSL: &str = "\
integer gCount;
integer gHandle;
default {
    state_entry() {
        gHandle = llListen(7, \"\", NULL_KEY, \"\");
        llSay(0, \"entry g \" + (string)gCount + \" handle \" + (string)gHandle);
    }
    listen(integer c, string n, key k, string m) {
        if (m == \"d:witness\") {
            state witnessed;
        }
    }
}
state witnessed {
    state_entry() {
        gHandle = llListen(7, \"stale-filter\", NULL_KEY, \"\");
        llSay(0, \"witnessed g \" + (string)gCount + \" handle \" + (string)gHandle);
    }
}
";

/// The frame's side of an outside reset (Q850's review FIX): the reset reaches
/// the bridge's release and permission end as it does inside a drive, and the
/// listen whose filter the fresh state does not repeat is gone from the manager
/// before the fresh `state_entry` runs. The five sections cannot see this: they
/// read the shim's `active_listens`, which `run_session_reset` zeroes through
/// the release whether or not the reset reached the frame — and their scripts
/// re-listen with an equal filter, which `ListenManager::add` would answer with
/// the stale registration's handle even if the release never landed. This test
/// reads the manager and the recorded calls instead, and the handle the fresh
/// `state_entry` says is the ordering proof: the loop rounds again while the
/// session is runnable, so the say is read after the round that ran it, and a
/// release that never landed would have stacked handle 2 under the witnessed
/// registration.
#[test]
fn an_outside_reset_releases_the_listen_the_fresh_state_does_not_repeat() {
    let mut run = Run::start(WITNESS_LSL, 0x0850_0008);

    run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("entry g 0 handle 1"),
        "the witness script never started with its listen at handle 1"
    );
    assert_eq!(
        run.bridge.listen_count(),
        1,
        "the start registered no listen on the bridge's manager"
    );

    // The witnessed state: the state change released the default state's
    // listen inside its own drive — the call the reset now shares — and the
    // witnessed state's own listen took the freed handle, with the filter the
    // fresh default state does not repeat.
    run.drive("d:witness");
    run.pump();
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("witnessed g 0 handle 1"),
        "the state change never ran the witnessed state's listen"
    );
    assert_eq!(
        run.bridge.listen_count(),
        1,
        "the witnessed state left {} listens on the manager",
        run.bridge.listen_count()
    );
    let before = run.bridge.calls();
    assert_eq!(
        before.last(),
        Some(&BridgeCall::Release {
            item: Some(run.item),
            found: 1,
            left: 0
        }),
        "the state change's release did not land on the bridge: {before:?}"
    );

    assert!(
        run.reset(),
        "the door answered false for a session the thread holds"
    );

    // The reset's own two frame calls, in the pin's order: the release, with
    // the witnessed registration found and the manager left empty, and the
    // permission end beside it — the shim's count reads 0 through both
    // whether or not either landed, so the record is the witness.
    let mut expected = before;
    expected.push(BridgeCall::Release {
        item: Some(run.item),
        found: 1,
        left: 0,
    });
    expected.push(BridgeCall::End {
        owner: SceneOwner::Part(Uuid::nil()),
        item: Some(run.item),
    });
    assert_eq!(
        run.bridge.calls(),
        expected,
        "the outside reset did not reach the bridge's release and end in the pin's order"
    );

    // Nothing stacked: the fresh state's listen is the manager's only
    // registration for the item, at the handle the release freed — the say
    // carries it, the shim's count cannot.
    assert_eq!(
        run.bridge.listen_count(),
        1,
        "the fresh state's listen stacked a second registration beside the witnessed one"
    );
    assert_eq!(
        run.said.last().map(String::as_str),
        Some("entry g 0 handle 1"),
        "the fresh state_entry did not find the release's freed handle"
    );
}
