// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q36g1: the mount serves the login wire. An ini selecting
//! `[LoginService]` with the pin's module and the seven sections the seam
//! requires starts the process — the refusal Q36a gated is gone — and the
//! two methods the connector registers answer through it:
//! `login_to_simulator` over the empty account store answers the recorded
//! `UserProblem` bytes (`fixtures/login/failed-user-problem.xml`, the pin's
//! own serialization of the static the null-account path at
//! `LLLoginService.cs` 442-448 answers), and `set_login_level` answers the
//! gate's `{"success": "false"}` while `AllowRemoteSetLoginLevel` is off
//! (303-309), the pin's own spelling the port keeps.
//!
//! The stores are copies of the committed SQLite fixtures and presence runs
//! on the Null provider, so the test needs no database service; the spawn
//! and poll pattern is `profiles_connect_info.rs`'s. The success reply is
//! not asserted here: it needs a simulation service this build does not
//! serve yet, and the flow recordings (`fixtures/login/flow/success.*`) are
//! the success evidence, replayed offline by
//! `crates/ferroan-services/tests/login_flow.rs`.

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
        // counter, so the Drop below only ever removes a directory this run
        // created.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "ferroan-robust-login-mount-{tag}-{}-{nanos}-{}",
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

/// One XML-RPC call body: the method and the one struct param the handlers
/// read (`LLLoginHandlers.cs` 57 and 159's `Params[0]`).
fn call(method: &str, members: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><methodCall><methodName>{method}</methodName>\
         <params><param><value><struct>{members}</struct></value></param></params></methodCall>"
    )
}

fn member(name: &str, value: &str) -> String {
    format!("<member><name>{name}</name><value><string>{value}</string></value></member>")
}

/// One POST of `body` to the root, and the reply's head and body.
fn post(addr: SocketAddr, body: &str) -> (String, String) {
    let request = format!(
        "POST / HTTP/1.1\r\nHost: {addr}\r\nContent-Type: text/xml\r\n\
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

#[test]
fn the_mount_answers_login_and_set_login_level_through_the_wire() {
    let dir = TempDir::new("mount");
    // One copy per store, the way a standalone region's SQLite config uses
    // one file per service. The grid and presence services run on the Null
    // provider: the grid store's Null arm keeps its own map, and presence's
    // Null data needs no database — neither is read before the account
    // lookup refuses this login.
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
    let port = free_port();
    let ini = format!(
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
         AuthenticationService = \"OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\"\n",
        module = ferroan_services::login::PIN_MODULE,
    );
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

    // The listener binds once the sections have opened; a child that died
    // before then refused its own startup, and the stderr is the refusal.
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
            "the process never opened the login port {port}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    // The login over the empty account store: the pin's null-account path
    // (442-448) answers `UserProblem`, and the reply is the recorded static
    // byte for byte — the recording, not a Ferroan round trip, is the
    // evidence the wire carries it.
    let (head, reply) = post(
        addr,
        &call(
            "login_to_simulator",
            &(member("first", "Fixture")
                + &member("last", "Resident")
                + &member("passwd", "secret")),
        ),
    );
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "the login reply is not the 200 the route answers: {head:?}, body: {reply:?}"
    );
    let recorded = fs::read(login_fixture("failed-user-problem.xml")).unwrap();
    assert_eq!(
        reply.as_bytes(),
        recorded.as_slice(),
        "the login reply is not the recorded UserProblem bytes"
    );

    // `set_login_level` with the gate off (the default, 123): the pin's own
    // `{"success": "false"}` — the string, not the bool — and none of the
    // account, auth or store reads the gate would have let through.
    let (head, reply) = post(
        addr,
        &call(
            "set_login_level",
            &(member("first", "Fixture")
                + &member("last", "Resident")
                + &member("passwd", "secret")
                + &member("level", "137")),
        ),
    );
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "the set-level reply is not the 200 the route answers: {head:?}, body: {reply:?}"
    );
    assert!(
        reply
            .contains("<member><name>success</name><value><string>false</string></value></member>"),
        "the set-level reply is not the gate's answer: {reply:?}"
    );
}
