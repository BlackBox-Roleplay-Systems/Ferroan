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
//! Three sections run, the third at the wiring rather than whole. `moves` is
//! the three pose writes and their 200 ms, all six of its lines. The `say`
//! section runs whole: its `say` pair and its `say-off` control, and its
//! `owner-say` pair beside them. `link` is the 50 ms back-pressure,
//! and what runs of it is the handler's own side of its seam: the recording's
//! two drives, with the receiver's queue filled by sixty-three real
//! `touch_start` posts the thread publishes as each lands and the published
//! figure read back after the fan-out, so no number on the test side is the
//! depth the run measures.
//! Three of the recording's other sections are measured by a run beside this
//! one already — `http-capped` by `http_throttle.rs`, `http-pressure` by
//! `http_pressure.rs` and `http_queue_pressure.rs`, the eight refusal pauses by
//! `http_refusal_pauses.rs` — and `crates/ferroan-scripting/src/sleeps.rs`
//! holds every section's lines. The four left, `email`, `im`, `notecard` and
//! `storm`, are P4.23a (Q890), which the manager's ruling of 28 December 2026
//! split out of this row: their numbers landed with their own rows and have no
//! run of their own here. `src/sleeps.rs`'s test reads the link section's two
//! drives off the file and walks the arithmetic beside the wiring run below.
//!
//! The `say` section's own `llSay` pair runs now, and the mechanism is the
//! pin's and not a kind on the drained say. `llSay` is the one chat call the
//! native binding serves rather than the scene, so its pause is the shim's:
//! `executor.cpp`'s `ll_start_say` adds what `ChatSleep` adds
//! (`LSLSystemAPI.cs` 257-261 at Pin10) and marks the sleep, and the handler
//! is parked where the pin's scheduler parks it — `CheckRunstateChange` runs
//! after every interpreter tick (`PhloxExecutionScheduler.cs` 1458) and its
//! `Sleeping` arm takes the script off the run queue and tracks the wake
//! (1492-1495). The line still leaves on the drive that packed it, so a run
//! witnesses the say and the sleep together, which is what the section's
//! `said say` beside `say state Sleeping` records.
//!
//! Four runs beside them match no recorded line and read no figure: `llRegionSay`
//! and `llRegionSayTo` and their two `ScriptShoutError` refusals. Their
//! expectation is the pin's source and not the fixture's, `sleeps.txt` carrying
//! no region-say section, and each says so where it is written.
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
use ferroan_scripting::{RegionEvent, RegionNote, RunState, SceneArgs, SessionState};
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

/// The link number `sleeps.lsl`'s sender passes to `llMessageLinked`:
/// `LINK_SET`, the whole linkset, as the local constant `stored_scene.rs`'s
/// resolver reads it.
const SLEEPS_LINK_SET: i32 = -1;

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

/// A section's own line by the prefix it starts with, and the rest of the line
/// after it. `sleeps_readout`'s two-field split carries a readout's wake and
/// state under a name of one word; the link section's two readouts are `drive 1`
/// and `drive 2`, and its `receiver-queue` figure is neither shape.
fn sleeps_figure(section: &str, name: &str) -> &'static str {
    let lines = sleeps_sections()
        .into_iter()
        .find(|(found, _)| *found == section)
        .unwrap_or_else(|| panic!("the recording carries no {section} section"))
        .1;
    lines
        .iter()
        .find_map(|line| line.strip_prefix(name))
        .unwrap_or_else(|| panic!("the {section} section carries no line starting {name:?}"))
        .trim()
}

/// One of the link section's drives' recorded wake: `none`, or the milliseconds
/// beside it. The section's readouts are `drive 1` and `drive 2`, two words
/// each, which [`sleeps_readout`]'s two-field split cannot carry.
fn link_wake(name: &str) -> Option<u64> {
    match sleeps_figure("link", name) {
        "none" => None,
        milliseconds => Some(milliseconds.parse().unwrap_or_else(|error| {
            panic!("the link section's {name} wake carries {milliseconds:?}: {error}")
        })),
    }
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
        Sleeps::open_with(sleeps_script_item(tag), tag, chat_throttle)
    }

    /// The same run of a script this file writes rather than one `sleeps.lsl`
    /// carries. The frame, the frozen clock, the sink and the readout are
    /// identical and only the item key and the prim's row name differ, so a
    /// run whose expectation is the pin's source line and not a recorded one
    /// still reads through the harness every recorded run reads through. The
    /// four region-say runs below are of this shape: `sleeps.txt` carries no
    /// region-say section.
    fn open_with(key: Uuid, tag: &str, chat_throttle: bool) -> Sleeps {
        Sleeps::open_with_ossl(key, tag, chat_throttle, "")
    }

    /// The same run with an `[OSSL]` section of its own, an empty one meaning
    /// none. One run below needs it and no other here does: `regex-calls.txt`'s
    /// `is-match` section ran `Allow_osRegexIsMatch = true`, and under the
    /// shipped gate that call is refused before its body runs at all, so a run
    /// that wants the body's own refusal has to open the function first. The
    /// section is appended and nothing else changes, so a run passing an empty
    /// one parses a config byte-identical to what `open_with` parsed before.
    fn open_with_ossl(key: Uuid, tag: &str, chat_throttle: bool, ossl: &str) -> Sleeps {
        let item = key;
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
        let mut text = format!(
            "[Startup]\nphysics = Jolt\n\n[InWorldz.Phlox]\nChatThrottle = {chat_throttle}\n"
        );
        if !ossl.is_empty() {
            text.push('\n');
            text.push_str(ossl);
        }
        let config = Config::parse(&text).expect("the region config parses");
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

    /// The same notes read for their lines: every say the sink has handed over,
    /// as `(channel, message bytes)` in the order they went. [`Sleeps::drain`]
    /// witnesses that a run said something of the two kinds and nothing else;
    /// a run whose evidence *is* a line reads it here, because a state
    /// assertion alone stays green on a shim that said nothing and parked
    /// nothing too. The bytes are compared as bytes, as
    /// `damage_health_replay.rs`'s `dh_compare` compares the recording's, so no
    /// expectation here passes through a conversion.
    fn says(&mut self) -> Vec<(i32, Vec<u8>)> {
        let mut out = Vec::new();
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(lines) => {
                    out.extend(lines.into_iter().map(|say| (say.channel, say.message)))
                }
                RegionNote::Ran(_) => {}
                other => panic!("the session handed {other:?}"),
            }
        }
        out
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
/// behaviour). The section's other sleep lines are `llSay`'s, and the pair that
/// reads them is below.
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

/// The `say` section's own pair, and the two lines the gap this file's header
/// used to name left without a run: `llSay`'s fifteen milliseconds under
/// `[InWorldz.Phlox] ChatThrottle`, and the same recording's `say-off` control
/// with the switch off.
///
/// `llSay` is the one chat call the native binding serves rather than the
/// scene, so the pause is the shim's and not a scene answer's:
/// `executor.cpp`'s `ll_start_say` adds what `ChatSleep` adds (`LSLSystemAPI.cs`
/// 257-261 at Pin10, which calls `ScriptSleep(15)`), marks the sleep so the
/// drive's slice top and its end cannot drop an unmarked one, and leaves the
/// handler parked where the pin's scheduler parks it — `CheckRunstateChange`
/// runs after every interpreter tick (`PhloxExecutionScheduler.cs` 1458) and
/// its `Sleeping` arm takes the script off the run queue and tracks the wake
/// (1492-1495). The line itself still leaves on the drive that packed it, so
/// the script is heard once and asleep behind it, which is what the recording
/// spells as `said say` beside `say state Sleeping`.
#[test]
fn the_say_sleep_matches_the_recording() {
    let (recorded_wake, recorded_state) = sleeps_readout("say", "say");
    let want_wake = recorded_wake.expect("the recording names no wake for say");
    let said = sleeps_figure("say", "said");
    let mut run = Sleeps::open("say", true);
    let outcome = run.start(&sleeps_script("say"));
    let RegionScriptOutcome::Started { says, sleep, .. } = &outcome else {
        panic!("the say script did not start: {outcome:?}");
    };
    assert_eq!(
        says.len(),
        1,
        "the recording says the script said one line and the drive handed {says:?}"
    );
    assert_eq!(says[0].channel, 0);
    assert_eq!(
        std::str::from_utf8(&says[0].message).expect("the recording's line is UTF-8"),
        said,
        "the line the drive handed is not the recording's `said` line"
    );
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(want_wake),
        "the say left the session at {wake:?} ms of sleep, not the recording's {want_wake}"
    );
    assert_eq!(
        name, recorded_state,
        "the say left the script {name}, not the recording's {recorded_state}"
    );
    assert!(
        (*sleep - want_wake as f32 / 1000.0).abs() < 1e-6,
        "the say's answer left {sleep} s of sleep, not the recording's {want_wake} ms"
    );
    run.drain();
}

