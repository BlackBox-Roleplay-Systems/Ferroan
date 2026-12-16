// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q443's remote-data recording against the pin: `fixtures/script-oracle/
//! remote-data.txt`, written by `tools/script-oracle` from a real Phlox
//! engine on the Tranquillity pin (the harness registers the pin's own
//! `XMLRPCModule`, posts an inbound request at it and records the event, the
//! reply body and the close; the no-module run records the return values),
//! replayed here on the Ferroan frame through the region-start path with the
//! real [`XmlRpcModule`] behind the real [`XmlRpcDoor`].
//!
//! Every said line is compared byte for byte, the deprecation shout with it,
//! and the module's two outcomes — the answered first inbound and the
//! closed-channel fault of the second — are compared against the lines the
//! pin's own module answered. The channel and the message id are the module's
//! generated UUIDs (XMLRPCModule.cs 537, 236): the recording carries
//! their shape only, and the replay reads the channel off the script's own
//! channel-7 say the way the C# tool does, posts the inbound request with it,
//! and checks the shape itself.
//!
//! The door the replay installs is a spy over the real one: it records the
//! four calls the pin's bodies make, so the replay proves the call sequence
//! the recording cannot carry (open, send, the NULL_KEY reply and close of
//! state_entry, then the inbound event's reply and close) and waits for the
//! close deterministically — the second inbound must find the channel gone,
//! and the wait is the door's own record, not a sleep.
//!
//! The type-3 flow — the send answer the pump posts (`XmlRequest.cs` 91-111)
//! — has no C# recording: the loopback destination the script sends to is
//! refused by the module's filter (385-389) and no listener may bind a port
//! in a test (Q568's transport row owns the mount). The type-3 test covers it
//! over an inline transport instead, citing the pin's send path per step.
//!
//! The tests after it carry the review's two fixes, which the recording
//! cannot: the event slots' key semantics (the engine's `key` declarations —
//! the `==`, `if` and `(string)` a script's handler runs on them) and the
//! pin's outbound pre-check (`LSLSystemAPI.cs` 15521-15522, `OutboundAllowed`
//! 15193-15202) over a mounted HTTP module: the refusal's empty text, its
//! one-second sleep, its YEngine-form shout and that shout's 1023-unit cut.

