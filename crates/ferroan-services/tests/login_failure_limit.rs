// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q832's wrong-password limit over a real socket, one test per way in.
//!
//! `LLLoginServiceInConnector.cs` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` makes three registrations
//! (103–114): `AddXmlRPCHandler("login_to_simulator", HandleXMLRPCLogin,
//! false)` and `AddXmlRPCHandler("set_login_level",
//! HandleXMLRPCSetLoginLevel, false)` at 111–112 and
//! `SetDefaultLLSDHandler(HandleLLSDLogin)` at 113. Those three are every way
//! the public port checks a password, and each gets a test below. They run
//! over a `TcpListener` and not through `oneshot`, because the three things
//! Q832's address rule turns on are exactly what `oneshot` leaves out: the
//! connect-info layer that supplies the connection's own address, the
//! content-type switch in [`ferroan_services::root`] that picks the mode, and
//! the `X-Forwarded-For` read in `LLLoginHandlers` that `HasProxy` then
//! chooses between.
//!
//! The store answers one account and one authentication. Everything past the
//! password — the grid record, the presence, the inventory, the launch — is
//! the pin's continuation and none of it is what Q832 changes, so the other
//! seventeen store methods answer the pin's exception and the tests read the
//! call count beside the reply. The count is the witness requirement 3 asks
//! for: a paused request is answered **before the password is checked**, so
//! the count must not have moved.
//!
//! The gate itself — the defaults, the expiry on a clock the tests move, the
//! eviction a flood cannot cheaply defeat, the /64, the switch — is in
//! `crates/ferroan-services/src/login/failure_limit.rs`'s unit tests, which
//! can move the clock and so can witness the pause ending. This file is about
//! the wiring, and
//! [D-Q832](../../../docs/decisions/D-Q832-login-failure-limit.md) records
//! the difference from the pin, which reads the four DoS keys and leaves the
//! protector commented out.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use ferroan_config::Config;
use ferroan_services::avatar::AvatarAppearance;
use ferroan_services::friends::FriendInfo;
use ferroan_services::inventory::{FolderBase, ItemBase};
use ferroan_services::login::{
    AccountRow, AuthToken, Failure, GodKillOutcome, GodKillSender, GridUserInfoRow, LLLoginService,
    LaunchError, LaunchMethod, LaunchReply, LaunchSender, LoginFuture, LoginHttp, LoginStores,
    RegionRow, Session,
};
use uuid::Uuid;

/// The account the store answers, from `fixtures/login/request.xml`.
const FIRST: &str = "Fixture";
const LAST: &str = "Resident";
/// A name the store answers no row for, which the admission refuses at the
/// null account before it ever reads a password.
const GHOST_FIRST: &str = "Nobody";

/// The pin's own wrong-password text (`LLLoginResponse.cs` 62–64).
const WRONG: &str = "Could not authenticate your avatar. Please check your username and password, and check the grid if problems persist.";

/// Q832's pause text at the 300 000 ms the config below sets. The minute count
/// is spelled out here and not derived, so a change to the production text
/// fails the test instead of following it.
const PAUSE: &str = "Too many incorrect password attempts from this address. Please wait about 5 minutes and try again.";

/// A forwarded-for address, from TEST-NET-2 so no test packet carries a real
/// one (AGENTS.md §4).
const FORWARDED: &str = "198.51.100.7";
/// A second one, which a `HasProxy` mount must count apart from the first.
const FORWARDED_OTHER: &str = "198.51.100.8";

// The store.

/// The two reads the wrong-password path reaches and the seventeen
/// continuations behind it.
struct Stores {
    /// The name `GetUserAccount` answers a row for; every other name is the
    /// pin's null account, which the admission refuses with the same
    /// `UserProblem` text a wrong password gets (442–448 against 489–495). An
    /// invented name therefore costs the gate nothing and is not counted,
    /// which is requirement 2's "only wrong passwords" read off the wire.
    name: String,
    /// How many times `Authenticate` was asked.
    authenticated: AtomicUsize,
}

