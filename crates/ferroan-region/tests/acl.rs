#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The seven remote-admin bodies P5.77b registers against
//! `fixtures/remote-admin/acl.json`, which `tools/remote-admin-oracle` writes
//! from the pinned C# at Pin10 `7dbaf74dd6`: the estate allow list's clear, add,
//! remove and list (`XmlRpcAccessListClear` 1977-1997, `XmlRpcAccessListAdd`
//! 1999-2046, `XmlRpcAccessListRemove` 2048-2096 and `XmlRpcAccessListList`
//! 2098-2127), the estate reload (`XmlRpcEstateReload` 2129-2143), the search
//! refresh (`XmlRpcRefreshSearch` 2310-2334) and the map refresh
//! (`XmlRpcRefreshMap` 2336-2363) of `RemoteAdminPlugin.cs`, each run through
//! the pin's own `InvokeXmlRpcMethod` (215-242) over a scene the case seeds.
//!
//! Nothing here is compared against a Ferroan round trip. Every case installs
//! the recording's own seed into a frame's live estate through the door the
//! reload body reaches, serves the recording's own account answers from a stub
//! of the account service on one loopback port, drives the recorded request
//! through the real dispatch (`RemoteAdmin::handle`) and compares the reply
//! byte for byte with what the pin's serializer wrote. Then the log lines and
//! the level each was written at; then the form fields Ferroan's clients posted
//! against the calls the recording names; then the allow list the frame holds
//! against the one the pin's scene held afterwards.
//!
//! Three cases are stated and not replayed, and `SKIPPED` carries each reason.
//! [docs/found/Q698.md](../../../docs/found/Q698.md) records them and the rest
//! of what the recording carries that has no counterpart here — among them the
//! estate store's own write, which this file does not compare: Ferroan admits it
//! to Q723's writer off the frame thread, and the recording's
//! `StoreEstateSettings` line is that row's arrival and not this dispatch's
//! answer.
//!
//! The recording's estate id for a reload is the oracle stub's own canned value
//! and is not reproduced: SQLite's create path assigns the id and
//! `write_estate` only updates. The row this file seeds carries the recording's
//! name and allow list and the id the store gave it, and what is compared is
//! the projection the reload installs — the name and the list the fixture
//! witnesses, and the whole model against that row's projection, which is a
//! claim about this build and not about the recording.
//!
//! Regenerate with `cargo xtask remote-admin generate`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use ferroan_db::{Backend, Pool};
use ferroan_region::config::RemoteAdminSettings;
use ferroan_region::create_region::{CreateContext, SceneRegistry};
use ferroan_region::grid::{GridClient, GridUserClient};
use ferroan_region::map_upload::MapImageService;
use ferroan_region::remote_admin::{
    AccountNameCache, AdminRegion, AdminServices, RemoteAdmin, Reply, StopSlot,
};
use ferroan_scene::{EstateInfo, StoredEstate, TerrainFrame};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

/// The pin every fixture in this directory is recorded at.
const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The password every recorded case posts.
const PASSWORD: &str = "s3cret-pass";

/// `admin_estate_reload`, the one body that reads the estate store.
const RELOAD: &str = "admin_estate_reload";

/// The account service the oracle's stub answers, as the recording names it.
const STUBBED: &str = "AclAccountService";

/// The account service the recording names for the cases whose connector does
/// not answer: the pin's own `UserAccountServicesConnector` at an empty server
/// URI.
const SILENT: &str = "UserAccountServicesConnector with an empty server URI";

/// A reply with no `result` map, which the connector reads as a null account.
const MISS: &str = "<ServerResponse/>";

/// The grid-user URI. No case here posts to it — each of the seven bodies
/// reaches the account service or the estate store and nothing else — so the
/// client is built and never used, at the address this crate's other worlds
/// give a registry nothing binds.
const IDLE: &str = "http://127.0.0.1:9";

/// The configuration that turns the map image module on: the `[Modules]` gate
/// naming it, the section the module reads, a service object and a URI, and no
/// `RefreshTime`, which leaves the timer off with the module loaded.
///
/// No worker is started for it, so the request the body makes is a permit on a
/// notify nobody waits on and nothing is posted. That is the half of
/// `UploadMapTile` (2351-2354) this file can witness — the module is there —
/// and the half it cannot is the upload itself, which the recording carries as
/// `map_calls`, the oracle's own proxy for it.
const MAP_CONFIG: &str = "[Modules]\nMapImageService = MapImageServiceModule\n\
     [MapImageService]\nLocalServiceModule = MapImageService\n\
     MapImageServerURI = http://127.0.0.1:9\n";

/// The cases this file states and does not replay, each with the reason the
/// recording's own witness gives. A skip is a divergence and not a gap.
const SKIPPED: &[(usize, &str)] = &[
    (
        16,
        "the pin's estate service throws on the store, so the catch at 232-239 \
         answers `error` and `success` false over a list it already changed; \
         Ferroan hands the write to Q723's writer and answers `added`, so the \
         two replies cannot meet",
    ),
    (
        26,
        "the same throw on the remove, and the same answer: `removed` with \
         `success` true where the pin answers `error`",
    ),
    (
        38,
        "the pin's scene holds a search module and the body answers true; this \
         build has none, Phase 6 owning it, and answers false — which is what \
         case 37 records of a scene holding none",
    ),
];

fn fixture() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/remote-admin/acl.json"
    );
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {path}: {error}"));
    let value: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("parse {path}: {error}"));
    // Every file the oracle writes carries the pin it was recorded at, so a
    // fixture left behind by an older pin cannot stand in for the current one.
    assert_eq!(
        value["revision"].as_str(),
        Some(PIN10),
        "{path} is recorded at Pin10"
    );
    value
}

