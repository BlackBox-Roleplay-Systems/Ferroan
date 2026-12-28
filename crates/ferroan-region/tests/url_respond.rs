// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q844b's four calls through a running region: `llHTTPResponse`,
//! `llGetHTTPHeader`, `llSetContentType` and `osSetContentType`, compared
//! against what a real `TerrainFrame`, a real Phlox script, the region's own
//! `UrlModule` and the four host bindings under ids 84400 to 84403 produce for
//! the sixteen inbound requests `fixtures/script-oracle/url-respond.txt`
//! records.
//!
//! Every value compared here is the pin's. That recording is
//! `tools/script-oracle`'s `url-respond` set running Tranquillity's real
//! `UrlModule.HttpRequestHandler` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and this run replays its sixteen
//! requests against Ferroan and compares every line the recording carries: the
//! ten or eleven says one request's handler makes, and the module's own readout
//! of what it stored and what it answered. Nothing is compared against another
//! Ferroan run, and no Ferroan encoder is measured by a Ferroan decoder.
//!
//! One request's first answer carries the pin's 501 and not a 200, and the run
//! compares the code the module ended holding against the recording's own. A
//! handler that answered every request with a constant status would still say
//! every recorded line and still pass the other fifteen requests, so that one
//! case is the witness for the status read: the pin's `HttpResponse` takes the
//! first answer's code and ignores the two after it (`UrlModule.cs` 403-421),
//! and the recording's 501 is what tells the two apart.
//!
//! **One link is substituted, and it is named.** The recording's script makes
//! its calls inside `http_request`, and the event that carries the request id is
//! posted by the module itself. Ferroan has no such post yet: the `/lslhttp/`
//! route, the listener and the `http_request` delivery are P4.33a's
//! (`docs/found/Q844a.md` lists them among what did not land, and
//! `ScriptThread::post_http_request` has no caller outside this repository's own
//! scripting tests). So this run hands each recorded request to the module the
//! way the listener will, through `UrlModule::inbound` under the id the
//! recording names, and its script makes the same calls from `state_entry` with
//! the same keys. One `state_entry` would put the recording's 161 says into a
//! single drive, past the `START_SAYS` the engine bounds one drive's outbox at
//! and drops the rest, so the run answers the requests one item and one start
//! each — the pin's own shape, an event per request. Everything after that one
//! hop is the production path: each
//! call crosses the binding's trampoline, the frame's bridge,
//! `scene_url_response.rs`'s handler, the scene's url bridge, the region's
//! `ScriptUrlHost` and into the module the region installed, and the owner's
//! viewer address is a real presence field the run seats before it starts.
//!
//! Two of the recording's lines are therefore not replayed. Its grant's
//! `granted <code>` say is, because the test draws the code so it can inject the
//! requests before the script starts; Q373's `url_calls.rs` and Q844a's
//! `frame/tests/url_door_replay.rs` replay the grant. And the stored readout's
//! `sent` field has no counterpart in what the module hands back —
//! `Poll::Ready` carries the code, the body and the type, and a `Ready` at all
//! is the proof the answer was sent — so `done` is compared and `sent` is not.
//!
//! The second test is the arm the recording cannot show: every request in it
//! arrives at a module that is on, so nothing records what a region that
//! installed no source answers. That is the pin's missing-module path, and here
//! the four calls pass, the header read gives the empty string, and the script
//! runs on.
//!
//! The third covers what the recording's sixteen requests have in common and so
//! cannot separate: every one of them arrives under a user agent carrying the
//! `SecondLife` mark, to one owner presence the oracle requires to be present,
//! not a child and not deleted, whose viewer sits at the address its circuit
//! published. The pin's fifth read the recording does separate, by a pair:
//! twelve of the sixteen arrive from a stranger's address, and the HTML call
//! there stores `text/plain`; four arrive from the owner's own viewer address,
//! and the HTML call there stores `text/html`. A port that dropped any one of
//! the first four guards would still answer all sixteen, so the third test takes
//! one guard away at a time, sends the request from the owner's own address so
//! the fifth still passes, and asks the same `llSetContentType(id, 1)` the
//! recording's passing case asks.

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ferroan_config::Config;
use ferroan_region::lsl_http::{
    AllowXss, Inbound, InboundOutcome, Poll, StoredRequest, UrlAsk, UrlConfig, UrlModule,
    UrlOutcome,
};
use ferroan_region::url_host::RegionUrlSource;
use ferroan_scene::{
    AvatarLook, DeleteRights, EngineLayout, INV_TYPE_LSL, InventoryItem, ObjectGroup, ObjectPart,
    PhysicsScaleLimits, Presence, RegionNote, RegionScriptItem, RegionScriptOutcome, RegionSink,
    TerrainFrame, ViewerLink, blank_part,
};
use ferroan_scripting::START_SAYS;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The recording this run replays, the digest the tool wrote beside it, and the
/// script the recording was made with — whose hash the recording names, so a
/// fixture that moved with its recording cannot pass.
const RECORDING: &str = include_str!("../../../fixtures/script-oracle/url-respond.txt");
const DIGEST: &str = include_str!("../../../fixtures/script-oracle/url-respond.sha256");
const RECORDED_SCRIPT: &str = include_str!("../../../fixtures/script-oracle/url-respond.lsl");

const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
const ENGINE: &str = "InWorldz.Phlox";

