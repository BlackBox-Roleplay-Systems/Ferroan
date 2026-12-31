#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The remote-admin `admin_create_user` and `admin_create_user_email` bodies
//! (P5.76a3, Q694c), checked against `fixtures/remote-admin/create-user.json`,
//! which `tools/remote-admin-oracle` writes from the pinned C# at Pin10
//! `7dbaf74dd6`: `XmlRpcCreateUserMethod` (`RemoteAdminPlugin.cs` 1165-1230) and
//! the `CreateUser` helper behind it (2561-2629) run through the pin's own
//! `InvokeXmlRpcMethod` (215-242) over a scene whose account, grid, grid-user,
//! inventory and authentication services are recording stubs, with every
//! recorded request, the reply the pin's serializer wrote, the `[RADMIN]:` lines
//! the pin's logger emitted, and the cells the pin's services would have put on
//! the wire.
//!
//! Nothing here is compared against a Ferroan round trip. Each case serves the
//! fixture's own service cells from a stub of the four services on one loopback
//! port, drives the recorded request through the real dispatch
//! (`RemoteAdmin::handle`) and compares the reply byte for byte with the pin's,
//! then compares the form fields Ferroan's clients posted with the service calls
//! the recording names, and the log lines the run emitted with the pin's.
//!
//! The principal `UUID.Random()` mints is the one value the pin does not fix, so
//! the recording spells it `<uuid>` everywhere it appears and the run extracts
//! Ferroan's own from the `setaccount` cell it posted and substitutes it the same
//! way; the shape the recording asserts on it is checked against that extracted
//! principal rather than against a constant this file made up.
//!
//! One case's error text is the pin's HTTP client's own, which no port can spell,
//! so the recording masks it `<error-text>` in both the reply's `error` member and
//! the plugin's failure line; the run's own text stands in for it under an
//! assertion that each is there and holds a text, so the mask cannot pass on a run
//! that wrote no error at all. Every other byte of that case is compared as
//! written.
//!
//! Regenerate with `cargo xtask remote-admin generate`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ferroan_region::authentication::AuthClient;
use ferroan_region::config::RemoteAdminSettings;
use ferroan_region::grid::{GridClient, GridUserClient};
use ferroan_region::inventory::InventoryClient;
use ferroan_region::map_upload::MapImageService;
use ferroan_region::remote_admin::{AccountNameCache, AdminServices, RemoteAdmin, Reply};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

fn fixture() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/remote-admin/create-user.json"
    );
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {path}: {error}"));
    let value: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("parse {path}: {error}"));
    // Every file the oracle writes carries the pin it was recorded at, so a
    // fixture left behind by an older pin cannot stand in for the current one.
    assert_eq!(
        value["revision"].as_str(),
        Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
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

/// The messages the captured run logged at the remote-admin target, in order:
/// the fmt line's own prefix ends at the target, and the message is the pin's
/// text without the `[RADMIN]: ` prefix Q688's convention strips.
fn captured_messages(lines: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(lines)
        .lines()
        .filter_map(|line| {
            line.split_once("ferroan::remote-admin: ")
                .map(|(_, message)| message.to_owned())
        })
        .collect()
}

/// A reply with no `result` map and no cells, which every connector here reads
/// as the null or false the recording's outcome came from: `SendAndGetReply`
/// requires `replyData` to hold a non-null `result` and is a
/// `Dictionary<string, object>` otherwise, and `ServerUtils.ParseXmlResponse`
/// answers an empty document with an empty dictionary and no exception.
const MISS: &str = "<ServerResponse/>";

/// The outcome the recording names for the one case whose inventory post failed,
/// and the token the fixture carries in the reply's and the log line's error text.
/// `tools/remote-admin-oracle/Program.cs`'s `CreateUserInventoryFailure` and
/// `CreateUserErrorMask` are the same two strings: on that face the pin's own
/// message is its HTTP client's, which no port can spell, so the recording
/// witnesses that the fault path is taken and not the text.
const CREATE_USER_INVENTORY_FAILURE: &str = "stub inventory post failure";
const CREATE_USER_ERROR_MASK: &str = "<error-text>";

/// The reply with its `error` member's text replaced by
/// [`CREATE_USER_ERROR_MASK`], for the one case whose pin message is not
/// portable. The member must be there and must hold a text: a run that wrote no
/// error member, or an empty one, reddens here rather than answering the
/// recorded bytes with the cell dropped.
fn mask_error_cell(text: &str, label: &str) -> String {
    const START: &str = "<member><name>error</name><value><string>";
    const END: &str = "</string></value></member>";
    let (head, rest) = text
        .split_once(START)
        .unwrap_or_else(|| panic!("{label}: the reply carries an error member"));
    let (value, tail) = rest
        .split_once(END)
        .unwrap_or_else(|| panic!("{label}: the error member's text is closed"));
    assert!(
        !value.is_empty(),
        "{label}: the reply carries an error text"
    );
    format!("{head}{START}{CREATE_USER_ERROR_MASK}{END}{tail}")
}

/// The plugin's own failure line, with its text half replaced by
/// [`CREATE_USER_ERROR_MASK`] for the one case whose error is .NET's. `lead` is
/// the catch at `RemoteAdminPlugin.cs` 232–239 naming the method the request
/// carried, and a line that opens with it must hold a non-empty text behind it, so
/// a failure logged with no message reddens here rather than masking to the token
/// the recording carries. Every other line of a case passes through unchanged; the
/// equality against the recording is what requires the failure line to be there.
fn mask_error_tail(message: &str, lead: &str, label: &str) -> String {
    let Some(tail) = message.strip_prefix(lead) else {
        return message.to_owned();
    };
    assert!(
        !tail.is_empty(),
        "{label}: the failure line carries an error text"
    );
    format!("{lead}{CREATE_USER_ERROR_MASK}")
}

/// One request the stub received: its path, which tells the four services apart,
/// and its decoded form fields, whose `METHOD` tells the two calls each of the
/// account and grid services carries apart. The recording's `service_calls` are
/// the pin's own account of what its body asked the services for; this is the
/// other half of that comparison — what Ferroan's clients actually posted. A stub
/// that answered from the path alone would serve the recorded cell to a body that
/// posted the wrong name, the wrong scope or the wrong principal, and would still
/// answer the recorded reply.
#[derive(Debug)]
struct Posted {
    path: String,
    fields: Vec<(String, String)>,
}

/// `application/x-www-form-urlencoded`: `+` for a space and `%XX` per octet.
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
/// field. Whether the body carried one at all is [`assert_posted_cells`]'s to
/// ask, in both directions, over the whole cell set.
fn field<'a>(posted: &'a Posted, name: &str) -> &'a str {
    posted
        .fields
        .iter()
        .find(|(key, _)| key == name)
        .map_or("", |(_, value)| value)
}