/// The recording's own off control, `say-off`: the same source with
/// `ChatThrottle = false`. The pin's `ChatSleep` tests the switch before it
/// calls `ScriptSleep(15)` (`LSLSystemAPI.cs` 258-261 at Pin10), so off leaves
/// the script where its handler left it — no wake on the heap and `Waiting`,
/// the pair the section spells. The line still leaves: the outbox is drained
/// whether or not a sleep stands behind it.
#[test]
fn the_say_throttle_off_matches_the_recording() {
    let (recorded_wake, recorded_state) = sleeps_readout("say", "say-off");
    let mut run = Sleeps::open("say", false);
    let outcome = run.start(&sleeps_script("say"));
    let RegionScriptOutcome::Started { says, sleep, .. } = &outcome else {
        panic!("the say script did not start: {outcome:?}");
    };
    assert!(
        *sleep <= 0.0,
        "the chat throttle off still left {sleep} s of sleep on the say"
    );
    assert_eq!(
        says.len(),
        1,
        "the switch off dropped the line the recording says was said: {says:?}"
    );
    let state = run.pump_until(RunState::Waiting);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake, recorded_wake,
        "the chat throttle off left the session at {wake:?} ms, not the recording's {recorded_wake:?}"
    );
    assert_eq!(
        name, recorded_state,
        "the chat throttle off left the script {name}, not the recording's {recorded_state}"
    );
    run.drain();
}

/// The chat throttle's off switch on the call this row carries, where the
/// recording's own off control is the `llSay` script and this is the same
/// switch on `llOwnerSay` — the scene-answered half. The pin's `ChatSleep`
/// runs its sleep only under the switch (`LSLSystemAPI.cs` 257-261 at Pin10), so off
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

/// The four region-say scripts, written here and not taken from `sleeps.lsl`:
/// the recording carries no region-say section. `DEBUG_CHANNEL` is the pin's
/// `i32::MAX`, the figure `chat.rs` carries and `http_throttle.rs` spells.
const REGION_SAY: &str =
    "default {\n    state_entry() {\n        llRegionSay(1, \"region\");\n    }\n}\n";
const REGION_SAY_ZERO: &str =
    "default {\n    state_entry() {\n        llRegionSay(0, \"region\");\n    }\n}\n";
const REGION_SAY_TO: &str = "default {\n    state_entry() {\n        llRegionSayTo(\
     \"00000000-0000-0000-0000-000000000001\", 1, \"to\");\n    }\n}\n";
const REGION_SAY_TO_DEBUG: &str = "default {\n    state_entry() {\n        llRegionSayTo(\
     \"00000000-0000-0000-0000-000000000001\", 2147483647, \"to\");\n    }\n}\n";

/// The region-say rig's start: the recording's prim, a script of the four
/// above under a key of its own, the frozen clock and the engine's chat switch
/// as the case sets it.
fn region_say_start(
    key: u128,
    tag: &str,
    source: &str,
    chat_throttle: bool,
) -> (Sleeps, RegionScriptOutcome) {
    let mut run = Sleeps::open_with(Uuid::from_u128(key), tag, chat_throttle);
    let outcome = run.start(source);
    (run, outcome)
}

/// The start's own answer, or a panic that says which run failed.
fn region_say_sleep(outcome: &RegionScriptOutcome) -> f32 {
    let RegionScriptOutcome::Started { sleep, .. } = outcome else {
        panic!("the region script did not start: {outcome:?}");
    };
    *sleep
}

/// `llRegionSay`'s pause, **from the pin's source and not from a recording**:
/// `sleeps.txt` carries no region-say section, so the figure below is the one
/// `ChatSleep` runs after the send — `ScriptSleep(15)` under
/// `[InWorldz.Phlox] ChatThrottle` (`LSLSystemAPI.cs` 1617, with the switch at
/// 257-261 at Pin10) — and not a line read off the fixture. This is the shape
/// `http_pressure.rs` states for the three readings its section carries none
/// of, and the reason a literal stands here where every recorded run reads its
/// figure off the file: there is no line to read.
///
/// The figure is the pin's and **not** `crate::sleeps::CHAT_SLEEP_MS`, which
/// these four runs are the witness for: a run that read the constant back would
/// stay green at any value the constant were retuned to, because the engine
/// writes what the handler answers and the test would then ask the same constant
/// what that was. The literal is what reddens a retune, and the way
/// `vehicle_replay.rs`'s `an_invalid_type_is_shouted_and_stores_nothing` states
/// its own source figure.
///
/// The state is `Sleeping` and not `Completed` for the reason the move runs
/// give: `ScriptSleep` sets `RunState.Sleeping` (241-250) and the scheduler
/// parks the handler on it after every interpreter tick
/// (`PhloxExecutionScheduler.cs` 1458, 1492-1495), so `Completed` never fires.
#[test]
fn the_region_say_sleep_is_what_the_source_names() {
    let (mut run, outcome) =
        region_say_start(SLEEPS_ITEM_BASE + 40, "region-say", REGION_SAY, true);
    let sleep = region_say_sleep(&outcome);
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(15),
        "`llRegionSay` left the session at {wake:?} ms of sleep, and the source \
         names 15 (`LSLSystemAPI.cs` 1617)"
    );
    assert_eq!(name, "Sleeping", "`llRegionSay` left the script {name}");
    assert!(
        (sleep - 15.0 / 1000.0).abs() < 1e-6,
        "the answer left {sleep} s of sleep, and the source names 15 ms"
    );
    run.drain();
}

/// `llRegionSay` on channel 0: the pin's `ScriptShoutError`
/// (`LSLSystemAPI.cs` 1611 at Pin10), which is `ShoutError` and then
/// `ChatSleep` (269-272) — so the refusal carries the same fifteen milliseconds
/// as the speak, from the source and not from a recording. `scene_region_say`'s
/// own refusal test asserts the text and the absence of a line; this asserts
/// the pause, which is the half the recording carries no line for.
#[test]
fn the_region_say_zero_refusal_sleep_is_what_the_source_names() {
    let (mut run, outcome) = region_say_start(
        SLEEPS_ITEM_BASE + 41,
        "region-say-zero",
        REGION_SAY_ZERO,
        true,
    );
    let sleep = region_say_sleep(&outcome);
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(15),
        "the channel-0 refusal left the session at {wake:?} ms of sleep, and \
         `ScriptShoutError` names 15 (269-272, 1611)"
    );
    assert_eq!(
        name, "Sleeping",
        "the channel-0 refusal left the script {name}"
    );
    assert!(
        (sleep - 15.0 / 1000.0).abs() < 1e-6,
        "the refusal's answer left {sleep} s of sleep"
    );
    run.drain();
}

/// `llRegionSayTo`'s pause: `ChatSleep` after the send, `LSLSystemAPI.cs` 1675
/// at Pin10, under the engine's switch. From the source and not from a
/// recording, for the reason the first of these four states.
#[test]
fn the_region_say_to_sleep_is_what_the_source_names() {
    let (mut run, outcome) =
        region_say_start(SLEEPS_ITEM_BASE + 42, "region-say-to", REGION_SAY_TO, true);
    let sleep = region_say_sleep(&outcome);
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(15),
        "`llRegionSayTo` left the session at {wake:?} ms of sleep, and the \
         source names 15 (`LSLSystemAPI.cs` 1675)"
    );
    assert_eq!(name, "Sleeping", "`llRegionSayTo` left the script {name}");
    assert!(
        (sleep - 15.0 / 1000.0).abs() < 1e-6,
        "the answer left {sleep} s of sleep"
    );
    run.drain();
}

/// `llRegionSayTo` on `DEBUG_CHANNEL`: the pin's `ScriptShoutError` at
/// 1644-1647, whose own `ChatSleep` (269-272) carries the pause. From the
/// source and not from a recording.
#[test]
fn the_region_say_to_debug_refusal_sleep_is_what_the_source_names() {
    let (mut run, outcome) = region_say_start(
        SLEEPS_ITEM_BASE + 43,
        "region-say-to-debug",
        REGION_SAY_TO_DEBUG,
        true,
    );
    let sleep = region_say_sleep(&outcome);
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(15),
        "the DEBUG_CHANNEL refusal left the session at {wake:?} ms of sleep, \
         and `ScriptShoutError` names 15 (269-272, 1644-1647)"
    );
    assert_eq!(
        name, "Sleeping",
        "the DEBUG_CHANNEL refusal left the script {name}"
    );
    assert!(
        (sleep - 15.0 / 1000.0).abs() < 1e-6,
        "the refusal's answer left {sleep} s of sleep"
    );
    run.drain();
}

