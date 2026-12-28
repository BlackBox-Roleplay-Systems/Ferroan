// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! P4.23 (Q275): the sleep numbers this row lands, driven against the
//! recording that fixed them. `fixtures/script-oracle/sleeps.txt` is the pin's
//! own Phlox engine at `7dbaf74dd6` running `sleeps.lsl`'s scripts on a frozen
//! engine clock; this file runs the same scripts on the Ferroan frame's script
//! thread with the frame's own injected clock and compares what each call
//! leaves — the sleep-heap wake less the clock's reading, and the run state —
//! to the lines `tools/script-oracle/Sets/Sleeps.cs` recorded for them, under
//! the fixture's digest and its pin header. No expected figure here is a
//! literal.
//!
//! Two sections run. `moves` is the three pose writes and their 200 ms, all
//! six of its lines. The `say` section's `owner-say` pair is the 15 ms
//! `ChatSleep` leaves, the one readout of that section a Ferroan run can match.
//! Three of the recording's other sections are measured by a run beside this
//! one already — `http-capped` by `http_throttle.rs`, `http-pressure` by
//! `http_pressure.rs` and `http_queue_pressure.rs`, the eight refusal pauses by
//! `http_refusal_pauses.rs` — and `crates/ferroan-scripting/src/sleeps.rs`
//! holds every section's lines. The four left are the proposed split
//! `docs/found/Q275.md` lists: `email`, `im`, `notecard` and `storm`, whose
//! numbers landed with their own rows and have no run, and `link`, whose
//! back-pressure this row lands and whose section needs the receiver's queue
//! filled by sixty-three real posts to a script the recording's own sleep
//! holds. `src/sleeps.rs`'s test reads that section's two drives off the file
//! and walks the arithmetic until such a run lands.
//!
//! The `say` section's own `llSay` pair does not run, and the gap is the
//! reason. `llSay` is the one chat call the native binding serves rather than
//! the scene: `executor.cpp`'s `ll_start_say` packs the say into the drive's
//! outbox and the host drains it there, so the call has no answer to hang a
//! pause on and the shim holds no copy of `ChatThrottle` to read. Its 15 ms is
//! therefore not carried, and `say wake 15`, `say state Sleeping` and the
//! throttle-off `say-off` pair have no Ferroan run to match. The off control
//! this file does drive is the same switch on the call the row carries: the
//! pin's `ChatSleep` runs its sleep only under `[InWorldz.Phlox]
//! ChatThrottle` (`LSLSystemAPI.cs` 257-261 at Pin10), so off leaves the
//! script where its handler left it. That reading is the pin's stated
//! arithmetic rather than a recorded line, the shape `http_pressure.rs` uses
//! for the three figures its section carries none of.
//!
//! What each run measures is the pause and not the write or the send: the
//! stored pose after `llSetPos` is `position_replay.rs`'s and the owner's chat
//! is the chat rows'. Each script gets its own frame, as the pin's harness
//! gives each section one, and the pump is the pin's — the frozen clock re-set
//! and the scheduler drained until the session reads the run state the sleep
//! leaves, which is what `SleepRead` then reads (`Sleeps.cs` 304-310).
//!
//! The last test matches no recorded line and reads no figure: the frame's
//! one-shot rez door, where the same pause is served rather than parked because
//! `run_asset` behind the door keeps no session, and whose say is the script's
//! own last statement rather than the recording's.

use super::*;
use ferroan_scripting::{RegionNote, RunState, SessionState};
use std::time::Instant;

const SLEEPS_TXT: &str = include_str!("../../../../../fixtures/script-oracle/sleeps.txt");
const SLEEPS_SHA: &str = include_str!("../../../../../fixtures/script-oracle/sleeps.sha256");
const SLEEPS_LSL: &str = include_str!("../../../../../fixtures/script-oracle/sleeps.lsl");

/// The pin the recording's own header names, as the sibling runs assert it.
const SLEEPS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The frozen clock's base, nonzero as the notecard replay's is, so every wake
/// is an offset from it and proves itself.
const SLEEPS_T0: u64 = 5_000;

/// How long a pump waits for the run state the sleep leaves: the start rides
/// the frame's request loop and the script thread's command queue, and a loaded
/// host stretches both. The shape `http_refusal_pauses.rs` carries.
const SLEEPS_WAIT: Duration = Duration::from_secs(30);