/// The request's first line and its body, read to its declared length before the
/// stub answers: a reply written while the client is still posting would surface
/// as a broken pipe on the client and read as a transport failure the case did
/// not ask for.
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

/// The stub's answer to one recorded call: the status line it writes and the body
/// under it. Every call the pin made and had answered carries 200; the one whose
/// post failed carries the status the pin's `EnsureSuccessStatusCode` refused,
/// which is what makes `create_user_inventory` answer an `Err` and not a `false`.
#[derive(Clone)]
struct Answer {
    status: u16,
    reason: &'static str,
    body: String,
}

impl Answer {
    fn ok(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            reason: "OK",
            body: body.into(),
        }
    }
}

/// Every pair the recording names is here, and a pair it does not name gets no
/// reply and closes the socket, so a call the pin never made would surface as a
/// transport failure rather than pass.
type Replies = HashMap<(String, String), Answer>;

/// One field a recorded service call must post: its name and the value the
/// recording names. The account's cells are not among them — those travel as
/// `account_cells` beside the case, and [`assert_posted_cells`] compares them in
/// both directions, which is also how an absent cell is told from an empty one.
type PostField = (String, String);

/// What the recording expects posted, keyed by the `(path, METHOD)` the stub
/// dispatches each call on.
type Expected = HashMap<(String, String), Vec<PostField>>;

/// The four services on one loopback port, answering each `(path, METHOD)` with
/// the body the case's recording names, and recording every request it took. One
/// connection per request, closed after the reply, which is what the pin's
/// `SynchronousRestFormsRequester` makes of them.
async fn serve(replies: Replies) -> (String, tokio::task::JoinHandle<()>, Arc<Mutex<Vec<Posted>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port");
    let base = format!(
        "http://{}",
        listener.local_addr().expect("the bound address")
    );
    let replies = Arc::new(replies);
    let posted: Arc<Mutex<Vec<Posted>>> = Arc::new(Mutex::new(Vec::new()));
    let serving_posted = Arc::clone(&posted);
    let serving = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let replies = Arc::clone(&replies);
            let recorded = Arc::clone(&serving_posted);
            tokio::spawn(async move {
                let Some((first_line, body)) = read_request(&mut socket).await else {
                    return;
                };
                let path = first_line.split(' ').nth(1).unwrap_or_default().to_owned();
                let fields = decode_form(&String::from_utf8_lossy(&body));
                let method = fields
                    .iter()
                    .find(|(key, _)| key == "METHOD")
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default();
                let reply = replies.get(&(path.clone(), method.clone())).cloned();
                // Recorded before the reply is written, so a request the case got
                // an answer to is in the list by the time the caller has that answer.
                recorded
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(Posted { path, fields });
                let Some(answer) = reply else {
                    return;
                };
                let head = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: application/xml\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n",
                    answer.status,
                    answer.reason,
                    answer.body.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(answer.body.as_bytes()).await;
                let _ = socket.flush().await;
            });
        }
    });
    (base, serving, posted)
}