fn settings(password: &str) -> RemoteAdminSettings {
    RemoteAdminSettings {
        enabled: true,
        port: 0,
        bind_ip_address: String::new(),
        access_password: password.to_owned(),
        access_ip_addresses: Vec::new(),
        enabled_methods: "all".to_owned(),
        region_limit: None,
        create_region_enable_voice: None,
        create_region_public: None,
        region_file_template: None,
    }
}

fn hex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "an even number of hex digits");
    (0..text.len() / 2)
        .map(|index| u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).expect("a hex pair"))
        .collect()
}

/// The lines the fmt subscriber writes, appended under a lock.
#[derive(Clone)]
struct CapturedLines(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for CapturedLines {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
    type Writer = CapturedLines;

    fn make_writer(&'a self) -> CapturedLines {
        self.clone()
    }
}

/// One log line as both sides of the comparison hold it: the level beside the
/// message, the message without the `[RADMIN]: ` prefix the port strips.
type LogLine = (String, String);

/// The messages the captured run logged at the remote-admin target, each with
/// the level beside it. The fmt line's prefix ends at the target and the
/// message is the pin's text without the `[RADMIN]: ` prefix the port strips;
/// the level is the last field before that target, which is where the
/// subscriber writes it whether or not it writes a timer.
fn captured_lines(lines: &[u8]) -> Vec<LogLine> {
    String::from_utf8_lossy(lines)
        .lines()
        .filter_map(|line| {
            let (head, message) = line.split_once("ferroan::remote-admin: ")?;
            let level = head.split_whitespace().next_back()?;
            // A target-spelling or format move would otherwise compare an empty
            // level against a recorded one and read as a mismatch in the wrong
            // direction, so the shape is asserted here instead.
            assert!(
                matches!(level, "INFO" | "ERROR" | "WARN" | "DEBUG"),
                "the captured line carries no level before the target: {line:?}"
            );
            Some((level.to_owned(), message.to_owned()))
        })
        .collect()
}

/// The recording's level name as the fmt subscriber writes it. The recording
/// carries a level of its own because the pin's logger does, and the port
/// answers a level of its own too, so a line logged at the wrong level is a
/// failure and not a tie.
fn pin_level(level: &str) -> String {
    match level {
        "Information" => "INFO".to_owned(),
        "Error" => "ERROR".to_owned(),
        "Debug" => "DEBUG".to_owned(),
        other => panic!("the recording carries a level this port does not write: {other:?}"),
    }
}

/// The fixture's own ids, read as a list of uuids.
fn uuids(value: &Value, label: &str) -> Vec<Uuid> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("{label}: a list of ids"))
        .iter()
        .map(|id| {
            let text = id.as_str().unwrap_or_else(|| panic!("{label}: an id"));
            Uuid::parse_str(text).unwrap_or_else(|error| panic!("{label}: the id {text}: {error}"))
        })
        .collect()
}

/// One request the stub received: its first line, which carries the path, and
/// its decoded form fields. The recording's `service_calls` are the pin's own
/// account of what its body asked the account service *for*; this is the other
/// half of that comparison — what Ferroan's clients actually posted. A stub
/// that answered from the path alone would serve the seeded answer to a body
/// that posted the wrong name, the wrong id or the wrong scope and would still
/// answer the recorded reply.
#[derive(Clone, Debug)]
struct Posted {
    path: String,
    fields: Vec<(String, String)>,
}

/// `application/x-www-form-urlencoded`: `+` for a space and `%XX` per octet.
/// The values the account service carries are names, uuids and a method name,
/// none of which needs an escape, so a decoder that decoded nothing would
/// compare equal on every recorded case; it decodes anyway, because the field
/// it reads is the one a caller's own text reaches.
fn decode_form(body: &str) -> Vec<(String, String)> {
    body.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (unquote(name), unquote(value))
        })
        .collect()
}

fn unquote(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'+' {
            out.push(b' ');
            index += 1;
        } else if byte == b'%' && index + 2 < bytes.len() {
            match u8::from_str_radix(&text[index + 1..index + 3], 16) {
                Ok(decoded) => {
                    out.push(decoded);
                    index += 3;
                }
                // Not an escape after all: the three bytes stand as written.
                Err(_) => {
                    out.extend_from_slice(&bytes[index..index + 3]);
                    index += 3;
                }
            }
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// One posted field's value, or the empty text when the body carried no such
/// field — which the assertions below name as a failure and not a pass.
fn field<'a>(posted: &'a Posted, name: &str) -> &'a str {
    posted
        .fields
        .iter()
        .find(|(key, _)| key == name)
        .map_or("", |(_, value)| value)
}

/// Whether the body carried the field at all, which is what tells the two
/// lookups apart: `getaccount` by name posts `FirstName` and `LastName`, and
/// `getaccount` by id posts `UserID`.
fn carries(posted: &Posted, name: &str) -> bool {
    posted.fields.iter().any(|(key, _)| key == name)
}

/// The request's first line and its body. The body is read to its declared
/// length before the stub answers: a reply written while the client is still
/// posting would surface as a broken pipe on the client and read as a transport
/// failure the case did not ask for. A request carrying no `Content-Length`
/// contributes an empty body, which no recorded case posts.
async fn read_request(socket: &mut tokio::net::TcpStream) -> Option<(String, Vec<u8>)> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let read = socket.read(&mut chunk).await.ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
        let Some(relative) = buffer.windows(4).position(|window| window == b"\r\n\r\n") else {
            continue;
        };
        let head_end = relative + 4;
        let head = String::from_utf8_lossy(&buffer[..head_end]);
        let mut declared = None;
        for line in head.lines() {
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                declared = value.trim().parse::<usize>().ok();
            }
        }
        let declared = declared.unwrap_or(0);
        if buffer.len() >= head_end + declared {
            let first_line = head.lines().next().unwrap_or_default().to_owned();
            return Some((first_line, buffer[head_end..head_end + declared].to_vec()));
        }
    }
}