/// The mime the recording's `osSetContentType` case sends, which no
/// `CONTENT_TYPE_*` constant produces. The recording carries it twice — once in
/// the script the tool rezzed and once in the module's stored readout — and the
/// script this run generates has to name it too, so the stored readout's
/// comparison is what ties the two together.
const PROBE_MIME: &str = "application/x-ferroan-probe";

/// The code this run's own grant draws. The recording's is random and written as
/// a token; this one is fixed so the requests can be injected before the script
/// starts, and every URL the module builds is put back to the token before it is
/// compared.
const CODE: Uuid = Uuid::from_u128(0x844b_0001);
/// The stored prim, the first of its running LSL items — `case_item` walks the
/// rest — and the seat of the second test, whose region installs no source and
/// so reads no owner.
const PRIM: u128 = 0x844b_0010;
const ITEM: u128 = 0x844b_0011;
const SEAT: u128 = 0x844b_0003;
/// The third test's request id and the two user agents its rows compare. Every
/// row runs on a frame of its own, so one id serves all of them, and
/// `NON_VIEWER_AGENT` is the mark the pin's third read looks for, absent.
const REFUSAL_REQUEST: u128 = 0x844b_0021;
const VIEWER_AGENT: &str = "SecondLife Viewer";
const NON_VIEWER_AGENT: &str = "Mozilla/4.0 (compatible; MSIE 6.0)";
/// The two ports the recording's harness handed its module. Nothing binds
/// either: the module's ports are text it builds URLs from, and the recording
/// writes them as tokens for the same reason.
const HTTP_PORT: u32 = 43733;
const HTTPS_PORT: u32 = 43734;
/// The `[OSSL]` stance the recording's harness writes, which is also the stance
/// a region needs for `osSetContentType` to reach its body: the call is Severe
/// and the gate's default maximum is VeryLow, so a config with no `Allow_` line
/// refuses it and the script stops. Neither side reads the shipped
/// `osslDefaultEnable.ini`, which ships that line as `false`; that divergence is
/// `docs/found/Q844b.md`'s, not this run's.
const CONFIG: &str = "[Startup]\nphysics = Jolt\n[OSSL]\nAllowOSFunctions = true\n\
                      Allow_osSetContentType = true\n";
/// The tick every recorded request is stored under and the clock every poll
/// reads. Both are the caller's and `elapsed` is a wrapping subtraction, so the
/// run pins them and no case can time out on the wall clock while sixteen
/// requests are in flight.
const TICK: i32 = 1_700_000_000;
const NOW: i32 = TICK;
/// The prim's name and position. Neither reaches a compared line: the event
/// headers that would carry the name are built only for a poll handed a part,
/// and this run polls with none.
const PRIM_NAME: &str = "Q844b Responder";
const POSITION: [f32; 3] = [96.0, 96.0, 20.0];
/// The look the owner's arrival turns their pose to. Nothing compared here
/// reads it; it is the arrival's own third argument and not a fact of the run.
const LOOK_AT: [f32; 3] = [1.0, 0.0, 0.0];
/// The eight header reads the recording's handler makes, in its order, with the
/// tag each one says beside it.
const READS: [(&str, &str); 8] = [
    ("ua", "user-agent"),
    ("ct", "content-type"),
    ("ct-sent", "Content-Type"),
    ("miss", "x-not-sent"),
    ("remote", "x-remote-ip"),
    ("query", "x-query-string"),
    ("path", "x-path-info"),
    ("url", "x-script-url"),
];
/// What the recording's text carries in place of its own host and port.
const PORT_TOKEN: &str = "localhost:<http-port>";

/// One recorded request: the line that names it, and the lines the module's own
/// readout carries after it.
#[derive(Clone)]
struct Case {
    body: String,
    id: Uuid,
    uri: String,
    query: String,
    ua: String,
    sent: String,
    remote: String,
    says: Vec<String>,
    kind: String,
    code: i32,
    answer: String,
    done: bool,
    headers: usize,
    ip: String,
    path: String,
    stored_query: String,
    url: String,
}

/// What the recording says about the run it was made on.
#[derive(Default)]
struct Recording {
    pin: String,
    engine: String,
    script: String,
    section: String,
    owner: Uuid,
    viewer: String,
    granted: Option<String>,
    cases: Vec<Case>,
    queue: String,
    runstate: String,
}

/// Splits one recording line into its whitespace-separated fields. Every value
/// that may hold a space is quoted (`UrlRespondQuote`), so a field opens at a
/// quote and closes at the next one, an empty quoted field stays an empty field,
/// and a say's own text — which carries spaces and no quotes — is taken as the
/// rest of the line by its caller. No value in this recording holds a quote or a
/// backslash.
fn fields(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    for ch in line.chars() {
        if ch == '"' {
            quoted = !quoted;
            started = true;
        } else if !quoted && ch.is_whitespace() {
            if started {
                out.push(std::mem::take(&mut current));
                started = false;
            }
        } else {
            current.push(ch);
            started = true;
        }
    }
    if started {
        out.push(current);
    }
    out
}

fn uuid_of(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("the recording's uuid {text}: {error}"))
}

fn number(text: &str) -> i32 {
    text.parse()
        .unwrap_or_else(|error| panic!("the recording's number {text}: {error}"))
}

