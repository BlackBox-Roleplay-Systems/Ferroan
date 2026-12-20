// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q530's six inertia calls (the G18.1 Inertia row) against the pin:
//! `fixtures/script-oracle/inertia.txt`, written by `tools/script-oracle` from
//! a real Phlox engine on the Tranquillity pin, replayed here — the three
//! part sections through the Ferroan frame on the region-start path (the
//! entry the production region start runs, as the scale replay), the gate
//! section through the script thread's own region start.
//!
//! The recording's condition is the actor-less one: the oracle harness's
//! scene never holds a physics actor (`SceneObjectGroup.cs` 6547-6571's read
//! branch tests the group's actor, and the harness has none), so
//! `osGetInertiaData` answers the pin's computed branch — mass 0, the centre
//! the root's position turned by the conjugate of its rotation, zero
//! inertia, zero rotation — and every write is proved through the stored
//! `PhysicsInertia` field read beside the run. The replay's frames carry the
//! same condition the only way a frame can: the region's `CollidablePrims`
//! is off, so no part is placed in the worker and every `scene_prim_states`
//! read answers `None` — the states-less computed branch, the recorded one
//! exactly. With the shipped `CollidablePrims` on, the worker would hold a
//! static body for every part and answer its own floored mass (the Q573
//! test `a_get_on_a_linked_member_reads_the_merged_group_through_the_worker`
//! pins that live reading), which is not the condition this recording is of.
//!
//! The sections and what each proves:
//!
//! - root: the actor-less part. The get's said line is the script's own
//!   exact text — the list's length, every element's `llGetListEntryType`
//!   code, the mass, the centre, the inertia and the rotation element as its
//!   `llRot2Angle` — said byte for byte. Between the runs the five writes
//!   with their guard attempts, the box, sphere and cylinder shapes (the
//!   cylinder the three-float call the row waited on), the zero quaternion's
//!   normalization and the clear, each proved by the field read after it:
//!   the stored mass, centre, scaled inertia and normalized rotation, all
//!   eleven floats compared bitwise against the pin's.
//! - physical: the same part with `PrimFlags.Physics` and still no actor, so
//!   the pin's read branch fails on the null actor alone and the get lines
//!   are the root section's byte for byte, while the write still stores.
//! - linkset: a root and a child in one linked group, the script in the
//!   child. The pin's `m_host?.ParentGroup` writes the root's field; the
//!   replay reads both parts' stored overrides after the run — the root
//!   carries the value and the child stays clear.
//! - gate: the master switch off (`[OSSL] AllowOSFunctions=false`), the
//!   kill the pin's bare `OsslCheck()` throws, the script's marker say and
//!   the shout beside it. The gate refuses before the scene call — the
//!   generated dispatch arm runs it first — so this section replays through
//!   the script thread alone, without the frame's bridge ever being reached.
//!
//! The eight `.lsl` inputs are the scripts the recording is of; every run's
//! `script` line ties it to its input by hash, and `inertia.sha256` covers
//! the recording.

use super::*;
use ferroan_scripting::{CHANGED_REGION_START, RegionNote, ScheduleError, StartRouting};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const INERTIA_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The gate replay's quiet window, and the replay's sink collection window:
/// the notes arrive with the start's own drive, so this much silence after
/// the last one proves nothing more is coming.
const INERTIA_SETTLE: Duration = Duration::from_millis(500);

/// The recorded part ids of the replay, distinct per section, and the base
/// item id of each section's runs: the part carries one running LSL item
/// per run, as the oracle's `RezScriptInto` rezzes one per run, and the
/// script thread holds an instance by its item id — a run's item is the
/// base plus the run's ordinal, and the two get runs of a section take two.
const INERTIA_ROOT_UUID: u128 = 0x4330_0001;
const INERTIA_PHYSICAL_UUID: u128 = 0x4330_0002;
const INERTIA_CHILD_UUID: u128 = 0x4330_0003;
const INERTIA_ITEM_ROOT: u128 = 0x4330_0010;
const INERTIA_ITEM_PHYSICAL: u128 = 0x4330_0020;
const INERTIA_ITEM_CHILD: u128 = 0x4330_0030;
const INERTIA_ITEM_GATE: u128 = 0x4330_0041;

