// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q37a2a: the gatekeeper's seat on the root dispatch, driven through the
//! shipped binary.
//!
//! `GatekeeperServerConnector.cs` 56–63 reads `[GatekeeperService]` and
//! leaves the service null when the section is absent, and 89–90 registers
//! `link_region` and `get_region` on the root when it is there. The arm in
//! `main.rs` that does the registering is the one piece of this item no other
//! test reaches — `tests/grid/gatekeeper.rs`'s replay runs the service and the
//! document builders in-process — so both arms are driven here through the
//! process itself, from one ini with the section and one without it and nothing
//! else between them.
//!
//! The on arm posts the recording's own bytes. The request is the body
//! `fixtures/hg-baseline/baselines.json` holds for grid a's `link_region`
//! "unknown name" probe, and the reply is compared with the body the pin's C#
//! answered it, after the one substitution the run's own port needs: the
//! gatekeeper URL the reply's `external_name` carries is the ini's
//! `GatekeeperURI`, which this test writes as its own listener's address and
//! the recording wrote as grid a's fixed one. Every other byte stands as it is
//! — the seven members, the ordinal order the serializer writes them in, the
//! capitalised `False`, the self-closing `<string />` for the empty image URL
//! and the nil uuid. A gate deleted, a table emptied or a member renamed
//! reddens this.
//!
//! `get_region` has no recorded probe, so no capture witnesses its bytes and
//! none is claimed here. What is asserted is that the name is answered rather
//! than refused, and that the answer carries the two members `GetRegionCore`
//! writes when the region is null — `message` and `result` in ordinal order,
//! `result` the lowercase `false` this document spells where `link_region`'s
//! carries the capitalised pair.
//!
//! The store is the Null provider, so no region exists and the lookup the
//! pin's handler makes answers the null it answers here: `link_region` refuses
//! with "Region not found" and `get_region` with the teleport destination's
//! absence. `[GridInfoService]` is in both inis so the root dispatch is
//! non-empty on the off arm, where the answer under test is the `-32601` fault
//! and not the listener's own 404.

#[path = "port_harness/mod.rs"]
mod port_harness;

use port_harness::free_port;
use std::fs;
use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static DIRS: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        // `startup_gate.rs`'s naming: pid, nanoseconds and a per-process
        // counter, so the Drop only ever removes a directory this run created.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "ferroan-robust-gatekeeper-{tag}-{}-{nanos}-{}",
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

/// The recorded pair, as the fixture holds it: the lowercase hex back to text.
fn fixture() -> serde_json::Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/hg-baseline/baselines.json");
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["pin"], ferroan_http::REFERENCE_TRANQUILLITY_REVISION);
    assert_eq!(value["suite"].as_str(), Some("hg-baselines"));
    value
}

fn unhex(text: &str) -> String {
    let bytes: Vec<u8> = text
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("hex"), 16).expect("a hex pair")
        })
        .collect();
    String::from_utf8(bytes).expect("the recording is UTF-8")
}

/// One of the two grids' recorded `link_region` probes, by its label.
fn probe(label: &str, grid: usize) -> serde_json::Value {
    let fixture = fixture();
    let probes = fixture["grids"][grid]["gatekeeper"]
        .as_array()
        .expect("the grids carry their gatekeeper probes");
    probes
        .iter()
        .find(|probe| probe["label"].as_str() == Some(label))
        .unwrap_or_else(|| panic!("the recording carries no {label} probe"))
        .clone()
}

