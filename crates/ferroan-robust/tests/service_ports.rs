// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The listeners the shipped grid ini opens, and the answer a listener gives
//! for a path another listener serves (Q821).
//!
//! `the_shipped_list_opens_the_two_listeners_it_names` replays the committed
//! Nini-resolved dump of `GridServer.ini.example` through
//! [`ferroan_robust::plan::plan`] — the call `ferroan-robust`'s `main` makes —
//! and pins every connector's listener. The dump is
//! `cargo xtask config generate`'s output for the shipped file at the pin, and
//! `crates/ferroan-config/tests/oracle_fixtures.rs` regenerates and compares
//! it, so the ports this test asserts are the ports the file names and not
//! ones written here to match.
//!
//! `a_route_on_one_listener_is_the_pins_unknown_path_on_the_other` builds the
//! two listeners the shipped list opens on ephemeral ports and mounts each
//! through [`mount_root_and_status`], the production mount, then asks each for
//! the other's path. The pin's one server holds one handler table
//! (`BaseHttpServer.cs` 659-693) and answers a path it has no handler for with
//! `SendHTML404` (1744-1747, 1961-1973): 404, `text/html` with no charset, and
//! the page it loaded at start. The public listener carries grid info's
//! simple-stream routes; the private one carries a root XML-RPC method, the
//! registration form a connector puts on `/`. Both are production code, and
//! the page is the captured one at `fixtures/status/http404.body`.
//!
//! `the_process_opens_each_listener_the_list_names_and_logs_it` is the same
//! claim one level out: it starts the `ferroan-robust` binary on an ini whose
//! `[ServiceList]` names two ports, waits for both to answer, asks each for the
//! other's route and reads the process's own stdout, where the one line per
//! listener names the address, the port and the routes on it. Nothing between
//! the ini and the socket is a test's own: the plan, the mount and the accept
//! are the production path. Its ini names a third connector, the authorization
//! service, whose router `main` merges onto the listener its entry names: the
//! two routes above come from the status router the bind loop builds per port,
//! so they would answer on the right port however that merge went.
//!
//! `the_console_answers_on_the_listener_console_port_names` is the same claim
//! for `[Network] ConsolePort`: an ini that names a second port for the console
//! and gives it a user starts, the console opens a session on that port, the
//! same post on `[Network] port` is the pin's unknown-path answer, and the two
//! listener lines name the routes each carries.
//!
//! The last two are the row's other half: a section the list leaves out mounts
//! no route and still opens for what the process reads from it directly.
//! `the_account_plugins_open_the_stores_when_the_list_leaves_the_connectors_out`
//! starts the process on a list that names only the account connector, with
//! `[UserAccountService]` naming the inventory and avatar plugins: the pin
//! loads those plugins from the section's own keys whatever the list names
//! (`UserAccountService.cs` 76-82), so the two stores open, and the witness for
//! that is the process reaching a listen at all: an ini that names a plugin key
//! with no handle for it refuses the startup before any bind. The account
//! route's answer, and the two unlisted connectors' paths staying the pin's
//! unknown-path answer, are route placement.
//! `the_appearance_read_opens_its_stores_when_the_list_leaves_the_connectors_out`
//! does the same for the appearance read, whose modules come from the sections
//! (`AppearanceService.cs` 70-76 and 91-99).

#[path = "port_harness/mod.rs"]
mod port_harness;

use port_harness::free_port;
use std::fs;
use std::io::{Read as _, Write as _};
use std::net::SocketAddr;
use std::net::TcpStream as BlockingStream;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::serve;
use ferroan_config::Config;
use ferroan_robust::plan;
use ferroan_robust::status::{StatusRoutes, grid_info_root_table, mount_root_and_status};
use ferroan_services::root::RootDispatch;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// The connector list the shipped `[ServiceList]` carries, as this build names
/// them: the fifteen connectors it serves that this build also serves, and
/// the listener each one's entry puts them on.
///
/// `GridServer.ini.example` 108-152 at Pin10 names every connector it serves
/// on `${Const|PublicPort}` (8002) or `${Const|PrivatePort}` (8003) and sets
/// `[Network] port` to the private one (158). The served lines are asset 109,
/// inventory 110, grid 113, grid info 114, authentication 115, avatar 118,
/// login 119, presence 120, user account 121, grid user 122, agent preferences
/// 123, friends 124, map add 125, map get 126 and mute list 147 — fifteen.
/// The list names no map remove line, so that connector is a row here with no
/// listener. The experience (128), offline IM
/// (130), Groups (132), baked-texture (134), appearance (139), profiles (142)
/// and estate (145) lines are commented out there, so an ini derived from the
/// example serves those from no route at all even though their sections are
/// in the file; user alias, authorization and helo have no line in the list
/// and no section in the file, and the hypergrid groups connector has no line
/// here at all — `GridServer.HG.ini.example` 162 comments it on
/// `${Const|PublicPort}`, a file this build's dump does not carry.
///
/// The order is the dump's, which the generator sorts, and not the file's: the
/// ports are the claim, and both orders open the same two listeners.
const SHIPPED: &[(&str, Option<u16>)] = &[
    ("AgentPreferencesService", Some(8003)),
    ("AssetService", Some(8003)),
    ("AuthenticationService", Some(8003)),
    ("AvatarService", Some(8003)),
    ("FriendsService", Some(8003)),
    ("GridInfoService", Some(8002)),
    ("GridService", Some(8003)),
    ("GridUserService", Some(8003)),
    ("InventoryService", Some(8003)),
    ("LoginService", Some(8002)),
    ("MapAddService", Some(8003)),
    ("MapGetService", Some(8002)),
    ("MuteListService", Some(8003)),
    ("PresenceService", Some(8003)),
    ("UserAccountService", Some(8003)),
    ("AuthorizationService", None),
    ("BakedTextureService", None),
    ("EstateService", None),
    ("ExperienceService", None),
    ("GroupsService", None),
    ("HgGroupsService", None),
    ("HeloService", None),
    ("MapRemoveService", None),
    ("OfflineIMService", None),
    ("AppearanceService", None),
    ("UserAliasService", None),
    ("UserProfilesService", None),
];

