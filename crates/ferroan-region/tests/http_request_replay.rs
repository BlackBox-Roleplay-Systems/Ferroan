// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q372's `llHTTPRequest` recording against the pin:
//! `fixtures/script-oracle/http-requests.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin over the pin's real
//! `HttpRequestModule` and a raw loopback HTTP server, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the scene bridge's part owner serves (D39)
//! — with the real [`ScriptHttpRequestDoor`] over the real [`ScriptHttp`] and an
//! inline transport in place of the pin's `HttpClient`.
//!
//! Every said line is compared byte for byte, the DEBUG_CHANNEL shouts with it,
//! in the order the engine produced them; the state each section's script woke
//! in, the cap section's wake and the redirect section's per-path hit counts
//! are compared as the recording carries them; and the requests the transport
//! saw are compared header by header against the request dumps the pin's server
//! recorded — the nine `X-SecondLife-*` headers, the content headers and the
//! body the option loop, the custom-header rules and the simulator's own values
//! left behind (`LSLSystemAPI.cs` 15049-15181, 15303-15328 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`).
//!
//! The transport is inline because no test may bind a port (Q568's transport
//! row owns the mount): it answers what the pin's raw `TcpListener` server
//! answered, path for path, and the module's own code — the parameter walk, the
//! body read's floor and cap, the redirect machine, the exception completion's
//! 499 — runs over those answers exactly as it ran over the socket. What that
//! leaves unproved is the socket itself, and [`docs/found/Q372.md`](../../../docs/found/Q372.md)
//! records it with the production gap no row has closed: nothing installs a
//! door yet, so a running region answers the pin's null-module case.
//!
//! The request keys are the module's `UUID.Random` draws (`HttpRequestModule.cs`
//! 357) and differ every run, so the recording carries their shape and equality
//! verdicts and never their text; the replay compares those verdicts as the
//! script computed them and checks the shape itself, the way
//! `tests/remote_data_replay.rs` reads the XML-RPC channel off the script's own
//! say. The all-zeros key is the one constant the recording carries, and it is
//! the evidence of the refusals, the cap and the no-module sections.
//!
//! The nine scripts live in `http-requests.lsl` behind their `// == <name> ==`
//! markers; each is tied to the replay by the recording's own `script` line,
//! which is a SHA-256 of the exact source this file hands the engine.

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use ferroan_region::script_http::{Dns, HttpConfig, ScriptHttp};
use ferroan_region::script_http_door::{HttpWire, HttpWireResult, ScriptHttpRequestDoor};
use ferroan_scene::http_request::HttpRequestDoor;
use ferroan_scene::notecard::ASSET_TYPE_LSL_TEXT;
use ferroan_scene::{
    EngineLayout, INV_TYPE_LSL, InventoryItem, ObjectGroup, ObjectPart, RegionNote,
    RegionScriptItem, RegionScriptOutcome, RegionSink, TerrainFrame, blank_part,
};
use ferroan_scripting::RanEvent;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const HTTP_REQUEST_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the sink's notes. The sections' own sleeps
/// run for several seconds — the refusals' one-second parks, the cap section's
/// 80 ms behind eleven calls — so the cap carries the whole flow with room for
/// a loaded host.
const HTTP_REQUEST_WAIT: Duration = Duration::from_secs(90);

/// The window that proves nothing more arrives, the shape the remote-data
/// replay's settle check uses.
const HTTP_REQUEST_QUIET: Duration = Duration::from_millis(1_500);

/// The nine sections in the run's order, and the nine scripts behind their
/// marker names in the same order.
const HTTP_REQUEST_SECTIONS: [&str; 9] = [
    "normal", "refusals", "headers", "mimetype", "bodylen", "failure", "redirect", "cap",
    "nomodule",
];

/// The ids of the replay's sections, distinct per test and per section, in the
/// row's own 0x372 block.
const NORMAL_PART: u128 = PRIM_UUID;
const NORMAL_ITEM: u128 = 0x372_0011;
const NORMAL_ASSET: u128 = 0x372_0021;
const REFUSALS_PART: u128 = PRIM_UUID;
const REFUSALS_ITEM: u128 = 0x372_0012;
const REFUSALS_ASSET: u128 = 0x372_0022;
const HEADERS_PART: u128 = PRIM_UUID;
const HEADERS_ITEM: u128 = 0x372_0013;
const HEADERS_ASSET: u128 = 0x372_0023;
const MIMETYPE_PART: u128 = PRIM_UUID;
const MIMETYPE_ITEM: u128 = 0x372_0014;
const MIMETYPE_ASSET: u128 = 0x372_0024;
const BODYLEN_PART: u128 = PRIM_UUID;
const BODYLEN_ITEM: u128 = 0x372_0015;
const BODYLEN_ASSET: u128 = 0x372_0025;
const FAILURE_PART: u128 = PRIM_UUID;
const FAILURE_ITEM: u128 = 0x372_0016;
const FAILURE_ASSET: u128 = 0x372_0026;
const REDIRECT_PART: u128 = PRIM_UUID;
const REDIRECT_ITEM: u128 = 0x372_0017;
const REDIRECT_ASSET: u128 = 0x372_0027;
const CAP_PART: u128 = PRIM_UUID;
const CAP_ITEM: u128 = 0x372_0018;
const CAP_ASSET: u128 = 0x372_0028;
/// The cap section's wake probe: a second running item on the section's part,
/// so the probe's one call groups with the section's ten outstanding requests
/// under the per-object cap.
const CAP_PROBE_ITEM: u128 = 0x372_001A;
const CAP_PROBE_ASSET: u128 = 0x372_002A;
const NOMODULE_PART: u128 = PRIM_UUID;
const NOMODULE_ITEM: u128 = 0x372_0019;
const NOMODULE_ASSET: u128 = 0x372_0029;

/// The ports the scripts carry, which the recording's harness fixed so the
/// scripts' hashes are run-invariant (`HttpRequests.cs` 137-144). The transport
/// is inline, so a port matters only to the outbound filter's exception line
/// the module's config carries.
const NORMAL_PORT: i32 = 45_371;
const REFUSALS_PORT: i32 = 45_372;
const HEADERS_PORT: i32 = 45_373;
const MIMETYPE_PORT: i32 = 45_374;
const BODYLEN_PORT: i32 = 45_375;
const REDIRECT_PORT: i32 = 45_376;
const CAP_PORT: i32 = 45_377;
const FAILURE_PORT: i32 = 45_399;