// ── The damage denial, with the production throttle on ──────────────────────
//
// Q275's review found the regression these two runs are for: the denial the
// pin sends through plain `ShoutError` was riding this file's own `llSay`
// transport and taking `ChatSleep`'s 15 ms with it, so a script that called
// `llAdjustDamage` outside an `on_damage` handler was parked behind its own
// diagnostic. Both runs below read the wake the call leaves, and the second one
// reads the lines beside it, because a pause alone does not say which call
// wrote it.

/// `SlConst.DEBUG_CHANNEL` (`SlConst.cs` 77), the channel the pin's `ShoutError`
/// speaks on and the figure `chat.rs` carries and `http_throttle.rs` spells.
const DEBUG_CHANNEL: i32 = 2147483647;

/// The pin's denial text, byte for byte: `ShoutError`'s `Script error: ` prefix
/// (`LSLSystemAPI.cs` 658-662 at Pin10) in front of `llAdjustDamage`'s own
/// wording (20146). The same bytes are what
/// `fixtures/script-oracle/damage-health.txt`'s `adjust-outside` section
/// records at channel 2147483647, and what `executor.cpp`'s
/// `kAdjustDamageDenial` holds.
const ADJUST_DAMAGE_DENIAL: &str =
    "Script error: llAdjustDamage: only valid inside an on_damage handler";

/// The denial alone: the review's own repro, `llAdjustDamage(0, 1.0)` from
/// `state_entry`, where the pin's `RunningEvent` is null and the call refuses.
const ADJUST_DAMAGE_DENIED: &str =
    "default {\n    state_entry() {\n        llAdjustDamage(0, 1.0);\n    }\n}\n";

/// The recorded `shouter` body, included rather than retyped: the script
/// `damage-health.txt`'s `adjust-outside` section records is the denial
/// followed by a real `llSay(0, "after")`, which is the shape that tells a
/// diagnostic's absence of a pause from chat's presence of one.
const ADJUST_DAMAGE_THEN_CHAT: &str =
    include_str!("../../../../../fixtures/script-oracle/damage-health-shouter.lsl");

/// The denial with the production switch **on**, as `PhloxEngine.cs` 185 and
/// 304 default `[InWorldz.Phlox] ChatThrottle` and the region ini installs it:
/// the line goes out and the handler is **not** parked.
///
/// **The expectation is the pin's source and not a recording.** The fixture
/// cannot carry it — `tools/script-oracle/Program.cs` 424 sets `ChatThrottle`
/// false on every harness, so `damage-health.txt`'s `adjust-outside` section
/// was taken with the switch off, which is why `damage_health_replay.rs`
/// opens its own frame with `ChatThrottle = false` at 771-772 and why that
/// file's `the_adjust_outside_section_shouts_and_carries_on` reads `Waiting`
/// without measuring anything. The pin's body is the witness instead:
/// `llAdjustDamage` refuses through `ShoutError` (`LSLSystemAPI.cs` 20148),
/// `ShoutError` is the send on `DEBUG_CHANNEL` and returns (658-662), and the
/// pause belongs to the wrapper `ScriptShoutError` (269-272) whose `ChatSleep`
/// is `if (ChatThrottle) ScriptSleep(15)` (257-261). This is the shape the four
/// region-say runs above are, and the pin's own rig says the same for the bare
/// form: `ErrorPauseTests.cs` 291-303, the whole of
/// `AnErrorHalcyonDidNotPauseOnIsUnchanged`, asserts an error that does not
/// pause reads the same wake with the switch on and with it off — the
/// comparison is `Assert.Equal(off.Ms, on.Ms)` at 300, and the run pairs the
/// two settings at 296-297.
#[test]
fn the_damage_denial_does_not_park_with_the_chat_throttle_on() {
    let (mut run, outcome) = region_say_start(
        SLEEPS_ITEM_BASE + 44,
        "adjust-damage",
        ADJUST_DAMAGE_DENIED,
        true,
    );
    // The start's own answer is the first witness: the pin's `ShoutError`
    // returns, so nothing left a sleep behind it. This is the assertion that
    // reddens on the unfixed shim, and it reddens at once — the pump below
    // would have to run its 30 s out first, against a clock it re-sets on
    // every pass so a 15 ms wake never elapses.
    let sleep = region_say_sleep(&outcome);
    assert_eq!(
        sleep, 0.0,
        "the denial left {sleep} s of sleep on the start's answer, and the \
         pin's ShoutError returns without a ChatSleep (LSLSystemAPI.cs 20148, \
         658-662, 269-272)"
    );
    let state = run.pump_until(RunState::Waiting);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake, None,
        "the denial left the session at {wake:?} ms of sleep, and the pin's \
         bare ShoutError writes no sleep heap entry"
    );
    assert_eq!(
        name, "Waiting",
        "the denial left the script {name}; the pin's scheduler parks a script \
         only on RunState.Sleeping (PhloxExecutionScheduler.cs 1492-1495)"
    );
    assert_eq!(
        run.says(),
        vec![(DEBUG_CHANNEL, ADJUST_DAMAGE_DENIAL.as_bytes().to_vec())],
        "the denial's own diagnostic did not go out on DEBUG_CHANNEL"
    );
}

/// The same switch with a **real chat** after the denial: the diagnostic still
/// parks nothing, and the `llSay(0, "after")` the recorded shouter carries
/// still parks the 15 ms `ChatSleep` writes. The pair is what keeps the fix
/// from being a fix for the wrong thing — a shim that turned the switch off at
/// the transport would pass the run above and fail here, and one that left the
/// diagnostic on the throttled path passes neither.
///
/// The two lines are the fixture's: `damage-health.txt`'s `adjust-outside`
/// section records this script's denial at 2147483647 and its `after` at
/// channel 0, and the switch changes no text. The wake is the pin's, for the
/// reason the run above gives — the recording was taken with the switch off
/// (`Program.cs` 424) and so carries no wake for either call.
///
/// **The start's 0.015 is not this run's witness and it reads the same on the
/// unfixed shim.** Before the fix that figure is the denial's own pause and
/// after it the chat's — one number for two causes — and the `Sleeping` state
/// and the `Some(15)` wake read the same both ways for the same reason. What
/// separates them is the `says` list: the unfixed drive ends at the denial, so
/// the run carries the diagnostic alone and no `(0, "after")` line, which is
/// how it reddened before the fix and measured rather than argued.
#[test]
fn the_chat_after_the_denial_still_parks_with_the_chat_throttle_on() {
    let (mut run, outcome) = region_say_start(
        SLEEPS_ITEM_BASE + 45,
        "adjust-damage-then-chat",
        ADJUST_DAMAGE_THEN_CHAT,
        true,
    );
    let sleep = region_say_sleep(&outcome);
    assert!(
        (sleep - 15.0 / 1000.0).abs() < 1e-6,
        "the run left {sleep} s of sleep, and the chat after the denial is the \
         one call that writes ChatSleep's 15 (LSLSystemAPI.cs 257-261)"
    );
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(15),
        "the chat left the session at {wake:?} ms of sleep, and `llSay` is the \
         call the pin's ChatSleep follows"
    );
    assert_eq!(name, "Sleeping", "the chat left the script {name}");
    assert_eq!(
        run.says(),
        vec![
            (DEBUG_CHANNEL, ADJUST_DAMAGE_DENIAL.as_bytes().to_vec()),
            (0, b"after".to_vec()),
        ],
        "the denial and the chat did not both go out, in the pin's order"
    );
    run.drain();
}

/// One bare `osAES` refusal and no chat after it. The recorded shouter
/// (`fixtures/script-oracle/aes-shout.lsl`, whose bytes hash to the `script`
/// line `ossl-aes.txt`'s `shout` section declares) carries four `llSay` calls
/// as well, and each of those parks under the switch this run turns on, so the
/// recorded script cannot answer a question about one refusal's pause: its
/// session ends `Sleeping` behind a chat and not behind the diagnostic. The
/// call, its argument and its text are the section's; the shape is the damage
/// run's above, minus the line that would park for a reason of its own.
const AES_REFUSAL: &str = "default {\n    state_entry() {\n        string t = osAESDecrypt(\"s\", \"nocolon\");\n    }\n}\n";

