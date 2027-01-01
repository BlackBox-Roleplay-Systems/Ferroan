// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q843's live scenario (P4.32a): the two outbound script doors over the servers
//! this file starts, installed by the step a running region runs and not by a
//! test's own hand.
//!
//! Every **script-driven** run below calls
//! [`ScriptOutboundDoors::install`](ferroan_region::script_outbound::ScriptOutboundDoors::install)
//! — the installer `startup.rs`'s `stage_environment` calls beside
//! `set_service_source`, `install_chat_sink` and `set_server_teleport_sender` —
//! and never `set_http_request_door` or `set_remote_data_door` itself. The
//! thirteen runs at the end of this header do not: they build the transport
//! `install` hands the worker out of the same three calls and drive it
//! themselves, which witnesses a different half and is counted separately
//! rather than folded into this sentence. That is the difference between this
//! file and the two replays beside it: Q372's
//! `http_request_replay.rs` hands the frame a door it built with an inline
//! transport, and Q443's `remote_data_replay.rs` hands it a spy over a module it
//! built, so neither can tell a region that installs a door from one that
//! installs none. Here the doors come from the region's own configuration, over
//! the region's own `OutboundUrlFilter`, on a real socket to a real server.
//!
//! What each run witnesses:
//!
//! * a script asks a loopback server this file started and says the status and
//!   the body the server sent, and the server's own log carries the one request;
//! * the same, over a **name** rather than a literal, which is the case the
//!   brief names — the filter resolves it, judges the address it resolved to and
//!   the wire connects to that address and no other;
//! * a request the list refuses is refused, for a literal and for a name that
//!   resolves into a refused range, and the script sees the pin's own empty
//!   string (`fixtures/script-oracle/http-requests.txt`, the refusals section's
//!   `r5 []`) and no `http_response`;
//! * a **redirect** to an address the list refuses completes as the pin's 499
//!   with the pin's own text (the same recording's `r4`), and the refused
//!   server's log carries **no connection at all** — the module's own redirect
//!   judgement refusing before a second socket, which is a different witness from
//!   the connect-time gate the next paragraph names;
//! * a **hostname** the operator's disallow list carries, which only a resolver
//!   can answer, is refused at the connect gate with the refused server recording
//!   no connection. That run attaches a resolver of its own, and it is the one
//!   that witnesses `install` building both module filters over it: with the
//!   table alone the list would carry no address for the name, the entry would
//!   do nothing, and the script would read a body from a server the operator
//!   refused;
//! * a remote-data call opens a channel, an inbound request posted at the
//!   installed module reaches the script on that channel and the script's
//!   answer comes back as the answered reply;
//! * an outbound send answers the request key the pin's `SendRemoteData` gives,
//!   opens no socket, and writes its one line in the log once for the life of
//!   the region rather than once per send;
//! * `[XMLRPC] XmlRpcPort` decides whether the installed module is enabled, the
//!   pin's `IsEnabled()`;
//! * `close` ends both doors: the region's stop takes them off the frame, and a
//!   script then answers the pin's null-module case on both.
//!
//! Thirteen further runs reach the **transport** the door's worker calls rather
//! than a script, because what each of them is about stands above the socket a
//! script cannot see or is answered by the door's own pre-check first: a reply
//! past the prefix the script configured keeps its status; a response interrupted
//! mid-body keeps its status and gives no body, the pin assigning the body only
//! after its read loop completes; a connection that never opens carries the pin's
//! sentence; a service whose first permitted address is closed is reached on the
//! second; a name with one refused answer is refused whole before a socket, with
//! the refused server recording no connection; a configured exception hostname is
//! resolved again when its refresh is due; a first exception hostname whose
//! lookup outlasts the shared wait is skipped within the batch and the request
//! still answers; and the six the operator's route costs — a configured route
//! carrying the request in absolute form while its target records no connection,
//! an exception entry sending that same request to its own target instead, an
//! entry anchored to the request's own scheme-and-port text sending it to its
//! target where a host-only anchor leaves the route to carry it, a loopback
//! target going to its own target under a configured route, and a route that will
//! not accept the connection answering a 499 with no text, which is a divergence
//! and not the pin's answer.
//! See `transport` below for why those thirteen do not go through a script, and
//! what they still witness.
//!
//! Two things no **script-driven** run in this file witnesses, and the rows that
//! own them. The connect-time filter's own verdict over a name resolving into a
//! refused range cannot be read from a script: the module's early `check_allowed`
//! answers a refused address before the door's worker calls the wire at all, so
//! the two guards agree on every case a script can construct. The callers that go
//! straight to the wire and tell them apart are
//! `src/script_outbound.rs`'s `the_wire_refuses_a_blocked_address_before_the_socket`
//! and the `a_name_with_one_refused_answer_is_refused_whole_before_the_socket`
//! run below. And `llSendRemoteData`'s outbound **wire** is still
//! not installed — `RemoteDataDoor::send` is synchronous and runs on the frame
//! thread, so widening it is Q568's transport row (`docs/found/Q568.md`); what
//! the run above witnesses is the region's answer until that row lands, which is
//! the pin's failure shape, no socket and one line in the log.
//!
//! The scripts are this file's own and are not hash-pinned to a fixture, because
//! their URLs carry the ports the servers bound and a fixture's text cannot. The
//! statements they make are the pin's recorded ones, and the lines they say are
//! compared against what `fixtures/script-oracle/http-requests.txt` and
//! `remote-data.txt` carry for the same statements at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.

use std::collections::HashMap;
use std::io::Read;
use std::io::Write;
use std::net::Shutdown;
use std::net::TcpListener;
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;
use std::time::Instant;

use ferroan_config::Config;
use ferroan_outbound::Dns;
use ferroan_outbound::IpAnswer;
use ferroan_outbound::Resolver;
use ferroan_region::script_http::ScriptHttp;
use ferroan_region::script_http_door::HttpWire;
use ferroan_region::script_http_door::HttpWireResult;
use ferroan_region::script_outbound::ScriptOutboundDoors;
use ferroan_region::script_outbound::now_seconds;
use ferroan_region::script_outbound::read;
use ferroan_region::script_outbound::wire;
use ferroan_region::xmlrpc::XmlRpcReply;
use ferroan_region::xmlrpc::parse_call;
use ferroan_scene::notecard::ASSET_TYPE_LSL_TEXT;
use ferroan_scene::remote_data::RemoteDataDoor;
use ferroan_scene::{
    EngineLayout, INV_TYPE_LSL, InventoryItem, ObjectGroup, RegionNote, RegionScriptItem,
    RegionSink, TerrainFrame, blank_part,
};
use uuid::Uuid;

/// The longest any run waits for the sink's notes. The pin's own bodies sleep —
/// the filter refusal's one second (`LSLSystemAPI.cs` 15200), the remote-data
/// reply's three and the close's one (15548, 15563) — and the module's inbound
/// wait loop polls to nine seconds (`XMLRPCModule.cs` 485-489), so the cap
/// carries all of it with room for a loaded host.
const WAIT: Duration = Duration::from_secs(60);

/// The window that proves nothing more arrives, the shape both replays beside
/// this file use.
const QUIET: Duration = Duration::from_millis(1_500);

/// The bound on one request the test's servers read (AGENTS.md §6). A test's own
/// server is not a bound the diagnostics helper reports, and the rule is the
/// same: nothing outside is read without a cap.
const REQUEST_BYTE_CAP: usize = 8 * 1024;

/// The row's own id block, clear of every other row's.
const PRIM_UUID: u128 = 0x8430;
const PRIM_OWNER: u128 = 0x2222;
const PRIM_NAME: &str = "Prim";
const PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];

const ASK_PART: u128 = PRIM_UUID;
const ASK_ITEM: u128 = 0x843_0011;
const ASK_ASSET: u128 = 0x843_0021;
const NAME_PART: u128 = PRIM_UUID;
const NAME_ITEM: u128 = 0x843_0012;
const NAME_ASSET: u128 = 0x843_0022;
const REFUSE_PART: u128 = PRIM_UUID;
const REFUSE_ITEM: u128 = 0x843_0013;
const REFUSE_ASSET: u128 = 0x843_0023;
const HOP_PART: u128 = PRIM_UUID;
const HOP_ITEM: u128 = 0x843_0014;
const HOP_ASSET: u128 = 0x843_0024;
const CHANNEL_PART: u128 = PRIM_UUID;
const CHANNEL_ITEM: u128 = 0x843_0015;
const CHANNEL_ASSET: u128 = 0x843_0025;
const CLOSED_PART: u128 = PRIM_UUID;
const CLOSED_ITEM: u128 = 0x843_0016;
const CLOSED_ASSET: u128 = 0x843_0026;
const HOST_DENY_PART: u128 = PRIM_UUID;
const HOST_DENY_ITEM: u128 = 0x843_0017;
const HOST_DENY_ASSET: u128 = 0x843_0027;

/// The region's own name and tile, the ones the replays beside this file carry,
/// so the `X-SecondLife-Region` and position headers are the pin's.
const REGION: &str = "Unit test region";
const LOCATION: [u32; 2] = [1_000, 1_000];

/// The all-zeros key, which is what a refused call answers and what a closed
/// region answers on both doors.
const NIL: &str = "00000000-0000-0000-0000-000000000000";

/// A name the test's table resolves into a range the default list refuses
/// (`10.0.0.0/8`), and one it resolves to the loopback the test excepts.
const BLOCKED_NAME: &str = "blocked.example";
const ALLOWED_NAME: &str = "allowed.example";
const BLOCKED_ADDRESS: [u8; 4] = [10, 0, 0, 5];

/// A name the operator's disallow list carries as a **hostname** and the test's
/// table does not name: only a resolver can answer it, and only `install`
/// resolving the list with one makes the list carry an address for it.
const HOST_DENY_NAME: &str = "deny-by-name.example";

/// The three names the transport runs below answer, and the address beside
/// theirs that nothing serves.
///
/// A name resolving to [`CLOSED_ADDRESS`] and to the loopback a server bound, in
/// that order, is the service whose first address is closed; one carrying a
/// refused answer beside an allowed one is the case the pin's whole-set gate
/// refuses; and one the operator's exception list carries as a hostname is the
/// case whose address can go stale under the region.
const TWO_ADDRESS_NAME: &str = "two-address.example";
const MIXED_ANSWER_NAME: &str = "mixed-answer.example";
const STALE_EXCEPTION_NAME: &str = "stale-exception.example";