/// The committed dump of the shipped ini, as a configuration.
///
/// Every row is `section`, `key` and `value` tab separated and sorted, and the
/// generator escapes `\`, newline, carriage return and tab. None of the shipped
/// file's values carries one — asserted below, so a dump that starts to does
/// not read as a literal — and the rows go through the same setter the services
/// replay uses, so no ini parsing sits between the dump and the plan.
fn shipped_config() -> Config {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/config/grid-shipped/resolved.txt");
    let dump = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("{}: {error}", path.display());
    });
    let mut config = Config::default();
    let mut rows = 0;
    for line in dump.lines() {
        let mut fields = line.split('\t');
        let (Some(section), Some(key), Some(value)) = (fields.next(), fields.next(), fields.next())
        else {
            panic!("resolved row is not three fields: {line:?}");
        };
        assert!(
            fields.next().is_none(),
            "resolved row has more than three fields: {line:?}"
        );
        for (what, text) in [("section", section), ("key", key), ("value", value)] {
            assert!(
                !text.contains('\\'),
                "{what} carries an escape the dump wrote, and this test reads it literally: {line:?}"
            );
        }
        config.set(section, key, value);
        rows += 1;
    }
    assert!(rows > 90, "expected the shipped ini's rows, read {rows}");
    config
}

#[test]
fn the_shipped_list_opens_the_two_listeners_it_names() {
    let config = shipped_config();
    // `[Network] port` is the private port, and the two `${Const|...}` tokens
    // the list writes its prefixes with resolve to the two ports below.
    assert_eq!(config.get("Network", "port"), Some("8003"));
    assert_eq!(config.get("Const", "PublicPort"), Some("8002"));
    assert_eq!(config.get("Const", "PrivatePort"), Some("8003"));
    let plan = plan::plan(&config).expect("the shipped ini starts");
    assert_eq!(plan.network_port, 8003);
    // Two listeners, `[Network] port` first: the private one the factory builds
    // and the public one `GetHttpServer` opens for grid info, login and map get.
    assert_eq!(plan.ports, vec![8003, 8002]);
    for (name, expected) in SHIPPED {
        assert_eq!(
            plan.port(name),
            *expected,
            "{name} is on the wrong listener"
        );
    }
    // Every connector the plan knows about is one of the rows above, so a
    // connector added to the table owes its listener here.
    assert_eq!(
        plan.selections.len(),
        SHIPPED.len(),
        "the connector table and the shipped list disagree on their size"
    );
    for (name, selection) in &plan.selections {
        // The listener `SHIPPED` puts this connector on, or `None` when the
        // shipped list does not name it.
        let expected = SHIPPED
            .iter()
            .find(|(listed, _)| listed == name)
            .and_then(|(_, port)| *port);
        assert_eq!(
            selection.port(),
            expected,
            "{name} is served where the shipped list does not put it"
        );
        assert!(
            ferroan_robust::plan::SERVICES
                .iter()
                .any(|(tabled, _, _)| tabled == name),
            "{name} is not in the connector table"
        );
    }
    // The entry's `Section@` prefix is absent from the shipped list, so every
    // connector reads its own section.
    assert_eq!(plan.section("LoginService"), Some("LoginService"));
    assert_eq!(plan.section("GridInfoService"), Some("GridInfoService"));
    // Which connectors share a listener: the log line one listener makes names
    // these, and `[Network] port` carries the console when `ConsolePort` is 0
    // or absent, which the shipped file leaves commented (209).
    let private = plan.on(8003);
    assert!(private.contains(&"AssetService"), "{private:?}");
    assert!(private.contains(&"MuteListService"), "{private:?}");
    assert!(private.contains(&"MapAddService"), "{private:?}");
    assert!(!private.contains(&"LoginService"), "{private:?}");
    let public = plan.on(8002);
    assert_eq!(
        public,
        vec!["GridInfoService", "LoginService", "MapGetService"]
    );
    // The split the warning at the bind reads. Neither listener carries a public
    // surface and a private one together, and the shipped file leaves
    // `ConsolePort` commented (209), so a console `[Network] ConsoleUser` sets
    // one goes to `[Network] port` — the private listener — which is not mixed
    // either.
    assert_eq!(plan.console_port, 8003);
    assert!(
        !plan.mixed(8002, false),
        "the public listener is public only"
    );
    assert!(
        !plan.mixed(8003, false),
        "the private listener is private only"
    );
    assert!(
        !plan.mixed(8003, true),
        "the console is on the private listener"
    );
}

/// One HTTP exchange over a real connection, answered and closed.
struct Reply {
    status: u16,
    content_type: String,
    body: Vec<u8>,
}