/// The refusal's text, byte for byte: `ShoutError`'s `Script error: ` prefix
/// (658-662 at Pin10) in front of `osAESDecrypt`'s own wording. The section
/// records it three times at channel 2147483647 as
/// `536372697074206572726f723a206f73414553446563727970743a204661696c656420746f204465637279707421`,
/// and `crates/ferroan-scripting/tests/ossl_aes.rs` 146 pins the same bytes
/// beside the call that produced them.
const AES_REFUSAL_TEXT: &str = "Script error: osAESDecrypt: Failed to Decrypt!";

/// **The second emitter path: a bare refusal across the pure-call ABI.** The
/// two runs above reach `shout_error` directly, from `ll_adjust_damage`. The
/// four `osAES` refusals reach it the long way — `functions/ossl_aes.rs`
/// answers `Outcome::ShoutPlain`, `executor.rs`'s dispatch returns
/// `FERROAN_PURE_SHOUT_PLAIN` (6), and `pure_invoke`'s branch at
/// `executor.cpp` 2334-2338 is the only place that maps the constant to
/// `shout_error` and not to the parking emitter. Nothing else in the workspace
/// witnesses that mapping: `ossl_aes.rs` 878-892 asserts the Rust half and
/// `format_strings.rs` 810-838 asserts the **wrapper** half's park through the
/// shim, so a constant dropped from the branch's condition, or sent to the
/// wrong emitter, would re-park all four refusals under the production switch
/// with every test green. This run is the one that says otherwise.
///
/// **The expectation is the pin's source and not the recording's run state.**
/// `ossl-aes.txt`'s `shout` section does end `run-state Waiting`, and that
/// line cannot carry the split: `tools/script-oracle/Program.cs` 424 sets
/// `ChatThrottle` false on every harness, so the pin recorded the bare form
/// with the switch off, where neither emitter parks. What the switch-on
/// reading rests on is the divide itself — `osAESDecrypt`'s refusal is
/// `ShoutError` (11888-11889), which is the send on `DEBUG_CHANNEL` and a
/// return (658-662), and the pause is `ScriptShoutError`'s (269-272) — the
/// same three lines the damage run above cites.
///
/// **It reddens on the unfixed shim, and reddens at once.** Before the split
/// the refusal rode the throttled say and left 0.015 s on the start's answer,
/// which the first assertion below names; the pump would then have to run its
/// 30 s out against a clock it re-sets on every pass, so a 15 ms wake never
/// elapses and the script never reads `Waiting`.
#[test]
fn the_osaes_refusal_does_not_park_across_the_pure_call_abi() {
    let (mut run, outcome) =
        region_say_start(SLEEPS_ITEM_BASE + 46, "aes-refusal", AES_REFUSAL, true);
    let sleep = region_say_sleep(&outcome);
    assert_eq!(
        sleep, 0.0,
        "the refusal left {sleep} s of sleep on the start's answer, and the \
         pin's bare ShoutError returns without a ChatSleep (LSLSystemAPI.cs \
         11888-11889, 658-662, 269-272)"
    );
    let state = run.pump_until(RunState::Waiting);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake, None,
        "the refusal left the session at {wake:?} ms of sleep, and the four \
         osAES refusals answer through FERROAN_PURE_SHOUT_PLAIN, which \
         executor.cpp 2334-2338 sends to shout_error"
    );
    assert_eq!(
        name, "Waiting",
        "the refusal left the script {name}; the pin's scheduler parks a \
         script only on RunState.Sleeping (PhloxExecutionScheduler.cs \
         1492-1495)"
    );
    assert_eq!(
        run.says(),
        vec![(DEBUG_CHANNEL, AES_REFUSAL_TEXT.as_bytes().to_vec())],
        "the refusal's own diagnostic did not go out on DEBUG_CHANNEL, in the \
         section's words"
    );
    run.drain();
}

/// One `osRegexIsMatch` on the recording's own pattern, and no chat after it,
/// for the reason the `osAES` run above gives: `regex-is-match.lsl` carries six
/// `llSay` calls and each of those parks under the switch this run turns on.
/// The call's shape is the recording's line for line — subject `"abc"`, pattern
/// `"(a"`, the answer cast into the string the section's `is-match-bad=` line
/// carries — and the file's bytes hash to the `script` line the `is-match`
/// section declares.
const REGEX_BAD_PATTERN: &str = "default {\n    state_entry() {\n        string s = \"is-match-bad=\" + (string)osRegexIsMatch(\"abc\", \"(a\");\n    }\n}\n";

/// The catch's text, byte for byte: `ShoutError`'s `Script error: ` prefix in
/// front of the engine's invalid-pattern wording. `regex-calls.txt`'s `is-match`
/// section records it twice at channel 2147483647 as
/// `536372697074206572726f723a20506f737369626c6520696e76616c696420726567756c61722065787072657373696f6e2064657465637465642e`,
/// and `crates/ferroan-scripting/tests/regex_calls.rs` 407 asserts the same
/// bytes for the section it replays.
const REGEX_BAD_PATTERN_REFUSAL: &str =
    "Script error: Possible invalid regular expression detected.";

/// **The third bare site family: the regex catches.** `iwMatchString`'s timeout
/// and `osRegexIsMatch`'s timeout and invalid-pattern pair moved onto
/// `shout_error` with the damage denial and the four `osAES` refusals, and until
/// this run no run under the switch went through a regex site at all — the other
/// two witnessed the emitter and the ABI constant, and a regex site is a third
/// call into the same divide.
///
/// **The invalid pattern and not the timeout, and the reason is the clock.** The
/// freeze this harness holds re-sets `SLEEPS_T0` on every pass and never advances
/// it, so a match that needed the engine's own time limit to run out could not
/// time out here; the invalid pattern refuses on the spot, and the section
/// carries its line twice.
///
/// **The gate has to open the function first.** Under the shipped configuration
/// the pin refuses `osRegexIsMatch` before its body runs — `regex-calls.txt`'s
/// `is-match-denied` section stops that script on "OSSL Permission Error …
/// Allowed threat level is VeryLow" — so the run passes the same `[OSSL]` key
/// the `is-match` section ran with, and the refusal below is the body's and not
/// the gate's.
///
/// **The expectation is the pin's source and not the recording's run state.**
/// The section does end `run-state Waiting`, and `Program.cs` 424 sets
/// `ChatThrottle` false on every harness, so that line was taken with the switch
/// off where neither emitter parks. What the switch-on reading rests on is
/// `ShoutError`'s being the bare form at 12423-12424 — the send on
/// `DEBUG_CHANNEL` and a return (658-662) — against the pause `ScriptShoutError`
/// adds (269-272).
///
/// **It reddens on the wrapper, and measured.** Pointing `regex_result_entry`'s
/// catch at `script_shout_error` — the one-token change the finding this run
/// answers is about — reddens it alone, at 0.015 s against 0.0 on the start's
/// answer, with the other 16 `sleeps_run` runs green.
#[test]
fn the_regex_invalid_pattern_does_not_park_with_the_chat_throttle_on() {
    let mut run = Sleeps::open_with_ossl(
        Uuid::from_u128(SLEEPS_ITEM_BASE + 47),
        "regex-bad-pattern",
        true,
        "[OSSL]\nAllow_osRegexIsMatch = true\n",
    );
    let outcome = run.start(REGEX_BAD_PATTERN);
    let sleep = region_say_sleep(&outcome);
    assert_eq!(
        sleep, 0.0,
        "the catch left {sleep} s of sleep on the start's answer, and the \
         pin's bare ShoutError returns without a ChatSleep (LSLSystemAPI.cs \
         12423-12424, 658-662, 269-272)"
    );
    let state = run.pump_until(RunState::Waiting);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake, None,
        "the catch left the session at {wake:?} ms of sleep, and the regex \
         catches answer through shout_error, which holds the chat pause off"
    );
    assert_eq!(
        name, "Waiting",
        "the catch left the script {name}; the section's own run state is \
         Waiting and the pin's scheduler parks only on RunState.Sleeping \
         (PhloxExecutionScheduler.cs 1492-1495)"
    );
    assert_eq!(
        run.says(),
        vec![(DEBUG_CHANNEL, REGEX_BAD_PATTERN_REFUSAL.as_bytes().to_vec())],
        "the catch's own diagnostic did not go out on DEBUG_CHANNEL, in the \
         section's words"
    );
    run.drain();
}

