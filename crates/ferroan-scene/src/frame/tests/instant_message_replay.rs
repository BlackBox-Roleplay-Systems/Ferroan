// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q369's (P4.F3.5) instant-message recording against the pin:
//! `fixtures/script-oracle/instant-message.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin with a recording transfer
//! module installed on the scene, replayed here on the Ferroan frame through the
//! region-start path — the entry the production region start runs and the entry
//! the bridge's part owner serves (D39: the frame owns the scene state, and the
//! send the call makes runs there, in frame order).
//!
//! The recording holds eight sections in three groups. The send sections carry
//! every field of the grid message the pin's body builds (`LSLSystemAPI.cs`
//! 1688-1708 at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a) with the part's
//! id, its owner, the recipient, the prim's name, the region and the estate all
//! distinct from one another, so a handler that read the creator instead of the
//! owner, the item instead of the part, a constant instead of the loaded
//! settings, or the frame's own parent-estate placeholder reads a different
//! value on the record. The cut sections carry the message's byte count and its
//! SHA-256 where the text is longer than the recording's literal limit: a
//! handler that cut at 1024, that cut at 1022, or that replaced a split
//! multibyte character instead of dropping it whole hashes differently. The
//! refusal sections carry `sends 0` — a bad key, the zero key and a scene with
//! no transfer module each send nothing, and all three still leave the 2000 ms
//! the call's first statement puts on the clock, which is what tells a handler
//! that sleeps after the send, or only on the send, from this one.
//!
//! The scene's own values are read from each run and recorded beside it on a
//! `scene` line, so the replay installs exactly what the pin's run had: the
//! region id, the region name the bucket's text is built from, the estate's
//! parent id and the part's position. The prim's name is the send sections' own
//! `im from-name` line, which the tool Requires to be the prim's name; every
//! section runs the same prim, so the refusal sections — which record no
//! message — take the same name. The timestamp is the one field whose value no
//! two runs share: the recording carries whether the pin's own capture set one,
//! the tool Requires it to be the capture's unix seconds, and the replay
//! injects one instant and compares the field to it exactly.
//!
//! The rules the recording cannot carry are tested beside the replay, on the
//! frame's own request channel: the call without its two texts, the gone part's
//! null-host answer in both owner shapes, and a door whose bound refusal stops
//! the script. The pin's module bounds nothing, so that last one is Ferroan's
//! own bound and not the pin's.
//!
//! `instant-message-*.lsl` are the seven scripts the recording is of; each
//! section's `script` line ties it to its file by hash, and
//! `instant-message.sha256` covers the recording.

use super::*;
use crate::instant_message::{DoorError, InstantMessageDoor, OutboundMessage};
use ferroan_scripting::{RegionNote, SceneArgs};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const IM_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and the sink's last
/// note. The start answer itself is the region start's own wait; the notes ride
/// the same channel.
const IM_WAIT: Duration = Duration::from_secs(30);
const IM_SETTLE: Duration = Duration::from_millis(500);

/// The item the recording's scripts run as, and the part id the gone-part rule
/// names, distinct from every other test's.
const IM_ITEM: u128 = 0x369_0010;
const IM_GONE_PART: u128 = 0x369_0099;

/// The instant the replay injects, and the unix seconds the pin's
/// `(uint)Util.UnixTimeSinceEpoch()` (`LSLSystemAPI.cs` 1693) answers at it.
/// The recording carries no timestamp value, only that the pin's run set one.
const IM_NANOS: i64 = 1_772_964_000_000_000_000;
const IM_TIMESTAMP: u32 = 1_772_964_000;

/// The ini every section runs on: the shipped stance, as the other scene
/// replays use it. No section of this row reads a configuration line.
const IM_INI: &str = "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// The recording's sections, in the order the oracle runs them.
const IM_SECTIONS: [&str; 8] = [
    "send",
    "empty",
    "cut-1023",
    "cut-1024",
    "cut-split",
    "bad-key",
    "zero-key",
    "no-module",
];

