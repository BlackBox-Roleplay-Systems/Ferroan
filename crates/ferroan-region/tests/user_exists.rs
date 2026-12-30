#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The remote-admin `admin_exists_user` body (P5.76a1, Q694a), checked against
//! `fixtures/remote-admin/user-exists.json`, which `tools/remote-admin-oracle`
//! writes from the pinned C# at Pin10 `7dbaf74dd6`: `XmlRpcUserExistsMethod`
//! (`RemoteAdminPlugin.cs` 1264-1301) run through the pin's own
//! `InvokeXmlRpcMethod` (215-242) over a scene whose account service and grid
//! user service the fixture seeds, with every recorded request, the reply the
//! pin's serializer wrote, the `[RADMIN]:` lines the pin's logger emitted, the
//! cells the pin's services would have put on the wire, and the two date
//! spellings D37 names at the fixture's root.
//!
//! Nothing here is compared against a Ferroan round trip. Each case serves the
//! fixture's two cells from a stub of the two services on one loopback port,
//! drives the recorded request through the real dispatch (`RemoteAdmin::handle`)
//! and compares the reply byte for byte with the pin's, then compares the form
//! fields Ferroan's clients posted with the service calls the recording names,
//! and the log lines the run emitted with the pin's. The last test reads the
//! fixture's date probes: the texts the pinned runtime wrote, and what
//! Ferroan's parser reads back out of them.
//!
//! Regenerate with `cargo xtask remote-admin generate`.

use std::sync::{Arc, Mutex};

use ferroan_region::config::RemoteAdminSettings;
use ferroan_region::grid::{GridClient, GridUserClient};
use ferroan_region::remote_admin::{AccountNameCache, AdminServices, RemoteAdmin, Reply};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

fn fixture() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/remote-admin/user-exists.json"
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

/// A reply with no `result` map, which both connectors read as a null:
/// `SendAndGetReply` requires `replyData` to hold a non-null `result` and is a
/// `Dictionary<string, object>` otherwise (`UserAccountServicesConnector.cs`
/// 390-398), and `ServerUtils.ParseXmlResponse` answers an empty document with
/// an empty dictionary and no exception (509-526).
const MISS: &str = "<ServerResponse/>";

/// The stub's reply to one path, or `None` when the stub answers nothing and
/// the connection closes: the transport failure the pin's connector catches and
/// answers with a null (`UserAccountServicesConnector.cs` 382-398).
struct Services {
    accounts: Option<String>,
    grid: Option<String>,
}

/// One request the stub received: its first line, which carries the path the
/// two services are told apart by, and its decoded form fields. The recording's
/// `service_calls` are the pin's own account of what its body asked the two
/// services for; this is the other half of that comparison — what Ferroan's
/// clients actually posted. A stub that answered from the path alone would serve
/// the seeded cell to a body that posted the wrong name, the wrong scope or the
/// wrong user id, and would still answer the recorded reply.
#[derive(Debug)]
struct Posted {
    path: String,
    fields: Vec<(String, String)>,
}

/// `application/x-www-form-urlencoded`: `+` for a space and `%XX` per octet.
/// The values the two services carry are names, uuids and method names, none of
/// which needs an escape, so a decoder that decoded nothing would compare equal
/// on every recorded case; it decodes anyway, because the field it reads is the
/// one a caller's own text reaches.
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
/// field — which is the failure the assertions below name, not a pass.
fn field<'a>(posted: &'a Posted, name: &str) -> &'a str {
    posted
        .fields
        .iter()
        .find(|(key, _)| key == name)
        .map_or("", |(_, value)| value)
}

/// The request's first line and its body. The body is read to its declared
/// length before the stub answers: a reply written while the client is still
/// posting would surface as a broken pipe on the client and read as a transport
/// failure the case did not ask for. A request carrying no `Content-Length`
/// contributes an empty body, which no recorded case posts to.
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