/// The recording, read once. A line this run does not know fails here rather
/// than being skipped, so a set that grows a line cannot quietly stop being
/// replayed.
fn recording() -> Recording {
    let mut found = Recording::default();
    let mut cases: Vec<Case> = Vec::new();
    let mut current: Option<Case> = None;
    for line in RECORDING.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let parts = fields(line);
        match parts.first().map(String::as_str) {
            Some("pin") => found.pin = parts[1].clone(),
            Some("engine") => found.engine = parts[1].clone(),
            Some("script") => found.script = parts[1].clone(),
            Some("section") => found.section = parts[1].clone(),
            Some("module") => assert_eq!(
                parts,
                [
                    "module",
                    "enabled",
                    "host",
                    "localhost",
                    "http",
                    "<http-port>",
                    "https",
                    "<https-port>",
                    "total",
                    "1000"
                ],
                "the recording's module line is not the enabled localhost stance this run builds: \
                 {line}"
            ),
            Some("owner") => {
                // The module line above carries the two port tokens the set
                // writes in place of its numbers; this line carries the run's
                // own owner and viewer, so the shape is checked and the two
                // values read out of it.
                assert_eq!(parts.len(), 9, "the recording's owner line: {line}");
                assert_eq!(
                    [
                        &parts[1], &parts[3], &parts[5], &parts[6], &parts[7], &parts[8]
                    ],
                    ["present", "viewer", "root", "true", "deleted", "false"],
                    "the recording's owner line is not a root presence at a viewer address: {line}"
                );
                found.owner = uuid_of(&parts[2]);
                found.viewer = parts[4].clone();
            }
            Some("said") => {
                let text = line
                    .strip_prefix("said ")
                    .unwrap_or_else(|| panic!("the recording's say line is malformed: {line}"))
                    .to_owned();
                match current.as_mut() {
                    Some(case) => case.says.push(text),
                    None => {
                        assert!(
                            found.granted.is_none() && cases.is_empty(),
                            "the recording carries a say after its requests began: {line}"
                        );
                        found.granted = Some(text);
                    }
                }
            }
            Some("request") => {
                assert!(
                    current.is_none(),
                    "the recording carries two requests with no readout between them: {line}"
                );
                assert_eq!(
                    parts.iter().step_by(2).skip(1).take(7).collect::<Vec<_>>(),
                    ["id", "uri", "query", "ua", "sent", "remote", "body"],
                    "the recording's request line is not the shape this run reads: {line}"
                );
                current = Some(Case {
                    body: parts[1].clone(),
                    id: uuid_of(&parts[3]),
                    uri: parts[5].clone(),
                    query: parts[7].clone(),
                    ua: parts[9].clone(),
                    sent: parts[11].clone(),
                    remote: parts[13].clone(),
                    says: Vec::new(),
                    kind: String::new(),
                    code: 0,
                    answer: String::new(),
                    done: false,
                    headers: 0,
                    ip: String::new(),
                    path: String::new(),
                    stored_query: String::new(),
                    url: String::new(),
                });
            }
            Some("stored") => {
                let mut case = current
                    .take()
                    .expect("a stored line with no request before it");
                assert_eq!(
                    parts.iter().step_by(2).skip(1).take(10).collect::<Vec<_>>(),
                    [
                        "type", "code", "body", "sent", "done", "headers", "ip", "path", "query",
                        "url"
                    ],
                    "the recording's stored line is not the shape this run reads: {line}"
                );
                assert_eq!(parts[1], case.body, "the readout names another request");
                case.kind = parts[3].clone();
                case.code = number(&parts[5]);
                case.answer = parts[7].clone();
                assert_eq!(
                    parts[9], "true",
                    "the recording's request {:?} was not answered",
                    case.body
                );
                case.done = parts[11] == "true";
                case.headers = usize::try_from(number(&parts[13]))
                    .unwrap_or_else(|error| panic!("the readout's header count: {error}"));
                case.ip = parts[15].clone();
                case.path = parts[17].clone();
                case.stored_query = parts[19].clone();
                case.url = parts[21].clone();
                assert_eq!(
                    case.says.len(),
                    if case.body == "bad" { 11 } else { 10 },
                    "request {:?} carries {} says, not the handler's own count",
                    case.body,
                    case.says.len()
                );
                cases.push(case);
            }
            Some("queue") => found.queue = parts[1].clone(),
            Some("runstate") => found.runstate = parts[1].clone(),
            other => {
                panic!("the recording carries a line this run does not read ({other:?}): {line}")
            }
        }
    }
    assert!(current.is_none(), "the recording ends inside a request");
    found.cases = cases;
    found
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(64);
    for byte in digest.iter_mut() {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// This run's text with the recording's two tokens put back, so a URL the module
/// built and the pin built read the same.
fn normalize(text: &str) -> String {
    text.replace(&CODE.to_string(), "<code>")
        .replace(&format!("localhost:{HTTP_PORT}"), PORT_TOKEN)
}

fn header_of<'a>(stored: &'a StoredRequest, name: &str) -> &'a str {
    stored
        .headers
        .iter()
        .find(|(key, _)| key == name)
        .map_or("", |(_, value)| value.as_str())
}