/// The debug channel the shouts ride (`SlConst.cs` 77).
const DEBUG_CHANNEL: i32 = 2147483647;

/// The harness region the recording is of: SceneHelpers' "Unit test region" at
/// tile (1000, 1000), whose corner in global metres is (256000, 256000) — the
/// figures `X-SecondLife-Region` carries (`LSLSystemAPI.cs` 15321).
const HTTP_REQUEST_REGION: &str = "Unit test region";
const HTTP_REQUEST_LOCATION: [u32; 2] = [1_000, 1_000];

/// The placed prim the recording's harness rez'd into (`RemoteData.cs`
/// 324-337, the sibling set's helper this row's reuses): the harness owner, the
/// default shape, no scale, the harness's name and UUID, at the harness's
/// position with an identity rotation and no velocity.
const PRIM_UUID: u128 = 0x1111;
const PRIM_OWNER: u128 = 0x2222;
const PRIM_NAME: &str = "Prim";
const PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];

// ── The recording ────────────────────────────────────────────────────────────

/// One request the pin's server saw, as the recording dumps it.
#[derive(Clone, Debug)]
struct RecordedRequest {
    index: usize,
    method: String,
    path: String,
    /// The allow-listed headers and the script's own custom ones, in the
    /// recording's order: the nine simulator names, then `Content-Type` and
    /// `Pragma` where the mode dumps them, then the customs sorted ordinally.
    headers: Vec<(String, String)>,
    /// The sent body and its length, where the mode dumps one.
    sent_body: Option<(usize, Vec<u8>)>,
}

/// One recorded section: the marks it counts, the lines the engine said in
/// chat order, and the four tool-side facts the sections that carry them hold.
#[derive(Clone, Debug)]
struct RecordedSection {
    name: String,
    requests: usize,
    /// Every `said` and `error` line in the order the engine produced them,
    /// with its channel: 0 for a mark, the debug channel for a shout.
    lines: Vec<(i32, Vec<u8>)>,
    hits: Vec<(String, usize)>,
    wake: Option<String>,
    cap_state: Option<String>,
    released: Option<String>,
    dumps: Vec<RecordedRequest>,
    state: String,
}

/// The whole recording: the header's three facts and the sections in order.
#[derive(Clone, Debug)]
struct HttpRequestRecording {
    /// The `script <name> <hash>` lines, in declaration order.
    scripts: Vec<(String, String)>,
    sections: Vec<RecordedSection>,
}

fn http_request_recording() -> HttpRequestRecording {
    let text = include_str!("../../../fixtures/script-oracle/http-requests.txt");
    let digest = include_str!("../../../fixtures/script-oracle/http-requests.sha256");
    assert_eq!(
        sha256_hex(text.as_bytes()),
        digest.trim(),
        "http-requests.txt is not the file its digest records"
    );

    let mut pin = None;
    let mut engine = None;
    let mut scripts: Vec<(String, String)> = Vec::new();
    // The file's own two halves: the header's lines before the first section,
    // and each section's lines after its `section ` marker.
    let mut head: Vec<&str> = Vec::new();
    let mut bodies: Vec<(String, Vec<&str>)> = Vec::new();
    for line in text.lines() {
        match line.strip_prefix("section ") {
            Some(name) => bodies.push((name.to_owned(), Vec::new())),
            None => match bodies.last_mut() {
                Some((_, lines)) => lines.push(line),
                None => head.push(line),
            },
        }
    }
    assert!(!head.is_empty(), "the recording carries no header");
    for line in head {
        if let Some(rest) = line.strip_prefix("pin ") {
            assert!(pin.is_none(), "the recording carries two pin lines");
            pin = Some(rest.to_owned());
        } else if let Some(rest) = line.strip_prefix("engine ") {
            assert!(engine.is_none(), "the recording carries two engine lines");
            engine = Some(rest.to_owned());
        } else if let Some(rest) = line.strip_prefix("script ") {
            let mut fields = rest.split(' ');
            let name = fields.next().unwrap_or_default().to_owned();
            let hash = fields.next().unwrap_or_default().to_owned();
            assert_eq!(
                fields.next(),
                None,
                "the script line carries a trailing field"
            );
            scripts.push((name, hash));
        } else {
            panic!("the recording's header carries an unrecognised line: {line:?}");
        }
    }

    let mut sections: Vec<RecordedSection> = Vec::new();
    for (name, lines) in bodies {
        let mut section = RecordedSection {
            name: name.clone(),
            requests: 0,
            lines: Vec::new(),
            hits: Vec::new(),
            wake: None,
            cap_state: None,
            released: None,
            dumps: Vec::new(),
            state: String::new(),
        };
        let mut dump: Option<RecordedRequest> = None;
        for line in lines {
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("request ") {
                if let Some(open) = dump.take() {
                    section.dumps.push(open);
                }
                let mut fields = rest.split(' ');
                dump = Some(RecordedRequest {
                    index: fields
                        .next()
                        .unwrap_or("0")
                        .parse()
                        .unwrap_or_else(|error| panic!("the dump index {rest:?}: {error}")),
                    method: fields.next().unwrap_or_default().to_owned(),
                    path: fields.next().unwrap_or_default().to_owned(),
                    headers: Vec::new(),
                    sent_body: None,
                });
                continue;
            }
            if let Some(open) = dump.as_mut() {
                if let Some(rest) = line.strip_prefix("rheader ") {
                    let (header, value) = rest
                        .split_once('=')
                        .unwrap_or_else(|| panic!("the rheader line {rest:?} carries no '='"));
                    let value = String::from_utf8(unhex(value))
                        .unwrap_or_else(|error| panic!("the rheader value {value:?}: {error}"));
                    open.headers.push((header.to_owned(), value));
                    continue;
                }
                if let Some(rest) = line.strip_prefix("sent-body ") {
                    let mut fields = rest.split(' ');
                    let len = fields
                        .next()
                        .unwrap_or("0")
                        .parse()
                        .unwrap_or_else(|error| panic!("the sent body length {rest:?}: {error}"));
                    let bytes = match fields.next() {
                        Some(hex) => unhex(hex),
                        None => Vec::new(),
                    };
                    assert_eq!(
                        fields.next(),
                        None,
                        "the sent-body line carries a trailing field"
                    );
                    open.sent_body = Some((len, bytes));
                    continue;
                }
            }
            if let Some(rest) = line.strip_prefix("requests ") {
                section.requests = rest.parse().unwrap_or_else(|error| {
                    panic!("the section's request count {rest:?}: {error}")
                });
            } else if let Some(rest) = line.strip_prefix("said 0 ") {
                section.lines.push((0, unhex(rest)));
            } else if let Some(rest) = line.strip_prefix("error ") {
                section.lines.push((DEBUG_CHANNEL, unhex(rest)));
            } else if let Some(rest) = line.strip_prefix("hits ") {
                let mut fields = rest.split(' ');
                let path = fields.next().unwrap_or_default().to_owned();
                let count = fields
                    .next()
                    .unwrap_or("0")
                    .parse()
                    .unwrap_or_else(|error| panic!("the hits count {rest:?}: {error}"));
                assert_eq!(
                    fields.next(),
                    None,
                    "the hits line carries a trailing field"
                );
                section.hits.push((path, count));
            } else if let Some(rest) = line.strip_prefix("wake ") {
                section.wake = Some(rest.to_owned());
            } else if let Some(rest) = line.strip_prefix("cap-state ") {
                section.cap_state = Some(rest.to_owned());
            } else if let Some(rest) = line.strip_prefix("released ") {
                section.released = Some(rest.to_owned());
            } else if let Some(rest) = line.strip_prefix("state ") {
                section.state = rest.to_owned();
            } else {
                panic!(
                    "the {} section carries an unrecognised line: {line:?}",
                    name
                );
            }
        }
        if let Some(open) = dump {
            section.dumps.push(open);
        }
        sections.push(section);
    }

    let pin = pin.expect("the recording carries no pin line");
    let engine = engine.expect("the recording carries no engine line");
    assert_eq!(pin, HTTP_REQUEST_PIN, "the recording is of another pin");
    assert_eq!(
        engine, "InWorldz.Phlox",
        "the recording ran on another engine"
    );
    let names: Vec<&str> = scripts.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names, HTTP_REQUEST_SECTIONS,
        "the recording's scripts are not the run's nine, in order"
    );
    let recorded: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        recorded, HTTP_REQUEST_SECTIONS,
        "the sections are not the run's nine, in order"
    );
    HttpRequestRecording { scripts, sections }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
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