/// The part's world position, as the oracle places it (Program.cs `PrimAt`).
/// The computed branch's centre is this position turned by the conjugate of
/// the root's identity rotation and negated, so the recording's centre line
/// fails if the replayed part sits anywhere else.
const INERTIA_PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];

/// `PrimFlags.Physics` — the bit the pin's read branch tests beside the
/// actor (stored_scene's own `PHYSICS`), which the physical section's part
/// carries.
const INERTIA_PHYSICS: u32 = 1;

/// One recorded run: its name, the script's hash, the bytes it said and the
/// queue it left.
struct InertiaRun {
    name: String,
    script: String,
    says: Vec<Vec<u8>>,
    queue: usize,
}

/// One recorded field read: the root's stored override and — the linkset
/// section only, `paired` — the child's, `None` for a cleared or never-set
/// field. The eleven floats are the mass, the centre, the inertia and the
/// rotation, in the pin's round-trip text order.
#[derive(Clone)]
struct InertiaRead {
    root: Option<[f32; 11]>,
    /// Whether the read records the child's field too: the linkset section
    /// reads both parts at every point, the other sections the root alone.
    paired: bool,
    child: Option<[f32; 11]>,
}

/// One recorded event of a section: a run, or a field read.
enum InertiaEvent {
    Run(InertiaRun),
    Read(InertiaRead),
}

impl InertiaEvent {
    /// The event's label for the shape compare: `read`, or `run:<name>`.
    fn label(&self) -> String {
        match self {
            InertiaEvent::Run(run) => format!("run:{}", run.name),
            InertiaEvent::Read(_) => "read".to_owned(),
        }
    }
}

/// One recorded section: its name and its events in the file's order.
struct InertiaSection {
    name: String,
    events: Vec<InertiaEvent>,
}

impl InertiaSection {
    fn reads(&self) -> Vec<&InertiaRead> {
        self.events
            .iter()
            .filter_map(|event| match event {
                InertiaEvent::Read(read) => Some(read),
                InertiaEvent::Run(_) => None,
            })
            .collect()
    }
}

/// The recording's gate section: the master switch's config line, the kill
/// script's hash and asset, the says (the marker and the shout), the
/// termination reason and the settled state.
struct InertiaGate {
    config: String,
    script: String,
    asset: String,
    says: Vec<(i32, Vec<u8>)>,
    terminated: String,
    on_run_queue: bool,
    queue: usize,
}

/// The whole recording: the three part sections and the gate section.
struct InertiaRecording {
    sections: Vec<InertiaSection>,
    gate: InertiaGate,
}

impl InertiaRecording {
    fn section(&self, name: &str) -> &InertiaSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// The run's script: the fixture input of the run's name.
fn inertia_input(name: &str) -> &'static str {
    match name {
        "get" => include_str!("../../../../../fixtures/script-oracle/inertia-get.lsl"),
        "plain" => include_str!("../../../../../fixtures/script-oracle/inertia-plain.lsl"),
        "box" => include_str!("../../../../../fixtures/script-oracle/inertia-box.lsl"),
        "sphere" => include_str!("../../../../../fixtures/script-oracle/inertia-sphere.lsl"),
        "cylinder" => include_str!("../../../../../fixtures/script-oracle/inertia-cylinder.lsl"),
        "zero" => include_str!("../../../../../fixtures/script-oracle/inertia-zero.lsl"),
        "clear" => include_str!("../../../../../fixtures/script-oracle/inertia-clear.lsl"),
        other => panic!("the recording holds a run of unknown name {other}"),
    }
}