async fn exchange(addr: SocketAddr, method: &str, path: &str, body: &[u8]) -> Reply {
    let mut request =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    if !body.is_empty() {
        request.push_str("Content-Type: text/xml\r\n");
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    stream.write_all(request.as_bytes()).await.expect("write");
    if !body.is_empty() {
        stream.write_all(body).await.expect("body");
    }
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read");
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("a response head");
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body = raw[split + 4..].to_vec();
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .expect("a status line");
    let content_type = lines
        .find(|line| line.to_ascii_lowercase().starts_with("content-type:"))
        .and_then(|line| line.split_once(':'))
        .map(|(_, value)| value.trim().to_owned())
        .unwrap_or_default();
    Reply {
        status,
        content_type,
        body,
    }
}

/// One listener, mounted and served the way `main` mounts and serves it: the
/// same `accepted_nodelay` accept, the same `ConnectInfo` composition, and the
/// same `mount_root_and_status`. A router served without the connect-info
/// extension cannot extract the caller's address the merged root reads, and
/// answers the 500 instead of the route (`hg_baseline.rs` records the same).
async fn listener_for(
    config: &Config,
    root: RootDispatch,
    routes: StatusRoutes,
) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let bound = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = bound.local_addr().expect("the address");
    let router = mount_root_and_status(axum::Router::new(), config, root, routes);
    (
        addr,
        tokio::spawn(async move {
            serve(
                ferroan_http::accepted_nodelay(bound),
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .expect("serve");
        }),
    )
}

#[tokio::test]
async fn a_route_on_one_listener_is_the_pins_unknown_path_on_the_other() {
    let config = shipped_config();
    let plan = plan::plan(&config).expect("the shipped ini starts");
    // The two listeners the shipped list opens, on ephemeral ports: the public
    // one carries grid info's simple-stream routes, which 114 puts it on, and
    // the private one carries a root XML-RPC method, the registration form a
    // connector on `${Const|PrivatePort}` puts on `/`. Each holds a route the
    // other does not, and `/` has one owner per listener
    // (`BaseHttpServer.cs` 659-693).
    let (public, public_job) = listener_for(
        &config,
        RootDispatch::new(),
        StatusRoutes {
            grid_info: true,
            helo: false,
        },
    )
    .await;
    let (private, private_job) = listener_for(
        &config,
        RootDispatch::new().with_xml_rpc(grid_info_root_table(&config)),
        StatusRoutes::default(),
    )
    .await;
    assert_eq!(plan.ports.len(), 2, "the shipped list opens two listeners");

    // The public listener serves the route its entry names, and not the page a
    // listener with no handler for it answers with.
    let served = exchange(public, "GET", "/get_grid_info", &[]).await;
    assert_eq!(served.status, 200, "grid info is on the public port");
    assert_ne!(
        served.body,
        pin_page(),
        "the served route is not the 404 page"
    );

    // The same request on the private listener is the pin's answer for a path
    // it has no handler for.
    let refused = exchange(private, "GET", "/get_grid_info", &[]).await;
    assert_unknown(&refused, "grid info on the private port");

    // And a request for the private listener's root method on the public port
    // is that same answer: 404, `text/html` with no charset, and the page.
    let call = br#"<?xml version="1.0"?><methodCall><methodName>get_grid_info</methodName><params/></methodCall>"#
        .to_vec();
    let answered = exchange(private, "POST", "/", &call).await;
    assert_eq!(
        answered.status, 200,
        "the root method is on the private port"
    );
    let refused = exchange(public, "POST", "/", &call).await;
    assert_unknown(&refused, "a root method on the public port");

    // A path neither listener serves gets the same answer on both.
    for addr in [public, private] {
        let reply = exchange(addr, "GET", "/no-such-route", &[]).await;
        assert_unknown(&reply, "/no-such-route on {addr}");
    }

    public_job.abort();
    private_job.abort();
}

/// The pin's unknown-path answer, asserted as one: the status, the content type
/// with no charset, and the captured page's bytes.
fn assert_unknown(reply: &Reply, what: &str) {
    assert_eq!(reply.status, 404, "{what}");
    assert_eq!(reply.content_type, "text/html", "{what}");
    assert_eq!(reply.body, pin_page(), "{what}");
}

/// `fixtures/status/http404.body`, the knomes page the pin serves for a path it
/// has no handler for. `ferroan_http::HTTP_404` is these bytes; the fixture is
/// the capture, and comparing against it is what makes the assertion evidence.
fn pin_page() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/status/http404.body");
    let captured =
        std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert_eq!(
        captured,
        ferroan_http::HTTP_404.as_bytes(),
        "the served page and the capture disagree"
    );
    captured
}

/// A directory this run created, removed when the test ends on any path.
struct TempDir(PathBuf);

static DIRS: AtomicUsize = AtomicUsize::new(0);

impl TempDir {
    fn new(tag: &str) -> Self {
        // The startup gate's naming: pid, nanoseconds and a per-process
        // counter, so the Drop only ever removes a directory this run created.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "ferroan-robust-service-ports-{tag}-{}-{nanos}-{}",
            std::process::id(),
            DIRS.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).expect("the directory");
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

/// The started process and the ports it was started on, killed when the test
/// ends on any path so a failing assertion cannot leave a listener behind.
struct Running {
    child: Child,
    ports: Vec<u16>,
}

impl Running {
    /// One of the ports this process was started on, in the order the caller
    /// named them.
    fn port(&self, index: usize) -> u16 {
        self.ports[index]
    }