/// The two exception hostnames the rotation run's resolver holds. The first one's
/// second lookup — the one the due batch makes, the install having asked it
/// first — outlasts the shared two-second wait, so the batch skips the second
/// name and the request still answers.
const SLOW_FIRST: &str = "slow-first.example";
const SLOW_SECOND: &str = "slow-second.example";

/// The name the operator's proxy route is judged on, and the address it answers.
///
/// The route runs below ask for the same URL with the same lookup and differ only
/// in what `[Startup] HttpProxyExceptions` carries, so the pair witnesses
/// `WebProxy.IsBypassed`'s exception arm and not the lookup: a name the table
/// answers with the loopback a server bound is refused by the default list unless
/// the run excepts that endpoint, and every run excepts it.
const ROUTE_NAME: &str = "routed.example";

/// A second loopback address. The whole `127.0.0.0/8` is the loopback interface,
/// so a connection to it is refused and not routed anywhere, and no server in
/// this file ever binds it.
const CLOSED_ADDRESS: [u8; 4] = [127, 0, 0, 2];

/// The pin's per-request `HttpBodyMaxLen` (`HttpRequestModule.cs` 573): what a
/// script that passes no `HttpBodyMaxLen` parameter leaves the request at, and
/// what the transport's read is bounded by when the reply is longer.
const BODY_MAX_DEFAULT: i32 = 2048;

/// The long reply: thirty-two times the default prefix, and so past the handler's
/// own `MaxResponseContentBufferSize` (`2 * HttpBodyMaxLenMAX`, 172 and 210) as
/// well, which is the figure a transport reading to the end of the stream would
/// have refused against.
const LONG_BODY: usize = 65_536;

/// The two destinations an outbound send asks for. Neither is in the table the
/// install is given, which is the shape the module's own gate lets through: a
/// lookup that fails is the one its catch allows (`OutboundUrlFilter.cs`
/// 432-463), so both calls reach the region's transport and neither is refused
/// as a destination the filter names.
const SEND_FIRST: &str = "http://send.example/";
const SEND_SECOND: &str = "http://send-again.example/";
const SEND_PART: u128 = PRIM_UUID;
const SEND_ITEM: u128 = 0x843_0028;
const SEND_ASSET: u128 = 0x843_0029;

// ── The servers ──────────────────────────────────────────────────────────────

/// The reply a server's `/status` path sends: the status the script is to say
/// and the body it is to say beside it.
#[derive(Clone)]
struct Status {
    code: u16,
    reason: &'static str,
    /// Owned rather than `&'static` because one run answers a body the size of
    /// the pin's own default prefix and more, which a literal cannot carry.
    body: String,
}

/// A loopback HTTP server this file starts: a `TcpListener` on an ephemeral port
/// and one thread answering every request by path and recording every connection
/// it accepts.
///
/// The recording is what the filter's witness needs. A refusal read from a script
/// proves the module decided; an empty log on the refused server proves no socket
/// was opened, which is the claim the connect-time guard makes and which no
/// script-visible line carries.
struct Server {
    listener: TcpListener,
    port: u16,
    hits: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
    /// The `Location` the `/redirect` path names, set after both servers have
    /// bound so a redirect can name the other one's port.
    redirect_to: Arc<Mutex<Option<String>>>,
    joiner: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Server {
    /// Binds an ephemeral loopback port. Nothing is served until [`Server::serve`],
    /// so a run sets the status and the redirect first.
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("binds a loopback port");
        let port = listener.local_addr().expect("reads its own port").port();
        Self {
            listener,
            port,
            hits: Arc::new(Mutex::new(Vec::new())),
            stop: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(Status {
                code: 200,
                reason: "OK",
                body: "ok".to_owned(),
            })),
            redirect_to: Arc::new(Mutex::new(None)),
            joiner: Mutex::new(None),
        }
    }

    /// The status this server answers `/status` with.
    fn with_status(&self, status: Status) -> &Self {
        *self.status.lock().unwrap() = status;
        self
    }

    /// The `Location` this server's `/redirect` path names.
    fn redirecting_to(&self, location: String) -> &Self {
        *self.redirect_to.lock().unwrap() = Some(location);
        self
    }

    /// Starts the accept thread. Every request's path goes to [`Server::hits`],
    /// whether the answer is a reply or a refusal, so an empty log is a socket
    /// never opened and not a request never read.
    fn serve(&self) {
        let listener = self.listener.try_clone().expect("clones its listener");
        let hits = Arc::clone(&self.hits);
        let stop = Arc::clone(&self.stop);
        let status = Arc::clone(&self.status);
        let redirect_to = Arc::clone(&self.redirect_to);
        let joiner = std::thread::spawn(move || {
            listener
                .set_nonblocking(true)
                .expect("a listener goes non-blocking");
            while !stop.load(Ordering::Acquire) {
                let accepted = match listener.accept() {
                    Ok((stream, _peer)) => Some(stream),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => None,
                    Err(_) => break,
                };
                let Some(mut stream) = accepted else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                // **The accepted stream goes back to blocking before either
                // timeout is set.** An accepted stream inherits the listener's
                // non-blocking mode on Windows and does not on Linux, and
                // `set_read_timeout` and `set_write_timeout` have no effect on a
                // non-blocking stream, so on Windows both were inert: the read
                // below answered `WouldBlock` in the window before the request
                // arrived, `read_path` broke out with an empty buffer and the
                // reply went to a client that had not been read. Closing a
                // socket whose receive buffer still holds the request's bytes
                // sends a reset on Windows, and the client saw that as
                // `Failure { status_code: None, message: "" }` -- the two route
                // runs' own panic, on `checks (windows-latest)` for PR #1150.
                // Blocking mode is what Linux already handed this stream, so the
                // two platforms now agree and the 2 s bounds below bind.
                stream
                    .set_nonblocking(false)
                    .expect("an accepted stream goes blocking");
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .expect("a read timeout");
                stream
                    .set_write_timeout(Some(Duration::from_secs(2)))
                    .expect("a write timeout");
                let path = read_path(&mut stream);
                hits.lock().unwrap().push(path.clone());
                if path == "/truncated" {
                    // The reply the reference read loop measured at runtime
                    // 10.0.12: a 201 declaring 100 bytes and closing after `abc`.
                    // The status line and the length are written whole and the
                    // stream closes before the body they declare, so the client's
                    // read is interrupted mid-body.
                    let _ = stream.write_all(
                        b"HTTP/1.1 201 Created\r\nContent-Type: text/plain\r\n\
                          Content-Length: 100\r\nConnection: close\r\n\r\nabc",
                    );
                    let _ = stream.flush();
                    let _ = stream.shutdown(Shutdown::Both);
                    continue;
                }
                let reply = if path == "/redirect" {
                    match redirect_to.lock().unwrap().clone() {
                        Some(location) => (302, "Found", location, String::new()),
                        None => (404, "Not Found", String::new(), String::new()),
                    }
                } else {
                    let held = status.lock().unwrap().clone();
                    (held.code, held.reason, String::new(), held.body)
                };
                let _ = write_reply(&mut stream, &reply);
                let _ = stream.shutdown(Shutdown::Both);
            }
        });
        *self.joiner.lock().unwrap() = Some(joiner);
    }

    /// Every path this server accepted a connection for, in order.
    fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(joiner) = self.joiner.lock().unwrap().take() {
            let _ = joiner.join();
        }
    }
}

