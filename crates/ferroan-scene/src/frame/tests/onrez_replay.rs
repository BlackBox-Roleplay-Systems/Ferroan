// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q450b's rez-start recording against the pin:
//! `fixtures/script-oracle/onrez.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the rez door — [`TerrainFrame::start_rez_script`],
//! the entry the region's rez worker runs for a rezzed object's scripts
//! (Q450b) — and through the region-start door for the contrast section.
//!
//! The recording holds five sections. Every one runs the pin's own door,
//! `group.CreateScriptInstances(startParam, postOnRez, engine, stateSource)`:
//! the agent-inventory rez at `InventoryAccessModule.cs` 1114 (`0, true,
//! engine, 1`) for four of them, and the fresh region start at
//! `Scene.Inventory.cs` 75 (`0, false, engine, 0`) for the fifth. The
//! replay drives the same split: the four rez sections through
//! `start_rez_script` with the recorded parameter, the region-start section
//! through `start_region_script`.
//!
//! - `rez-order`: the pin's post order — `state_entry`, then `on_rez` with
//!   the load's parameter (`PhloxExecutionScheduler.cs` 536-549 at Pin10) —
//!   and no changed: `ArrivalChange`'s default for `NewRez` is 0 (619-638),
//!   so the pin posts no changed even with the handler.
//! - `rez-param`: the same door with the start parameter 7 — the value
//!   `CarriedStateTests.cs` 85's take-and-rez asserts — which the instance
//!   keeps for `llGetStartParameter` (Q508's read; SVC-2251 does not persist
//!   it). A binding that hard-coded 0 answers this section with something
//!   else.
//! - `rez-no-handler`: the load posts `on_rez` whether or not the state has
//!   the handler (542-549 carries no `FindEvent` gate), and the delivery
//!   drops the post where no handler takes it (ProcessEventQueue's
//!   FindEventHandler null, ~1810). The pin's `ON_REZ dropped` line's
//!   counterpart here is the start record's queued-`on_rez`-without-ran
//!   pair: the post went out, nothing ran, and this section's trace carries
//!   no dropped event.
//! - `rez-state-change`: `state_entry` changes state, and the pin's
//!   `OnStateChange` clears the script's queue and drops the pending posts
//!   with them (3082-3113), so the `on_rez` post is dropped and the new
//!   state's `state_entry` is what runs. The pin's `STATE_EXIT dropped`
//!   line's counterpart is the drive's own dropped completion — Q245's
//!   state-change drop, which the ran list keeps in the pin's place — while
//!   the engine still pends no `state_exit` the departing state does not
//!   handle, and the ran trace holds the line as its missing `StateExit`.
//! - `region-start`: the contrast the two doors make in one recording: the
//!   same script, no `on_rez` post at all, and the arrival change
//!   `CHANGED_REGION_START` 0x400 posted because the state has the handler.
//!
//! The replay's part is a runtime part — the layer the frame's own rez
//! inserts a rezzed object into — so the handler's re-read answers from the
//! runtime set, as it does for the worker's seeds. The says are compared
//! byte for byte in order, the event lines against the drive's ran trace
//! under the mapping above, and the queued facts against the start record
//! the thread keeps for the session.

use super::*;
use ferroan_scripting::{CHANGED_REGION_START, RanEvent, RegionNote, RegionStart};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const ONREZ_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and its last note.
const ONREZ_WAIT: Duration = Duration::from_secs(60);

/// The replay's one part and its local id, on every section's own frame.
/// The recording carries no part uuid — the pin's harness draws one — and
/// the item and asset keys are what the two runs share.
const ONREZ_PART: u128 = 0x450b_1001;
const ONREZ_LOCAL_ID: u32 = 0x450b_2001;