/// What the stub answers one post with.
enum Hit {
    /// The by-name lookup: the account's principal id.
    Principal(Uuid),
    /// The by-id lookup: the account's two names.
    Names(String, String),
    /// No row, which the connector reads as a null account and the bodies skip.
    Miss,
}

fn account_body(hit: &Hit) -> String {
    match hit {
        Hit::Principal(id) => format!(
            "<ServerResponse><result type=\"List\">\
             <PrincipalID>{id}</PrincipalID>\
             </result></ServerResponse>"
        ),
        Hit::Names(first, last) => format!(
            "<ServerResponse><result type=\"List\">\
             <FirstName>{first}</FirstName><LastName>{last}</LastName>\
             </result></ServerResponse>"
        ),
        Hit::Miss => MISS.to_owned(),
    }
}

/// The stub's answers, keyed the way the two lookups reach it and read out of
/// the recording's two witnesses: the calls it names, and the names the pin's
/// own reply carries for the ids the list method looked up. The by-id call
/// witness carries no name — `GetUserAccount id=<uuid> -> found` is all it
/// says — so the reply is the only place the stub can read one from, and the
/// reply is also what the case then compares against.
struct Answers {
    by_name: BTreeMap<(String, String), Uuid>,
    by_id: BTreeMap<String, (String, String)>,
}

fn answers(case: &Value, scope: Uuid, label: &str) -> Answers {
    let held = names_in_reply(case, label);
    let mut by_name = BTreeMap::new();
    let mut by_id = BTreeMap::new();
    for line in case["service_calls"].as_array().expect("the service calls") {
        let line = line.as_str().expect("a service call line");
        let (call, outcome) = line
            .rsplit_once(" -> ")
            .unwrap_or_else(|| panic!("{label}: the recorded call carries no outcome: {line:?}"));
        if let Some(rest) = call.strip_prefix("GetUserAccount name=") {
            let (names, recorded_scope) = split_scope(rest, line, label);
            assert_eq!(recorded_scope, scope.to_string(), "{label}: {line:?}");
            let (first, last) = two_words(names, line, label);
            if outcome != "missing" {
                let principal = outcome.strip_prefix("found principal ").unwrap_or_else(|| {
                    panic!("{label}: an outcome this file does not read: {outcome:?}")
                });
                let id = Uuid::parse_str(principal).unwrap_or_else(|error| {
                    panic!("{label}: the recorded principal {principal}: {error}")
                });
                by_name.insert((first.to_owned(), last.to_owned()), id);
            }
        } else if let Some(rest) = call.strip_prefix("GetUserAccount id=") {
            let (id, recorded_scope) = split_scope(rest, line, label);
            assert_eq!(recorded_scope, scope.to_string(), "{label}: {line:?}");
            if outcome == "found" {
                let (first, last) = held.get(id).unwrap_or_else(|| {
                    panic!("{label}: the recording looked up an id its reply carries no name for: {line:?}")
                });
                by_id.insert(id.to_owned(), (first.clone(), last.clone()));
            }
        } else {
            panic!("{label}: a service call line this file does not read: {line:?}");
        }
    }
    Answers { by_name, by_id }
}

/// The text before the scope a recorded call carries, and the scope itself.
fn split_scope<'a>(rest: &'a str, line: &str, label: &str) -> (&'a str, &'a str) {
    rest.rsplit_once(" scope=").unwrap_or_else(|| {
        panic!("{label}: the recorded call is not followed by a scope: {line:?}")
    })
}

/// A recorded name as its two halves. A name that grew past two words would
/// otherwise be read as a first name and a last name carrying the rest, and the
/// stub would then answer the same wrong pair; redden instead.
fn two_words<'a>(names: &'a str, line: &str, label: &str) -> (&'a str, &'a str) {
    let (first, last) = names
        .split_once(' ')
        .unwrap_or_else(|| panic!("{label}: the recorded name is not two words: {line:?}"));
    assert!(
        !last.contains(' '),
        "{label}: the recorded name is not two words: {line:?}"
    );
    (first, last)
}

/// The names an `admin_acl_list` reply carries, keyed by the id each member is
/// named by. A case that is not a list carries no such member and reads none.
fn names_in_reply(case: &Value, label: &str) -> BTreeMap<String, (String, String)> {
    let mut held = BTreeMap::new();
    for member in case["reply_members"].as_array().expect("the reply members") {
        if member["name"].as_str() != Some("users") {
            continue;
        }
        for row in member["value"]
            .as_array()
            .unwrap_or_else(|| panic!("{label}: the users member"))
        {
            let id = row["name"]
                .as_str()
                .unwrap_or_else(|| panic!("{label}: a member's name"))
                .to_owned();
            let text = row["value"]
                .as_str()
                .unwrap_or_else(|| panic!("{label}: a member's value"))
                .to_owned();
            let (first, last) = text
                .split_once(' ')
                .unwrap_or_else(|| panic!("{label}: the reply's name is not two words: {text:?}"));
            held.insert(id, (first.to_owned(), last.to_owned()));
        }
    }
    held
}