/// The request line's path, read under [`REQUEST_BYTE_CAP`].
fn read_path(stream: &mut TcpStream) -> String {
    let mut buffer = Vec::new();
    let mut byte = [0u8; 1];
    while buffer.len() < REQUEST_BYTE_CAP {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {
                buffer.push(byte[0]);
                if buffer.ends_with(b"\r\n\r\n") || buffer.ends_with(b"\n\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buffer)
        .lines()
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .unwrap_or("/")
        .to_owned()
}

/// One reply: the status line, the `Location` when there is one, the length and
/// the body. `Connection: close` is what the pin's own clients ask for and what
/// keeps one server thread serving one request at a time.
fn write_reply(
    stream: &mut TcpStream,
    (code, reason, location, body): &(u16, &'static str, String, String),
) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {code} {reason}\r\n");
    if !location.is_empty() {
        head.push_str(&format!("Location: {location}\r\n"));
    }
    head.push_str(&format!(
        "Content-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

// ── The configuration and the doors ──────────────────────────────────────────

/// The region's server ini for one run: the loopback the test excepts, the four
/// rate keys raised so no call is throttled, the request timeout, and the
/// XML-RPC port.
///
/// `[Network] OutboundDisallowForUserScripts` is deliberately **absent**, so the
/// filter runs the pin's own default list — the one the brief names — with only
/// the test's own loopback port excepted.
fn config_for(allowed: &Server, xmlrpc_port: i32) -> Config {
    config_expecting(allowed.port, xmlrpc_port)
}

/// The same ini with the excepted endpoint written out, for the runs whose
/// endpoint is not a server this file bound — a port nothing listens on, and a
/// second loopback address beside the one a server bound.
fn config_expecting(port: u16, xmlrpc_port: i32) -> Config {
    config_expecting_endpoints(&[format!("127.0.0.1:{port}")], xmlrpc_port)
}

/// The ini over an explicit except list, `|`-separated the way the pin's own
/// list is (`OutboundUrlFilter.cs` parses the key's text into entries).
fn config_expecting_endpoints(endpoints: &[String], xmlrpc_port: i32) -> Config {
    config_with_startup("", endpoints, xmlrpc_port)
}

/// The same ini with a `[Startup]` section in front of it, for the runs whose
/// operator configured an HTTP proxy route (`HttpRequestModule.cs` 100-114 reads
/// the two keys from `[Startup]`). `startup` is the section's body without its
/// heading, and empty means no `[Startup]` section at all.
fn config_with_startup(startup: &str, endpoints: &[String], xmlrpc_port: i32) -> Config {
    let section = if startup.is_empty() {
        String::new()
    } else {
        format!("[Startup]\n{startup}\n")
    };
    Config::parse(&format!(
        "[Network]\n\
         OutboundDisallowForUserScriptsExcept = {}\n\
         {section}\
         [ScriptsHttpRequestModule]\n\
         PrimRequestsPerSec = 1000\n\
         PrimRequestsBurst = 50\n\
         PrimOwnerRequestsPerSec = 1000\n\
         PrimOwnerRequestsBurst = 50\n\
         RequestsTimeOut = 10000\n\
         [XMLRPC]\n\
         XmlRpcPort = {xmlrpc}\n",
        endpoints.join("|"),
        xmlrpc = xmlrpc_port,
    ))
    .expect("parses")
}

/// The name lookup a run installs: the two names the brief's case needs, over no
/// host resolver, so a run never depends on what the machine resolves.
fn test_dns() -> Dns {
    let mut dns = Dns::default();
    dns.insert(
        BLOCKED_NAME,
        vec![IpAnswer::V4(u32::from(std::net::Ipv4Addr::from(
            BLOCKED_ADDRESS,
        )))],
    );
    dns.insert(
        ALLOWED_NAME,
        vec![IpAnswer::V4(u32::from(std::net::Ipv4Addr::LOCALHOST))],
    );
    dns
}

/// A runtime for the two awaits the doors' install and close need. The doors' own
/// wire builds a second one on its worker thread, so this is the region's and not
/// the transport's.
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a test runtime")
}

/// Installs both doors on `frame` from `config` over a runtime of the test's own.
/// The returned runtime has to outlive the doors: [`ScriptOutboundDoors::close`]
/// is an await.
///
/// No resolver on either side, for the runs that use this. The doors never had
/// one — their pre-check runs on the frame loop, which answers the script
/// thread's scene calls — and the wire's lookup is the table, so those runs
/// depend on nothing the machine resolves. `startup.rs` is the only caller that
/// attaches `system_resolver`; the one run that attaches a resolver of its own
/// does so to name a server on the loopback, not to reach one off the machine.
fn install(
    frame: &Arc<TerrainFrame>,
    config: &Config,
) -> (ScriptOutboundDoors, tokio::runtime::Runtime) {
    install_with(frame, config, None)
}

/// The same install with a host resolver attached, for the one run whose case is
/// a name the table does not carry.
fn install_with(
    frame: &Arc<TerrainFrame>,
    config: &Config,
    resolver: Option<Resolver>,
) -> (ScriptOutboundDoors, tokio::runtime::Runtime) {
    let runtime = runtime();
    let doors = runtime
        .block_on(ScriptOutboundDoors::install(
            frame,
            config,
            test_dns(),
            resolver,
            now_seconds(),
        ))
        .expect("the region's configuration installs both doors");
    (doors, runtime)
}

/// Ends the doors, the way `startup.rs`'s `stage_shutdown` does.
fn close(doors: &mut ScriptOutboundDoors, runtime: &tokio::runtime::Runtime) {
    runtime.block_on(doors.close());
}

// ── The frame and the scripts ────────────────────────────────────────────────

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

/// One frame holding one part with one running LSL item, the shape both replays
/// beside this file build.
fn frame_for(ids: (u128, u128, u128)) -> Arc<TerrainFrame> {
    let (_, item, asset) = ids;
    let mut prim = blank_part();
    prim.uuid = Uuid::from_u128(PRIM_UUID);
    prim.owner_id = Uuid::from_u128(PRIM_OWNER);
    prim.name = PRIM_NAME.to_owned();
    prim.group_position = PRIM_AT;
    prim.velocity = [0.0; 3];
    prim.rotation = [0.0, 0.0, 0.0, 1.0];
    prim.items.push(lsl_item(item, asset));
    let frame = Arc::new(
        TerrainFrame::with_objects(
            None,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![prim],
            }]),
            None,
        )
        .expect("builds the frame"),
    );
    frame
        .set_region_info_model(ferroan_scene::region_info::RegionInfoModel {
            sim_name: REGION.to_owned(),
            ..Default::default()
        })
        .expect("takes the region model")
        .blocking_wait()
        .expect("the region model lands");
    frame
        .set_region_location(LOCATION)
        .expect("takes the location")
        .blocking_wait()
        .expect("the location lands");
    frame
}

/// Everything the sink handed over. The chat lines are kept per channel, the way
/// `remote_data_replay.rs` reads a script's channel-7 say; the runs' own
/// assertions read channel 0 and the channel-7 channel and never a shout they do
/// not depend on.
#[derive(Default)]
struct Notes {
    says: HashMap<i32, Vec<String>>,
}

impl Notes {
    fn push(&mut self, note: RegionNote) {
        match note {
            RegionNote::Says(more) => {
                for say in more {
                    self.says
                        .entry(say.channel)
                        .or_default()
                        .push(String::from_utf8_lossy(&say.message).into_owned());
                }
            }
            RegionNote::Ran(_) => {}
            RegionNote::Fault(fault) => panic!("the session faulted: {fault}"),
            RegionNote::Killed { message } => panic!("the script was killed: {message}"),
        }
    }

    /// The channel-0 lines in order, which is where every script below says.
    fn chat(&self) -> Vec<String> {
        self.channel(0)
    }

    fn channel(&self, want: i32) -> Vec<String> {
        self.says.get(&want).cloned().unwrap_or_default()
    }
}

/// Collects the sink's notes until `want` holds, or the cap runs out.
fn collect(rx: &Receiver<RegionNote>, notes: &mut Notes, want: impl Fn(&Notes) -> bool) {
    let until = Instant::now() + WAIT;
    while !want(notes) {
        let left = until.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "the flow stalled: {:?}", notes.chat());
        match rx.recv_timeout(left.min(Duration::from_millis(100))) {
            Ok(note) => notes.push(note),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                panic!("the sink went away: {:?}", notes.chat())
            }
        }
    }
}

/// Waits out [`QUIET`] and answers whether anything else arrived. A refusal that
/// never fires its response event is proved by this window and not by its absence
/// from an earlier read. The window is bounded overall, so a script that keeps
/// waking cannot hold it open.
fn quiet(rx: &Receiver<RegionNote>, notes: &mut Notes) -> bool {
    let until = Instant::now() + 2 * QUIET;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        match rx.recv_timeout(left.min(QUIET)) {
            Ok(RegionNote::Ran(_)) => {}
            Ok(note) => {
                notes.push(note);
                return true;
            }
            Err(RecvTimeoutError::Timeout) => return false,
            Err(RecvTimeoutError::Disconnected) => return true,
        }
    }
}

/// Starts `source` on `frame` through the region-start path — the entry the
/// production region start runs — and collects the notes until `want` holds.
fn run(
    frame: &Arc<TerrainFrame>,
    ids: (u128, u128, u128),
    source: &str,
    want: impl Fn(&Notes) -> bool,
) -> (Notes, Receiver<RegionNote>) {
    let (part, item, asset) = ids;
    let (tx, rx) = std::sync::mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(item),
                part_id: Uuid::from_u128(part),
                asset_id: Uuid::from_u128(asset),
            },
            source.as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .expect("starts the script")
        .blocking_wait()
        .expect("the start is answered");
    let mut notes = Notes::default();
    collect(&rx, &mut notes, want);
    (notes, rx)
}

// ── The runs ─────────────────────────────────────────────────────────────────

/// A script asks the server this file started and says the status and the body.
#[test]
fn an_installed_region_answers_a_script_that_asks_a_server() {
    let server = Server::new();
    server.with_status(Status {
        code: 201,
        reason: "Created",
        body: "created-ok".to_owned(),
    });
    server.serve();
    let frame = frame_for((ASK_PART, ASK_ITEM, ASK_ASSET));
    let (mut doors, runtime) = install(&frame, &config_for(&server, 0));
    let source = format!(
        r#"default
{{
    state_entry()
    {{
        llSay(0, "entered");
        key k = llHTTPRequest("http://127.0.0.1:{port}/status", [], "");
        llSay(0, "k " + (string)k);
    }}

    http_response(key id, integer status, list metadata, string body)
    {{
        llSay(0, "status " + (string)status);
        llSay(0, "body [" + body + "]");
        llSay(0, "tail");
    }}
}} "#,
        port = server.port
    );
    let (notes, rx) = run(&frame, (ASK_PART, ASK_ITEM, ASK_ASSET), &source, |notes| {
        notes.chat().iter().any(|line| line == "tail")
    });
    let chat = notes.chat();
    assert_eq!(chat[0], "entered", "the state entry did not run");
    let key = chat[1]
        .strip_prefix("k ")
        .unwrap_or_else(|| panic!("the key line is not the key say: {:?}", chat[1]));
    assert!(
        is_uuid_shape(key),
        "the request key is not a UUID's text: {key:?}. The key is the module's \
         `UUID.Random` draw (HttpRequestModule.cs 357) and differs every run, so \
         the run checks its shape and never its text, the way both replays read \
         the recording's keys."
    );
    assert_eq!(
        &chat[2..],
        [
            "status 201".to_owned(),
            "body [created-ok]".to_owned(),
            "tail".to_owned(),
        ],
        "the response event did not carry the server's own status and body"
    );
    assert_eq!(
        server.hits(),
        vec!["/status".to_owned()],
        "the server did not see exactly the one request"
    );
    assert!(
        !quiet(&rx, &mut Notes::default()),
        "a note arrived after the tail"
    );
    close(&mut doors, &runtime);
}

/// The same ask over a **name**, which is the brief's second case: the filter
/// resolves it, judges the address it resolved to, and the wire connects to that
/// address.
#[test]
fn a_name_that_resolves_to_an_excepted_address_reaches_the_socket() {
    let server = Server::new();
    // The same reply the literal run above gets, so the two runs differ in the
    // URL's host form and in nothing else.
    server.with_status(Status {
        code: 201,
        reason: "Created",
        body: "created-ok".to_owned(),
    });
    server.serve();
    let frame = frame_for((NAME_PART, NAME_ITEM, NAME_ASSET));
    let (mut doors, runtime) = install(&frame, &config_for(&server, 0));
    let source = format!(
        r#"default
{{
    state_entry()
    {{
        llHTTPRequest("http://{name}:{port}/status", [], "");
    }}

    http_response(key id, integer status, list metadata, string body)
    {{
        llSay(0, "status " + (string)status);
        llSay(0, "body [" + body + "]");
        llSay(0, "tail");
    }}
}} "#,
        name = ALLOWED_NAME,
        port = server.port
    );
    let (notes, _rx) = run(
        &frame,
        (NAME_PART, NAME_ITEM, NAME_ASSET),
        &source,
        |notes| notes.chat().iter().any(|line| line == "tail"),
    );
    assert_eq!(
        notes.chat(),
        vec![
            "status 201".to_owned(),
            "body [created-ok]".to_owned(),
            "tail".to_owned(),
        ],
        "the name's ask did not reach the server"
    );
    assert_eq!(
        server.hits(),
        vec!["/status".to_owned()],
        "the server did not see the one request the name resolved to"
    );
    close(&mut doors, &runtime);
}