/// **The fourth bare site family: a scene answer's own diagnostic.** The three
/// runs above reach `shout_error` from inside the shim — `ll_adjust_damage`'s
/// denial, the four `osAES` refusals across the pure-call ABI and the regex
/// catches — and every one of them raises the diagnostic on the calling thread
/// inside the call. A scene answer's diagnostic takes a fourth road: the frame
/// returns `SceneAnswer::ValueDelayed` carrying the text and its own `sleep_ms`,
/// `scene_arm` parks both in the thread-local pause, and `scene_pause_entry`
/// (`crates/ferroan-scripting/src/executor.cpp` 3522-3553) speaks the text
/// through this environment's own `ll.Say` — which inside the region-start drive
/// is `ll_start_say`, the same binding a script's `llSay` resolves to and the
/// one that writes `ChatSleep`'s 15 at 12362. Nothing on that road told the
/// binding which half of the divide was speaking, so the transport's
/// `t_chat_throttle && !t_plain_shout` gate added the wrapper's pause to every
/// deferred diagnostic whatever the answer's `sleep_ms` said.
///
/// **The review's own repro.** `llSetAgentRot(ZERO_ROTATION, 0)` from
/// `state_entry` with no animation permission and the clock frozen: the pin
/// refuses through the bare `ShoutError` (`LSLSystemAPI.cs` 21151), which sends
/// on `DEBUG_CHANNEL` and returns (658-662), so the handler runs its next line
/// at once. The rig's script row is `crate::xml::blank_item`'s, whose
/// `perms_mask` is 0 (`xml_read.rs` 1006-1033), so the gate at
/// `scene_agent_rot.rs` 81 refuses before the granter is read — the pin's own
/// order, which tests the mask first (21148-21153) and the state
/// `agent_rot_replay.rs`'s `fresh` section records at its 245.
///
/// **The expectation is the pin's source and not a recording.** `sleeps.txt`
/// carries no agent-rotation section, and `tools/script-oracle/Program.cs` 424
/// sets `ChatThrottle` false on every harness, so no fixture line was taken with
/// the switch on; the figure is `ChatSleep`'s absence and not a read-off number,
/// for the reason the four region-say runs above give.
///
/// **It reddens on the unfixed frame, and measured.** Before the guard the
/// deferred diagnostic rode the throttled say and left 0.015 s on the start's
/// answer, which the first assertion below names; the pump would then run its
/// 30 s out against a clock it re-sets on every pass, so a 15 ms wake never
/// elapses and the script never reads `Waiting`.
#[test]
fn the_scene_permission_denial_does_not_park_with_the_chat_throttle_on() {
    let (mut run, outcome) = region_say_start(
        SLEEPS_ITEM_BASE + 48,
        "agent-rot-denied",
        AGENT_ROT_DENIED,
        true,
    );
    let sleep = region_say_sleep(&outcome);
    assert_eq!(
        sleep, 0.0,
        "the denial left {sleep} s of sleep on the start's answer, and the \
         pin's bare ShoutError returns without a ChatSleep (LSLSystemAPI.cs \
         21151, 658-662, 269-272)"
    );
    let state = run.pump_until(RunState::Waiting);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake, None,
        "the denial left the session at {wake:?} ms of sleep, and a scene \
         answer's bare diagnostic writes no sleep heap entry"
    );
    assert_eq!(
        name, "Waiting",
        "the denial left the script {name}; the pin's scheduler parks only on \
         RunState.Sleeping (PhloxExecutionScheduler.cs 1492-1495)"
    );
    assert_eq!(
        run.says(),
        vec![(DEBUG_CHANNEL, AGENT_ROT_DENIAL.as_bytes().to_vec())],
        "the denial's own diagnostic did not go out on DEBUG_CHANNEL"
    );
    run.drain();
}

/// The review's repro as a script: the permission denial and nothing after it,
/// so the session's state and wake answer for the diagnostic alone.
const AGENT_ROT_DENIED: &str =
    "default {\n    state_entry() {\n        llSetAgentRot(ZERO_ROTATION, 0);\n    }\n}\n";

/// The denial's text, byte for byte: `ShoutError`'s `Script error: ` prefix
/// (658-662 at Pin10) in front of the gate's own wording, which
/// `scene_agent_rot.rs` 90 spells and `agent_rot_replay.rs` 133 records for all
/// three of the pin's refused grant sections.
const AGENT_ROT_DENIAL: &str =
    "Script error: llSetAgentRot: script does not have PERMISSION_TRIGGER_ANIMATION";

/// **The wrapper half on the same road, and the control the fix has not passed
/// through.** `iwGetLinkInventoryCreator` over a name the selection holds
/// answers Halcyon's `ScriptShoutError` (`LSLSystemAPI.cs` 6039), which is
/// `ShoutError` and then `ChatSleep` (269-273 over 257-261) — so the same
/// deferred diagnostic that parks nothing above parks the 15 ms here. The rig's
/// one prim is the single root (`blank_part`'s `link_num` is 0, `xml_read.rs`
/// 1038), so the text carries no ` in link N` suffix (6039 against 6040) and
/// the rig's script row is the selection's only item, which the miss therefore
/// reaches.
///
/// **This run reads the same figure before and after the guard, and that is
/// what makes it the control.** With the transport unguarded the say writes
/// 0.015 and `scene_pause_entry`'s `setSleep` then replaces it with the answer's
/// own `sleep_ms`, so the wrapper's pause arrived twice over and the taller
/// figure won; with the transport guarded the answer's `sleep_ms` is the whole
/// pause. A fix that turned the switch off at the transport — the one this row's
/// guard could be mistaken for — passes the run above and fails here. The pair
/// is the shape `the_chat_after_the_denial_still_parks_with_the_chat_throttle_on`
/// carries for the shim's own two emitters.
///
/// **The expectation is the pin's source and not a recording**, for the reason
/// the run above gives, and the figure is the literal rather than
/// `crate::sleeps::CHAT_SLEEP_MS` for the reason the four region-say runs give:
/// a run that read the constant back would stay green at any value the constant
/// were retuned to.
#[test]
fn the_scene_wrapper_shout_still_parks_with_the_chat_throttle_on() {
    let (mut run, outcome) = region_say_start(
        SLEEPS_ITEM_BASE + 49,
        "link-creator-miss",
        LINK_CREATOR_MISS,
        true,
    );
    let sleep = region_say_sleep(&outcome);
    assert!(
        (sleep - 15.0 / 1000.0).abs() < 1e-6,
        "the run left {sleep} s of sleep, and the pin's ScriptShoutError rides \
         ChatSleep's 15 (LSLSystemAPI.cs 6039, 269-273, 257-261)"
    );
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(15),
        "the miss left the session at {wake:?} ms of sleep, and the wrapper is \
         the half that parks"
    );
    assert_eq!(name, "Sleeping", "the miss left the script {name}");
    assert_eq!(
        run.says(),
        vec![(DEBUG_CHANNEL, LINK_CREATOR_MISS_TEXT.as_bytes().to_vec())],
        "the miss's own diagnostic did not go out on DEBUG_CHANNEL, in Halcyon's \
         words for a single-root selection"
    );
    run.drain();
}

/// The wrapper's repro as a script: the miss and nothing after it.
const LINK_CREATOR_MISS: &str = "default {\n    state_entry() {\n        string c = iwGetLinkInventoryCreator(0, \"nope\");\n    }\n}\n";

/// The miss's text, byte for byte: `ShoutError`'s `Script error: ` prefix in
/// front of Halcyon's wording for a selection that is the single root part
/// (`LSLSystemAPI.cs` 6039 at Pin10), which `frame.rs` 29702-29706 builds and
/// `SceneAnswer::ValueDelayed`'s `sleep_ms` now carries as
/// `chat_sleep(self.chat_throttle)` at 29709.
const LINK_CREATOR_MISS_TEXT: &str = "Script error: No item named 'nope'";