impl Stores {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            authenticated: AtomicUsize::new(0),
        }
    }

    fn authenticated(&self) -> usize {
        self.authenticated.load(Ordering::SeqCst)
    }
}

/// Every method past the two the path reaches answers the pin's exception, so
/// a request that got further than it answers the internal error and the call
/// count says which one it reached. No method panics: a `panic!` in a store
/// would surface as a 500 with no witness.
impl LoginStores for Stores {
    fn user_account(
        &self,
        _scope: Uuid,
        first: &str,
        last: &str,
    ) -> LoginFuture<'_, Result<Option<AccountRow>, Failure>> {
        let account = (first == self.name && last == LAST).then(|| AccountRow {
            principal_id: Uuid::parse_str("11111111-2222-3333-4444-555555555555").expect("the id"),
            scope_id: Uuid::nil(),
            // 200 or above, which is the level `SetLevel`'s own guard at 328
            // asks for; the admission's minimum is the section's and defaults
            // to 0.
            user_level: 200,
            first_name: FIRST.to_string(),
            last_name: LAST.to_string(),
            service_urls: Some(Vec::new()),
        });
        Box::pin(std::future::ready(Ok(account)))
    }

    /// The empty token is the pin's wrong password: 489–495's
    /// `string.IsNullOrWhiteSpace(token) || !UUID.TryParse(token, out _)`
    /// takes the empty string to the same refusal an unparsable one does.
    fn authenticate(
        &self,
        _principal: Uuid,
        _passwd: &str,
        _lifetime: i32,
    ) -> LoginFuture<'_, Result<AuthToken, Failure>> {
        self.authenticated.fetch_add(1, Ordering::SeqCst);
        Box::pin(std::future::ready(Ok(AuthToken {
            token: String::new(),
            real_id: Uuid::nil(),
        })))
    }

    fn grid_user_info(
        &self,
        _principal: &str,
    ) -> LoginFuture<'_, Result<Option<GridUserInfoRow>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn logged_out(
        &self,
        _principal: &str,
        _scope: Uuid,
        _region: Uuid,
        _position: &str,
        _look: &str,
    ) -> LoginFuture<'_, Result<bool, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn region_by_uuid(
        &self,
        _scope: Uuid,
        _region: Uuid,
    ) -> LoginFuture<'_, Result<Option<RegionRow>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    /// Q832's paths answer a wrong password and are refused at the gate long
    /// before the destination decision, so this read never runs; it answers the
    /// pin's null as the one read on the seam that is not a store read.
    fn region_endpoint(&self, _: &RegionRow) -> LoginFuture<'_, Option<SocketAddr>> {
        Box::pin(std::future::ready(None))
    }

    fn presence_agents(
        &self,
        _users: &[String],
    ) -> LoginFuture<'_, Result<Option<Vec<Session>>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn presence_logout(&self, _session: Uuid) -> LoginFuture<'_, Result<bool, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn inventory_configured(&self) -> bool {
        false
    }

    fn inventory_skeleton(
        &self,
        _principal: Uuid,
    ) -> LoginFuture<'_, Result<Option<Vec<FolderBase>>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn presence_login_agent(
        &self,
        _principal: &str,
        _session: Uuid,
        _secure_session: Uuid,
    ) -> LoginFuture<'_, Result<bool, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn region_by_name(
        &self,
        _scope: Uuid,
        _name: &str,
    ) -> LoginFuture<'_, Result<Option<RegionRow>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn default_regions(
        &self,
        _scope: Uuid,
    ) -> LoginFuture<'_, Result<Option<Vec<RegionRow>>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn fallback_regions(
        &self,
        _scope: Uuid,
        _x: i32,
        _y: i32,
    ) -> LoginFuture<'_, Result<Option<Vec<RegionRow>>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn online_regions(
        &self,
        _scope: Uuid,
        _x: i32,
        _y: i32,
        _max_count: i32,
    ) -> LoginFuture<'_, Result<Option<Vec<RegionRow>>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn avatar_appearance(
        &self,
        _principal: Uuid,
    ) -> LoginFuture<'_, Result<Option<AvatarAppearance>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn store_user_account(
        &self,
        _account: &AccountRow,
        _service_urls: &[(String, String)],
    ) -> LoginFuture<'_, Result<bool, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn grid_user_logged_in(
        &self,
        _principal: &str,
    ) -> LoginFuture<'_, Result<GridUserInfoRow, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn friends(
        &self,
        _principal: Uuid,
    ) -> LoginFuture<'_, Result<Option<Vec<FriendInfo>>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }

    fn active_gestures(
        &self,
        _principal: Uuid,
    ) -> LoginFuture<'_, Result<Option<Vec<ItemBase>>, Failure>> {
        Box::pin(std::future::ready(Err(Failure)))
    }
}