/// A request the list refuses: a literal inside a refused range, and a name that
/// resolves into one. Both answer the pin's empty string and neither fires a
/// `http_response` (`http-requests.txt`, the refusals section's `r5 []`).
#[test]
fn the_filter_refuses_a_blocked_address_and_a_blocked_name() {
    let server = Server::new();
    server.serve();
    let frame = frame_for((REFUSE_PART, REFUSE_ITEM, REFUSE_ASSET));
    let (mut doors, runtime) = install(&frame, &config_for(&server, 0));
    let source = format!(
        r#"default
{{
    state_entry()
    {{
        string lit = llHTTPRequest("http://10.1.2.3/x", [], "");
        llSay(0, "lit [" + lit + "]");
        string name = llHTTPRequest("http://{name}/x", [], "");
        llSay(0, "name [" + name + "]");
        llSay(0, "tail");
    }}

    http_response(key id, integer status, list metadata, string body)
    {{
        llSay(0, "unexpected " + (string)status);
    }}
}} "#,
        name = BLOCKED_NAME
    );
    let (mut notes, rx) = run(
        &frame,
        (REFUSE_PART, REFUSE_ITEM, REFUSE_ASSET),
        &source,
        |notes| notes.chat().iter().any(|line| line == "tail"),
    );
    assert_eq!(
        notes.chat(),
        vec!["lit []".to_owned(), "name []".to_owned(), "tail".to_owned(),],
        "the refusals are not the pin's empty string"
    );
    assert!(
        !quiet(&rx, &mut notes),
        "a refused request fired a response event: {:?}",
        notes.chat()
    );
    assert!(
        server.hits().is_empty(),
        "a refused request reached the server: {:?}",
        server.hits()
    );
    close(&mut doors, &runtime);
}

/// The configuration for the hostname run: the disallow list carries one
/// **hostname** and no range at all. The list replaces the pin's defaults rather
/// than adding to them, which is what makes the run discriminate — with
/// `127.0.0.0/8` still in it, the refused server's address would be out of bounds
/// whatever the hostname resolved to, and the run would pass either way.
fn host_deny_config(refused_port: u16) -> Config {
    Config::parse(&format!(
        "[Network]\n\
         OutboundDisallowForUserScripts = {name}:{port}\n\
         [ScriptsHttpRequestModule]\n\
         PrimRequestsPerSec = 1000\n\
         PrimRequestsBurst = 50\n\
         PrimOwnerRequestsPerSec = 1000\n\
         PrimOwnerRequestsBurst = 50\n\
         RequestsTimeOut = 10000\n\
         [XMLRPC]\n\
         XmlRpcPort = 0\n",
        name = HOST_DENY_NAME,
        port = refused_port,
    ))
    .expect("parses")
}

/// A **hostname** the operator's disallow list carries, which only a resolver can
/// answer. This is the run that witnesses `install` building both modules over
/// the resolver and not over the table, and it is the one place where leaving the
/// resolver off is not a shape difference but a hole.
///
/// `Filter::new` resolves a hostname entry in either list, and a name it cannot
/// answer contributes nothing to that list: it resolves into no endpoint, and
/// `Filter::refresh` re-walks only the except list's hosts and never the endpoints
/// a hostname resolved into. So with the table alone at install the refused
/// server is out of no list at all — the door's pre-check allows the name because
/// `CheckAllowed`'s catch allows a failed lookup, the wire resolves it through its
/// own resolver, finds no list carrying the address and **connects**. The
/// operator's `Disallow` entry would do nothing for the life of the region, and
/// the script would read a body from a server the operator refused. Resolved at
/// install, the same request is the connect gate's refusal, with the pin's own
/// sentence, and the server records no connection.
#[test]
fn a_disallow_hostname_is_resolved_at_install_or_the_list_misses_it() {
    let refused = Server::new();
    refused.serve();
    let frame = frame_for((HOST_DENY_PART, HOST_DENY_ITEM, HOST_DENY_ASSET));
    let resolver: Resolver = Arc::new(|host: &str| {
        if host == HOST_DENY_NAME {
            vec![IpAnswer::V4(u32::from(std::net::Ipv4Addr::LOCALHOST))]
        } else {
            Vec::new()
        }
    });
    let (mut doors, runtime) =
        install_with(&frame, &host_deny_config(refused.port), Some(resolver));
    let source = format!(
        r#"default
{{
    state_entry()
    {{
        llHTTPRequest("http://{name}:{port}/status", [], "");
    }}

    http_response(key id, integer status, list metadata, string body)
    {{
        llSay(0, "status " + (string)status);
        llSay(0, "body [" + body + "]");
        llSay(0, "tail");
    }}
}} "#,
        name = HOST_DENY_NAME,
        port = refused.port
    );
    let (notes, _rx) = run(
        &frame,
        (HOST_DENY_PART, HOST_DENY_ITEM, HOST_DENY_ASSET),
        &source,
        |notes| notes.chat().iter().any(|line| line == "tail"),
    );
    assert_eq!(
        notes.chat(),
        vec![
            "status 499".to_owned(),
            format!("body [Request to {HOST_DENY_NAME} disallowed by filter]"),
            "tail".to_owned(),
        ],
        "the disallowed hostname did not complete as the connect gate's refusal"
    );
    assert!(
        refused.hits().is_empty(),
        "a hostname the operator's disallow list carries reached the server it names, \
         so install built the module's filter over the table alone: the list carried no \
         address for the name, the entry did nothing, and the wire connected"
    );
    close(&mut doors, &runtime);
}

/// A **redirect** to an address the list refuses: the pin's 499 with the pin's
/// own text (`http-requests.txt`, the redirect section's `r4`), and the refused
/// server's log empty.
///
/// What that empty log witnesses is the module's own redirect judgement —
/// `apply_redirect` (`script_http.rs` 673, whose 499 at 722 carries the text)
/// reads `check_allowed` and refuses before the door's worker opens a second
/// socket. It is **not** the connect-time gate, which no end-to-end run reaches:
/// the file doc above says why, and
/// `the_wire_refuses_a_blocked_address_at_the_socket` in `src/script_outbound.rs`
/// witnesses that one.
#[test]
fn a_redirect_to_an_address_the_list_refuses_never_opens_a_socket() {
    let refused = Server::new();
    let refused_port = refused.port;
    refused.serve();
    let server = Server::new();
    server.redirecting_to(format!("http://127.0.0.1:{refused_port}/status"));
    server.serve();
    let frame = frame_for((HOP_PART, HOP_ITEM, HOP_ASSET));
    let (mut doors, runtime) = install(&frame, &config_for(&server, 0));
    let source = format!(
        r#"default
{{
    state_entry()
    {{
        llHTTPRequest("http://127.0.0.1:{port}/redirect", [], "");
    }}

    http_response(key id, integer status, list metadata, string body)
    {{
        llSay(0, "status " + (string)status);
        llSay(0, "body [" + body + "]");
        llSay(0, "tail");
    }}
}} "#,
        port = server.port
    );
    let (notes, _rx) = run(&frame, (HOP_PART, HOP_ITEM, HOP_ASSET), &source, |notes| {
        notes.chat().iter().any(|line| line == "tail")
    });
    assert_eq!(
        notes.chat(),
        vec![
            "status 499".to_owned(),
            format!(
                "body [URL from HTTP redirect blocked: http://127.0.0.1:{refused_port}/status]"
            ),
            "tail".to_owned(),
        ],
        "the refused hop did not complete as the pin's 499 with its own text"
    );
    assert_eq!(
        server.hits(),
        vec!["/redirect".to_owned()],
        "the first hop did not reach the server that sent it"
    );
    assert!(
        refused.hits().is_empty(),
        "the refused hop opened a socket on the server the list refuses: {:?}",
        refused.hits()
    );
    close(&mut doors, &runtime);
}

/// The inbound request body's shape, the one `remote_data_replay.rs` and the
/// pin's `XmlRequest` carry: the three members `GoodXML` reads.
fn request_body(channel: &str, int_value: &str, string_value: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <methodCall>\n\
         <methodName>llRemoteData</methodName>\n\
         <params>\n\
         <param>\n\
         <value>\n\
         <struct>\n\
         <member><name>Channel</name><value><string>{channel}</string></value></member>\n\
         <member><name>IntValue</name><value><i4>{int_value}</i4></value></member>\n\
         <member><name>StringValue</name><value><string>{string_value}</string></value></member>\n\
         </struct>\n\
         </value>\n\
         </param>\n\
         </params>\n\
         </methodCall>"
    )
}