/// **The text box's parse refusal, and the first of the four sites the guard
/// moved that no other run reads under the switch.** `llTextBox` over an avatar
/// text that is not a key answers the pin's `LSLError` at `LSLSystemAPI.cs`
/// 1782 — Halcyon's wording, which names `llDialog` and the pin keeps at 1781's
/// comment — and `LSLError` is `ScriptShoutError` (277 over 269-273),
/// `ShoutError` then `ChatSleep` (257-261). So the refusal shouts
/// `Script error: LSL Runtime Error: …` on DEBUG_CHANNEL and parks the 15 under
/// the switch, and `frame.rs`'s `scene_text_box` builds that answer's `sleep_ms`
/// as `chat_sleep(self.chat_throttle)` at 30930.
///
/// **Why this run exists and not a fifth replay of the inventory miss.** The
/// sites the guard moved besides this one are `scene_dialog`'s parse refusals
/// (`frame.rs` 30810-30816, the `refused` closure at 30814),
/// `scene_return_objects.rs`'s four codes (307) and its null item (321), and
/// none of them was read under the switch on anywhere:
/// `return_objects_replay.rs`'s rig parses `ChatThrottle = false` out of
/// `default_jolt_config`'s `[InWorldz.Phlox]` section, so its helpers keep
/// `sleep_ms: 0` and putting the value back to zero there kept every test
/// green, and the dialog family's runs share that rig's stance. A retune of
/// `chat_sleep` to zero, or an edit that dropped the field from one of them,
/// would therefore have reddened nothing. The three runs here — this one and
/// the dialog and return-objects refusals after it — are what reddens it now.
///
/// The mutation is what proves it rather than the reading: with `frame.rs`
/// 30930's `sleep_ms` put back to `0`, the crate's whole lib suite ran and
/// came back `5111 passed; 1 failed; 1 ignored`, the one failure being this
/// test and its assertion below reading `the run left 0 s of sleep`. No other
/// test in the suite saw the change. All four sites mutated at once — 307,
/// 30814, 30930 and 321 — read `5111 passed; 3 failed; 1 ignored`, the three
/// being this one, the dialog's and the return objects'; 321 is the site no
/// mutation reddens, and the run below records why.
///
/// The parse refusal is the site of the family that needs no scene state beyond
/// the door the scene opens with: the module gate (1779-1780) is passed or the
/// answer is the pin's silent `return`, and the refusal at 1782 runs before the
/// nil key's 1 s (1784) and before the send's own 1 s (1787), so nothing after
/// it is reached and the script's last statement is the call.
///
/// **The expectation is the pin's source and not a recording**, for the reason
/// the two runs above give — `sleeps.txt` carries no text-box section — and the
/// figure is the literal rather than `crate::sleeps::CHAT_SLEEP_MS` for the
/// reason the four region-say runs give: a run that read the constant back would
/// stay green at any value the constant were retuned to.
#[test]
fn the_text_box_parse_refusal_parks_with_the_chat_throttle_on() {
    let (mut run, outcome) = region_say_start(
        SLEEPS_ITEM_BASE + 50,
        "text-box-parse-refusal",
        TEXT_BOX_PARSE_REFUSED,
        true,
    );
    let sleep = region_say_sleep(&outcome);
    assert!(
        (sleep - 15.0 / 1000.0).abs() < 1e-6,
        "the run left {sleep} s of sleep, and the pin's LSLError rides \
         ChatSleep's 15 (LSLSystemAPI.cs 1782, 269-273, 257-261)"
    );
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(15),
        "the parse refusal left the session at {wake:?} ms of sleep, and the \
         wrapper is the half that parks"
    );
    assert_eq!(
        name, "Sleeping",
        "the parse refusal left the script {name}; the pin's scheduler parks \
         only on RunState.Sleeping (PhloxExecutionScheduler.cs 1492-1495)"
    );
    assert_eq!(
        run.says(),
        vec![(
            DEBUG_CHANNEL,
            TEXT_BOX_PARSE_REFUSAL_TEXT.as_bytes().to_vec()
        )],
        "the refusal's own diagnostic did not go out on DEBUG_CHANNEL, in the \
         wrapper's words for a key that does not parse"
    );
    run.drain();
}

/// The parse refusal as a script: the call and nothing after it, so the
/// session's state and wake answer for the diagnostic alone. The avatar text is
/// not a key, which is the one input 1782's `UUID.TryParse` refuses and the
/// refusal needs nothing else of the scene.
const TEXT_BOX_PARSE_REFUSED: &str =
    "default {\n    state_entry() {\n        llTextBox(\"not-a-key\", \"hi\", 0);\n    }\n}\n";

/// The refusal's text, byte for byte: `ShoutError`'s `Script error: ` prefix
/// (658-662 at Pin10) in front of `LSLError`'s `LSL Runtime Error: ` (277), in
/// front of Halcyon's wording for a key that does not parse, which names
/// `llDialog` and the pin keeps. `frame.rs`'s `lsl_runtime_shout` (30798-30800)
/// carries the first two legs and `scene_text_box` the third at 30931-30933.
const TEXT_BOX_PARSE_REFUSAL_TEXT: &str =
    "Script error: LSL Runtime Error: First parameter to llDialog needs to be a key";

/// **`llDialog`'s parse refusal, under the switch** — the second of the four
/// sites above, reached by a second call rather than the first's. The pin
/// raises the same `LSLError` here as at 1782 for the text box and with the
/// same wording, because Halcyon writes it once for `llDialog` and `llTextBox`
/// copies it (`LSLSystemAPI.cs` 1730, with 1781's comment naming the copy), so
/// the shout's text is `TEXT_BOX_PARSE_REFUSAL_TEXT`'s and the park is
/// `ChatSleep`'s 15 (269-273 over 257-261). The site is `scene_dialog`'s
/// `refused` closure, `frame.rs` 30810-30816, whose `sleep_ms` is
/// `chat_sleep(self.chat_throttle)` at 30814; the four refusals that closure
/// builds are 1730, 1731, 1739 and 1740, and this run takes the first.
///
/// Two gates stand ahead of it and the rig holds both: the owner's local id and
/// the part's row, the pin's null host at 1726-1728 returning `gone` — no
/// shout, no sleep — for either. The frame holds one part with one script row
/// under the key the drive carries, so `scene_owner_local` resolves and
/// `script_part` answers. The refusal runs before the button walk (1731-1744),
/// before the avatar's presence gate (1746-1747) and before the send's 1 s
/// (1775), so the script's last statement is the call and the session's state
/// and wake answer for the diagnostic alone.
///
/// **The expectation is the pin's source and not a recording**, for the reason
/// the runs above give — `sleeps.txt` carries no dialog section — and the
/// figure is the literal rather than `crate::sleeps::CHAT_SLEEP_MS` for the
/// reason the four region-say runs give.
#[test]
fn the_dialog_parse_refusal_parks_with_the_chat_throttle_on() {
    let (mut run, outcome) = region_say_start(
        SLEEPS_ITEM_BASE + 51,
        "dialog-parse-refusal",
        DIALOG_PARSE_REFUSED,
        true,
    );
    let sleep = region_say_sleep(&outcome);
    assert!(
        (sleep - 15.0 / 1000.0).abs() < 1e-6,
        "the run left {sleep} s of sleep, and the pin's LSLError at 1730 rides \
         ChatSleep's 15 (LSLSystemAPI.cs 269-273, 257-261)"
    );
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(15),
        "the parse refusal left the session at {wake:?} ms of sleep, and the \
         wrapper is the half that parks"
    );
    assert_eq!(
        name, "Sleeping",
        "the parse refusal left the script {name}; the pin's scheduler parks \
         only on RunState.Sleeping (PhloxExecutionScheduler.cs 1492-1495)"
    );
    assert_eq!(
        run.says(),
        vec![(
            DEBUG_CHANNEL,
            TEXT_BOX_PARSE_REFUSAL_TEXT.as_bytes().to_vec()
        )],
        "the refusal's own diagnostic did not go out on DEBUG_CHANNEL, in the \
         one wording Halcyon writes for llDialog and llTextBox copies"
    );
    run.drain();
}

/// The dialog's parse refusal as a script: the call and nothing after it. The
/// avatar text is not a key, the one input 1730's `UUID.TryParse` refuses; the
/// button list rides because the pin's signature takes one (1724-1726) and the
/// refusal runs before the walk reads it.
const DIALOG_PARSE_REFUSED: &str = "default {\n    state_entry() {\n        llDialog(\"not-a-key\", \"hi\", [\"a\"], 0);\n    }\n}\n";

