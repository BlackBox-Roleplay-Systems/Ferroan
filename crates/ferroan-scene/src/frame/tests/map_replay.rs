// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q367's (P4.F3.4) map recording against the pin:
//! `fixtures/script-oracle/map.txt`, written by `tools/script-oracle` from a
//! real Phlox engine on the Tranquillity pin with a capturing client seated as
//! the sections that send, replayed here on the Ferroan frame through the
//! region-start path — the entry the production region start runs and the
//! entry the bridge's part owner serves (D39: the frame owns the scene state,
//! and the send the call makes runs there, in frame order).
//!
//! The recording holds seven sections over five scripts. The destination's
//! touch section drives the scene's own grab path on the pin's side, so the
//! engine builds the detect record itself and the section records the key the
//! posted event carries (`detect 0 key`) — which is what the body reads and
//! what the replay posts back through the public seam, the same object-post
//! the detect recording's run uses. The attachment section sets the group's
//! attachment flag the way the pin's own tests set it, through the frame's
//! one place that writes both halves (the group mark and the presence's list),
//! and its target is the part's owner seated with the capturing client: the
//! pin's fallback reads `m_host.OwnerID` (17513-17514) and no wearer lookup it
//! never makes, which matters because Ferroan does not model `AttachedAvatar`
//! at all (docs/found/Q367.md, F10). The no-target section leaves the script
//! to its unconditional 1 s with nothing sent. The three agent-beacon sections
//! — a present root avatar, a child and a bad key — are observably alike by
//! the pin's design: the body parses, gates on the presence and logs, sending
//! no packet and sleeping nothing (21478-21495), and the log is the pin's
//! `m_log` line, which no harness surface here captures; Ferroan's frame logs
//! its own line for the case (docs/found/Q367.md, F4).
//!
//! Every sending section records `tp to-agent`, `tp object-name`, `tp sim-name`,
//! `tp position` and `tp options` — the body's 0, with `look_at` dropped as the
//! overload's comment says — each one Required against the scene's own values
//! on the pin's side, and the position's three coordinates are binary
//! fractions so the read-back compares exactly. The destination's and the list
//! beacon's 1 s ride the trampolines (17537, 10550) and the start's answer
//! carries them; the touch section's own park cannot be read from a post — the
//! sleep is the same trampoline statement the state-path sections assert, and
//! the post's answer is the drive's, not the start's.
//!
//! The rules the recording cannot carry are tested beside the replay: the
//! calls without their arguments, the gone part's null-host answers, the
//! bound refusal, the detect-empty call on a plain part, and a detect record
//! whose key the pin's `TryParse` leaves at zero (17517).
//!
//! `dest-*.lsl`, `beacon-*.lsl` are the five scripts the recording is of —
//! `dest-state.lsl` runs twice and `beacon-agent.lsl` twice, as the tool's
//! inputs do — each section's `script` line ties it to its file by hash, and
//! `map.sha256` covers the recording.

use super::*;
use crate::dialog::{DialogDoor, DoorError as DialogDoorError, TeleportRequest};
use ferroan_scripting::{
    DetectRecord, DetectVars, ObjectEvent, ObjectPost, RegionNote, SceneArgs, SessionId,
};
use std::sync::mpsc;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const MAP_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and the sink's notes.
const MAP_WAIT: Duration = Duration::from_secs(30);
const MAP_SETTLE: Duration = Duration::from_millis(500);

/// The item the recording's scripts run as, and the part id the gone-part rule
/// names, distinct from every other test's.
const MAP_ITEM: u128 = 0x367_0020;
const MAP_GONE_PART: u128 = 0x367_0098;

/// The frozen clock's first reading the detect pair drives at, as the pose
/// replay's base reading is its own; the pair's sleeps are armed off it.
const MAP_DETECT_BASE_MS: u64 = 5_000;

/// The ini every section runs on: the shipped stance, as the other scene
/// replays use it. No section of this row reads a configuration line.
const MAP_INI: &str = "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// The recording's sections, in the order the oracle runs them.
const MAP_SECTIONS: [&str; 7] = [
    "dest-touch",
    "dest-attachment",
    "dest-no-target",
    "beacon-list",
    "beacon-agent-present",
    "beacon-agent-child",
    "beacon-agent-bad-key",
];

/// One recorded section: the scene it ran against, what it sent and what it
/// left the script with.
struct MapSection {
    name: String,
    prim: Uuid,
    owner: Uuid,
    prim_name: Vec<u8>,
    position: [f32; 3],
    attachment: bool,
    client: bool,
    script: String,
    sends: usize,
    detect_key: Option<String>,
    tp: Option<MapSend>,
    wake: String,
    run_state: String,
    queue: usize,
}