/// One recorded section: the scene it ran against, what it sent and what it
/// left the script with.
struct ImSection {
    name: String,
    prim: Uuid,
    owner: Uuid,
    region: Uuid,
    region_name: String,
    estate: u32,
    position: [f32; 3],
    transfer_module: bool,
    script: String,
    sends: usize,
    message: Option<ImMessage>,
    wake: String,
    run_state: String,
    queue: usize,
}

impl ImSection {
    /// The script's source, by the section's own name. The two sections that
    /// run one script — `no-module` re-runs `send` on a scene with no module —
    /// name the same file, as the tool's inputs do.
    fn source(&self) -> &'static str {
        match self.name.as_str() {
            "send" | "no-module" => {
                include_str!("../../../../../fixtures/script-oracle/instant-message-send.lsl")
            }
            "empty" => {
                include_str!("../../../../../fixtures/script-oracle/instant-message-empty.lsl")
            }
            "cut-1023" => {
                include_str!("../../../../../fixtures/script-oracle/instant-message-cut-1023.lsl")
            }
            "cut-1024" => {
                include_str!("../../../../../fixtures/script-oracle/instant-message-cut-1024.lsl")
            }
            "cut-split" => {
                include_str!("../../../../../fixtures/script-oracle/instant-message-cut-split.lsl")
            }
            "bad-key" => {
                include_str!("../../../../../fixtures/script-oracle/instant-message-bad-key.lsl")
            }
            "zero-key" => {
                include_str!("../../../../../fixtures/script-oracle/instant-message-zero-key.lsl")
            }
            other => panic!("the recording holds no script for {other}"),
        }
    }

    /// The key text the section's script names: the recipient its send sections
    /// address, as the dashed text a script's string carries.
    fn to_agent_key(&self) -> Vec<u8> {
        self.message
            .as_ref()
            .map(|message| message.to_agent_id.to_string().into_bytes())
            .unwrap_or_else(|| panic!("the {} section records no recipient", self.name))
    }
}

/// One sent message, as the recording carries it: the hex text where it is
/// short, and the byte count and digest where it is long.
struct ImMessage {
    from_agent_id: Uuid,
    from_agent_name: Vec<u8>,
    to_agent_id: Uuid,
    session: Uuid,
    dialog: u8,
    from_group: bool,
    offline: u8,
    bytes: Option<Vec<u8>>,
    length: Option<usize>,
    sha: Option<String>,
    position: [f32; 3],
    bucket: Vec<u8>,
    parent_estate: u32,
    region: Uuid,
    timestamp_set: bool,
}