/// **`llReturnObjectsByOwner`'s permission refusal, under the switch** — the
/// third of the sites above, and the only one of the three that is not a
/// dialog-family shout. The pin's `CheckReturnPermission` (14612-14623) reads
/// the script's grant bit and granter and answers `PERM_RETURN_OBJECTS`-less
/// with `ERR_RUNTIME_PERMISSIONS`; Halcyon's `finally` (14725-14735) then
/// shouts `LSLError` for the code and returns the code as it was, so the park
/// is `ChatSleep`'s 15 (269-273 over 257-261) and the site is
/// `scene_return_objects.rs`'s `return_objects_error` at 286-312, whose
/// `sleep_ms` is `crate::sleeps::chat_sleep(self.chat_throttle)` at 307.
///
/// The rig supplies the refusal's own condition rather than a scene state that
/// happens to fail: `Sleeps::open_with_ossl` builds its row with
/// `crate::xml::blank_item(1)` (`xml_read.rs` 1006-1032), which leaves
/// `perms_granter` nil and `perms_mask` `0`, so `check_return_permission`'s
/// first test — `host.mask & PERM_RETURN_OBJECTS == 0` — holds and the code is
/// `ERR_RUNTIME_PERMISSIONS` (-4, 77) with the pin's wording for it,
/// "No permissions to return objects". The call is the region scope (4,
/// `OBJECT_RETURN_REGION`) so that nothing past the permission is read; the
/// scope's own parse (14750-14751) and the parcel channel behind it are not
/// reached either.
///
/// **The sibling in the same file, `return_no_item` at 321, stays unwitnessed,
/// and that is measured rather than assumed.** Putting `sleep_ms: 0` at 307,
/// 30814, 30930 and 321 all at once and running the crate's whole lib suite
/// reddens exactly three tests — this one, the dialog's and the text box's —
/// reading `5111 passed; 3 failed; 1 ignored`, so 307, 30814 and 30930 are
/// each witnessed and 321 is witnessed by nothing. The reason it cannot be
/// reached from here is that `return_host` resolves in a region start: the
/// drive always carries its own part and its own item row, so the `None` arm
/// that answers the null item never runs, and the one place that does read it
/// (`return_objects_replay.rs`'s `return_null_item` fixture, 2562-2570, used as
/// the expected answer at 1573, 1591 and 1632) reads it over a rig whose config
/// sets `ChatThrottle = false`, where `chat_sleep` answers 0, the fixture's own
/// literal is 0 and a mutation to 0 changes nothing. Closing that gap needs a rig whose
/// part or row the store no longer holds, which is a harness of its own and
/// not an assertion added here.
///
/// **The expectation is the pin's source and not a recording**, for the reason
/// the runs above give, and the figure is the literal for the reason the four
/// region-say runs give.
#[test]
fn the_return_objects_permission_refusal_parks_with_the_chat_throttle_on() {
    let (mut run, outcome) = region_say_start(
        SLEEPS_ITEM_BASE + 52,
        "return-objects-permission",
        RETURN_OBJECTS_REFUSED,
        true,
    );
    let sleep = region_say_sleep(&outcome);
    assert!(
        (sleep - 15.0 / 1000.0).abs() < 1e-6,
        "the run left {sleep} s of sleep, and the pin's ReturnObjectsError rides \
         ChatSleep's 15 (LSLSystemAPI.cs 14725-14735, 269-273, 257-261)"
    );
    let state = run.pump_until(RunState::Sleeping);
    let (wake, name) = run.read(&state);
    assert_eq!(
        wake,
        Some(15),
        "the refusal left the session at {wake:?} ms of sleep, and the wrapper \
         is the half that parks"
    );
    assert_eq!(
        name, "Sleeping",
        "the refusal left the script {name}; the pin's scheduler parks only on \
         RunState.Sleeping (PhloxExecutionScheduler.cs 1492-1495)"
    );
    assert_eq!(
        run.says(),
        vec![(
            DEBUG_CHANNEL,
            RETURN_OBJECTS_PERMISSION_REFUSAL_TEXT.as_bytes().to_vec()
        )],
        "the refusal's own diagnostic did not go out on DEBUG_CHANNEL, in \
         Halcyon's wording for ERR_RUNTIME_PERMISSIONS"
    );
    run.drain();
}

/// The permission refusal as a script: the call and nothing after it. The
/// owner key is a well-formed non-nil uuid so the call reaches the grant
/// (14740-14744) rather than answering `ERR_MALFORMED_PARAMS` bare, and the
/// scope is the region's.
const RETURN_OBJECTS_REFUSED: &str = "default {\n    state_entry() {\n        llReturnObjectsByOwner(\
     \"00000000-0000-0000-0000-000000000001\", 4);\n    }\n}\n";

/// The refusal's text, byte for byte: `ShoutError`'s `Script error: ` prefix
/// (658-662 at Pin10) in front of `LSLError`'s `LSL Runtime Error: ` (277), in
/// front of Halcyon's fourth of the four codes' wordings (14725-14735).
/// `scene_return_objects.rs`'s `return_objects_error` carries the first two
/// legs at 308-310 and the third's match arm at 290.
const RETURN_OBJECTS_PERMISSION_REFUSAL_TEXT: &str =
    "Script error: LSL Runtime Error: No permissions to return objects";

/// The link wiring run's rig: the recording's one prim holding both of the
/// section's scripts, the sender first as `Sleeps.cs` rezzes them, the engine's
/// link switch as the case sets it, and the clock frozen.
///
/// The freeze carries its usual weight — a wake a drive leaves is read against
/// the clock it was set on — and nothing else is published from this side. The
/// receiver's depth is the thread's own: the run fills its queue with real
/// [`RegionEvent::TouchStart`] posts and each one is published as it lands
/// (`crates/ferroan-scripting/src/thread.rs`'s `publish_depth`), so the figure
/// the handler's depth read answers from is the one the section's touches left
/// and not a number this file wrote into the seam.
struct LinkWiring {
    frame: TerrainFrame,
    thread: Arc<ScriptThread>,
    part: Uuid,
    sender: Uuid,
    receiver: Uuid,
    sender_tx: Sender<RegionNote>,
    receiver_tx: Sender<RegionNote>,
    /// The region starts' notes, held for the run's duration as `Sleeps` holds
    /// its own channel and read by nothing here: the answer is this run's whole
    /// evidence.
    _notes: Vec<Receiver<RegionNote>>,
}