use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use ferroan_region::script_http::{Dns, HttpConfig, ScriptHttp};
use ferroan_region::xmlrpc::{
    FAULT_CODE, FAULT_INVALID_CHANNEL, OutboundCall, OutboundResult, XmlRpcConfig, XmlRpcModule,
    XmlRpcOutcome, XmlRpcReply, XmlValue, parse_call,
};
use ferroan_region::xmlrpc_door::XmlRpcDoor;
use ferroan_scene::remote_data::{DoorError, RemoteDataDoor, ReplyOutcome};
use ferroan_scene::{
    EngineLayout, INV_TYPE_LSL, InventoryItem, ObjectGroup, ObjectPart, RegionNote,
    RegionScriptItem, RegionScriptOutcome, RegionSink, TerrainFrame, blank_part,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const REMOTE_DATA_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the sink's notes. The sections' own sleeps
/// run for several seconds (the trampolines' three and one, accumulated), so
/// the cap carries the whole flow with room for a loaded host.
const REMOTE_DATA_WAIT: Duration = Duration::from_secs(60);

/// The window that proves nothing more arrives: a fixed window after the
/// script settled, the shape the scale replay's settle check uses.
const REMOTE_DATA_QUIET: Duration = Duration::from_millis(1500);

/// The ids of the replay's sections, distinct per test.
const MODULE_PART: u128 = 0x4430_0001;
const MODULE_ITEM: u128 = 0x4430_0011;
const MODULE_ASSET: u128 = 0x4430_0021;
const NOMODULE_ITEM: u128 = 0x4430_0013;
const SEND_PART: u128 = 0x4430_0002;
const SEND_ITEM: u128 = 0x4430_0012;
const SEND_ASSET: u128 = 0x4430_0022;
const KEY_PART: u128 = 0x4430_0003;
const KEY_ITEM: u128 = 0x4430_0014;
const KEY_ASSET: u128 = 0x4430_0023;
const REFUSE_PART: u128 = 0x4430_0004;
const REFUSE_ITEM: u128 = 0x4430_0015;
const REFUSE_ASSET: u128 = 0x4430_0024;
const TRUNC_PART: u128 = 0x4430_0005;
const TRUNC_ITEM: u128 = 0x4430_0016;
const TRUNC_ASSET: u128 = 0x4430_0025;
const SURR_PART: u128 = 0x4430_0006;
const SURR_ITEM: u128 = 0x4430_0017;
const SURR_ASSET: u128 = 0x4430_0026;

/// The port the module is enabled at (the recording's config carries 9100;
/// the value is inert without `PostInitialise`, XMLRPCModule.cs 127-140).
const MODULE_PORT: i32 = 9100;

/// The debug channel the deprecation shout rides (SlConst.cs 77).
const DEBUG_CHANNEL: i32 = 2147483647;

// ── The recording ────────────────────────────────────────────────────────────

/// One recorded section: its name, the engine, the script hash, the world's
/// module answer, the said bytes, the shouts, and the module section's three
/// tool-side facts.
#[derive(Clone)]
struct RemoteDataSection {
    name: String,
    engine: String,
    script: String,
    world_module: bool,
    says: Vec<Vec<u8>>,
    errors: Vec<Vec<u8>>,
    chan_shape: Option<bool>,
    first: Option<String>,
    second: Option<String>,
}

impl RemoteDataSection {
    fn new(name: String) -> Self {
        Self {
            name,
            engine: String::new(),
            script: String::new(),
            world_module: false,
            says: Vec::new(),
            errors: Vec::new(),
            chan_shape: None,
            first: None,
            second: None,
        }
    }
}

struct RemoteDataRecording {
    script: &'static str,
    module: RemoteDataSection,
    nomodule: RemoteDataSection,
}

impl RemoteDataRecording {
    fn section(&self, name: &str) -> &RemoteDataSection {
        if name == "module" {
            return &self.module;
        }
        if name == "nomodule" {
            return &self.nomodule;
        }
        panic!("the recording holds no {name} section")
    }
}

/// The recording and its ties: the digest over it, the pin, and the script
/// hash tying both sections to `remote-data.lsl`. The parse fails loudly on
/// any line it does not know, so a recording that grows a fact the replay
/// ignores fails here.
fn remote_data_recording() -> RemoteDataRecording {
    let text = include_str!("../../../fixtures/script-oracle/remote-data.txt");
    let digest = include_str!("../../../fixtures/script-oracle/remote-data.sha256");
    assert_eq!(
        hex(&Sha256::digest(text.as_bytes())),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script = include_str!("../../../fixtures/script-oracle/remote-data.lsl");
    let script_hash = hex(&Sha256::digest(script.as_bytes()));

    let mut sections: Vec<RemoteDataSection> = Vec::new();
    let mut current: Option<RemoteDataSection> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(words.next(), Some(REMOTE_DATA_PIN), "the pin moved");
                assert!(current.is_none(), "a pin line inside a section");
            }
            Some("section") => {
                if let Some(done) = current.take() {
                    sections.push(done);
                }
                current = Some(RemoteDataSection::new(
                    words
                        .next()
                        .unwrap_or_else(|| panic!("a section has no name"))
                        .to_owned(),
                ));
            }
            Some(field) => {
                let section = current.get_or_insert_with(|| RemoteDataSection::new(String::new()));
                match field {
                    "engine" => section.engine = words.next().unwrap_or("").to_owned(),
                    "script" => section.script = words.next().unwrap_or("").to_owned(),
                    "world-module" => {
                        section.world_module = match words.next() {
                            Some("yes") => true,
                            Some("no") => false,
                            other => panic!("the world-module line reads {other:?}"),
                        };
                    }
                    "said" => {
                        assert_eq!(words.next(), Some("0"), "a said line off channel 0");
                        section.says.push(unhex(
                            words
                                .next()
                                .unwrap_or_else(|| panic!("a said line has no hex")),
                        ));
                    }
                    "error" => section.errors.push(unhex(
                        words
                            .next()
                            .unwrap_or_else(|| panic!("an error line has no hex")),
                    )),
                    "chan-shape" => {
                        section.chan_shape = Some(match words.next() {
                            Some("yes") => true,
                            Some("no") => false,
                            other => panic!("the chan-shape line reads {other:?}"),
                        });
                    }
                    "first" => section.first = Some(rest(line, "first ").to_owned()),
                    "second" => section.second = Some(rest(line, "second ").to_owned()),
                    other => panic!("the recording carries an unknown line: {other}"),
                }
            }
            None => {}
        }
    }
    if let Some(done) = current.take() {
        sections.push(done);
    }
    assert_eq!(
        sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["module", "nomodule"],
        "the sections are not the two the oracle runs, in order"
    );
    for section in &sections {
        assert_eq!(
            section.engine, "InWorldz.Phlox",
            "the engine is not the pin's"
        );
        assert_eq!(
            section.script, script_hash,
            "the script hash does not tie to remote-data.lsl"
        );
    }
    let module = sections[0].clone();
    let nomodule = sections[1].clone();
    assert!(
        module.world_module && !nomodule.world_module,
        "the world-module lines are wrong"
    );
    assert_eq!(
        module.says.len(),
        7,
        "the module section does not carry seven said lines"
    );
    assert_eq!(
        nomodule.says.len(),
        3,
        "the no-module section does not carry three said lines"
    );
    assert_eq!(
        module.errors.len(),
        1,
        "the module section does not carry one shout"
    );
    assert_eq!(
        nomodule.errors.len(),
        1,
        "the no-module section does not carry one shout"
    );
    assert_eq!(
        module.chan_shape,
        Some(true),
        "the channel line is not UUID-shaped"
    );
    assert!(
        module.first.is_some() && module.second.is_some(),
        "the module section lost an outcome"
    );
    assert_eq!(
        module.first.as_deref(),
        Some("fault=none string=pong int=99"),
        "the first inbound is not the script's answer"
    );
    assert_eq!(
        module.second.as_deref(),
        Some(format!("fault={FAULT_CODE} {FAULT_INVALID_CHANNEL}").as_str()),
        "the second inbound is not the closed channel's fault"
    );
    RemoteDataRecording {
        script,
        module,
        nomodule,
    }
}

fn rest<'a>(line: &'a str, prefix: &str) -> &'a str {
    line.strip_prefix(prefix)
        .unwrap_or_else(|| panic!("the line {line:?} does not start with {prefix:?}"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0, "an odd-length hex line");
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("bad hex {text:?}: {error}"))
        })
        .collect()
}

// ── The frame, the module and the spy door ───────────────────────────────────

/// The stored part the replay rezzes into: a blank part carrying one running
/// LSL item (the region start's own read of the stored scene).
fn replay_part(part_id: u128, item: u128, asset: u128) -> ObjectPart {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(part_id);
    part.items.push(InventoryItem {
        item_id: Uuid::from_u128(item),
        parent_part_id: Uuid::nil(),
        asset_id: Uuid::from_u128(asset),
        parent_id: Uuid::nil(),
        inv_type: INV_TYPE_LSL,
        asset_type: 7,
        name: "script".to_owned(),
        description: String::new(),
        creation_date: 0,
        creator_id: Uuid::nil().to_string(),
        xml_creator_data: None,
        owner_id: Uuid::nil(),
        last_owner_id: Uuid::nil(),
        group_id: Uuid::nil(),
        next_permissions: 0,
        current_permissions: 0,
        base_permissions: 0,
        everyone_permissions: 0,
        group_permissions: 0,
        flags: 0,
        experience_id: Uuid::nil(),
        running: true,
        // Q476's two permission columns, zero as every loaded item
        // carries them; the remote-data handlers read the item id alone.
        perms_granter: Uuid::nil(),
        perms_mask: 0,
    });
    part
}