/// The inbound call the recording's request line describes, rebuilt the way the
/// listener will rebuild it: the URL out of the recorded path and query against
/// this run's own code and port, the headers in the order the request sent them,
/// and the id the recording names.
fn inbound_of(case: &Case) -> Inbound {
    let mut headers: Vec<(String, String)> = Vec::new();
    if !case.sent.is_empty() {
        // The value the oracle's double sent under the one content-type header
        // (`UrlRespondSentValue`). The two spellings differ on purpose: the
        // module stores a header under the name the request sent while
        // `llGetHTTPHeader` looks it up lowercased, which is what the recording's
        // `ct` and `ct-sent` lines read.
        let value = if case.sent == "Content-Type" {
            "text/plain"
        } else {
            "text/xml"
        };
        headers.push((case.sent.clone(), value.to_owned()));
    }
    headers.push(("user-agent".to_owned(), case.ua.clone()));
    let query = if case.query.is_empty() {
        String::new()
    } else {
        format!("?{}", case.query)
    };
    Inbound {
        url: format!(
            "http://localhost:{HTTP_PORT}{}{query}",
            case.uri.replace("<code>", &CODE.to_string())
        ),
        method: "GET".to_owned(),
        remote: case.remote.clone(),
        headers,
        body: case.body.as_bytes().to_vec(),
        request: case.id,
        tick: TICK,
        length_fault: false,
    }
}

fn url_config() -> UrlConfig {
    UrlConfig {
        enabled: true,
        error: String::new(),
        host: "localhost".to_owned(),
        http_port: HTTP_PORT,
        https_port: HTTPS_PORT,
        total_urls: 1000,
        shard: "OpenSim".to_owned(),
        user_agent: String::new(),
    }
}

/// The content-type call one case makes. The recording's script branches on the
/// body it was handed, so the branch is rebuilt here from the same field: the two
/// HTML cases, the mime no constant names, and the walk of the `CONTENT_TYPE_*`
/// table including the two values it names no arm for. `bad` presses the three
/// calls with a key the module never held inside its own branch above, and
/// `none` and `first` store nothing, so none of the three reaches here.
fn content_type_call(text: &mut String, case: &Case) {
    let key = quoted_key(case.id);
    match case.body.as_str() {
        "bad" | "none" | "first" => {}
        "html" => text.push_str(&format!("        llSetContentType({key}, 1);\n")),
        "ossl" => text.push_str(&format!(
            "        osSetContentType({key}, \"{PROBE_MIME}\");\n"
        )),
        other => {
            let constant: i32 = other.parse().unwrap_or_else(|error| {
                panic!(
                    "the recording's body {other:?} is neither a named case nor a CONTENT_TYPE_* \
                     constant: {error}"
                )
            });
            text.push_str(&format!("        llSetContentType({key}, {constant});\n"));
        }
    }
}

/// One request id as the LSL source carries it: **in quotes**. The recording's
/// own script never faces this, because its `id` is the `http_request` handler's
/// parameter and not a literal. Unquoted, a UUID lexes as an integer expression —
/// `84400000-0000-4000-8000-000000000001` is nine subtractions — and the compiler
/// refuses the call with "Passing integer as argument 1 … which is declared as
/// `key request_id`", which is what this caught the first time the run was made.
/// A quoted UUID is accepted for a `key` parameter, as the second test in this
/// file relies on too.
fn quoted_key(id: Uuid) -> String {
    format!("\"{id}\"")
}

/// The script this run rezzes for one recorded request: that request's calls,
/// saying the lines the recording says for it.
///
/// The recording's own script makes them inside `http_request`, one event per
/// request; these are made from `state_entry`, because the event that would
/// carry the id is P4.33a's. That substitution is why the run below starts one
/// item per request rather than all sixteen from one: the pin spreads the
/// recording's 161 says over its sixteen events and caps no say count at a
/// start, while Ferroan bounds one region-start drive's outbox at
/// `ferroan_scripting::START_SAYS` and drops what is past it. One `state_entry` answering every
/// request would put all 161 into a single drive and lose the last thirty-three,
/// so the sixteen requests are answered by sixteen drives, each of which says
/// under the bound with room to spare — the closest shape to the pin's that the
/// missing event allows, and the one where every recorded say is compared.
fn script(case: &Case) -> String {
    // Bare inside a say's own text, quoted at every call — see `quoted_key`.
    let id = case.id.to_string();
    let key = quoted_key(case.id);
    let mut text = String::from("default\n{\n    state_entry()\n    {\n");
    text.push_str(&format!(
        "        llSay(0, \"hit {id} [{}]\");\n",
        case.body
    ));
    for (tag, name) in READS {
        text.push_str(&format!(
            "        llSay(0, \"{tag} [\" + llGetHTTPHeader({key}, \"{name}\") + \"]\");\n"
        ));
    }
    if case.body == "bad" {
        text.push_str(
            "        llSay(0, \"bad-ua [\" + llGetHTTPHeader(NULL_KEY, \"user-agent\") + \"]\");\n\
             llSetContentType(NULL_KEY, 5);\n\
             llHTTPResponse(NULL_KEY, 200, \"bad\");\n",
        );
    }
    content_type_call(&mut text, case);
    // The recording's script answers 200 first for every request except the one
    // whose body is `first`, whose first answer is the pin's 501; the two after
    // it are ignored either way (UrlModule.cs 403). The status is the script's
    // and the module stores it, so the comparison below reads it back.
    let status = if case.body == "first" { 501 } else { 200 };
    text.push_str(&format!(
        "        llSay(0, \"answered {}\");\n\
         llHTTPResponse({key}, {status}, \"body {}\");\n\
         llHTTPResponse({key}, 500, \"second\");\n\
         llHTTPResponse({key}, 503, \"third\");\n",
        case.body, case.body
    ));
    text.push_str("    }\n}\n");
    text
}

/// The `index`th request's own running LSL item, the prim holding `items` of
/// them. The script thread keeps one instance per item id, as the pin keeps the
/// interpreter in `m_AllScripts`, so a second start of the same id is the same
/// script and not another one — which is why the sixteen requests below get
/// sixteen items and not one item started sixteen times.
fn case_item(index: usize) -> u128 {
    ITEM + index as u128
}