impl LinkWiring {
    fn open(throttle: bool) -> LinkWiring {
        let part = Uuid::from_u128(SLEEPS_PART);
        let mut prim = crate::xml::blank_part();
        prim.uuid = part;
        for tag in ["sender", "receiver"] {
            let mut row = crate::xml::blank_item(1);
            row.item_id = sleeps_script_item(tag);
            row.inv_type = INV_TYPE_LSL;
            row.asset_type = ASSET_TYPE_LSL_TEXT;
            row.name = tag.to_owned();
            row.running = true;
            prim.items.push(row);
        }
        let config = Config::parse(&format!(
            "[Startup]\nphysics = Jolt\n\n[InWorldz.Phlox]\nLinkMessageThrottle = {throttle}\n"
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
        thread
            .set_region_clock(Some(SLEEPS_T0))
            .expect("the clock freezes");
        let (sender_tx, sender_notes) = mpsc::channel();
        let (receiver_tx, receiver_notes) = mpsc::channel();
        LinkWiring {
            part,
            sender: sleeps_script_item("sender"),
            receiver: sleeps_script_item("receiver"),
            frame,
            thread,
            sender_tx,
            receiver_tx,
            _notes: vec![sender_notes, receiver_notes],
        }
    }

    /// The section's two starts, in the order `Sleeps.cs` rezzes them, and then
    /// the pump that leaves the receiver asleep — the state the pin's own pump
    /// waits for and whose comment names it: "The receiver stays asleep in its
    /// llSleep(600) on the frozen clock, so its queue holds every post." The
    /// wait is what makes the run's publication the last word on the figure:
    /// the receiver's drive has published its own by then, and under a frozen
    /// clock nothing drives it again.
    fn start(&mut self) {
        for (tag, item, tx) in [
            ("sender", self.sender, self.sender_tx.clone()),
            ("receiver", self.receiver, self.receiver_tx.clone()),
        ] {
            let record = RegionScriptItem {
                item_id: item,
                part_id: self.part,
                asset_id: Uuid::nil(),
            };
            let sink: RegionSink = Box::new(move |note| {
                let _ = tx.send(note);
            });
            let outcome = self
                .frame
                .start_region_script(
                    record,
                    sleeps_script(tag).as_bytes(),
                    true,
                    sink,
                    shipped_layout(),
                )
                .expect("the frame is running")
                .blocking_wait()
                .expect("the start answers");
            assert!(
                matches!(outcome, RegionScriptOutcome::Started { .. }),
                "the section's {tag} script did not start: {outcome:?}"
            );
        }
        let deadline = Instant::now() + SLEEPS_WAIT;
        loop {
            let report = self
                .thread
                .set_region_clock(Some(SLEEPS_T0))
                .expect("the pump runs");
            assert!(!report.capped, "the drain hit a cap");
            let state = self
                .thread
                .session_state(self.receiver)
                .expect("the state reads");
            if let Some(state) = &state
                && state.runstate == RunState::Sleeping
            {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the receiver never slept: {state:?}"
            );
            std::thread::sleep(SLEEPS_TICK);
        }
    }

    /// The section's touches on the receiver, posted the way the region posts a
    /// stimulus. [`ScriptThread::region_post`] is a round-trip and the thread
    /// publishes the depth as it queues each one, so when the last returns the
    /// receiver's queue holds all of them and the figure is live rather than the
    /// one its last drive left.
    ///
    /// The receiver is asleep in `llSleep(600.0)` behind an empty `touch_start`,
    /// so every post queues in the minimum-event-delay window and none is
    /// delivered: the pin's receiver is the same, which is why its queue at the
    /// section's second drive holds the touches alone (`Sleeps.cs`
    /// `RunLinkSection`).
    fn fill(&self, count: usize) {
        for _ in 0..count {
            self.thread
                .region_post(self.receiver, RegionEvent::TouchStart)
                .expect("the region holds the receiver's session");
        }
    }

    /// What the thread publishes for one item's event queue: the live figure
    /// the handler's depth read answers from.
    fn depth(&self, item: Uuid) -> Option<usize> {
        self.thread
            .shared_runtime()
            .queue_depth(SessionId::Item(item))
    }

    /// Let the thread finish the commands already submitted for one item. The
    /// command channel is in order and this is a round-trip on it, so every
    /// post a caller made before this — the fan-out's, which `post_link_message`
    /// submits without waiting — has been handled and published by the time it
    /// returns. It reads the session and drives nothing.
    fn settle(&self, item: Uuid) {
        self.thread
            .session_state(item)
            .expect("the region holds the session");
    }

    /// The section's own call on the frame's request channel — the bridge's
    /// shape, as `http_queue_pressure.rs`'s `park_call` and the link replay's
    /// `lom_scene_call` carry — from the sender's session with the arguments
    /// `sleeps.lsl`'s `sender` script passes: `LINK_SET`, 1, "ping" and the
    /// empty key.
    fn call(&self) -> SceneAnswer {
        let (tx, rx) = mpsc::channel();
        self.frame
            .request(Request::ScriptScene {
                call: SceneCall {
                    func: SCENE_MESSAGE_LINKED,
                    owner: SceneOwner::Part(self.part),
                    session: SessionId::Item(self.sender),
                    item: Some(self.sender),
                    args: SceneArgs {
                        ints: vec![SLEEPS_LINK_SET, 1],
                        texts: vec![b"ping".to_vec(), Vec::<u8>::new()],
                        ..SceneArgs::default()
                    },
                },
                reply: tx,
            })
            .expect("the frame is running");
        rx.recv_timeout(SLEEPS_WAIT)
            .expect("the frame did not answer")
    }
}

/// The link section's two drives, read through the handler's own depth read with
/// the receiver's queue filled by real event posts.
///
/// The pressed drive is the section's second: sixty-three touches on a receiver
/// asleep behind an empty `touch_start` leave its queue at the recording's
/// `receiver-queue 63`, and the sender's `llMessageLinked` leaves the recording's
/// 50 ms. What the run witnesses is the handler's side of that seam — the switch,
/// the receiver list the pin's `ScriptItemsIn` builds under a bound of Ferroan's
/// own, and the depth read behind it — so a handler that dropped any of the three
/// answers the void where the recording says the sender sleeps.
///
/// The control is the section's first, read here as the same call before anything
/// is posted: the receiver's queue is the thread's published 0, whose free space
/// is the pin's 1.0 for an empty queue, so the walk finds no low receiver and
/// answers the void — the recording's `drive 1 wake none`.
///
/// The run reads the figure back as well. The fan-out posts a `LINK_MESSAGE` to
/// every script in the prim and this receiver declares no `link_message` handler,
/// so the pin's queue drops it before it takes one (`FindEventHandler` null,
/// `PhloxExecutionScheduler.cs` 1810-1813) and its sixty-three are the touches
/// alone. [`LinkWiring::settle`] makes that reading exact rather than a race: the
/// depth is 63 with the drop and 64 without it, the window's own `admits` having
/// let the sixty-fourth in.
///
/// The states the section records are the session's own and not this run's, which
/// reads the answer and drives the session no further. The switch's off control
/// carries no recorded line, the recording running every throttle on, and is the
/// pin's own first test: `LinkMessageBackPressure` returns before the walk
/// without `LinkMessageThrottle` (`LSLSystemAPI.cs` 312 at Pin10).
#[test]
fn the_link_back_pressure_reads_the_receiver_s_live_queue_depth() {
    let depth: usize = sleeps_figure("link", "receiver-queue ")
        .parse()
        .unwrap_or_else(|error| panic!("the recording's receiver queue is not a count: {error}"));
    let want_ms =
        link_wake("drive 2 wake ").expect("the recording names no wake for the pressed drive");
    assert_eq!(
        link_wake("drive 1 wake "),
        None,
        "the recording's control drive sleeps, so this run's control would witness nothing"
    );

    // The pressed drive: the section's sixty-three on the receiver, filled
    // through event posts, with the sender's own item beside it at the empty
    // queue its own drive published.
    let mut run = LinkWiring::open(true);
    run.start();
    assert_eq!(
        run.depth(run.receiver),
        Some(0),
        "the receiver's queue was not empty before the section posted to it"
    );
    run.fill(depth);
    assert_eq!(
        run.depth(run.receiver),
        Some(depth),
        "the receiver's queue did not hold the {} touches the section posted",
        depth
    );
    match run.call() {
        SceneAnswer::ValueDelayed {
            value,
            sleep_ms,
            shout: None,
        } => {
            assert_eq!(
                u64::from(sleep_ms),
                want_ms,
                "the link call with the receiver at {depth} did not leave the recording's \
                 {want_ms} ms"
            );
            assert!(
                matches!(value, SceneValue::Void),
                "the pressed call answered {value:?} beside its sleep"
            );
        }
        other => panic!(
            "the link call with the receiver at {depth} answered {other:?}, not the \
             recording's {want_ms} ms of sleep"
        ),
    }
    // The fan-out's own message has been handled by now, and the queue is still
    // the touches' count: the pin drops a `LINK_MESSAGE` a receiver declares no
    // handler for, and so does this.
    run.settle(run.receiver);
    assert_eq!(
        run.depth(run.receiver),
        Some(depth),
        "the receiver kept the fan-out's unhandled LINK_MESSAGE beside its {depth} \
         touches, which the pin's queue drops before it takes one"
    );

    // The control: the same call with the receiver's queue empty, the
    // recording's `drive 1`.
    let mut run = LinkWiring::open(true);
    run.start();
    assert_eq!(
        run.call(),
        SceneAnswer::Value(SceneValue::Void),
        "the link call before the section queued anything did not answer the void"
    );

    // The switch's off control: the same sixty-three with the engine's switch
    // off, where the pin returns before the walk.
    let mut run = LinkWiring::open(false);
    run.start();
    run.fill(depth);
    assert_eq!(
        run.call(),
        SceneAnswer::Value(SceneValue::Void),
        "the link back-pressure ran with the engine's switch off"
    );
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
///
/// **One pause and not eleven at this door, and the eleven are served at the
/// held door instead (Q275's third ruling).** The review's regression case for a
/// remotely loaded script is ten whispers and then `llSay(0, "done")` with the
/// switch on, all eleven lines heard in order. It no longer reaches this door:
/// `llRemoteLoadScriptPin` posts a job the region's worker starts through
/// `TerrainFrame::start_remote_load_script`, the held `StartRegionScript` whose
/// session parks on each pause and whose drives the script thread's scheduler
/// runs on, so the eleven lines are served and the copy is still alive after
/// its `state_entry`. Written at this door it still does not pass — the door
/// answers `Exec(Engine("state_entry did not finish"))`, the refusal at
/// `executor.cpp` 11209, because each pause costs one of the eight windows the
/// loop at `executor.cpp` 11137 opens and eleven statements that each write a
/// sleep need twelve — and that is the shape a one-shot run has: it keeps no
/// session, so nothing can resume a handler a pause parked, and serving the
/// sleep the way this run does is what lets the handler past the statement
/// after it without making the pause free. The eight-window bound stands for
/// the test callers this door now has; every production door is a held one.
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