fn inertia_recording() -> InertiaRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/inertia.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/inertia.sha256");
    assert_eq!(
        inertia_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<InertiaSection> = Vec::new();
    let mut gate: Option<InertiaGate> = None;
    let mut run: Option<InertiaRun> = None;
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a recording line has no value: {line}"));
        match key {
            "pin" => {
                assert_eq!(
                    rest, INERTIA_PIN,
                    "inertia.txt is not the recording at the pin"
                );
            }
            "section" => {
                assert!(run.is_none(), "a section opens inside a run");
                if rest == "gate" {
                    assert!(
                        sections.len() == 3,
                        "the gate section does not follow the three part sections"
                    );
                    gate = Some(InertiaGate {
                        config: String::new(),
                        script: String::new(),
                        asset: String::new(),
                        says: Vec::new(),
                        terminated: String::new(),
                        on_run_queue: false,
                        queue: 0,
                    });
                } else {
                    assert!(gate.is_none(), "a part section follows the gate section");
                    sections.push(InertiaSection {
                        name: rest.to_owned(),
                        events: Vec::new(),
                    });
                }
            }
            "engine" => {
                assert_eq!(
                    rest, "InWorldz.Phlox",
                    "inertia.txt was not recorded on the pinned Phlox engine"
                );
                assert!(gate.is_none(), "the gate section names no engine");
            }
            "inertia" => {
                assert!(gate.is_none(), "the gate section reads no field");
                assert!(run.is_none(), "a field read opens inside a run");
                let mut words = rest.split(' ');
                let root = inertia_values(&mut words, "inertia");
                sections
                    .last_mut()
                    .expect("a field read before any section")
                    .events
                    .push(InertiaEvent::Read(InertiaRead {
                        root,
                        paired: false,
                        child: None,
                    }));
            }
            "inertia-child" => {
                assert!(gate.is_none(), "the gate section reads no field");
                let mut words = rest.split(' ');
                let child = inertia_values(&mut words, "inertia-child");
                let section = sections
                    .last_mut()
                    .expect("an inertia-child read before any section");
                match section.events.last_mut() {
                    Some(InertiaEvent::Read(read)) => {
                        read.child = child;
                        read.paired = true;
                    }
                    _ => panic!("an inertia-child read does not follow an inertia read"),
                }
            }
            "run" => {
                assert!(gate.is_none(), "the gate section runs no script run");
                assert!(run.is_none(), "a run opens inside a run");
                run = Some(InertiaRun {
                    name: rest.to_owned(),
                    script: String::new(),
                    says: Vec::new(),
                    queue: 0,
                });
            }
            "script" => {
                if let Some(section_gate) = gate.as_mut() {
                    assert!(section_gate.script.is_empty(), "the gate names two scripts");
                    section_gate.script = rest.to_owned();
                    let source =
                        include_str!("../../../../../fixtures/script-oracle/inertia-gate.lsl");
                    assert_eq!(
                        inertia_sha256(source.as_bytes()),
                        rest,
                        "the gate section is not the recording of inertia-gate.lsl"
                    );
                } else {
                    let run = run.as_mut().expect("a script line outside a run");
                    assert!(run.script.is_empty(), "a run names two scripts");
                    run.script = rest.to_owned();
                    assert_eq!(
                        inertia_sha256(inertia_input(&run.name).as_bytes()),
                        rest,
                        "a run of the {} section is not the recording of its input",
                        sections
                            .last()
                            .map(|section| section.name.as_str())
                            .unwrap_or("no section")
                    );
                }
            }
            "said" => {
                let (channel, bytes) = inertia_said(rest);
                if let Some(section_gate) = gate.as_mut() {
                    section_gate.says.push((channel, bytes));
                } else {
                    assert_eq!(
                        channel, 0,
                        "the recording holds a run say on channel {channel}"
                    );
                    run.as_mut()
                        .expect("a said line outside a run")
                        .says
                        .push(bytes);
                }
            }
            "queue" => {
                let count: usize = rest.parse().unwrap_or_else(|error| {
                    panic!("the queue count is not a number: {rest}: {error}")
                });
                if let Some(section_gate) = gate.as_mut() {
                    section_gate.queue = count;
                } else {
                    let closed = run.take().expect("a queue line outside a run");
                    assert_eq!(
                        closed.queue, 0,
                        "the {} run left events in the queue",
                        closed.name
                    );
                    assert_eq!(count, 0, "the {} run left events in the queue", closed.name);
                    sections
                        .last_mut()
                        .expect("a run before any section")
                        .events
                        .push(InertiaEvent::Run(closed));
                }
            }
            "config" => {
                let section_gate = gate.as_mut().expect("a config line outside the gate");
                assert!(section_gate.config.is_empty(), "the gate has two configs");
                section_gate.config = rest.to_owned();
            }
            "asset" => {
                let section_gate = gate.as_mut().expect("an asset line outside the gate");
                assert!(section_gate.asset.is_empty(), "the gate has two assets");
                section_gate.asset = rest.to_owned();
            }
            "status" => {
                let section_gate = gate.as_mut().expect("a status line outside the gate");
                section_gate.terminated = rest
                    .split_once("terminated=")
                    .unwrap_or_else(|| panic!("the gate status line has no reason: {line}"))
                    .1
                    .to_owned();
                assert!(
                    rest.contains("RunState=Killed") && rest.contains("GeneralEnable=False"),
                    "the gate script did not stop: {rest}"
                );
            }
            "on-run-queue" => {
                let section_gate = gate
                    .as_mut()
                    .expect("an on-run-queue line outside the gate");
                section_gate.on_run_queue = match rest {
                    "false" => false,
                    "true" => true,
                    other => panic!("unknown on-run-queue value {other}"),
                };
            }
            _ => panic!("unknown line in inertia.txt: {line}"),
        }
    }
    assert!(run.is_none(), "the recording ends inside a run");

    let gate = gate.expect("the recording holds no gate section");
    assert_eq!(
        gate.config, "AllowOSFunctions=false",
        "the gate section's config is not the master switch off"
    );
    assert!(
        !gate.on_run_queue,
        "the gate script is still on the run queue"
    );
    assert_eq!(gate.queue, 0, "the gate run left events in the queue");
    assert!(
        gate.says.len() == 2,
        "the gate section said {} lines, not the marker and the shout",
        gate.says.len()
    );
    assert!(!gate.terminated.is_empty(), "the gate records no reason");

    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["root", "physical", "linkset"],
        "the recording's sections are not the three part states"
    );

    // The event shape of every section, in the file's order: the reads and
    // the runs interleave as the recording's runs prove the fields between
    // them.
    let labels = |section: &InertiaSection| -> Vec<String> {
        section.events.iter().map(InertiaEvent::label).collect()
    };
    assert_eq!(
        labels(&sections[0]),
        [
            "read",
            "run:get",
            "run:plain",
            "read",
            "run:box",
            "read",
            "run:sphere",
            "read",
            "run:cylinder",
            "read",
            "run:zero",
            "read",
            "run:clear",
            "read",
            "run:get",
        ],
        "the root section's events are not the recording's interleaving"
    );
    assert_eq!(
        labels(&sections[1]),
        ["read", "run:get", "run:plain", "read", "run:get"],
        "the physical section's events are not the recording's"
    );
    assert_eq!(
        labels(&sections[2]),
        ["read", "run:get", "run:plain", "read"],
        "the linkset section's events are not the recording's"
    );
    // Every section opens on the never-set field, and the root section's
    // clear returns it to that state.
    for section in &sections {
        assert_eq!(
            section.reads().first().map(|read| read.root.is_none()),
            Some(true),
            "the {} section does not open on the never-set field",
            section.name
        );
    }
    let root_reads: Vec<bool> = sections[0]
        .reads()
        .iter()
        .map(|read| read.root.is_some())
        .collect();
    assert_eq!(
        root_reads,
        [false, true, true, true, true, true, false],
        "the root section's field reads are not the writes' proof"
    );
    // The linkset's reads carry both parts, and the write lands on the root
    // alone.
    let linkset_reads = sections[2].reads();
    assert!(
        linkset_reads.iter().all(|read| read.paired),
        "the linkset section does not read both parts at every point"
    );
    assert!(
        linkset_reads[0].root.is_none() && linkset_reads[0].child.is_none(),
        "the linkset section does not open on the never-set fields"
    );
    assert!(
        linkset_reads[1].root.is_some() && linkset_reads[1].child.is_none(),
        "the linkset's write did not land on the root alone"
    );

    InertiaRecording { sections, gate }
}

