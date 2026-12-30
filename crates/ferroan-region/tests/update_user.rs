#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The remote-admin `admin_update_user` body (P5.76a4, Q694d), checked against
//! `fixtures/remote-admin/update-user.json`, which `tools/remote-admin-oracle`
//! writes from the pinned C# at Pin10 `7dbaf74dd6`:
//! `XmlRpcUpdateUserAccountMethod` (`RemoteAdminPlugin.cs` 1345-1459) and the
//! `ChangeUserPassword` helper behind its password step (2637-2663) run through
//! the pin's own `InvokeXmlRpcMethod` (215-242) over a real pinned `Scene` whose
//! account service is the connector `Grid.ini` 19 ships and no stub, standing over
//! a loopback accounts server, and whose grid, grid-user and authentication
//! services are recording stubs. Every recorded request, the reply the pin's
//! serializer wrote, the `[RADMIN]:` lines the pin's logger emitted and the calls
//! the pin's services were asked for are in the fixture. Of the accounts stream
//! only a count is: `tools/remote-admin-oracle/Program.cs` 4932 exports
//! `UpdateUserAccounts.Posts`, an `int` over `AccountStream.Count()` (5329 over
//! 5424-5428), and not the `(path, content type, body)` tuples the stream's own
//! list holds (5405, filled at 5420). The fixture carries no `ScopeID` cell and no
//! form body, so what the replay compares for that stream is how many forms the
//! connector posted and the name and scope the recorded `GetUserAccount` calls
//! carry — the second marked `(cached)` — and not captured wire bytes of the
//! accounts post.
//!
//! Nothing here is compared against a Ferroan round trip. Each case serves the
//! fixture's own service cells from a stub of the three services on one loopback
//! port, drives the recorded request through the real dispatch
//! (`RemoteAdmin::handle`) and compares the reply byte for byte with the pin's,
//! then compares the form fields Ferroan's clients posted with the service calls
//! the recording names, the members the recording read back off the reply's own
//! hashtable, and the log lines the run emitted with the pin's.
//!
//! # Two differences from `create_user.rs`'s harness, both of them this row
//!
//! The stub's dispatch key carries the scope cell as well as the path and the
//! method. `ChangeUserPassword` 2643 asks the account service the same question a
//! second time at `UUID.Zero`, and the connector `Grid.ini` 19 ships answers that
//! one from its own `UserAccountCache` — two interface calls and one posted form —
//! so the only form a case posts to the account service carries the scene's scope.
//! Keyed by `(path, METHOD)` alone, the key `create_user.rs` and `user_exists.rs`
//! use, a body that posted the zero scope would still be served the recorded row
//! and the one divergence this file exists to witness would go unwitnessed.
//!
//! And there is no principal to substitute. The body mints nothing: 1404 looks a
//! name up and 1445 writes back the principal the service answered, so the
//! fixture seeds it and every reply, log line and call carries it as written. The
//! `<uuid>` placeholder, the `principal_shape` reading and the extraction from the
//! `setaccount` cell that `create_user.rs` carries all have nothing here to stand
//! in for, and the reply is compared against the pin's bytes with no substitution
//! at all.
//!
//! # One test, and the listener at the end of it
//!
//! One recorded case is also driven from a real HTTP POST to the axum router the
//! region mounts, over a socket, so the router's own bounds, its `ConnectInfo` and
//! its status sit inside the evidence and not only the dispatch's. That leg is a
//! helper of the one test below and not a second `#[tokio::test]` in this file:
//! the log comparison loses lines when another thread fires the same callsites
//! with no subscriber of its own, and the comment where the subscriber is
//! installed gives the mechanism and what was measured.
//!
//! Regenerate with `cargo xtask remote-admin generate`.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use ferroan_region::authentication::{AuthClient, AuthenticationService};
use ferroan_region::config::RemoteAdminSettings;
use ferroan_region::grid::{GridClient, GridUserClient};
use ferroan_region::map_upload::MapImageService;
use ferroan_region::remote_admin::{AccountNameCache, AdminServices, RemoteAdmin, Reply};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

fn fixture() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/remote-admin/update-user.json"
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

/// One request the stub received: its path, which tells the three services
/// apart, and its decoded form fields, whose `METHOD` tells the two calls each
/// of the account and grid services carries apart and whose scope cell tells the
/// two `getaccount` calls apart. The recording's `service_calls` are the pin's
/// own account of what its body asked the services for; this is the other half of
/// that comparison — what Ferroan's clients actually posted. A stub that answered
/// from the path alone would serve the recorded cell to a body that posted the
/// wrong name, the wrong scope or the wrong principal, and would still answer the
/// recorded reply.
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
/// field.
fn field<'a>(posted: &'a Posted, name: &str) -> &'a str {
    posted
        .fields
        .iter()
        .find(|(key, _)| key == name)
        .map_or("", |(_, value)| value)
}