/// The account service on one loopback port, answering from the tables the
/// recording's own witnesses give and recording every request it took. One
/// connection per request, closed after the reply, which is what the pin's
/// `SynchronousRestFormsRequester` makes of them.
async fn serve_accounts(
    answers: Answers,
) -> (String, tokio::task::JoinHandle<()>, Arc<Mutex<Vec<Posted>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port");
    let base = format!(
        "http://{}",
        listener.local_addr().expect("the bound address")
    );
    let answers = Arc::new(answers);
    let posted: Arc<Mutex<Vec<Posted>>> = Arc::new(Mutex::new(Vec::new()));
    let serving_posted = Arc::clone(&posted);
    let serving_answers = Arc::clone(&answers);
    let serving = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let answers = Arc::clone(&serving_answers);
            let recorded = Arc::clone(&serving_posted);
            tokio::spawn(async move {
                let Some((first_line, body)) = read_request(&mut socket).await else {
                    return;
                };
                let fields = decode_form(&String::from_utf8_lossy(&body));
                let value = |name: &str| {
                    fields
                        .iter()
                        .find(|(key, _)| key == name)
                        .map_or("", |(_, value)| value.as_str())
                        .to_owned()
                };
                let hit = if !value("UserID").is_empty() {
                    match answers.by_id.get(&value("UserID")) {
                        Some((first, last)) => Hit::Names(first.clone(), last.clone()),
                        None => Hit::Miss,
                    }
                } else {
                    let key = (value("FirstName"), value("LastName"));
                    match answers.by_name.get(&key) {
                        Some(id) => Hit::Principal(*id),
                        None => Hit::Miss,
                    }
                };
                let request = Posted {
                    path: first_line.split(' ').nth(1).unwrap_or_default().to_owned(),
                    fields,
                };
                // Recorded before the reply is written, so a request the case
                // got an answer to is in the list by the time the caller has
                // that answer.
                recorded
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(request);
                let reply = account_body(&hit);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(reply.as_bytes()).await;
                let _ = socket.flush().await;
            });
        }
    });
    (base, serving, posted)
}

/// The estate the recording's scene held before the call, built the same way
/// whether it is installed into the frame or compared against after a reload
/// that changed nothing.
fn seeded_estate(scene: &Value, label: &str) -> EstateInfo {
    EstateInfo {
        estate_id: scene["estate_id"]
            .as_u64()
            .unwrap_or_else(|| panic!("{label}: an estate id")) as u32,
        estate_name: scene["estate_name"]
            .as_str()
            .unwrap_or_else(|| panic!("{label}: an estate name"))
            .to_owned(),
        allowed: uuids(&scene["seeded"], label),
        ..Default::default()
    }
}

/// One case's world: the frame holding the recording's seed, the listener that
/// answers the request, the stub's record of what was posted to it, the stub's
/// own task, and — for a reload — the estate the reload should have installed,
/// the row behind it and the folder that row lives in.
struct Case {
    frame: Arc<TerrainFrame>,
    admin: RemoteAdmin,
    posted: Arc<Mutex<Vec<Posted>>>,
    serving: Option<tokio::task::JoinHandle<()>>,
    /// The estate a reload installs, or the estate one that changed nothing
    /// leaves. `None` for the six bodies that touch no estate.
    expected: Option<EstateInfo>,
    /// The row the seeded store holds, so the estate comparison can name the id
    /// the store assigned and not the recording's canned one.
    stored: Option<StoredEstate>,
    /// Declared after `admin`, which holds the pool the context carries, so the
    /// folder is removed once that handle is gone: a `TempDir` retries removal
    /// for a bounded wait and warns rather than panics when a handle is still
    /// open.
    store: Option<ferroan_testkit::TempDir>,
}

/// A store of the migrated fixture, the way this crate's estate walk test takes
/// one, so the seed carries none of the fixture's NOT NULL columns by hand and
/// a schema change reddens the store and not this test.
async fn store_copy(label: &str) -> (ferroan_testkit::TempDir, Pool) {
    let dir = ferroan_testkit::TempDir::new("ferroan-q698-reload");
    let path = dir.path().join("EstateStore.db");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/db/sqlite/EstateStore.db"),
        &path,
    )
    .unwrap_or_else(|error| panic!("{label}: the fixture store: {error}"));
    let pool = Pool::open(
        Backend::Sqlite,
        &format!("Data Source={};Version=3;", path.display()),
        &["EstateStore"],
    )
    .await
    .unwrap_or_else(|error| panic!("{label}: the estate store: {error:?}"));
    (dir, pool)
}