/// The text between two markers, reddening when either is missing so a recording
/// whose shape moved is a failure and not a silently misread field.
fn between<'a>(text: &'a str, start: &str, end: &str, label: &str, line: &str) -> &'a str {
    let after = text
        .split_once(start)
        .unwrap_or_else(|| panic!("{label}: {line:?} has no {start:?}"))
        .1;
    after
        .split_once(end)
        .map(|(value, _)| value)
        .unwrap_or_else(|| panic!("{label}: {line:?} has no {end:?} after {start:?}"))
}

/// The text after the ` -> ` that separates a recorded call's arguments from its
/// outcome.
fn after_arrow<'a>(text: &'a str, label: &str, line: &str) -> &'a str {
    text.split_once(" -> ")
        .map(|(_, outcome)| outcome)
        .unwrap_or_else(|| panic!("{label}: {line:?} has no outcome"))
}

/// One recorded service call, parsed into the three things this test needs: the
/// `(path, METHOD)` the stub answers it on, the reply body that produces the
/// recorded outcome, and the fields Ferroan's client must post to earn it. The
/// account's own cells are the one call's fields that are not on its line — see
/// the `StoreUserAccount` arm — and the `SetHome` call carries the two fixed
/// vectors the pin passes at 2606 as well as the user and the region, because a
/// body that homes the account with other ones would otherwise be answered the
/// same and answer the recorded reply.
fn parse_call(line: &str, label: &str) -> (String, String, Answer, Vec<PostField>) {
    if let Some(rest) = line.strip_prefix("GetRegionByPosition ") {
        let scope = between(rest, "scope=", " x=", label, line);
        let x = between(rest, " x=", " y=", label, line);
        let y = between(rest, " y=", " -> ", label, line);
        let outcome = after_arrow(rest, label, line);
        let reply = if let Some(id) = outcome.strip_prefix("region ") {
            let id = id
                .split_once(" HomeRegion")
                .map(|(id, _)| id)
                .unwrap_or_else(|| panic!("{label}: the recorded region carries no id: {line:?}"));
            format!(
                "<ServerResponse><result type=\"List\"><uuid>{id}</uuid></result></ServerResponse>"
            )
        } else if outcome == "none" {
            MISS.to_owned()
        } else {
            panic!("{label}: a GetRegionByPosition outcome this test does not read: {outcome:?}");
        };
        (
            "/grid".to_owned(),
            "get_region_by_position".to_owned(),
            Answer::ok(reply),
            vec![
                ("SCOPEID".to_owned(), scope.to_owned()),
                ("X".to_owned(), x.to_owned()),
                ("Y".to_owned(), y.to_owned()),
            ],
        )
    } else if let Some(rest) = line.strip_prefix("GetUserAccount ") {
        let names = between(rest, "name=", " scope=", label, line);
        let scope = between(rest, " scope=", " -> ", label, line);
        let outcome = after_arrow(rest, label, line);
        let (first, last) = names
            .split_once(' ')
            .unwrap_or_else(|| panic!("{label}: the recorded name is not two words: {line:?}"));
        assert!(
            !last.contains(' '),
            "{label}: the recorded name is not two words: {line:?}"
        );
        let reply = if outcome == "missing" {
            MISS.to_owned()
        } else if let Some(found) = outcome.strip_prefix("found principal ") {
            format!(
                "<ServerResponse><result type=\"List\"><PrincipalID>{found}</PrincipalID></result></ServerResponse>"
            )
        } else {
            panic!("{label}: a GetUserAccount outcome this test does not read: {outcome:?}");
        };
        (
            "/accounts".to_owned(),
            "getaccount".to_owned(),
            Answer::ok(reply),
            vec![
                ("FirstName".to_owned(), first.to_owned()),
                ("LastName".to_owned(), last.to_owned()),
                ("ScopeID".to_owned(), scope.to_owned()),
            ],
        )
    } else if let Some(outcome) = line.strip_prefix("StoreUserAccount -> ") {
        let reply = if outcome == "True" {
            "<ServerResponse><result type=\"List\"><UserID>0</UserID></result></ServerResponse>"
                .to_owned()
        } else if outcome == "False" {
            MISS.to_owned()
        } else {
            panic!("{label}: a StoreUserAccount outcome this test does not read: {outcome:?}");
        };
        // This call's fields are not on its line. A line is space separated and a
        // cell's text is the account's own — a name, an email, a URL list — and is
        // not, so spelling them onto the line would make the recording unreadable
        // the moment any of them carried a space. `CreateUserCase` writes them
        // beside the case as `account_cells`, and [`assert_posted_cells`] compares
        // every one of them against every cell the body posted.
        (
            "/accounts".to_owned(),
            "setaccount".to_owned(),
            Answer::ok(reply),
            Vec::new(),
        )
    } else if let Some(rest) = line.strip_prefix("GetDefaultRegions ") {
        let scope = between(rest, "scope=", " -> ", label, line);
        let outcome = after_arrow(rest, label, line);
        let reply = if outcome == "none" {
            MISS.to_owned()
        } else {
            format!(
                "<ServerResponse><region0 type=\"List\"><uuid>{outcome}</uuid></region0></ServerResponse>"
            )
        };
        (
            "/grid".to_owned(),
            "get_default_regions".to_owned(),
            Answer::ok(reply),
            vec![("SCOPEID".to_owned(), scope.to_owned())],
        )
    } else if let Some(rest) = line.strip_prefix("SetHome ") {
        let user = between(rest, "userID=", " home=", label, line);
        let home = between(rest, "home=", " position=", label, line);
        // The two vectors the pin passes at 2606, in the invariant spelling the
        // oracle writes them in. The cell the grid-user client posts wraps the same
        // text in angle brackets, so the pair is required as written and a body
        // that homes the account with other ones reddens here rather than being
        // served the recorded answer all the same.
        let position = between(rest, "position=(", ") lookAt=", label, line);
        let look_at = between(rest, "lookAt=(", ") -> ", label, line);
        let outcome = after_arrow(rest, label, line);
        let reply = if outcome == "True" {
            "<ServerResponse><result>Success</result></ServerResponse>".to_owned()
        } else if outcome == "False" {
            "<ServerResponse><result>Failure</result></ServerResponse>".to_owned()
        } else {
            panic!("{label}: a SetHome outcome this test does not read: {outcome:?}");
        };
        (
            "/griduser".to_owned(),
            "sethome".to_owned(),
            Answer::ok(reply),
            vec![
                ("UserID".to_owned(), user.to_owned()),
                ("RegionID".to_owned(), home.to_owned()),
                ("Position".to_owned(), format!("<{position}>")),
                ("LookAt".to_owned(), format!("<{look_at}>")),
            ],
        )
    } else if let Some(rest) = line.strip_prefix("CreateUserInventory ") {
        let user = between(rest, "user=", " -> ", label, line);
        let outcome = after_arrow(rest, label, line);
        let answer = if outcome == "True" {
            Answer::ok("<ServerResponse><RESULT>true</RESULT></ServerResponse>")
        } else if outcome == "False" {
            Answer::ok("<ServerResponse><RESULT>false</RESULT></ServerResponse>")
        } else if outcome == CREATE_USER_INVENTORY_FAILURE {
            // The stub raised rather than answered, standing in for the connector's
            // post failing: `MakePostDicRequest` rethrows after a transport failure
            // or a non-success status (XInventoryServicesConnector.cs 835-847) and
            // `CreateUser` does not catch it. The status is what makes Ferroan's
            // client answer an `Err`, which is the method's fault path and not the
            // warning a `CheckReturn` false draws.
            Answer {
                status: 500,
                reason: "Internal Server Error",
                body: String::new(),
            }
        } else {
            panic!("{label}: a CreateUserInventory outcome this test does not read: {outcome:?}");
        };
        (
            "/xinventory".to_owned(),
            "CREATEUSERINVENTORY".to_owned(),
            answer,
            vec![("PRINCIPAL".to_owned(), user.to_owned())],
        )
    } else {
        panic!("{label}: a service call line this test does not read: {line:?}");
    }
}