/// The ini both runs share, with the gatekeeper's section as the only
/// difference between them.
fn ini(port: u16, gatekeeper: bool) -> String {
    let section = if gatekeeper {
        format!(
            "[GatekeeperService]\n    \
             GridService = \"OpenSim.Services.GridService.dll:GridService\"\n    \
             PresenceService = \"OpenSim.Services.PresenceService.dll:PresenceService\"\n    \
             GatekeeperURI = \"http://127.0.0.1:{port}/\"\n\n"
        )
    } else {
        String::new()
    };
    format!(
        "[Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n\
         [GridService]\n    \
         LocalServiceModule = \"OpenSim.Services.GridService.dll:GridService\"\n    \
         StorageProvider = \"OpenSim.Data.Null.dll\"\n\n\
         [PresenceService]\n    \
         LocalServiceModule = \"OpenSim.Services.PresenceService.dll:PresenceService\"\n    \
         StorageProvider = \"OpenSim.Data.Null.dll\"\n\n\
         [GridInfoService]\n    login = http://127.0.0.1:{port}/\n    \
         gridname = Ferroan Test Grid\n    gridnick = ferroan\n\n\
         {section}"
    )
}

/// How many times a start is attempted before the child's own output is the
/// failure. The count `service_ports.rs` carries and for the same reason: a
/// number this process has not handed to another of its tests can refuse only
/// because a process outside this one took it between the handout and the
/// child's bind, and a fresh draw answers that.
const START_ATTEMPTS: usize = 5;

/// How long one attempt waits for the process to name the port.
const LISTENER_WAIT: Duration = Duration::from_secs(60);

/// The file the process's stdout goes to: its INFO lines, and so the one line
/// that says the process bound a port.
const LINES: &str = "stdout";

/// The file the process's stderr goes to: the refusal a child that would not
/// start writes, because the listener binds once every store has opened.
const ERRORS: &str = "robust.stderr";

/// Write the ini, spawn the process and wait for the process's own line saying
/// it opened the port, retrying only a start the host refused on the number.
///
/// The wait is for the child's account of a port and not for an answer, which
/// is what `service_ports.rs` does and why. [`free_port`] releases the number
/// it draws, so a process outside this one can hold it between the handout and
/// the child's bind, and a loop that polls the port alone is satisfied by that
/// stranger: the test then posts its request to the stranger and reads whatever
/// the stranger does with it, which on a busy host is a reset while reading.
/// The line each listener writes names the address and the port it bound, is
/// written after the bind and is flushed as it is written, so the wait reads
/// those lines instead. A child that could not bind writes a refusal and ends
/// rather than naming a port, and the next attempt draws a fresh number.
///
/// Only that refusal is retried. [`Refusal::Failed`] is a child that failed for
/// a reason of its own — an ini it would not read, a store it could not open,
/// a plugin it could not load, an exit before it attempted any bind at all —
/// and a fresh draw answers none of those: it spends the attempts and then
/// reports the last failure, so the first one's cause is never read. Those are
/// surfaced where they happened.
fn serve(tag: &str, gatekeeper: bool) -> (ChildGuard, SocketAddr, TempDir) {
    let dir = TempDir::new(tag);
    let mut refusal = String::new();
    for _ in 1..=START_ATTEMPTS {
        let port = free_port();
        fs::write(
            dir.path("OpenSim.Server.GridServer.ini"),
            ini(port, gatekeeper),
        )
        .unwrap();
        // Both streams are captured whichever one the failure message reads:
        // the wait needs the process's own listener line, which goes to stdout,
        // and the refusal a child that would not start writes goes to stderr.
        let lines = fs::File::create(dir.path(LINES)).unwrap();
        let errors = fs::File::create(dir.path(ERRORS)).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_ferroan-robust"))
            .current_dir(&dir.0)
            .env_remove("LOGDIR")
            .stdout(Stdio::from(lines))
            .stderr(Stdio::from(errors))
            .spawn()
            .unwrap();
        let mut child = ChildGuard(child);
        let outcome = opened_in_time(&dir, port, &mut child);
        match outcome {
            Ok(()) => {
                let addr = SocketAddr::from(([127, 0, 0, 1], port));
                return (child, addr, dir);
            }
            Err(Refusal::Taken(text)) => {
                // The host refused the number and the child is on its way out.
                // Kill it before the next attempt writes over the files it is
                // read back from, then draw a fresh number and start again.
                drop(child);
                refusal = text;
            }
            Err(Refusal::Failed(text)) => {
                // Not this test's number to retry. The child is killed by the
                // guard as it goes, and its own words are the failure.
                drop(child);
                panic!("{text}");
            }
        }
    }
    panic!("{refusal}");
}