/// The recording and every tie it holds: the digest over it, the pin, the
/// section order, and each section's script hash against the file it names.
fn im_recording() -> Vec<ImSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/instant-message.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/instant-message.sha256");
    assert_eq!(
        im_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let mut sections: Vec<ImSection> = Vec::new();
    let mut current: Option<ImSection> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(IM_PIN),
                    "instant-message.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words.next().expect("a section line names its section");
                assert!(
                    IM_SECTIONS.contains(&name),
                    "the recording holds an unexpected section {name}"
                );
                assert!(words.next().is_none(), "a section line has extra words");
                if let Some(done) = current.take() {
                    sections.push(done);
                }
                current = Some(ImSection {
                    name: name.to_owned(),
                    prim: Uuid::nil(),
                    owner: Uuid::nil(),
                    region: Uuid::nil(),
                    region_name: String::new(),
                    estate: 0,
                    position: [0.0; 3],
                    transfer_module: false,
                    script: String::new(),
                    sends: 0,
                    message: None,
                    wake: String::new(),
                    run_state: String::new(),
                    queue: 0,
                });
            }
            Some("scene") => im_scene(
                current.as_mut().expect("a scene line follows a section"),
                words,
                line,
            ),
            Some("transfer-module") => {
                let value = words.next().expect("a bare transfer-module line");
                assert!(
                    words.next().is_none(),
                    "a transfer-module line has extra words"
                );
                let section = current.as_mut().expect("a section line comes first");
                section.transfer_module = match value {
                    "yes" => true,
                    "no" => false,
                    other => panic!("the transfer-module line says {other}"),
                };
            }
            Some("script") => {
                let hash = words.next().expect("a script line carries a hash");
                assert!(words.next().is_none(), "a script line has extra words");
                let section = current.as_mut().expect("a section line comes first");
                section.script = hash.to_owned();
            }
            Some("sends") => {
                let count = words.next().expect("a sends line carries a count");
                assert!(words.next().is_none(), "a sends line has extra words");
                current.as_mut().expect("a section line comes first").sends =
                    count.parse().expect("a sends count is a number");
            }
            Some("im") => {
                let field = words.next().expect("an im line names its field");
                im_message_field(
                    current.as_mut().expect("an im line follows a section"),
                    field,
                    words,
                    line,
                );
            }
            Some("said") => panic!(
                "the pin's body shouts on no path and the tool Requires no say, yet the {} \
                 section said: {line}",
                current
                    .as_ref()
                    .map(|section| section.name.as_str())
                    .unwrap_or("unknown")
            ),
            Some("wake") => {
                let value = words.next().expect("a wake line carries a number");
                assert!(words.next().is_none(), "a wake line has extra words");
                current.as_mut().expect("a section line comes first").wake = value.to_owned();
            }
            Some("run-state") => {
                let value = words.next().expect("a run-state line names a state");
                assert!(words.next().is_none(), "a run-state line has extra words");
                let section = current.as_mut().expect("a section line comes first");
                section.run_state = value.to_owned();
            }
            Some("queue") => {
                let value = words.next().expect("a queue line carries a count");
                assert!(words.next().is_none(), "a queue line has extra words");
                current.as_mut().expect("a section line comes first").queue =
                    value.parse().expect("a queue count is a number");
            }
            other => panic!("the recording holds a line this replay does not read: {other:?}"),
        }
    }
    if let Some(done) = current.take() {
        sections.push(done);
    }
    assert_eq!(
        sections.len(),
        IM_SECTIONS.len(),
        "the recording holds {} sections, not {}",
        sections.len(),
        IM_SECTIONS.len()
    );
    for (index, (section, name)) in sections.iter().zip(IM_SECTIONS.iter()).enumerate() {
        assert_eq!(
            section.name, *name,
            "the sections are not in the oracle's order"
        );
        assert!(
            !section.script.is_empty(),
            "the {} section records no script hash",
            section.name
        );
        assert!(
            !section.prim.is_nil(),
            "the {} section records no prim",
            section.name
        );
        assert_ne!(
            section.prim,
            Uuid::from_u128(IM_GONE_PART),
            "the recording's prim is the gone part's id"
        );
        assert_eq!(
            im_sha256(section.source().as_bytes()),
            section.script,
            "the {} section's script is not the file it names",
            section.name
        );
        assert_eq!(
            section.queue, 0,
            "the {} section left {} events queued",
            section.name, section.queue
        );
        if index == 0 {
            assert!(
                section.transfer_module,
                "the first section ran without a transfer module"
            );
        }
    }
    sections
}

/// One `scene` line into the section it follows: the prim, its owner, the
/// region, the region's name, the estate's parent id and the part's position,
/// every one of them the run's own.
fn im_scene(section: &mut ImSection, words: std::str::Split<'_, char>, line: &str) {
    let mut words = words;
    while let Some(word) = words.next() {
        match word {
            "prim" => section.prim = im_uuid(words.next(), line),
            "owner" => section.owner = im_uuid(words.next(), line),
            "region" => section.region = im_uuid(words.next(), line),
            "region-name" => {
                section.region_name = String::from_utf8(im_unhex(words.next(), line))
                    .unwrap_or_else(|error| {
                        panic!("the scene line's region name is not text: {error}")
                    });
            }
            "estate" => section.estate = im_number(words.next(), line),
            "position" => section.position = im_position(&mut words, line),
            other => panic!("the scene line holds a field this replay does not read: {other}"),
        }
    }
}