/// One recorded section. The optional fields are what the section's lines
/// carry; `the_onrez_recording_is_what_the_row_names` asserts which ones
/// each must hold.
struct OnRezSection {
    name: String,
    engine: Option<String>,
    script: Option<String>,
    asset: Option<String>,
    item: Option<String>,
    /// The door's three facts as passed: start parameter, `PostOnRez` and
    /// the state source.
    door: Option<(i32, bool, i32)>,
    started: Option<i32>,
    /// The tap's completion log, in order: the event type and whether its
    /// handler ran.
    events: Vec<(String, bool)>,
    /// Each ON_REZ post's own argument, in post order.
    on_rez_args: Vec<i32>,
    /// Each CHANGED post's mask, in post order.
    changed_masks: Vec<i32>,
    says: Vec<(i32, Vec<u8>)>,
    state: Option<String>,
    queue: Option<usize>,
}

impl OnRezSection {
    /// The recorded asset key, parsed.
    fn asset(&self) -> Uuid {
        Uuid::parse_str(
            self.asset
                .as_deref()
                .unwrap_or_else(|| panic!("the {} section records no asset key", self.name)),
        )
        .expect("the recorded asset is a key")
    }

    /// The recorded item key, parsed.
    fn item(&self) -> Uuid {
        Uuid::parse_str(
            self.item
                .as_deref()
                .unwrap_or_else(|| panic!("the {} section records no item key", self.name)),
        )
        .expect("the recorded item is a key")
    }

    /// The recorded door: start parameter, `PostOnRez`, state source.
    fn door(&self) -> (i32, bool, i32) {
        self.door
            .unwrap_or_else(|| panic!("the {} section records no door", self.name))
    }

    /// The recorded script hash.
    fn script_hash(&self) -> &str {
        self.script
            .as_deref()
            .unwrap_or_else(|| panic!("the {} section records no script hash", self.name))
    }

    /// The recording's `ran` lines, in order: the events whose handlers ran.
    fn ran_lines(&self) -> Vec<&str> {
        self.events
            .iter()
            .filter(|(_, ran)| *ran)
            .map(|(what, _)| what.as_str())
            .collect()
    }

    /// Whether the recording ran one event's handler.
    fn ran(&self, what: &str) -> bool {
        self.events.iter().any(|(name, ran)| name == what && *ran)
    }
}

/// The recording, its digest and its three input files, every tie checked:
/// the digest over the recording and the pin.
fn onrez_recording() -> Vec<OnRezSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/onrez.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/onrez.sha256");
    assert_eq!(
        onrez_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<OnRezSection> = Vec::new();
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("an onrez.txt line has no key: {line}"));
        match key {
            "pin" => assert_eq!(rest, ONREZ_PIN, "onrez.txt is not at the pin"),
            "section" => {
                sections.push(OnRezSection {
                    name: rest.to_owned(),
                    engine: None,
                    script: None,
                    asset: None,
                    item: None,
                    door: None,
                    started: None,
                    events: Vec::new(),
                    on_rez_args: Vec::new(),
                    changed_masks: Vec::new(),
                    says: Vec::new(),
                    state: None,
                    queue: None,
                });
                sections.last_mut().expect("a section was pushed").name = rest.to_owned();
            }
            "engine" => {
                assert_eq!(
                    rest, "InWorldz.Phlox",
                    "onrez.txt was not recorded on the pinned Phlox engine"
                );
                current(&mut sections).engine = Some(rest.to_owned());
            }
            "script" => current(&mut sections).script = Some(rest.to_owned()),
            "asset" => current(&mut sections).asset = Some(rest.to_owned()),
            "item" => current(&mut sections).item = Some(rest.to_owned()),
            "door" => {
                let mut words = rest.split(' ');
                let start_param: i32 = words
                    .next()
                    .and_then(|word| word.parse().ok())
                    .unwrap_or_else(|| panic!("the door has no start parameter: {line}"));
                let post_on_rez = match words.next() {
                    Some("true") => true,
                    Some("false") => false,
                    other => panic!("the door's PostOnRez is not a boolean: {other:?}"),
                };
                let state_source: i32 = words
                    .next()
                    .and_then(|word| word.parse().ok())
                    .unwrap_or_else(|| panic!("the door has no state source: {line}"));
                assert!(
                    words.next().is_none(),
                    "the door line has extra words: {line}"
                );
                current(&mut sections).door = Some((start_param, post_on_rez, state_source));
            }
            "started" => {
                let count: i32 = rest
                    .parse()
                    .unwrap_or_else(|error| panic!("the started count is not a number: {error}"));
                current(&mut sections).started = Some(count);
            }
            "event" => {
                let (what, ran) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("an event line has no verdict: {line}"));
                let ran = match ran {
                    "ran" => true,
                    "dropped" => false,
                    other => panic!("an event line's verdict is neither ran nor dropped: {other}"),
                };
                current(&mut sections).events.push((what.to_owned(), ran));
            }
            "on-rez-arg" => {
                let value: i32 = rest
                    .parse()
                    .unwrap_or_else(|error| panic!("the on-rez argument is not a number: {error}"));
                current(&mut sections).on_rez_args.push(value);
            }
            "changed-mask" => {
                let mask: i32 = rest
                    .parse()
                    .unwrap_or_else(|error| panic!("the changed mask is not a number: {error}"));
                current(&mut sections).changed_masks.push(mask);
            }
            "said" => {
                let (channel, hex) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a said line has no hex: {line}"));
                let channel: i32 = channel
                    .parse()
                    .unwrap_or_else(|error| panic!("the said channel is not a number: {error}"));
                current(&mut sections).says.push((channel, onrez_hex(hex)));
            }
            "state" => current(&mut sections).state = Some(rest.to_owned()),
            "queue" => {
                let count: usize = rest
                    .parse()
                    .unwrap_or_else(|error| panic!("the queue count is not a number: {error}"));
                current(&mut sections).queue = Some(count);
            }
            other => panic!("onrez.txt holds an unrecognised {other} line: {line}"),
        }
    }
    sections
}