/// Both services on one loopback port, answering with the bodies the case's
/// fixture names, and recording every request it took. One connection per
/// request, closed after the reply, which is what the pin's
/// `SynchronousRestFormsRequester` makes of them.
async fn serve(
    services: Services,
) -> (String, tokio::task::JoinHandle<()>, Arc<Mutex<Vec<Posted>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port");
    let base = format!(
        "http://{}",
        listener.local_addr().expect("the bound address")
    );
    let accounts = services.accounts.map(Arc::new);
    let grid = services.grid.map(Arc::new);
    let serving_accounts = accounts.clone();
    let serving_grid = grid.clone();
    let posted: Arc<Mutex<Vec<Posted>>> = Arc::new(Mutex::new(Vec::new()));
    let serving_posted = Arc::clone(&posted);
    let serving = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let accounts = serving_accounts.clone();
            let grid = serving_grid.clone();
            let recorded = Arc::clone(&serving_posted);
            tokio::spawn(async move {
                let Some((first_line, body)) = read_request(&mut socket).await else {
                    return;
                };
                // Recorded before the reply is written, so a request the case
                // got an answer to is in the list by the time the caller has
                // that answer.
                recorded
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(Posted {
                        path: first_line.split(' ').nth(1).unwrap_or_default().to_owned(),
                        fields: decode_form(&String::from_utf8_lossy(&body)),
                    });
                let body = if first_line.starts_with("POST /accounts ") {
                    accounts.as_deref()
                } else if first_line.starts_with("POST /griduser ") {
                    grid.as_deref()
                } else {
                    None
                };
                let Some(body) = body else {
                    // No reply at all: the socket closes and the caller sees a
                    // transport failure, which the method reads as a null.
                    return;
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(body.as_bytes()).await;
                let _ = socket.flush().await;
            });
        }
    });
    (base, serving, posted)
}