/// The stored prim: a blank one carrying the owner, a name and a position, and
/// `items` running LSL items, one per recorded request.
fn sender_part(owner: Uuid, items: usize) -> ObjectPart {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(PRIM);
    part.owner_id = owner;
    part.name = PRIM_NAME.to_owned();
    part.group_position = POSITION;
    for index in 0..items {
        part.items.push(InventoryItem {
            item_id: Uuid::from_u128(case_item(index)),
            parent_part_id: Uuid::nil(),
            asset_id: Uuid::nil(),
            parent_id: Uuid::nil(),
            inv_type: INV_TYPE_LSL,
            asset_type: 7,
            name: format!("script{index}"),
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
        });
    }
    part
}

/// A running region holding the stored prim with `items` LSL items in it, opened
/// with the `[OSSL]` stance the recording's harness writes.
async fn region(owner: Uuid, items: usize) -> Arc<TerrainFrame> {
    let config = Config::parse(CONFIG).expect("the test's own config parses");
    Arc::new(
        TerrainFrame::with_object_settings(
            None,
            None,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![sender_part(owner, items)],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            true,
            String::new(),
            config,
        )
        .expect("the frame opens"),
    )
}

/// The login pose an attached agent holds, seated and arrived with alike.
const POSE: Presence = Presence {
    position: POSITION,
    rotation: [0.0, 0.0, 0.0, 1.0],
    velocity: [0.0, 0.0, 0.0],
    control_flags: 0,
    draw_distance: 255.0,
};

/// Attach `agent` and log them in, which seats the login pose and leaves the
/// physics actor to the arrival below.
async fn login(frame: &TerrainFrame, agent: Uuid) {
    frame
        .attach(
            agent,
            ViewerLink {
                feed: frame.new_feed(),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                circuit_open: Arc::new(AtomicBool::new(true)),
                look: Arc::new(AvatarLook {
                    first_name: "Vera".into(),
                    last_name: "Owner".into(),
                    title: String::new(),
                    visual_params: vec![1],
                    texture: vec![2],
                    height: 1.8,
                    hover: 0.0,
                }),
                teleport_flags: 1 << 7,
                rights: DeleteRights::default(),
                viewer_god: false,
            },
        )
        .expect("the seat was accepted")
        .wait()
        .await
        .expect("the seat answered");
    frame
        .post_login(agent, POSE, Uuid::nil())
        .expect("the login was accepted")
        .wait()
        .await
        .expect("the login answered");
}

/// The arrival, and the step that makes a seated presence a root. `post_login`
/// seats the login pose and leaves the actor to the arrival, as its own doc
/// says, while the pin's second read of the owner is `IsChildAgent` — which
/// Ferroan answers from the child flag *or* the missing actor. Without this
/// the owner's-viewer test fails at that read and every `llSetContentType(id,
/// 1)` stores `text/plain`, which is what the first run of this file did.
/// The region posts the viewer address behind this same arrival, so the
/// address the caller sets lands on a presence that already exists.
async fn arrive(frame: &TerrainFrame, agent: Uuid) {
    frame
        .arrive(agent, POSE, LOOK_AT)
        .expect("the arrival was accepted")
        .wait()
        .await
        .expect("the arrival answered");
}

/// Attach `agent`, log them in and land them, the way a viewer's login leaves
/// them: a presence the frame's owner test reads as a root, and an open circuit.
async fn seat(frame: &TerrainFrame, agent: Uuid) {
    login(frame, agent).await;
    arrive(frame, agent).await;
}

/// One note into the run's readout. A fault or a kill is recorded as a line of
/// its own, so a script that died says fewer lines than the recording and the
/// count below names it.
fn collect(says: &mut Vec<String>, faults: &mut usize, killed: &mut usize, note: RegionNote) {
    match note {
        RegionNote::Says(batch) => {
            for say in batch {
                assert_eq!(say.channel, 0, "the script said off channel 0");
                says.push(String::from_utf8_lossy(&say.message).into_owned());
            }
        }
        RegionNote::Fault(text) => {
            *faults += 1;
            says.push(format!("<fault {text}>"));
        }
        RegionNote::Killed { message } => {
            *killed += 1;
            says.push(format!("<killed {message}>"));
        }
        RegionNote::Ran(_) => {}
    }
}

/// Starts `source` on `frame` as the item `item` and returns every say the
/// script made, with the region's faults and kills counted beside them.
///
/// The start answers when the run finished, so the last of the script's notes
/// can still be in flight: the count is waited for and then a window that must
/// add nothing is taken beside it, which is what makes the exact count a
/// comparison and not a race. The deadline is generous because the machine this
/// runs on carries a dozen other lanes.
async fn run(
    frame: &TerrainFrame,
    item: u128,
    source: &[u8],
    expected: usize,
) -> (Vec<String>, usize, usize) {
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(item),
                part_id: Uuid::from_u128(PRIM),
                asset_id: Uuid::nil(),
            },
            source,
            true,
            sink,
            EngineLayout::new(ENGINE),
        )
        .expect("the region start was accepted")
        .wait()
        .await
        .expect("the region start answered");
    match started {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            says_truncated,
            ..
        } => {
            assert!(
                ran_state_entry,
                "state_entry did not run, so none of the four calls was made"
            );
            assert!(
                finished,
                "the region start did not finish, so the script stopped before its last call"
            );
            assert!(
                !says_truncated,
                "one request's {} says reached the start's {START_SAYS}-say bound, which drops the \
                 rest; the run has to be split further",
                expected
            );
        }
        other => panic!("the run did not start: {other:?}"),
    }

    let mut says: Vec<String> = Vec::new();
    let mut faults = 0;
    let mut killed = 0;
    let deadline = Instant::now() + Duration::from_secs(30);
    while says.len() < expected && Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(note) => collect(&mut says, &mut faults, &mut killed, note),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let window = Instant::now() + Duration::from_millis(300);
    while Instant::now() < window {
        if let Ok(note) = rx.recv_timeout(Duration::from_millis(20)) {
            collect(&mut says, &mut faults, &mut killed, note);
        }
    }
    (says, faults, killed)
}