impl MapSection {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            prim: Uuid::nil(),
            owner: Uuid::nil(),
            prim_name: Vec::new(),
            position: [0.0; 3],
            attachment: false,
            client: false,
            script: String::new(),
            sends: 0,
            detect_key: None,
            tp: None,
            wake: String::new(),
            run_state: String::new(),
            queue: 0,
        }
    }

    /// The script's source, by the section's own name. The state script runs
    /// the attachment and no-target sections and the agent script the present
    /// and child ones, as the tool's inputs do.
    fn source(&self) -> &'static str {
        match self.name.as_str() {
            "dest-touch" => include_str!("../../../../../fixtures/script-oracle/dest-touch.lsl"),
            "dest-attachment" | "dest-no-target" => {
                include_str!("../../../../../fixtures/script-oracle/dest-state.lsl")
            }
            "beacon-list" => include_str!("../../../../../fixtures/script-oracle/beacon-list.lsl"),
            "beacon-agent-present" | "beacon-agent-child" => {
                include_str!("../../../../../fixtures/script-oracle/beacon-agent.lsl")
            }
            "beacon-agent-bad-key" => {
                include_str!("../../../../../fixtures/script-oracle/beacon-bad.lsl")
            }
            other => panic!("the recording holds no script for {other}"),
        }
    }
}

/// One sent teleport request, as the recording carries it: the four fields of
/// `SendScriptTeleportRequest` (`IClientAPI.cs` 1426 at Pin10 — "lookat does
/// nothing", the overload the body carries) beside the agent it went to.
struct MapSend {
    to_agent: Uuid,
    object_name: Vec<u8>,
    sim_name: Vec<u8>,
    position: [f32; 3],
    options: i32,
}

/// The recording and every tie it holds: the digest over it, the pin, the
/// section order, each section's script hash against the file it names, and
/// the target lines against the scene the section ran on.
fn map_recording() -> Vec<MapSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/map.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/map.sha256");
    assert_eq!(
        map_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let mut sections: Vec<MapSection> = Vec::new();
    let mut current: Option<MapSection> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(MAP_PIN),
                    "map.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words.next().expect("a section line names its section");
                assert!(
                    MAP_SECTIONS.contains(&name),
                    "the recording holds an unexpected section {name}"
                );
                assert!(words.next().is_none(), "a section line has extra words");
                if let Some(done) = current.take() {
                    sections.push(done);
                }
                current = Some(MapSection::new(name));
            }
            Some("scene") => map_scene(
                current.as_mut().expect("a scene line follows a section"),
                words,
                line,
            ),
            Some("client") => {
                let value = words.next().expect("a bare client line");
                assert!(words.next().is_none(), "a client line has extra words");
                let section = current.as_mut().expect("a section line comes first");
                section.client = match value {
                    "yes" => true,
                    "no" => false,
                    other => panic!("the client line says {other}"),
                };
            }
            Some("script") => {
                let hash = words.next().expect("a script line carries a hash");
                assert!(words.next().is_none(), "a script line has extra words");
                let section = current.as_mut().expect("a section line comes first");
                section.script = hash.to_owned();
            }
            Some("detect") => {
                // `detect 0 key <uuid>`: the one record the posted event
                // carried, in the touch section alone.
                assert_eq!(words.next(), Some("0"), "a detect line's index: {line:?}");
                assert_eq!(words.next(), Some("key"), "a detect line's field: {line:?}");
                let key = words.next().expect("a detect line carries a key");
                assert!(words.next().is_none(), "a detect line has extra words");
                let section = current.as_mut().expect("a section line comes first");
                assert!(
                    section.detect_key.is_none(),
                    "the {} section records two detect lines",
                    section.name
                );
                section.detect_key = Some(key.to_owned());
            }
            Some("sends") => {
                let count = words.next().expect("a sends line carries a count");
                assert!(words.next().is_none(), "a sends line has extra words");
                current.as_mut().expect("a section line comes first").sends =
                    count.parse().expect("a sends count is a number");
            }
            Some("tp") => map_send_field(
                current.as_mut().expect("a section line comes first"),
                words,
                line,
            ),
            Some("said") => panic!(
                "the map bodies shout on no path and the tool Requires no say, yet the {} \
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
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .run_state = value.to_owned();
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
        MAP_SECTIONS.len(),
        "the recording holds {} sections, not {}",
        sections.len(),
        MAP_SECTIONS.len()
    );
    for (section, name) in sections.iter().zip(MAP_SECTIONS.iter()) {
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
            Uuid::from_u128(MAP_GONE_PART),
            "the recording's prim is the gone part's id"
        );
        assert_eq!(
            map_sha256(section.source().as_bytes()),
            section.script,
            "the {} section's script is not the file it names",
            section.name
        );
        assert_eq!(
            section.queue, 0,
            "the {} section left {} events queued",
            section.name, section.queue
        );
        match (section.wake.as_str(), section.run_state.as_str()) {
            ("none", "Waiting") => {}
            (wake, "Sleeping") => {
                assert!(
                    wake.parse::<f32>().is_ok(),
                    "the {} section's wake is not a number: {wake}",
                    section.name
                );
            }
            (wake, state) => panic!(
                "the {} section records wake {wake} with run-state {state}, a pair no run leaves",
                section.name
            ),
        }
        // The one send the destination can make: a section that sends carries
        // its record and the seated capturing client, and the record's target
        // is the presence the section's own scene holds — the detect record's
        // key in the touch section, the owner in the attachment one.
        assert_eq!(
            section.tp.is_some(),
            section.sends == 1,
            "the {} section records {} sends and its tp record is {:?}",
            section.name,
            section.sends,
            section.tp.is_some()
        );
        assert_eq!(
            section.client,
            section.sends == 1,
            "the {} section's client stance is not its send's",
            section.name
        );
        if let Some(send) = section.tp.as_ref() {
            let want = if section.name == "dest-touch" {
                section
                    .detect_key
                    .clone()
                    .expect("the touch section records the detect key")
            } else {
                section.owner.to_string()
            };
            assert_eq!(
                send.to_agent.to_string(),
                want,
                "the {} section's target is not the presence the run seated",
                section.name
            );
            assert!(
                section.name == "dest-touch" || section.name == "dest-attachment",
                "the {} section sends, and only those two may",
                section.name
            );
        }
        assert_eq!(
            section.detect_key.is_some(),
            section.name == "dest-touch",
            "the {} section's detect line is not the touch section's",
            section.name
        );
        assert_eq!(
            section.attachment,
            section.name == "dest-attachment",
            "the {} section's attachment flag is not the pin's rig's",
            section.name
        );
    }
    sections
}