/// A remote-data call opens a channel, an inbound request at the installed
/// module reaches the script on that channel, and the script's answer comes back
/// as the answered reply — the brief's third case, over the installed doors.
#[test]
fn the_installed_remote_data_door_opens_a_channel_and_answers_a_request() {
    let server = Server::new();
    server.serve();
    let frame = frame_for((CHANNEL_PART, CHANNEL_ITEM, CHANNEL_ASSET));
    let (mut doors, runtime) = install(&frame, &config_for(&server, 45_399));
    assert_eq!(
        doors.xmlrpc_port(),
        45_399,
        "the module did not carry the configured port"
    );
    assert!(
        doors.xmlrpc().expect("the module is installed").enabled(),
        "the module with a port set is not enabled, which is the pin's IsEnabled()"
    );
    let source = r#"default
{
    state_entry()
    {
        llSay(0, "entered");
        llOpenRemoteDataChannel();
    }

    remote_data(integer event_type, key channel, key message_id, string sender, integer idata, string sdata)
    {
        if (event_type == 1)
        {
            // The channel say the pin's own recording reads the key off, on the
            // channel beside chat so it cannot be mistaken for a reply.
            llSay(7, "chan " + (string)channel);
        }
        else if (event_type == 2)
        {
            llSay(0, "inbound " + (string)idata + " [" + sdata + "]");
            llRemoteDataReply(channel, message_id, "pong", 99);
            llCloseRemoteDataChannel(channel);
            llSay(0, "tail");
        }
    }
}"#;
    let (mut notes, rx) = run(
        &frame,
        (CHANNEL_PART, CHANNEL_ITEM, CHANNEL_ASSET),
        source,
        |notes| !notes.channel(7).is_empty(),
    );
    let channels = notes.channel(7);
    assert_eq!(
        channels.len(),
        1,
        "the open carried {} channel-7 lines",
        channels.len()
    );
    let channel = channels[0].strip_prefix("chan ").unwrap_or_else(|| {
        panic!(
            "the channel-7 line is not the channel say: {:?}",
            channels[0]
        )
    });
    assert!(
        is_uuid_shape(channel),
        "the open event's channel is not a UUID: {channel:?}"
    );
    assert_ne!(
        channel, NIL,
        "the open answered the all-zeros key, so no channel was opened"
    );

    // The inbound request at the **installed** module: the same call the pin's
    // listener would post, over a wait that counts its polls the way the module's
    // own loop does. The answer is the script's reply, so a nonzero poll count is
    // the proof the event reached the script and the reply came back through the
    // door.
    let module = doors.xmlrpc().expect("the module is installed").clone();
    let body = request_body(channel, "7", "ping");
    let call = parse_call(body.as_bytes()).expect("parses the request");
    let polls = Arc::new(Mutex::new(0usize));
    let counter = Arc::clone(&polls);
    let outcome = module
        .handle_request(&call, &mut move |milliseconds: i64| {
            *counter.lock().unwrap() += 1;
            std::thread::sleep(Duration::from_millis(
                u64::try_from(milliseconds).unwrap_or(0),
            ));
        })
        .expect("handles the request");
    assert!(
        *polls.lock().unwrap() > 0,
        "the answered inbound never polled, so the event never reached the script"
    );
    match outcome {
        ferroan_region::xmlrpc::XmlRpcOutcome::Reply(XmlRpcReply::Answered {
            string_value,
            int_value,
        }) => {
            assert_eq!(string_value, "pong", "the script's answer text was lost");
            assert_eq!(int_value, 99, "the script's answer integer was lost");
        }
        other => panic!("the inbound did not answer the script's reply: {other:?}"),
    }

    collect(&rx, &mut notes, |notes| {
        notes.chat().iter().any(|line| line == "tail")
    });
    assert_eq!(
        notes.chat(),
        vec![
            "entered".to_owned(),
            "inbound 7 [ping]".to_owned(),
            "tail".to_owned(),
        ],
        "the inbound event's lines are not the script's"
    );
    close(&mut doors, &runtime);
}

/// A buffer a `tracing` subscriber writes into, so a run reads the lines the code
/// under test emitted and not only the flag beside them. The shape
/// `remote_admin.rs`'s capture uses, over the same two testkit installers, which
/// are what keep a callsite's cached interest from answering `never` for the
/// whole process.
#[derive(Clone)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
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

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
    type Writer = Captured;

    fn make_writer(&'a self) -> Captured {
        self.clone()
    }
}

/// `llSendRemoteData` through the door a running region installs — the one
/// outbound path whose transport is not the pin's wire, and until this run the
/// only behaviour this row installed with no witness beside it (Q843's
/// self-review). The other remote-data run opens a channel and answers an
/// inbound request, and `xmlrpc_door.rs`'s own tests drive an inline transport
/// rather than the region's, so nothing drove the one `install` hands
/// `XmlRpcDoor`.
///
/// Three claims. The send still answers a request key the way the pin's
/// `SendRemoteData` (383-399) answers one — the failure reaches the script later,
/// through the module's own bookkeeping, and not as the all-zeros key a
/// destination the filter refuses gets (`xmlrpc.rs` 1587-1593), which is why the
/// two destinations are names rather than literals. No socket is opened: the
/// region's transport answers the `Sdata` the pin's `SendRequest` catch (783-788)
/// turns into a failed send, and the server this run started records nothing. And
/// the line an operator reads is written **once** for the life of the region and
/// not once per send, which is a property of the flag beside it rather than of
/// the answer, so it is captured: the flag says the branch ran and only the log
/// says how many lines were written.
///
/// Neither the scene route to this door nor the filter's refusal is what is under
/// test here: `frame.rs`'s own `llSendRemoteData` test drives the route over a
/// bound refusal, and `xmlrpc_door.rs`'s
/// `the_send_precheck_admits_ftp_which_the_module_filter_refuses` pins the
/// all-zeros key a refused destination gets over an inline transport.
#[test]
fn the_installed_remote_data_door_answers_a_send_the_region_has_no_wire_for() {
    let server = Server::new();
    server.serve();
    let frame = frame_for((SEND_PART, SEND_ITEM, SEND_ASSET));
    let (mut doors, runtime) = install(&frame, &config_for(&server, 45_398));
    let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
    let _guard = ferroan_testkit::log_capture::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(Captured(Arc::clone(&lines)))
            .finish(),
    );

    let door = doors
        .remote()
        .expect("the region installed the remote-data door");
    for (index, dest) in [SEND_FIRST, SEND_SECOND].into_iter().enumerate() {
        let key = door
            .send(1, Uuid::from_u128(SEND_ITEM), "a-channel", dest, 0, "sdata")
            .expect("the send is answered and not refused by a bound");
        assert_ne!(
            key,
            Uuid::nil(),
            "send {} answers a request key the way the pin's SendRemoteData does; the \
             all-zeros key is the module's filter refusal, and the transport never ran for it",
            index + 1
        );
    }

    let written = String::from_utf8(
        lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone(),
    )
    .expect("the captured lines are UTF-8");
    let warnings: Vec<&str> = written
        .lines()
        .filter(|line| line.contains("llSendRemoteData"))
        .collect();
    assert_eq!(
        warnings.len(),
        1,
        "one line for the life of the region and not one per send, so a script that \
         sends in a loop does not fill the log:\n{written}"
    );
    assert!(
        warnings[0].contains("send.example"),
        "the line names the destination the first send asked for: {}",
        warnings[0]
    );
    assert!(
        !warnings[0].contains("send-again.example"),
        "the second send wrote no line of its own:\n{written}"
    );

    assert!(
        server.hits().is_empty(),
        "a send with no outbound wire reached the socket: {:?}",
        server.hits()
    );
    close(&mut doors, &runtime);
}

/// `[XMLRPC] XmlRpcPort` decides whether the installed module is enabled, the
/// pin's `IsEnabled()` (`XMLRPCModule.cs` 189-192): zero is the disabled module,
/// and a port the ini cannot parse reads the same, as the pin's swallowed throw
/// does.
#[test]
fn the_xmlrpc_port_key_decides_whether_the_installed_module_is_enabled() {
    let server = Server::new();
    server.serve();
    for (text, want) in [("0", 0), ("45399", 45_399), ("not-a-port", 0)] {
        let config = Config::parse(&format!(
            "[Network]\n\
             OutboundDisallowForUserScriptsExcept = 127.0.0.1:{port}\n\
             [XMLRPC]\n\
             XmlRpcPort = {text}\n",
            port = server.port,
        ))
        .expect("parses");
        let frame = frame_for((CLOSED_PART, CLOSED_ITEM, CLOSED_ASSET));
        let (mut doors, runtime) = install(&frame, &config);
        assert_eq!(
            doors.xmlrpc_port(),
            want,
            "XmlRpcPort = {text} read the wrong port"
        );
        assert_eq!(
            doors.xmlrpc().expect("the module is installed").enabled(),
            want > 0,
            "XmlRpcPort = {text} did not decide IsEnabled the pin's way"
        );
        close(&mut doors, &runtime);
    }
}

/// `close` ends both doors: the region's stop takes them off the frame, and a
/// script then answers the pin's null-module case on both — the all-zeros key for
/// `llHTTPRequest` (`http-requests.txt`, the nomodule section) and no open event
/// for `llOpenRemoteDataChannel`.
#[test]
fn close_ends_both_doors() {
    let server = Server::new();
    server.serve();
    let frame = frame_for((CLOSED_PART, CLOSED_ITEM, CLOSED_ASSET));
    let (mut doors, runtime) = install(&frame, &config_for(&server, 45_399));
    close(&mut doors, &runtime);
    let source = format!(
        r#"default
{{
    state_entry()
    {{
        llSay(0, "entered");
        string k = llHTTPRequest("http://127.0.0.1:{port}/status", [], "");
        llSay(0, "k [" + k + "]");
        llOpenRemoteDataChannel();
        llSay(0, "tail");
    }}

    http_response(key id, integer status, list metadata, string body)
    {{
        llSay(0, "unexpected " + (string)status);
    }}

    remote_data(integer event_type, key channel, key message_id, string sender, integer idata, string sdata)
    {{
        llSay(7, "chan " + (string)channel);
    }}
}} "#,
        port = server.port
    );
    let (mut notes, rx) = run(
        &frame,
        (CLOSED_PART, CLOSED_ITEM, CLOSED_ASSET),
        &source,
        |notes| notes.chat().iter().any(|line| line == "tail"),
    );
    assert_eq!(
        notes.chat(),
        vec![
            "entered".to_owned(),
            // The pin's own nomodule line (`http-requests.txt`): the call answers
            // the all-zeros key before the throttle or the filter
            // (`LSLSystemAPI.cs` 15052-15054), with no sleep and no shout. The
            // filter refusal answers something else — the empty string, the
            // refusals section's `r5 []` — and the run above tells the two apart.
            format!("k [{NIL}]"),
            "tail".to_owned(),
        ],
        "the closed region did not answer the pin's null-module case"
    );
    assert!(
        !quiet(&rx, &mut notes),
        "a closed region still served a door: {:?}",
        notes.chat()
    );
    assert!(
        notes.channel(7).is_empty(),
        "a closed region still opened a remote-data channel: {:?}",
        notes.channel(7)
    );
    assert!(
        server.hits().is_empty(),
        "a closed region still reached the wire: {:?}",
        server.hits()
    );
}

// ── The production transport, reached directly ───────────────────────────────

/// The closure [`wire`] hands the door's worker, held so a run can call it more
/// than once and so the runtime inside it outlives every call.
struct Transport {
    call: Box<dyn FnMut(HttpWire) -> HttpWireResult + Send>,
}

impl Transport {
    /// One request, the way the door's worker calls it.
    fn ask(&mut self, wire: HttpWire) -> HttpWireResult {
        (self.call)(wire)
    }
}

/// A plain GET with no headers and no body, bounded by the pin's default prefix.
/// The shape the door's worker assembles for a request whose parameter list
/// carried neither a header nor a body.
fn get_wire(url: &str) -> HttpWire {
    HttpWire {
        url: url.to_owned(),
        method: "GET".to_owned(),
        request_headers: Vec::new(),
        content_headers: Vec::new(),
        body: String::new(),
        max_len: BODY_MAX_DEFAULT,
        verify: true,
    }
}