/// Which store a reload case reads, out of the recording's own read witness.
///
/// The pin's scene walk reloads every loaded scene and a region process hosts
/// one, so a case that reloaded two scenes carries a read for the second here
/// too. This world hosts one, so the reads naming another region have no
/// counterpart and are not compared; a read naming *this* region more than once
/// has no explanation and fails below.
async fn reload_store(
    case: &Value,
    region_id: Uuid,
    label: &str,
) -> (
    Option<ferroan_testkit::TempDir>,
    Option<Pool>,
    Option<StoredEstate>,
) {
    let reads: Vec<&str> = case["estate_service_calls"]
        .as_array()
        .expect("the estate service calls")
        .iter()
        .filter_map(Value::as_str)
        .filter(|line| line.starts_with("LoadEstateSettings region="))
        .collect();
    let mut ours: Vec<&str> = Vec::new();
    for read in &reads {
        let rest = read
            .strip_prefix("LoadEstateSettings region=")
            .unwrap_or_else(|| panic!("{label}: the recorded read: {read:?}"));
        let (region, tail) = rest.split_once(" create=").unwrap_or_else(|| {
            panic!("{label}: the recorded read carries no create flag: {read:?}")
        });
        // The recording carries the flag and the answer as one field,
        // `create=False -> id=431 name=Reloaded`, so the flag is read off the
        // front and the answer off the arrow.
        let (flag, answer) = tail
            .split_once(" -> ")
            .unwrap_or_else(|| panic!("{label}: the recorded read carries no answer: {read:?}"));
        assert_eq!(
            flag, "False",
            "{label}: the pin's reload passes false as the create flag: {read:?}"
        );
        if region == region_id.to_string() {
            ours.push(answer);
        }
    }
    // No read at all, or exactly one: the pin's walk reloads each loaded scene
    // once, and this world hosts one.
    assert!(
        ours.len() <= 1,
        "{label}: the recording reloaded this region more than once: {reads:?}"
    );
    match ours.first().copied() {
        // No read at all is the case whose application holds no estate service:
        // the body's read inside the loop has no guard for a null one.
        None => (None, None, None),
        // `-> id=0 name=My Estate` is the stub's answer for a region it holds no
        // row for, and Ferroan's store answers none for the same region.
        Some(answer) if answer.starts_with("id=0 ") => {
            let (dir, pool) = store_copy(label).await;
            // The precondition the case rests on, read before the request runs:
            // the fixture's own map holding no row for this region is the
            // difference between this store and a seeded one, and a fixture that
            // grew one would turn the case into the seeded case without
            // reddening anything.
            assert!(
                ferroan_scene::load_estate(&pool, region_id)
                    .await
                    .unwrap_or_else(|error| panic!("{label}: {error:?}"))
                    .is_none(),
                "{label}: the fixture's map already holds a row for the region"
            );
            (Some(dir), Some(pool), None)
        }
        Some(answer) => {
            let name = answer
                .split_once(" name=")
                .unwrap_or_else(|| panic!("{label}: the recorded read carries no name: {answer:?}"))
                .1;
            let allowed = uuids(&case["scenes"][0]["access"], label);
            let (dir, pool) = store_copy(label).await;
            // The store's own creation path makes the settings row, the way the
            // pin's `DoCreate` does, and SQLite's `write_estate` only updates —
            // so the row carries the name and the allow list the recording's
            // read answers and the id the store assigned.
            let made = ferroan_scene::create_new_estate(&pool)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error:?}"));
            let mut stored = ferroan_scene::default_stored(made.estate_id);
            stored.name = name.to_owned();
            stored.users = allowed;
            ferroan_scene::write_estate(&pool, &stored)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error:?}"));
            ferroan_scene::link_region(&pool, region_id, stored.estate_id)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error:?}"));
            (Some(dir), Some(pool), Some(stored))
        }
    }
}

fn services(scope: Uuid, accounts_uri: String, map_image: MapImageService) -> AdminServices {
    AdminServices {
        accounts_uri,
        scope_id: scope,
        grid_user: GridUserClient::new(IDLE),
        auth: None,
        map_image,
        // The grid, inventory and region P5.76a3 (Q694c) adds. None of the seven
        // P5.77b bodies reads them — `create_user.rs` is the only reader of all
        // three — so this construction carries the idle client, no inventory
        // service and the nil region and moves no recorded reply.
        grid: GridClient::from_base(IDLE),
        inventory: None,
        region_id: Uuid::nil(),
        // The handle `admin_update_user` compares a requested position against
        // when it decides the destination is this region's own (Q694d FIX 1). No
        // other remote-admin body reads it, and no body this file drives writes a
        // home, so the nil region above pairs with a zero handle.
        region_handle: 0,
        // The name-keyed account cache the configured connector carries across
        // requests (Q694d). None of the seven bodies this file drives reads a by-name
        // account row through it, so the cache is carried here unread.
        accounts_cache: Arc::new(AccountNameCache::new()),
    }
}