fn replay_frame(part: ObjectPart) -> Arc<TerrainFrame> {
    Arc::new(
        TerrainFrame::with_objects(
            None,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![part],
            }]),
            None,
        )
        .unwrap(),
    )
}

/// The spy over the real door: the four calls the pin's bodies make, recorded
/// in order. The drain is the frame pump's every-tick call and stays out of
/// the record.
struct SpyDoor {
    inner: XmlRpcDoor,
    calls: Mutex<Vec<String>>,
}

impl SpyDoor {
    fn count(&self, call: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.as_str() == call)
            .count()
    }

    fn log(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, call: &str) {
        self.calls.lock().unwrap().push(call.to_owned());
    }
}

impl RemoteDataDoor for SpyDoor {
    fn enabled(&self) -> bool {
        self.inner.enabled()
    }

    fn open(&self, local: u32, item: Uuid, proposed: Uuid) -> Result<Uuid, DoorError> {
        self.record("open");
        self.inner.open(local, item, proposed)
    }

    fn outbound_allowed(&self, dest: &str) -> bool {
        self.record("allowed");
        self.inner.outbound_allowed(dest)
    }

    fn send(
        &self,
        local: u32,
        item: Uuid,
        channel: &str,
        dest: &str,
        idata: i32,
        sdata: &str,
    ) -> Result<Uuid, DoorError> {
        self.record("send");
        self.inner.send(local, item, channel, dest, idata, sdata)
    }

    fn reply(
        &self,
        channel: &str,
        message_id: &str,
        sdata: &str,
        idata: i32,
    ) -> Result<ReplyOutcome, DoorError> {
        self.record("reply");
        self.inner.reply(channel, message_id, sdata, idata)
    }

    fn close(&self, channel: &str) -> Result<(), DoorError> {
        self.record("close");
        self.inner.close(channel)
    }

    fn drain(&self) -> Vec<(Uuid, ferroan_scene::RemoteDataPost)> {
        self.inner.drain()
    }
}

/// The module behind the door: enabled at the port, over the default DNS.
fn replay_module() -> Arc<XmlRpcModule> {
    Arc::new(XmlRpcModule::new(XmlRpcConfig::new(MODULE_PORT, 0), &Dns::default()).unwrap())
}

// ── The sink and its collection ──────────────────────────────────────────────

/// Everything the sink handed over, bucketed by channel.
#[derive(Default)]
struct Notes {
    says: Vec<ferroan_scene::HostSay>,
}

impl Notes {
    fn push(&mut self, note: RegionNote) {
        match note {
            RegionNote::Says(more) => self.says.extend(more),
            RegionNote::Ran(_) => {}
            RegionNote::Fault(fault) => panic!("the session faulted: {fault}"),
            RegionNote::Killed { message } => panic!("the script was killed: {message}"),
        }
    }

    fn channel(&self, want: i32) -> Vec<&ferroan_scene::HostSay> {
        self.says.iter().filter(|say| say.channel == want).collect()
    }

    fn texts(&self, want: i32) -> Vec<Vec<u8>> {
        self.channel(want)
            .into_iter()
            .map(|say| say.message.clone())
            .collect()
    }
}

/// Collects the sink's notes into `notes` until `want` holds, or the cap
/// passes. The cap panics with what arrived, so a stalled flow says where it
/// stalled.
fn collect_into(rx: &mpsc::Receiver<RegionNote>, notes: &mut Notes, want: impl Fn(&Notes) -> bool) {
    let until = Instant::now() + REMOTE_DATA_WAIT;
    while !want(notes) {
        let left = until.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "the flow stalled: {:?}", notes.says);
        match rx.recv_timeout(left.min(Duration::from_millis(200))) {
            Ok(note) => notes.push(note),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("the sink went away: {:?}", notes.says)
            }
        }
    }
}

/// The fixed window that proves nothing more arrives: no say note within it.
fn assert_quiet(rx: &mpsc::Receiver<RegionNote>) {
    loop {
        match rx.recv_timeout(REMOTE_DATA_QUIET) {
            Ok(RegionNote::Ran(_)) => {}
            Ok(note) => panic!("a note arrived in the quiet window: {note:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) => return,
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("the sink went away"),
        }
    }
}

/// One inbound `methodCall` body, spelled the way the C# tool spells it (the
/// sibling oracle's request builder, over the module's own parser).
fn request_body(channel: &str, int_value: &str, string_value: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><methodCall><methodName>llRemoteData</methodName>\
         <params><param><value><struct>\
         <member><name>Channel</name><value><string>{channel}</string></value></member>\
         <member><name>IntValue</name><value><i4>{int_value}</i4></value></member>\
         <member><name>StringValue</name><value><string>{string_value}</string></value></member>\
         </struct></value></param></params></methodCall>"
    )
}

/// The outcome line in the recording's grammar: the answered reply's two
/// fields, or the fault's code and text.
fn outcome_line(outcome: &XmlRpcOutcome) -> String {
    match outcome {
        XmlRpcOutcome::Reply(XmlRpcReply::Answered {
            string_value,
            int_value,
        }) => format!("fault=none string={string_value} int={int_value}"),
        XmlRpcOutcome::Reply(XmlRpcReply::Fault { code, text }) => format!("fault={code} {text}"),
        XmlRpcOutcome::Reply(XmlRpcReply::Empty) => "fault=none empty".to_owned(),
        XmlRpcOutcome::Threw(_) => "threw".to_owned(),
    }
}