/// The pacing of the pump's wait.
const SLEEPS_TICK: Duration = Duration::from_millis(2);

/// The row's own numbering: the prim every run rezzes into, out of the Q375,
/// Q497 and Q372 numbering the sibling runs carry.
const SLEEPS_PART: u128 = 0x275_0001;

/// Where the script keys start, one per marker in `sleeps.lsl`
/// ([`sleeps_script_item`]).
const SLEEPS_ITEM_BASE: u128 = 0x275_0100;

fn sleeps_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The recording's sections as `(name, lines)` in the order the run wrote
/// them. The header lines — the pin, the engine and the twenty-two `script`
/// declarations — come before the first section and belong to none.
fn sleeps_sections() -> Vec<(&'static str, Vec<&'static str>)> {
    let mut out: Vec<(&'static str, Vec<&'static str>)> = Vec::new();
    let mut current: Option<(&'static str, Vec<&'static str>)> = None;
    for line in SLEEPS_TXT.lines() {
        match line.strip_prefix("section ") {
            Some(name) => {
                if let Some(finished) = current.take() {
                    out.push(finished);
                }
                current = Some((name, Vec::new()));
            }
            None => {
                if let Some((_, lines)) = current.as_mut() {
                    lines.push(line);
                }
            }
        }
    }
    if let Some(finished) = current {
        out.push(finished);
    }
    out
}

/// One readout's two lines, as `SleepRead`'s callers write them:
/// `<name> wake <milliseconds|none>` and `<name> state <Sleeping|Waiting>`.
/// The wake is already relative — `SleepRead` subtracts `Clock.Now` from
/// `NextWakeup` (`Sleeps.cs` 309) — so it compares to a session's own wake
/// less its own now. A name is matched whole, so the `say` section's `say`
/// pair and its `say-off` control do not read as one another.
fn sleeps_readout(section: &str, name: &str) -> (Option<u64>, &'static str) {
    let lines = sleeps_sections()
        .into_iter()
        .find(|(found, _)| *found == section)
        .unwrap_or_else(|| panic!("the recording carries no {section} section"))
        .1;
    let mut wake: Option<Option<u64>> = None;
    let mut state: Option<&'static str> = None;
    for line in lines {
        let mut fields = line.split(' ');
        match (fields.next(), fields.next()) {
            (Some(field), Some("wake")) if field == name => {
                wake = Some(match fields.next() {
                    Some("none") => None,
                    Some(milliseconds) => Some(milliseconds.parse().unwrap_or_else(|error| {
                        panic!("the {section} section's {name} wake {milliseconds:?}: {error}")
                    })),
                    other => panic!("the {section} section's {name} wake carries {other:?}"),
                });
            }
            (Some(field), Some("state")) if field == name => {
                state = Some(fields.next().unwrap_or_else(|| {
                    panic!("the {section} section's {name} state line carries no state")
                }));
            }
            _ => {}
        }
    }
    (
        wake.unwrap_or_else(|| panic!("the {section} section carries no {name} wake line")),
        state.unwrap_or_else(|| panic!("the {section} section carries no {name} state line")),
    )
}

/// Each script's source as `sleeps.lsl` carries it: the lines between its
/// `// == tag ==` marker and the next, rejoined with the trailing newline the
/// engine's own source string ends with, so the bytes hash to the `script`
/// line the recording declares.
fn sleeps_lsl_sources() -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut tag: Option<&'static str> = None;
    let mut body: Vec<&'static str> = Vec::new();
    for line in SLEEPS_LSL.lines() {
        if let Some(found) = line
            .strip_prefix("// == ")
            .and_then(|rest| rest.strip_suffix(" =="))
        {
            if let Some(previous) = tag.replace(found) {
                out.push((previous, body.join("\n") + "\n"));
                body.clear();
            }
            continue;
        }
        if tag.is_some() {
            body.push(line);
        }
    }
    if let Some(tag) = tag {
        out.push((tag, body.join("\n") + "\n"));
    }
    out
}

/// The recording's script by its tag, the source the engine ran.
fn sleeps_script(tag: &str) -> String {
    sleeps_lsl_sources()
        .into_iter()
        .find(|(found, _)| *found == tag)
        .map(|(_, source)| source)
        .unwrap_or_else(|| panic!("sleeps.lsl carries no script {tag}"))
}