/// Every recorded case, end to end: the pin's reply byte for byte, the pin's log
/// lines, and the pin's service-call arguments, over a stub of the two services
/// serving the fixture's own cells.
///
/// The account stub answers the pin's `result` map with the recorded
/// `PrincipalID` and a miss with a reply carrying no `result`, which
/// `SendAndGetReply` reads as a null account (364-400); the grid-user stub
/// answers the recorded `Login` cell — the `DateTime.ToString()` text
/// `GridUserInfo.ToKeyValuePairs` puts on the wire (IGridUserService.cs 95) —
/// and a missing row with no `result`, which the connector reads as a null
/// `GridUserInfo` (GridUserServicesConnector.cs 220-237). The envelope is
/// `<ServerResponse>` with a `type="List"` map, the shape both the pin's
/// `ServerUtils` and Ferroan's encoder write; only the cells are the pin's.
///
/// Because the stub picks its reply from the request path, the recorded
/// `service_calls` are the only thing in the fixture that witnesses what
/// Ferroan asked the two services *for*, so each case compares the stub's
/// posted fields against them: the two halves of the account's name, the scope
/// both calls carry, and the user id the grid-user call names. A body that
/// posted a different name, scope or user id is answered the same and would
/// otherwise answer the recorded reply unchanged.
#[tokio::test]
async fn the_recorded_user_exists_cases_answer_what_the_pin_answers() {
    let recorded = fixture();
    let cases = recorded["cases"].as_array().expect("the cases");
    // An empty or short section would satisfy every assert below while
    // comparing nothing, so the count is asserted first.
    assert_eq!(cases.len(), 11, "the fixture carries 11 user-exists cases");
    let scope: Uuid = recorded["scope_id"]
        .as_str()
        .expect("the scope")
        .parse()
        .expect("a scope uuid");
    for case in cases {
        let label = case["label"].as_str().expect("a label");
        let principal = case["principal"].as_str();
        let cell = case["login_cell"].as_str();
        // The one case whose account service is the pin's own connector rather
        // than the stub, read off the name the recording carries. The branch is
        // not free to go wrong unnoticed: a case it misreads is served a reply
        // the pin never answered, and the byte comparison below reddens.
        let silent = case["account_service"].as_str()
            == Some("UserAccountServicesConnector with an empty server URI");
        let (base, serving, posted) = serve(Services {
            accounts: if silent {
                None
            } else if let Some(principal) = principal {
                Some(format!(
                    "<ServerResponse><result type=\"List\">\
                     <PrincipalID>{principal}</PrincipalID>\
                     </result></ServerResponse>"
                ))
            } else {
                Some(MISS.to_owned())
            },
            grid: match cell {
                Some(cell) => Some(format!(
                    "<ServerResponse><result type=\"List\">\
                     <UserID>{}</UserID><Login>{cell}</Login>\
                     </result></ServerResponse>",
                    principal.expect("a login cell belongs to a seeded principal")
                )),
                None => Some(MISS.to_owned()),
            },
        })
        .await;
        let admin = RemoteAdmin::new(&settings("s3cret-pass"))
            .unwrap_or_else(|error| panic!("{label}: {error}"))
            .with_services(AdminServices {
                accounts_uri: if silent { String::new() } else { base.clone() },
                scope_id: scope,
                grid_user: GridUserClient::new(&base),
                // The authentication client P5.76a2 (Q694b) adds. `admin_exists_user`
                // reads no authentication service — `XmlRpcUserExistsMethod` 1264-1301
                // touches the scope, the account and the grid user and nothing else —
                // so this body carries none and the recorded replies do not move.
                auth: None,
                // The grid, inventory and region P5.76a3 (Q694c) adds. As above,
                // `admin_exists_user` reads none of them — `CreateUser`'s grid and
                // inventory calls are not on this body's path — so the values this
                // construction carries move no recorded reply.
                grid: GridClient::from_base(&base),
                inventory: None,
                region_id: Uuid::nil(),
                // The handle `admin_update_user` compares a requested position
                // against when it decides the destination is this region's own
                // (Q694d FIX 1). `XmlRpcUserExistsMethod` reads no home and no
                // position, so this construction carries a zero handle beside the
                // nil region and the recorded replies do not move.
                region_handle: 0,
                // The map image module P5.77b (Q698) attaches for
                // `admin_refresh_map`. `admin_exists_user` reads no module, so
                // this body carries the off one and the recorded replies do not
                // move.
                map_image: ferroan_region::map_upload::MapImageService::off(),
                // The name-keyed account cache the configured connector carries
                // across requests (Q694d). This body's own by-name read goes
                // straight to the post and never reaches it, so the cache is
                // carried here unread; the fixture it belongs to holds no
                // `(cached)` line, which is the witness the read stays off it.
                accounts_cache: Arc::new(AccountNameCache::new()),
            });
        // The pin's logger, captured: this thread's default, set before the
        // request runs. A guard dropped at the end of the case lets the next
        // one install its own; a global install would be process-wide state
        // shared with every other test in this binary.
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
        // The reply the pin's serializer wrote, byte for byte.
        assert_eq!(
            body,
            hex(case["reply_hex"].as_str().expect("hex")),
            "{label}: the reply the pinned InvokeXmlRpcMethod wrote"
        );
        // The arguments that produced it, against the recording's own account of
        // them. The stub answers from the path alone, so this is the half of the
        // comparison that turns a wrong argument into a failure: without it a
        // body posting the two halves of the name the wrong way round, a wrong
        // scope, or the wrong user id to `getgriduserinfo` would still be served
        // the seeded cell and still answer the recorded reply. `METHOD` and the
        // two protocol-version fields are what the pin's connectors post
        // (UserAccountServicesConnector.cs 89-102) but the recording does not
        // carry them, so nothing here claims them either.
        let mut expected_accounts: Vec<(&str, &str, &str)> = Vec::new();
        let mut expected_grid: Vec<&str> = Vec::new();
        for line in case["service_calls"].as_array().expect("the service calls") {
            let line = line.as_str().expect("a service call line");
            if let Some(rest) = line.strip_prefix("GetUserAccount name=") {
                let (names, scope) = rest.split_once(" scope=").unwrap_or_else(|| {
                    panic!("{label}: the recorded name is not followed by a scope: {line:?}")
                });
                let (scope, _) = scope.split_once(" -> ").unwrap_or_else(|| {
                    panic!("{label}: the recorded call is not followed by its outcome: {line:?}")
                });
                let (first, last) = names.split_once(' ').unwrap_or_else(|| {
                    panic!("{label}: the recorded name is not two words: {line:?}")
                });
                // A recorded name that grew past two words would otherwise be
                // read as a first name and a last name carrying the rest, and
                // the comparison below would then ask Ferroan for that same
                // wrong pair. Redden instead.
                assert!(
                    !last.contains(' '),
                    "{label}: the recorded name is not two words: {line:?}"
                );
                expected_accounts.push((first, last, scope));
            } else if let Some(rest) = line.strip_prefix("GetGridUserInfo id=") {
                let (id, _) = rest.split_once(" -> ").unwrap_or_else(|| {
                    panic!("{label}: the recorded call is not followed by its outcome: {line:?}")
                });
                expected_grid.push(id);
            } else {
                panic!("{label}: a service call line this comparison does not read: {line:?}");
            }
        }
        let requests = posted.lock().unwrap_or_else(|poison| poison.into_inner());
        let accounts: Vec<&Posted> = requests
            .iter()
            .filter(|request| request.path == "/accounts")
            .collect();
        let grid: Vec<&Posted> = requests
            .iter()
            .filter(|request| request.path == "/griduser")
            .collect();
        assert_eq!(
            (accounts.len(), grid.len()),
            (expected_accounts.len(), expected_grid.len()),
            "{label}: the calls the recording names, per service"
        );
        for (index, (first, last, scope)) in expected_accounts.iter().enumerate() {
            let request = accounts[index];
            assert_eq!(
                field(request, "FirstName"),
                *first,
                "{label}: the first name posted, call {index}"
            );
            assert_eq!(
                field(request, "LastName"),
                *last,
                "{label}: the last name posted, call {index}"
            );
            assert_eq!(
                field(request, "ScopeID"),
                *scope,
                "{label}: the scope posted, call {index}"
            );
        }
        for (index, id) in expected_grid.iter().enumerate() {
            let request = grid[index];
            assert_eq!(
                field(request, "UserID"),
                *id,
                "{label}: the user id posted, call {index}"
            );
        }
        drop(requests);
        // The lines the pin's logger emitted, in its order, with the prefix
        // stripped as Q688's convention has it. The count is asserted before
        // the comparison: a recording whose logs section came back short, and a
        // capture broken by a target-spelling move, would otherwise pass on two
        // empty vectors. The pin writes the request line (1266) and one of the
        // completion line (1300) or the catch (234-235), so a case whose body
        // ran always has two; a body that never ran has the catch alone, or the
        // guard's warning (255) and then the catch, which is the wrong-password
        // case's two.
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
        let ran = case["body_ran"].as_bool().expect("a flag");
        if ran {
            assert_eq!(
                expected_logs.len(),
                2,
                "{label}: the pin's method logs the request line and one of the two endings"
            );
        } else {
            assert!(
                (1..=2).contains(&expected_logs.len()),
                "{label}: a case the body never reached logs the catch, and the password guard's warning beside it"
            );
        }
        let captured = {
            let buffer = lines.lock().unwrap_or_else(|poison| poison.into_inner());
            captured_messages(&buffer)
        };
        assert!(
            !captured.is_empty(),
            "{label}: the run logged at the remote-admin target"
        );
        assert_eq!(captured, expected_logs, "{label}: the log lines");
        drop(_guard);
        serving.abort();
    }
}

