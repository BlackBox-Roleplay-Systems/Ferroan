// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q34f: the profiles `POST /` route serves the `ConnectInfo` peer the
//! trust-gate handlers read, and the composition that feeds it lives in
//! `main`'s `axum_serve` — `into_make_service_with_connect_info::<SocketAddr>()`
//! — not in the router. The wire-layer replays inject `MockConnectInfo` at the
//! router, so nothing else in the tree exercises the real extractor against a
//! real listener: without the composition every `POST /` answers the 500 the
//! missing extension earns, with the suite green (the first compare run met
//! exactly that, d618547bf's commit message). This test drives the shipped
//! binary the way the live compare drives it — an ini selecting
//! `[UserProfilesService]` over copies of the committed SQLite fixtures, the
//! process spawned and the port polled — and posts the one body whose answer
//! is deterministic whatever the store holds: a method the registry does not
//! carry, which the server answers `-32600` "No handler defined" under HTTP
//! 200 — the same answer the trust recording carries for a disabled section.
//! A reply that is not the 200 JSON-RPC answer is the extractor failing, so
//! the test reddens when the composition is dropped.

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
            "ferroan-robust-connect-info-{tag}-{}-{nanos}-{}",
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

#[test]
fn the_profiles_route_serves_the_connect_info_the_trust_gate_reads() {
    let dir = TempDir::new("serving");
    let profiles_db = dir.path("UserProfiles.db");
    let accounts_db = dir.path("UserAccount.db");
    fs::copy(fixture("UserProfiles.db"), &profiles_db).unwrap();
    fs::copy(fixture("UserAccount.db"), &accounts_db).unwrap();

    let port = free_port();
    let ini = format!(
        "[Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n\
         [UserProfilesService]\n    Enabled = true\n    \
         LocalServiceModule = \"OpenSim.Services.UserProfilesService.dll:UserProfilesService\"\n    \
         StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={profiles};Version=3;\"\n    \
         UserAccountService = \"OpenSim.Services.UserAccountService.dll:UserAccountService\"\n\n\
         [DatabaseService]\n    \
         StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={accounts};Version=3;\"\n",
        profiles = profiles_db.display(),
        accounts = accounts_db.display(),
    );
    fs::write(dir.path("OpenSim.Server.GridServer.ini"), ini).unwrap();
    let stderr_log = fs::File::create(dir.path("robust.stderr")).unwrap();

    let child = Command::new(env!("CARGO_BIN_EXE_ferroan-robust"))
        .current_dir(&dir.0)
        .env_remove("LOGDIR")
        // The child writes its stderr to the file; the readiness loop
        // reopens the path when it needs the text.
        .stderr(Stdio::from(stderr_log.try_clone().unwrap()))
        .spawn()
        .unwrap();
    let mut child = ChildGuard(child);

    // The listener binds once the sections have opened; a child that died
    // before then refuses its own stderr into the panic.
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
            "the process never opened the profiles port {port}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    // The one body whose answer the store cannot change: an unregistered
    // method, which the server answers `-32600` "No handler defined" under
    // HTTP 200. The raw
    // content type is the JSON-RPC one the route requires — a missing or
    // other type is the 404 before the handlers run — and the peer address
    // the composition feeds is the one this connection carries.
    let body = r#"{"id":"1","jsonrpc":"2.0","method":"a_method_this_registry_does_not_carry","params":{}}"#;
    let request = format!(
        "POST / HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json-rpc\r\n\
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
    let (head, reply) = text
        .split_once("\r\n\r\n")
        .expect("a status line and a reply");

    assert!(
        head.starts_with("HTTP/1.1 200"),
        "the reply is not the 200 the route answers — the ConnectInfo extractor \
         failing earns the 500 this composition feeds it; reply head: {head:?}, body: {reply:?}"
    );
    assert!(
        reply.contains("\"code\":-32600"),
        "the reply is not the no-handler answer: {reply:?}"
    );
}