/// The inbound call over a wait that counts its polls and sleeps them: the
/// module's own loop shape (300 ms polls to 9000 ms, XMLRPCModule.cs
/// 485-489), with the frame, the script thread and the door answering from
/// their own threads while this one waits.
fn drive_inbound(module: &XmlRpcModule, body: &str) -> (XmlRpcOutcome, usize) {
    let call = parse_call(body.as_bytes()).unwrap_or_else(|error| panic!("parse: {error:?}"));
    let polls = Arc::new(Mutex::new(0usize));
    let counter = Arc::clone(&polls);
    let outcome = module
        .handle_request(&call, &mut move |milliseconds: i64| {
            *counter.lock().unwrap() += 1;
            thread::sleep(Duration::from_millis(milliseconds.max(0) as u64));
        })
        .unwrap_or_else(|error| panic!("handle_request: {error:?}"));
    (outcome, *polls.lock().unwrap())
}

/// The channel-7 line's channel, after the shape assert.
fn channel_of(notes: &Notes) -> String {
    let lines = notes.channel(7);
    assert_eq!(
        lines.len(),
        1,
        "the script carried {} channel-7 lines",
        lines.len()
    );
    let text = String::from_utf8_lossy(&lines[0].message).into_owned();
    let channel = text
        .strip_prefix("chan ")
        .unwrap_or_else(|| panic!("the channel-7 line is not the channel say: {text:?}"));
    assert!(
        is_uuid_shape(channel),
        "the open event's channel is not a UUID: {channel:?}"
    );
    channel.to_owned()
}

/// The UUID shape the module's generated texts carry (UUID.Random): 36
/// characters, hyphens at 8, 13, 18 and 23, hex elsewhere.
fn is_uuid_shape(text: &str) -> bool {
    text.len() == 36
        && text.chars().enumerate().all(|(index, character)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                character == '-'
            } else {
                character.is_ascii_hexdigit()
            }
        })
}

// ── The runs ─────────────────────────────────────────────────────────────────

/// The module section: the open event, the inbound request the tool posts, the
/// script's answer, the close's fault, and every said line against the pin's.
#[test]
fn the_module_section_matches_the_pin_recording() {
    let recording = remote_data_recording();
    let section = recording.section("module");

    let module = replay_module();
    let door = Arc::new(SpyDoor {
        inner: XmlRpcDoor::new(
            Arc::clone(&module),
            Dns::default(),
            |_| panic!("the module section's loopback send must not reach the transport"),
            None,
        ),
        calls: Mutex::new(Vec::new()),
    });
    let frame = replay_frame(replay_part(MODULE_PART, MODULE_ITEM, MODULE_ASSET));
    frame
        .set_remote_data_door(Some(Arc::clone(&door) as Arc<dyn RemoteDataDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(MODULE_ITEM),
                part_id: Uuid::from_u128(MODULE_PART),
                asset_id: Uuid::from_u128(MODULE_ASSET),
            },
            recording.script.as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    // The start is answered at once and finished by the script thread's own
    // scheduler loop, and the answer's park is this section's proof the open
    // ran its body: the open's one-second sleep (LSLSystemAPI.cs 15509)
    // parks the first drive ahead of the send's three seconds. The says
    // below are the proof that state_entry ran and what it ran.
    assert!(
        matches!(started, RegionScriptOutcome::Started { sleep, .. } if sleep == 1.0),
        "the section did not start with the open's one-second park: {started:?}"
    );

    // The open event: four marker lines and the channel say.
    let mut all = Notes::default();
    collect_into(&rx, &mut all, |notes| {
        notes.channel(0).len() >= 4 && !notes.channel(7).is_empty()
    });
    let channel = channel_of(&all);

    // The first inbound: the tool's request at the module, the pump's
    // delivery, the script's answer. The outcome is the recording's first
    // line, and the answer proves the wait loop polled.
    let (first, first_polls) = drive_inbound(&module, &request_body(&channel, "7", "ping"));
    assert!(first_polls > 0, "the answered inbound never polled");
    assert_eq!(
        outcome_line(&first),
        section
            .first
            .as_deref()
            .expect("the recording carries the first outcome"),
        "the first inbound did not answer the script's reply"
    );

    // The inbound event's said lines, then the close the spy records.
    collect_into(&rx, &mut all, |notes| notes.channel(0).len() >= 7);
    let until = Instant::now() + REMOTE_DATA_WAIT;
    while door.count("close") < 2 {
        assert!(
            Instant::now() < until,
            "the close did not run: {:?}",
            door.log()
        );
        thread::sleep(Duration::from_millis(20));
    }

    // The close's effect: the same request at the closed channel answers the
    // fault without queueing, without polling (XMLRPCModule.cs 508-511).
    let (second, second_polls) = drive_inbound(&module, &request_body(&channel, "7", "second"));
    assert_eq!(second_polls, 0, "the closed channel's fault waited");
    assert_eq!(
        outcome_line(&second),
        section
            .second
            .as_deref()
            .expect("the recording carries the second outcome"),
        "the second inbound is not the closed channel's fault"
    );

    // The pin's bodies' call sequence, in order: state_entry's open, the
    // send's outbound pre-check (`LSLSystemAPI.cs` 15521-15522 — the world
    // registers no HTTP module here, so the pre-check answers yes at 15195
    // and the module's own filter refuses the loopback), the send and the
    // two NULL_KEY calls, then the inbound event's reply and close.
    assert_eq!(
        door.log(),
        vec![
            "open", "allowed", "send", "reply", "close", "reply", "close"
        ],
        "the door did not see the pin's call sequence"
    );

    // The whole flow's says against the recording, and the quiet window that
    // proves no line came later.
    assert_quiet(&rx);
    assert_eq!(
        all.texts(0),
        section.says,
        "the module section's channel-0 says are not the pin's"
    );
    assert_eq!(
        all.texts(DEBUG_CHANNEL),
        section.errors,
        "the deprecation shout is not the pin's"
    );
    let shouts = all.channel(DEBUG_CHANNEL);
    assert_eq!(shouts.len(), 1, "the section does not carry one shout");
    assert_eq!(
        String::from_utf8_lossy(&shouts[0].message).into_owned(),
        "Script error: llRemoteDataSetRegion: Command deprecated - Use llOpenRemoteDataChannel instead",
        "the shout is not the pin's deprecation text"
    );
    assert_eq!(
        all.channel(7).len(),
        1,
        "the channel say is not the one line"
    );
}

/// The no-module section: the same script with the world's module answer null
/// — the open posts nothing, the send answers the all-zeros key, the reply and
/// the close survive, and no event ever arrives.
#[test]
fn the_nomodule_section_matches_the_pin_recording() {
    let recording = remote_data_recording();
    let section = recording.section("nomodule");

    let frame = replay_frame(replay_part(MODULE_PART, NOMODULE_ITEM, MODULE_ASSET));
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(NOMODULE_ITEM),
                part_id: Uuid::from_u128(MODULE_PART),
                asset_id: Uuid::from_u128(MODULE_ASSET),
            },
            recording.script.as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    // The open returns without sleeping (15490), so the park the drive
    // answers is the send's three seconds (15517, 15523), and a handler or
    // trampoline that sleeps where the pin returns moves this number. It is
    // not, however, a number the host always answers, so the check is against
    // the set this section's own sleeps leave rather than against one of them.
    //
    // The drive's slices each run the handler under the engine's timed window
    // (`kRegionStartQuanta`, 2.5 ms, in executor.cpp; eight slices to a
    // drive). A runner that stalls inside one overruns it, the engine breaks
    // the handler at the next safepoint and, past three times the quanta,
    // adds a punishment sleep of five times the overrun (`Script.cpp`
    // `tryYield`, `calculate_slowness_punishment`), and the start is answered
    // at that break with the engine's park instead of the row's. PR #819's
    // Windows check answered exactly that — 0.030583037, five times an 8.6 ms
    // charge over the 2.5 ms quanta, with the two says the handler had made
    // and the send not yet run — and docs/found/Q610.md records the same
    // shape on ubuntu-latest at 0.6583549.
    //
    // The section's four calls sleep 0, 3, 3 and 1 seconds (LSLSystemAPI.cs
    // 15490 returns, 15517, 15548 and 15563, the last two outside their
    // catches and so on every path), in the script's order, so a drive broken
    // at any safepoint answers 0, 3, 6 or 7 and the engine's punishment sits
    // on top of whichever it was. A trampoline that sleeps where the pin
    // returns — the open's one second (15509) — answers 1, 4, 7 or 8 instead.
    // The two sets meet at 7 alone, so 1, 4 and 8 are refused whatever the
    // host did, and 3 is the recording's answer: a drive that ran to the send.
    // The punishment is a computed float, so an exact comparison against those
    // three cannot collide with a correct run short of a stall of exactly
    // 202.5, 802.5 or 1602.5 ms.
    let (park, finished) = match &started {
        RegionScriptOutcome::Started {
            sleep, finished, ..
        } => (*sleep, *finished),
        other => panic!("the no-module section did not start: {other:?}"),
    };
    assert!(
        !(park == 1.0 || park == 4.0 || park == 8.0),
        "the no-module section started with a park only a trampoline that sleeps where the pin returns leaves: {started:?}"
    );
    assert!(
        park == 3.0 || !finished,
        "the no-module section neither answered the send's three-second park nor was broken inside its window: {started:?}"
    );

    let mut all = Notes::default();
    collect_into(&rx, &mut all, |notes| notes.channel(0).len() >= 3);
    assert_quiet(&rx);
    assert_eq!(
        all.texts(0),
        section.says,
        "the no-module says are not the pin's"
    );
    assert_eq!(
        all.texts(DEBUG_CHANNEL),
        section.errors,
        "the deprecation shout is not the pin's"
    );
    assert!(
        all.channel(7).is_empty(),
        "the no-module section posted an event"
    );
    // The send's answer, the only return value the row's no-module clause
    // carries: the all-zeros key text (LSLSystemAPI.cs 15517).
    let zero = "00000000-0000-0000-0000-000000000000";
    assert!(
        all.texts(0)
            .iter()
            .any(|message| String::from_utf8_lossy(message).starts_with(&format!("send {zero}"))),
        "the no-module send did not answer the all-zeros key"
    );
}