    /// The address of one of those ports.
    fn addr(&self, index: usize) -> SocketAddr {
        socket(self.ports[index])
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One request over a blocking connection, answered and closed.
fn request(addr: SocketAddr, method: &str, path: &str, body: &[u8]) -> (u16, String, Vec<u8>) {
    let mut stream = BlockingStream::connect(addr).expect("connect");
    let mut wire = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    if !body.is_empty() {
        wire.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    wire.push_str("\r\n");
    stream.write_all(wire.as_bytes()).expect("write");
    if !body.is_empty() {
        stream.write_all(body).expect("write the body");
    }
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read");
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("a response head");
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body = raw[split + 4..].to_vec();
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .expect("a status line");
    let content_type = lines
        .find(|line| line.to_ascii_lowercase().starts_with("content-type:"))
        .and_then(|line| line.split_once(':'))
        .map(|(_, value)| value.trim().to_owned())
        .unwrap_or_default();
    (status, content_type, body)
}

/// One GET over a blocking connection.
fn get(addr: SocketAddr, path: &str) -> (u16, String, Vec<u8>) {
    request(addr, "GET", path, b"")
}

/// One OPTIONS over a blocking connection, as the status and the whole head
/// lowercased: the CORS branch the map dispatch answers OPTIONS with adds a
/// header the tuple helpers drop, and the head is the only place to read it.
fn options(addr: SocketAddr, path: &str) -> (u16, String) {
    let mut stream = BlockingStream::connect(addr).expect("connect");
    let wire = format!("OPTIONS {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    stream.write_all(wire.as_bytes()).expect("write");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read");
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("a response head");
    let head = String::from_utf8_lossy(&raw[..split]).to_lowercase();
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .expect("a status line");
    (status, head)
}

/// `SendHTML404`'s answer read off the wire, asserted as one: the status, the
/// content type with no charset, and the captured page's bytes.
fn assert_unknown_on_the_wire(reply: &(u16, String, Vec<u8>), what: &str) {
    assert_eq!(reply.0, 404, "{what}");
    assert_eq!(reply.1, "text/html", "{what}");
    assert_eq!(reply.2, pin_page(), "{what}");
}

/// The authorization service's request body. `read_id` (`authorize.rs` 119-217)
/// reads one `ID` at depth two and the handler echoes it into the reply, so
/// this is the smallest body that answers 200.
const AUTHORIZED: &str = "<AuthorizationRequest><ID>ferroan</ID></AuthorizationRequest>";

/// The claim the shipped ini makes, made against the running process: an ini
/// whose `[ServiceList]` names two ports starts, opens both, serves each route
/// only on the port its own entry names, and says so once per listener.
///
/// `[Network] port` is the private listener the factory builds first and the
/// list's other entry opens the public one, the split `GridServer.ini.example`
/// makes at 114 (grid info, public) and 158 (`[Network] port`, private). The
/// three routes are the three forms a connector registers: grid info's
/// simple-stream path and helo's, both of which the bind loop puts on a
/// listener from the plan alone, and the authorization service's, whose router
/// `main` merges onto the listener its entry names. The merged router is the
/// one that proves a connector's own routes landed on the listener of its
/// entry: the bind loop places the two status routes from the plan alone, so
/// they answer on the right port however the merge went.
#[test]
fn the_process_opens_each_listener_the_list_names_and_logs_it() {
    let dir = TempDir::new("two-listeners");
    let running = start_listeners(&dir, Log::Stdout, 2, |ports| {
        let private = ports[0];
        let public = ports[1];
        format!(
            "[Network]\nport = {private}\nbind_ip_address = \"127.0.0.1\"\n\n\
             [GridInfoService]\nlogin = http://127.0.0.1:{public}/\n\
             gridname = Ferroan Test Grid\ngridnick = ferroan\n\n\
             [HeloService]\nHandlers = opensim-robust\n\n\
             [AuthorizationService]\n\
             LocalServiceModule = OpenSim.Services.AuthorizationService.dll:AuthorizationService\n\n\
             [ServiceList]\n\
             GridInfoConnector = {public}/OpenSim.Server.Handlers.dll:GridInfoServerInConnector\n\
             HeloConnector = {private}/OpenSim.Server.Handlers.dll:HeloServiceInConnector\n\
             AuthorizationConnector = {public}/OpenSim.Server.Handlers.dll:AuthorizationServerConnector\n"
        )
    });
    let private = running.port(0);
    let public = running.port(1);
    assert_ne!(private, public, "two listeners need two ports");

    // Each route answers on the port its entry names.
    assert_eq!(get(socket(public), "/get_grid_info").0, 200);
    assert_eq!(get(socket(private), "/helo").0, 200);
    // And the pin's unknown-path answer on the port the other entry names.
    assert_unknown_on_the_wire(
        &get(socket(private), "/get_grid_info"),
        "grid info on the private listener",
    );
    assert_unknown_on_the_wire(&get(socket(public), "/helo"), "helo on the public listener");

    // The authorization service's router is merged onto a listener rather than
    // placed from the plan, so this is the route that witnesses the merge.
    let authorized = request(
        socket(public),
        "POST",
        "/authorization",
        AUTHORIZED.as_bytes(),
    );
    assert_eq!(
        authorized.0, 200,
        "the authorization route on its own listener"
    );
    assert_eq!(
        authorized.1, "application/xml",
        "the authorization content type"
    );
    assert!(
        String::from_utf8_lossy(&authorized.2).contains("ferroan has been authorized"),
        "the authorization reply: {}",
        String::from_utf8_lossy(&authorized.2)
    );
    assert_unknown_on_the_wire(
        &request(
            socket(private),
            "POST",
            "/authorization",
            AUTHORIZED.as_bytes(),
        ),
        "the authorization route on the private listener",
    );

    // One line per listener, naming the address, the port and the routes.
    let log = fs::read_to_string(dir.path(LINES)).expect("the log");
    let listeners: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("listener on"))
        .collect();
    assert_eq!(listeners.len(), 2, "one line per listener: {log}");
    let expected: [(u16, &str, &[&str]); 2] = [
        (private, "private", &["HeloService"]),
        (
            public,
            "public",
            &["GridInfoService", "AuthorizationService"],
        ),
    ];
    for (port, name, routes) in expected {
        let line = listeners
            .iter()
            .find(|line| line.contains(&format!("127.0.0.1:{port},")))
            .unwrap_or_else(|| panic!("no listener line names 127.0.0.1:{port}: {log}"));
        for route in routes {
            assert!(
                line.contains(route),
                "the {name} listener's line does not name {route}: {log}"
            );
        }
    }
}

/// The claim the map image connector entries make, made against the running
/// process: each connector is served on the listener its own entry names, the
/// map listeners' answer for an unmatched path is the dispatch's own tail and
/// not the unknown-path page, and the process's own lines name the connector
/// on its listener.
///
/// The seam is the claim: axum keeps one fallback per router, so the map
/// dispatch joins the listener as its fallback and not as a merged router —
/// merged, the mount's page would replace it, and two such merges would panic
/// the startup (`status::mount_root_and_status_with_fallback`). An OPTIONS to
/// a path no route covers is the request that separates the two answers: on a
/// map listener the pin's CORS branch answers it 200 with its allow-origin
/// header (`BaseHttpServer.cs` 622-639), on the listener no map entry names the
/// page answers it 404.
///
/// The tile request is the GET handler's recorded missing-file answer — the
/// water tile, a 200 `image/jpeg` — and the same path on the map add listener,
/// whose entry names the add connector only, is the unknown-path page: the
/// port reads each connector's entry port and serves what the entry names.
#[test]
fn the_process_serves_the_map_connectors_on_the_listeners_their_entries_name() {
    let dir = TempDir::new("map-listeners");
    let running = start_listeners(&dir, Log::Stdout, 3, |ports| {
        let network = ports[0];
        let map_add = ports[1];
        let map_get = ports[2];
        format!(
            "[Network]\nport = {network}\nbind_ip_address = \"127.0.0.1\"\n\n\
             [MapImageService]\n\
             LocalServiceModule = OpenSim.Services.MapImageService.dll:MapImageService\n\
             HasProxy = false\n\n\
             [ServiceList]\n\
             MapAddConnector = {map_add}/OpenSim.Server.Handlers.dll:MapAddServiceConnector\n\
             MapGetConnector = {map_get}/OpenSim.Server.Handlers.dll:MapGetServiceConnector\n"
        )
    });
    let network = running.port(0);
    let map_add = running.port(1);
    let map_get = running.port(2);
    assert_ne!(network, map_add, "two listeners need two ports");
    assert_ne!(network, map_get, "two listeners need two ports");
    assert_ne!(map_add, map_get, "two listeners need two ports");

    // The tile path answers on the listener the get entry names: the tile file
    // is not on disk, so the recorded missing-file answer — the water tile, a
    // 200 `image/jpeg` — is what the wire shows.
    let tile = get(
        socket(map_get),
        "/map/abcdef01-2345-6789-abcd-ef0123456789/ferroan.jpg",
    );
    assert_eq!(tile.0, 200, "the map get listener serves the tile path");
    assert_eq!(tile.1, "image/jpeg", "the water tile's content type");

    // The same path on the map add listener is the pin's answer for a path
    // that listener has no handler for.
    assert_unknown_on_the_wire(
        &get(
            socket(map_add),
            "/map/abcdef01-2345-6789-abcd-ef0123456789/ferroan.jpg",
        ),
        "the tile path on the map add listener",
    );

    // The seam: an OPTIONS to a path no route covers is answered by the map
    // dispatch's own tail on a map listener, and by the page on the listener
    // no map entry names.
    let cors = options(socket(map_get), "/no-such-route");
    assert_eq!(
        cors.0, 200,
        "the map dispatch answers OPTIONS on its own tail"
    );
    assert!(
        cors.1.contains("access-control-allow-origin: *"),
        "the CORS branch's allow-origin header: {}",
        cors.1
    );
    assert_eq!(
        options(socket(network), "/no-such-route").0,
        404,
        "the unknown-path page answers OPTIONS on the listener no map entry names"
    );

    // One line per listener naming the address, the port and the routes, and
    // one line per map open.
    let log = fs::read_to_string(dir.path(LINES)).expect("the log");
    let listeners: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("listener on"))
        .collect();
    assert_eq!(listeners.len(), 3, "one line per listener: {log}");
    let expected: [(u16, &str, &[&str]); 3] = [
        (network, "network", &[]),
        (map_add, "map add", &["MapAddService"]),
        (map_get, "map get", &["MapGetService"]),
    ];
    for (port, name, routes) in expected {
        let line = listeners
            .iter()
            .find(|line| line.contains(&format!("127.0.0.1:{port},")))
            .unwrap_or_else(|| panic!("no listener line names 127.0.0.1:{port}: {log}"));
        if routes.is_empty() {
            assert!(
                !line.contains("Map"),
                "the {name} listener names no map connector: {line}"
            );
        }
        for route in routes {
            assert!(
                line.contains(route),
                "the {name} listener's line does not name {route}: {log}"
            );
        }
    }
    for (port, name) in [(map_add, "add"), (map_get, "get")] {
        assert!(
            log.contains(&format!("map image service on 127.0.0.1:{port}")),
            "no map open line names the {name} port: {log}"
        );
    }
}

/// The console session form `RemoteConsole.cs`'s `HandleHttpStartSession` reads,
/// with the user and pass the ini below names. The values are this test's own
/// and no grid's.
const CONSOLE_SESSION: &str = "USER=test-console&PASS=test-pass";

/// The claim `[Network] ConsolePort` makes, made against the running process: a
/// value that is neither `0` nor absent opens a listener of its own, the console
/// answers on it and on no other, and the process's own line for it names the
/// console.
///
/// `main` merges the console's router onto the port the plan resolved rather
/// than onto `[Network] port`, and that merge is the whole claim: the console's
/// session on its own listener and the pin's unknown-path answer for the same
/// post on `[Network] port` are its two sides, and the route the list names is
/// what witnesses the other listener is up and serving its own entry rather
/// than having been replaced by the console's.
#[test]
fn the_console_answers_on_the_listener_console_port_names() {
    let dir = TempDir::new("console-port");
    let running = start_listeners(&dir, Log::Stdout, 2, |ports| {
        let network = ports[0];
        let console = ports[1];
        format!(
            "[Network]\nport = {network}\nbind_ip_address = \"127.0.0.1\"\n\
             ConsolePort = {console}\nConsoleUser = test-console\n\
             ConsolePass = test-pass\n\n\
             [GridInfoService]\nlogin = http://127.0.0.1:{network}/\n\
             gridname = Ferroan Test Grid\ngridnick = ferroan\n\n\
             [ServiceList]\n\
             GridInfoConnector = {network}/OpenSim.Server.Handlers.dll:GridInfoServerInConnector\n"
        )
    });
    let network = running.port(0);
    let console = running.port(1);
    assert_ne!(network, console, "two listeners need two ports");

    // The console opens a session on the listener `ConsolePort` names, as
    // `RemoteConsole.cs`'s start answers a matching user and pass.
    let started = request(
        socket(console),
        "POST",
        "/StartSession/",
        CONSOLE_SESSION.as_bytes(),
    );
    assert_eq!(started.0, 200, "the console on its own listener");
    assert_eq!(started.1, "text/xml", "the console's content type");
    let session = String::from_utf8_lossy(&started.2).to_string();
    assert!(
        session.contains("<SessionID>"),
        "the console's session: {session}"
    );

    // The same post on `[Network] port` is the answer a listener gives for a
    // path it has no handler for, so the console is not on it.
    assert_unknown_on_the_wire(
        &request(
            socket(network),
            "POST",
            "/StartSession/",
            CONSOLE_SESSION.as_bytes(),
        ),
        "the console on [Network] port",
    );
    // And the listener the list names serves the route its entry names.
    assert_eq!(get(socket(network), "/get_grid_info").0, 200);

    // One line per listener, each naming its own routes.
    let log = fs::read_to_string(dir.path(LINES)).expect("the log");
    let listeners: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("listener on"))
        .collect();
    assert_eq!(listeners.len(), 2, "one line per listener: {log}");
    for (port, routes) in [
        (network, "routes: GridInfoService"),
        (console, "routes: console"),
    ] {
        let line = listeners
            .iter()
            .find(|line| line.contains(&format!("127.0.0.1:{port},")))
            .unwrap_or_else(|| panic!("no listener line names 127.0.0.1:{port}: {log}"));
        assert!(
            line.contains(routes),
            "the listener on {port} does not name {routes}: {log}"
        );
    }
}

/// A committed SQLite fixture, copied per store the way `login_mount.rs`
/// carries them: one file per service, no database service between the test
/// and the fixture.
fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite")
        .join(name)
}