/// One case's world, built from the recording's own witnesses.
async fn world(case: &Value, scope: Uuid, region_id: Uuid, region_name: &str) -> Case {
    let label = case["label"].as_str().expect("a label");
    let scene = &case["scenes"][0];
    let frame = Arc::new(
        TerrainFrame::start_without_map().unwrap_or_else(|error| panic!("{label}: {error}")),
    );
    // The estate the pin's scene held before the call, installed through the
    // same door the reload body reaches. `None` is the write base: the
    // recording's own store calls carry an estate id of 0, which the store
    // refuses, and Q723's admission admits nothing for a region it holds no row
    // for — which is why this file compares no store write and says so.
    let seed = seeded_estate(scene, label);
    frame
        .swap_estate(seed.clone(), None)
        .expect("the seed's door")
        .wait()
        .await
        .expect("the seed");

    let account_service = case["account_service"]
        .as_str()
        .unwrap_or_else(|| panic!("{label}: the account service the recording names"));
    let map_image = if case["map_calls"]
        .as_array()
        .is_some_and(|calls| !calls.is_empty())
    {
        MapImageService::from_config(
            &ferroan_config::Config::parse(MAP_CONFIG)
                .unwrap_or_else(|error| panic!("{label}: the map configuration: {error:?}")),
        )
        .unwrap_or_else(|error| panic!("{label}: {error:?}"))
    } else {
        MapImageService::off()
    };

    let mut admin =
        RemoteAdmin::new(&settings(PASSWORD)).unwrap_or_else(|error| panic!("{label}: {error:?}"));
    let mut posted = Arc::new(Mutex::new(Vec::new()));
    let mut serving = None;
    match account_service {
        // A listener built without services is a scene holding no account
        // service: the bodies' read of it is the null the pin throws on.
        "none" => {}
        SILENT => {
            // The pin's own connector at an empty server URI, whose call fails
            // and whose catch answers a null account. Ferroan's clients read the
            // same empty URI as a miss without a call, which is the same
            // observable and not the same transport: the recording's
            // `service_calls` is empty here and nothing is posted.
            admin = admin.with_services(services(scope, String::new(), map_image));
        }
        STUBBED => {
            let (base, task, recorded) = serve_accounts(answers(case, scope, label)).await;
            admin = admin.with_services(services(scope, base, map_image));
            serving = Some(task);
            posted = recorded;
        }
        other => panic!(
            "{label}: the recording names an account service this file does not serve: {other:?}"
        ),
    }

    let mut expected = None;
    let mut stored = None;
    let mut store = None;
    if case["method"].as_str() == Some(RELOAD) {
        let (dir, pool, row) = reload_store(case, region_id, label).await;
        // What the reload installs: the row's projection where the store held
        // one, a fresh estate where it held none, and the seed left alone where
        // the body threw before it swapped anything.
        expected = Some(match &row {
            Some(row) => EstateInfo::from_stored(row),
            None if pool.is_some() => EstateInfo::default(),
            None => seed,
        });
        // The context is present in every recorded reload case: case 35's is a
        // context whose estate service is null, which is the read the body has
        // no guard for, and not a listener built without one.
        admin = admin.with_create_context(Some(Arc::new(CreateContext::new(
            SceneRegistry::new(Vec::new()),
            pool,
            String::new(),
            std::path::PathBuf::new(),
            None,
            None,
            None,
            None,
        ))));
        stored = row;
        store = dir;
    }

    admin = admin.with_region(AdminRegion {
        id: region_id,
        name: region_name.to_owned(),
        frame: Some(Arc::clone(&frame)),
        stop: Arc::new(StopSlot::new()),
    });
    Case {
        frame,
        admin,
        posted,
        serving,
        expected,
        stored,
        store,
    }
}

/// Every recorded case, end to end.
#[tokio::test]
async fn the_recorded_access_list_cases_answer_what_the_pin_answers() {
    let recorded = fixture();
    let cases = recorded["cases"].as_array().expect("the cases");
    // An empty or short section would satisfy every assert below while
    // comparing nothing, so the count is asserted first.
    assert_eq!(cases.len(), 46, "the fixture carries 46 access-list cases");
    let scope: Uuid = recorded["scope_id"]
        .as_str()
        .expect("the scope")
        .parse()
        .expect("a scope uuid");
    let region_id: Uuid = recorded["region_id"]
        .as_str()
        .expect("the region id")
        .parse()
        .expect("a region id uuid");
    let region_name = recorded["region_name"]
        .as_str()
        .expect("the region name")
        .to_owned();
    let caller = "127.0.0.1".parse().expect("the recorded caller");

    let mut replayed = 0usize;
    let mut skipped = 0usize;
    for (index, case) in cases.iter().enumerate() {
        let label = case["label"].as_str().expect("a label");
        if let Some((_, reason)) = SKIPPED.iter().find(|(named, _)| *named == index) {
            // The reason is asserted to be a reason and not a placeholder, so a
            // skip this file cannot account for reddens here.
            assert!(
                reason.len() > 40,
                "{label}: a stated skip owes its reason: {reason:?}"
            );
            skipped += 1;
            continue;
        }
        let world = world(case, scope, region_id, &region_name).await;
        // The pin's logger, captured: this thread's default, set before the
        // request runs and dropped at the end of the case, so the next one
        // installs its own and no global default is left behind for the other
        // tests in this binary. The testkit's setter is the one that registers
        // the two always-interested dispatchers, so a callsite another test
        // fired first cannot be cached as uninterested and lose this one's
        // line.
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let _guard = ferroan_testkit::log_capture::set_default(
            tracing_subscriber::fmt()
                // The subscriber's own default stops at INFO, and the add's
                // debug line is one of the two witnesses this file compares, so
                // the width is stated the way this crate's frame tests state it.
                .with_max_level(tracing::Level::DEBUG)
                .with_ansi(false)
                .with_writer(CapturedLines(Arc::clone(&lines)))
                .finish(),
        );
        let request = case["request"].as_str().expect("a request");
        let reply = world.admin.handle(request.as_bytes(), caller, false).await;
        let Reply::Xml { body, cors: true } = reply else {
            panic!("{label}: the pin's answer is the XML reply");
        };
        // The reply the pin's serializer wrote, byte for byte.
        assert_eq!(
            body,
            hex(case["reply_hex"].as_str().expect("hex")),
            "{label}: the reply the pinned InvokeXmlRpcMethod wrote"
        );
        replay_logs(case, &lines, label);
        replay_posts(case, &world.posted, label);
        replay_estate(case, &world, label).await;
        // The reload cases read a store this file built, and the folder holds
        // the file the pool opened. It leaves with the world, after the pool the
        // context carries: a `TempDir` retries removal for a bounded wait and
        // warns rather than panics when a handle is still open.
        if let Some(dir) = world.store.as_ref() {
            assert!(
                dir.path().join("EstateStore.db").is_file(),
                "{label}: the reload read a store folder holding no file"
            );
        }
        drop(_guard);
        if let Some(serving) = world.serving {
            serving.abort();
        }
        replayed += 1;
    }
    assert_eq!(
        skipped,
        SKIPPED.len(),
        "every stated skip named a case the fixture carries"
    );
    assert_eq!(
        replayed,
        cases.len() - SKIPPED.len(),
        "every case this file does not skip was replayed"
    );
}