/// One `scene` line into the section it follows: the prim, its owner, the
/// prim's name, its position and the group's attachment flag, every one of
/// them the run's own.
fn map_scene(section: &mut MapSection, mut words: std::str::Split<'_, char>, line: &str) {
    while let Some(word) = words.next() {
        match word {
            "prim" => section.prim = map_uuid(words.next(), line),
            "owner" => section.owner = map_uuid(words.next(), line),
            "name" => section.prim_name = map_unhex(words.next(), line),
            "at" => section.position = map_position(&mut words, line),
            "attachment" => {
                section.attachment = match words.next().expect("a bare flag on the line") {
                    "true" => true,
                    "false" => false,
                    other => panic!("{line:?} is not a flag: {other}"),
                };
            }
            other => panic!("the scene line holds a field this replay does not read: {other}"),
        }
    }
}

/// One `tp` line's field, into the section's send record.
fn map_send_field(section: &mut MapSection, mut words: std::str::Split<'_, char>, line: &str) {
    let send = section.tp.get_or_insert_with(|| MapSend {
        to_agent: Uuid::nil(),
        object_name: Vec::new(),
        sim_name: Vec::new(),
        position: [0.0; 3],
        options: 0,
    });
    let field = words.next().expect("a tp line names its field");
    match field {
        "to-agent" => send.to_agent = map_uuid(words.next(), line),
        "object-name" => send.object_name = map_unhex(words.next(), line),
        "sim-name" => send.sim_name = map_unhex(words.next(), line),
        "position" => send.position = map_position(&mut words, line),
        "options" => send.options = map_number(words.next(), line),
        other => panic!("the tp line holds a field this replay does not read: {other}"),
    }
    assert!(words.next().is_none(), "the line {line:?} has extra words");
}

fn map_uuid(value: Option<&str>, line: &str) -> Uuid {
    Uuid::parse_str(value.unwrap_or_else(|| panic!("a bare uuid on {line:?}")))
        .unwrap_or_else(|error| panic!("{line:?} is not a uuid: {error}"))
}

fn map_number(value: Option<&str>, line: &str) -> i32 {
    value
        .unwrap_or_else(|| panic!("a bare number on {line:?}"))
        .parse()
        .unwrap_or_else(|error| panic!("{line:?} is not a number: {error}"))
}

fn map_unhex(value: Option<&str>, line: &str) -> Vec<u8> {
    let text = value.unwrap_or_else(|| panic!("a bare hex field on {line:?}"));
    assert!(text.len().is_multiple_of(2), "{line:?} carries a half byte");
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("{line:?} is not hex: {error}"))
        })
        .collect()
}

fn map_position(words: &mut std::str::Split<'_, char>, line: &str) -> [f32; 3] {
    fn axis(words: &mut std::str::Split<'_, char>, line: &str) -> f32 {
        words
            .next()
            .unwrap_or_else(|| panic!("a bare position on {line:?}"))
            .parse::<f32>()
            .unwrap_or_else(|error| panic!("{line:?} is not a position: {error}"))
    }
    [axis(words, line), axis(words, line), axis(words, line)]
}

fn map_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The spy door: every teleport the handler sends, in order, and nothing
/// else. The family's other three members belong to the dialog recording's
/// sections and the map bodies never reach them — a bound here fails the run
/// where it happened.
#[derive(Default)]
struct SpyDoor {
    teleports: Mutex<Vec<TeleportRequest>>,
}

