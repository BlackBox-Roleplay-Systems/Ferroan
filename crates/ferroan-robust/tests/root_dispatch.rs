// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q816: the mixed setup the pin serves on one root, driven through the
//! shipped binary. `[LoginService]`, `[GridInfoService]` and
//! `[UserProfilesService]` together — the three sections the pin's one
//! `BaseHttpServer` carries on `POST /` (`BaseHttpServer.cs` 659-693 at
//! Pin10 `7dbaf74dd6`) — start one process, bind one port and answer every
//! arm of the content-type switch there. Before Q816 this combination was
//! refused at startup twice over, because axum gives a path one owner and
//! each connector mounted its own `POST /`.
//!
//! Every assertion here is an answer the pin gives and a wrong merge cannot:
//! the grid-info table answers over XML-RPC on the same listener that
//! answers the login table's `login_to_simulator` and the profiles
//! registry's JSON-RPC, so a dispatch that owns only one connector, or one
//! that routes by section order instead of by content type, reddens. The
//! three arms are told apart by their own spellings — the found XML-RPC
//! branch carries `Access-Control-Allow-Origin: *` and the not-found branch
//! does not (`BaseHttpServer.cs` 1260, 1262-1269); JSON-RPC always answers
//! HTTP 200 with `-32600` for a method the registry does not carry, and the
//! LLSD arm answers `application/llsd+xml`.
//!
//! The spawn and poll pattern is `login_mount.rs`'s, the stores are copies
//! of the committed SQLite fixtures, and grid and presence run on the Null
//! provider, so the test needs no database service beyond the profiles
//! account store.

use std::fs;
use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static DIRS: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        // The startup gate's naming: pid, nanoseconds and a per-process
        // counter, so the Drop only ever removes a directory this run
        // created.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "ferroan-robust-root-dispatch-{tag}-{}-{nanos}-{}",
            std::process::id(),
            DIRS.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Kills the child when the test ends on any path, so a failing assertion
/// cannot leave a served process behind.
struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A port nothing else holds: bind the ephemeral one, read it, release it.
/// The spawn right after claims it; a process that beats the test to the port
/// makes the child fail to bind, which the readiness loop turns into its own
/// panic naming the child's stderr.
fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    port
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite")
        .join(name)
}

fn login_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/login")
        .join(name)
}

fn call(method: &str, members: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><methodCall><methodName>{method}</methodName>\
         <params><param><value><struct>{members}</struct></value></param></params></methodCall>"
    )
}

fn member(name: &str, value: &str) -> String {
    format!("<member><name>{name}</name><value><string>{value}</string></value></member>")
}

/// One POST of `body` to the root under `content_type`, and the reply's
/// head and body. An empty `content_type` sends no `Content-Type` header at
/// all, which is the pin's `default` arm's input.
fn post(addr: SocketAddr, content_type: &str, body: &str) -> (String, String) {
    let header = if content_type.is_empty() {
        String::new()
    } else {
        format!("Content-Type: {content_type}\r\n")
    };
    let request = format!(
        "POST / HTTP/1.1\r\nHost: {addr}\r\n{header}\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    text.split_once("\r\n\r\n")
        .map(|(head, reply)| (head.to_string(), reply.to_string()))
        .expect("a status line and a reply")
}

/// The header lines of a reply head, lower-cased, as `name -> value`.
fn headers(head: &str) -> Vec<(String, String)> {
    head.lines()
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_lowercase(), value.trim().to_lowercase()))
        .collect()
}