/// The god-kill sender. Nothing on either path posts one — the god-kill is
/// the continuation's, at 1173–1226 — and this answers rather than panics so
/// a send that happened would show up as the internal error.
struct Quiet;

impl GodKillSender for Quiet {
    fn send<'a>(&'a self, _url: &'a str, _body: &'a [u8]) -> LoginFuture<'a, GodKillOutcome> {
        Box::pin(std::future::ready(GodKillOutcome::NoAnswer))
    }
}

/// The launch sender, for the same reason.
struct QuietLaunch;

impl LaunchSender for QuietLaunch {
    fn send<'a>(
        &self,
        _method: LaunchMethod,
        _url: &'a str,
        _body: &'a [u8],
        _gzip: bool,
        _keepalive: bool,
    ) -> LoginFuture<'a, Result<LaunchReply, LaunchError>> {
        Box::pin(std::future::ready(Err(LaunchError::Transport)))
    }
}

// The socket.

/// The login router on a real listener, served the way `ferroan-robust`
/// serves it: connect-info from the kernel, so the peer address the handlers
/// read is the connection's own.
struct Serving {
    addr: SocketAddr,
    client: reqwest::Client,
    server: Option<tokio::task::JoinHandle<()>>,
    /// Held so the graceful shutdown below has something to close; dropping a
    /// oneshot sender closes its channel, which is all the future it awaits
    /// needs.
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Serving {
    async fn start(router: Router) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener");
        let addr = listener.local_addr().expect("the address");
        let (shutdown, stopped) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                let _ = stopped.await;
            })
            .await
            .expect("the server");
        });
        Self {
            addr,
            client: reqwest::Client::new(),
            server: Some(server),
            shutdown: Some(shutdown),
        }
    }

    /// One POST of `body` at the root, which is the one path
    /// `LLLoginServiceInConnector` registers on.
    async fn post(&self, content_type: &str, extra: &[(&str, &str)], body: &[u8]) -> Answer {
        let mut request = self
            .client
            .post(format!("http://{}/", self.addr))
            .header("content-type", content_type);
        for (name, value) in extra {
            request = request.header(*name, *value);
        }
        let response = request.body(body.to_vec()).send().await.expect("the reply");
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_string();
        let body = response.text().await.expect("the body");
        Answer {
            status,
            content_type,
            body,
        }
    }

    /// Close the listener and wait for the server task, so a test that ends
    /// cleanly leaves nothing behind. A test that panicked never reaches it;
    /// `Drop` closes the channel either way and the runtime cancels the task.
    async fn stop(&mut self) {
        drop(self.shutdown.take());
        if let Some(server) = self.server.take() {
            let _ = server.await;
        }
    }
}

/// One reply, as the three things the tests read off it.
struct Answer {
    status: u16,
    content_type: String,
    body: String,
}

impl Drop for Serving {
    fn drop(&mut self) {
        // The graceful shutdown the pin's own listener does not need: the
        // runtime ends with the test and cancels the task either way, and this
        // only stops it holding the port until then.
        drop(self.shutdown.take());
    }
}