/// The type-3 flow the recording cannot carry: the send answer the pump posts
/// (`XmlRequest.cs` 91-111 — the get at 92, the removal at 96, the event at
/// 98-106, whose Idata and Sdata are the fields the response overwrote). The
/// inline transport stands in for the socket: the module's filter lets the
/// `.invalid` host through (the lookup fails, which `CheckAllowed`'s catch
/// allows), the transport answers the members, and the pump hands the script
/// the completed send as the event.
#[test]
fn the_send_answer_rides_the_pump_as_a_type_three_event() {
    let seen: Arc<Mutex<Vec<OutboundCall>>> = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&seen);
    let module = replay_module();
    let door = XmlRpcDoor::new(
        Arc::clone(&module),
        Dns::default(),
        move |call: OutboundCall| {
            recorder.lock().unwrap().push(call);
            OutboundResult::Members(vec![
                (
                    "StringValue".to_owned(),
                    XmlValue::Text("answered".to_owned()),
                ),
                ("IntValue".to_owned(), XmlValue::Number(123)),
            ])
        },
        None,
    );
    let frame = replay_frame(replay_part(SEND_PART, SEND_ITEM, SEND_ASSET));
    frame
        .set_remote_data_door(Some(Arc::new(door) as Arc<dyn RemoteDataDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();

    // The script: the send in state_entry, the type-3 branch in the handler.
    // The request id is the module's generated UUID and stays unsaid; the
    // channel text, the idata and the sdata are deterministic (the channel is
    // not a UUID, so the wire method is the channel itself,
    // `XMLRPCModule.cs` 706-711).
    let source = b"default {\
        state_entry() {\
            key sent = llSendRemoteData(\"meth\", \"http://q443-type3.invalid:9100/x\", 5, \"hello\");\
            llSay(0, \"sent\");\
        }\
        remote_data(integer event_type, key channel, key message_id, string sender, integer idata, string sdata) {\
            if (event_type == 3) {\
                llSay(0, \"send-answer \" + (string)event_type + \" \" + (string)channel + \" \" + (string)idata + \" [\" + sdata + \"]\");\
            }\
        }\
    }";
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(SEND_ITEM),
                part_id: Uuid::from_u128(SEND_PART),
                asset_id: Uuid::from_u128(SEND_ASSET),
            },
            source,
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    // As in the sections above, the start is answered before the sleeping
    // first drive finishes; this script's only sleep is the send's three
    // seconds (15523), so the park names it. The says collected below carry
    // the rest of the proof.
    assert!(
        matches!(started, RegionScriptOutcome::Started { sleep, .. } if sleep == 3.0),
        "the send script did not start with its three-second park: {started:?}"
    );

    let mut all = Notes::default();
    collect_into(&rx, &mut all, |notes| notes.channel(0).len() >= 2);
    assert_quiet(&rx);
    assert_eq!(
        all.texts(0),
        vec![
            "sent".as_bytes().to_vec(),
            b"send-answer 3 meth 123 [answered]".to_vec(),
        ],
        "the type-3 event is not the send answer the pump posts"
    );

    // The transport saw exactly the one send, with the method the non-UUID
    // channel names and the members the module built from the call.
    let calls = seen.lock().unwrap().clone();
    assert_eq!(calls.len(), 1, "the send did not run the transport once");
    assert_eq!(
        calls[0].method, "meth",
        "the wire method is not the channel"
    );
    assert_eq!(calls[0].dest, "http://q443-type3.invalid:9100/x");
    assert!(
        calls[0]
            .body
            .contains("<member><name>IntValue</name><value><string>5</string>"),
        "the body does not carry the idata as its string: {}",
        calls[0].body
    );
    assert!(
        calls[0]
            .body
            .contains("<member><name>StringValue</name><value><string>hello</string>"),
        "the body does not carry the sdata: {}",
        calls[0].body
    );
    // A channel that is not a UUID is the wire method name and carries no
    // Channel member (XMLRPCModule.cs 706-711); the member belongs to the
    // UUID-channel case alone.
    assert!(
        !calls[0].body.contains("<name>Channel</name>"),
        "a non-UUID channel must not also ride as a member: {}",
        calls[0].body
    );
}