/// One side's `ServiceURLs` cell as a sorted set of whole `key*value;` entries.
///
/// `UserAccount.ToKeyValuePairs` (`IUserAccountService.cs` 189–194) concatenates
/// the account's own dictionary, which enumerates per process, so the order a run
/// wrote the three entries in is not a fact: the recording re-sorts them into
/// ordinal key order and this compares the two sides as sets. Each entry is kept
/// whole — key, `*`, value and `;` alike — so an entry whose value or spelling
/// differs reddens here and not only in its keys, which is the reading the first
/// pass of this row was missing: it compared `key=` sets and dropped everything
/// after the `*`, so `HomeURI*;` and `HomeURI=anything` matched.
fn url_entries(label: &str, text: &str) -> Vec<String> {
    let mut entries: Vec<String> = text
        .split(';')
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            assert!(
                entry.matches('*').count() == 1,
                "{label}: a ServiceURLs entry the pin does not spell: {entry:?}"
            );
            entry.to_owned()
        })
        .collect();
    entries.sort();
    entries
}

/// The three protocol fields the pin's account connector posts beside the
/// account's own cells (`UserAccountServicesConnector.cs` 315–317, with
/// `Source/OpenSim.Server.Base/ProtocolVersions.cs` 49–50's two `1`s), which the recording cannot witness: the
/// oracle's stub stands in for `IUserAccountService`, which `CreateUser` calls
/// with the account alone, so the envelope around the cells is the pin's
/// *connector's* and not the account's. It is this repository's client's, and
/// [`crate::grid`] posts it in the form its own tests and the captured forms in
/// `ferroan-services` witness. Every other posted cell must be named by the
/// recording.
const ACCOUNT_ENVELOPE: [&str; 3] = ["VERSIONMIN", "VERSIONMAX", "METHOD"];