/// Why a start did not reach the wait's answer, and what may be done with it.
enum Refusal {
    /// Something outside this process holds the number the child was given, so
    /// the child's bind was refused and a fresh draw can answer it.
    Taken(String),
    /// The child failed for a reason of its own. A fresh draw answers none of
    /// those, so this is reported on its first occurrence.
    Failed(String),
}

/// Sort a child's refusal into [`Refusal`] by what the child itself wrote.
///
/// The exit status cannot do it: a child that could not bind and a child that
/// hit a fault both leave with status 1 and both write one line. The text can,
/// because the line is the refusal `main` produced and a bind refusal names
/// the address being taken.
fn classify(text: String) -> Refusal {
    if is_address_taken(&text) {
        Refusal::Taken(text)
    } else {
        Refusal::Failed(text)
    }
}

/// Whether `refusal` is this host saying an address is already taken.
///
/// The text is this host's own — the C library's message and this host's number
/// for `EADDRINUSE`, 98 on Linux, 48 on macOS and 10048 on Windows — so it is
/// derived here by taking one address twice rather than named as a table that
/// would be wrong on a host it did not come from. The kind's own name is
/// accepted beside it, for a text carrying the debug form of the same error.
fn is_address_taken(refusal: &str) -> bool {
    if refusal.contains("AddrInUse") {
        return true;
    }
    let held = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let address = held.local_addr().expect("the address it bound");
    let taken = std::net::TcpListener::bind(address)
        .expect_err("the socket above holds this address");
    refusal.contains(&taken.to_string())
}

/// Wait for the process to say it opened this port, and for it to still be
/// running when that line arrives.
///
/// The error is what a start gives up on: the child's exit and the output it
/// wrote before it went, sorted by [`classify`] into the refusal a fresh draw
/// can answer and the failure no draw can.
fn opened_in_time(
    dir: &TempDir,
    port: u16,
    child: &mut ChildGuard,
) -> Result<(), Refusal> {
    let deadline = Instant::now() + LISTENER_WAIT;
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            return Err(classify(exited(
                dir,
                status,
                &format!("opening the port {port}"),
            )));
        }
        if opened(dir, port) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the process never opened the port {port}: {}",
            output(dir)
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    // The port is named by the process's own line for it, and the child has to
    // still be running: it binds before it serves, so a child that could not
    // bind is on its way out and a port answering may be another's.
    match child.0.try_wait().unwrap() {
        Some(status) => Err(classify(exited(
            dir,
            status,
            "keeping the port it had opened",
        ))),
        None => Ok(()),
    }
}

/// Whether the process has written the line saying it bound this port.
///
/// The line names the address and the port, is written after the bind, and is
/// flushed as it is written, so it is the process's own account of a port it
/// holds. A port that answers is not: any process outside this one can hold it.
fn opened(dir: &TempDir, port: u16) -> bool {
    let Ok(lines) = fs::read_to_string(dir.path(LINES)) else {
        return false;
    };
    let named = format!("{},", SocketAddr::from(([127, 0, 0, 1], port)));
    lines
        .lines()
        .any(|line| line.contains("listener on") && line.contains(&named))
}

/// What the child wrote to the two files its streams were pointed at, read
/// back. A wait that gives up has to say what the process said: without it the
/// failure is the wait's and not the process's, and a line the process never
/// wrote cannot be told from one it wrote somewhere else.
fn output(dir: &TempDir) -> String {
    let read = |name: &str| fs::read_to_string(dir.path(name)).unwrap_or_default();
    format!("stdout {} stderr {}", read(LINES), read(ERRORS))
}