/// The sixteen recorded requests, answered by a real region: every say the
/// recording carries and every field of its stored readout.
#[tokio::test]
async fn the_sixteen_recorded_requests_are_answered_exactly_as_the_pin_answered_them() {
    let recording = recording();
    assert_eq!(
        sha256_hex(RECORDING.as_bytes()),
        DIGEST.trim(),
        "the recording changed under its own digest"
    );
    assert_eq!(
        sha256_hex(RECORDED_SCRIPT.as_bytes()),
        recording.script,
        "the script beside the recording is not the one the recording names"
    );
    assert_eq!(
        recording.pin, PIN,
        "the recording was made at another revision"
    );
    assert_eq!(recording.engine, ENGINE, "the recording ran another engine");
    assert_eq!(
        recording.section, "respond",
        "the recording carries another section"
    );
    assert_eq!(
        recording.queue, "0",
        "the pin's run ended with events queued"
    );
    assert_eq!(
        recording.runstate, "Waiting",
        "the pin's run did not end waiting"
    );
    assert_eq!(
        recording.cases.len(),
        16,
        "the recording carries another case count"
    );
    assert!(
        recording.granted.is_some(),
        "the recording carries no grant say, so its code was never read back"
    );

    // The status read's own witness, stated against the recording so a later
    // edit cannot make it vacuous: one case answers 501 as its **first**
    // answer, so the code comparison below reddens on a handler that answers
    // every request with a constant 200, and on one that lets a later answer
    // overwrite the first (the pin ignores both, UrlModule.cs 403).
    let answered = recording
        .cases
        .iter()
        .find(|case| case.body == "first")
        .expect("the recording carries no case whose first answer is not 200");
    assert_ne!(
        answered.code, 200,
        "the recording's `first` case stores 200, so no recorded request witnesses \
         the status the script answered with"
    );

    // The object's owner is the recording's own, seated with the address the
    // recording names. That pair is what the pin's owner test reads, and the two
    // HTML cases turn on it: `text/html` from `203.0.113.7` and `text/plain`
    // from `203.0.113.8`, for one `llSetContentType(id, 1)`.
    let owner = recording.owner;
    let frame = region(owner, recording.cases.len()).await;
    seat(&frame, owner).await;
    frame
        .set_viewer_address(
            owner,
            format!("{}:50600", recording.viewer)
                .parse()
                .expect("the recording's viewer address parses"),
        )
        .expect("the viewer address was accepted");

    let source = RegionUrlSource::new(Arc::new(Mutex::new(
        UrlModule::new(url_config()).expect("the module the recording describes builds"),
    )));
    let module = source.module();
    frame
        .set_url_source(Arc::new(source))
        .expect("the source was accepted")
        .wait()
        .await
        .expect("the install answered");

    // The grant the recording's script made before its first request. The test
    // draws it, so it can inject the requests before the script starts.
    let granted = module
        .lock()
        .expect("the module's own lock")
        .request_url(UrlAsk {
            code: CODE,
            item: Uuid::from_u128(ITEM),
            host: Uuid::from_u128(PRIM),
            group: Uuid::from_u128(PRIM),
            scene: true,
            xss: AllowXss::Absent,
        });
    match granted {
        UrlOutcome::Granted(granted) => assert_eq!(
            granted.event_url,
            format!("http://localhost:{HTTP_PORT}/lslhttp/{CODE}/"),
            "the grant built another URL than the recording's shape"
        ),
        other => panic!("the grant was refused: {other:?}"),
    }

    // The sixteen requests, injected the way the listener will inject them and
    // in the recording's order. Each is refused unless the URL above is the one
    // it was drawn against, so a wrong code reddens here and not in a say.
    let mut stored = Vec::with_capacity(recording.cases.len());
    for case in &recording.cases {
        let body = &case.body;
        let answer = module
            .lock()
            .expect("the module's own lock")
            .inbound(inbound_of(case))
            .unwrap_or_else(|error| panic!("the recorded request {body:?} hit a bound: {error:?}"));
        match answer {
            InboundOutcome::Accepted(request) => {
                assert_eq!(
                    request.headers.len(),
                    case.headers,
                    "the module stored {} headers for request {body:?}, the pin stored {}",
                    request.headers.len(),
                    case.headers
                );
                assert_eq!(request.ip, case.ip, "x-remote-ip of request {body:?}");
                assert_eq!(
                    request.path_info, case.path,
                    "x-path-info of request {body:?}"
                );
                assert_eq!(
                    header_of(&request, "x-query-string"),
                    case.stored_query,
                    "x-query-string of request {body:?}"
                );
                assert_eq!(
                    normalize(&request.script_url),
                    case.url,
                    "x-script-url of request {body:?}"
                );
                stored.push(request);
            }
            InboundOutcome::Status(status) => panic!(
                "the module refused the recorded request {body:?} with status {}",
                status.code
            ),
        }
    }

    let cases = &recording.cases;
    let mut faults = 0;
    let mut killed = 0;
    for (index, case) in cases.iter().enumerate() {
        let text = script(case);
        let expected = case.says.len();
        let (says, case_faults, case_killed) =
            run(&frame, case_item(index), text.as_bytes(), expected).await;
        faults += case_faults;
        killed += case_killed;
        assert_eq!(
            says.len(),
            expected,
            "request {} ({}) said {} lines, not the {expected} the recording carries",
            index + 1,
            case.body,
            says.len()
        );
        for (position, (want, got)) in case
            .says
            .iter()
            .map(|say| normalize(say))
            .zip(says.iter().map(|say| normalize(say)))
            .enumerate()
        {
            assert_eq!(
                got,
                want,
                "request {} ({}) say {position} of {expected} is not the recorded one",
                index + 1,
                case.body
            );
        }
    }
    assert_eq!(faults, 0, "the region raised a fault during the run");
    assert_eq!(killed, 0, "the region killed a script during the run");

    // The module's own readout of what each request ended holding, against the
    // readout the pin's module made of the same request. A `Ready` at all is the
    // recording's `done`, and its three fields are the pin's `type`, `code` and
    // `body`.
    for (case, request) in cases.iter().zip(stored.iter()) {
        let poll = module
            .lock()
            .expect("the module's own lock")
            .get_events(request.request, NOW, None)
            .expect("the poll is inside every bound");
        let Poll::Ready(ready) = poll else {
            panic!(
                "the module holds no answered request for {:?}, though the recording reads done {}",
                case.body, case.done
            );
        };
        assert!(
            case.done,
            "the recording reads {:?} as unanswered",
            case.body
        );
        assert_eq!(
            ready.content_type, case.kind,
            "content type of request {:?}",
            case.body
        );
        assert_eq!(
            ready.code, case.code,
            "response code of request {:?}",
            case.body
        );
        assert_eq!(
            ready.body, case.answer,
            "response body of request {:?}",
            case.body
        );
    }
}