/// One `im` line's field, into the section's message.
fn im_message_field(
    section: &mut ImSection,
    field: &str,
    mut words: std::str::Split<'_, char>,
    line: &str,
) {
    let message = section.message.get_or_insert_with(|| ImMessage {
        from_agent_id: Uuid::nil(),
        from_agent_name: Vec::new(),
        to_agent_id: Uuid::nil(),
        session: Uuid::nil(),
        dialog: 0,
        from_group: false,
        offline: 0,
        bytes: None,
        length: None,
        sha: None,
        position: [0.0; 3],
        bucket: Vec::new(),
        parent_estate: 0,
        region: Uuid::nil(),
        timestamp_set: false,
    });
    match field {
        "from-agent" => message.from_agent_id = im_uuid(words.next(), line),
        "from-name" => message.from_agent_name = im_unhex(words.next(), line),
        "to-agent" => message.to_agent_id = im_uuid(words.next(), line),
        "session" => message.session = im_uuid(words.next(), line),
        "dialog" => message.dialog = im_u8(words.next(), line),
        "from-group" => message.from_group = im_bool(words.next(), line),
        "offline" => message.offline = im_u8(words.next(), line),
        "message" => message.bytes = Some(im_unhex(words.next(), line)),
        "message-bytes" => {
            message.length = Some(
                usize::try_from(im_number(words.next(), line))
                    .unwrap_or_else(|error| panic!("{line:?} is not a byte count: {error}")),
            );
        }
        "message-sha" => {
            message.sha = Some(
                words
                    .next()
                    .expect("a bare digest on a digest line")
                    .to_owned(),
            )
        }
        "position" => message.position = im_position(&mut words, line),
        "bucket" => message.bucket = im_unhex(words.next(), line),
        "parent-estate" => message.parent_estate = im_number(words.next(), line),
        "region" => message.region = im_uuid(words.next(), line),
        "timestamp-set" => message.timestamp_set = im_bool(words.next(), line),
        other => panic!("the im line holds a field this replay does not read: {other}"),
    }
    assert!(words.next().is_none(), "the line {line:?} has extra words");
}

/// The prim's name, as the recording carries it: the send sections'
/// `im from-name` line, which the tool Requires to be the prim's own name.
fn im_prim_name(sections: &[ImSection]) -> String {
    sections
        .iter()
        .find_map(|section| section.message.as_ref())
        .map(|message| message.from_agent_name.clone())
        .and_then(|name| String::from_utf8(name).ok())
        .unwrap_or_else(|| panic!("the recording carries no prim name"))
}

fn im_uuid(value: Option<&str>, line: &str) -> Uuid {
    Uuid::parse_str(value.unwrap_or_else(|| panic!("a bare uuid on {line:?}")))
        .unwrap_or_else(|error| panic!("{line:?} is not a uuid: {error}"))
}

fn im_number(value: Option<&str>, line: &str) -> u32 {
    value
        .unwrap_or_else(|| panic!("a bare number on {line:?}"))
        .parse()
        .unwrap_or_else(|error| panic!("{line:?} is not a number: {error}"))
}

fn im_u8(value: Option<&str>, line: &str) -> u8 {
    u8::try_from(im_number(value, line))
        .unwrap_or_else(|error| panic!("{line:?} is not a byte: {error}"))
}

fn im_bool(value: Option<&str>, line: &str) -> bool {
    match value.unwrap_or_else(|| panic!("a bare flag on {line:?}")) {
        "true" => true,
        "false" => false,
        other => panic!("{line:?} is not a flag: {other}"),
    }
}

fn im_unhex(value: Option<&str>, line: &str) -> Vec<u8> {
    let text = value.unwrap_or_else(|| panic!("a bare hex field on {line:?}"));
    assert!(text.len().is_multiple_of(2), "{line:?} carries a half byte");
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("{line:?} is not hex: {error}"))
        })
        .collect()
}

fn im_position(words: &mut std::str::Split<'_, char>, line: &str) -> [f32; 3] {
    fn axis(words: &mut std::str::Split<'_, char>, line: &str) -> f32 {
        words
            .next()
            .unwrap_or_else(|| panic!("a bare position on {line:?}"))
            .parse::<f32>()
            .unwrap_or_else(|error| panic!("{line:?} is not a position: {error}"))
    }
    [axis(words, line), axis(words, line), axis(words, line)]
}

fn im_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The spy door: every message the handler sends, in order, and nothing else.
#[derive(Default)]
struct SpyDoor {
    sent: Mutex<Vec<OutboundMessage>>,
}