/// The add door's cap end to end (Q698's fix; the divergence is
/// [D-Q698-the-remote-admin-add-carries-the-cap](../../../docs/decisions/D-Q698-the-remote-admin-add-carries-the-cap.md)
/// and records it): the pin's route grows the list without bound, and this
/// build carries `AddEstateUser`'s count onto the append. The world is a
/// frame seeded one id below the cap, the request is the recorded one's shape
/// with three names and the stub resolves all three: the first append takes
/// the list to 500, the other two ids are dropped, the reply is the
/// recorded one-name add's own bytes, and the refusal reports once under
/// `estate.max-access`.
#[tokio::test]
async fn the_access_list_add_drops_what_the_full_list_will_not_take() {
    let scope: Uuid = "00000000-0000-4000-8000-000000000d02"
        .parse()
        .expect("the scope");
    let region_id: Uuid = "00000698-0000-4000-8000-000000000001"
        .parse()
        .expect("the region id");
    // One id below the cap's count, the same way the scene crate's own cap
    // test seeds its full list.
    let held: Vec<Uuid> = (0..ferroan_scene::ESTATE_ACCESS_LIMIT - 1)
        .map(|index| Uuid::from_u128(0x20_000 + index as u128))
        .collect();
    let principals = [
        Uuid::from_u128(0xa01),
        Uuid::from_u128(0xa02),
        Uuid::from_u128(0xa03),
    ];
    let names = ["First One", "Second Two", "Third Three"];
    let calls: Vec<String> = names
        .iter()
        .zip(principals)
        .map(|(name, principal)| {
            format!("GetUserAccount name={name} scope={scope} -> found principal {principal}")
        })
        .collect();
    let request = format!(
        "<methodCall><methodName>admin_acl_add</methodName><params><param><value><struct>\
         <member><name>password</name><value><string>{PASSWORD}</string></value></member>\
         <member><name>region_name</name><value><string>Acl Fixture</string></value></member>\
         <member><name>users</name><value><struct>\
         <member><name>0</name><value><string>{}</string></value></member>\
         <member><name>1</name><value><string>{}</string></value></member>\
         <member><name>2</name><value><string>{}</string></value></member>\
         </struct></value></member></struct></value></param>\
         <param><value><string>ignored</string></value></param></params></methodCall>",
        names[0], names[1], names[2]
    );
    let case = serde_json::json!({
        "label": "the capped add",
        "method": "admin_acl_add",
        "account_service": "AclAccountService",
        "request": request,
        "reply_members": [],
        "service_calls": calls,
        "scenes": [{
            "estate_id": 1,
            "estate_name": "Capped Estate",
            "seeded": held.iter().map(|id| id.to_string()).collect::<Vec<_>>(),
        }],
    });
    let world = world(&case, scope, region_id, "Acl Fixture").await;
    let caller = "127.0.0.1".parse().expect("the recorded caller");
    let before = limit_refusals(ferroan_diag::ESTATE_MAX_ACCESS);
    let reply = world.admin.handle(request.as_bytes(), caller, false).await;
    let Reply::Xml { body, cors: true } = reply else {
        panic!("the pin's answer is the XML reply");
    };
    // The recorded one-name add's reply, byte for byte: the capped request
    // asks three names and the answer carries the count that fit, the same
    // member at the same value the recording witnessed.
    let recorded = fixture();
    let want = recorded["cases"]
        .as_array()
        .expect("the cases")
        .iter()
        .find(|row| row["label"].as_str() == Some("add one name the account service holds"))
        .and_then(|row| row["reply"].as_str())
        .expect("the recorded add's reply");
    assert_eq!(
        body,
        want.as_bytes().to_vec(),
        "the reply the capped add answers"
    );
    let (model, _) = world
        .frame
        .region_info_state()
        .expect("the reading's door")
        .wait()
        .await
        .expect("the reading");
    let mut want_list = held.clone();
    want_list.push(principals[0]);
    assert_eq!(
        model.estate.allowed, want_list,
        "the seed, then the id that fit: the other two are dropped"
    );
    assert_eq!(
        limit_refusals(ferroan_diag::ESTATE_MAX_ACCESS),
        before + 1,
        "the drop reports once under estate.max-access"
    );
    if let Some(serving) = world.serving {
        serving.abort();
    }
}