/// The same four calls on a region the region installed no URL source on: they
/// answer the pin's missing-module returns and the script runs on past all of
/// them. The recording cannot show this arm, because every request in it arrives
/// at a module that is on.
#[tokio::test]
async fn a_region_with_no_url_source_lets_the_four_calls_pass_and_the_script_run_on() {
    let frame = region(Uuid::from_u128(SEAT), 1).await;
    let id = "84400000-0000-4000-8000-000000000001";
    let source = format!(
        "default {{\n    state_entry() {{\n        \
         llSay(0, \"ua [\" + llGetHTTPHeader(\"{id}\", \"user-agent\") + \"]\");\n        \
         llSetContentType(\"{id}\", 1);\n        \
         osSetContentType(\"{id}\", \"{PROBE_MIME}\");\n        \
         llHTTPResponse(\"{id}\", 200, \"body\");\n        \
         llSetContentType(NULL_KEY, 5);\n        \
         llHTTPResponse(NULL_KEY, 200, \"bad\");\n        \
         llSay(0, \"answered\");\n    }}\n}}\n"
    );
    let (says, faults, killed) = run(&frame, ITEM, source.as_bytes(), 2).await;
    assert_eq!(faults, 0, "a call with no module raised a fault");
    assert_eq!(killed, 0, "a call with no module stopped the script");
    assert_eq!(
        says,
        vec!["ua []".to_owned(), "answered".to_owned()],
        "a region with no URL source did not answer the pin's missing-module returns"
    );
}

/// What the frame holds for the part's owner, named by the guard of the pin's
/// `IsFromOwnersViewerInRegion` the row takes away (LSLSystemAPI.cs
/// 15376-15391).
enum Owner {
    /// `World.GetScenePresence(m_host.ParentGroup.OwnerID)` answers null.
    Absent,
    /// `agent.IsChildAgent`: a presence the arrival never made a root, carrying
    /// the address its circuit published, so this guard alone stands between it
    /// and the store.
    Child,
    /// `agent.ControllingClient?.RemoteEndPoint?.Address?.ToString()` is empty:
    /// a root whose circuit published no address.
    NoAddress,
    /// The recording's passing case: a root with the address the request comes
    /// from.
    Viewer,
}