impl SpyDoor {
    fn taken(&self) -> Vec<OutboundMessage> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl InstantMessageDoor for SpyDoor {
    fn send(&self, message: &OutboundMessage) -> Result<(), DoorError> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(message.clone());
        Ok(())
    }
}

/// A door that refuses on a bound. Nothing the body builds reaches one — the
/// message is cut before the door runs and the bucket is at most
/// `script.instant-message-bucket` — so this is the shape of a Ferroan bound
/// and not of the pin's, whose module bounds nothing.
struct BoundDoor;

impl InstantMessageDoor for BoundDoor {
    fn send(&self, _message: &OutboundMessage) -> Result<(), DoorError> {
        Err(DoorError::Bound)
    }
}

/// A frame holding the section's prim on the shipped layout, with the scene the
/// section's own `scene` line records installed: the region id, the region model
/// carrying the region name and the estate's parent id, the one instant the
/// timestamp reads, and the door the section ran behind.
fn im_frame(
    section: &ImSection,
    prim_name: &str,
    door: Option<Arc<dyn InstantMessageDoor>>,
) -> TerrainFrame {
    let mut part = crate::xml::blank_part();
    part.uuid = section.prim;
    part.owner_id = section.owner;
    part.name = prim_name.to_owned();
    part.group_position = section.position;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(IM_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);

    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(IM_INI).unwrap(),
    )
    .unwrap();

    // The three scene values the rig sets, in one literal: clippy's
    // `field_reassign_with_default` refuses the default-then-assign shape this
    // started as, and the literal says the same two values beside the one the
    // section carries.
    let model = crate::region_info::RegionInfoModel {
        sim_name: section.region_name.clone(),
        estate: crate::region_info::EstateInfo {
            parent_estate_id: section.estate,
            ..Default::default()
        },
        ..Default::default()
    };
    frame
        .set_region_info_model(model)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .set_im_region(section.region)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame.set_wallclock_override(Some(IM_NANOS));
    if let Some(door) = door {
        frame
            .set_instant_message_door(Some(door))
            .unwrap()
            .blocking_wait()
            .unwrap();
    }
    frame
}

/// One section's run through the region-start path, as the production start
/// runs it: the outcome and the sink's notes.
fn im_run(
    section: &ImSection,
    prim_name: &str,
    door: Option<Arc<dyn InstantMessageDoor>>,
) -> (RegionScriptOutcome, Vec<RegionNote>) {
    // The handler's cut charges `script.instant-message-bytes`, and that
    // counter is process-global for the whole test binary: this module and
    // `crate::instant_message`'s tests are one binary, cargo runs its tests in
    // parallel threads, and `the_two_cuts_report_their_own_bounds` there reads
    // exact deltas on it across `crate::parcels::limits_lock`. The two cut
    // sections are over the 1023-byte cap, so this test's frame raises the id
    // twice per run of `the_cut_sections_match_the_phlox_recording` while
    // holding no lock, and either of that test's two assertions then fails on a
    // schedule alone, with no behaviour wrong. The lock is taken here, at the
    // one funnel every replay run passes through, and held across the run and
    // the note drain, because the charge lands while the frame processes the
    // call and not when the start answers. The two tests that reach the handler
    // through `im_scene_call` rather than a region start cannot raise it: one
    // sends no texts and is refused before the cut, the other sends "hello",
    // five bytes under the cap.
    let _limits = crate::parcels::limits_lock();
    let frame = im_frame(section, prim_name, door);
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(IM_ITEM),
                part_id: section.prim,
                asset_id: Uuid::nil(),
            },
            section.source().as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let mut notes = Vec::new();
    let mut wait = IM_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = IM_SETTLE;
    }
    (outcome, notes)
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn im_scene_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(IM_WAIT).expect("the frame did not answer")
}