/// The ini every test in this file writes, in the directory the test made.
const INI: &str = "OpenSim.Server.GridServer.ini";

/// How long one listener is waited for before the start is called a failure.
const LISTENER_WAIT: Duration = Duration::from_secs(60);

/// How many times a start is attempted before the child's own output is the
/// failure. A start fails when the child refuses its startup, and a port this
/// process has not handed to another of its tests can refuse only because a
/// process outside this one took it between the handout and the bind; a fresh
/// draw answers that, and five is enough that a runner holding a port for
/// minutes does not become five minutes of retries.
const START_ATTEMPTS: usize = 5;

/// The file the process's stdout goes to: its INFO lines, and so the one line
/// per listener that says the process bound a port. Every test gets it, because
/// the wait below reads those lines whichever stream the failure message reads.
const LINES: &str = "stdout";

/// Where a started process's output goes while it runs, and the file the
/// failure message reads it back from.
#[derive(Clone, Copy)]
enum Log {
    /// The process's stdout: the one line per listener the tests read, and so
    /// far as a start that failed got. Its stderr is discarded, so a refusal
    /// this stream reports is only the lines the process wrote before it went.
    Stdout,
    /// The process's stderr: the refusal a child that would not start writes,
    /// because the listener binds once every store has opened.
    Stderr,
}