/// The item key a run rezzes `tag` under. The recording's `script` lines carry
/// a script's content hash and not a key — the pin's harness rezzes each into
/// a prim of its own and reads the session back by the prim — so the keys are
/// this row's, booked off the marker order in `sleeps.lsl` and in the Q275
/// numbering, as the notecard replay's are Q375's. Every tag gets one, so a
/// row that drives another script later has a key already.
fn sleeps_script_item(tag: &str) -> Uuid {
    let index = sleeps_lsl_sources()
        .iter()
        .position(|(found, _)| *found == tag)
        .unwrap_or_else(|| panic!("sleeps.lsl carries no script {tag}"));
    Uuid::from_u128(SLEEPS_ITEM_BASE + index as u128)
}

#[test]
fn the_sleeps_fixture_is_the_file_its_digest_names_at_the_pin() {
    assert_eq!(
        sleeps_sha256(SLEEPS_TXT.as_bytes()),
        SLEEPS_SHA.trim(),
        "sleeps.txt is not the file its digest records, so the figures read below \
         are not the pin's"
    );
    let mut lines = SLEEPS_TXT.lines();
    let pin = format!("pin {SLEEPS_PIN}");
    assert_eq!(
        lines.next(),
        Some(pin.as_str()),
        "sleeps.txt is not the recording at {SLEEPS_PIN}"
    );
    assert_eq!(
        lines.next(),
        Some("engine InWorldz.Phlox"),
        "the recording's engine is not the pin's Phlox"
    );
}

#[test]
fn every_sleeps_script_hashes_to_its_recorded_line() {
    let recorded: Vec<(&str, &str)> = SLEEPS_TXT
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("script ")?;
            let mut fields = rest.split(' ');
            Some((fields.next()?, fields.next()?))
        })
        .collect();
    let sources = sleeps_lsl_sources();
    assert!(
        !recorded.is_empty(),
        "the recording declared no scripts, so the guard would pass having read nothing"
    );
    assert_eq!(
        recorded.len(),
        sources.len(),
        "the recording and sleeps.lsl disagree on how many scripts the run has"
    );
    for (tag, hash) in recorded {
        let (_, source) = sources
            .iter()
            .find(|(found, _)| *found == tag)
            .unwrap_or_else(|| panic!("sleeps.lsl carries no script {tag}"));
        assert_eq!(
            sleeps_sha256(source.as_bytes()),
            hash,
            "script {tag} hashes differently than the line the recording declares, so \
             the run below is not the source the engine ran"
        );
    }
}

/// One run of one recorded script: the frame holding it under its recorded
/// item key, the thread with the clock frozen, the sink's ends, and what the
/// session has run so far.
struct Sleeps {
    frame: TerrainFrame,
    thread: Arc<ScriptThread>,
    notes: Receiver<RegionNote>,
    sender: Sender<RegionNote>,
    part: Uuid,
    item: Uuid,
}

impl Sleeps {
    /// The frame and the frozen clock, the engine's chat switch as the
    /// section sets it and the recording's script under its own key.
    fn open(tag: &str, chat_throttle: bool) -> Sleeps {
        let item = sleeps_script_item(tag);
        let part = Uuid::from_u128(SLEEPS_PART);
        let mut row = crate::xml::blank_item(1);
        row.item_id = item;
        row.inv_type = INV_TYPE_LSL;
        row.asset_type = ASSET_TYPE_LSL_TEXT;
        row.name = tag.to_owned();
        row.running = true;
        let mut prim = crate::xml::blank_part();
        prim.uuid = part;
        prim.items.push(row);
        let config = Config::parse(&format!(
            "[Startup]\nphysics = Jolt\n\n[InWorldz.Phlox]\nChatThrottle = {chat_throttle}\n"
        ))
        .expect("the region config parses");
        let frame = TerrainFrame::with_object_settings(
            None,
            None,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![prim],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            String::new(),
            config,
        )
        .expect("the frame opens");
        let thread = frame
            .script_thread_handle()
            .expect("the frame's thread handle")
            .blocking_wait()
            .expect("the handle answers")
            .expect("the frame started a script thread");
        let (sender, notes) = mpsc::channel();
        thread
            .set_region_clock(Some(SLEEPS_T0))
            .expect("the clock freezes");
        Sleeps {
            frame,
            thread,
            notes,
            sender,
            part,
            item,
        }
    }