/// A child that is no longer running: its exit and the output it wrote before
/// it went, read back from the files its streams were pointed at.
fn exited(dir: &TempDir, status: std::process::ExitStatus, what: &str) -> String {
    format!(
        "the process exited before {what} ({status}): {}",
        output(dir)
    )
}

/// One POST of `body` to the root as XML-RPC, and the reply's head and body.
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

fn method_call(name: &str, members: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodCall>\
         <methodName>{name}</methodName><params><param><value><struct>\
         {members}</struct></value></param></params></methodCall>"
    )
}

fn member(name: &str, value: &str) -> String {
    format!("<member><name>{name}</name><value><string>{value}</string></value></member>")
}

/// The on arm: the recording's request answered with the recording's reply,
/// and `get_region` answered where the off arm refuses it.
#[test]
fn the_section_registers_the_pair_and_answers_the_recording() {
    let (_child, addr, _dir) = serve("on", true);
    let port = addr.port();

    // The recorded request, posted unchanged, and the recorded reply it owes.
    let recorded_probe = probe("link_region unknown name", 0);
    let request = recorded_probe["body"]
        .as_str()
        .expect("the probe carries its body")
        .to_owned();
    let (_head, reply) = post(addr, &unhex(&request));
    let recorded = unhex(
        recorded_probe["reply"]
            .as_str()
            .expect("the probe carries its reply"),
    );
    let theirs = "http://127.0.0.1:9010/";
    let ours = format!("http://127.0.0.1:{port}/");
    assert_eq!(
        recorded.matches(theirs).count(),
        1,
        "the recording names the gatekeeper URL once, so the substitution below \
         replaces the URL and nothing else: {recorded}"
    );
    assert_eq!(
        reply,
        recorded.replace(theirs, &ours),
        "the shipped binary did not answer the recording's request with the \
         recording's reply"
    );

    // `get_region`, which no probe records. The null region answers the two
    // members `GetRegionCore` writes for it, in ordinal order and with the
    // lowercase `result` this document spells.
    let (_head, reply) = post(
        addr,
        &method_call(
            "get_region",
            &member("region_uuid", "b7d4e2f9-5c18-4a63-9e07-2f8b1d64a3c5"),
        ),
    );
    assert!(
        reply.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse>"),
        "get_region was not answered as an XML-RPC reply: {reply:?}"
    );
    assert!(
        !reply.contains("-32601"),
        "the name was registered but not answered: {reply:?}"
    );
    assert_eq!(
        reply,
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><params><param>\
         <value><struct>\
         <member><name>message</name><value><string>The teleport destination could \
         not be found.</string></value></member>\
         <member><name>result</name><value><string>false</string></value></member>\
         </struct></value></param></params></methodResponse>",
        "the null region's document is not the two members the pin's hashtable \
         holds"
    );
}

/// The off arm: the same root, served by the same mount, refusing both names
/// while answering the name another connector registered.
#[test]
fn without_the_section_the_root_refuses_both_names() {
    let (_child, addr, _dir) = serve("off", false);

    for name in ["link_region", "get_region"] {
        let (head, reply) = post(addr, &method_call(name, ""));
        assert!(
            head.starts_with("HTTP/1.1 200"),
            "the root did not answer {name} at all: {head:?}, body: {reply:?}"
        );
        assert!(
            reply.contains("-32601") && reply.contains(name),
            "the unregistered name is not the pin's fault: {reply:?}"
        );
        assert!(
            !head.to_lowercase().contains("access-control-allow-origin"),
            "the not-found branch carries no CORS header (`BaseHttpServer.cs` \
             1262-1269): {head:?}"
        );
    }

    // The root is served: a name `GridInfoServerInConnector.cs` 51 registered
    // answers, so the refusals above are about the gatekeeper's names and not
    // about a dispatch that mounted nothing.
    let (_head, reply) = post(addr, &method_call("get_grid_info", ""));
    assert!(
        reply.contains("Ferroan Test Grid"),
        "the grid-info method did not answer on the same root: {reply:?}"
    );
}