// ── The review's two fixes ───────────────────────────────────────────────────

/// The engine's key semantics in the two event slots (the review's first
/// fix): the pin's event table declares the handler
/// `remote_data(integer event_type, key channel, key message_id, string
/// sender, integer idata, string sdata)` (`SupportedEventList.cs` 251-256 at
/// Pin10), and the posts carry the channel and the message id as text — the
/// open event's zero key (`LSLSystemAPI.cs` 15502-15503's
/// `UUID.Zero.ToString()`) and the send answer's request id
/// (`XMLRPCModule.cs` 537). The handler's own code then runs on keys:
/// `message_id == gSent` answers 1 on the send answer, `message_id ==
/// NULL_KEY` answers 1 on the open event, `(string)message_id` formats back
/// to the hyphenated text, and `if (message_id)` tests the key's truth (the
/// engine's `lsl.is_key_truthy`, llsl.cpp 909-925) instead of stopping the
/// script on a type error. A plain Lua string in these slots answers 0 to
/// the two comparisons and faults on the truth test — the flow below is
/// exactly what the review says broke.
#[test]
fn the_remote_data_event_keys_compare_and_test_as_keys() {
    let seen: Arc<Mutex<Vec<OutboundCall>>> = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&seen);
    let module = replay_module();
    let door = Arc::new(SpyDoor {
        inner: XmlRpcDoor::new(
            Arc::clone(&module),
            Dns::default(),
            move |call: OutboundCall| {
                recorder.lock().unwrap().push(call);
                OutboundResult::Members(Vec::new())
            },
            None,
        ),
        calls: Mutex::new(Vec::new()),
    });
    let frame = replay_frame(replay_part(KEY_PART, KEY_ITEM, KEY_ASSET));
    frame
        .set_remote_data_door(Some(Arc::clone(&door) as Arc<dyn RemoteDataDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();

    // The open runs first, so its event posts ahead of the send answer's:
    // the send cannot complete before it runs, and the one queue carries
    // the type-1 event ahead of the type-3 one.
    let source = b"key gSent;\
        default {\
            state_entry() {\
                llOpenRemoteDataChannel();\
                gSent = llSendRemoteData(\"meth\", \"http://q443-keys.invalid:9100/x\", 5, \"hello\");\
            }\
            remote_data(integer event_type, key channel, key message_id, string sender, integer idata, string sdata) {\
                if (event_type == 1) {\
                    llSay(0, \"open null \" + (string)(message_id == NULL_KEY));\
                    llSay(0, \"open id [\" + (string)message_id + \"]\");\
                    if (message_id) {\
                        llSay(0, \"open truthy marker\");\
                    }\
                }\
                if (event_type == 3) {\
                    llSay(0, \"sent \" + (string)(message_id == gSent));\
                    llSay(0, \"text \" + (string)((string)message_id == (string)gSent));\
                    llSay(0, \"sent id [\" + (string)message_id + \"]\");\
                    if (message_id) {\
                        llSay(0, \"truthy\");\
                    }\
                }\
            }\
        }";
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(KEY_ITEM),
                part_id: Uuid::from_u128(KEY_PART),
                asset_id: Uuid::from_u128(KEY_ASSET),
            },
            source,
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    // As in the sections above, the first sleep parks the start: the open's
    // one second (LSLSystemAPI.cs 15509), ahead of the send's three.
    assert!(
        matches!(started, RegionScriptOutcome::Started { sleep, .. } if sleep == 1.0),
        "the key script did not start with the open's one-second park: {started:?}"
    );

    let mut all = Notes::default();
    collect_into(&rx, &mut all, |notes| notes.channel(0).len() >= 6);
    assert_quiet(&rx);
    let lines: Vec<String> = all
        .texts(0)
        .iter()
        .map(|text| String::from_utf8_lossy(text).into_owned())
        .collect();
    assert_eq!(
        lines.len(),
        6,
        "the event lines are not the six the script says — the open event's \
         zero key must not test truthy: {lines:?}"
    );
    assert_eq!(
        lines[0], "open null 1",
        "the open event's message id does not compare equal to NULL_KEY: {lines:?}"
    );
    let open_id = lines[1]
        .strip_prefix("open id [")
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or_else(|| panic!("the open-id line is malformed: {lines:?}"));
    assert_eq!(
        open_id, "00000000-0000-0000-0000-000000000000",
        "the open event's key does not cast to the zero text: {lines:?}"
    );
    assert_eq!(
        lines[2], "sent 1",
        "the send answer's message id does not compare equal to gSent: {lines:?}"
    );
    assert_eq!(
        lines[3], "text 1",
        "the two keys' string casts do not compare equal: {lines:?}"
    );
    let sent_id = lines[4]
        .strip_prefix("sent id [")
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or_else(|| panic!("the sent-id line is malformed: {lines:?}"));
    assert!(
        is_uuid_shape(sent_id),
        "the send answer's message id is not a UUID: {lines:?}"
    );
    assert_eq!(
        lines[5], "truthy",
        "the send answer's key did not test truthy: {lines:?}"
    );

    // The door's sequence: the open, the pre-check (the world registers no
    // HTTP module here, so it answers yes at 15195) and the send.
    assert_eq!(
        door.log(),
        vec!["open", "allowed", "send"],
        "the door did not see the open, the pre-check and the send"
    );
    let calls = seen.lock().unwrap().clone();
    assert_eq!(calls.len(), 1, "the send did not run the transport once");
    assert_eq!(calls[0].dest, "http://q443-keys.invalid:9100/x");
}