// The config, the service and the mount.

/// The section Q832's four keys are read from, with the limit at one so two
/// requests witness a whole cycle and the test waits for neither a window nor
/// a pause to expire. The window and the pause are the defaults the
/// maintainer's proposal set, spelled out so the pause text's minute count is
/// the one the assertion names.
fn config(allow_set_level: bool) -> Config {
    let mut config = Config::default();
    config.set(
        "LoginService",
        "UserAccountService",
        "OpenSim.Services.UserAccountService.dll:UserAccountService",
    );
    config.set(
        "LoginService",
        "AuthenticationService",
        "PasswordAuthenticationService.dll:PasswordAuthenticationService",
    );
    config.set(
        "LoginService",
        "AllowRemoteSetLoginLevel",
        &allow_set_level.to_string(),
    );
    config.set("LoginService", "LoginFailureLimit", "1");
    config.set("LoginService", "LoginFailureWindowMS", "600000");
    config.set("LoginService", "LoginFailurePauseMS", "300000");
    config
}

/// One native login service over the minimal store, mounted through
/// [`LoginHttp`] on a real socket. The service is the pin's
/// `LLLoginService`, not a stand-in: the gate is built inside it from
/// `Startup::failure_limit`, which is the read the operator's file feeds.
async fn bench(proxy: bool, allow_set_level: bool) -> (Serving, Arc<Stores>) {
    let startup = ferroan_services::login::startup::reads(&config(allow_set_level))
        .expect("the section reads");
    let stores = Arc::new(Stores::new(FIRST));
    let service = LLLoginService::new(
        startup,
        Arc::clone(&stores) as Arc<dyn LoginStores>,
        Arc::new(Quiet) as Arc<dyn GodKillSender>,
        Arc::new(QuietLaunch) as Arc<dyn LaunchSender>,
        None,
    );
    let router = LoginHttp::new(Arc::new(service), proxy).into_router();
    (Serving::start(router).await, stores)
}

/// The XML-RPC body the bot sends, in the shape
/// `fixtures/login/request.xml` carries, with the members a test names.
fn xml_rpc(method: &str, members: &[(&str, &str)]) -> Vec<u8> {
    let mut body = format!(
        "<?xml version=\"1.0\"?><methodCall><methodName>{method}</methodName>\
         <params><param><value><struct>"
    );
    for (name, value) in members {
        body.push_str(&format!(
            "<member><name>{name}</name><value><string>{value}</string></value></member>"
        ));
    }
    body.push_str("</struct></value></param></params></methodCall>");
    body.into_bytes()
}

/// The LLSD body, in the shape `fixtures/login/request-llsd.xml` carries.
fn llsd(members: &[(&str, &str)]) -> Vec<u8> {
    let mut body = String::from("<llsd><map>");
    for (name, value) in members {
        body.push_str(&format!("<key>{name}</key><string>{value}</string>"));
    }
    body.push_str("</map></llsd>");
    body.into_bytes()
}

/// The credentials a login request carries, as the recording's request does.
fn credentials(passwd: &'static str) -> Vec<(&'static str, &'static str)> {
    vec![
        ("first", FIRST),
        ("last", LAST),
        ("passwd", passwd),
        ("start", "last"),
        ("channel", "Ferroan Bot"),
        ("version", "Ferroan Bot 0.1.0"),
        ("mac", "0f5a39cc9a19df5fbd6964023ad37534"),
        ("id0", "48c037d88d22c5ee0d6dc1eb95091145"),
    ]
}

/// Two replies compared as shapes: the message replaced by a marker, so what
/// is left is the failed login's own structure. Requirement 3's two claims —
/// the answer is "in the normal shape of a failed login" and "must not show
/// whether the account exists" — are claims about the shape, and the message
/// is the only member the pause changes.
fn shape(body: &str) -> String {
    body.replace(PAUSE, "<message>").replace(WRONG, "<message>")
}