fn header(head: &str, name: &str) -> Option<String> {
    headers(head)
        .into_iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

/// The ini the pin's mixed setup needs: the login seam's seven sections over
/// copies of the committed fixtures, the profiles service over its two
/// SQLite stores, and `[GridInfoService]` with the values `robust_ini`
/// writes (`xtask/src/grid.rs`), so the same three sections the live
/// harness selects are the ones this test serves.
fn mixed_ini(port: u16, dir: &TempDir) -> String {
    let mut sections = String::new();
    for (section, store, module) in [
        (
            "UserAccountService",
            "UserAccount.db",
            "OpenSim.Services.UserAccountService.dll:UserAccountService",
        ),
        (
            "AuthenticationService",
            "AuthStore.db",
            "OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService",
        ),
        (
            "GridUserService",
            "GridUserStore.db",
            "OpenSim.Services.GridUserService.dll:GridUserService",
        ),
        (
            "AvatarService",
            "Avatar.db",
            "OpenSim.Services.AvatarService.dll:AvatarService",
        ),
        (
            "InventoryService",
            "XInventoryStore.db",
            "OpenSim.Services.InventoryService.dll:XInventoryService",
        ),
    ] {
        let database = dir.path(store);
        fs::copy(fixture(store), &database).unwrap();
        sections.push_str(&format!(
            "[{section}]\n    LocalServiceModule = \"{module}\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source={path};Version=3;\"\n\n",
            path = database.display(),
        ));
    }
    // The profiles pair, in the shape `profiles_connect_info.rs` serves: the
    // service over its own store and the account store behind
    // `[DatabaseService]`, which carries no module of its own.
    let profiles_db = dir.path("UserProfiles.db");
    let accounts_db = dir.path("UserAccount.db");
    fs::copy(fixture("UserProfiles.db"), &profiles_db).unwrap();
    fs::copy(fixture("UserAccount.db"), &accounts_db).unwrap();
    sections.push_str(&format!(
        "[UserProfilesService]\n    Enabled = true\n    \
         LocalServiceModule = \"OpenSim.Services.UserProfilesService.dll:UserProfilesService\"\n    \
         StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={profiles};Version=3;\"\n    \
         UserAccountService = \"OpenSim.Services.UserAccountService.dll:UserAccountService\"\n\n\
         [DatabaseService]\n    \
         StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={accounts};Version=3;\"\n\n",
        profiles = profiles_db.display(),
        accounts = accounts_db.display(),
    ));
    format!(
        "[Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n\
         {sections}\
         [GridService]\n    \
         LocalServiceModule = \"OpenSim.Services.GridService.dll:GridService\"\n    \
         StorageProvider = \"OpenSim.Data.Null.dll\"\n\n\
         [PresenceService]\n    \
         LocalServiceModule = \"OpenSim.Services.PresenceService.dll:PresenceService\"\n    \
         StorageProvider = \"OpenSim.Data.Null.dll\"\n\n\
         [LoginService]\n    LocalServiceModule = \"{module}\"\n    \
         UserAccountService = \"OpenSim.Services.UserAccountService.dll:UserAccountService\"\n    \
         AuthenticationService = \"OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\"\n\n\
         [GridInfoService]\n    login = http://127.0.0.1:{port}/\n    \
         gridname = Ferroan Test Grid\n    gridnick = ferroan\n",
        module = ferroan_services::login::PIN_MODULE,
    )
}

/// Spawn the mixed ini and wait for the listener, refusing the child's own
/// stderr into the panic when it died first.
fn serve_mixed(dir: &TempDir, port: u16) -> ChildGuard {
    let ini = mixed_ini(port, dir);
    fs::write(dir.path("OpenSim.Server.GridServer.ini"), ini).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_ferroan-robust"))
        .current_dir(&dir.0)
        .env_remove("LOGDIR")
        .stdout(Stdio::null())
        .stderr(Stdio::from(
            fs::File::create(dir.path("robust.stderr")).unwrap(),
        ))
        .spawn()
        .unwrap();
    let mut child = ChildGuard(child);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if TcpStream::connect(addr).is_ok() {
            break;
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            let mut stderr = String::new();
            fs::File::open(dir.path("robust.stderr"))
                .unwrap()
                .read_to_string(&mut stderr)
                .unwrap();
            panic!("the process exited before serving ({status}): {stderr}");
        }
        assert!(
            Instant::now() < deadline,
            "the process never opened the mixed root's port {port}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    child
}

/// The whole point of Q816 in one test: three connectors that each owned
/// `POST /` on their own now answer on the one root, told apart by content
/// type, over one listener in one process.
#[test]
fn the_mixed_setup_answers_every_arm_on_the_one_root() {
    let dir = TempDir::new("mixed");
    let port = free_port();
    let _child = serve_mixed(&dir, port);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));

    // The grid-info table, over XML-RPC. `GridInfoServerInConnector.cs` 51
    // registers `get_grid_info`; the reply is the struct the configured
    // section carries, `platform` first.
    let (head, reply) = post(addr, "text/xml", &call("get_grid_info", ""));
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "the grid-info arm did not answer: {head:?}, body: {reply:?}"
    );
    assert!(
        reply.contains("<name>gridname</name>") && reply.contains("Ferroan Test Grid"),
        "the grid-info reply is not the configured section: {reply:?}"
    );
    assert!(
        reply.contains("<name>platform</name>") && reply.contains("OpenSim"),
        "the grid-info reply lost the pin's own platform member: {reply:?}"
    );
    // The found branch of the switch adds the CORS header (`BaseHttpServer.cs`
    // 1260); the grid-info registrations pass `keepAlive: false`, so the
    // connection closes on a 200 too.
    assert_eq!(
        header(&head, "access-control-allow-origin").as_deref(),
        Some("*"),
        "the found XML-RPC branch lost its CORS header: {head:?}"
    );
    assert_eq!(
        header(&head, "connection").as_deref(),
        Some("close"),
        "the grid-info registration's keepAlive: false did not reach the wire: {head:?}"
    );

    // The login table on the same root, answering the recorded bytes.
    let (head, reply) = post(
        addr,
        "text/xml",
        &call(
            "login_to_simulator",
            &(member("first", "Fixture")
                + &member("last", "Resident")
                + &member("passwd", "secret")),
        ),
    );
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "the login arm did not answer on the merged root: {head:?}, body: {reply:?}"
    );
    let recorded = fs::read(login_fixture("failed-user-problem.xml")).unwrap();
    assert_eq!(
        reply.as_bytes(),
        recorded.as_slice(),
        "the login reply is not the recorded UserProblem bytes"
    );

    // The profiles registry on the same root, under its own content type:
    // a method the registry does not carry is HTTP 200 with `-32600`
    // "No handler defined", never the XML-RPC `-32601` and never a 404.
    let body = r#"{"id":"1","jsonrpc":"2.0","method":"a_method_this_registry_does_not_carry","params":{}}"#;
    let (head, reply) = post(addr, "application/json-rpc", body);
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "the JSON-RPC arm did not answer on the merged root: {head:?}, body: {reply:?}"
    );
    assert!(
        reply.contains("\"code\":-32600"),
        "the JSON-RPC arm is not the no-handler answer: {reply:?}"
    );

    // The same arm under a name the connector *does* register, which is the
    // half the previous pair of assertions cannot see. `-32600` is what an
    // empty registry and a full one alike answer for a name neither carries,
    // so only a registered name tells `main.rs`'s hand-off of the connector's
    // own registry apart from a hand-off of `JsonRpcRegistry::new()` — and
    // `UserProfilesConnector.cs` 88-105 registers `avatarpicksrequest` among
    // the eighteen. Whatever its handler answers for an unseeded store, the
    // answer is the handler's and not the dispatch's no-handler envelope, so
    // this reddens on an empty registry and stays green on any of them.
    let body = r#"{"id":"1","jsonrpc":"2.0","method":"avatarpicksrequest","params":{}}"#;
    let (head, reply) = post(addr, "application/json-rpc", body);
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "the JSON-RPC arm did not answer a registered method: {head:?}, body: {reply:?}"
    );
    assert!(
        !reply.contains("\"code\":-32600"),
        "a registered name answered the no-handler envelope, so the merged root was handed an empty registry rather than the connector's: {reply:?}"
    );

    // The same XML-RPC body with no `Content-Type` at all takes the pin's
    // `default` arm, so the grid-info table still answers.
    let (head, reply) = post(addr, "", &call("get_grid_info", ""));
    assert!(
        head.starts_with("HTTP/1.1 200") && reply.contains("Ferroan Test Grid"),
        "a missing content type did not reach the XML-RPC arm: {head:?}, body: {reply:?}"
    );

    // The LLSD arm, which the login connector holds as the root's default
    // handler (`LLLoginServiceInConnector.cs` 113).
    let llsd = "<llsd><map><key>first</key><string>Fixture</string><key>last</key>\
                <string>Resident</string><key>passwd</key><string>secret</string>\
                </map></llsd>";
    let (head, reply) = post(addr, "application/llsd+xml", llsd);
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "the LLSD arm did not answer on the merged root: {head:?}, body: {reply:?}"
    );
    assert_eq!(
        header(&head, "content-type").as_deref(),
        Some("application/llsd+xml"),
        "the LLSD arm answered another content type: {head:?}"
    );
}