/// The pin's outbound pre-check end to end (the review's second fix): the
/// door's HTTP module — the pin's `IHttpRequestModule`, which
/// `HttpRequestModule.AddRegion` registers on every region
/// (`HttpRequestModule.cs` 224-226) — refuses the loopback destination under
/// the pin's default blacklist (`LSLSystemAPI.cs` 15198 →
/// `HttpRequestModule.cs` 452-455), and the send answers the empty text the
/// pin's body returns (15522) with the trampoline's one-second sleep (15200)
/// and the host's YEngine-form shout (15199, `YEngineError` 15212-15219:
/// "command: message", no "Script error: " prefix). The module never runs:
/// the transport stays untouched and the spy records the pre-check without
/// the send.
#[test]
fn the_precheck_refusal_answers_the_empty_text_the_one_second_and_the_shout() {
    let seen: Arc<Mutex<Vec<OutboundCall>>> = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&seen);
    let module = replay_module();
    let http = ScriptHttp::new(HttpConfig::pin_defaults(0), &Dns::default())
        .unwrap_or_else(|error| panic!("the pin-defaults HTTP module did not build: {error:?}"));
    let door = Arc::new(SpyDoor {
        inner: XmlRpcDoor::new(
            Arc::clone(&module),
            Dns::default(),
            move |call: OutboundCall| {
                recorder.lock().unwrap().push(call);
                OutboundResult::Members(Vec::new())
            },
            Some(Arc::new(Mutex::new(http))),
        ),
        calls: Mutex::new(Vec::new()),
    });
    let frame = replay_frame(replay_part(REFUSE_PART, REFUSE_ITEM, REFUSE_ASSET));
    frame
        .set_remote_data_door(Some(Arc::clone(&door) as Arc<dyn RemoteDataDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let source = b"default {\
        state_entry() {\
            key sent = llSendRemoteData(\"meth\", \"http://127.0.0.1:9100/x\", 5, \"hello\");\
            llSay(0, \"refused [\" + (string)sent + \"]\");\
        }\
    }";
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(REFUSE_ITEM),
                part_id: Uuid::from_u128(REFUSE_PART),
                asset_id: Uuid::from_u128(REFUSE_ASSET),
            },
            source,
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    // The refusal's one second (15200), not the send's three (15523): the
    // pre-check answered false and the body's sleep never ran.
    assert!(
        matches!(started, RegionScriptOutcome::Started { sleep, .. } if sleep == 1.0),
        "the refused send did not park on the pre-check's one second: {started:?}"
    );

    let mut all = Notes::default();
    collect_into(&rx, &mut all, |notes| {
        !notes.channel(0).is_empty() && !notes.channel(DEBUG_CHANNEL).is_empty()
    });
    assert_quiet(&rx);
    // The empty text the pin's body returns (15522): the engine's
    // string-to-key cast makes it the empty-text key — distinct from
    // NULL_KEY, llsl.cpp 1251 — and the script's `(string)` cast reads it
    // back as the empty text.
    assert_eq!(
        all.texts(0),
        vec![b"refused []".to_vec()],
        "the refusal's empty text did not reach the script's cast"
    );
    // The YEngine form, byte for byte: the command, the filter's message and
    // the destination the script named.
    assert_eq!(
        all.texts(DEBUG_CHANNEL),
        vec![b"llSendRemoteData: Request to http://127.0.0.1:9100/x disallowed by filter".to_vec()],
        "the shout is not the pin's YEngine form"
    );
    // The module never ran on the refusal path.
    assert!(
        seen.lock().unwrap().is_empty(),
        "the transport ran on the refusal path: the module's send was not gated"
    );
    assert_eq!(
        door.log(),
        vec!["allowed"],
        "the door did not see the pre-check alone"
    );
}