/// Count the refusals one limit id has reported, read from the registry
/// [`ferroan_diag::refuse`] writes into and [`ferroan_diag::metrics`] renders.
/// Zero when the registry carries no such row. A caller compares two reads
/// rather than asserting one value: the registry is process-wide and every
/// test in this binary shares it, so a delta is the claim that survives a
/// concurrent refusal while an exact count is not. The same helper is in
/// `world_map_endpoints.rs` beside this file's.
fn limit_refusals(limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// The log lines, at the levels the pin wrote them, and the debug lines the
/// recording sorted into their own array.
fn replay_logs(case: &Value, lines: &Mutex<Vec<u8>>, label: &str) {
    let want: Vec<LogLine> = case["logs"]
        .as_array()
        .expect("the logs")
        .iter()
        .map(|line| {
            let level = pin_level(line["level"].as_str().expect("a level"));
            let text = line["text"].as_str().expect("a log line");
            (
                level,
                text.strip_prefix("[RADMIN]: ")
                    .unwrap_or_else(|| {
                        panic!("{label}: the recorded line carries the pin's prefix: {text:?}")
                    })
                    .to_owned(),
            )
        })
        .collect();
    // The pin's method logs the entry line and one of the two endings, so every
    // case carries two; a capture broken by a target-spelling move would
    // otherwise pass on two empty vectors.
    assert_eq!(want.len(), 2, "{label}: the entry line and one ending");
    let mut want_debug: Vec<LogLine> = case["adding"]
        .as_array()
        .expect("the debug lines")
        .iter()
        .map(|line| {
            let text = line.as_str().expect("a debug line");
            (
                "DEBUG".to_owned(),
                text.strip_prefix("[RADMIN]: ")
                    .unwrap_or_else(|| {
                        panic!(
                            "{label}: the recorded debug line carries the pin's prefix: {text:?}"
                        )
                    })
                    .to_owned(),
            )
        })
        .collect();
    // The recording sorts them, because the body walks a `Hashtable`'s values
    // whose order is that process's and not the next one's. Sorting this side
    // too makes the comparison the set the recording claims and nothing more.
    want_debug.sort();
    let captured = lines.lock().unwrap_or_else(|poison| poison.into_inner());
    let (got, mut got_debug): (Vec<LogLine>, Vec<LogLine>) = captured_lines(&captured)
        .into_iter()
        .partition(|(level, _)| level != "DEBUG");
    got_debug.sort();
    assert_eq!(
        got, want,
        "{label}: the log lines, at the levels the pin wrote them"
    );
    assert_eq!(
        got_debug, want_debug,
        "{label}: the debug lines, as the set the recording sorts them into"
    );
}

/// The calls the recording names, against what Ferroan's clients posted.
///
/// Each side is sorted before it is compared. The pin's body walks a
/// `Hashtable`'s values whose order is that process's, so the recorded calls
/// need not arrive in the order Ferroan's does; the set, the count and every
/// field of every call are what the two agree on, and the reply comparison
/// above is what pins the order the list method reads.
fn replay_posts(case: &Value, posted: &Mutex<Vec<Posted>>, label: &str) {
    let mut want_names: Vec<(String, String, String)> = Vec::new();
    let mut want_ids: Vec<(String, String)> = Vec::new();
    for line in case["service_calls"].as_array().expect("the service calls") {
        let line = line.as_str().expect("a service call line");
        let (call, _) = line
            .rsplit_once(" -> ")
            .unwrap_or_else(|| panic!("{label}: the recorded call carries no outcome: {line:?}"));
        if let Some(rest) = call.strip_prefix("GetUserAccount name=") {
            let (names, scope) = split_scope(rest, line, label);
            let (first, last) = two_words(names, line, label);
            want_names.push((first.to_owned(), last.to_owned(), scope.to_owned()));
        } else if let Some(rest) = call.strip_prefix("GetUserAccount id=") {
            let (id, scope) = split_scope(rest, line, label);
            want_ids.push((id.to_owned(), scope.to_owned()));
        } else {
            panic!("{label}: a service call line this file does not read: {line:?}");
        }
    }
    let requests = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    assert!(
        requests.iter().all(|request| request.path == "/accounts"),
        "{label}: every post goes to the account service"
    );
    assert!(
        requests
            .iter()
            .all(|request| field(request, "METHOD") == "getaccount"),
        "{label}: every post asks for the account service's getaccount method"
    );
    let by_id: Vec<&Posted> = requests
        .iter()
        .filter(|request| carries(request, "UserID"))
        .collect();
    let by_name: Vec<&Posted> = requests
        .iter()
        .filter(|request| !carries(request, "UserID"))
        .collect();
    assert_eq!(
        (by_name.len(), by_id.len()),
        (want_names.len(), want_ids.len()),
        "{label}: the calls the recording names, per lookup"
    );
    let mut got_names: Vec<(String, String, String)> = by_name
        .iter()
        .map(|request| {
            (
                field(request, "FirstName").to_owned(),
                field(request, "LastName").to_owned(),
                field(request, "ScopeID").to_owned(),
            )
        })
        .collect();
    let mut got_ids: Vec<(String, String)> = by_id
        .iter()
        .map(|request| {
            (
                field(request, "UserID").to_owned(),
                field(request, "ScopeID").to_owned(),
            )
        })
        .collect();
    got_names.sort();
    got_ids.sort();
    want_names.sort();
    want_ids.sort();
    assert_eq!(
        got_names, want_names,
        "{label}: the by-name lookups, posted"
    );
    assert_eq!(got_ids, want_ids, "{label}: the by-id lookups, posted");
}

/// The estate the frame holds after the call, against the one the pin's scene
/// held and, for a reload, against the estate the body should have installed.
async fn replay_estate(case: &Value, world: &Case, label: &str) {
    let (model, _) = world
        .frame
        .region_info_state()
        .expect("the reading's door")
        .wait()
        .await
        .expect("the reading");
    // What the pin's scene held after the call. Every body in the recording
    // ends on this scene, and the four allow-list bodies move nothing but its
    // list.
    assert_eq!(
        model.estate.allowed,
        uuids(&case["scenes"][0]["access"], label),
        "{label}: the allow list the pin's scene held after the call"
    );
    if let Some(want) = world.expected.as_ref() {
        // The name and the list are what the recording witnesses. The whole
        // model is this build's own claim: a reload installs the row's
        // projection and nothing else, so the comparison is against that
        // projection and not against a number the fixture carries — the
        // recording's estate id is the oracle stub's canned value and the store
        // assigns its own.
        assert_eq!(
            (&model.estate.estate_name, &model.estate.allowed),
            (&want.estate_name, &want.allowed),
            "{label}: the estate the reload installed"
        );
        assert_eq!(
            &model.estate, want,
            "{label}: the whole estate is the projection of the row the store holds"
        );
        if let Some(row) = world.stored.as_ref() {
            assert_eq!(
                model.estate.estate_id, row.estate_id,
                "{label}: the reloaded estate carries the id the store assigned"
            );
        }
    }
}