impl Log {
    /// The file this stream is written to, inside the test's directory.
    fn file(self) -> &'static str {
        match self {
            Log::Stdout => LINES,
            Log::Stderr => "robust.stderr",
        }
    }
}

/// Write the ini `build` makes from a fresh set of ports, start the process on
/// it and wait until the process has said it opened every port.
///
/// `build` is called with the ports in the order the caller names them and
/// `count` is that order's length, so a retry draws a fresh set and rebuilds
/// the ini from it, and the text a test writes is the same on every attempt.
/// The ports come from [`free_port`], so no two tests of this binary are
/// handed the same number and the tests still run in parallel.
///
/// The wait is for the process's own account of a port and not for an answer.
/// A port that answers may belong to a process outside this one, and a wait on
/// the answer alone is how one test's request came to be answered 404 — the
/// pin's unknown-path answer — by a listener that was not its child's: the
/// child it started was still opening its stores, had named no port, and was
/// killed with its test before it could report the bind it could not have. The
/// line each listener writes names the port it bound, is written after the bind
/// and is flushed as it is written, so the wait reads those lines instead, and
/// a start that named no port is a refusal the next attempt answers with a
/// fresh set.
fn start_listeners(
    dir: &TempDir,
    log: Log,
    count: usize,
    build: impl Fn(&[u16]) -> String,
) -> Running {
    let mut refusal = String::new();
    for _ in 1..=START_ATTEMPTS {
        let ports: Vec<u16> = (0..count).map(|_| free_port()).collect();
        fs::write(dir.path(INI), build(&ports)).expect("the ini");
        // Both streams are captured whichever one the failure message reads:
        // the wait needs the process's own listener lines, which go to stdout,
        // and the refusal a child that would not start writes goes to stderr.
        // A stream whose refusal is not read discards it, as before.
        let lines = fs::File::create(dir.path(LINES)).expect("the listener lines");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ferroan-robust"));
        command.current_dir(&dir.0).env_remove("LOGDIR");
        command.stdout(Stdio::from(lines));
        match log {
            Log::Stdout => {
                command.stderr(Stdio::null());
            }
            Log::Stderr => {
                let output = fs::File::create(dir.path(log.file())).expect("the log file");
                command.stderr(Stdio::from(output));
            }
        };
        let child = command.spawn().expect("the process");
        let mut running = Running { child, ports };
        match wait_for_listeners(dir, &mut running, log) {
            Ok(()) => return running,
            Err(text) => {
                // The child refused a listener and is on its way out. Kill it
                // before the next attempt writes over the output it is read
                // from, then draw a fresh set and start again.
                drop(running);
                refusal = text;
            }
        }
    }
    panic!("{refusal}");
}