/// The cells the recording names for this case's stored account, from
/// `UserAccount.ToKeyValuePairs` (`IUserAccountService.cs` 172–197) as the
/// pin's connector would have posted them
/// (`UserAccountServicesConnector.cs` 311–335): the three null cells the
/// connector skips are absent here and in the body, and `Created` is recorded as
/// `<created>` because its value is the wall clock's second and no two runs share
/// it — [`assert_posted_cells`] checks its shape instead.
fn recorded_cells(case: &Value, label: &str) -> Vec<(String, String)> {
    let Some(array) = case["account_cells"].as_array() else {
        return Vec::new();
    };
    let mut cells = Vec::with_capacity(array.len());
    for pair in array {
        let pair = pair.as_array().unwrap_or_else(|| {
            panic!("{label}: an account cell that is not a name and a value: {pair:?}")
        });
        assert_eq!(
            pair.len(),
            2,
            "{label}: an account cell is a name and a value"
        );
        let name = pair
            .first()
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{label}: an account cell with no name"));
        let value = pair
            .get(1)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{label}: an account cell with no value"));
        cells.push((name.to_owned(), value.to_owned()));
    }
    cells
}

/// Every cell the recording names against every cell the body posted, in both
/// directions: a named cell the body did not post, a posted cell the recording
/// does not name, and a named cell posted with other text each redden here.
///
/// This is the comparison the first pass of this row was missing. It walked the
/// six cells the `StoreUserAccount` line spelled out and nothing else, so
/// `LocalToGrid`'s `True`, `UserLevel`'s and `UserFlags`'s `0`, `NameChanged`'s
/// `0` and the `key*value;` spelling of `ServiceURLs` were written from the
/// port's own reading of `ToKeyValuePairs` and no fixture node witnessed them;
/// and because the walk was over the recording's fields, a cell Ferroan posted
/// and the recording did not name could not fail it at all.
fn assert_posted_cells(
    label: &str,
    request: &Posted,
    cells: &[(String, String)],
    principal: Option<&str>,
) {
    let mut posted: Vec<&str> = request
        .fields
        .iter()
        .filter(|(name, _)| !ACCOUNT_ENVELOPE.contains(&name.as_str()))
        .map(|(name, _)| name.as_str())
        .collect();
    posted.sort_unstable();
    let mut named: Vec<&str> = cells.iter().map(|(name, _)| name.as_str()).collect();
    named.sort_unstable();
    assert_eq!(
        posted,
        named,
        "{label}: the cells the body posted and the cells the pin's \
         `ToKeyValuePairs` names, METHOD={}",
        field(request, "METHOD")
    );
    for (name, want) in cells {
        let got = field(request, name);
        if name == "Created" {
            // The one cell whose text no recording can fix. The pin's is
            // `UserAccount.Created`, an `int` of epoch seconds
            // (`IUserAccountService.cs` 97) set from `Util.UnixTimeSinceEpoch()`
            // (`Util.cs` 1143–1147), so what is witnessable is its shape: digits
            // inside the pin's own `int`, which is also the bound a body that
            // posted a wall-clock millisecond count or a text would miss.
            assert!(
                !got.is_empty() && got.bytes().all(|byte| byte.is_ascii_digit()),
                "{label}: Created is the epoch's seconds in digits, posted {got:?}"
            );
            assert!(
                got.parse::<i32>().is_ok(),
                "{label}: Created fits the pin's `int` second count, posted {got:?}"
            );
            continue;
        }
        if name == "ServiceURLs" {
            assert_eq!(
                url_entries(label, got),
                url_entries(label, want),
                "{label}: the service urls posted"
            );
            continue;
        }
        assert_eq!(
            substitute(got, principal),
            want.as_str(),
            "{label}: the {name} cell posted"
        );
    }
}