/// The production transport over one configuration and one name lookup, built
/// the way [`ScriptOutboundDoors::install`] builds it — [`read`] into a
/// `ScriptHttp`, the resolver attached to the `Dns`, and [`wire`] over both — and
/// called from this thread.
///
/// These runs reach the transport rather than a script for two reasons, and both
/// are about what stands *above* it. The door's own pre-check runs on the frame
/// loop over a `Dns` with no resolver, so it answers a refused name before the
/// worker is ever called — `the_filter_refuses_a_blocked_address_and_a_blocked_name`
/// above is that pre-check, and a second run witnessing it through the wire would
/// prove the pre-check twice and the wire not at all. And the exception-refresh
/// run needs a module whose clock is **stale at install**, which is how a
/// one-minute refresh becomes due on a test's first request; `install` takes the
/// region's own `now_seconds()` for that.
///
/// What is witnessed is still the production path's own code: [`wire`] is the one
/// `install` hands the worker, and nothing here replaces it with a transport of
/// the test's own.
///
/// `now` is the clock the filter's exception refresh is timed from, the parameter
/// [`ScriptOutboundDoors::install`] takes and a run passes `0` to make a refresh
/// due.
fn transport(config: &Config, dns: Dns, resolver: Option<Resolver>, now: i64) -> Transport {
    let resolved = match resolver {
        Some(resolver) => dns.with_resolver(resolver),
        None => dns,
    };
    let outbound = read(config, now).expect("the region's configuration reads");
    let module = Arc::new(Mutex::new(
        ScriptHttp::new(outbound.http, &resolved).expect("builds the module"),
    ));
    Transport {
        call: Box::new(
            wire(
                Arc::clone(&module),
                resolved,
                Arc::new(AtomicBool::new(false)),
                outbound.proxy,
            )
            .expect("starts the runtime"),
        ),
    }
}

/// A loopback port nothing listens on: bound to read an ephemeral one and
/// released again, then checked to be refused before the run uses it, so a port
/// another process took in between cannot turn the run into a connection that
/// opens.
fn closed_port() -> u16 {
    for _ in 0..16 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("binds a loopback port");
        let port = listener.local_addr().expect("reads its own port").port();
        drop(listener);
        if TcpStream::connect(("127.0.0.1", port)).is_err() {
            return port;
        }
    }
    panic!("every ephemeral loopback port this host offered was listening");
}

/// A reply past the prefix the script configured keeps its status and gives the
/// prefix, and is not a failure (`HttpRequestModule.cs` 646-680).
///
/// `Send` is called with `ResponseHeadersRead`, so the status is set at 651
/// **before** a byte is read, and 664 gives the reader
/// `maxBytes = (len < 0 || len > HttpBodyMaxLen) ? HttpBodyMaxLen : len` — the
/// script's own prefix and no more, whatever the stream holds. A transport that
/// read to the end of the stream and refused past the handler's
/// `MaxResponseContentBufferSize` answered this run 499 with nothing, which is
/// the defect: the buffer is the handler's ceiling on a body the reader was never
/// going to ask for.
#[test]
fn a_reply_past_the_script_s_prefix_keeps_its_status() {
    let server = Server::new();
    server.with_status(Status {
        code: 201,
        reason: "Created",
        body: "x".repeat(LONG_BODY),
    });
    server.serve();
    let mut transport = transport(&config_for(&server, 0), test_dns(), None, now_seconds());
    let answer = transport.ask(get_wire(&format!(
        "http://127.0.0.1:{}/status",
        server.port
    )));
    match answer {
        HttpWireResult::Response {
            status,
            body,
            content_length,
            ..
        } => {
            assert_eq!(
                status, 201,
                "the status the pin sets at 651 before it reads a byte did not survive \
                 a body past the prefix"
            );
            assert_eq!(
                content_length,
                Some(LONG_BODY as i64),
                "the reply's own length is what the transport reports, and the cap is \
                 computed from it"
            );
            assert_eq!(
                body.len(),
                BODY_MAX_DEFAULT as usize,
                "the read stopped at the prefix the script configured, not at the end \
                 of the stream"
            );
            assert!(
                body.chars().all(|character| character == 'x'),
                "the prefix is the reply's own first bytes"
            );
        }
        other => panic!(
            "the transport answered {other:?} for a reply the pin reads as 201 with \
             its prefix"
        ),
    }
    assert_eq!(
        server.hits(),
        vec!["/status".to_owned()],
        "the server did not see the one request"
    );
}

/// An interrupted response keeps the status 651 set and gives no body
/// (`HttpRequestModule.cs` 676).
///
/// The pin assigns `ResponseBody` only **after** its read loop completes, so a
/// stream error that escapes the loop lands in the bare catch and `Status` keeps
/// what 651 set: the script reads the status and an empty body. The reference read
/// loop measured exactly this at runtime 10.0.12 — a 201 declaring 100 bytes and
/// closing after `abc` came back with status 201 and no body — and the changed
/// path delivered `abc`. A transport that broke on the stream error and returned
/// the bytes it had accumulated would answer this run the partial body.
#[test]
fn an_interrupted_response_keeps_its_status_and_gives_no_body() {
    let server = Server::new();
    server.serve();
    let mut transport = transport(&config_for(&server, 0), test_dns(), None, now_seconds());
    match transport.ask(get_wire(&format!(
        "http://127.0.0.1:{}/truncated",
        server.port
    ))) {
        HttpWireResult::Response {
            status,
            body,
            content_length,
            ..
        } => {
            assert_eq!(
                status, 201,
                "the status the pin sets at 651 before it reads a byte did not survive \
                 the interrupted body"
            );
            assert!(
                body.is_empty(),
                "the interrupted read delivered {body:?} as the body: the pin assigns \
                 `ResponseBody` only after its loop completes (676), so an interrupted \
                 response has the status and no body"
            );
            assert_eq!(
                content_length,
                Some(100),
                "the length the response declared is what the transport reports"
            );
        }
        other => panic!(
            "the transport answered {other:?} for a response that declared 100 bytes \
             and closed after 3"
        ),
    }
    assert_eq!(
        server.hits(),
        vec!["/truncated".to_owned()],
        "the server did not see the one request"
    );
}

/// The `CONNECT` row `tools/proxy-bypass-oracle` recorded for one shape of
/// connect-callback throw: what `HttpRequestModule.cs` 687 reports, and the
/// exception that became the wrapper's inner.
fn connect_row(shape: &str) -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/proxy-bypass/bypass.txt");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("the proxy bypass recording at {path:?}: {error}"));
    let row = text
        .lines()
        .map(|line| line.split('\t').map(str::to_owned).collect::<Vec<String>>())
        .find(|row| {
            row.first().map(String::as_str) == Some("CONNECT")
                && row.get(1).map(String::as_str) == Some(shape)
        })
        .unwrap_or_else(|| panic!("the recording carries no CONNECT {shape} row"));
    assert_eq!(row.len(), 4, "the CONNECT {shape} row is not four fields");
    row
}

/// A connection that never opens carries the sentence the recording names and not
/// the empty text of the pin's bare catch (`OutboundUrlFilter.cs` 607,
/// `HttpRequestModule.cs` 684-688).
///
/// The callback throws `HttpRequestException("Connection failed", lastError)` when
/// every permitted answer failed, and `SocketsHttpHandler` wraps whatever a connect
/// callback throws in an `HttpRequestException` whose message is that exception's
/// own plus the endpoint out of the request's URI — which is what the pin's own doc
/// at `OutboundUrlFilter.cs` 40-42 says, that the wrapper's message is not the
/// callback's. The module reports `Unwrap(e).Message` at 687 and `Unwrap` picks the
/// inner only for a filter refusal, so a connection failure reaches the script as
/// the wrapped text with the 499 a null `StatusCode` gives.
///
/// Neither half is typed here. The `CONNECT SENTENCE` row is what .NET answered
/// for the 607 shape, and this run compares its own message against that row's
/// sentence with the endpoint its own URI gave. A transport that dropped the send
/// error answered this run the empty string, so the script could not tell a
/// refused connection from a server that answered nothing.
#[test]
fn a_connection_that_never_opens_carries_the_pin_s_sentence() {
    let port = closed_port();
    let mut transport = transport(&config_expecting(port, 0), test_dns(), None, now_seconds());
    let answer = transport.ask(get_wire(&format!("http://127.0.0.1:{port}/status")));
    let row = connect_row("SENTENCE");
    let (sentence, endpoint) = row[2]
        .split_once(" (")
        .expect("the recorded sentence carries the endpoint .NET appended");
    let host = endpoint
        .trim_end_matches(')')
        .split(':')
        .next()
        .expect("the recorded endpoint carries a host");
    match answer {
        HttpWireResult::Failure {
            status_code: None,
            message,
        } => assert_eq!(
            message,
            format!("{sentence} ({host}:{port})"),
            "the connection failure did not carry the sentence the recording names \
             ({:?}) with the endpoint this request's own URI gave",
            row[2]
        ),
        other => panic!(
            "the transport answered {other:?} for a port nothing listens on, so the \
             send error was dropped or read as something else"
        ),
    }
}

/// A service whose first permitted address is closed and whose second serves is
/// reached on the second (`OutboundUrlFilter.cs` 588-604).
///
/// `ConnectToAllowedAddress` walks the answers in the resolver's order, skips the
/// ones `IsAddressAllowed` refuses, and returns the first connection that opens,
/// keeping only the last socket error to name when none does. A transport that
/// carried one address and not the list answered this run the empty string: the
/// operator's service was unreachable whenever its first address was down.
#[test]
fn a_service_whose_first_address_is_closed_is_reached_on_the_second() {
    let server = Server::new();
    server.with_status(Status {
        code: 201,
        reason: "Created",
        body: "created-ok".to_owned(),
    });
    server.serve();
    let mut dns = Dns::default();
    // The closed address first: the order is the resolver's, and the run is about
    // the walk reaching past it.
    dns.insert(
        TWO_ADDRESS_NAME,
        vec![
            IpAnswer::V4(u32::from(std::net::Ipv4Addr::from(CLOSED_ADDRESS))),
            IpAnswer::V4(u32::from(std::net::Ipv4Addr::LOCALHOST)),
        ],
    );
    // Both answers have to be excepted, or the whole-set gate refuses the name
    // and the run witnesses the gate rather than the walk.
    let config = config_expecting_endpoints(
        &[
            format!("127.0.0.2:{}", server.port),
            format!("127.0.0.1:{}", server.port),
        ],
        0,
    );
    let mut transport = transport(&config, dns, None, now_seconds());
    let answer = transport.ask(get_wire(&format!(
        "http://{TWO_ADDRESS_NAME}:{port}/status",
        port = server.port
    )));
    match answer {
        HttpWireResult::Response { status, body, .. } => {
            assert_eq!(status, 201, "the second address did not serve");
            assert_eq!(body, "created-ok", "the body is not the server's own");
        }
        other => panic!(
            "the transport answered {other:?} for a name whose second permitted \
             address serves, so only the first answer reached the socket"
        ),
    }
    assert_eq!(
        server.hits(),
        vec!["/status".to_owned()],
        "the server did not see the request the walk reached"
    );
}