/// Each script's source as `http-requests.lsl` carries it: the lines between
/// its `// == <name> ==` marker and the next, rejoined with no newline of their
/// own. The set's writer puts one after every source, because a C# raw string
/// literal's value stops at its closing delimiter, so the rejoined body is the
/// source byte for byte and hashes to what the recording's `script` line names.
fn http_request_lsl_sources() -> Vec<(&'static str, String)> {
    let lsl = include_str!("../../../fixtures/script-oracle/http-requests.lsl");
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut tag: Option<&'static str> = None;
    let mut body: Vec<&'static str> = Vec::new();
    for line in lsl.lines() {
        if let Some(name) = line
            .strip_prefix("// == ")
            .and_then(|rest| rest.strip_suffix(" =="))
        {
            if let Some(previous) = tag.replace(name) {
                out.push((previous, body.join("\n")));
                body.clear();
            }
            continue;
        }
        if tag.is_some() {
            body.push(line);
        }
    }
    if let Some(name) = tag {
        out.push((name, body.join("\n")));
    }
    out
}

#[test]
fn every_http_request_script_hashes_to_its_recorded_line() {
    let recording = http_request_recording();
    let sources = http_request_lsl_sources();
    assert_eq!(
        recording.scripts.len(),
        sources.len(),
        "the recording and http-requests.lsl disagree on how many scripts the run has"
    );
    for (name, hash) in &recording.scripts {
        let (_, source) = sources
            .iter()
            .find(|&(tag, _)| tag == name)
            .unwrap_or_else(|| panic!("http-requests.lsl carries no script {name}"));
        assert_eq!(
            sha256_hex(source.as_bytes()),
            hash.as_str(),
            "script {name} hashes differently than its recorded line"
        );
    }
}

#[test]
fn every_http_request_section_carries_its_state_line() {
    let recording = http_request_recording();
    for section in &recording.sections {
        assert_eq!(
            section.state, "Waiting",
            "the {} section did not leave its script waiting",
            section.name
        );
    }
}
impl HttpRequestRecording {
    fn section(&self, name: &str) -> RecordedSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .cloned()
            .unwrap_or_else(|| panic!("the recording carries no {name} section"))
    }

    /// The source of one script, taken from `http-requests.lsl` and checked
    /// against the recording's own `script` line before it is handed over.
    fn script(&self, name: &str) -> String {
        let hash = self
            .scripts
            .iter()
            .find(|(script, _)| script == name)
            .unwrap_or_else(|| panic!("the recording declares no script {name}"))
            .1
            .clone();
        let (_, source) = http_request_lsl_sources()
            .into_iter()
            .find(|&(tag, _)| tag == name)
            .unwrap_or_else(|| panic!("http-requests.lsl carries no script {name}"));
        assert_eq!(
            sha256_hex(source.as_bytes()),
            hash,
            "script {name} is not the source the recording hashed"
        );
        source
    }
}

// ── The frame, the module, the door and the inline transport ─────────────────

/// The stored part the replay rezzes into: the harness's prim — its UUID, its
/// owner, its name, its position, an identity rotation and no velocity —
/// carrying one running LSL item.
fn replay_part(part_id: u128, item: u128, asset: u128) -> ObjectPart {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(part_id);
    part.owner_id = Uuid::from_u128(PRIM_OWNER);
    part.name = PRIM_NAME.to_owned();
    part.group_position = PRIM_AT;
    part.velocity = [0.0; 3];
    part.rotation = [0.0, 0.0, 0.0, 1.0];
    part.items.push(lsl_item(item, asset));
    part
}

/// One running LSL item in the harness's shape, as `replay_part` carries it and
/// the cap section's wake probe carries beside the section's own item.
fn lsl_item(item: u128, asset: u128) -> InventoryItem {
    InventoryItem {
        item_id: Uuid::from_u128(item),
        parent_part_id: Uuid::nil(),
        asset_id: Uuid::from_u128(asset),
        parent_id: Uuid::nil(),
        inv_type: INV_TYPE_LSL,
        asset_type: ASSET_TYPE_LSL_TEXT,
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
        perms_granter: Uuid::nil(),
        perms_mask: 0,
        owner_changed: false,
    }
}