/// The section the lines after a `section` line belong to.
fn current(sections: &mut [OnRezSection]) -> &mut OnRezSection {
    sections
        .last_mut()
        .expect("an onrez.txt line before any section")
}

fn onrez_hex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is hex"))
        .collect()
}

fn onrez_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The frame the replay drives ──────────────────────────────────────────────

/// The section's script source, from the input file the set writes: the
/// recording's `script` line is the hash of exactly these bytes, and the
/// replay runs them.
fn onrez_source(section: &str) -> &'static [u8] {
    match section {
        "rez-order" | "rez-param" | "region-start" => {
            include_bytes!("../../../../../fixtures/script-oracle/onrez-all.lsl")
        }
        "rez-no-handler" => {
            include_bytes!("../../../../../fixtures/script-oracle/onrez-bare.lsl")
        }
        "rez-state-change" => {
            include_bytes!("../../../../../fixtures/script-oracle/onrez-state.lsl")
        }
        other => panic!("the replay knows no source for {other}"),
    }
}

/// A frame with no admitted groups: the replay's part is a runtime part,
/// the layer the frame's own rez inserts a rezzed object into.
fn onrez_frame() -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(Vec::new()),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
            .expect("the region ini parses"),
    )
    .expect("the frame opens")
}

/// Insert the replay's part into the frame's runtime set, the way the rez
/// inserts it (`rez_inventory`'s own lines: the clamp, the linkset, the rez
/// update and the rezzed flags), holding the recorded item under the
/// recorded keys.
fn insert_rezzed_part(frame: &TerrainFrame, section: &OnRezSection) {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(ONREZ_PART);
    part.local_id = ONREZ_LOCAL_ID;
    part.owner_id = Uuid::from_u128(ONREZ_PART);
    let mut row = crate::xml::blank_item(1);
    row.item_id = section.item();
    row.asset_id = section.asset();
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part.parent_id = 0;
    frame.objects.clamp_new_part(&mut part);
    let linkset = LinksetPermissions::from_parts(&part, &[]);
    // The rez passes the update's `Result` through to the insert as it is
    // (`rez_inventory`'s own line), so the replay does too.
    let update = StoredPrimUpdate::from_rez(&part, &linkset, ONREZ_LOCAL_ID, false);
    let flags = crate::stored_scene::rezzed_update_flags(&part);
    frame.objects.insert_runtime(part, update, flags, false);
}