/// A name with one permitted and one refused IPv4 answer is refused **whole**,
/// before a socket, and the refused server records no connection
/// (`OutboundUrlFilter.cs` 432-465, `LSLSystemAPI.cs` 15071).
///
/// `CheckAllowed` returns false as soon as any IPv4 answer is disallowed, and the
/// script's call returns before the request is started at all; only
/// `ConnectToAllowedAddress`'s own walk skips a refused answer. A transport that
/// ran the walk alone connected to the permitted address and answered this run
/// 200 with a body from a server the operator's list did not allow the name to
/// reach.
#[test]
fn a_name_with_one_refused_answer_is_refused_whole_before_the_socket() {
    let server = Server::new();
    server.serve();
    let mut dns = Dns::default();
    dns.insert(
        MIXED_ANSWER_NAME,
        vec![
            // Inside `10.0.0.0/8`, which the pin's default list refuses.
            IpAnswer::V4(u32::from(std::net::Ipv4Addr::from(BLOCKED_ADDRESS))),
            // The loopback `config_for` excepts, so the walk alone would connect.
            IpAnswer::V4(u32::from(std::net::Ipv4Addr::LOCALHOST)),
        ],
    );
    let mut transport = transport(&config_for(&server, 0), dns, None, now_seconds());
    let answer = transport.ask(get_wire(&format!(
        "http://{MIXED_ANSWER_NAME}:{port}/status",
        port = server.port
    )));
    match answer {
        HttpWireResult::Failure {
            status_code: None,
            message,
        } => assert_eq!(
            message,
            format!("Request to {MIXED_ANSWER_NAME} disallowed by filter"),
            "the refusal is not the filter's own sentence"
        ),
        other => panic!(
            "the transport answered {other:?} for a name whose answer set the operator's \
             list refuses whole, so the connect walk ran without the gate above it"
        ),
    }
    assert!(
        server.hits().is_empty(),
        "a name with one refused answer opened a socket: {:?}",
        server.hits()
    );
}

/// A configured exception hostname is resolved again when its refresh is due, and
/// the addresses it holds are the ones the region would connect to
/// (`OutboundUrlFilter.cs` 394-401).
///
/// `RefreshHostExceptions` resolves **each** hostname the operator's exception
/// list carries, not the request's host, and replaces the held addresses when the
/// answer differs. A refresh triggered by a request that resolved only its own
/// host would therefore find every exception hostname unanswered, keep the
/// addresses the region started with and write the next deadline: the operator's
/// exceptions would name the old addresses for the life of the region and the
/// replacement would never be reached. This run installs a module whose clock is
/// stale, so the one-minute refresh is due on the first request, and a resolver
/// that answers the name with the address it held at install and then with a
/// different one.
#[test]
fn an_exception_hostname_is_resolved_again_when_the_refresh_is_due() {
    let server = Server::new();
    server.serve();
    let config = Config::parse(&format!(
        "[Network]\n\
         OutboundDisallowForUserScriptsExcept = {name}:{port}\n\
         OutboundDisallowForUserScriptsExceptRefreshMinutes = 1\n\
         [ScriptsHttpRequestModule]\n\
         PrimRequestsPerSec = 1000\n\
         PrimRequestsBurst = 50\n\
         PrimOwnerRequestsPerSec = 1000\n\
         PrimOwnerRequestsBurst = 50\n\
         RequestsTimeOut = 10000\n\
         [XMLRPC]\n\
         XmlRpcPort = 0\n",
        name = STALE_EXCEPTION_NAME,
        port = server.port,
    ))
    .expect("parses");
    let answers = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&answers);
    let resolver: Resolver = Arc::new(move |host: &str| {
        if host != STALE_EXCEPTION_NAME {
            return Vec::new();
        }
        let call = seen.fetch_add(1, Ordering::SeqCst);
        if call == 0 {
            // The address the name answered when the region started: inside the
            // range the default list refuses, so a module holding it refuses the
            // request to the loopback this run asks for.
            vec![IpAnswer::V4(u32::from(std::net::Ipv4Addr::new(
                10, 9, 9, 9,
            )))]
        } else {
            // The address it answers now, which is the one the server bound.
            vec![IpAnswer::V4(u32::from(std::net::Ipv4Addr::LOCALHOST))]
        }
    });
    // `0`: the region started at the epoch, so the refresh is due on the first
    // request however long the test has run.
    let mut transport = transport(&config, Dns::default(), Some(resolver), 0);
    let answer = transport.ask(get_wire(&format!(
        "http://127.0.0.1:{port}/status",
        port = server.port
    )));
    match answer {
        HttpWireResult::Response { status, .. } => assert_eq!(
            status, 200,
            "the exception hostname kept the address the region started with, so the \
             operator's replacement was never reached"
        ),
        other => panic!(
            "the transport answered {other:?} for a request the refreshed exception \
             list allows"
        ),
    }
    assert_eq!(
        server.hits(),
        vec!["/status".to_owned()],
        "the server did not see the request the refreshed exception allows"
    );
    assert!(
        answers.load(Ordering::SeqCst) >= 2,
        "the exception hostname was resolved {} time(s): once at install and not \
         again at the refresh, which is the staleness this run is about",
        answers.load(Ordering::SeqCst)
    );
}

/// A first exception hostname whose lookup outlasts the shared wait is skipped
/// within the batch, and the request still answers.
///
/// This is the bounded half of the rotation. The batch shares one
/// `DNS_WAIT` moment across the exception hostnames, and a name whose turn comes
/// after that moment passed is not asked for: the refresh keeps the addresses it
/// holds for that name (`OutboundUrlFilter.cs` 400-403), and the wire's cursor
/// gives the skipped name its turn on the batch after it. The second half — that
/// the batch after starts where this one stopped — cannot be witnessed in one
/// request: the refresh interval is a wall-clock minute and a run that asked
/// twice would spend it, so the unit test in `src/script_outbound.rs` carries
/// that half and this one carries the bound.
///
/// The resolver holds the first name's **second** lookup — the one this due
/// batch makes, the install having asked it once already — past the shared wait.
#[test]
fn a_slow_exception_name_is_skipped_within_its_batch_and_the_request_still_answers() {
    let server = Server::new();
    server.serve();
    let config = Config::parse(&format!(
        "[Network]\n\
         OutboundDisallowForUserScriptsExcept = 127.0.0.1:{port}|{first}:9|{second}:9\n\
         OutboundDisallowForUserScriptsExceptRefreshMinutes = 1\n\
         [ScriptsHttpRequestModule]\n\
         PrimRequestsPerSec = 1000\n\
         PrimRequestsBurst = 50\n\
         PrimOwnerRequestsPerSec = 1000\n\
         PrimOwnerRequestsBurst = 50\n\
         RequestsTimeOut = 10000\n\
         [XMLRPC]\n\
         XmlRpcPort = 0\n",
        port = server.port,
        first = SLOW_FIRST,
        second = SLOW_SECOND,
    ))
    .expect("parses");
    let asked = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = Arc::clone(&asked);
    let resolver: Resolver = Arc::new(move |host: &str| {
        let calls = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|name| name.as_str() == host)
            .count();
        seen.lock().unwrap().push(host.to_owned());
        if host == SLOW_FIRST && calls == 1 {
            // The due batch's ask of this name: hold it past the two seconds the
            // batch shares, the way a name whose resolver is slow holds every
            // batch that starts at it.
            std::thread::sleep(Duration::from_millis(2300));
        }
        if host == SLOW_FIRST || host == SLOW_SECOND {
            vec![IpAnswer::V4(u32::from(std::net::Ipv4Addr::new(
                10, 9, 9, 9,
            )))]
        } else {
            Vec::new()
        }
    });
    // `0`: the region started at the epoch, so the refresh is due on the first
    // request however long the test has run.
    let mut transport = transport(&config, Dns::default(), Some(resolver), 0);
    let answer = transport.ask(get_wire(&format!(
        "http://127.0.0.1:{port}/status",
        port = server.port
    )));
    match answer {
        HttpWireResult::Response { status, .. } => assert_eq!(
            status, 200,
            "the request the excepted endpoint allows did not answer while the slow \
             exception name was being skipped"
        ),
        other => panic!(
            "the transport answered {other:?} for a request the refreshed exception \
             list allows"
        ),
    }
    assert_eq!(
        server.hits(),
        vec!["/status".to_owned()],
        "the server did not see the request the refreshed exception allows"
    );
    assert_eq!(
        *asked.lock().unwrap(),
        vec![
            SLOW_FIRST.to_owned(),
            SLOW_SECOND.to_owned(),
            SLOW_FIRST.to_owned(),
        ],
        "the asked log is the install's two names and the batch's first: a batch \
         that asked every name dropped the shared wait, and one that never asked \
         the request's host or the name at the head of the list starved it"
    );
}

/// The lookup the route runs below share: the name the route is judged on,
/// answered with the loopback a server bound, and nothing else, so no run depends
/// on what the machine resolves.
fn route_dns() -> Dns {
    let mut dns = Dns::default();
    dns.insert(
        ROUTE_NAME,
        vec![IpAnswer::V4(u32::from(std::net::Ipv4Addr::LOCALHOST))],
    );
    dns
}