/// D37's two spellings, read back from the fixture's own probes: the texts the
/// pinned runtime wrote for five instants, the read-back the pinned runtime
/// itself gives, and what Ferroan's parser makes of each. The probe section is
/// the reference for `parse_general_date`'s acceptance, so a text the pin
/// writes and Ferroan refuses would redden here rather than in a constant this
/// file made up.
#[test]
fn both_spelling_cells_read_back_to_the_instant_they_name() {
    let recorded = fixture();
    assert_eq!(
        recorded["login"]["epoch_unix"].as_i64(),
        Some(0),
        "the pin answers 0 for a login at the epoch, which is the never-logged-in case's lastlogin"
    );
    let spellings = recorded["login"]["spellings"]
        .as_array()
        .expect("the spellings");
    assert_eq!(spellings.len(), 5, "the fixture probes five instants");
    for probe in spellings {
        let unix = probe["unix"].as_i64().expect("an instant");
        let instant = i32::try_from(unix).expect("an instant that fits an i32");
        assert!(
            probe["en_us_reads_back"].as_bool().expect("a flag")
                && probe["invariant_reads_back"].as_bool().expect("a flag"),
            "{unix}: the pinned runtime reads both spellings back to the instant"
        );
        for spelling in ["en_us", "invariant"] {
            let text = probe[spelling]
                .as_str()
                .unwrap_or_else(|| panic!("a {spelling} text"));
            assert_eq!(
                ferroan_services::griduser::parse_general_date(text),
                Some(instant),
                "{spelling} {text:?} for {unix}"
            );
        }
    }
}