/// The YEngine error's cut (`LSLSystemAPI.cs` 15215: the "command: message"
/// text over 1023 characters is cut to `Substring(0, 1023)`, .NET's UTF-16
/// unit count): the refusal shout over a destination 1222 characters long
/// carries the 29-character command prefix and the first 994 destination
/// characters — the cut lands inside the "a" run and the shout ends there,
/// 1023 characters whole.
#[test]
fn the_refusal_shout_cuts_at_1023_utf16_units() {
    let seen: Arc<Mutex<Vec<OutboundCall>>> = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&seen);
    let module = replay_module();
    let http = ScriptHttp::new(HttpConfig::pin_defaults(0), &Dns::default())
        .unwrap_or_else(|error| panic!("the pin-defaults HTTP module did not build: {error:?}"));
    let door = Arc::new(SpyDoor {
        inner: XmlRpcDoor::new(
            Arc::clone(&module),
            Dns::default(),
            move |call: OutboundCall| {
                recorder.lock().unwrap().push(call);
                OutboundResult::Members(Vec::new())
            },
            Some(Arc::new(Mutex::new(http))),
        ),
        calls: Mutex::new(Vec::new()),
    });
    let frame = replay_frame(replay_part(TRUNC_PART, TRUNC_ITEM, TRUNC_ASSET));
    frame
        .set_remote_data_door(Some(Arc::clone(&door) as Arc<dyn RemoteDataDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let dest = format!("http://127.0.0.1:9100/{}", "a".repeat(1200));
    let source = format!(
        "default {{\n    state_entry() {{\n        key sent = llSendRemoteData(\"meth\", \"{dest}\", 5, \"hello\");\n        llSay(0, \"refused [\" + (string)sent + \"]\");\n    }}\n}}"
    );
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(TRUNC_ITEM),
                part_id: Uuid::from_u128(TRUNC_PART),
                asset_id: Uuid::from_u128(TRUNC_ASSET),
            },
            source.as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        matches!(started, RegionScriptOutcome::Started { sleep, .. } if sleep == 1.0),
        "the refused send did not park on the pre-check's one second: {started:?}"
    );

    let mut all = Notes::default();
    collect_into(&rx, &mut all, |notes| {
        !notes.channel(0).is_empty() && !notes.channel(DEBUG_CHANNEL).is_empty()
    });
    assert_quiet(&rx);
    assert_eq!(
        all.texts(0),
        vec![b"refused []".to_vec()],
        "the refusal's empty text did not reach the script's cast"
    );
    // 29 command characters + 22 destination characters + 972 "a"
    // characters: the cut ends the shout at 1023, inside the run.
    let mut want = b"llSendRemoteData: Request to http://127.0.0.1:9100/".to_vec();
    want.extend(std::iter::repeat_n(b'a', 972));
    assert_eq!(
        all.texts(DEBUG_CHANNEL),
        vec![want],
        "the shout is not the pin's 1023-character cut"
    );
    assert!(
        seen.lock().unwrap().is_empty(),
        "the transport ran on the refusal path: the module's send was not gated"
    );
}

/// The cut inside a surrogate pair: the emoji's high half lands on unit
/// 1023 — the last unit the cut keeps (29 command characters + 22
/// destination characters + 971 "a" characters are the 1022 units before
/// it) — so the .NET string ends on the unpaired half and the wire's
/// encoder writes U+FFFD for it: the three replacement bytes stand in for
/// the half and the shout ends there (`cap_yengine_error`, executor.cpp).
#[test]
fn the_refusal_shout_replaces_a_cut_high_surrogate_with_the_replacement() {
    let seen: Arc<Mutex<Vec<OutboundCall>>> = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&seen);
    let module = replay_module();
    let http = ScriptHttp::new(HttpConfig::pin_defaults(0), &Dns::default())
        .unwrap_or_else(|error| panic!("the pin-defaults HTTP module did not build: {error:?}"));
    let door = Arc::new(SpyDoor {
        inner: XmlRpcDoor::new(
            Arc::clone(&module),
            Dns::default(),
            move |call: OutboundCall| {
                recorder.lock().unwrap().push(call);
                OutboundResult::Members(Vec::new())
            },
            Some(Arc::new(Mutex::new(http))),
        ),
        calls: Mutex::new(Vec::new()),
    });
    let frame = replay_frame(replay_part(SURR_PART, SURR_ITEM, SURR_ASSET));
    frame
        .set_remote_data_door(Some(Arc::clone(&door) as Arc<dyn RemoteDataDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let dest = format!("http://127.0.0.1:9100/{}🚀", "a".repeat(971));
    let source = format!(
        "default {{\n    state_entry() {{\n        key sent = llSendRemoteData(\"meth\", \"{dest}\", 5, \"hello\");\n        llSay(0, \"refused [\" + (string)sent + \"]\");\n    }}\n}}"
    );
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(SURR_ITEM),
                part_id: Uuid::from_u128(SURR_PART),
                asset_id: Uuid::from_u128(SURR_ASSET),
            },
            source.as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        matches!(started, RegionScriptOutcome::Started { sleep, .. } if sleep == 1.0),
        "the refused send did not park on the pre-check's one second: {started:?}"
    );

    let mut all = Notes::default();
    collect_into(&rx, &mut all, |notes| {
        !notes.channel(0).is_empty() && !notes.channel(DEBUG_CHANNEL).is_empty()
    });
    assert_quiet(&rx);
    assert_eq!(
        all.texts(0),
        vec![b"refused []".to_vec()],
        "the refusal's empty text did not reach the script's cast"
    );
    // The 1022 units before the high half stay as the script wrote them,
    // and the half itself rides as the encoder's replacement character.
    let mut want = b"llSendRemoteData: Request to http://127.0.0.1:9100/".to_vec();
    want.extend(std::iter::repeat_n(b'a', 971));
    want.extend_from_slice(&[0xef, 0xbf, 0xbd]);
    assert_eq!(
        all.texts(DEBUG_CHANNEL),
        vec![want],
        "the shout is not the pin's unpaired-half replacement"
    );
    assert!(
        seen.lock().unwrap().is_empty(),
        "the transport ran on the refusal path: the module's send was not gated"
    );
}