/// The start's answer: the section ran, and it left the wake the pin's first
/// statement put on the clock — the 2000 ms the recording carries, on every
/// path, including the three that send nothing.
fn im_assert_started(name: &str, outcome: &RegionScriptOutcome, section: &ImSection) {
    let wake: f32 = section.wake.parse::<f32>().unwrap_or_else(|error| {
        panic!(
            "the {} section's wake is not a number: {error}",
            section.name
        )
    }) / 1000.0;
    assert_eq!(
        section.run_state, "Sleeping",
        "the {} section did not park the pin's script",
        section.name
    );
    match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            ran_changed,
            says,
            sleep,
            finished,
            ..
        } => {
            assert!(
                says.is_empty(),
                "{name}: the handler said {says:?}, and the pin's body shouts on none"
            );
            assert_eq!(
                *sleep, wake,
                "{name}: the park is not the wake the pin's ScriptSleep(2000) leaves"
            );
            // The recording's `run-state Sleeping` is what these three say.
            // `ran_state_entry` is the start sequence's readout of a
            // `state_entry` that ran to **completion**, and this one did not:
            // the call suspended it inside the sleep its own first statement
            // added, so the readout is false here where a row whose script
            // finishes reads true. `finished` wants no handler in flight and no
            // sleep and is false with it, and `ran_changed` is false because the
            // state is `default { state_entry() }` and has no `changed()`.
            assert!(
                !ran_state_entry,
                "{name}: state_entry ran to completion, and the recording leaves the script Sleeping: {outcome:?}"
            );
            assert!(
                !finished,
                "{name}: the start ran to its end, and the recording leaves the script Sleeping: {outcome:?}"
            );
            assert!(
                !ran_changed,
                "{name}: a changed() ran, and the sections' scripts have none: {outcome:?}"
            );
        }
        other => panic!("{name}: the section did not start: {other:?}"),
    }
}

/// Every field of one message against the recording's, each one a value the
/// recording read from its own run and none of them a constant the two sides
/// could agree on by accident.
fn im_compare(name: &str, got: &OutboundMessage, want: &ImMessage) {
    assert_eq!(
        got.from_agent_id, want.from_agent_id,
        "{name}: the from-agent is not the part's owner"
    );
    assert_eq!(
        got.from_agent_name.as_bytes(),
        want.from_agent_name.as_slice(),
        "{name}: the from-name is not the prim's"
    );
    assert_eq!(
        got.to_agent_id, want.to_agent_id,
        "{name}: the to-agent is not the key the call named"
    );
    assert_eq!(
        got.im_session_id, want.session,
        "{name}: the session is not the prim's own id"
    );
    assert_eq!(
        got.dialog, want.dialog,
        "{name}: the dialog is not the pin's MessageFromObject"
    );
    assert_eq!(
        got.from_group, want.from_group,
        "{name}: fromGroup is set, and the pin's body leaves it false"
    );
    assert_eq!(
        got.offline, want.offline,
        "{name}: the offline byte is not the pin's"
    );
    assert_eq!(
        got.position, want.position,
        "{name}: the position is not the prim's absolute position"
    );
    assert_eq!(
        got.binary_bucket, want.bucket,
        "{name}: the bucket is not the pin's text through its conversion"
    );
    assert_eq!(
        got.parent_estate_id, want.parent_estate,
        "{name}: the parent estate is not the loaded estate's"
    );
    assert_eq!(
        got.region_id, want.region,
        "{name}: the region is not the one the section ran against"
    );
    assert_eq!(
        got.timestamp != 0,
        want.timestamp_set,
        "{name}: the timestamp is not set as the pin's run set it"
    );
}