/// The scope a posted body carried, as the third half of the stub's dispatch
/// key: `ScopeID` on the account service's cell and `SCOPEID` on the grid
/// service's, the two spellings the pin's own connectors post
/// (`UserAccountServicesConnector.cs` 97 and `GridServicesConnector`'s position
/// call), and nothing at all on the grid user service's `sethome`, which posts no
/// scope (`GridUserServicesConnector.cs` 165-170).
fn posted_scope(fields: &[(String, String)]) -> String {
    fields
        .iter()
        .find(|(key, _)| key == "ScopeID" || key == "SCOPEID")
        .map_or_else(String::new, |(_, value)| value.clone())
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
/// under it. Every call the pin made and had answered carries 200; this body has
/// no face whose call failed, because `SetHome`'s transport failure is the
/// connector's own false (`GridUserServicesConnector.cs` 199-204) and the account
/// lookup's is the null at 382-400, and both read as the recording's miss.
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

/// One stub dispatch key: the endpoint, the method, and the scope cell the body
/// posted. The third half is what tells the two `getaccount` calls apart.
type Key = (String, String, String);

/// Every pair the recording names is here, and a pair it does not name gets no
/// reply and closes the socket, so a call the pin never made would surface as a
/// transport failure rather than pass.
type Replies = HashMap<Key, Answer>;

/// One field a recorded service call must post: its name and the value the
/// recording names.
type PostField = (String, String);

/// What the recording expects posted, keyed by the same triple the replies are.
type Expected = HashMap<Key, Vec<PostField>>;

/// The region's authentication service, recording the invocation Q694d's FIX 3
/// asks to be witnessed and answering with the production client's own bare false.
///
/// `AdminServices::auth` is a trait object rather than an `AuthClient` so a test
/// can stand here: the pin's remote `AuthenticationServicesConnector.SetPassword`
/// 155-159 is a bare false under the comment "nope, we don't do this" and opens no
/// socket, so without a witness of its own the call had no observation at all — a
/// body could hand `SetPassword` a constant and every case below still passed,
/// which is what the review's mutation showed. The client is still the production
/// one and still answers the false that draws the warning at 2652; only the fact
/// that it was reached, with which principal and which password, is new here.
struct RecordingAuth {
    client: AuthClient,
    seen: Arc<Mutex<Vec<(Uuid, String)>>>,
}

impl AuthenticationService for RecordingAuth {
    fn set_password(&self, principal: Uuid, password: &str) -> bool {
        self.seen
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((principal, password.to_owned()));
        self.client.set_password(principal, password)
    }
}

/// The three services on one loopback port, answering each recorded call with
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
                let key = (path.clone(), method, posted_scope(&fields));
                let reply = replies.get(&key).cloned();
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

/// One recorded service call, parsed into what the replay needs from it.
///
/// Three shapes, and the split is Q694d's FIX 2 and FIX 3. The pin's account
/// connector caches the first hit by name (`RemoteUserAccountServiceConnector.cs`
/// 145-158 over `UserAccountCache.cs` 86-95), so a case that runs the password
/// step makes two interface calls and posts one form: the recording carries both
/// calls, marks the second `(cached)` and counts the form beside them in
/// `account_posts`. Ferroan's `AdminServices::account_named` answers the second
/// call the same way — the cache it reads is the configured connector's own and
/// holds the row the first lookup stored, keyed on the reply's name and not on the
/// requested one — so a `Cached` line is one the replay must post *nothing* for and
/// still reach the principal the line names. The post count below is the witness:
/// a Ferroan whose cache keyed on anything the reply did not carry would post a
/// second form and fail on the number the pin counted.
///
/// `SetPassword` is not a call to any service on the wire at all. 2648 hands the
/// principal the lookup at 2643 returned and the password the request carried to
/// the region's authentication service, whose `SetPassword` the pin's remote
/// connector answers with a bare false over no socket, so the line is an argument
/// pair and not an endpoint — and the pair is what FIX 3 asks to be witnessed.
enum Call {
    /// A call the pin put on the wire, so the replay posts one form for it: the
    /// key the stub answers it on, the reply body that produces the recorded
    /// outcome, and the fields Ferroan's client must post to earn it.
    Posted(Key, Answer, Vec<PostField>),
    /// A call the pin answered from its own cache, so the replay posts nothing for
    /// it and must still reach the principal the line names, or `None` where the
    /// cached answer was a miss.
    Cached(Option<String>),
    /// The pin's `SetPassword` invocation at 2648: the principal, the password and
    /// the false the connector answered.
    SetPassword {
        principal: String,
        password: String,
        outcome: String,
    },
}

/// The outcome marker the oracle appends to a line the connector answered from
/// `m_Cache` and posted no form for.
const CACHED: &str = " (cached)";

fn parse_call(line: &str, label: &str) -> Call {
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
        Call::Posted(
            (
                "/grid".to_owned(),
                "get_region_by_position".to_owned(),
                scope.to_owned(),
            ),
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
        // The marker is read off the outcome before the outcome is read for a
        // principal, so a cached line's own text is never mistaken for one.
        if let Some(outcome) = outcome.strip_suffix(CACHED) {
            return Call::Cached(outcome.strip_prefix("found principal ").map(str::to_owned));
        }
        let reply = if outcome == "missing" {
            MISS.to_owned()
        } else if let Some(found) = outcome.strip_prefix("found principal ") {
            // The three cells the pin's own loopback server answers a seeded case
            // with (`UpdateUserAccountRow()`, `tools/remote-admin-oracle/Program.cs`
            // 5380-5389), and not the principal alone. `UserAccount.Name` spells
            // `FirstName + " " + LastName` (`IUserAccountService.cs` 102-105) and
            // `UserAccountCache.Cache` lowercases that spelling into the name cache's
            // key (`UserAccountCache.cs` 86, 91), which the by-name override then
            // reads back lowercased (116) — so a reply carrying no name cells caches
            // the row under a single space and the second lookup of the same name
            // misses it, posting a form the recording counts as cached. The oracle's
            // own comment at 5369-5379 names this as the one thing the fixture exists
            // to witness. The two names here are the ones the recorded line carries.
            format!(
                "<ServerResponse><result type=\"List\"><PrincipalID>{found}</PrincipalID><FirstName>{first}</FirstName><LastName>{last}</LastName></result></ServerResponse>"
            )
        } else {
            panic!("{label}: a GetUserAccount outcome this test does not read: {outcome:?}");
        };
        Call::Posted(
            (
                "/accounts".to_owned(),
                "getaccount".to_owned(),
                scope.to_owned(),
            ),
            Answer::ok(reply),
            vec![
                ("FirstName".to_owned(), first.to_owned()),
                ("LastName".to_owned(), last.to_owned()),
                ("ScopeID".to_owned(), scope.to_owned()),
            ],
        )
    } else if let Some(rest) = line.strip_prefix("SetPassword ") {
        let principal = between(rest, "principal=", " password=", label, line);
        let password = between(rest, " password=", " -> ", label, line);
        Call::SetPassword {
            principal: principal.to_owned(),
            password: password.to_owned(),
            outcome: after_arrow(rest, label, line).to_owned(),
        }
    } else if let Some(rest) = line.strip_prefix("SetHome ") {
        let user = between(rest, "userID=", " home=", label, line);
        let home = between(rest, "home=", " position=", label, line);
        // The two vectors the pin passes at 1435, in the invariant spelling the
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
        Call::Posted(
            ("/griduser".to_owned(), "sethome".to_owned(), String::new()),
            Answer::ok(reply),
            vec![
                ("UserID".to_owned(), user.to_owned()),
                ("RegionID".to_owned(), home.to_owned()),
                ("Position".to_owned(), format!("<{position}>")),
                ("LookAt".to_owned(), format!("<{look_at}>")),
            ],
        )
    } else {
        panic!("{label}: a service call line this test does not read: {line:?}");
    }
}

/// The members the reply carries, in the order the serializer wrote them, each
/// read back out of the bytes as its name and the text inside its `<value>`.
///
/// `reply_members` is the recording's reading of the pin's `Hashtable` *before*
/// its serializer ran, and `reply_hex` is the bytes *after*. Comparing the bytes
/// alone leaves that reading recorded and unread, which is the hole Q694a's
/// self-review found in `service_calls`; this reads it back out of the reply the
/// run wrote and requires the two to name the same members in the same order with
/// the same text, so a port that wrote the pin's members in another order, or a
/// member whose text the type it answered changed, reddens here.
fn reply_members_in(text: &str) -> Vec<(String, String)> {
    let mut members = Vec::new();
    let mut rest = text;
    while let Some((_, after)) = rest.split_once("<member><name>") {
        let (name, after) = match after.split_once("</name><value>") {
            Some(pair) => pair,
            None => panic!("a member whose name is not closed"),
        };
        let (value, tail) = match after.split_once("</value></member>") {
            Some(pair) => pair,
            None => panic!("a member whose value is not closed: {name}"),
        };
        // The element the value's CLR type answers: `string` for a text member and
        // `boolean` for a flag, which is the pair this body writes (1444-1445,
        // 1453) and the pair the checks and the catch add (2431-2446, 232-238).
        let inner = value
            .strip_prefix("<string>")
            .or_else(|| value.strip_prefix("<boolean>"))
            .unwrap_or_else(|| panic!("a member whose value is neither text nor a flag: {name}"));
        let inner = inner
            .strip_suffix("</string>")
            .or_else(|| inner.strip_suffix("</boolean>"))
            .unwrap_or_else(|| panic!("a member whose value element is not closed: {name}"));
        members.push((name.to_owned(), inner.to_owned()));
        rest = tail;
    }
    members
}

/// The text the recording's own member reading answers, so the two sides of the
/// comparison above are the same shape: a flag is the `1` and `0` the pin's
/// serializer writes inside `<boolean>` and not the word.
fn recorded_member_text(member: &Value, label: &str) -> String {
    let name = member["name"].as_str().expect("a member name");
    let value = &member["value"];
    match member["type"]
        .as_str()
        .unwrap_or_else(|| panic!("{label}: a member type"))
    {
        "String" => value
            .as_str()
            .unwrap_or_else(|| panic!("{label}: {name} is a string member"))
            .to_owned(),
        "Boolean" => {
            let flag = value
                .as_i64()
                .unwrap_or_else(|| panic!("{label}: {name} is a boolean member"));
            assert!(
                matches!(flag, 0 | 1),
                "{label}: {name} is a flag and carries {flag}"
            );
            // The serializer's own spelling of a flag, which is what the bytes
            // carry inside `<boolean>` and not the word.
            flag.to_string()
        }
        other => panic!("{label}: a member type this reply does not write: {other}"),
    }
}

/// Every recorded case, end to end: the pin's reply byte for byte, the pin's log
/// lines, the pin's service-call arguments and the pin's own reading of the reply's
/// members, over a stub of the three services serving the fixture's own cells.
#[tokio::test]
async fn the_recorded_update_user_cases_answer_what_the_pin_answers() {
    let recorded = fixture();
    let cases = recorded["cases"].as_array().expect("the cases");
    // An empty or short section would satisfy every assert below while comparing
    // nothing, so the count is asserted first.
    assert_eq!(cases.len(), 23, "the fixture carries 23 update-user cases");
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
    // The handle the recorded scene is cached under, which is the number the pin's
    // `RegionGridServicesConnector.AddRegion` 152-153 stored and `GetRegionByPosition`
    // 263-265 reads back. It comes from the fixture and not from a position this
    // file chose: the one case whose destination the region hosts itself asks for
    // exactly it, and every other case asks for a position it must not match — the
    // zero position included — so a stand-in handle of this file's own would answer
    // a lookup the pin asked the grid for.
    let scene_handle: u64 = recorded["scene"]["region_handle"]
        .as_str()
        .expect("the scene region handle")
        .parse()
        .expect("a region handle");
    // The principal the fixture seeds and the body writes back at 1445. Every
    // case's reply carries it or carries the zero id, and neither is generated.
    let avatar = recorded["avatar"]["principal"]
        .as_str()
        .expect("the seeded principal")
        .to_owned();
    let zero = "00000000-0000-0000-0000-000000000000";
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
    let mut with_password = 0;
    for case in cases {
        let label = case["label"].as_str().expect("a label");
        // Whether the recorded scene carried an authentication module. The one case
        // that does not is the scene Ferroan's absent `[AuthenticationService]
        // AuthenticationServerURI` is, and `ChangeUserPassword` 2641 reads the null
        // and 2647 skips the `SetPassword` — drawing the warning at 2652 either way,
        // which is not what the create body's step at 2585-2591 does.
        let auth_module = case["auth_module"]
            .as_bool()
            .unwrap_or_else(|| panic!("{label}: the case says whether its scene had one"));
        // Whether the body ran at all. The one case the plugin's own password check
        // at 227 refuses never enters it, so it never reaches 1347's request line
        // and never reaches the catch at 1451, and its reply carries no `avatar_uuid`
        // member at all. The run's own lines are required to agree with this reading
        // below.
        let body_ran = case["body_ran"]
            .as_bool()
            .unwrap_or_else(|| panic!("{label}: the case says whether its body ran"));
        let request = case["request"].as_str().expect("a request");
        // The cases whose request names a `user_password` member, counted here and
        // asserted after the loop. Seven carry the member and three run the step at
        // 1409, so the count is of the member's faces and not of the step's: the
        // empty, the nil and the two the cast at 1378 refuses are four of the seven,
        // and a fixture that lost one of those four would still answer every assert
        // below with the others in place.
        with_password += usize::from(request.contains("<member><name>user_password</name>"));
        let mut replies: Replies = HashMap::new();
        let mut expected: Expected = HashMap::new();
        // The recording's calls in the order it made them, kept beside the two maps
        // below: one list serves all three services, so this sequence is the order
        // the pin's body asked for them in, and the maps hold the same set whatever
        // order the calls arrived in. Only the calls the pin put on the wire are in
        // it. The ones its account connector answered from its own cache posted no
        // form and are counted beside it, and `SetPassword` reaches no service at
        // all and is collected as the argument pair it is.
        let mut recorded_order: Vec<Key> = Vec::new();
        let mut cached: Vec<Option<String>> = Vec::new();
        let mut set_password: Vec<(String, String, String)> = Vec::new();
        for line in case["service_calls"].as_array().expect("the service calls") {
            let line = line.as_str().expect("a service call line");
            match parse_call(line, label) {
                Call::Posted(key, reply, fields) => {
                    recorded_order.push(key.clone());
                    replies.insert(key.clone(), reply);
                    expected.insert(key, fields);
                }
                Call::Cached(principal) => cached.push(principal),
                Call::SetPassword {
                    principal,
                    password,
                    outcome,
                } => set_password.push((principal, password, outcome)),
            }
        }
        // How many forms the pin's accounts connector posted for the case, recorded
        // beside the calls it made. Two interface calls and one POST is the whole of
        // FIX 2's observation, and the two numbers are counted separately so a
        // replay that posted for a call the pin answered from its cache reddens here
        // rather than being served a reply it was never given.
        let account_posts = case["account_posts"].as_i64().unwrap_or_else(|| {
            panic!("{label}: the case says how many forms its connector posted")
        });
        let (base, serving, posted) = serve(replies).await;
        let seen: Arc<Mutex<Vec<(Uuid, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let admin = RemoteAdmin::new(&settings("s3cret-pass"))
            .unwrap_or_else(|error| panic!("{label}: {error}"))
            .with_services(AdminServices {
                accounts_uri: base.clone(),
                scope_id: scope,
                grid_user: GridUserClient::new(&base),
                // The oracle seeds an authentication service on every scene but the
                // one case whose seed names none, so the client stands or falls with
                // the case's own reading. It answers the pin connector's own bare
                // false and posts nothing, so the warning at 2652 is drawn whenever
                // the client is there and never by a post; what it records beside
                // that is the invocation FIX 3 asks to be witnessed.
                auth: auth_module.then(|| {
                    Arc::new(RecordingAuth {
                        client: AuthClient::new(&base),
                        seen: Arc::clone(&seen),
                    }) as Arc<dyn AuthenticationService>
                }),
                grid: GridClient::from_base(&base),
                // `XmlRpcUpdateUserAccountMethod` reads no inventory service, so the
                // body carries none and no recorded reply moves.
                inventory: None,
                region_id: scene_region,
                // The recorded scene's own handle, the number the pin's connector
                // cached the scene under. The one case whose destination the region
                // hosts itself asks for exactly this position and is answered from
                // it; the other twenty-two ask for positions it is not, the zero
                // position included, so each of those still reaches the grid.
                region_handle: scene_handle,
                // The map image module P5.77b (Q698) attaches for
                // `admin_refresh_map`. This body reads no module, so it carries the
                // off one.
                map_image: MapImageService::off(),
                // The name-keyed account cache the configured connector carries
                // across requests (Q694d). The pin builds its one `UserAccountCache`
                // when the connector starts (`RemoteUserAccountServiceConnector.cs`
                // 79) and the oracle's `UpdateAccounts` seeds one connector per case
                // (`Program.cs` 5352), so one cache per case is the reading this
                // replay reproduces: the two lookups a password case makes share it
                // and post one form between them, which is what the case's
                // `account_posts` and its `(cached)` line record.
                accounts_cache: Arc::new(AccountNameCache::new()),
            });
        // The pin's logger, captured: this thread's default, set before the
        // request runs. A guard dropped at the end of the case lets the next one
        // install its own; a global install would be process-wide state shared
        // with every other test in this binary.
        //
        // This file has one `#[tokio::test]` and not two, and the reason is that
        // a second one here lost log lines. `Dispatch::new` registers every
        // subscriber it builds with a process-global list of registrars and
        // rebuilds every registered callsite's cached `Interest` against that list
        // (`tracing-core` 0.1.36, `dispatcher.rs` 479 and `callsite.rs` 484–506),
        // and a callsite whose interest is `never` drops its event without
        // dispatching it at all — so a thread that fires one of this body's
        // callsites while that list is empty poisons it for every thread, and the
        // poison lasts until the next registration rebuilds it. A second test
        // driving the same body through the router did exactly that from this
        // file's own process, and the comparison below lost the lines of whatever
        // callsite it reached first; [the helper at the end of this test] drives
        // that same request instead, on this thread, under this subscriber.
        //
        // `with_max_level` is not decoration here. `tracing_subscriber::fmt()`
        // defaults to `Subscriber::DEFAULT_MAX_LEVEL`, which is INFO, so a run
        // under it captures no `Debug` line at all — and this body writes two that
        // the recording carries: 1411's "updating password for avatar" and 1436's
        // "Set home region". Without it the comparison would pass over a run
        // that logged neither, which is the vacuity `docs/found/Q694d.md` records
        // for the create replay's absence check on the same two lines.
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let caller = "127.0.0.1".parse().expect("the recorded caller");
        let reply = admin.handle(request.as_bytes(), caller, false).await;
        let Reply::Xml { body, cors: true } = reply else {
            panic!(
                "{label}: the pin's answer is the XML reply a found method carries, with the CORS header 1260 adds"
            );
        };
        let requests = posted.lock().unwrap_or_else(|poison| poison.into_inner());
        let text = String::from_utf8_lossy(&body).into_owned();
        // The recording carries the reply twice, as bytes and as text, and the two
        // are the same reply: a fixture whose hex and whose text drifted apart would
        // let the byte comparison below pass over a text no serializer wrote.
        let reply_text = case["reply"].as_str().expect("the reply");
        assert_eq!(
            reply_text
                .as_bytes()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            case["reply_hex"].as_str().expect("the reply hex"),
            "{label}: the fixture's two forms of the reply are one reply"
        );
        // The reply the pin's serializer wrote, byte for byte. Nothing is
        // substituted: the principal is seeded, so the bytes are the pin's own.
        let expected_reply = hex(case["reply_hex"].as_str().expect("the reply hex"));
        assert_eq!(
            text.as_bytes(),
            expected_reply.as_slice(),
            "{label}: the reply the pinned InvokeXmlRpcMethod wrote"
        );
        // The avatar the reply carries, and whether it carries one at all: 1445
        // writes the seeded principal on the success path and the catch at 1451
        // writes the zero id on every throw the body made, so a case whose body ran
        // carries one of the two, and a case the plugin's own check refused — which
        // never entered the body and so never reached 1451 — carries no such member.
        let succeeded = text.contains("<member><name>success</name><value><boolean>1</boolean>");
        if body_ran {
            let wanted = if succeeded { avatar.as_str() } else { zero };
            assert!(
                text.contains(&format!(
                    "<member><name>avatar_uuid</name><value><string>{wanted}</string>"
                )),
                "{label}: the reply carries the {} avatar",
                if succeeded { "seeded" } else { "zero" }
            );
        } else {
            assert!(
                !text.contains("<name>avatar_uuid</name>"),
                "{label}: a request the checks refused carries no avatar member"
            );
        }
        // The recording's own reading of the reply's members, against the members
        // the reply carries: the same names, in the same order, with the same text.
        let recorded_members: Vec<(String, String)> = case["reply_members"]
            .as_array()
            .expect("the reply members")
            .iter()
            .map(|member| {
                let name = member["name"].as_str().expect("a member name").to_owned();
                (name, recorded_member_text(member, label))
            })
            .collect();
        assert_eq!(
            reply_members_in(&text),
            recorded_members,
            "{label}: the members the pin's hashtable held and the ones the reply carries"
        );
        // The arguments that produced it, against the recording's own account of
        // them. The count is asserted first so a call the body made and the
        // recording does not name — or one it named and the body did not — fails
        // here rather than passing on a shorter comparison.
        assert_eq!(
            requests.len(),
            recorded_order.len(),
            "{label}: the calls the recording names, across the three services"
        );
        // Then their order and their keys, which the two maps above cannot see: the
        // recording's one list is the order the pin asked for the calls in, so a
        // body that moved the position lookup after the account lookup, or asked
        // the account service once instead of twice, posts the same set of calls and
        // would be served the same replies. Compared as the whole key, so the two
        // `getaccount` calls are told apart by the scope each carried.
        let posted_order: Vec<Key> = requests
            .iter()
            .map(|request| {
                (
                    request.path.clone(),
                    field(request, "METHOD").to_owned(),
                    posted_scope(&request.fields),
                )
            })
            .collect();
        assert_eq!(
            posted_order, recorded_order,
            "{label}: the order and the scope the pin made the calls in"
        );
        for request in requests.iter() {
            let key = (
                request.path.clone(),
                field(request, "METHOD").to_owned(),
                posted_scope(&request.fields),
            );
            // Matched on all three halves of the stub's dispatch key, so a call that
            // reached the right service on the wrong endpoint, under the wrong
            // method, or at the wrong scope is a failure here and not a reply the
            // transport happened to swallow.
            let want = expected.get(&key).unwrap_or_else(|| {
                panic!(
                    "{label}: a posted call the recording does not name: {} METHOD={}",
                    request.path, key.1
                )
            });
            for (name, want_value) in want {
                assert!(
                    request.fields.iter().any(|(key, _)| key == name),
                    "{label}: the {name} cell is posted, METHOD={}",
                    key.1
                );
                assert_eq!(
                    field(request, name),
                    want_value.as_str(),
                    "{label}: the {name} posted, METHOD={}",
                    key.1
                );
            }
        }
        // FIX 2's wire half: the forms the run posted to the account service, against
        // the count the pin's own connector posted. The order above compares the run's
        // posts with the recording's calls; this number is the pin's independent count
        // of its forms, so a recording whose two halves disagreed reddens here too.
        let account_forms = requests
            .iter()
            .filter(|request| request.path == "/accounts")
            .count();
        assert_eq!(
            i64::try_from(account_forms).expect("a count of posted forms"),
            account_posts,
            "{label}: the forms posted to the account service, against the {account_posts} \
             the pin's connector posted for {} interface calls",
            account_forms + cached.len()
        );
        // FIX 2's cache half: every call the pin answered from its own cache named the
        // seeded principal, which is the principal the run's own cache has to answer for the
        // same name without posting. Asserted against the fixture's seeded row and not
        // against the run, because for the one case whose scene carries no
        // authentication service there is no invocation below to read it back out of.
        for principal in cached.iter().flatten() {
            assert_eq!(
                principal, &avatar,
                "{label}: the call the pin's connector answered from its cache"
            );
        }
        // FIX 3: the `SetPassword` the pin made at 2648 and the two arguments it
        // handed. The count is asserted first so a run that reached the call the
        // recording does not name, or one it named and the run did not, fails here and
        // not on a shorter comparison; then each pair; and then the password against
        // the request the fixture recorded, which is what says the body handed over
        // the member 1378 read and not a constant of its own. The refusal is the pin's
        // and is kept: the connector's bare false draws the warning at 2652, which the
        // log comparison below holds to.
        let observed = seen
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        assert_eq!(
            observed.len(),
            set_password.len(),
            "{label}: the SetPassword invocations the run made and the ones recorded"
        );
        for ((principal, password), (want_principal, want_password, outcome)) in
            observed.iter().zip(&set_password)
        {
            assert_eq!(
                principal.to_string(),
                want_principal.as_str(),
                "{label}: the principal 2648 was handed"
            );
            assert_eq!(
                password, want_password,
                "{label}: the password 2648 was handed"
            );
            assert_eq!(
                outcome, "False",
                "{label}: the pin's authentication service refuses the password"
            );
            assert!(
                request.contains(&format!(
                    "<member><name>user_password</name><value><string>{password}</string>"
                )),
                "{label}: the password handed over is the one the recorded request carried"
            );
        }
        drop(requests);
        // The lines the pin's logger emitted, in its order, with the prefix stripped
        // as Q688's convention has it. The count is not asserted against a constant
        // here — this body logs between one and seven lines depending on which steps
        // it reached — so the equality below, against a recording that is never
        // empty, is what fixes it.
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
        // The parsed messages and the bytes they were parsed out of, both read under
        // one lock: a comparison that fails over the parsed half alone cannot say
        // whether the run wrote a line the parser did not recognise or wrote no line
        // at all, and the two are different defects.
        let (captured, written) = {
            let buffer = lines.lock().unwrap_or_else(|poison| poison.into_inner());
            (
                captured_messages(&buffer),
                String::from_utf8_lossy(&buffer).into_owned(),
            )
        };
        assert!(
            !captured.is_empty(),
            "{label}: the run logged at the remote-admin target"
        );
        assert_eq!(
            captured, expected_logs,
            "{label}: the log lines\nthe run wrote:\n{written}"
        );
        // The recording's `body_ran`, cross-checked against the run's own lines
        // rather than taken on trust: 1347's request line is the first thing the
        // body writes and the first thing the plugin's password check at 227 keeps
        // from it, so a run that reached the body logged it and a run the check
        // refused did not.
        assert_eq!(
            captured
                .first()
                .is_some_and(|line| line == "UpdateUserAccount: new request"),
            body_ran,
            "{label}: the request line at 1347 is there exactly when the body ran"
        );
        // `UpdateUserAppearance` (1442) is Q695's (P5.76c) and this row writes no
        // reply member for it, so neither of the two lines it would log appears in
        // any case: the update reply is byte-identical without it.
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
    // The two counts above are read back out of the fixture rather than asserted
    // against a constant this file made up, so a fixture that lost a case cannot
    // quietly stop covering the face it is the only case for.
    let no_auth: Vec<&Value> = cases
        .iter()
        .filter(|case| case["auth_module"].as_bool() == Some(false))
        .collect();
    assert_eq!(
        no_auth.len(),
        1,
        "the fixture carries the one case whose scene has no authentication service"
    );
    // That one case is the only witness of the face `ChangeUserPassword` 2647 draws
    // and the create body's step at 2585-2591 does not: the set skipped, the warning
    // at 2652 drawn anyway, and the reply still saying success.
    assert!(
        no_auth[0]["logs"]
            .as_array()
            .is_some_and(|logs| logs.iter().any(|line| {
                line.as_str().is_some_and(|line| {
                    line == "[RADMIN]: Unable to set password for account Alpha Avatar."
                })
            })),
        "the case whose scene has no authentication service still warns of the password it did not set"
    );
    assert_eq!(
        with_password, 7,
        "the fixture carries the seven cases whose request names a password member"
    );
    through_the_region_s_own_listener(&recorded, cases).await;
}

/// The recorded request from one end of the region's remote-admin door to the
/// other: a real HTTP POST to the axum router the region mounts, over a socket,
/// against the loopback stub, and the pin's reply bytes back.
///
/// Every case the caller drives reaches `RemoteAdmin::handle` directly, which is
/// the dispatch the listener reaches but not the listener: the router's own
/// bounds, its `ConnectInfo` and the reply's status and headers sit between a
/// caller and the body, and Q694a recorded that a link appended after the
/// witness's needle is outside it. The case driven here is the one that names a
/// password and a position and is answered with a home, so the pin makes four
/// interface calls and posts three forms — the account lookup at the scene's
/// scope, the position and the home, the fourth call being the one
/// `ChangeUserPassword` makes at `UUID.Zero` that its connector answers from its
/// own cache — and the stub holds all three by the time the reply is read.
///
/// A helper of the test above and not a second `#[tokio::test]` in this file, for
/// the reason the comment inside that test's loop gives: a second test here drove
/// this same body from another thread with no subscriber of its own, and
/// `tracing`'s process-global callsite interest cache dropped the log lines the
/// comparing test then required. This one compares no log lines, so it needs no
/// subscriber, and running it on the test's own thread is what keeps the other
/// half's comparison whole.
async fn through_the_region_s_own_listener(recorded: &Value, cases: &[Value]) {
    // Counted and not merely found, so a fixture that grew a second case naming a
    // password, a position and a home reddens here rather than quietly driving a
    // different one and leaving the comment above describing neither.
    let homes: Vec<&Value> = cases
        .iter()
        .filter(|case| {
            case["request"]
                .as_str()
                .is_some_and(|request| request.contains("<member><name>user_password</name>"))
                && case["service_calls"].as_array().is_some_and(|calls| {
                    calls.iter().any(|call| {
                        call.as_str()
                            .is_some_and(|call| call.starts_with("SetHome "))
                    })
                })
        })
        .collect();
    assert_eq!(
        homes.len(),
        1,
        "the fixture carries one case that names a password, a position and a home"
    );
    let case = homes[0];
    let label = case["label"].as_str().expect("a label");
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
    // As in the test above: the recorded scene's own handle, which this case asks
    // the grid for at a position the scene is not cached under.
    let scene_handle: u64 = recorded["scene"]["region_handle"]
        .as_str()
        .expect("the scene region handle")
        .parse()
        .expect("a region handle");

    let mut replies: Replies = HashMap::new();
    let mut expected: Expected = HashMap::new();
    for line in case["service_calls"].as_array().expect("the service calls") {
        // Only the calls the pin posted are served here. The one `ChangeUserPassword`
        // makes at `UUID.Zero` its connector answers from its own cache is not in the
        // map, and a body that posted for it would find no cell to answer from — which
        // is the same refusal the test above's post count makes, seen from the other
        // end.
        if let Call::Posted(key, reply, fields) =
            parse_call(line.as_str().expect("a service call line"), label)
        {
            replies.insert(key.clone(), reply);
            expected.insert(key, fields);
        }
    }
    let (base, serving, posted) = serve(replies).await;
    let admin = RemoteAdmin::new(&settings("s3cret-pass"))
        .unwrap_or_else(|error| panic!("{label}: {error}"))
        .with_services(AdminServices {
            accounts_uri: base.clone(),
            scope_id: scope,
            grid_user: GridUserClient::new(&base),
            auth: Some(Arc::new(AuthClient::new(&base)) as Arc<dyn AuthenticationService>),
            grid: GridClient::from_base(&base),
            inventory: None,
            region_id: scene_region,
            region_handle: scene_handle,
            map_image: MapImageService::off(),
            // The connector's name cache, one for this run as the pin builds one per
            // connector (`RemoteUserAccountServiceConnector.cs` 79). This test posts
            // one request, so the cache serves the request's own second lookup and
            // nothing across runs.
            accounts_cache: Arc::new(AccountNameCache::new()),
        });

    // The listener the region mounts: the same router and the same `ConnectInfo`
    // `main.rs` serves a server of its own through.
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind an ephemeral port");
    let address = socket.local_addr().expect("the bound address");
    let listener = tokio::spawn(async move {
        axum::serve(
            socket,
            RemoteAdmin::router(Arc::new(admin))
                .into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .expect("the listener serves");
    });

    let response = reqwest::Client::new()
        .post(format!("http://{address}/"))
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(case["request"].as_str().expect("a request").to_owned())
        .send()
        .await
        .expect("the listener answers");
    assert_eq!(
        response.status().as_u16(),
        200,
        "{label}: the found method answers 200"
    );
    let body = response.bytes().await.expect("the reply");
    let expected_reply = hex(case["reply_hex"].as_str().expect("the reply hex"));
    assert_eq!(
        body.as_ref(),
        expected_reply.as_slice(),
        "{label}: the reply the listener carried back"
    );

    let requests = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    let posted_order: Vec<Key> = requests
        .iter()
        .map(|request| {
            (
                request.path.clone(),
                field(request, "METHOD").to_owned(),
                posted_scope(&request.fields),
            )
        })
        .collect();
    let recorded_order: Vec<Key> = case["service_calls"]
        .as_array()
        .expect("the service calls")
        .iter()
        .filter_map(|line| {
            let line = line.as_str().expect("a service call line");
            match parse_call(line, label) {
                Call::Posted(key, _, _) => Some(key),
                // The call the pin's connector answered from its own cache posted no
                // form, and `SetPassword` reaches no service at all, so neither is in
                // an order the run's posts can be held to.
                Call::Cached(_) | Call::SetPassword { .. } => None,
            }
        })
        .collect();
    assert_eq!(
        posted_order, recorded_order,
        "{label}: the calls the listener's run made, in the order the pin made them"
    );
    // FIX 2 through the listener as well: the pin's own count of the forms its
    // accounts connector posted for this case, against the count the run posted.
    let account_posts = case["account_posts"]
        .as_i64()
        .unwrap_or_else(|| panic!("{label}: the case says how many forms its connector posted"));
    let account_forms = requests
        .iter()
        .filter(|request| request.path == "/accounts")
        .count();
    assert_eq!(
        i64::try_from(account_forms).expect("a count of posted forms"),
        account_posts,
        "{label}: the forms posted through the listener, against the {account_posts} the pin's posted"
    );
    for request in requests.iter() {
        let key = (
            request.path.clone(),
            field(request, "METHOD").to_owned(),
            posted_scope(&request.fields),
        );
        let want = expected
            .get(&key)
            .unwrap_or_else(|| panic!("{label}: a posted call the recording does not name"));
        for (name, want_value) in want {
            assert_eq!(
                field(request, name),
                want_value.as_str(),
                "{label}: the {name} posted through the listener"
            );
        }
    }
    drop(requests);
    serving.abort();
    listener.abort();
}