/// A configured route carries the request, and the target never sees it
/// (`HttpRequestModule.cs` 158-164 with `UseProxy = true`).
///
/// The witness is the pair of logs rather than the reply, because both readings
/// answer 200: an absolute-form request line at the route and nothing at the
/// target is a socket to the route, and the same reply at the target with nothing
/// at the route is a socket to the target. The request line is absolute-form
/// because that is what an HTTP proxy is asked for — `GET http://host/path`
/// rather than `GET /path` — and it is the one thing on the wire that says which
/// of the two happened.
///
/// The name is not loopback and is not bypassed, so the request is carried. The
/// two runs below differ only in the exceptions key, which is what makes this a
/// witness of the bypass rule and not of the lookup.
#[test]
fn a_configured_route_carries_the_request_and_the_target_sees_nothing() {
    let route = Server::new();
    route.serve();
    let target = Server::new();
    target.serve();
    let config = config_with_startup(
        &format!("HttpProxy = http://127.0.0.1:{}", route.port),
        &[format!("127.0.0.1:{}", target.port)],
        0,
    );
    let mut transport = transport(&config, route_dns(), None, now_seconds());
    let wanted = format!("http://{ROUTE_NAME}:{}/status", target.port);
    match transport.ask(get_wire(&wanted)) {
        HttpWireResult::Response { status, .. } => assert_eq!(
            status, 200,
            "the route answered the request, so the reply is the route's own"
        ),
        other => panic!("the transport answered {other:?} for a request a route carries"),
    }
    assert_eq!(
        route.hits(),
        vec![wanted],
        "the route did not receive the request in absolute form"
    );
    assert!(
        target.hits().is_empty(),
        "the target saw {} request(s) under a configured route that does not bypass \
         this name",
        target.hits().len()
    );
}

/// An exception entry sends the request to its target and not to the route
/// (`WebProxy.IsBypassed`, measured: an entry is matched unanchored and
/// case-insensitively against the request's own text — the scheme, the host and
/// a port only when it is not the scheme's default; the recording's `BYPASS`
/// rows carry the readings).
///
/// The same URL, the same lookup and the same route as the run above, with one
/// key added, so the difference between the two logs is the bypass rule and not
/// anything else.
#[test]
fn an_exception_entry_sends_the_request_to_its_target_and_not_to_the_route() {
    let route = Server::new();
    route.serve();
    let target = Server::new();
    target.serve();
    let config = config_with_startup(
        &format!(
            "HttpProxy = http://127.0.0.1:{}\nHttpProxyExceptions = {ROUTE_NAME}",
            route.port
        ),
        &[format!("127.0.0.1:{}", target.port)],
        0,
    );
    let mut transport = transport(&config, route_dns(), None, now_seconds());
    match transport.ask(get_wire(&format!(
        "http://{ROUTE_NAME}:{}/status",
        target.port
    ))) {
        HttpWireResult::Response { status, .. } => assert_eq!(
            status, 200,
            "the target answered the request, so the reply is the target's own"
        ),
        other => {
            panic!("the transport answered {other:?} for a request an exception entry bypasses")
        }
    }
    assert_eq!(
        target.hits(),
        vec!["/status".to_owned()],
        "the exception entry did not send the request to its own target"
    );
    assert!(
        route.hits().is_empty(),
        "the route saw {} request(s) for a name its own exception list names",
        route.hits().len()
    );
}

/// An entry anchored to the request's own text sends the request to its target
/// (`WebProxy.IsBypassed`, measured: the recording's `BYPASS` rows —
/// `^http://example\.com:8080$` bypasses `http://example.com:8080/x`).
///
/// The same URL, the same lookup and the same route as the run above, with the
/// exception key anchored to the scheme-and-port text instead of naming the host
/// bare. A matcher that saw the host alone — this module's reading before Q843's
/// review — did not bypass this request and sent it to the route, where the pin
/// sends it to its target; that is the wrong server the review measured.
#[test]
fn an_exception_entry_anchored_to_the_scheme_and_port_sends_the_request_to_its_target() {
    let route = Server::new();
    route.serve();
    let target = Server::new();
    target.serve();
    let entry = format!(r"^http://routed\.example:{}$", target.port);
    let config = config_with_startup(
        &format!(
            "HttpProxy = http://127.0.0.1:{}\nHttpProxyExceptions = {entry}",
            route.port
        ),
        &[format!("127.0.0.1:{}", target.port)],
        0,
    );
    let mut transport = transport(&config, route_dns(), None, now_seconds());
    match transport.ask(get_wire(&format!(
        "http://{ROUTE_NAME}:{}/status",
        target.port
    ))) {
        HttpWireResult::Response { status, .. } => assert_eq!(
            status, 200,
            "the target answered the request, so the reply is the target's own"
        ),
        other => panic!("the transport answered {other:?} for a request the entry's text matches"),
    }
    assert_eq!(
        target.hits(),
        vec!["/status".to_owned()],
        "the anchored entry did not send the request to its own target"
    );
    assert!(
        route.hits().is_empty(),
        "the route saw {} request(s) for a target its exception text names",
        route.hits().len()
    );
}

/// The inverse error the review named: a host-only anchor no longer matches the
/// pin's text, so the route carries the request.
///
/// `^routed\.example$` is the anchor that matched under a host-only reading, and
/// the pin does not bypass this request for it: the text is
/// `http://routed.example:PORT`, and an anchor that does not start at the scheme
/// matches nothing in it. A matcher that kept seeing the host alone would send
/// this request to its target, where the pin carries it.
#[test]
fn a_host_only_anchor_leaves_the_request_to_the_route() {
    let route = Server::new();
    route.serve();
    let target = Server::new();
    target.serve();
    let config = config_with_startup(
        &format!(
            "HttpProxy = http://127.0.0.1:{}\nHttpProxyExceptions = ^routed\\.example$",
            route.port
        ),
        &[format!("127.0.0.1:{}", target.port)],
        0,
    );
    let mut transport = transport(&config, route_dns(), None, now_seconds());
    let wanted = format!("http://{ROUTE_NAME}:{}/status", target.port);
    match transport.ask(get_wire(&wanted)) {
        HttpWireResult::Response { status, .. } => assert_eq!(
            status, 200,
            "the route answered the request, so the reply is the route's own"
        ),
        other => panic!("the transport answered {other:?} for a request a route carries"),
    }
    assert_eq!(
        route.hits(),
        vec![wanted],
        "the route did not receive the request in absolute form"
    );
    assert!(
        target.hits().is_empty(),
        "the target saw {} request(s) for a host-only anchor the pin's text does \
         not match",
        target.hits().len()
    );
}

/// `bypassOnLocal`, which both constructor arms pass (`HttpRequestModule.cs` 112
/// and 114): a request to loopback goes to its own target however the route is
/// configured, and the connect step judges it as it would with no route at all.
///
/// Measured at the pinned .NET with `new WebProxy(url, true)`: `127.0.0.1`,
/// `127.0.0.2`, `[::1]`, `[::ffff:127.0.0.1]`, `localhost` and `LOCALHOST`
/// bypass, and `10.0.0.5`, `0.0.0.0` and `example.com` do not. The machine's own
/// addresses bypass at the pin too, and that arm is the one
/// [D-Q843](../../../docs/decisions/D-Q843-the-installed-proxy-route.md) records
/// as not reproduced here, so no run asks for one.
#[test]
fn a_loopback_target_goes_to_its_own_target_under_a_configured_route() {
    let route = Server::new();
    route.serve();
    let target = Server::new();
    target.serve();
    let config = config_with_startup(
        &format!("HttpProxy = http://127.0.0.1:{}", route.port),
        &[format!("127.0.0.1:{}", target.port)],
        0,
    );
    let mut transport = transport(&config, route_dns(), None, now_seconds());
    match transport.ask(get_wire(&format!(
        "http://127.0.0.1:{}/status",
        target.port
    ))) {
        HttpWireResult::Response { status, .. } => assert_eq!(
            status, 200,
            "the target answered the request, so the reply is the target's own"
        ),
        other => panic!("the transport answered {other:?} for a request to loopback"),
    }
    assert_eq!(
        target.hits(),
        vec!["/status".to_owned()],
        "loopback bypasses the route, so the request went to its own target"
    );
    assert!(
        route.hits().is_empty(),
        "the route saw {} request(s) for a loopback target",
        route.hits().len()
    );
}

/// A route that will not accept the connection answers 499 with no text, which is
/// a divergence and not the pin's answer (`OutboundUrlFilter.cs` 478-491 with
/// `HttpRequestModule.cs` 684-693).
///
/// `ConnectProxy` disposes the socket and **rethrows the socket's own exception**,
/// and the handler wraps that the way it wraps anything a connect callback throws,
/// so the pin's `catch (HttpRequestException e)` at 684 does receive it and 687
/// reports the socket error's own wording with the endpoint. The `CONNECT MARKER`
/// row of `fixtures/proxy-bypass/bypass.txt` witnesses the wrap over a throw that
/// is no `HttpRequestException`, which is the half of this a recording can hold:
/// the wording itself belongs to the operating system and varies between machines.
/// Ferroan answers the bare catch instead, and D-Q843 records the divergence.
///
/// What this run witnesses is Ferroan's own half and the route's: the request went
/// to the route and not past it, and a route that refused it came back a failure
/// and not a response a script would read as an answer.
#[test]
fn a_route_that_will_not_accept_the_connection_answers_no_text_and_diverges() {
    let route_port = closed_port();
    let target = Server::new();
    target.serve();
    let config = config_with_startup(
        &format!("HttpProxy = http://127.0.0.1:{route_port}"),
        &[format!("127.0.0.1:{}", target.port)],
        0,
    );
    let mut transport = transport(&config, route_dns(), None, now_seconds());
    match transport.ask(get_wire(&format!(
        "http://{ROUTE_NAME}:{}/status",
        target.port
    ))) {
        HttpWireResult::Failure {
            status_code: None,
            message,
        } => assert!(
            message.is_empty(),
            "a route's own failure carried {message:?}; Ferroan answers this arm \
             with the bare catch's empty text, and the pin's wording is the \
             operating system's own, which D-Q843 records as a divergence"
        ),
        other => panic!("the transport answered {other:?} for a route that refused the connection"),
    }
    assert!(
        target.hits().is_empty(),
        "the target saw {} request(s): the request went to the route and not past it",
        target.hits().len()
    );
}

// ── The readings ─────────────────────────────────────────────────────────────

/// The UUID text's shape, the one both replays read a generated key off with.
fn is_uuid_shape(text: &str) -> bool {
    text.len() == 36
        && text.chars().enumerate().all(|(index, character)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                character == '-'
            } else {
                character.is_ascii_hexdigit()
            }
        })
}