/// The two sends: the whole message and the empty one, both sent, both parked
/// at 2000 ms, both carrying every field the pin's body sets.
#[test]
fn the_send_sections_match_the_phlox_recording() {
    let recording = im_recording();
    let prim_name = im_prim_name(&recording);
    for name in ["send", "empty"] {
        let section = recording
            .iter()
            .find(|section| section.name == name)
            .expect("the recording holds the section");
        assert!(
            section.transfer_module,
            "{name}: the pin ran without a transfer module"
        );
        let door = Arc::new(SpyDoor::default());
        let (outcome, notes) = im_run(
            section,
            &prim_name,
            Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
        );
        im_assert_started(name, &outcome, section);
        assert!(
            !notes
                .iter()
                .any(|note| matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
            "{name}: the script stopped: {notes:?}"
        );
        let sent = door.taken();
        assert_eq!(
            sent.len(),
            section.sends,
            "{name}: the handler sent a different count of messages"
        );
        let got = sent.first().expect("{name}: nothing was sent");
        let want = section
            .message
            .as_ref()
            .expect("{name}: the recording carries no message");
        // The short form carries the text itself. The empty message carries its
        // count instead, a hex line having no text to read: the two together are
        // what says the handler sent the empty text and not nothing.
        let want_text: Vec<u8> = match (want.bytes.as_deref(), want.length) {
            (Some(bytes), None) => bytes.to_vec(),
            (None, Some(0)) => Vec::new(),
            (bytes, length) => panic!(
                "{name}: the section recorded neither a text nor an empty count: {bytes:?}, {length:?}"
            ),
        };
        assert_eq!(
            got.message.as_bytes(),
            want_text.as_slice(),
            "{name}: the message text is not the pin's"
        );
        im_compare(name, got, want);
    }
}

/// The three cuts: a message at the cap, one byte over it, and one whose cut
/// would split a multibyte character. The recording carries the byte count and
/// the digest, so a handler that cut at 1024, at 1022, or that replaced the
/// split character hashes differently.
#[test]
fn the_cut_sections_match_the_phlox_recording() {
    let recording = im_recording();
    let prim_name = im_prim_name(&recording);
    for name in ["cut-1023", "cut-1024", "cut-split"] {
        let section = recording
            .iter()
            .find(|section| section.name == name)
            .expect("the recording holds the section");
        let door = Arc::new(SpyDoor::default());
        let (outcome, _notes) = im_run(
            section,
            &prim_name,
            Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
        );
        im_assert_started(name, &outcome, section);
        let sent = door.taken();
        assert_eq!(
            sent.len(),
            section.sends,
            "{name}: the handler sent a different count of messages"
        );
        let got = sent.first().expect("{name}: nothing was sent");
        let want = section
            .message
            .as_ref()
            .expect("{name}: the recording carries no message");
        assert_eq!(
            got.message.len(),
            want.length
                .expect("{name}: the long form carries no length"),
            "{name}: the cut length is not the pin's"
        );
        assert_eq!(
            im_sha256(got.message.as_bytes()).as_str(),
            want.sha
                .as_deref()
                .expect("{name}: the long form carries no digest"),
            "{name}: the cut message is not the pin's"
        );
        im_compare(name, got, want);
    }
}

/// The three refusals: a key the pin's `UUID.TryParse` refuses, the zero key,
/// and a scene with no transfer module. Each sends nothing and each still
/// leaves the 2000 ms, which is the call's first statement and not its send.
///
/// The pin's null module is the frame with no door installed: nothing on the
/// region side installs one until a transport row mounts the module, so the
/// shipped scene answers null exactly as the pin does.
#[test]
fn the_refusal_sections_send_nothing() {
    let recording = im_recording();
    let prim_name = im_prim_name(&recording);
    for name in ["bad-key", "zero-key", "no-module"] {
        let section = recording
            .iter()
            .find(|section| section.name == name)
            .expect("the recording holds the section");
        assert!(
            section.message.is_none(),
            "{name}: the recording carries a message for a refusal"
        );
        assert_eq!(section.sends, 0, "{name}: the recording expects a send");
        let installed = name != "no-module";
        assert_eq!(
            section.transfer_module, installed,
            "{name}: the recording's module stance is not the replay's"
        );
        let spy = Arc::new(SpyDoor::default());
        let door = installed.then(|| Arc::clone(&spy) as Arc<dyn InstantMessageDoor>);
        let (outcome, notes) = im_run(section, &prim_name, door);
        im_assert_started(name, &outcome, section);
        assert!(
            !notes
                .iter()
                .any(|note| matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
            "{name}: a refusal stopped the script: {notes:?}"
        );
        if installed {
            assert!(
                spy.taken().is_empty(),
                "{name}: the handler sent a message the pin does not send"
            );
        }
    }
}

/// The timestamp: the pin's `(uint)Util.UnixTimeSinceEpoch()` (1693) at the
/// instant the replay injects. The recording carries only that the pin's own
/// run set one, and the tool Requires it to be the capture's unix seconds.
#[test]
fn the_timestamp_is_the_injected_instants_unix_seconds() {
    let recording = im_recording();
    let prim_name = im_prim_name(&recording);
    let section = recording
        .iter()
        .find(|section| section.name == "send")
        .expect("the recording holds the section");
    assert!(
        section
            .message
            .as_ref()
            .expect("the send section carries a message")
            .timestamp_set,
        "the pin's run left the timestamp at zero"
    );
    let door = Arc::new(SpyDoor::default());
    let (_outcome, _notes) = im_run(
        section,
        &prim_name,
        Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
    );
    let got = door.taken().remove(0);
    assert_eq!(
        got.timestamp, IM_TIMESTAMP,
        "the timestamp is not the injected instant's unix seconds"
    );
}

/// The call without its two texts: the shape the generated arm's counts check
/// cannot produce (the marker's `args=ks` rides every call), refused on the
/// frame's own request channel rather than read as an empty key and an empty
/// text — which the pin would answer with a send to nobody.
#[test]
fn a_call_without_its_texts_is_refused() {
    let recording = im_recording();
    let prim_name = im_prim_name(&recording);
    let section = recording
        .iter()
        .find(|section| section.name == "send")
        .expect("the recording holds the section");
    for args in [
        SceneArgs::default(),
        SceneArgs {
            texts: vec![section.to_agent_key()],
            ..SceneArgs::default()
        },
    ] {
        let door = Arc::new(SpyDoor::default());
        let frame = im_frame(
            section,
            &prim_name,
            Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
        );
        let answer = im_scene_call(
            &frame,
            SceneCall {
                func: SCENE_INSTANT_MESSAGE,
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(section.prim),
                item: None,
                args,
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Failed("llInstantMessage arrived without its key and text".into()),
            "the call without its texts was not refused"
        );
        assert!(door.taken().is_empty(), "the refused call sent a message");
    }
}

/// The pin's null-host rule (D181) on the send: a scene call whose part is
/// gone — the owner names no live part, in either owner shape — sends nothing,
/// as the pin's null host, deleted group and hidden part do.
#[test]
fn a_gone_part_sends_nothing() {
    let recording = im_recording();
    let prim_name = im_prim_name(&recording);
    let section = recording
        .iter()
        .find(|section| section.name == "send")
        .expect("the recording holds the section");
    for owner in [
        SceneOwner::Part(Uuid::from_u128(IM_GONE_PART)),
        SceneOwner::Local(4242),
    ] {
        let door = Arc::new(SpyDoor::default());
        let frame = im_frame(
            section,
            &prim_name,
            Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
        );
        let answer = im_scene_call(
            &frame,
            SceneCall {
                func: SCENE_INSTANT_MESSAGE,
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                owner,
                item: None,
                args: SceneArgs {
                    texts: vec![section.to_agent_key(), b"hello".to_vec()],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the gone part's call is not the pin's null host"
        );
        assert!(
            door.taken().is_empty(),
            "the gone part's call sent a message"
        );
    }
}

/// A module bound's refusal: the pin's module bounds nothing
/// (`MessageTransferModule.cs` 140-184), so this is Ferroan's own bound
/// reporting through the frame's established shape — the script stops with the
/// refusal — and not a behaviour the recording carries.
#[test]
fn a_bound_refusal_stops_the_script() {
    let recording = im_recording();
    let prim_name = im_prim_name(&recording);
    let section = recording
        .iter()
        .find(|section| section.name == "send")
        .expect("the recording holds the section");
    let (outcome, notes) = im_run(section, &prim_name, Some(Arc::new(BoundDoor)));
    // The shim's `FERROAN_SCENE_THROW` raises the answer's own text and records
    // it as the thread's kill, so the start answers that text and not the
    // engine's generic runtime error, as the gate denials' shape is.
    let stop = "llInstantMessage was refused by a module bound".to_owned();
    assert_eq!(
        outcome,
        RegionScriptOutcome::Refused(stop.clone()),
        "the bound refusal did not stop the script with its own text"
    );
    assert!(
        matches!(notes.last(), Some(RegionNote::Killed { message }) if message == &stop),
        "the bound refusal left no kill note carrying its text: {notes:?}"
    );
}