/// What one section's drive produced: the frame's answer, the notes the
/// sink carried, and the session's own record the thread keeps.
struct Driven {
    outcome: RegionScriptOutcome,
    notes: Vec<RegionNote>,
    record: RegionStart,
}

/// Drive one recorded section through the door it recorded: the four rez
/// sections through [`TerrainFrame::start_rez_script`] with the recorded
/// start parameter, the region-start section through
/// [`TerrainFrame::start_region_script`]. The door's state source and the
/// two entries are one split: `NewRez` (1) posts the `on_rez` with no
/// arrival change, and `RegionStart` (0) posts the arrival change and no
/// `on_rez`.
fn drive_section(section: &OnRezSection) -> Driven {
    let frame = onrez_frame();
    insert_rezzed_part(&frame, section);
    let source = onrez_source(&section.name);
    assert_eq!(
        onrez_sha256(source),
        section.script_hash(),
        "the {} section is not the recording of this source",
        section.name
    );
    let (start_param, post_on_rez, state_source) = section.door();
    let item = RegionScriptItem {
        item_id: section.item(),
        part_id: Uuid::from_u128(ONREZ_PART),
        asset_id: section.asset(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = if state_source == 1 {
        assert!(post_on_rez, "the {} door is neither door", section.name);
        // The agent-inventory rez's door: the post and the parameter.
        frame
            .start_rez_script(item, source, true, sink, shipped_layout(), start_param)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answered")
    } else {
        // The region start's door: the arrival change, no post. The
        // recording ties the two: a region-start section carries
        // `PostOnRez` false and the state source 0.
        assert!(!post_on_rez, "the {} door is neither door", section.name);
        frame
            .start_region_script(item, source, true, sink, shipped_layout())
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answered")
    };
    let mut notes = Vec::new();
    let mut wait = ONREZ_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = Duration::from_millis(250);
    }
    // The session's own record, for the queued facts the outcome does not
    // carry: the post the load raised and the drop left without a run.
    let thread = frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread");
    let record = thread
        .region_state(item.item_id)
        .expect("the session reads")
        .unwrap_or_else(|| panic!("the {} section holds no session", section.name));
    Driven {
        outcome,
        notes,
        record,
    }
}

/// The say lines the sink carried, in order.
fn onrez_says(notes: &[RegionNote]) -> Vec<HostSay> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// The trace's event under the pin's name, for the comparison against the
/// recording's `event` lines. An event the recording has no line for fails
/// here: the replay compares the whole trace, not a subset of it.
fn ran_event_name(event: &RanEvent) -> &'static str {
    match event {
        RanEvent::StateEntry => "STATE_ENTRY",
        RanEvent::StateExit => "STATE_EXIT",
        RanEvent::Changed => "CHANGED",
        RanEvent::OnRez => "ON_REZ",
        other => panic!("the trace carries {other:?}, which the recording has no line for"),
    }
}