    /// The start of the recording's script, the production path's: the frame's
    /// `StartRegionScript` handler and the scene calls answered on the frame
    /// thread in frame order (D39), as `position_replay.rs`'s start is.
    fn start(&mut self, source: &str) -> RegionScriptOutcome {
        let item = RegionScriptItem {
            item_id: self.item,
            part_id: self.part,
            asset_id: Uuid::nil(),
        };
        let sender = self.sender.clone();
        let sink: RegionSink = Box::new(move |note| {
            let _ = sender.send(note);
        });
        self.frame
            .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
            .expect("the frame is running")
            .blocking_wait()
            .expect("the start answers")
    }

    /// The pump until the run state the call leaves, as the pin's harness
    /// pumps: the frozen clock re-set and the scheduler drained until the
    /// session reads it, or the wait runs out.
    fn pump_until(&mut self, wanted: RunState) -> SessionState {
        let deadline = Instant::now() + SLEEPS_WAIT;
        loop {
            let report = self
                .thread
                .set_region_clock(Some(SLEEPS_T0))
                .expect("the pump runs");
            assert!(!report.capped, "the drain hit a cap");
            let state = self
                .thread
                .session_state(self.item)
                .expect("the state reads");
            if let Some(state) = &state
                && state.runstate == wanted
            {
                return state.clone();
            }
            assert!(
                Instant::now() < deadline,
                "the session never read {}: {state:?}",
                wanted.name()
            );
            std::thread::sleep(SLEEPS_TICK);
        }
    }

    /// The readout `SleepRead` takes (`Sleeps.cs` 304-310): the run state's
    /// name as the pin spells it, and the sleep heap's earliest wake less the
    /// clock's own reading when the state is `Sleeping` and none otherwise.
    fn read(&self, state: &SessionState) -> (Option<u64>, &'static str) {
        let wake = match state.runstate {
            RunState::Sleeping => state.wake.map(|wake| wake.saturating_sub(state.now)),
            RunState::Waiting => None,
        };
        (wake, state.runstate.name())
    }

    /// The notes the sink has handed over, read off. A fault or a kill closes
    /// the session, and either would leave the sleep reading below meaningless,
    /// so one fails here rather than as a state assertion that cannot say why.
    fn drain(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Ran(_) | RegionNote::Says(_) => {}
                other => panic!("the session handed {other:?}"),
            }
        }
    }
}

/// The `moves` section, all six of its lines: the three pose writes each on
/// the recording's own script and read back the way `RunMoveSection`
/// (`Sleeps.cs` 397-437) reads them. Every one leaves the 200 ms the pin's
/// `ScriptSleep(200)` puts on the script after its write
/// (`LSLSystemAPI.cs` 1992, 2017 and 2024 at Pin10) and leaves it `Sleeping`,
/// which is the state a suspended handler reads — `Completed` never fires, so
/// the run does not wait for a finish it cannot have.
#[test]
fn the_move_sleeps_match_the_recording() {
    for (tag, readout) in [
        ("pos", "set-pos"),
        ("rot", "set-rot"),
        ("lrot", "set-local-rot"),
    ] {
        let (recorded_wake, recorded_state) = sleeps_readout("moves", readout);
        let want_wake =
            recorded_wake.unwrap_or_else(|| panic!("the recording names no wake for {readout}"));
        let mut run = Sleeps::open(tag, true);
        let outcome = run.start(&sleeps_script(tag));
        let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
            panic!("the {tag} script did not start: {outcome:?}");
        };
        let state = run.pump_until(RunState::Sleeping);
        let (wake, name) = run.read(&state);
        assert_eq!(
            wake,
            Some(want_wake),
            "the {readout} write left the session at {wake:?} ms of sleep, not the \
             recording's {want_wake}"
        );
        assert_eq!(
            name, recorded_state,
            "the {readout} write left the script {name}, not the recording's \
             {recorded_state}"
        );
        // The start's own answer carries the sleep the engine was given, in
        // seconds: the float the millisecond crosses on the way in, and the
        // figure `sleep_ms` rounds back on the way out.
        assert!(
            (*sleep - want_wake as f32 / 1000.0).abs() < 1e-6,
            "the {readout} write's answer left {sleep} s of sleep, not the recording's \
             {want_wake} ms"
        );
        run.drain();
    }
}