/// The two answers the pin tells apart inside the XML-RPC arm: a method the
/// table carries and one it does not. The not-found branch answers
/// `SERVER_ERROR_METHOD` with **no** CORS header, the found branch with it
/// (`BaseHttpServer.cs` 1260 and 1262-1269), so a merge that answered every
/// root call the same way reddens here.
#[test]
fn the_found_and_the_not_found_branches_are_told_apart() {
    let dir = TempDir::new("branches");
    let port = free_port();
    let _child = serve_mixed(&dir, port);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));

    let (head, _found) = post(addr, "text/xml", &call("get_grid_info", ""));
    assert_eq!(
        header(&head, "access-control-allow-origin").as_deref(),
        Some("*"),
        "the found branch lost its CORS header: {head:?}"
    );
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "the found branch did not answer 200: {head:?}"
    );

    let (head, reply) = post(
        addr,
        "text/xml",
        &call("a_method_no_connector_registers", ""),
    );
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "the not-found branch is not a 200 fault: {head:?}, body: {reply:?}"
    );
    assert!(
        reply.contains("-32601"),
        "the not-found branch is not SERVER_ERROR_METHOD: {reply:?}"
    );
    assert_eq!(
        header(&head, "access-control-allow-origin"),
        None,
        "the not-found branch carries the CORS header the pin withholds: {head:?}"
    );
}