// The tests.

/// The XML-RPC login, `login_to_simulator` (111): one wrong password is the
/// pin's own failed reply, the next is the pause and not another password
/// check, and an invented name from the same address is answered by the pin's
/// own null-account path with a reply byte-identical to the first — so the
/// gate has added nothing that tells one name from another.
#[tokio::test]
async fn the_xml_rpc_login_counts_a_wrong_password_and_answers_the_pause() {
    let (mut serving, stores) = bench(false, false).await;
    let header = [("x-forwarded-for", FORWARDED)];
    let login = || xml_rpc("login_to_simulator", &credentials("wrong"));

    let first = serving.post("text/xml", &header, &login()).await;
    assert_eq!(first.status, 200);
    assert!(
        first.body.contains(WRONG),
        "the pin's own reply: {}",
        first.body
    );
    assert!(!first.body.contains(PAUSE));
    assert_eq!(stores.authenticated(), 1);

    // The same address and the same name, one wrong password later.
    let second = serving.post("text/xml", &header, &login()).await;
    assert_eq!(second.status, 200);
    assert!(second.body.contains(PAUSE), "the pause: {}", second.body);
    assert!(!second.body.contains(WRONG));
    // Answered before the password was checked: the count did not move.
    assert_eq!(stores.authenticated(), 1);
    assert_eq!(shape(&first.body), shape(&second.body));

    // A name the store holds no row for. The pin answers it `UserProblem` at
    // 442–448 without reading a password, so the gate counts nothing and the
    // reply is the first one byte for byte.
    let ghost = [("first", GHOST_FIRST), ("last", LAST), ("passwd", "wrong")];
    let third = serving
        .post("text/xml", &header, &xml_rpc("login_to_simulator", &ghost))
        .await;
    assert_eq!(third.status, 200);
    assert_eq!(third.body, first.body);
    assert_eq!(stores.authenticated(), 1);

    serving.stop().await;
}

/// Requirement 5, over the wire and not only in the unit tests: the address
/// is the connection's own, and a forwarded one counts only when `HasProxy`
/// is true. The mount below reads the header for the first and ignores it for
/// the second, and the two answer differently on the same socket.
#[tokio::test]
async fn the_forwarded_address_counts_only_when_has_proxy_is_set() {
    // `HasProxy` on: each forwarded address is counted apart, so the second
    // one is a stranger and its first wrong password is answered as such.
    let (mut serving, stores) = bench(true, false).await;
    for address in [FORWARDED, FORWARDED_OTHER] {
        let header = [("x-forwarded-for", address)];
        let answer = serving
            .post(
                "text/xml",
                &header,
                &xml_rpc("login_to_simulator", &credentials("wrong")),
            )
            .await;
        assert!(
            answer.body.contains(WRONG),
            "{address} was a stranger: {}",
            answer.body
        );
    }
    assert_eq!(stores.authenticated(), 2);
    // Both addresses have now spent their one failure, so both are paused and
    // neither password is read again.
    for address in [FORWARDED, FORWARDED_OTHER] {
        let header = [("x-forwarded-for", address)];
        let answer = serving
            .post(
                "text/xml",
                &header,
                &xml_rpc("login_to_simulator", &credentials("wrong")),
            )
            .await;
        assert!(
            answer.body.contains(PAUSE),
            "{address} should be paused: {}",
            answer.body
        );
    }
    assert_eq!(stores.authenticated(), 2);
    serving.stop().await;

    // `HasProxy` off: the header is the pin's fourth param and the handler
    // reads it, but the classification address is the connection's own, so the
    // second request — a different forwarded address, the same socket — is the
    // same counter and is paused.
    let (mut serving, stores) = bench(false, false).await;
    for address in [FORWARDED, FORWARDED_OTHER] {
        let header = [("x-forwarded-for", address)];
        let answer = serving
            .post(
                "text/xml",
                &header,
                &xml_rpc("login_to_simulator", &credentials("wrong")),
            )
            .await;
        if address == FORWARDED {
            assert!(answer.body.contains(WRONG), "{}", answer.body);
        } else {
            assert!(
                answer.body.contains(PAUSE),
                "{address} shares the socket: {}",
                answer.body
            );
        }
    }
    assert_eq!(stores.authenticated(), 1);
    serving.stop().await;
}