/// The recording's placeholder for the principal `UUID.Random()` mints, put back
/// over the one Ferroan's run generated, so a reply, a log line or a posted cell
/// that carries the principal compares against the fixture's `<uuid>`.
fn substitute(text: &str, principal: Option<&str>) -> String {
    match principal {
        Some(principal) => text.replace(principal, "<uuid>"),
        None => text.to_owned(),
    }
}

/// Every recorded case, end to end: the pin's reply byte for byte, the pin's log
/// lines, and the pin's service-call arguments, over a stub of the four services
/// serving the fixture's own cells.
///
/// The stub answers each `(path, METHOD)` from the case's recording, so the
/// recorded `service_calls` are the only thing in the fixture that witnesses what
/// Ferroan asked the services *for*, and each case compares the stub's posted
/// fields against them: the two halves of the account's name, the scope both
/// account calls and the position call carry, and the principal the home and
/// inventory calls name. A body that posted a different name, scope or principal
/// is answered the same and would otherwise answer the recorded reply unchanged.
///
/// What the store was *given* is witnessed beside the calls, as `account_cells`:
/// the pin's `UserAccount.ToKeyValuePairs` cells as its connector would have
/// posted them. Every one of them is compared against the body, and every cell the
/// body posted is required to be one of them — so a cell Ferroan writes that the
/// pin does not, and a cell the pin writes that Ferroan does not, both redden. The
/// account's own cells are the record of the email too: a nil `user_email` makes
/// the connector skip the cell, and the recording names no `Email` for that case.
#[tokio::test]
async fn the_recorded_create_user_cases_answer_what_the_pin_answers() {
    let recorded = fixture();
    let cases = recorded["cases"].as_array().expect("the cases");
    // An empty or short section would satisfy every assert below while comparing
    // nothing, so the count is asserted first.
    assert_eq!(cases.len(), 21, "the fixture carries 21 create-user cases");
    let scope: Uuid = recorded["scope_id"]
        .as_str()
        .expect("the scope")
        .parse()
        .expect("a scope uuid");
    let scene_region: Uuid = recorded["scene"]["region_id"]
        .as_str()
        .expect("the scene region")
        .parse()
        .expect("a scene region uuid");
    assert_eq!(
        recorded["appearance"]["cut_asserted"].as_bool(),
        Some(true),
        "the fixture asserts the appearance cut"
    );
    let appearance_cut: Vec<String> = recorded["appearance"]["cut"]
        .as_array()
        .expect("the appearance cut")
        .iter()
        .map(|line| line.as_str().expect("a cut line").to_owned())
        .collect();
    for case in cases {
        let label = case["label"].as_str().expect("a label");
        // Whether the recorded scene carried an inventory module. The one case that
        // does not is the scene Ferroan's empty `[InventoryService]
        // InventoryServerURI` is — the key is optional and no client is built for
        // it — and the pin's `Scene.InventoryService` throws on it at 2568, before
        // the account lookup at 2570 and the store at 2582, so its guard at 2610
        // never runs and no account row is stored.
        let inventory_module = case["inventory_module"]
            .as_bool()
            .unwrap_or_else(|| panic!("{label}: the case says whether its scene had one"));
        let mut replies: Replies = HashMap::new();
        let mut expected: Expected = HashMap::new();
        // The recording's calls in the order it made them, kept beside the two maps
        // below: one list serves all five stub services, so this sequence is the
        // order the pin's body asked for them in, and the maps — keyed by
        // `(path, METHOD)` — hold the same set whatever order the calls arrived in.
        let mut recorded_order: Vec<(String, String)> = Vec::new();
        for line in case["service_calls"].as_array().expect("the service calls") {
            let line = line.as_str().expect("a service call line");
            let (path, method, reply, fields) = parse_call(line, label);
            recorded_order.push((path.clone(), method.clone()));
            replies.insert((path.clone(), method.clone()), reply);
            expected.insert((path, method), fields);
        }
        // The account's cells travel beside the calls rather than on the store's
        // line, and stand or fall with it: a case that reached the store records
        // what the pin's `ToKeyValuePairs` would have put on the wire, and one
        // that never reached it records none. An empty set beside a store call
        // would make the refusal in [`assert_posted_cells`] vacuous rather than
        // red, so the two are asserted together here.
        let cells = recorded_cells(case, label);
        let stored = case["service_calls"]
            .as_array()
            .expect("the service calls")
            .iter()
            .any(|line| {
                line.as_str()
                    .is_some_and(|line| line.starts_with("StoreUserAccount "))
            });
        assert_eq!(
            stored,
            !cells.is_empty(),
            "{label}: the store call and the account cells stand or fall together"
        );
        let (base, serving, posted) = serve(replies).await;
        let admin = RemoteAdmin::new(&settings("s3cret-pass"))
            .unwrap_or_else(|error| panic!("{label}: {error}"))
            .with_services(AdminServices {
                accounts_uri: base.clone(),
                scope_id: scope,
                grid_user: GridUserClient::new(&base),
                // The oracle seeds all five services on every scene but one
                // (`CreateUserCase`), so the authentication client is always
                // present and its `set_password` — the pin connector's own bare
                // false — always warns the step it reaches. The inventory client
                // stands or falls with the case's own `inventory_module`.
                auth: Some(Arc::new(AuthClient::new(&base))),
                grid: GridClient::from_base(&base),
                inventory: inventory_module.then(|| {
                    InventoryClient::new(&base, reqwest::Client::new())
                        .expect("a configured inventory client")
                }),
                region_id: scene_region,
                // The handle `admin_update_user` compares a requested position
                // against when it decides the destination is this region's own
                // (Q694d FIX 1). `XmlRpcCreateUserMethod` does read the request's
                // position and ask the grid for the home (1189–1190, 1201–1202),
                // and so does this port, but no line of `create_user.rs` reads a
                // handle, so the zero beside the scene's id moves no reply.
                region_handle: 0,
                // The map image module P5.77b (Q698) attaches for
                // `admin_refresh_map`. `XmlRpcCreateUserMethod` reads no module,
                // so this body carries the off one and no recorded reply moves.
                map_image: MapImageService::off(),
                // The name-keyed account cache the configured connector carries
                // across requests (Q694d). This body's own by-name read goes
                // straight to the post and never reaches it, so the cache is
                // carried here unread; the fixture it belongs to holds no
                // `(cached)` line, which is the witness the read stays off it.
                accounts_cache: Arc::new(AccountNameCache::new()),
            });
        // The pin's logger, captured: this thread's default, set before the
        // request runs. A guard dropped at the end of the case lets the next one
        // install its own; a global install would be process-wide state shared
        // with every other test in this binary.
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let request = case["request"].as_str().expect("a request");
        let caller = "127.0.0.1".parse().expect("the recorded caller");
        let reply = admin.handle(request.as_bytes(), caller, false).await;
        let Reply::Xml { body, cors: true } = reply else {
            panic!(
                "{label}: the pin's answer is the XML reply a found method carries, with the CORS header 1260 adds"
            );
        };
        let requests = posted.lock().unwrap_or_else(|poison| poison.into_inner());
        // The principal Ferroan's run minted, read off the `setaccount` cell it
        // posted: the one place the recording's `<uuid>` stands in for a value the
        // run generated. Absent exactly when the body never reached the store.
        let principal: Option<String> = requests
            .iter()
            .find(|request| field(request, "METHOD") == "setaccount")
            .map(|request| field(request, "PrincipalID").to_owned());
        // The shape the recording asserts on the random principal, checked against
        // the principal this run actually generated rather than a constant.
        if let Some(shape) = case["principal_shape"].as_object() {
            let principal = principal.as_deref().unwrap_or_else(|| {
                panic!("{label}: a principal is generated when the shape is recorded")
            });
            let length = shape["length"]
                .as_u64()
                .unwrap_or_else(|| panic!("{label}: a principal length"));
            assert_eq!(
                principal.len() as u64,
                length,
                "{label}: the principal's length"
            );
            let version = shape["version"]
                .as_u64()
                .unwrap_or_else(|| panic!("{label}: a principal version"));
            let version_nibble = char::from(principal.as_bytes()[14])
                .to_digit(16)
                .unwrap_or_else(|| panic!("{label}: the version nibble"));
            assert_eq!(
                version_nibble, version as u32,
                "{label}: the principal is a version-4 uuid"
            );
            if shape["variant_rfc4122"].as_bool().unwrap_or(false) {
                let variant_nibble = char::from(principal.as_bytes()[19])
                    .to_digit(16)
                    .unwrap_or_else(|| panic!("{label}: the variant nibble"));
                assert!(
                    (8..=11).contains(&variant_nibble),
                    "{label}: the principal carries the RFC4122 variant"
                );
            }
        } else {
            assert!(
                principal.is_none(),
                "{label}: no principal is generated when no shape is recorded"
            );
        }
        // The reply the pin's serializer wrote, byte for byte, with the run's own
        // principal put back over the recording's placeholder. A throw answers the
        // zero avatar, which carries no principal, so the substitution is a no-op
        // there and on the store-refused case beside it.
        let expected_reply = hex(case["reply_hex"].as_str().expect("the reply hex"));
        let actual_text = String::from_utf8_lossy(&body).into_owned();
        // The one case whose error cell is a token: the pin's message on that face
        // is its HTTP client's own and no port can spell it, so the fixture carries
        // `<error-text>` there and the run's own stands in for it. Every other byte
        // of the reply is compared as written, and [`mask_error_cell`] requires the
        // member to hold a text of the run's own rather than none.
        let masked = case["error_text"].is_string();
        // The plugin's catch at 232–239 names the method the request carried, so
        // the failure line's lead-in is the case's own and not one method's text.
        let failure_lead = format!(
            "Method {} failed.  Exception ",
            case["method"].as_str().expect("the method")
        );
        let actual = if masked {
            substitute(&mask_error_cell(&actual_text, label), principal.as_deref())
        } else {
            substitute(&actual_text, principal.as_deref())
        };
        assert_eq!(
            actual.as_bytes(),
            expected_reply.as_slice(),
            "{label}: the reply the pinned InvokeXmlRpcMethod wrote"
        );
        // The arguments that produced it, against the recording's own account of
        // them. The count is asserted first so a call the body made and the
        // recording does not name — or one it named and the body did not — fails
        // here rather than passing on a shorter comparison.
        assert_eq!(
            requests.len(),
            expected.len(),
            "{label}: the calls the recording names, across the four services"
        );
        // Then their order, which the count and the maps above cannot see: the
        // recording's one list is the order the pin asked for the calls in, so a
        // body that moved the position lookup after the account lookup, or the
        // default regions somewhere else again, posts the same set of calls and
        // would be served the same replies. Compared as the sequence of the stub's
        // two dispatch keys, in the order the stub took the requests.
        let posted_order: Vec<(String, String)> = requests
            .iter()
            .map(|request| (request.path.clone(), field(request, "METHOD").to_owned()))
            .collect();
        assert_eq!(
            posted_order, recorded_order,
            "{label}: the order the pin made the calls in"
        );
        for request in requests.iter() {
            let method = field(request, "METHOD").to_owned();
            // Matched on both halves of the stub's dispatch key, so a call that
            // reached the right service on the wrong endpoint — or the right
            // endpoint under a method the recording does not name — is a failure
            // here and not a reply the transport happened to swallow.
            let want = expected
                .get(&(request.path.clone(), method.clone()))
                .unwrap_or_else(|| {
                    panic!(
                        "{label}: a posted call the recording does not name: {} METHOD={method}",
                        request.path
                    )
                });
            for (name, want_value) in want {
                assert!(
                    request.fields.iter().any(|(key, _)| key == name),
                    "{label}: the {name} cell is posted, METHOD={method}"
                );
                assert_eq!(
                    substitute(field(request, name), principal.as_deref()),
                    want_value.as_str(),
                    "{label}: the {name} posted, METHOD={method}"
                );
            }
            // The store's own cells, which its line does not carry: the account's
            // `ToKeyValuePairs`, in both directions, against what the body posted.
            if method == "setaccount" {
                assert_posted_cells(label, request, &cells, principal.as_deref());
            }
        }
        drop(requests);
        // The lines the pin's logger emitted, in its order, with the prefix
        // stripped as Q688's convention has it, the run's own principal put back
        // over the recording's placeholder and, on the one masked case, the run's
        // own error text folded back over the recording's token. The count is not
        // asserted against a constant here — the create flow logs between two and
        // six lines depending on which steps it reached — so the equality below,
        // against a recording that is never empty, is what fixes it.
        let expected_logs: Vec<String> = case["logs"]
            .as_array()
            .expect("the logs")
            .iter()
            .map(|line| {
                let line = line.as_str().expect("a log line");
                line.strip_prefix("[RADMIN]: ")
                    .unwrap_or_else(|| {
                        panic!("{label}: the recorded line carries the pin's prefix: {line:?}")
                    })
                    .to_owned()
            })
            .collect();
        let captured = {
            let buffer = lines.lock().unwrap_or_else(|poison| poison.into_inner());
            captured_messages(&buffer)
        };
        let captured: Vec<String> = captured
            .into_iter()
            .map(|message| {
                let message = substitute(&message, principal.as_deref());
                if masked {
                    mask_error_tail(&message, &failure_lead, label)
                } else {
                    message
                }
            })
            .collect();
        assert!(
            !captured.is_empty(),
            "{label}: the run logged at the remote-admin target"
        );
        assert_eq!(captured, expected_logs, "{label}: the log lines");
        // `UpdateUserAppearance` (1215) is Q695's (P5.76c) and this row writes no
        // reply member for it, so neither of the two lines it would log appears in
        // any case: the create reply is byte-identical without it.
        for cut in &appearance_cut {
            let needle = cut.strip_prefix("[RADMIN]: ").unwrap_or(cut);
            assert!(
                !captured.iter().any(|message| message.contains(needle)),
                "{label}: {cut:?} is Q695's, and this row writes no appearance"
            );
        }
        drop(_guard);
        serving.abort();
    }
}