/// One field read's values: `none`, or the eleven floats in the pin's
/// round-trip text order.
fn inertia_values<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> Option<[f32; 11]> {
    let mut slots = [0f32; 11];
    for (index, slot) in slots.iter_mut().enumerate() {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("a {what} line has no value {index}"));
        if index == 0 && word == "none" {
            assert!(words.next().is_none(), "a {what} line has words after none");
            return None;
        }
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("a {what} value is not a number: {word}: {error}"));
    }
    assert!(words.next().is_none(), "a {what} line has extra words");
    Some(slots)
}

/// One said line: its channel and its bytes.
fn inertia_said(rest: &str) -> (i32, Vec<u8>) {
    let mut words = rest.split(' ');
    let channel: i32 = words
        .next()
        .expect("a said line has no channel")
        .parse()
        .expect("the said channel is a number");
    let bytes = hex_decode(words.next().expect("a said line has no hex"));
    assert!(words.next().is_none(), "a said line has extra words");
    (channel, bytes)
}

/// One stored part for the replay: a blank part at the oracle's placement,
/// with the given uuid and flags, holding one running LSL item per entry of
/// `items`, as the recording's part holds one per run. The rotation stays
/// the blank part's identity, as the recording's part is.
fn inertia_part(uuid: Uuid, flags: u32, items: &[u128]) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.group_position = INERTIA_PRIM_AT;
    part.flags = flags;
    for item in items {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(*item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// The replay's frame: the parts the section names, and the region's
/// `CollidablePrims` off — the condition the recording's actor-less scene
/// holds, as the file's doc explains. No part reaches the worker, every
/// `scene_prim_states` read answers `None`, and the get answers the
/// states-less computed branch the pin answered.
fn inertia_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        PhysicsScaleLimits::default(),
        false,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap()
}

/// The region start of one stored item through the frame: the answer's says
/// and the sink's notes, as the scale replay's start. The start is the
/// production path's — the frame's `StartRegionScript` handler, the script
/// thread's region-start command with the part's owner as the scene context,
/// and the scene calls answered on the frame thread, in frame order (D39).
fn start_inertia_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: part,
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    // The sink's says: the start's own drive hands every llSay to the sink,
    // and a run that says nothing leaves only the run's own note — the
    // collection runs to a quiet window, the start's answer having already
    // arrived with the drive's says.
    let mut notes: Vec<HostSay> = Vec::new();
    while let Ok(note) = rx.recv_timeout(INERTIA_SETTLE) {
        if let RegionNote::Says(said) = note {
            notes.extend(said);
        }
    }
    (says, notes)
}