impl SpyDoor {
    fn taken(&self) -> Vec<TeleportRequest> {
        self.teleports
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl DialogDoor for SpyDoor {
    fn send_dialog(&self, _request: &crate::dialog::DialogRequest) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
    fn send_text_box_request(
        &self,
        _request: &crate::dialog::TextBoxRequest,
        _session: &Arc<crate::terse::ViewerFeed>,
    ) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
    fn send_url_to_user(
        &self,
        _request: &crate::dialog::UrlRequest,
    ) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
    fn send_script_teleport_request(
        &self,
        request: &TeleportRequest,
    ) -> Result<(), DialogDoorError> {
        self.teleports
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        Ok(())
    }
}

/// A door that refuses on a bound. The pin's module bounds nothing and its
/// client send bound nothing either, so this is the shape of a Ferroan bound
/// and not of the pin's.
struct BoundDoor;

impl DialogDoor for BoundDoor {
    fn send_dialog(&self, _request: &crate::dialog::DialogRequest) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
    fn send_text_box_request(
        &self,
        _request: &crate::dialog::TextBoxRequest,
        _session: &Arc<crate::terse::ViewerFeed>,
    ) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
    fn send_url_to_user(
        &self,
        _request: &crate::dialog::UrlRequest,
    ) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
    fn send_script_teleport_request(
        &self,
        _request: &TeleportRequest,
    ) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
}

/// A frame holding the section's prim on the shipped layout, with the scene
/// the section's own `scene` line records installed and the door the section
/// ran behind — `None` for the moduleless sections, which Q368's production
/// door would otherwise answer for.
fn map_frame(section: &MapSection, door: Option<Arc<dyn DialogDoor>>) -> TerrainFrame {
    let mut part = crate::xml::blank_part();
    part.uuid = section.prim;
    part.owner_id = section.owner;
    part.name = String::from_utf8(section.prim_name.clone())
        .unwrap_or_else(|error| panic!("the scene line's prim name is not text: {error}"));
    part.group_position = section.position;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(MAP_ITEM);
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
        ferroan_config::Config::parse(MAP_INI).unwrap(),
    )
    .unwrap();

    // Q368 installs the production door at scene open, so `None` here is the
    // test asking for the pin's moduleless stance and has to say so: the setter
    // runs unconditionally, on every section.
    frame
        .set_dialog_door(door)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
}

/// Seat one agent on the frame: the viewer link carrying the look, the login
/// that puts the presence on the scene, and the arrival that makes it root —
/// the pin's `CompleteMovement` stage, as `save_appearance_replay.rs`'s seat
/// runs it for the same reason. A login alone leaves the seat in the pin's
/// constructor state — a child agent — and a handler's presence gate turns a
/// child away.
fn map_seat(frame: &TerrainFrame, agent: Uuid) {
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: "testfirstname".to_owned(),
            last_name: "testlastname".to_owned(),
            title: String::new(),
            visual_params: (0..40).map(|_| 0).collect(),
            texture: Vec::new(),
            height: 2.0,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at([12.5, 40.0, 23.0]));
    frame
        .arrive(agent, pose_at([12.5, 40.0, 23.0]), [1.0, 0.0, 0.0])
        .unwrap()
        .blocking_wait()
        .unwrap();
}

/// The script thread's handle, as the detect recording's replay drives it:
/// the posted object events run on the thread, as the pin's harness posts
/// them.
fn map_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// One section's run through the region-start path, as the production start
/// runs it: the outcome and the sink's notes.
fn map_start(frame: &TerrainFrame, section: &MapSection) -> (RegionScriptOutcome, Vec<RegionNote>) {
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(MAP_ITEM),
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
    let mut wait = MAP_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = MAP_SETTLE;
    }
    (outcome, notes)
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn map_scene_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(MAP_WAIT).expect("the frame did not answer")
}

/// The start's answer against the recording's `wake` and `run-state`, for the
/// sections whose script carries a `state_entry`.
fn map_assert(name: &str, outcome: &RegionScriptOutcome, section: &MapSection) {
    let wake: f32 = if section.wake == "none" {
        0.0
    } else {
        section.wake.parse::<f32>().unwrap_or_else(|error| {
            panic!(
                "the {} section's wake is not a number: {error}",
                section.name
            )
        }) / 1000.0
    };
    match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            ran_changed,
            says,
            sleep,
            finished,
            ..
        } => {
            assert_eq!(
                *sleep, wake,
                "{name}: the park is not the wake the recording carries"
            );
            if section.run_state == "Sleeping" {
                assert!(
                    !finished,
                    "{name}: the start ran to its end, and the recording leaves the script Sleeping: {outcome:?}"
                );
                assert!(
                    !ran_state_entry,
                    "{name}: state_entry ran to completion, and the recording leaves the script Sleeping: {outcome:?}"
                );
            } else {
                assert_eq!(
                    section.run_state, "Waiting",
                    "{name}: the recording's run state is neither Sleeping nor Waiting"
                );
                assert!(
                    *finished,
                    "{name}: the start did not run to its end, and the recording leaves the script Waiting: {outcome:?}"
                );
                assert!(
                    *ran_state_entry,
                    "{name}: state_entry did not run to completion, and the recording leaves the script Waiting: {outcome:?}"
                );
            }
            assert!(
                !ran_changed,
                "{name}: a changed() ran, and the sections' scripts have none: {outcome:?}"
            );
            assert!(
                says.is_empty(),
                "{name}: the start said {says:?}, and the map bodies shout on none"
            );
        }
        other => panic!("{name}: the section did not start: {other:?}"),
    }
}

/// No fault and no kill on the run: every section of this family answers its
/// calls, and only a bound refusal stops the script.
fn map_assert_alive(name: &str, notes: &[RegionNote]) {
    assert!(
        !notes
            .iter()
            .any(|note| matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
        "{name}: the script stopped: {notes:?}"
    );
}

/// One teleport request against the recording's, each one a value the
/// recording read from its own run.
fn map_compare_send(name: &str, got: &TeleportRequest, want: &MapSend) {
    assert_eq!(
        got.avatar, want.to_agent,
        "{name}: the avatar is not the presence the section seated"
    );
    assert_eq!(
        got.object_name.as_bytes(),
        want.object_name.as_slice(),
        "{name}: the object-name is not the prim's"
    );
    assert_eq!(
        got.sim_name.as_bytes(),
        want.sim_name.as_slice(),
        "{name}: the sim-name is not the script's own"
    );
    assert_eq!(
        got.position, want.position,
        "{name}: the position is not the script's own"
    );
    assert_eq!(
        got.options, want.options,
        "{name}: the options are not the body's 0"
    );
}

fn map_section<'a>(recording: &'a [MapSection], name: &str) -> &'a MapSection {
    recording
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"))
}