/// The frame: one group holding the part, the harness's region name and its
/// tile, so the corner `X-SecondLife-Region` carries is the pin's.
fn replay_frame(part: ObjectPart) -> Arc<TerrainFrame> {
    let frame = Arc::new(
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
    );
    frame
        .set_region_info_model(ferroan_scene::region_info::RegionInfoModel {
            sim_name: HTTP_REQUEST_REGION.to_owned(),
            ..Default::default()
        })
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .set_region_location(HTTP_REQUEST_LOCATION)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
}

/// The module's config for one section: the pin's defaults with the section's
/// own port through the outbound filter's exception line — the way the pin's
/// rig allows its listener (`PhloxHttpHeaderTests.cs` 122-133) and the way the
/// recording's harness does — and the four rate fields raised so no call the
/// section makes is rate-throttled, which is what the recording's sections
/// record (`HttpRequests.cs` 236-249).
fn replay_config(port: i32) -> HttpConfig {
    let mut config = HttpConfig::pin_defaults(0);
    config.except = format!("127.0.0.1:{port}");
    config.prim_per_sec = 1000.0;
    config.prim_burst = 50.0;
    config.owner_per_sec = 1000.0;
    config.owner_burst = 50.0;
    config
}

/// What the inline transport answers for one path.
#[derive(Clone)]
enum Answer {
    /// The status, the `Location` and the raw body the pin's server sent.
    Reply {
        status: i32,
        location: Option<String>,
        body: String,
    },
    /// The pin's connect failure, which the module completes as 499.
    Fail,
}

/// The path a wire's URL names, the way the pin's server read it off the
/// request line.
fn wire_path(wire: &HttpWire) -> String {
    match wire.url.find("://") {
        Some(scheme) => {
            let rest = &wire.url[scheme + 3..];
            match rest.find('/') {
                Some(slash) => rest[slash..].to_owned(),
                None => "/".to_owned(),
            }
        }
        None => wire.url.clone(),
    }
}

/// One send the transport ran, as the recording's dump reads it.
#[derive(Clone, Debug)]
struct Seen {
    path: String,
    /// The method the walk parsed, which the recording dumps beside the path.
    method: String,
    headers: Vec<(String, String)>,
    body: String,
}

/// The transport's state: the routes, the hits in order and the wire it saw.
struct Transport {
    routes: Vec<(String, Answer)>,
    seen: Arc<Mutex<Vec<Seen>>>,
    hold: Option<mpsc::Receiver<()>>,
}

impl Transport {
    fn new(routes: Vec<(String, Answer)>) -> Self {
        Self {
            routes,
            seen: Arc::new(Mutex::new(Vec::new())),
            hold: None,
        }
    }

    fn holding(mut self, rx: mpsc::Receiver<()>) -> Self {
        self.hold = Some(rx);
        self
    }

    fn run(&self, wire: HttpWire) -> HttpWireResult {
        let path = wire_path(&wire);
        self.seen.lock().unwrap().push(Seen {
            path: path.clone(),
            method: wire.method.clone(),
            headers: wire
                .request_headers
                .iter()
                .cloned()
                .chain(wire.content_headers.iter().cloned())
                .collect(),
            body: wire.body.clone(),
        });
        if let Some(hold) = self.hold.as_ref() {
            // A held send waits for the test's release. The timeout keeps a
            // test that failed before its release from hanging the door's
            // worker, and a timeout's answer is the pin's own failure shape.
            match hold.recv_timeout(Duration::from_secs(60)) {
                Ok(()) => {}
                Err(_) => {
                    return HttpWireResult::Failure {
                        status_code: None,
                        message: "the held send was never released".to_owned(),
                    };
                }
            }
        }
        let missing = Answer::Reply {
            status: 404,
            location: None,
            body: String::new(),
        };
        let answer = self
            .routes
            .iter()
            .find(|(route, _)| *route == path)
            .map(|(_, answer)| answer)
            .unwrap_or(&missing);
        match answer {
            Answer::Reply {
                status,
                location,
                body,
            } => HttpWireResult::Response {
                status: *status,
                location: location.clone(),
                body: body.clone(),
                content_length: Some(body.len() as i64),
            },
            Answer::Fail => HttpWireResult::Failure {
                status_code: None,
                message: "No such host is known".to_owned(),
            },
        }
    }
}

/// The transport closure the door takes: one send at a time on the door's
/// worker thread, every send recorded, every answer the routes' own.
fn wire_transport(transport: Transport) -> impl FnMut(HttpWire) -> HttpWireResult + Send + 'static {
    move |wire: HttpWire| transport.run(wire)
}

// ── The sink and its collection ──────────────────────────────────────────────

/// Everything the sink handed over, in order. The ran list is the drives'
/// completion notes: the delivered `http_response` appears in it under its
/// decoded ran code (the self-review's check 4 at this row's tip named the
/// emitted ran code the row first shipped undecoded, and
/// [`docs/found/Q372.md`](../../../docs/found/Q372.md) carries the round).
/// Q245 gave the trace its second field, whether the event ran or the pin
/// dropped it; this file's one assertion reads the first field and leaves the
/// second to the rows that assert it, the shape `notecard_replay.rs` and
/// `service_email.rs` carry.
#[derive(Default)]
struct Notes {
    says: Vec<ferroan_scene::HostSay>,
    ran: Vec<RanEvent>,
}

impl Notes {
    fn push(&mut self, note: RegionNote) {
        match note {
            RegionNote::Says(more) => self.says.extend(more),
            RegionNote::Ran(more) => self
                .ran
                .extend(more.into_iter().map(|(event, _ran_or_dropped)| event)),
            RegionNote::Fault(fault) => panic!("the session faulted: {fault}"),
            RegionNote::Killed { message } => panic!("the script was killed: {message}"),
        }
    }

    /// The lines as the recording spells them: `(channel, bytes)`.
    fn lines(&self) -> Vec<(i32, Vec<u8>)> {
        self.says
            .iter()
            .map(|say| (say.channel, say.message.clone()))
            .collect()
    }
}