/// Replay one recorded section against the frame: the door started the one
/// script and settled, the says match byte for byte in order, the ran trace
/// matches the recording's `ran` lines in order, the dropped lines read as
/// the record's queued-without-ran pair (`ON_REZ`) or the trace's missing
/// entry (the rest), and the queued facts and the posts' arguments match
/// the door.
fn replay_section(section: &OnRezSection) {
    let Driven {
        outcome,
        notes,
        record,
    } = drive_section(section);
    let (start_param, post_on_rez, _state_source) = section.door();

    // The door started the one script, and the start settled.
    assert_eq!(
        section.started,
        Some(1),
        "the {} section did not start one script",
        section.name
    );
    assert_eq!(section.state.as_deref(), Some("Waiting"));
    // The script's queue is empty once it settles; Ferroan's counterpart
    // is `finished`: no pending event, no handler in flight, no sleep. The
    // recording holds the pin's own read of it.
    assert_eq!(
        section.queue,
        Some(0),
        "the {} section left a queue",
        section.name
    );

    let (ran_state_entry, ran_changed, ran_on_rez, says, finished, sleep, truncated) =
        match &outcome {
            RegionScriptOutcome::Started {
                ran_state_entry,
                ran_changed,
                ran_on_rez,
                says,
                says_truncated,
                sleep,
                finished,
            } => (
                *ran_state_entry,
                *ran_changed,
                *ran_on_rez,
                says,
                *finished,
                *sleep,
                *says_truncated,
            ),
            other => panic!("the {} section did not start: {other:?}", section.name),
        };
    assert!(finished, "the {} section did not finish", section.name);
    assert!(!truncated);
    assert_eq!(sleep, 0.0);

    // The says, byte for byte, in order.
    let got = onrez_says(&notes);
    assert_eq!(
        got.len(),
        section.says.len(),
        "the {} section said {} lines, the pin recorded {}",
        section.name,
        got.len(),
        section.says.len()
    );
    for (index, (got, want)) in got.iter().zip(&section.says).enumerate() {
        assert_eq!(
            got.channel, want.0,
            "the {} section's line {index} is on channel {}",
            section.name, got.channel
        );
        assert_eq!(
            &got.message,
            &want.1,
            "the {} section's line {index}: Ferroan says {:?}, the pin recorded {:?}",
            section.name,
            String::from_utf8_lossy(&got.message),
            String::from_utf8_lossy(&want.1)
        );
    }
    // The outcome's says are the drive's own copy of the same lines.
    assert_eq!(says.len(), section.says.len());

    // The ran trace against the recording's `ran` lines, in order: the
    // post order reads off both. The drive's list carries the pin's dropped
    // completions as `(event, false)` pairs (Q245), and the comparison is
    // the recording's ran lines — the events whose handlers ran — so the
    // trace reads the completed entries only; the drops are held below, the
    // ON_REZ post as the record's queued-without-ran pair and the rest as
    // this trace's missing entry.
    let trace: Vec<&str> = record
        .ran
        .iter()
        .filter(|(_, ran)| *ran)
        .map(|(event, _)| ran_event_name(event))
        .collect();
    assert_eq!(
        trace,
        section.ran_lines(),
        "the {} section's trace is not the recording's order",
        section.name
    );
    assert_eq!(ran_state_entry, section.ran("STATE_ENTRY"));
    assert_eq!(ran_changed, section.ran("CHANGED"));
    assert_eq!(ran_on_rez, section.ran("ON_REZ"));
    assert_eq!(ran_state_entry, record.ran_state_entry);
    assert_eq!(ran_changed, record.ran_changed);
    assert_eq!(ran_on_rez, record.ran_on_rez);

    // The dropped lines. `ON_REZ dropped` — the post the load raised with
    // and no handler took — reads as the record's queued-without-ran pair,
    // the post leaving the session without a ran entry; the rest read as
    // the drive's dropped completion in the ran list — the state change's
    // STATE_EXIT, which Q245's trace keeps in the pin's place — and as this
    // trace's missing entry, the engine pending no event the state does not
    // handle.
    for (what, ran) in &section.events {
        if *ran {
            continue;
        }
        match what.as_str() {
            "ON_REZ" => {
                assert!(
                    record.queued_on_rez,
                    "the {} section dropped an on_rez the load never posted",
                    section.name
                );
                assert!(!record.ran_on_rez);
            }
            other => {
                assert!(
                    !trace.contains(&other),
                    "the {} section's trace ran {other}, the recording dropped it",
                    section.name
                );
                assert!(
                    record
                        .ran
                        .iter()
                        .any(|(event, completed)| !*completed && event.to_string() == other),
                    "the {} section's drive recorded no {other} drop for the pin's trace to hold",
                    section.name
                );
            }
        }
    }

    // The queued facts, per the door.
    assert!(record.queued_state_entry);
    if post_on_rez {
        assert!(
            record.queued_on_rez,
            "the {} section's load posts on_rez",
            section.name
        );
        assert!(
            !record.queued_changed,
            "the NewRez arrival change is 0: no changed is posted"
        );
        // The load posts `on_rez` once, carrying the door's parameter —
        // ran or dropped alike, the post's argument is the parameter.
        assert_eq!(section.on_rez_args, vec![start_param]);
        assert!(section.changed_masks.is_empty());
    } else {
        assert!(!record.queued_on_rez, "a region start posts no on_rez");
        assert!(
            record.queued_changed,
            "the region start's arrival change is posted with the handler"
        );
        assert!(section.on_rez_args.is_empty());
        // The mask the pin posted is Ferroan's own region-start change.
        assert_eq!(section.changed_masks, vec![CHANGED_REGION_START]);
    }
}