/// The `say` section's `owner-say` pair: `llOwnerSay`'s 15 ms, the `ChatSleep`
/// the pin's body runs after the send whether or not an owner hears it
/// (`LSLSystemAPI.cs` 1594-1604 at Pin10, whose own comment names the
/// behaviour). The section's other four sleep lines are `llSay`'s, and the gap
/// this file's header names leaves them without a run.
#[test]
fn the_owner_say_sleep_matches_the_recording() {
    let (recorded_wake, recorded_state) = sleeps_readout("say", "owner-say");
    let want_wake = recorded_wake.expect("the recording names no wake for owner-say");
    let mut run = Sleeps::open("owner", true);
    let outcome = run.start(&sleeps_script("owner"));
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the owner script did not start: {outcome:?}");
    };
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(want_wake),
        "the owner say left the session at {wake:?} ms of sleep, not the recording's \
         {want_wake}"
    );
    assert_eq!(
        name, recorded_state,
        "the owner say left the script {name}, not the recording's {recorded_state}"
    );
    assert!(
        (*sleep - want_wake as f32 / 1000.0).abs() < 1e-6,
        "the owner say's answer left {sleep} s of sleep, not the recording's {want_wake} ms"
    );
    run.drain();
}

/// The chat throttle's off switch on the call this row carries. The
/// recording's own off control rez's the `llSay` script, whose pause the gap
/// leaves; this is the same switch on `llOwnerSay`, and the pin's `ChatSleep`
/// runs its sleep only under it (`LSLSystemAPI.cs` 257-261 at Pin10), so off
/// leaves the script where its handler left it — no wake on the heap and
/// `Waiting`, the pair the recording spells for `say-off`. The figures are the
/// pin's stated arithmetic here and not a recorded line, for the reason
/// `http_pressure.rs` states for the three readings its section carries none
/// of.
#[test]
fn the_chat_throttle_off_leaves_the_owner_say_where_it_was() {
    let mut run = Sleeps::open("owner", false);
    let outcome = run.start(&sleeps_script("owner"));
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the owner script did not start: {outcome:?}");
    };
    assert!(
        *sleep <= 0.0,
        "the chat throttle off still left {sleep} s of sleep"
    );
    let state = run.pump_until(RunState::Waiting);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake, None,
        "the chat throttle off left the session asleep at {wake:?} ms"
    );
    assert_eq!(
        name, "Waiting",
        "the chat throttle off left the script {name}, not the recording's Waiting"
    );
    run.drain();
}

/// The one-shot rez door serves a sleep instead of refusing the run (Q275).
///
/// `Command::Rez` keeps no session and the script thread holds no life of the
/// rezzed script past the run, so nothing can resume a handler a sleep parked:
/// `run_asset` zeroes the sleep before each window opens, the way the
/// engine's own harness does (`CLI/src/Harness.cpp` `run_to_completion`
/// 98-107), and the state entry runs to its end and answers its say. That the
/// answer is an `Ok` say is itself the witness that the run finished — the
/// door marks the script rezzed and answers only on the finished arm — and
/// the say is the one after the call, so the handler ran past the sleep rather
/// than being cut at it.
///
/// The sleeps that reach this door are the scene answers' pauses: its
/// environment registers no `ll.Sleep`, so `llSleep` is nil there, and no lane
/// binding either. The whisper's pause is one this row's numbers put there, and
/// the one a script the recording carries writes. This is the door's own shape
/// and not the pin's, whose scheduler parks a sleeping script on its sleep heap
/// and resumes it; `docs/found/Q275.md` records where the two part.
#[test]
fn the_rez_door_serves_a_sleep_and_runs_its_state_entry_to_the_end() {
    // The frame's own part under the recording's `pos` key: the rez takes a
    // counted id and a source and reads neither the key nor the script.
    let run = Sleeps::open("pos", true);
    let local = run
        .frame
        .objects
        .local_id_of_uuid(run.part)
        .expect("the frame holds the part");
    let routed = run
        .frame
        .rez_script(
            71,
            b"default { state_entry() { llWhisper(0, \"hushed\"); llSay(0, \"b\"); } }",
            true,
            RezRouting {
                object: u64::from(local),
                flags: 0,
                layout: shipped_layout(),
            },
        )
        .expect("the door answers")
        .blocking_wait()
        .expect("the door's answer arrives");
    let say = routed.unwrap_or_else(|error| {
        panic!("the chat call's pause refused the run at the rez door: {error:?}")
    });
    assert_eq!(say.channel, 0, "the say after the pause left channel 0");
    assert_eq!(
        say.message, b"b",
        "the state entry ended before the statement after the pause"
    );
}