fn collect_into(rx: &mpsc::Receiver<RegionNote>, notes: &mut Notes, want: impl Fn(&Notes) -> bool) {
    let until = Instant::now() + HTTP_REQUEST_WAIT;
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

/// Polls the transport's send log until it holds `want` entries, and answers
/// how many it holds. The door's worker takes one job at a time (`run_wire`,
/// `script_http_door.rs` 484), so the sends a section releases reach it one
/// after another and a count read the instant the release goes out is a count
/// read before the worker has run them.
fn wait_for_sends(seen: &Arc<Mutex<Vec<Seen>>>, want: usize) -> usize {
    let until = Instant::now() + HTTP_REQUEST_WAIT;
    loop {
        let got = seen.lock().unwrap().len();
        if got >= want {
            return got;
        }
        let left = until.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "the transport reached the wire {got} times, not {want}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn assert_quiet(rx: &mpsc::Receiver<RegionNote>) {
    loop {
        match rx.recv_timeout(HTTP_REQUEST_QUIET) {
            Ok(RegionNote::Ran(_)) => {}
            Ok(note) => panic!("a note arrived in the quiet window: {note:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) => return,
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("the sink went away"),
        }
    }
}

/// One section's run: the frame with its door, the script started through the
/// region-start path, and the sink's notes collected to `want`.
struct Run {
    notes: Notes,
    rx: mpsc::Receiver<RegionNote>,
    outcome: RegionScriptOutcome,
}

/// The frame one section runs on and the item its script rezzes into, from the
/// section's three ids. The part's UUID is the harness's one placed prim in
/// every section, as the pin's harness rez'd it, and the item and asset ids are
/// the section's own so no two sections share a script identity.
fn replay_section(part: u128, item: u128, asset: u128) -> (Arc<TerrainFrame>, RegionScriptItem) {
    (
        replay_frame(replay_part(part, item, asset)),
        RegionScriptItem {
            item_id: Uuid::from_u128(item),
            part_id: Uuid::from_u128(part),
            asset_id: Uuid::from_u128(asset),
        },
    )
}

fn run_section(
    frame: &Arc<TerrainFrame>,
    item: RegionScriptItem,
    door: Option<Arc<dyn HttpRequestDoor>>,
    source: &str,
    want: impl Fn(&Notes) -> bool,
) -> Run {
    if let Some(door) = door {
        frame
            .set_http_request_door(Some(door))
            .unwrap()
            .blocking_wait()
            .unwrap();
    }
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            item,
            source.as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let mut notes = Notes::default();
    collect_into(&rx, &mut notes, want);
    Run { notes, rx, outcome }
}

fn assert_lines(run: &Run, section: &RecordedSection, name: &str) {
    let got = run.notes.lines();
    assert_eq!(
        got.len(),
        section.lines.len(),
        "the {name} section said {} lines, not {}: {:?}",
        got.len(),
        section.lines.len(),
        section.lines
    );
    for (index, (want, got)) in section.lines.iter().zip(got.iter()).enumerate() {
        assert_eq!(
            got, want,
            "the {name} section's line {index} is not the recording's"
        );
    }
}

impl Transport {
    /// The handle to the sends the transport saw, taken before the transport
    /// moves into the door's worker.
    fn seen_handle(&self) -> Arc<Mutex<Vec<Seen>>> {
        Arc::clone(&self.seen)
    }
}

/// The real module over this crate's request module and the real door over it,
/// with the section's own transport and the engine's `HttpInFlightThrottle` on.
fn replay_door(port: i32, transport: Transport) -> Arc<ScriptHttpRequestDoor> {
    let module = Arc::new(Mutex::new(
        ScriptHttp::new(replay_config(port), &Dns::default()).unwrap(),
    ));
    Arc::new(ScriptHttpRequestDoor::new(
        module,
        Dns::default(),
        wire_transport(transport),
        true,
    ))
}

fn as_door(door: Arc<ScriptHttpRequestDoor>) -> Arc<dyn HttpRequestDoor> {
    door
}

/// The nine simulator names in the order `AddSimulatorHeaders` writes them
/// (`LSLSystemAPI.cs` 15303-15328), the allow list the recording's dumps read.
const SIMULATOR_HEADERS: [&str; 9] = [
    "X-SecondLife-Shard",
    "X-SecondLife-Object-Name",
    "X-SecondLife-Object-Key",
    "X-SecondLife-Region",
    "X-SecondLife-Local-Position",
    "X-SecondLife-Local-Velocity",
    "X-SecondLife-Local-Rotation",
    "X-SecondLife-Owner-Name",
    "X-SecondLife-Owner-Key",
];

/// What one section's dump carries, mirroring `tools/script-oracle/Sets/HttpRequests.cs`
/// 979-988's `DumpMode`: the whole allow list, the custom headers only, or the
/// content type. The mode matters to the negative half of [`assert_dump_matches`]
/// alone — an allow-listed name the mode does not record says nothing about the
/// wire, so checking it there would refuse a request the pin made.
#[derive(Clone, Copy, Debug)]
enum DumpMode {
    /// The nine simulator headers, `Content-Type`, `Pragma`, the `X-*` customs
    /// and the sent body.
    Full,
    /// The `X-*` customs only, sorted.
    Custom,
    /// `Content-Type` and the sent body.
    ContentType,
}

impl DumpMode {
    /// The allow-listed names this mode records beyond the `X-*` customs, which
    /// the loop below already checks. `WriteHeaderLine` writes an allow-listed
    /// name only when the request carries it (`HttpRequests.cs` 1038-1047), so
    /// a name in this set that the dump omits was not on the wire.
    fn allow_listed(self) -> &'static [&'static str] {
        match self {
            Self::Full => &["Content-Type", "Pragma"],
            Self::Custom => &[],
            Self::ContentType => &["Content-Type"],
        }
    }
}

/// One recorded dump against one send the transport saw: the request line,
/// every header the dump lists, the body where the mode dumps one, no custom
/// header the dump does not carry — a ninth `X-` name the rule let through
/// would otherwise pass on the recorded names alone — and no allow-listed header
/// the mode records and the dump omits, which is the same rule read the other
/// way: the recording's no-body request in the `mimetype` section carries no
/// `Content-Type` line at all, and nothing but this checks that Ferroan sends
/// none either.
fn assert_dump_matches(
    dump: &RecordedRequest,
    wire: &Seen,
    index: usize,
    name: &str,
    mode: DumpMode,
) {
    assert_eq!(
        dump.index, index,
        "the {name} section's dump #{index} is request #{} of the recording",
        dump.index
    );
    assert_eq!(wire.path, dump.path, "the {name} section's request path");
    assert_eq!(
        wire.method, dump.method,
        "the {name} section's request {} method",
        dump.path
    );
    for (header, value) in &dump.headers {
        let found = wire
            .headers
            .iter()
            .find(|(sent, _)| sent.eq_ignore_ascii_case(header));
        let found = found.unwrap_or_else(|| {
            panic!(
                "the {name} section's request {} carried no {header}",
                dump.path
            )
        });
        assert_eq!(
            &found.1, value,
            "the {name} section's {header} is not what the pin's server saw"
        );
    }
    for (sent, value) in &wire.headers {
        if !sent.to_ascii_uppercase().starts_with("X-") {
            continue;
        }
        if SIMULATOR_HEADERS
            .iter()
            .any(|name| name.eq_ignore_ascii_case(sent))
        {
            continue;
        }
        assert!(
            dump.headers
                .iter()
                .any(|(listed, _)| listed.eq_ignore_ascii_case(sent)),
            "the {name} section sent a custom header {sent}={} the recording does not carry",
            String::from_utf8_lossy(value.as_bytes())
        );
    }
    for header in mode.allow_listed() {
        if dump
            .headers
            .iter()
            .any(|(listed, _)| listed.eq_ignore_ascii_case(header))
        {
            continue;
        }
        assert!(
            !wire
                .headers
                .iter()
                .any(|(sent, _)| sent.eq_ignore_ascii_case(header)),
            "the {name} section's request {} carried {header} the recording's {mode:?} dump does \
             not list, so the pin's server never saw it",
            dump.path
        );
    }
    if let Some((len, bytes)) = &dump.sent_body {
        assert_eq!(*len, wire.body.len(), "the {name} section's body length");
        assert_eq!(
            wire.body.as_bytes(),
            bytes.as_slice(),
            "the {name} section's sent body is not the recording's"
        );
    }
}

// ── The sections ─────────────────────────────────────────────────────────────

/// `normal`: the whole path in one call — the method, media type, custom header
/// and pragma options, a forged `x-secondlife` custom header the rule drops, and
/// the body the server saw — then the response event's four arguments.
#[test]
fn the_normal_section_matches_the_pin_recording() {
    let recording = http_request_recording();
    let section = recording.section("normal");
    let source = recording.script("normal");

    let transport = Transport::new(vec![(
        "/normal".to_owned(),
        Answer::Reply {
            status: 200,
            location: None,
            body: "line1\r\nline2".to_owned(),
        },
    )]);
    let seen = transport.seen_handle();
    let door = replay_door(NORMAL_PORT, transport);

    let (frame, item) = replay_section(NORMAL_PART, NORMAL_ITEM, NORMAL_ASSET);
    // The collection also waits for the completion note: the drive that ran
    // the `http_response` handler says its lines and hands its ran list over
    // right after (`thread.rs`'s `hand_says` before `hand_ran`), so the
    // delivered response appears in `RegionNote::Ran` under the decoded ran
    // code 21 — a delivery whose code decoded to nothing stalls here and the
    // section fails on the stall, which is the assertion the self-review's
    // check 4 asked for.
    let run = run_section(&frame, item, Some(as_door(door)), &source, |notes| {
        notes.says.len() >= section.lines.len() && notes.ran.contains(&RanEvent::HttpResponse)
    });
    let wires = seen.lock().unwrap().clone();
    assert_eq!(
        wires.len(),
        section.requests,
        "the normal section reached the transport {} times, not {}",
        wires.len(),
        section.requests
    );
    assert_lines(&run, &section, "normal");
    assert_quiet(&run.rx);
    assert_eq!(section.dumps.len(), 1, "the normal section carries no dump");
    assert_dump_matches(&section.dumps[0], &wires[0], 0, "normal", DumpMode::Full);
}

/// `refusals`: the five refusals that never reach the wire — the odd options
/// list, the float flag, the valueless custom header, the Content-Type custom
/// header's runtime error and the outbound filter's refusal — each with its
/// shout's exact text and the answer the pin's body returns there.
#[test]
fn the_refusals_section_matches_the_pin_recording() {
    let recording = http_request_recording();
    let section = recording.section("refusals");
    let source = recording.script("refusals");

    let transport = Transport::new(Vec::new());
    let seen = transport.seen_handle();
    let door = replay_door(REFUSALS_PORT, transport);

    let (frame, item) = replay_section(REFUSALS_PART, REFUSALS_ITEM, REFUSALS_ASSET);
    let run = run_section(&frame, item, Some(as_door(door)), &source, |notes| {
        notes.says.len() >= section.lines.len()
    });
    assert!(
        seen.lock().unwrap().is_empty(),
        "the refusals section reached the transport {} times",
        seen.lock().unwrap().len()
    );
    assert_eq!(section.requests, 0, "the recording's refusals count");
    assert_lines(&run, &section, "refusals");
    assert_quiet(&run.rx);
}

/// `headers`: the custom-header rules the server can see — a kept header, a
/// duplicate merged with ", " under one spelling, the three drops, the ninth
/// header's excess error with the request still sent carrying eight, and the
/// two empty-string refusals with their shouts.
#[test]
fn the_headers_section_matches_the_pin_recording() {
    let recording = http_request_recording();
    let section = recording.section("headers");
    let source = recording.script("headers");

    let transport = Transport::new(vec![(
        "/headers".to_owned(),
        Answer::Reply {
            status: 200,
            location: None,
            body: "ok".to_owned(),
        },
    )]);
    let seen = transport.seen_handle();
    let door = replay_door(HEADERS_PORT, transport);

    let (frame, item) = replay_section(HEADERS_PART, HEADERS_ITEM, HEADERS_ASSET);
    let run = run_section(&frame, item, Some(as_door(door)), &source, |notes| {
        notes.says.len() >= section.lines.len()
    });
    let wires = seen.lock().unwrap().clone();
    assert_eq!(
        wires.len(),
        section.requests,
        "the headers section reached the transport {} times, not {}",
        wires.len(),
        section.requests
    );
    assert_lines(&run, &section, "headers");
    assert_quiet(&run.rx);
    assert_eq!(
        section.dumps.len(),
        wires.len(),
        "the headers section's dumps"
    );
    for (index, (dump, wire)) in section.dumps.iter().zip(wires.iter()).enumerate() {
        assert_dump_matches(dump, wire, index, "headers", DumpMode::Custom);
    }
}

/// `mimetype`: the media-type gate — a bare word refused with the shout, the
/// empty string and the one-second sleep, a valid one sent, and the no-body
/// request that carries no Content-Type line at all.
#[test]
fn the_mimetype_section_matches_the_pin_recording() {
    let recording = http_request_recording();
    let section = recording.section("mimetype");
    let source = recording.script("mimetype");

    let transport = Transport::new(vec![(
        "/mime".to_owned(),
        Answer::Reply {
            status: 200,
            location: None,
            body: "ok".to_owned(),
        },
    )]);
    let seen = transport.seen_handle();
    let door = replay_door(MIMETYPE_PORT, transport);

    let (frame, item) = replay_section(MIMETYPE_PART, MIMETYPE_ITEM, MIMETYPE_ASSET);
    let run = run_section(&frame, item, Some(as_door(door)), &source, |notes| {
        notes.says.len() >= section.lines.len()
    });
    let wires = seen.lock().unwrap().clone();
    assert_eq!(
        wires.len(),
        section.requests,
        "the mimetype section reached the transport {} times, not {}",
        wires.len(),
        section.requests
    );
    assert_lines(&run, &section, "mimetype");
    assert_quiet(&run.rx);
    assert_eq!(
        section.dumps.len(),
        wires.len(),
        "the mimetype section's dumps"
    );
    for (index, (dump, wire)) in section.dumps.iter().zip(wires.iter()).enumerate() {
        assert_dump_matches(dump, wire, index, "mimetype", DumpMode::ContentType);
    }
}

/// `bodylen`: the response read cap — a 3000-byte response read as 2048 by
/// default, as all 3000 with `HTTP_BODY_MAXLENGTH` 5000 and as 64 with 10
/// clamped up (`HttpRequestModule.cs` 386-395, 668-670). The three requests
/// chain through the response handler, so the recording's four lines carry the
/// module's own reading of the cap.
#[test]
fn the_bodylen_section_matches_the_pin_recording() {
    let recording = http_request_recording();
    let section = recording.section("bodylen");
    let source = recording.script("bodylen");

    let transport = Transport::new(vec![(
        "/body3000".to_owned(),
        Answer::Reply {
            status: 200,
            location: None,
            body: "x".repeat(3000),
        },
    )]);
    let seen = transport.seen_handle();
    let door = replay_door(BODYLEN_PORT, transport);

    let (frame, item) = replay_section(BODYLEN_PART, BODYLEN_ITEM, BODYLEN_ASSET);
    let run = run_section(&frame, item, Some(as_door(door)), &source, |notes| {
        notes.says.len() >= section.lines.len()
    });
    assert_eq!(
        seen.lock().unwrap().len(),
        section.requests,
        "the bodylen section reached the transport"
    );
    assert_lines(&run, &section, "bodylen");
    assert_quiet(&run.rx);
}

/// `failure`: a port nothing listens on. The transport answers the pin's
/// connect failure and the module shapes the completion as 499 with the
/// exception's message as the body; the recording carries the status only, the
/// message text being .NET's own and not run-invariant.
#[test]
fn the_failure_section_matches_the_pin_recording() {
    let recording = http_request_recording();
    let section = recording.section("failure");
    let source = recording.script("failure");

    let transport = Transport::new(vec![("/x".to_owned(), Answer::Fail)]);
    let seen = transport.seen_handle();
    let door = replay_door(FAILURE_PORT, transport);

    let (frame, item) = replay_section(FAILURE_PART, FAILURE_ITEM, FAILURE_ASSET);
    let run = run_section(&frame, item, Some(as_door(door)), &source, |notes| {
        notes.says.len() >= section.lines.len()
    });
    assert_eq!(section.requests, 0, "the recording's failure count");
    assert_eq!(
        seen.lock().unwrap().len(),
        1,
        "the failure section's one send did not reach the transport"
    );
    assert_lines(&run, &section, "failure");
    assert_quiet(&run.rx);
}

/// `redirect`: the redirect machine (`HttpRequestModule.cs` 697-762) — a 302
/// followed to a 200, a self-loop refused at the tenth hop, a 302 with no
/// location and a 302 to a blacklisted address refused the same way — with the
/// per-path hit counts the pin's server recorded.
#[test]
fn the_redirect_section_matches_the_pin_recording() {
    let recording = http_request_recording();
    let section = recording.section("redirect");
    let source = recording.script("redirect");
    let base = format!("http://127.0.0.1:{REDIRECT_PORT}");

    let transport = Transport::new(vec![
        (
            "/r302".to_owned(),
            Answer::Reply {
                status: 302,
                location: Some(format!("{base}/rtarget")),
                body: String::new(),
            },
        ),
        (
            "/rtarget".to_owned(),
            Answer::Reply {
                status: 200,
                location: None,
                body: "redirected".to_owned(),
            },
        ),
        (
            "/rloop".to_owned(),
            Answer::Reply {
                status: 302,
                location: Some(format!("{base}/rloop")),
                body: String::new(),
            },
        ),
        (
            "/rnoloc".to_owned(),
            Answer::Reply {
                status: 302,
                location: None,
                body: String::new(),
            },
        ),
        (
            "/rblocked".to_owned(),
            Answer::Reply {
                status: 302,
                location: Some("http://10.0.0.1/".to_owned()),
                body: String::new(),
            },
        ),
    ]);
    let seen = transport.seen_handle();
    let door = replay_door(REDIRECT_PORT, transport);

    let (frame, item) = replay_section(REDIRECT_PART, REDIRECT_ITEM, REDIRECT_ASSET);
    let run = run_section(&frame, item, Some(as_door(door)), &source, |notes| {
        notes.says.len() >= section.lines.len()
    });
    let hits = seen
        .lock()
        .unwrap()
        .iter()
        .map(|wire| wire.path.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        hits.len(),
        section.requests,
        "the redirect section reached the transport {} times, not {}",
        hits.len(),
        section.requests
    );
    for (path, want) in &section.hits {
        let got = hits.iter().filter(|hit| **hit == *path).count();
        assert_eq!(
            got, *want,
            "the redirect section hit {path} {got} times, not {want}"
        );
    }
    assert_lines(&run, &section, "redirect");
    assert_quiet(&run.rx);
}

/// The release sender, in a newtype the cap section declares after the frame
/// the run installs the door into: Rust drops locals in reverse declaration
/// order, so a failed assertion unwinds through the channel's close first —
/// every held send answers the failure shape at once and the door's drop-join
/// returns at once, instead of the worker burning its 60-second timeout per
/// held send on the failure path the run exists to keep honest. The shape
/// `http_reset_release.rs`'s `ReleaseGate` carries.
struct ReleaseGate(mpsc::SyncSender<()>);

/// `cap`: the per-object in-flight cap — ten requests to a server that holds
/// every response, the eleventh answered with the all-zeros key and the 80 ms
/// behind it, and the twelve marks the script says once it wakes.
///
/// The recording's wake figure rides a probe rather than the section's own
/// answer: the region-start drive splits into eight wall-clock slices, so a
/// slow host ends the section's first drive early and parks it on the engine's
/// slowness punishment instead of the cap's 80 ms — the loaded-host family
/// this file's sections and `frame/tests/colour_replay.rs` converged on by
/// waiting for the run instead of the first drive. The probe is one call on
/// the section's part under a second running item, started while the section's
/// ten sends are still held: the cap counts per object, so the call is the
/// eleventh in flight, and a single-call script's first drive is that call and
/// its park — the shape `frame/tests/http_throttle.rs`'s `the_pin_s_capped_park`
/// drives and the family has kept green.
#[test]
fn the_cap_section_matches_the_pin_recording() {
    let recording = http_request_recording();
    let section = recording.section("cap");
    let source = recording.script("cap");

    let (release_tx, rx) = mpsc::sync_channel::<()>(16);
    let transport = Transport::new(vec![(
        "/cap".to_owned(),
        Answer::Reply {
            status: 200,
            location: None,
            body: "ok".to_owned(),
        },
    )])
    .holding(rx);
    let seen = transport.seen_handle();
    let door = replay_door(CAP_PORT, transport);

    // The part carries the section's item and the probe's: the cap counts per
    // object, so the probe's call groups with the section's ten outstanding
    // requests by starting on the same part under a second running item.
    let mut part = replay_part(CAP_PART, CAP_ITEM, CAP_ASSET);
    part.items.push(lsl_item(CAP_PROBE_ITEM, CAP_PROBE_ASSET));
    let frame = replay_frame(part);
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(CAP_ITEM),
        part_id: Uuid::from_u128(CAP_PART),
        asset_id: Uuid::from_u128(CAP_ASSET),
    };
    let release = ReleaseGate(release_tx);
    let mut run = run_section(&frame, item, Some(as_door(door)), &source, |notes| {
        notes.says.is_empty()
    });
    // The eleven calls ran and the eleventh is parked behind its 80 ms with the
    // script asleep, which is the recording's `cap-state Sleeping`; the held
    // sends are what keep the ten outstanding while it runs.
    //
    // The pin freezes the engine clock for this section, so the script is asleep
    // at the mark and says nothing until it thaws. The replay runs on a live
    // clock and cannot reproduce that state, so it checks the recording still
    // carries it and reads the same park off the probe below; a regeneration
    // that moved the state or the wake fails here rather than in a comparison
    // nobody makes.
    assert_eq!(
        section.cap_state.as_deref(),
        Some("Sleeping"),
        "the cap section's script was not asleep at the mark"
    );
    // The section's run answers `Started` however its drive split: fast enough,
    // the first drive carries all eleven calls and ends parked behind the cap's
    // 80 ms; on a slow host the split drive ends early and the engine's
    // slowness punishment parks it longer. The answer's sleep is the drive's,
    // not the cap's, so the recording's wake figure rides the probe below.
    match &run.outcome {
        RegionScriptOutcome::Started { .. } => {}
        other => panic!("the cap section did not start parked: {other:?}"),
    }
    // The recording's own figure, required and not defaulted: a cap section
    // that lost its `wake` line or carries one that is not a figure reddens
    // here rather than comparing the park against a silent zero, the shape
    // `frame/tests/http_throttle.rs`'s `the_pin_s_capped_park` and
    // `http_refusal_pauses.rs`'s wake reads carry.
    let expected = section
        .wake
        .as_deref()
        .unwrap_or_else(|| panic!("the cap section carries no wake line"));
    let expected = expected
        .trim()
        .parse::<u32>()
        .unwrap_or_else(|error| panic!("the cap section's wake is a figure, not none: {error}"));
    // The section's first say is the witness that its eleven calls ran: the
    // script says its marks only after the loop, so any say means the
    // eleventh call fired and parked, the ten sends are still held and the
    // object sits at its cap. Waiting on the say is what keeps the release and
    // the probe below from racing a drive that has not reached the cap yet.
    collect_into(&run.rx, &mut run.notes, |got| !got.says.is_empty());
    // The probe: one call on the same part while the section's ten sends are
    // still held — the call is the eleventh in flight and answers the
    // all-zeros key with the park the recording carries. A single-call script's
    // first drive is that call and its park, so the answer's sleep is the cap's
    // and compares against the recording's figure.
    let probe_source = format!(
        "default {{\n    state_entry() {{\n        llHTTPRequest(\"http://127.0.0.1:{CAP_PORT}/cap\", [], \"\");\n    }}\n}}\n"
    );
    let probe = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(CAP_PROBE_ITEM),
                part_id: Uuid::from_u128(CAP_PART),
                asset_id: Uuid::from_u128(CAP_PROBE_ASSET),
            },
            probe_source.as_bytes(),
            true,
            Box::new(|_| {}),
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let probe_sleep = match &probe {
        RegionScriptOutcome::Started { sleep, .. } => *sleep,
        other => panic!("the wake probe did not start: {other:?}"),
    };
    assert_eq!(
        (probe_sleep * 1000.0).round() as u32,
        expected,
        "the capped call's wake is not the recording's"
    );
    // Release: the ten held sends go out and the worker answers them, which is
    // the recording's `released 10`.
    for _ in 0..10 {
        release.0.send(()).unwrap();
    }
    drop(release);
    collect_into(&run.rx, &mut run.notes, |got| {
        got.says.len() >= section.lines.len()
    });
    let wires_answered = wait_for_sends(&seen, section.requests).to_string();
    assert_eq!(
        wires_answered.as_str(),
        section.requests.to_string().as_str(),
        "the cap section reached the transport"
    );
    assert_eq!(
        section.released.as_deref(),
        Some(wires_answered.as_str()),
        "the recording's released count"
    );
    assert_lines(&run, &section, "cap");
    assert_quiet(&run.rx);
}

/// `nomodule`: the scene's `IHttpRequestModule` answer null — the all-zeros key
/// with no shout and no sleep, before the throttle or the filter.
#[test]
fn the_nomodule_section_matches_the_pin_recording() {
    let recording = http_request_recording();
    let section = recording.section("nomodule");
    let source = recording.script("nomodule");

    let (frame, item) = replay_section(NOMODULE_PART, NOMODULE_ITEM, NOMODULE_ASSET);
    let run = run_section(&frame, item, None, &source, |notes| {
        notes.says.len() >= section.lines.len()
    });
    assert_eq!(section.requests, 0, "the recording's nomodule count");
    assert_lines(&run, &section, "nomodule");
    assert_quiet(&run.rx);
}