/// The LLSD login, `SetDefaultLLSDHandler(HandleLLSDLogin)` (113). This is
/// the way in whose handler no header map is passed at all —
/// `handle_llsd_login(request, remote)` — so its address is always the
/// connection's own, whatever `HasProxy` says.
#[tokio::test]
async fn the_llsd_login_counts_a_wrong_password_and_answers_the_pause() {
    // `HasProxy` on, the mount that counts a forwarded address apart for the
    // XML-RPC branch above. This way in reads no header, so the two requests
    // below are one connection and one counter.
    let (mut serving, stores) = bench(true, false).await;
    let body = llsd(&credentials("wrong"));

    let first_header = [("x-forwarded-for", FORWARDED)];
    let first = serving
        .post("application/llsd+xml", &first_header, &body)
        .await;
    assert_eq!(first.status, 200);
    assert_eq!(first.content_type, "application/llsd+xml");
    assert!(
        first.body.contains(WRONG),
        "the pin's own reply: {}",
        first.body
    );
    assert_eq!(stores.authenticated(), 1);

    // A second forwarded address over the same connection. The XML-RPC branch
    // answers that stranger as a stranger on this same mount; here the
    // classification address is the connection's own, so this is the same
    // counter and the pause answers it before the password is read. A handler
    // that read the header would count this one apart and answer `WRONG`
    // again, which fails both assertions below.
    let second_header = [("x-forwarded-for", FORWARDED_OTHER)];
    let second = serving
        .post("application/llsd+xml", &second_header, &body)
        .await;
    assert_eq!(second.status, 200);
    assert!(second.body.contains(PAUSE), "the pause: {}", second.body);
    assert_eq!(stores.authenticated(), 1);
    assert_eq!(shape(&first.body), shape(&second.body));

    serving.stop().await;
}

/// `set_login_level` (112), the third way in and the one the pin's own
/// `AllowRemoteSetLoginLevel` guard sits in front of — on by default at the
/// pin, off in Ferroan's section, so the config below turns it on and the test
/// is about what stands behind it. Its address is the connection's own: the
/// handler passes `remote` and never reads the forwarded header, which the
/// two requests below carry two different values of and which must not move
/// the counter.
#[tokio::test]
async fn set_login_level_counts_a_wrong_password_and_reads_no_forwarded_header() {
    let (mut serving, stores) = bench(false, true).await;
    let members = [
        ("first", FIRST),
        ("last", LAST),
        ("passwd", "wrong"),
        ("level", "5"),
    ];

    for address in [FORWARDED, FORWARDED_OTHER] {
        let header = [("x-forwarded-for", address)];
        let answer = serving
            .post("text/xml", &header, &xml_rpc("set_login_level", &members))
            .await;
        assert_eq!(answer.status, 200);
        if address == FORWARDED {
            // The pin's own failure hash: `success` and nothing else
            // (185–189).
            assert!(answer.body.contains("false"), "{}", answer.body);
            assert!(!answer.body.contains(PAUSE), "{}", answer.body);
            assert!(
                !answer.body.contains("<name>message</name>"),
                "{}",
                answer.body
            );
        } else {
            // The same connection, a different header: the pause, in the pin's
            // `success` member beside a `message` the pin has no counterpart
            // for and which D-Q832 records.
            assert!(
                answer.body.contains(PAUSE),
                "{address} shares the socket: {}",
                answer.body
            );
        }
    }
    assert_eq!(stores.authenticated(), 1);

    serving.stop().await;
}