// ── The tests ────────────────────────────────────────────────────────────────

/// What the row names, on the recording's side: the five sections in the
/// oracle's order, the two doors' shapes, the one script each section
/// started, the settled state and the empty queue, the asset keys distinct
/// (one per section, the bytecode-cache key), and each section's script
/// hash the hash of its input file.
#[test]
fn the_onrez_recording_is_what_the_row_names() {
    let sections = onrez_recording();
    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "rez-order",
            "rez-param",
            "rez-no-handler",
            "rez-state-change",
            "region-start",
        ],
        "the recording's sections are not the row's five"
    );

    let mut assets = Vec::new();
    for section in &sections {
        assert_eq!(section.engine.as_deref(), Some("InWorldz.Phlox"));
        assert_eq!(
            section.started,
            Some(1),
            "the {} section started something other than one script",
            section.name
        );
        assert_eq!(section.state.as_deref(), Some("Waiting"));
        assert_eq!(section.queue, Some(0));
        assets.push(section.asset().to_string());
        // Each section's hash is its input file's: the three sources the
        // set writes, tied by name the way `onrez_source` reads them.
        let source = onrez_source(&section.name);
        assert_eq!(
            onrez_sha256(source),
            section.script_hash().to_owned(),
            "the {} section's script is not its input file",
            section.name
        );
    }
    let mut distinct: Vec<&String> = assets.iter().collect();
    distinct.sort();
    distinct.dedup();
    assert_eq!(
        distinct.len(),
        5,
        "two sections share an asset key: {assets:?}"
    );

    // The doors: the four rez sections carry the agent-inventory door's
    // shape — `PostOnRez` true, the state source `NewRez` — with the
    // parameter section's 7 against the door's 0; the region-start section
    // the other door.
    for section in &sections {
        let (start_param, post_on_rez, state_source) = section.door();
        if section.name == "region-start" {
            assert_eq!(
                (start_param, post_on_rez, state_source),
                (0, false, 0),
                "the region-start section is not the region start's door"
            );
        } else {
            assert!(
                post_on_rez,
                "the {} door does not post on_rez",
                section.name
            );
            assert_eq!(state_source, 1, "the {} door is not a NewRez", section.name);
            assert_eq!(
                start_param,
                if section.name == "rez-param" { 7 } else { 0 },
                "the {} section's parameter is not the door's",
                section.name
            );
        }
    }
}

#[test]
fn the_rez_order_section_replays() {
    let sections = onrez_recording();
    replay_section(
        sections
            .iter()
            .find(|section| section.name == "rez-order")
            .expect("the rez-order section"),
    );
}

#[test]
fn the_rez_param_section_replays() {
    let sections = onrez_recording();
    replay_section(
        sections
            .iter()
            .find(|section| section.name == "rez-param")
            .expect("the rez-param section"),
    );
}

#[test]
fn the_rez_no_handler_section_replays() {
    let sections = onrez_recording();
    replay_section(
        sections
            .iter()
            .find(|section| section.name == "rez-no-handler")
            .expect("the rez-no-handler section"),
    );
}

#[test]
fn the_rez_state_change_section_replays() {
    let sections = onrez_recording();
    replay_section(
        sections
            .iter()
            .find(|section| section.name == "rez-state-change")
            .expect("the rez-state-change section"),
    );
}

#[test]
fn the_region_start_section_replays() {
    let sections = onrez_recording();
    replay_section(
        sections
            .iter()
            .find(|section| section.name == "region-start")
            .expect("the region-start section"),
    );
}