/// The replay's read of one part's stored override, through the frame: the
/// stored scene's own field, on the frame thread, after the runs' writes
/// landed. The eleven floats are the mass, the centre, the inertia and the
/// rotation, in the recording's order.
fn read_inertia(frame: &TerrainFrame, uuid: Uuid) -> Option<[f32; 11]> {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let observed = frame
        .inertia_observation(local)
        .unwrap()
        .blocking_wait()
        .unwrap();
    let (stored, _cell) = observed
        .stored
        .unwrap_or_else(|| panic!("the part {uuid} is not live"));
    stored.map(|data| {
        [
            data.mass,
            data.center[0],
            data.center[1],
            data.center[2],
            data.inertia[0],
            data.inertia[1],
            data.inertia[2],
            data.rotation[0],
            data.rotation[1],
            data.rotation[2],
            data.rotation[3],
        ]
    })
}

/// One field read against the recording, bitwise: the pin's round-trip text
/// parses back to the exact float it names, so a stored value one ulp off —
/// a normalization taken through a different division, a scaled inertia with
/// a different product order — fails here.
fn assert_vals(what: &str, want: Option<&[f32; 11]>, got: Option<&[f32; 11]>) {
    match (want, got) {
        (None, None) => {}
        (Some(want), Some(got)) => {
            for (index, (want, got)) in want.iter().zip(got).enumerate() {
                assert_eq!(
                    want.to_bits(),
                    got.to_bits(),
                    "{what}: value {index} differs — the pin recorded {want}, Ferroan answered {got}"
                );
            }
        }
        (want, got) => panic!("{what}: the pin recorded {want:?}, Ferroan answered {got:?}"),
    }
}