/// Wait for the process to say it opened every port it was started on, and for
/// the child to still be running when the last one does.
///
/// The error is what a start gives up on: the child's exit and the output it
/// wrote before it went, which is the refusal a child that could not bind a
/// listener leaves behind.
fn wait_for_listeners(dir: &TempDir, running: &mut Running, log: Log) -> Result<(), String> {
    for index in 0..running.ports.len() {
        let port = running.ports[index];
        let deadline = Instant::now() + LISTENER_WAIT;
        loop {
            let status = running
                .child
                .try_wait()
                .map_err(|error| format!("the process could not be waited on: {error}"))?;
            if let Some(status) = status {
                return Err(exited(
                    dir,
                    log,
                    status,
                    &format!("opening the listener on {port}"),
                ));
            }
            if opened(dir, port) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the process never opened the port {port}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    // Every port is named by the process's own line for it, and the child has
    // to still be running: it binds every listener before it serves any, so a
    // listener it could not bind is on its way out, and a port answering may be
    // another process's rather than its.
    match running.child.try_wait() {
        Ok(Some(status)) => Err(exited(
            dir,
            log,
            status,
            "keeping the listeners it had opened",
        )),
        Ok(None) => Ok(()),
        Err(error) => Err(format!("the process could not be waited on: {error}")),
    }
}

/// Whether the process has written the line saying it bound this port.
///
/// The line names the address and the port, is written after the bind, and is
/// flushed as it is written, so it is the process's own account of a port it
/// holds. A port that answers is not: any process outside this one can hold it,
/// and the process that could not bind writes a refusal and ends rather than
/// naming a port.
fn opened(dir: &TempDir, port: u16) -> bool {
    let Ok(lines) = fs::read_to_string(dir.path(LINES)) else {
        return false;
    };
    let named = format!("{},", socket(port));
    lines
        .lines()
        .any(|line| line.contains("listener on") && line.contains(&named))
}

/// A child that is no longer running: its exit and the output it wrote before
/// it went, read back from the file its stream was pointed at.
fn exited(dir: &TempDir, log: Log, status: ExitStatus, what: &str) -> String {
    let output = fs::read_to_string(dir.path(log.file())).unwrap_or_default();
    format!("the process exited before {what} ({status}): {output}")
}

/// The account handler's fixed reply to a body without a `METHOD`, which the
/// route gives only with the account service behind it. The bytes are the pin's
/// own literal, `ResultFailureBytes` in `UserAccountServerPostHandler.cs` 397,
/// which `FailureResult()` returns and the no-`METHOD` arm answers with; this
/// build ports them at `FAILURE` in `account/http.rs`. Nothing captures the
/// document to compare them against: the account oracle runs the pinned service
/// in process and binds no port, and the one method that writes through the two
/// plugins, `createuser`, answers the account document with a wall-clock
/// `Created` field.
const ACCOUNT_FAILURE: &[u8] =
    b"<?xml version =\"1.0\"?><ServerResponse><result>Failure</result></ServerResponse>";

/// The row's other half for the account plugins: a list that names only the
/// account connector still opens the two stores `[UserAccountService]` names
/// as plugins, because the pin loads those plugins from the section's own keys
/// whatever the list names (`UserAccountService.cs` 76-82).
///
/// What witnesses the two opens is the process reaching a listen, and not the
/// reply below. `[UserAccountService]` names both plugin keys and an ini that
/// names a key with no handle for it refuses the startup, so a gate that asked
/// the list where the pin asks the section exited with "[UserAccountService]
/// InventoryService is set and this process was handed no handle for it" and
/// `start_and_wait` failed on the child's exit before any port bound. The
/// account answer and the two unknown-path answers are route placement and no
/// more: a body without a `METHOD` reaches the dispatcher's fall-through and
/// answers the fixed document without touching either plugin, and no account
/// method's reply is built from those two stores. The provisioning they do is
/// witnessed against the pin's recording at the service level by
/// `crates/ferroan-services/tests/useraccount_service.rs`, which replays the
/// twelve cases `tools/useraccount-oracle` records of the pin's own service over
/// the pin's own two.
#[test]
fn the_account_plugins_open_the_stores_when_the_list_leaves_the_connectors_out() {
    let dir = TempDir::new("account-plugins");
    for store in ["UserAccount.db", "Avatar.db", "XInventoryStore.db"] {
        fs::copy(fixture(store), dir.path(store)).expect("the fixture copy");
    }
    let running = start_listeners(&dir, Log::Stderr, 1, |ports| {
        let port = ports[0];
        format!(
            "[Network]\nport = {port}\nbind_ip_address = \"127.0.0.1\"\n\n\
             [UserAccountService]\n\
             LocalServiceModule = OpenSim.Services.UserAccountService.dll:UserAccountService\n\
             InventoryService = OpenSim.Services.InventoryService.dll:XInventoryService\n\
             AvatarService = OpenSim.Services.AvatarService.dll:AvatarService\n\
             StorageProvider = OpenSim.Data.SQLite.dll\n\
             ConnectionString = \"Data Source={account};Version=3;\"\n\n\
             [AvatarService]\n\
             LocalServiceModule = OpenSim.Services.AvatarService.dll:AvatarService\n\
             StorageProvider = OpenSim.Data.SQLite.dll\n\
             ConnectionString = \"Data Source={avatar};Version=3;\"\n\n\
             [InventoryService]\n\
             LocalServiceModule = OpenSim.Services.InventoryService.dll:XInventoryService\n\
             StorageProvider = OpenSim.Data.SQLite.dll\n\
             ConnectionString = \"Data Source={inventory};Version=3;\"\n\n\
             [ServiceList]\n\
             UserAccountServiceConnector = {port}/OpenSim.Server.Handlers.dll:UserAccountServiceConnector\n",
            account = dir.path("UserAccount.db").display(),
            avatar = dir.path("Avatar.db").display(),
            inventory = dir.path("XInventoryStore.db").display(),
        )
    });
    let addr = running.addr(0);

    let (status, content_type, body) = request(addr, "POST", "/accounts", b"");
    assert_eq!(status, 200, "the account route on its own listener");
    assert_eq!(content_type, "application/xml", "the account content type");
    assert_eq!(body, ACCOUNT_FAILURE, "the account reply");

    // The avatar and inventory stores opened for the plugins and serve no
    // route: the connectors the list leaves out own no path on this listener.
    assert_unknown_on_the_wire(
        &request(addr, "POST", "/avatar", b""),
        "the avatar route on the account listener",
    );
    assert_unknown_on_the_wire(
        &request(addr, "POST", "/xinventory", b""),
        "the inventory route on the account listener",
    );

    drop(running);
}

/// The row's other half for the appearance read: a list that names only the
/// appearance connector still opens the avatar and asset stores, because the
/// pin's appearance constructor resolves its modules from the sections whatever
/// the list names (`AppearanceService.cs` 70-76 and 91-99). The bake read
/// answers on the port its entry names — the empty avatar store misses, and the
/// handler's own miss is the empty body with the simple-stream charset, not the
/// page an unmounted path gets — and the two connectors the list leaves out
/// mount no route.
#[test]
fn the_appearance_read_opens_its_stores_when_the_list_leaves_the_connectors_out() {
    let dir = TempDir::new("appearance-read");
    for store in ["Avatar.db", "AssetStore.db"] {
        fs::copy(fixture(store), dir.path(store)).expect("the fixture copy");
    }
    let running = start_listeners(&dir, Log::Stderr, 1, |ports| {
        let port = ports[0];
        format!(
            "[Network]\nport = {port}\nbind_ip_address = \"127.0.0.1\"\n\n\
             [AppearanceService]\n\
             LocalServiceModule = OpenSim.Services.AvatarService.dll:AppearanceService\n\n\
             [AvatarService]\n\
             LocalServiceModule = OpenSim.Services.AvatarService.dll:AvatarService\n\
             StorageProvider = OpenSim.Data.SQLite.dll\n\
             ConnectionString = \"Data Source={avatar};Version=3;\"\n\n\
             [AssetService]\n\
             LocalServiceModule = OpenSim.Services.AssetService.dll:AssetService\n\
             StorageProvider = OpenSim.Data.SQLite.dll\n\
             ConnectionString = \"Data Source={assets};Version=3;\"\n\n\
             [ServiceList]\n\
             AppearanceServiceConnector = {port}/OpenSim.Server.Handlers.dll:AppearanceServerConnector\n",
            avatar = dir.path("Avatar.db").display(),
            assets = dir.path("AssetStore.db").display(),
        )
    });
    let addr = running.addr(0);

    let (status, content_type, body) = get(
        addr,
        "/texture/a7d2ff2e-dc32-44d8-aa61-3d22070a4964/head/b7d2ff2e-dc32-44d8-aa61-3d22070a4964",
    );
    assert_eq!(status, 404, "the bake read's miss");
    assert_eq!(
        content_type, "text/html;charset=UTF-8",
        "the miss content type"
    );
    assert!(body.is_empty(), "the miss body is empty");

    // The avatar and asset stores opened for the appearance read and serve no
    // route of their own: the connectors the list leaves out own no path.
    assert_unknown_on_the_wire(
        &request(addr, "POST", "/avatar", b""),
        "the avatar route on the appearance listener",
    );
    assert_unknown_on_the_wire(
        &get(addr, "/assets/b7d2ff2e-dc32-44d8-aa61-3d22070a4964/data"),
        "the asset route on the appearance listener",
    );

    drop(running);
}

/// The wait is for the process's own line and not for an answer, witnessed on a
/// port a process outside this one holds.
///
/// The kernel completes a connection to a listener that never accepts, so a
/// poll on the port alone is satisfied by a bare listener however little it
/// serves, and that is what let a request go to a listener that was not the
/// child's. The child started here cannot bind the port, so it writes its
/// refusal and ends; the wait has to report that rather than take the foreign
/// answer for the child's start. The port is bound by the test and not drawn
/// from the handout, because holding one is what a process outside this binary
/// does.
///
/// What this does not witness is the ini: the child could refuse a start for a
/// reason of its own and this would still pass. The ini is the shape the
/// console test writes, and every other test in this file starts the process on
/// one, so a refusal here that was not the bind would redden with them.
#[test]
fn a_port_a_process_outside_this_one_holds_is_a_refusal_and_not_a_start() {
    let dir = TempDir::new("foreign-listener");
    let held = std::net::TcpListener::bind("127.0.0.1:0").expect("the foreign listener");
    let port = held.local_addr().expect("its port").port();
    let ini = format!(
        "[Network]\nport = {port}\nbind_ip_address = \"127.0.0.1\"\n\n\
         [GridInfoService]\nlogin = http://127.0.0.1:{port}/\n\
         gridname = Ferroan Test Grid\ngridnick = ferroan\n\n\
         [ServiceList]\n\
         GridInfoConnector = {port}/OpenSim.Server.Handlers.dll:GridInfoServerInConnector\n"
    );
    fs::write(dir.path(INI), ini).expect("the ini");
    let lines = fs::File::create(dir.path(LINES)).expect("the listener lines");
    let output = fs::File::create(dir.path(Log::Stderr.file())).expect("the log file");
    let mut command = Command::new(env!("CARGO_BIN_EXE_ferroan-robust"));
    command.current_dir(&dir.0).env_remove("LOGDIR");
    command
        .stdout(Stdio::from(lines))
        .stderr(Stdio::from(output));
    let child = command.spawn().expect("the process");
    let mut running = Running {
        child,
        ports: vec![port],
    };
    let error = wait_for_listeners(&dir, &mut running, Log::Stderr)
        .expect_err("a port a foreign process answers is not this child's start");
    assert!(
        error.contains("exited before"),
        "the refusal names the child's exit: {error}"
    );
    let written = fs::read_to_string(dir.path(LINES)).expect("the listener lines");
    assert!(
        !written.contains(&format!("listener on 127.0.0.1:{port},")),
        "the child named no listener it opened on the held port: {written}"
    );
}

fn socket(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}