/// The content type one `llSetContentType(id, 1)` leaves stored on a frame
/// whose owner is seated `owner` and whose one request carries `ua`, arriving
/// from `address`'s own host.
///
/// Everything past the seating is the recording's passing case run again: the
/// source installed over the region's module, the grant drawn, one request
/// injected under this run's own id, the script started and the module's
/// readout taken off it. The script answers as well as stores, because the
/// readout is what `Poll::Ready` carries and a request the script never answered
/// is not ready.
async fn stored_content_type(
    owner: Owner,
    ua: &str,
    agent: Uuid,
    address: std::net::SocketAddr,
) -> String {
    let frame = region(agent, 1).await;
    match owner {
        Owner::Absent => {}
        Owner::Child => {
            login(&frame, agent).await;
            frame
                .set_viewer_address(agent, address)
                .expect("the viewer address was accepted");
        }
        Owner::NoAddress => {
            login(&frame, agent).await;
            arrive(&frame, agent).await;
        }
        Owner::Viewer => {
            seat(&frame, agent).await;
            frame
                .set_viewer_address(agent, address)
                .expect("the viewer address was accepted");
        }
    }

    let source = RegionUrlSource::new(Arc::new(Mutex::new(
        UrlModule::new(url_config()).expect("the module a row installs builds"),
    )));
    let module = source.module();
    frame
        .set_url_source(Arc::new(source))
        .expect("the source was accepted")
        .wait()
        .await
        .expect("the install answered");

    let id = Uuid::from_u128(REFUSAL_REQUEST);
    match module
        .lock()
        .expect("the module's own lock")
        .request_url(UrlAsk {
            code: CODE,
            item: Uuid::from_u128(ITEM),
            host: Uuid::from_u128(PRIM),
            group: Uuid::from_u128(PRIM),
            scene: true,
            xss: AllowXss::Absent,
        }) {
        UrlOutcome::Granted(granted) => assert_eq!(
            granted.event_url,
            format!("http://localhost:{HTTP_PORT}/lslhttp/{CODE}/"),
            "the grant built another URL than the recording's shape"
        ),
        other => panic!("the grant was refused: {other:?}"),
    }

    match module
        .lock()
        .expect("the module's own lock")
        .inbound(Inbound {
            url: format!("http://localhost:{HTTP_PORT}/lslhttp/{CODE}/probe"),
            method: "GET".to_owned(),
            remote: address.ip().to_string(),
            headers: vec![("user-agent".to_owned(), ua.to_owned())],
            body: b"probe".to_vec(),
            request: id,
            tick: TICK,
            length_fault: false,
        })
        .unwrap_or_else(|error| panic!("the row's request hit a bound: {error:?}"))
    {
        InboundOutcome::Accepted(stored) => assert_eq!(
            header_of(&stored, "user-agent"),
            ua,
            "the module stored another user agent for the row's request"
        ),
        InboundOutcome::Status(status) => panic!(
            "the module refused the row's request with status {}",
            status.code
        ),
    }

    let key = quoted_key(id);
    let script = format!(
        "default {{\n    state_entry() {{\n        \
         llSetContentType({key}, 1);\n        \
         llHTTPResponse({key}, 200, \"body\");\n        \
         llSay(0, \"answered\");\n    }}\n}}\n"
    );
    let (says, faults, killed) = run(&frame, ITEM, script.as_bytes(), 1).await;
    assert_eq!(faults, 0, "the region raised a fault during a row");
    assert_eq!(killed, 0, "the region killed a script during a row");
    assert_eq!(
        says,
        vec!["answered".to_owned()],
        "the script did not run to the end of a row"
    );

    let poll = module
        .lock()
        .expect("the module's own lock")
        .get_events(id, NOW, None)
        .expect("the poll is inside every bound");
    let Poll::Ready(ready) = poll else {
        panic!("the module holds no answered request for a row");
    };
    assert_eq!(ready.code, 200, "a row answered another code");
    ready.content_type
}

/// The owner test's four refusals, which the recording cannot reach.
///
/// Every one of the sixteen recorded requests arrives under a user agent
/// carrying the `SecondLife` mark, to one owner presence the oracle requires to
/// be present, not a child and not deleted, whose viewer sits at the address its
/// circuit published — so a port that dropped any one of the pin's first four
/// reads would still answer all sixteen as the pin answers them. The fifth read
/// the recording does separate, and by a pair: twelve of the sixteen arrive from
/// a stranger's address, and the HTML call there stores `text/plain`; four
/// arrive from the owner's own viewer address, and the HTML call there stores
/// `text/html`. Each row below takes one of the first four guards away, sends
/// the request from the owner's own address so the fifth still passes, and asks
/// the same `llSetContentType(id, 1)` the recording's third case asks; each must
/// keep the table's default `text/plain`, because the pin stores `text/html` only
/// when the whole test passes and after it has already stored the table's answer
/// (LSLSystemAPI.cs 15371-15373 and 15376-15391). The last row is the control:
/// the same call on the same seat and the same request stores `text/html`, which
/// is the recording's own third case and the one its digest fixes.
///
/// These rows assert a ported rule against the pin's source, not against a
/// recording: the pin answers them the same way for every row, because each row
/// removes one condition of one `return false`. What they add to the run above
/// is the witness that recording cannot carry.
#[tokio::test]
async fn the_owner_viewers_four_refusals_each_keep_the_tables_default() {
    let recording = recording();
    let agent = recording.owner;
    let address: std::net::SocketAddr = format!("{}:50600", recording.viewer)
        .parse()
        .expect("the recording's viewer address parses");

    for (name, owner, ua, expected) in [
        (
            "no presence for the owner",
            Owner::Absent,
            VIEWER_AGENT,
            "text/plain",
        ),
        ("a child agent", Owner::Child, VIEWER_AGENT, "text/plain"),
        (
            "a root with no address",
            Owner::NoAddress,
            VIEWER_AGENT,
            "text/plain",
        ),
        (
            "a user agent without the mark",
            Owner::Viewer,
            NON_VIEWER_AGENT,
            "text/plain",
        ),
        (
            "the recording's passing case",
            Owner::Viewer,
            VIEWER_AGENT,
            "text/html",
        ),
    ] {
        let stored = stored_content_type(owner, ua, agent, address).await;
        assert_eq!(
            stored, expected,
            "{name}: llSetContentType(id, 1) stored {stored}, and the pin stores {expected}"
        );
    }
}