/// One run's says against the recording, byte for byte: the answer, the
/// channel and the order are all the pin's.
fn assert_run_says(what: &str, got: &[HostSay], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} run said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (say, want) in got.iter().zip(recorded) {
        assert_eq!(
            say.channel, 0,
            "the {what} run said on channel {}",
            say.channel
        );
        assert_eq!(
            &say.message,
            want,
            "the {what} run: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// The section's events replayed in order: every run through the region
/// start with the given host part, its item the base plus the run's
/// ordinal, and every field read through the frame's stored scene for the
/// given root and — the linkset section — the child.
fn replay_section(
    frame: &TerrainFrame,
    section: &InertiaSection,
    host: Uuid,
    item_base: u128,
    root: Uuid,
    child: Option<Uuid>,
) {
    let mut ordinal = 0u128;
    for event in &section.events {
        match event {
            InertiaEvent::Run(run) => {
                let item = item_base + ordinal;
                ordinal += 1;
                let (says, notes) =
                    start_inertia_script(frame, host, item, inertia_input(&run.name));
                assert_run_says(&run.name, &says, &run.says);
                assert_run_says(&format!("{} sink", run.name), &notes, &run.says);
            }
            InertiaEvent::Read(read) => {
                assert_vals(
                    &format!("the {} section's field read", section.name),
                    read.root.as_ref(),
                    read_inertia(frame, root).as_ref(),
                );
                match child {
                    Some(child) => assert_vals(
                        &format!("the {} section's child read", section.name),
                        read.child.as_ref(),
                        read_inertia(frame, child).as_ref(),
                    ),
                    None => assert!(
                        !read.paired && read.child.is_none(),
                        "a read outside the linkset section names a child"
                    ),
                }
            }
        }
    }
}

/// The root section: the actor-less part, every write and its guard, the
/// three shape calls and the clear, each proved by the field read beside it
/// and the get's said line by the script's own exact text. The two get runs
/// — before every write and after the clear — answer the computed branch
/// byte for byte: the list's shape, the zero mass, the centre the placement
/// turns to, the zero inertia and the zero quaternion's angle.
#[test]
fn the_root_section_matches_the_phlox_recording() {
    let recording = inertia_recording();
    let section = recording.section("root");
    let uuid = Uuid::from_u128(INERTIA_ROOT_UUID);
    // The section's eight runs, each with its own item as the recording's
    // part accumulated one per `RezScriptInto`.
    let items: Vec<u128> = (0..8).map(|i| INERTIA_ITEM_ROOT + i).collect();
    let frame = inertia_frame(vec![inertia_part(uuid, 0, &items)]);
    replay_section(&frame, section, uuid, INERTIA_ITEM_ROOT, uuid, None);
}

/// The physical section: the flag without the actor. The pin's read branch
/// fails on the null actor alone, so the get lines are the root section's
/// byte for byte and the write still stores — a Ferroan handler that took
/// the flag for an actor, or that refused the write on the flag, fails here
/// and in the root section, by name.
#[test]
fn the_physical_section_matches_the_phlox_recording() {
    let recording = inertia_recording();
    let section = recording.section("physical");
    let uuid = Uuid::from_u128(INERTIA_PHYSICAL_UUID);
    let items: Vec<u128> = (0..3).map(|i| INERTIA_ITEM_PHYSICAL + i).collect();
    let frame = inertia_frame(vec![inertia_part(uuid, INERTIA_PHYSICS, &items)]);
    replay_section(&frame, section, uuid, INERTIA_ITEM_PHYSICAL, uuid, None);
}

/// The linkset section: the script in the child of one linked group. The
/// pin's `m_host?.ParentGroup` writes the root's field and leaves the
/// child's clear; the get answers the group, its centre the root's placement
/// turned as in the root section. An owner that resolved to the root, or a
/// write that landed on the child, fails here.
#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    let recording = inertia_recording();
    let section = recording.section("linkset");
    let root = Uuid::from_u128(INERTIA_ROOT_UUID);
    let child = Uuid::from_u128(INERTIA_CHILD_UUID);
    let mut root_part = inertia_part(root, 0, &[]);
    root_part.link_num = 1;
    let items: Vec<u128> = (0..2).map(|i| INERTIA_ITEM_CHILD + i).collect();
    let mut child_part = inertia_part(child, 0, &items);
    child_part.link_num = 2;
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![root_part, child_part],
        }]),
        None,
        PhysicsScaleLimits::default(),
        false,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap();
    replay_section(
        &frame,
        section,
        child,
        INERTIA_ITEM_CHILD,
        root,
        Some(child),
    );
}