/// The touch section: the start holds the session with its `state_entry`-less
/// script, the replay posts the detect record the pin's own grab path built
/// through the public seam — the object-post the detect recording's run uses —
/// and the door takes the one request whose target is the record's key. The
/// post's own 1 s cannot be read here: it is the trampoline's unconditional
/// sleep (17537), the statement the state-path sections' `wake` lines and this
/// replay's start answers carry.
#[test]
fn the_touch_section_posts_the_detect_and_sends() {
    let recording = map_recording();
    let section = map_section(&recording, "dest-touch");
    let detect_key = section
        .detect_key
        .as_deref()
        .expect("the touch section records the detect key");
    let target = Uuid::parse_str(detect_key)
        .unwrap_or_else(|error| panic!("the detect key is not a uuid: {error}"));
    let door = Arc::new(SpyDoor::default());
    let frame = map_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    map_seat(&frame, target);
    let (outcome, notes) = map_start(&frame, section);
    match &outcome {
        RegionScriptOutcome::Started {
            finished,
            ran_state_entry,
            says,
            ..
        } => {
            assert!(
                *finished && !ran_state_entry && says.is_empty(),
                "dest-touch: the entry-less script's start is not the quiet hold: {outcome:?}"
            );
        }
        other => panic!("dest-touch: the section did not start: {other:?}"),
    }
    map_assert_alive("dest-touch", &notes);

    let thread = map_thread(&frame);
    thread
        .post_object(
            Uuid::from_u128(MAP_ITEM),
            ObjectPost {
                event: ObjectEvent::TouchStart,
                grab_update: false,
                pos: [0.0; 3],
                detect: DetectVars::one(DetectRecord {
                    key: detect_key.to_owned(),
                    ..Default::default()
                }),
            },
        )
        .unwrap_or_else(|error| panic!("the touch post was refused: {error}"));
    // The post is scheduled, not run: the drain is the command the detect
    // replay's pump rides, and the handler's scene call is answered inside
    // it, so the door holds the request when the pump returns.
    let report = thread
        .set_region_clock(None)
        .unwrap_or_else(|error| panic!("the dest-touch pump failed: {error}"));
    assert!(
        !report.capped,
        "dest-touch: the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );

    let sent = door.taken();
    assert_eq!(
        sent.len(),
        section.sends,
        "dest-touch: the handler sent a different count of requests"
    );
    map_compare_send(
        "dest-touch",
        sent.first().expect("dest-touch: nothing was sent"),
        section.tp.as_ref().expect("dest-touch: no record"),
    );
    assert_eq!(
        sent[0].avatar, target,
        "dest-touch: the request went to the detect record's key, not to it"
    );
}

/// The attachment section: the owner seated, the group marked attached through
/// the frame's one place that writes both halves, and the start's call taking
/// the fallback the pin's own reads — `m_host.OwnerID` (17513-17514), the
/// object's owner, and no wearer lookup it never makes.
#[test]
fn the_attachment_section_sends_to_the_owner() {
    let recording = map_recording();
    let section = map_section(&recording, "dest-attachment");
    assert!(
        section.attachment,
        "dest-attachment: the pin's rig did not mark the group attached"
    );
    let door = Arc::new(SpyDoor::default());
    let frame = map_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    map_seat(&frame, section.owner);
    let local_id = frame
        .local_id_of_uuid(section.prim)
        .expect("the recording's prim is on the frame");
    // The group-side mark is the half the handler reads — `objects.describe`'s
    // `attachment` — written as the frame's own attachment tests write it; no
    // presence-side list is involved.
    frame.objects.set_attachment(local_id, 4);
    assert!(
        frame.objects.describe(local_id).expect("facts").attachment,
        "the attachment mark did not land on the part"
    );
    let (outcome, notes) = map_start(&frame, section);
    map_assert("dest-attachment", &outcome, section);
    map_assert_alive("dest-attachment", &notes);
    let sent = door.taken();
    assert_eq!(
        sent.len(),
        section.sends,
        "dest-attachment: the handler sent a different count of requests"
    );
    map_compare_send(
        "dest-attachment",
        sent.first().expect("dest-attachment: nothing was sent"),
        section
            .tp
            .as_ref()
            .expect("dest-attachment: the recording carries no send"),
    );
    assert_eq!(
        sent[0].avatar, section.owner,
        "dest-attachment: the fallback is not the part's owner"
    );
}

/// The no-target section: no detect, no attachment, nothing seated — the
/// target stays the zero key, the send is skipped and the unconditional 1 s
/// (17537) is the whole of the run.
#[test]
fn the_no_target_section_sends_nothing() {
    let recording = map_recording();
    let section = map_section(&recording, "dest-no-target");
    assert!(
        !section.attachment,
        "dest-no-target: the pin's rig marked the group attached"
    );
    let door = Arc::new(SpyDoor::default());
    let frame = map_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let (outcome, notes) = map_start(&frame, section);
    map_assert("dest-no-target", &outcome, section);
    map_assert_alive("dest-no-target", &notes);
    assert!(
        door.taken().is_empty(),
        "dest-no-target: a targetless call sent a request"
    );
}

/// The list beacon: the 1 s and nothing else — the pin's own comment says the
/// silence is on purpose (10548-10550) — with the door installed to prove the
/// no-send stance is the handler's and not a missing circuit.
#[test]
fn the_list_beacon_sleeps_and_sends_nothing() {
    let recording = map_recording();
    let section = map_section(&recording, "beacon-list");
    let door = Arc::new(SpyDoor::default());
    let frame = map_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let (outcome, notes) = map_start(&frame, section);
    map_assert("beacon-list", &outcome, section);
    map_assert_alive("beacon-list", &notes);
    assert_eq!(
        section.wake, "1000",
        "beacon-list: the list beacon left no sleep"
    );
    assert!(
        door.taken().is_empty(),
        "beacon-list: the list beacon sent something"
    );
}

/// The present agent's beacon: the parse, the presence gate and the log line —
/// no packet and no sleep (21478-21495), so the start answers the quiet hold
/// and the door takes nothing. The seated agent is the key the section's own
/// script names.
#[test]
fn the_present_agent_beacon_is_quiet() {
    let recording = map_recording();
    let section = map_section(&recording, "beacon-agent-present");
    let key = map_script_key(section.source());
    let agent = Uuid::parse_str(&key).unwrap_or_else(|error| {
        panic!("beacon-agent-present: the script's key is not a uuid: {error}")
    });
    let door = Arc::new(SpyDoor::default());
    let frame = map_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    map_seat(&frame, agent);
    let (outcome, notes) = map_start(&frame, section);
    map_assert("beacon-agent-present", &outcome, section);
    map_assert_alive("beacon-agent-present", &notes);
    assert_eq!(
        section.wake, "none",
        "beacon-agent-present: the agent beacon slept"
    );
    assert!(
        door.taken().is_empty(),
        "beacon-agent-present: the agent beacon sent something"
    );
}

/// The child agent's beacon: the presence gate turns the child away (21487-
/// 21488) and the run is observably the present one's — the pin's design, and
/// what the child shape tests beside the recording reach.
#[test]
fn the_child_agent_beacon_is_quiet() {
    let recording = map_recording();
    let section = map_section(&recording, "beacon-agent-child");
    let key = map_script_key(section.source());
    let agent = Uuid::parse_str(&key).unwrap_or_else(|error| {
        panic!("beacon-agent-child: the script's key is not a uuid: {error}")
    });
    let door = Arc::new(SpyDoor::default());
    let frame = map_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    map_seat(&frame, agent);
    frame.set_child(agent, true).unwrap();
    wait_frames(&frame, 2);
    let (outcome, notes) = map_start(&frame, section);
    map_assert("beacon-agent-child", &outcome, section);
    map_assert_alive("beacon-agent-child", &notes);
    assert_eq!(
        section.wake, "none",
        "beacon-agent-child: the child beacon slept"
    );
    assert!(
        door.taken().is_empty(),
        "beacon-agent-child: the child agent's beacon sent something"
    );
}

/// The bad key's beacon: the parse fails and the body returns silently
/// (21485) — the section's script names a key no `UUID.TryParse` takes, which
/// the replay reads off the script the section's hash ties it to.
#[test]
fn the_bad_key_beacon_is_quiet() {
    let recording = map_recording();
    let section = map_section(&recording, "beacon-agent-bad-key");
    let key = map_script_key(section.source());
    assert!(
        Uuid::parse_str(&key).is_err(),
        "beacon-agent-bad-key: the script's key parses, and the section is not the bad key's"
    );
    let door = Arc::new(SpyDoor::default());
    let frame = map_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let (outcome, notes) = map_start(&frame, section);
    map_assert("beacon-agent-bad-key", &outcome, section);
    map_assert_alive("beacon-agent-bad-key", &notes);
    assert_eq!(
        section.wake, "none",
        "beacon-agent-bad-key: the bad key slept"
    );
    assert!(
        door.taken().is_empty(),
        "beacon-agent-bad-key: the bad key sent something"
    );
}

/// The key the section's script names: the first quoted string its call
/// carries.
fn map_script_key(source: &str) -> String {
    let mut parts = source.split('"');
    parts.next();
    parts
        .next()
        .expect("a section script names its key in quotes")
        .to_owned()
}

/// The calls without their arguments: the shape the generated arm's counts
/// check cannot produce (each marker's `args=` rides every call), refused on
/// the frame's own request channel — and the list beacon's answer, which reads
/// no argument at all (10548-10551).
#[test]
fn a_call_without_its_arguments_is_refused() {
    let recording = map_recording();
    let section = map_section(&recording, "dest-attachment");
    let frame = map_frame(section, None);
    assert_eq!(
        map_scene_call(
            &frame,
            SceneCall {
                func: SCENE_MAP_DESTINATION,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(section.prim),
                item: None,
                args: SceneArgs::default(),
            },
        ),
        SceneAnswer::Failed("llMapDestination arrived without its simname and position".into()),
        "the destination call without its arguments was not refused"
    );
    assert_eq!(
        map_scene_call(
            &frame,
            SceneCall {
                func: SCENE_MAP_BEACON,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(section.prim),
                item: None,
                args: SceneArgs::default(),
            },
        ),
        SceneAnswer::Failed("llMapBeacon arrived without its agent and text".into()),
        "the agent beacon's call without its arguments was not refused"
    );
    assert_eq!(
        map_scene_call(
            &frame,
            SceneCall {
                func: SCENE_MAP_BEACON_REGION,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(section.prim),
                item: None,
                args: SceneArgs::default(),
            },
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the list beacon's argument-free call was not the value"
    );
}

/// The pin's null-host rule (D181) on the map family: a scene call whose part
/// is gone — the owner names no live part, in either owner shape — answers the
/// value with nothing sent. The agent beacon returns on a null host before
/// every check (21483); the destination has no such check and would throw on
/// `m_host` mid-call (docs/found/Q367.md, F5), which the frame's skip stands
/// in for, its 1 s riding the trampoline it does on every path.
#[test]
fn a_gone_part_answers_the_null_host() {
    let recording = map_recording();
    let section = map_section(&recording, "dest-attachment");
    for owner in [
        SceneOwner::Part(Uuid::from_u128(MAP_GONE_PART)),
        SceneOwner::Local(4242),
    ] {
        let door = Arc::new(SpyDoor::default());
        let frame = map_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
        for (func, args) in [
            (
                SCENE_MAP_DESTINATION,
                SceneArgs {
                    texts: vec![b"MapSim".to_vec()],
                    vectors: vec![[1.5, 2.25, 3.5]],
                    ..SceneArgs::default()
                },
            ),
            (
                SCENE_MAP_BEACON,
                SceneArgs {
                    texts: vec![
                        b"00000000-0000-0000-0000-000000000001".to_vec(),
                        b"beacon text".to_vec(),
                    ],
                    ..SceneArgs::default()
                },
            ),
        ] {
            let answer = map_scene_call(
                &frame,
                SceneCall {
                    func,
                    session: SessionId::Item(Uuid::nil()),
                    owner,
                    item: None,
                    args,
                },
            );
            assert_eq!(
                answer,
                SceneAnswer::Value(SceneValue::Void),
                "the gone part's {func} call is not the pin's null host"
            );
        }
        assert!(
            door.taken().is_empty(),
            "the gone part's calls sent a request"
        );
    }
}

/// A module bound's refusal: the pin's module bounds nothing, so this is
/// Ferroan's own bound reporting through the frame's established shape — the
/// script stops with the refusal — and not a behaviour the recording carries.
#[test]
fn a_bound_refusal_stops_the_script() {
    let recording = map_recording();
    let section = map_section(&recording, "dest-attachment");
    let frame = map_frame(section, Some(Arc::new(BoundDoor) as Arc<dyn DialogDoor>));
    map_seat(&frame, section.owner);
    let local_id = frame
        .local_id_of_uuid(section.prim)
        .expect("the recording's prim is on the frame");
    // The group-side mark is the half the handler reads — `objects.describe`'s
    // `attachment` — written as the frame's own attachment tests write it; no
    // presence-side list is involved.
    frame.objects.set_attachment(local_id, 4);
    assert!(
        frame.objects.describe(local_id).expect("facts").attachment,
        "the attachment mark did not land on the part"
    );
    let (outcome, notes) = map_start(&frame, section);
    // The shim's `FERROAN_SCENE_THROW` raises the answer's own text and
    // records it as the thread's kill, so the start answers that text and not
    // the engine's generic runtime error, as the gate denials' shape is.
    let stop = "llMapDestination was refused by a module bound".to_owned();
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

/// The detect-empty shape on a plain part: the handler-level call with no
/// detect published and no attachment to fall back on keeps the zero target
/// (17517), skips the send and answers the value — the branch the recording's
/// no-target section reaches through the pin's own scene.
#[test]
fn a_detect_free_call_on_a_plain_part_sends_nothing() {
    let recording = map_recording();
    let section = map_section(&recording, "dest-no-target");
    let door = Arc::new(SpyDoor::default());
    let frame = map_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let answer = map_scene_call(
        &frame,
        SceneCall {
            func: SCENE_MAP_DESTINATION,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(section.prim),
            item: None,
            args: SceneArgs {
                texts: vec![b"MapSim".to_vec()],
                vectors: vec![[1.5, 2.25, 3.5]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the detect-free call was not the value"
    );
    assert!(
        door.taken().is_empty(),
        "the detect-free call sent a request"
    );
}

/// The detect pair on one frame: the parseable key's request goes to the
/// seated detect target — the recording's own key — and the unparseable key's
/// post on the same frame adds nothing, the parse failure keeping the zero
/// target the way the pin's `TryParse` leaves it (17517's gate) while the
/// attachment fallback belongs to the empty record's `else` alone (17505-
/// 17515). Seating the owner beside the target is what gives the emptiness
/// its teeth: the earlier shape seated no presence at all, so the handler's
/// presence gate turned away any target and the test passed for a parse
/// failure answering the owner. The second post's processing is witnessed by
/// the session's own state — the unconditional 1 s (17537) arms a sleep after
/// the first post's, and the wake reading moves past it.
///
/// Two sequencings keep the pair honest. The clock is frozen before the first
/// post and moved by hand after it: the thread's own passes drive a runnable
/// session whenever one appears, so a post made under the live clock sleeps
/// at the live reading and the pair's arithmetic would race the loop; under
/// the freeze every reading — this test's drains and the thread's own passes
/// alike — is the frozen value, and the sleeps arm at the readings exactly.
/// And the unparseable post lands after the first handler has finished and
/// the session settled, not while it sleeps: a post made during the park is
/// delivered by the drive that resumes the handler, and that drive publishes
/// nothing — Q494's recorded gap (3), one publication per drive — so the
/// resumed delivery reads the parked event's array and, measured in
/// docs/found/Q367.md F14, sends a second request the pin's per-event
/// `RunningEvent` does not. The pair's rule — the parse failure's own answer —
/// is exercised in the window where the two agree.
#[test]
fn the_unparseable_detect_key_sends_nothing_beside_a_parsed_one() {
    let recording = map_recording();
    let section = map_section(&recording, "dest-touch");
    let detect_key = section
        .detect_key
        .as_deref()
        .expect("the touch section records the detect key");
    let target = Uuid::parse_str(detect_key)
        .unwrap_or_else(|error| panic!("the detect key is not a uuid: {error}"));
    let door = Arc::new(SpyDoor::default());
    let frame = map_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    map_seat(&frame, target);
    map_seat(&frame, section.owner);
    let (_outcome, notes) = map_start(&frame, section);
    map_assert_alive("the unparseable detect", &notes);
    let thread = map_thread(&frame);
    let item = Uuid::from_u128(MAP_ITEM);

    // The freeze, before any post: from here every reading is the frozen one.
    let report = thread
        .set_region_clock(Some(MAP_DETECT_BASE_MS))
        .unwrap_or_else(|error| panic!("the freeze failed: {error}"));
    assert!(
        !report.capped,
        "the detect pair: the freezing drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );

    // The parseable post — the pair's anchor: the detect branch's target is
    // seated, and the send goes to it.
    thread
        .post_object(
            item,
            ObjectPost {
                event: ObjectEvent::TouchStart,
                grab_update: false,
                pos: [0.0; 3],
                detect: DetectVars::one(DetectRecord {
                    key: detect_key.to_owned(),
                    ..Default::default()
                }),
            },
        )
        .unwrap_or_else(|error| panic!("the parsed post was refused: {error}"));
    let report = thread
        .set_region_clock(Some(MAP_DETECT_BASE_MS))
        .unwrap_or_else(|error| panic!("the parsed pump failed: {error}"));
    assert!(
        !report.capped,
        "the parsed detect: the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    let sent = door.taken();
    assert_eq!(
        sent.len(),
        1,
        "the parsed detect key sent {} requests",
        sent.len()
    );
    assert_eq!(
        sent[0].avatar, target,
        "the parsed detect key's request did not go to the detect target"
    );
    let state = thread
        .session_state(item)
        .unwrap_or_else(|error| panic!("the parsed read-back failed: {error}"))
        .expect("the session is held");
    assert_eq!(
        state.runstate.name(),
        "Sleeping",
        "the parsed post did not leave the script asleep"
    );
    assert_eq!(
        state.wake,
        Some(MAP_DETECT_BASE_MS + 1000),
        "the parsed post's 1 s is not parked at the frozen reading plus the second"
    );

    // The first sleep ends and the handler finishes: the session settles, so
    // the second post below is delivered by a drive of its own and not by the
    // resume drive (the doc comment's gap-(3) sequencing).
    let report = thread
        .set_region_clock(Some(MAP_DETECT_BASE_MS + 1500))
        .unwrap_or_else(|error| panic!("the resume pump failed: {error}"));
    assert!(
        !report.capped,
        "the detect pair: the resume drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    let state = thread
        .session_state(item)
        .unwrap_or_else(|error| panic!("the resume read-back failed: {error}"))
        .expect("the session is held");
    assert_eq!(
        state.runstate.name(),
        "Waiting",
        "the first handler did not finish and settle before the second post"
    );
    assert_eq!(
        state.wake, None,
        "the first handler's sleep still holds the session: {:?}",
        state.wake
    );

    // The unparseable post on the same frame, delivered by a drive whose head
    // publishes its own record.
    thread
        .post_object(
            item,
            ObjectPost {
                event: ObjectEvent::TouchStart,
                grab_update: false,
                pos: [0.0; 3],
                detect: DetectVars::one(DetectRecord {
                    key: "not-a-key".to_owned(),
                    ..Default::default()
                }),
            },
        )
        .unwrap_or_else(|error| panic!("the unparseable post was refused: {error}"));
    let report = thread
        .set_region_clock(Some(MAP_DETECT_BASE_MS + 1500))
        .unwrap_or_else(|error| panic!("the unparseable pump failed: {error}"));
    assert!(
        !report.capped,
        "the unparseable detect: the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    let sent = door.taken();
    assert_eq!(
        sent.len(),
        1,
        "the pair sent {} requests: the unparseable detect key's post added one",
        sent.len()
    );
    assert_eq!(
        sent[0].avatar, target,
        "the pair's request is not the detect target's"
    );
    let state = thread
        .session_state(item)
        .unwrap_or_else(|error| panic!("the unparseable read-back failed: {error}"))
        .expect("the session is held");
    assert_eq!(
        state.runstate.name(),
        "Sleeping",
        "the unparseable post did not leave the script asleep"
    );
    assert_eq!(
        state.wake,
        Some(MAP_DETECT_BASE_MS + 1500 + 1000),
        "the unparseable post's own 1 s was not armed at the second reading: the post either never ran or never called"
    );
}