/// The gate section's scene context. The frame is not installed for this
/// replay, but a scene arm only runs under the scene context a bridge
/// installs, so the replay gives the thread a stub and the gate must refuse
/// before it is ever asked. The stub's answer is a refusal naming itself: a
/// gate that let the call through would stop the script with this text, and
/// the compare below would name the difference, rather than the call reaching
/// a frame that is not there. The pin's gate is the bare config test at the
/// top of the body, so the scene it sits in is never touched either way.
struct InertiaGateBridge;

impl SceneBridge for InertiaGateBridge {
    fn call(&self, _call: SceneCall) -> SceneAnswer {
        SceneAnswer::Failed(
            "the gate section reached the replay's stub bridge: the master switch did not refuse"
                .into(),
        )
    }
}

/// The gate section: the master switch off, the kill the pin's bare
/// `OsslCheck()` throws — the upstream "funtions" typo and all — the
/// marker say and the shout beside it, and nothing after. The gate refuses
/// before the scene call (the generated dispatch arm runs it first, as
/// `the_ossl_scene_arms_run_the_master_switch_first` pins), so this replays
/// through the script thread alone: the stub bridge above is never reached,
/// and the kill is the thread's own.
#[test]
fn the_gate_section_kills_with_the_pin_s_text() {
    let recording = inertia_recording();
    let gate = &recording.gate;
    let source = include_str!("../../../../../fixtures/script-oracle/inertia-gate.lsl");
    let asset = Uuid::parse_str(&gate.asset)
        .unwrap_or_else(|error| panic!("the recording's asset is not a UUID: {error}"));
    let mut worker = ScriptThread::start().unwrap();
    // The scene context the arm runs under: the stub above, which the gate
    // must refuse before it is ever asked. The frame is not installed, so
    // this is the whole of the bridge.
    worker
        .set_scene_bridge(Arc::new(InertiaGateBridge))
        .unwrap();
    // The recording's config line is the section's whole configuration:
    // `AllowOSFunctions=false` in `[OSSL]`, the shape the harness wrote and
    // the gate reads (OsslGate.cs 108-112's bare `Check`).
    let config =
        Config::parse(&format!("[OSSL]\n{}\n", gate.config)).expect("the gate text parses");
    worker
        .set_ossl_gate(Arc::new(OsslGate::new(&config).expect("the gate reads")))
        .unwrap();
    let (tx, rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let result = worker.region_start(
        Uuid::from_u128(INERTIA_ITEM_GATE),
        asset,
        source.as_bytes(),
        CHANGED_REGION_START,
        true,
        sink,
        StartRouting {
            object: Uuid::nil(),
            flags: 0,
            layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
        },
        None,
    );
    match result {
        Err(ScheduleError::Engine(message)) => assert_eq!(
            message, gate.terminated,
            "the gate start's answer is not the pin's termination reason"
        ),
        Ok(start) => panic!("the gate kill returned: {start:?}"),
        Err(other) => panic!("the gate kill refused: {other}"),
    }
    let mut notes: Vec<RegionNote> = Vec::new();
    while let Ok(note) = rx.recv_timeout(INERTIA_SETTLE) {
        let terminal = matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_));
        notes.push(note);
        if terminal {
            break;
        }
    }
    let says: Vec<(i32, Vec<u8>)> = notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says
                .iter()
                .map(|say| (say.channel, say.message.clone()))
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect();
    assert_eq!(
        says, gate.says,
        "the gate section does not match the recording"
    );
    assert!(
        matches!(notes.last(), Some(RegionNote::Killed { message }) if message == &gate.terminated),
        "the gate kill did not end in the kill note: {notes:?}"
    );
    worker.stop().unwrap();
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn inertia_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
