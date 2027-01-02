// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q944: the region's outbound grid send, over real sockets, against services
//! that answer.
//!
//! `crates/ferroan-region/src/grid_send.rs` decides where a message to a person
//! in another region of the grid goes and what it puts on the wire; this file is
//! the half that drives that decision past a socket and counts what the services
//! answered with. A fixture cannot be it. `fixtures/instant-message` records the
//! pinned C#'s *decision* over cases it supplies, and its own README says the
//! `wire` and `route` kinds are a model of the pin precisely because the send
//! reaches `PresenceService` and `GridService` and a fixture cannot stand those
//! up; Q944 replaced the model with a transport, and a transport is only proved
//! by talking to something.
//!
//! So one process here holds one axum router on one loopback port with four
//! paths: `/presence`, `/grid` and `/accounts` are the Robust services the route
//! reads, and `/im/` is the region the grid says the recipient lives in. The
//! route is built from a [`GridSendSettings`] the way `startup.rs` builds it, and
//! every test reads the outcome three ways at once — what arrived at `/im/`,
//! parsed back as an XML-RPC call, what the services were asked and how often,
//! and what the route itself reports.
//!
//! # What the fakes are and are not
//!
//! The reply documents are built with [`ferroan_http::build_xml_response`], the
//! pin's own encoder, and their shape is the captured one: the presence document
//! below is the form `fixtures/http-status/presence-getagents-200.json`
//! recorded, and the grid document the `/grid` step of
//! `fixtures/grid/service.json`. What is *not* captured is the decision: which
//! region the agent is in, which server that region lives on, whether the
//! account service knows the recipient, and whether the send succeeds are this
//! file's to choose, one answer per call with the last repeated. That is the
//! point. The pin's behaviour under each of those is what
//! [`ferroan_region::grid_send`] ports, and the fixture records the pin answering
//! a case it invented.
//!
//! # What is not proved here
//!
//! The callback the route answers — `result(success)`, `HandleUndeliverableMessage`
//! 193-204 — cannot be built outside `ferroan-scene`, whose `OffRegionResult`
//! has a crate-private constructor and is made only by the frame's give
//! hand-off. Every message here therefore goes through [`GridSendRoute::send`],
//! which is Q847's empty-callback shape (`LSLSystemAPI.cs` 1710), and the
//! undeliverable *hook* stands in for the answer: the hook is the seam Q869's
//! offline store hangs off, and a store that took the message is what 196-199
//! answers `true` for. The end-to-end run — one region's script message reaching
//! another region's seated viewer — is in `tests/grid_instant_message.rs`.
//!
//! The pin is `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (REFERENCES.md). The
//! file this ports is `MessageTransferModule.cs` under
//! `Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/`; the hypergrid
//! selection is `HGMessageTransferModule.cs` beside it with
//! `HGInstantMessageService.cs`, and the locality read is
//! `UserManagementModule.cs` 1312-1335.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use ferroan_http::xmlrpc::{Call, ReplyBody, XmlValue, parse_call, serialize_reply};
use ferroan_http::{Field, FieldMap, build_xml_response, read_body};
use ferroan_region::grid_send::{
    GRID_SEND_ATTEMPTS, GRID_SEND_QUEUE, GRID_SEND_REMEMBERS, GRID_SEND_WORKERS, GridSendError,
    GridSendRoute, GridSendSettings, Undeliverable,
};
use ferroan_scene::instant_message::OutboundMessage;
use tokio::sync::Semaphore;
use uuid::Uuid;

const SENDER: Uuid = Uuid::from_u128(0x944_0001);
/// The recipient every case here sends to.
const AGENT: Uuid = Uuid::from_u128(0x944_0002);
/// This region, the one the message starts in.
const HERE: Uuid = Uuid::from_u128(0x944_0003);
/// The region the recipient is in on the first answer.
const THERE: Uuid = Uuid::from_u128(0x944_0004);
/// The region the recipient moves to, which is what the one retry is for.
const ELSEWHERE: Uuid = Uuid::from_u128(0x944_0005);
const SESSION: Uuid = Uuid::from_u128(0x944_0006);

const NAME: &str = "Rita Sender";
const TEXT: &str = "hello from the next region over";
const STAMP: u32 = 1_710_000_000;
/// `[Messaging] MessageKey`. A value this file invented; nothing here reads a
/// real key and no assertion below carries one.
const KEY: &str = "not-a-real-key";

/// How long a send is given to reach the socket.
const ARRIVAL: Duration = Duration::from_secs(30);
/// Long enough for a second call that was never going to happen to happen.
const QUIET: Duration = Duration::from_secs(1);

const XML_TYPE: HeaderName = HeaderName::from_static("content-type");
const XML_VALUE: HeaderValue = HeaderValue::from_static("application/xml");

/// The regions a recipient who never stops moving is found in, one per try.
///
/// A fresh uuid per call and not a queue of two: the route ends its loop when
/// the lookup answers the region it has just tried, so a case that wants the cap
/// to be the only thing that stops it has to keep naming a region the message has
/// not been sent to. The range stays clear of the consts above.
fn moving_region(index: u128) -> Uuid {
    Uuid::from_u128(0x944_2000 + index)
}

/// The thousand-odd recipients the remember bound is filled with, one per entry.
///
/// Distinct because the map is keyed by the recipient: a bound counted in agents
/// cannot be reached by sending to one agent a thousand times, and a case that
/// did would prove the cache and not the bound.
fn crowded_agent(index: usize) -> Uuid {
    Uuid::from_u128(0x944_1000 + index as u128)
}

/// One pop from a queue of answers, keeping the last one for every later call.
///
/// A test primes the answers it cares about in order and lets the run finish on
/// the last, which is what a service that keeps telling the same thing does.
fn take<T: Clone>(queue: &mut VecDeque<T>) -> Option<T> {
    if queue.len() <= 1 {
        queue.front().cloned()
    } else {
        queue.pop_front()
    }
}

/// The four services and the receiving region, on one loopback port.
struct Fake {
    /// `http://127.0.0.1:<port>` with no trailing slash: the presence and grid
    /// clients append `/presence` and `/grid` to what they are handed, and a
    /// trailing slash here would double it.
    base: String,
    /// The port's number, for the region row's own `serverHttpPort`.
    port: u16,
    /// Where the grid sends a message for a region it knows: this same port, and
    /// the trailing slash the pin's `GridRegion.ServerURI` setter would add.
    receive: String,
    presence_calls: Arc<AtomicUsize>,
    grid_calls: Arc<AtomicUsize>,
    account_calls: Arc<AtomicUsize>,
    /// Every form the presence service was posted, in order. The posted form is
    /// what says who was asked, so a case that asks twice names twice.
    asked: Arc<Mutex<Vec<String>>>,
    /// Every `grid_instant_message` body the receiving region took, in order.
    received: Arc<Mutex<Vec<Vec<u8>>>>,
    /// Where the agent is, one answer per call and the last repeated. `None` is
    /// a recipient the presence service does not know.
    where_is: Arc<Mutex<VecDeque<Option<Uuid>>>>,
    /// Which server a region lives on, one answer per call and the last
    /// repeated. `None` is a region the grid does not know.
    servers: Arc<Mutex<VecDeque<Option<String>>>>,
    /// Whether the account service knows the recipient, one answer per call and
    /// the last repeated. This is `IsLocalGridUser`'s row and not its answer:
    /// the route reads the row and inverts it.
    locals: Arc<Mutex<VecDeque<bool>>>,
    /// Whether the send succeeds, one answer per call and the last repeated. An
    /// empty queue answers `true`, the reply a region that took the message
    /// writes.
    answers: Arc<Mutex<VecDeque<bool>>>,
    /// Held shut while the queue test wants its workers blocked, and opened by
    /// adding permits to it.
    gate: Arc<Semaphore>,
}

impl Fake {
    /// Bind the port, serve the four paths and hand back the handle.
    async fn start(gate: Semaphore) -> Arc<Self> {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("an ephemeral loopback port");
        let address: SocketAddr = socket.local_addr().expect("the bound address");
        let fake = Arc::new(Self {
            base: format!("http://{address}"),
            port: address.port(),
            receive: format!("http://{address}/im/"),
            presence_calls: Arc::new(AtomicUsize::new(0)),
            grid_calls: Arc::new(AtomicUsize::new(0)),
            account_calls: Arc::new(AtomicUsize::new(0)),
            asked: Arc::new(Mutex::new(Vec::new())),
            received: Arc::new(Mutex::new(Vec::new())),
            where_is: Arc::new(Mutex::new(VecDeque::new())),
            servers: Arc::new(Mutex::new(VecDeque::new())),
            locals: Arc::new(Mutex::new(VecDeque::new())),
            answers: Arc::new(Mutex::new(VecDeque::new())),
            gate: Arc::new(gate),
        });
        let app = axum::Router::new()
            .route("/presence", post(presence))
            .route("/grid", post(grid))
            .route("/accounts", post(accounts))
            // Only the slashed form: `parse_region_server` appends the slash the
            // pin's setter would have added, so an unslashed registration would
            // never be reached and would answer 404 instead of failing loudly.
            .route("/im/", post(receiving_region))
            .with_state(Arc::clone(&fake));
        tokio::spawn(async move {
            axum::serve(socket, app).await.expect("the listener serves");
        });
        fake
    }

    /// The settings `startup.rs` builds, over this port.
    fn settings(&self, hypergrid: bool, message_key: &str) -> GridSendSettings {
        GridSendSettings {
            grid_server_uri: self.base.clone(),
            presence_server_uri: self.base.clone(),
            // Empty is no account service at all, which is what a region whose
            // `[UserAccountService] UserAccountServerURI` is unset carries. The
            // hypergrid cases point it here, because the locality read only
            // happens when there is something to read.
            user_account_server_uri: if hypergrid {
                self.base.clone()
            } else {
                String::new()
            },
            scope_id: Uuid::nil(),
            message_key: message_key.to_owned(),
            hypergrid,
        }
    }

    fn where_is(&self, regions: &[Uuid]) {
        *self.where_is.lock().expect("unpoisoned") =
            regions.iter().map(|region| Some(*region)).collect();
    }

    /// A recipient the presence service knows nothing about, which is its empty
    /// branch and not a transport failure.
    fn where_is_nobody(&self) {
        let mut nobody: VecDeque<Option<Uuid>> = VecDeque::new();
        nobody.push_back(None);
        *self.where_is.lock().expect("unpoisoned") = nobody;
    }

    fn servers(&self, uris: &[Option<String>]) {
        *self.servers.lock().expect("unpoisoned") = uris.to_vec().into();
    }

    fn locals(&self, known: &[bool]) {
        *self.locals.lock().expect("unpoisoned") = known.to_vec().into();
    }

    fn answers(&self, successes: &[bool]) {
        *self.answers.lock().expect("unpoisoned") = successes.to_vec().into();
    }

    fn presence_count(&self) -> usize {
        self.presence_calls.load(Ordering::SeqCst)
    }

    fn grid_count(&self) -> usize {
        self.grid_calls.load(Ordering::SeqCst)
    }

    fn account_count(&self) -> usize {
        self.account_calls.load(Ordering::SeqCst)
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("unpoisoned").clone()
    }

    fn call_count(&self) -> usize {
        self.received.lock().expect("unpoisoned").len()
    }

    /// The calls the receiving region took, parsed back as the pin's request.
    fn calls(&self) -> Vec<Call> {
        self.received
            .lock()
            .expect("unpoisoned")
            .iter()
            .map(|body| parse_call(body).expect("the body is a call"))
            .collect()
    }

    /// The call at `index`, waiting for it to arrive.
    async fn call_at(&self, index: usize) -> Call {
        arrives("a call at the receiving region", || {
            self.calls().get(index).cloned()
        })
        .await
    }
}

/// The presence document `fixtures/http-status/presence-getagents-200.json`
/// captured, with this case's ids in it: one `presence0` row of `type="List"`,
/// which is the form `PresenceServerPostHandler.cs` 237 writes and the only one
/// `get_agents` reads as a row.
fn presence_document(agent: Uuid, region: Option<Uuid>) -> FieldMap {
    let mut reply = FieldMap::new();
    match region {
        Some(region) => {
            let mut row = FieldMap::new();
            row.insert("UserID".to_owned(), Field::Str(agent.to_string()));
            row.insert("RegionID".to_owned(), Field::Str(region.to_string()));
            reply.insert("presence0".to_owned(), Field::Map(row));
        }
        // `PresenceServerPostHandler.cs` 197's empty branch, which is also what
        // a service with nothing to say answers.
        None => {
            reply.insert("result".to_owned(), Field::Str("null".to_owned()));
        }
    }
    reply
}

/// The `/grid` document `fixtures/grid/service.json`'s `/grid` step captured,
/// narrowed to the cells `parse_region_server` reads and pointed at this port's
/// `/im/`.
fn grid_document(uri: Option<&str>, port: u16) -> FieldMap {
    let mut reply = FieldMap::new();
    match uri {
        Some(uri) => {
            let mut row = FieldMap::new();
            row.insert("uuid".to_owned(), Field::Str(HERE.to_string()));
            row.insert("locX".to_owned(), Field::Str("8192".to_owned()));
            row.insert("locY".to_owned(), Field::Str("8192".to_owned()));
            row.insert("sizeX".to_owned(), Field::Str("256".to_owned()));
            row.insert("sizeY".to_owned(), Field::Str("256".to_owned()));
            row.insert("regionName".to_owned(), Field::Str("Ferroan".to_owned()));
            row.insert("access".to_owned(), Field::Str("13".to_owned()));
            row.insert("owner_uuid".to_owned(), Field::Str(SENDER.to_string()));
            row.insert("serverIP".to_owned(), Field::Str("127.0.0.1".to_owned()));
            row.insert("serverHttpPort".to_owned(), Field::Str(port.to_string()));
            row.insert("serverURI".to_owned(), Field::Str(uri.to_owned()));
            reply.insert("result".to_owned(), Field::Map(row));
        }
        None => {
            reply.insert("result".to_owned(), Field::Str("null".to_owned()));
        }
    }
    reply
}

/// `UserManagementModule.cs` 1326's account row: a resident the account service
/// knows, whose names the route drops because 1326 tests the account and not its
/// contents.
fn account_document(known: bool) -> FieldMap {
    let mut reply = FieldMap::new();
    if known {
        let mut row = FieldMap::new();
        row.insert("FirstName".to_owned(), Field::Str("Ann".to_owned()));
        row.insert("LastName".to_owned(), Field::Str("Smith".to_owned()));
        reply.insert("result".to_owned(), Field::Map(row));
    } else {
        // `get_account`'s miss: a `result` that is not a map. The pin's own
        // empty branch writes the string `null` here.
        reply.insert("result".to_owned(), Field::Str("null".to_owned()));
    }
    reply
}

fn document(fields: &FieldMap) -> Response {
    let xml = build_xml_response(fields).expect("the reply builds");
    (StatusCode::OK, [(XML_TYPE, XML_VALUE)], xml).into_response()
}

async fn posted(body: Body) -> String {
    let bytes = read_body(body, ferroan_http::MAX_XML_CHARS)
        .await
        .expect("the posted body is within the cap");
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The recipient the presence service was asked for, out of the posted form.
///
/// Read rather than assumed: a case that asks for two agents must see two rows,
/// and a fake that answered one fixed agent would hide the difference.
fn asked_agent(form: &str) -> Uuid {
    form.split("uuids[]=")
        .nth(1)
        .and_then(|rest| Uuid::parse_str(rest.split('&').next().unwrap_or_default()).ok())
        .unwrap_or(Uuid::nil())
}

async fn presence(State(fake): State<Arc<Fake>>, body: Body) -> Response {
    let form = posted(body).await;
    fake.presence_calls.fetch_add(1, Ordering::SeqCst);
    fake.asked.lock().expect("unpoisoned").push(form.clone());
    // Held, not dropped at once: the permit is what keeps the handler — and so
    // the send — parked until the test opens the gate.
    let _permit = fake.gate.acquire().await.expect("the gate opens");
    let region: Option<Uuid> = take(&mut fake.where_is.lock().expect("unpoisoned")).unwrap_or(None);
    document(&presence_document(asked_agent(&form), region))
}

async fn grid(State(fake): State<Arc<Fake>>, body: Body) -> Response {
    posted(body).await;
    fake.grid_calls.fetch_add(1, Ordering::SeqCst);
    let uri: Option<String> = take(&mut fake.servers.lock().expect("unpoisoned")).unwrap_or(None);
    document(&grid_document(uri.as_deref(), fake.port))
}

async fn accounts(State(fake): State<Arc<Fake>>, body: Body) -> Response {
    posted(body).await;
    fake.account_calls.fetch_add(1, Ordering::SeqCst);
    let known = take(&mut fake.locals.lock().expect("unpoisoned")).unwrap_or(true);
    document(&account_document(known))
}

/// The region the grid pointed the message at: `doIMSending` 610-647's other
/// end. The body is kept whole so a test can parse it back, and the answer is
/// the one 620-635 tests.
async fn receiving_region(State(fake): State<Arc<Fake>>, body: Body) -> Response {
    let bytes = read_body(body, ferroan_http::MAX_XML_CHARS)
        .await
        .expect("the posted body is within the cap");
    fake.received
        .lock()
        .expect("unpoisoned")
        .push(bytes.to_vec());
    let success = take(&mut fake.answers.lock().expect("unpoisoned")).unwrap_or(true);
    let reply = serialize_reply(&ReplyBody::Param(XmlValue::struct_of(vec![(
        "success".to_owned(),
        XmlValue::Text(if success { "TRUE" } else { "FALSE" }.to_owned()),
    )])));
    (
        StatusCode::OK,
        [(XML_TYPE, HeaderValue::from_static("text/xml"))],
        reply,
    )
        .into_response()
}

fn message(to: Uuid) -> OutboundMessage {
    OutboundMessage {
        from_agent_id: SENDER,
        from_agent_name: NAME.to_owned(),
        to_agent_id: to,
        dialog: 19,
        from_group: false,
        message: TEXT.to_owned(),
        im_session_id: SESSION,
        offline: 0,
        position: [96.0, 96.0, 20.0],
        binary_bucket: Vec::new(),
        parent_estate_id: 1,
        region_id: HERE,
        timestamp: STAMP,
    }
}

/// One member of the call's parameter, as text.
fn member(call: &Call, name: &str) -> String {
    let value = call
        .params
        .first()
        .and_then(|param| param.member(name))
        .unwrap_or_else(|| panic!("the call carries no {name}"));
    match value {
        XmlValue::Text(text) => text.clone(),
        other => panic!("{name} is not a string member: {other:?}"),
    }
}

/// Wait for `probe` to answer something, up to [`ARRIVAL`].
async fn arrives<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + ARRIVAL;
    while Instant::now() < deadline {
        if let Some(value) = probe() {
            return value;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("{what} did not arrive within {ARRIVAL:?}");
}

/// Let the route have [`QUIET`] to do nothing more, then take the reading.
///
/// A count that was going to stay put stays put through this, and a second call
/// that was never going to happen has a full second to happen in.
async fn after<T>(reading: impl FnOnce() -> T) -> T {
    tokio::time::sleep(QUIET).await;
    reading()
}

/// A loopback port nothing listens on: bound to read an ephemeral one and
/// released again, then checked to be refused before the caller uses it, so a
/// port another process took in between cannot turn the case into a connection
/// that opens. The same shape `tests/script_outbound_door.rs` uses, and the
/// connect is refused at once rather than waiting out a deadline.
fn closed_port() -> u16 {
    for _ in 0..16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("binds a loopback port");
        let port = listener.local_addr().expect("reads its own port").port();
        drop(listener);
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            return port;
        }
    }
    panic!("every ephemeral loopback port this host offered was listening");
}

/// The undeliverable hook, and what Q869's offline store would keep.
///
/// The message it keeps is the [`OutboundMessage`] the caller sent and not the
/// [`GridInstantMessage`](ferroan_region::instant_message::GridInstantMessage)
/// the route builds for its own post, which is what the hook carries since this
/// round joined the route to the store: the store reads the message as the
/// script built it.
struct Store(Arc<Mutex<Vec<OutboundMessage>>>);

impl Store {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Vec::new())))
    }

    fn hook(&self) -> Undeliverable {
        let store = Arc::clone(&self.0);
        Arc::new(move |message: &OutboundMessage| {
            store.lock().expect("unpoisoned").push(message.clone());
        })
    }

    fn kept(&self) -> Vec<OutboundMessage> {
        self.0.lock().expect("unpoisoned").clone()
    }
}

/// The happy path, and the three readings of it at once: the call arrived and
/// carries what the script said, the services were asked in the pin's order and
/// once each, and the route remembered the region the success was for.
#[tokio::test]
async fn a_message_to_a_person_in_another_region_is_sent_there() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is(&[THERE]);
    fake.servers(&[Some(fake.receive.clone())]);
    let store = Store::new();
    let route = GridSendRoute::build(fake.settings(false, KEY));
    route.subscribe(store.hook());

    route.send(&message(AGENT)).expect("the route took it");

    let call = fake.call_at(0).await;
    assert_eq!(call.method, "grid_instant_message");
    assert_eq!(member(&call, "from_agent_id"), SENDER.to_string());
    assert_eq!(member(&call, "to_agent_id"), AGENT.to_string());
    assert_eq!(member(&call, "from_agent_name"), NAME);
    assert_eq!(member(&call, "message"), TEXT);
    assert_eq!(member(&call, "im_session_id"), SESSION.to_string());
    assert_eq!(member(&call, "timestamp"), STAMP.to_string());
    assert_eq!(member(&call, "parent_estate_id"), "1");
    assert_eq!(member(&call, "region_id"), HERE.to_string());
    assert_eq!(member(&call, "from_group"), "FALSE");
    // 562's `region_handle = 0`, the one member that is not a string: a
    // receiver that reads it as text reads nothing, and the encoder's own
    // comment says so.
    let handle = call
        .params
        .first()
        .and_then(|param| param.member("region_handle"))
        .unwrap_or_else(|| panic!("the call carries no region_handle"));
    assert_eq!(*handle, XmlValue::Int(0));
    // `[Messaging] MessageKey`, written last of the encoder's members.
    assert_eq!(member(&call, "message_key"), KEY);

    let asked = after(|| fake.asked()).await;
    assert_eq!(asked.len(), 1, "the presence service was asked once");
    assert!(
        asked[0].contains("METHOD=getagents"),
        "the posted form is the pin's: {}",
        asked[0]
    );
    assert_eq!(fake.presence_count(), 1);
    assert_eq!(fake.grid_count(), 1, "the region was read once");
    assert_eq!(fake.account_count(), 0, "the plain module never asks");
    assert_eq!(fake.call_count(), 1, "one message, one call");
    // Wait on the map and not on the quiet above, as the second-lookup case
    // below does: the worker writes the map after the post returns and the post
    // returns after the receiving region was asked, so a fixed second measures
    // the machine and not the fact. The counters below ride it: only a send
    // that gives up raises `undelivered`, and the store takes one there too.
    assert_eq!(
        arrives("the region the success was for", || route.remembered(AGENT)).await,
        THERE,
        "567-575: the success is what the map is for"
    );
    assert_eq!(route.undelivered(), 0);
    assert!(store.kept().is_empty(), "a success stores nothing");
    route.close();
}

/// 567-575's map doing its work: the second message goes to the remembered
/// region and the presence service is not asked again.
#[tokio::test]
async fn the_remembered_region_spares_the_second_lookup() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is(&[THERE]);
    fake.servers(&[Some(fake.receive.clone())]);
    let route = GridSendRoute::build(fake.settings(false, KEY));

    route.send(&message(AGENT)).expect("the first");
    // Wait on the map and not on the call: the call reaches the receiving region
    // before the success is written, and a second send enqueued in between would
    // take the fresh-lookup path and make this test prove the wrong thing.
    arrives("the region the success was for", || route.remembered(AGENT)).await;
    fake.call_at(0).await;
    assert_eq!(route.remembered(AGENT), Some(THERE));

    route.send(&message(AGENT)).expect("the second");
    let second = fake.call_at(1).await;
    assert_eq!(member(&second, "to_agent_id"), AGENT.to_string());

    let (presence, grid) = after(|| (fake.presence_count(), fake.grid_count())).await;
    assert_eq!(presence, 1, "the remembered region spared the lookup");
    assert_eq!(grid, 2, "the region is still read for every send");
    assert_eq!(fake.call_count(), 2);
    assert_eq!(route.undelivered(), 0);
    route.close();
}

/// 589's recursion with the agent having moved: the failed send tries again with
/// the region just tried as the previous one, the fresh lookup finds a different
/// region, and that one carries it.
#[tokio::test]
async fn a_failed_send_is_retried_once_and_the_new_region_carries_it() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is(&[THERE, ELSEWHERE]);
    fake.servers(&[Some(fake.receive.clone())]);
    fake.answers(&[false, true]);
    let store = Store::new();
    let route = GridSendRoute::build(fake.settings(false, KEY));
    route.subscribe(store.hook());

    route.send(&message(AGENT)).expect("the route took it");

    arrives("the call that carried it", || {
        (fake.call_count() == 2).then_some(())
    })
    .await;
    let (presence, grid, calls) =
        after(|| (fake.presence_count(), fake.grid_count(), fake.call_count())).await;
    assert_eq!(presence, 2, "the retry looked the agent up again");
    assert_eq!(grid, 2, "and read the new region");
    assert_eq!(calls, 2, "and made one call per try");
    // The retry's success is written after its post returns and the call above
    // was recorded before it, so the map and the counters below are waited for
    // and not read once, as the first success is at the second-lookup case.
    assert_eq!(
        arrives("the retry's region", || route.remembered(AGENT)).await,
        ELSEWHERE,
        "the region that worked is the one remembered"
    );
    assert_eq!(route.undelivered(), 0, "the second try carried it");
    assert!(store.kept().is_empty());
    route.close();
}

/// The retry ending the way the pin ends it: 534-541, when the fresh lookup
/// answers the region already tried, the message is undeliverable and nothing is
/// sent a second time.
#[tokio::test]
async fn a_recipient_who_has_not_moved_ends_the_retry_undeliverable() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is(&[THERE]);
    fake.servers(&[Some(fake.receive.clone())]);
    fake.answers(&[false]);
    let store = Store::new();
    let route = GridSendRoute::build(fake.settings(false, KEY));
    route.subscribe(store.hook());

    route.send(&message(AGENT)).expect("the route took it");

    arrives("the failed send", || (fake.call_count() == 1).then_some(())).await;
    let (presence, grid) = after(|| (fake.presence_count(), fake.grid_count())).await;
    assert_eq!(presence, 2, "looked up, then looked up again");
    assert_eq!(grid, 1, "and the second try never reached the grid");
    assert_eq!(
        fake.call_count(),
        1,
        "the message was sent once and refused once"
    );
    assert_eq!(route.undelivered(), 1);
    let kept = store.kept();
    assert_eq!(kept.len(), 1, "the hook ran once");
    assert_eq!(kept[0].to_agent_id, AGENT);
    assert_eq!(kept[0].dialog, 19);
    assert_eq!(route.remembered(AGENT), None, "a failure remembers nothing");
    route.close();
}

/// 544-549's other door: a recipient the presence service does not know. The
/// send is not made and the hook runs.
#[tokio::test]
async fn a_recipient_the_presence_service_does_not_know_is_undeliverable() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is_nobody();
    let store = Store::new();
    let route = GridSendRoute::build(fake.settings(false, KEY));
    route.subscribe(store.hook());

    route.send(&message(AGENT)).expect("the route took it");

    let (presence, grid, calls) =
        after(|| (fake.presence_count(), fake.grid_count(), fake.call_count())).await;
    assert_eq!(presence, 1);
    assert_eq!(grid, 0, "no region was read for nobody");
    assert_eq!(calls, 0, "and nothing was sent");
    assert_eq!(route.undelivered(), 1);
    assert_eq!(store.kept().len(), 1);
    route.close();
}

/// 544-549's other door again, reached the way a grid outage reaches it: the
/// presence service is not empty but unreachable, and the message is still
/// undeliverable.
///
/// This is the pin's answer and not a collapse. `PresenceServicesConnector.cs`
/// 316-331 catches the throw `MakeRequest` raises at 318, leaves `reply` at the
/// `string.Empty` of 312 and so answers nothing at 362; 520's `Length > 0` is
/// then false, `upd` stays null and 547 raises `HandleUndeliverableMessage`.
/// Answering the caller without raising the event is what `DoSendIMviaXMLRPC`'s
/// catch at 475-478 does, and it is for a throw from *outside* the connector —
/// as 491's `new UUID` can be — which a refused connection is not. The failure
/// is logged on the way here (`crates/ferroan-region/src/grid.rs` 348) and the
/// two shapes stay apart in `get_agents`, `Some(vec![])` for the caught failure
/// and `None` for 322-326's empty reply, so a case below can tell an outage from
/// a service with nothing to say.
///
/// The recipient is one the service *would* place, so the only thing that can end
/// the send is the read failing and not an answer with no region in it.
#[tokio::test]
async fn a_presence_service_that_cannot_be_reached_is_undeliverable() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is(&[THERE]);
    let dead = closed_port();
    let store = Store::new();
    let mut settings = fake.settings(false, KEY);
    settings.presence_server_uri = format!("http://127.0.0.1:{dead}");
    let route = GridSendRoute::build(settings);
    route.subscribe(store.hook());

    route.send(&message(AGENT)).expect("the route took it");

    arrives("the undeliverable hook", || {
        (route.undelivered() == 1).then_some(())
    })
    .await;
    let (presence, grid, calls) =
        after(|| (fake.presence_count(), fake.grid_count(), fake.call_count())).await;
    assert_eq!(presence, 0, "the service on the fake port was never asked");
    assert_eq!(grid, 0, "no region was read for a recipient never placed");
    assert_eq!(calls, 0, "and nothing was sent");
    assert_eq!(store.kept().len(), 1, "the hook ran once and not twice");
    assert_eq!(route.undelivered(), 1);
    assert_eq!(route.remembered(AGENT), None, "a failure remembers nothing");
    route.close();
}

/// 592-596: the region the presence service named is not one the grid knows. The
/// warning names the region and not the URI 641 logs, and the message is
/// undeliverable.
#[tokio::test]
async fn a_region_the_grid_does_not_know_is_undeliverable() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is(&[THERE]);
    fake.servers(&[None]);
    let store = Store::new();
    let route = GridSendRoute::build(fake.settings(false, KEY));
    route.subscribe(store.hook());

    route.send(&message(AGENT)).expect("the route took it");

    let (presence, grid, calls) =
        after(|| (fake.presence_count(), fake.grid_count(), fake.call_count())).await;
    assert_eq!(presence, 1);
    assert_eq!(grid, 1, "the region was read and not found");
    assert_eq!(calls, 0);
    assert_eq!(route.undelivered(), 1);
    assert_eq!(store.kept().len(), 1);
    assert_eq!(route.remembered(AGENT), None);
    route.close();
}

/// 143-144: a zero recipient returns without answering, and without asking
/// anything. The pin's own `SendInstantMessage` never reaches the grid branch
/// with one, and this is the bound that says so if it ever does.
#[tokio::test]
async fn a_message_to_nobody_is_dropped_before_any_service_is_asked() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    let store = Store::new();
    let route = GridSendRoute::build(fake.settings(false, KEY));
    route.subscribe(store.hook());

    route
        .send(&message(Uuid::nil()))
        .expect("the route took it");

    let (presence, grid, calls, undelivered) = after(|| {
        (
            fake.presence_count(),
            fake.grid_count(),
            fake.call_count(),
            route.undelivered(),
        )
    })
    .await;
    assert_eq!((presence, grid, calls, undelivered), (0, 0, 0, 0));
    route.close();
}

// ---------------------------------------------------------------------------
// The hypergrid selection: `[Messaging] MessageTransferModule` naming
// `HGMessageTransferModule`. Q37e owns the foreign half; what this item owns is
// the one exception the brief names, which is that a recipient of the *local*
// grid must not lose messages under that selection.
// ---------------------------------------------------------------------------

/// A local recipient under the hypergrid selection is sent for, and a failed
/// send raises the undeliverable event. The store below is a probe wired to the
/// route's hook and not Q869's arm, which returns early for every recipient
/// under that selection on its own `hypergrid` field: arm 2 is not installed, so
/// whether the recipient is local is unknown and nothing is stored. Q869's
/// zero-lookup test needs no change for this case — it installs the door with no
/// route beside the store — but under that selection the presence service *is*
/// consulted, for a local recipient.
#[tokio::test]
async fn under_the_hypergrid_selection_a_local_recipient_is_sent_for_and_stored_on_failure() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is(&[THERE]);
    fake.servers(&[Some(fake.receive.clone())]);
    fake.locals(&[true]);
    fake.answers(&[false]);
    let store = Store::new();
    let route = GridSendRoute::build(fake.settings(true, ""));
    route.subscribe(store.hook());

    route.send(&message(AGENT)).expect("the route took it");

    arrives("the failed send", || (fake.call_count() == 1).then_some(())).await;
    let (accounts, presence, grid) = after(|| {
        (
            fake.account_count(),
            fake.presence_count(),
            fake.grid_count(),
        )
    })
    .await;
    assert_eq!(
        accounts, 1,
        "HGMessageTransferModule 171 reads the locality"
    );
    assert_eq!(
        presence, 2,
        "and 168's guard let a local recipient through to the send, which the \
         pin's one retry then looked up again"
    );
    assert_eq!(grid, 1);
    assert_eq!(fake.call_count(), 1);
    assert_eq!(route.undelivered(), 1);
    let kept = store.kept();
    assert_eq!(kept.len(), 1, "one store after the failed send");
    assert_eq!(kept[0].to_agent_id, AGENT);
    route.close();
}

/// A foreign recipient stores nothing and stays Q37e's: the `else` branch at
/// 201-202 answers the caller `false` and raises nothing, so the offline store never
/// hears a message this region never tried to send.
#[tokio::test]
async fn under_the_hypergrid_selection_a_foreign_recipient_is_never_sent_for() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is(&[THERE]);
    fake.servers(&[Some(fake.receive.clone())]);
    fake.locals(&[false]);
    let store = Store::new();
    let route = GridSendRoute::build(fake.settings(true, ""));
    route.subscribe(store.hook());

    route.send(&message(AGENT)).expect("the route took it");

    let (accounts, presence, grid, calls) = after(|| {
        (
            fake.account_count(),
            fake.presence_count(),
            fake.grid_count(),
            fake.call_count(),
        )
    })
    .await;
    assert_eq!(accounts, 1, "the locality was read");
    assert_eq!(presence, 0, "and nothing was looked up after it");
    assert_eq!(grid, 0);
    assert_eq!(calls, 0, "no store and no send");
    assert_eq!(route.undelivered(), 0, "199-201 raises nothing");
    assert!(store.kept().is_empty());
    route.close();
}

/// The same account answer with the plain module: no locality read at all, and
/// the recipient is sent for. This is the witness that the hypergrid selection is
/// what changes the behaviour and not the account service being reachable.
#[tokio::test]
async fn the_plain_module_sends_for_a_recipient_the_account_service_does_not_know() {
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is(&[THERE]);
    fake.servers(&[Some(fake.receive.clone())]);
    fake.locals(&[false]);
    let route = GridSendRoute::build(fake.settings(false, KEY));

    route.send(&message(AGENT)).expect("the route took it");

    fake.call_at(0).await;
    let (accounts, presence) = after(|| (fake.account_count(), fake.presence_count())).await;
    assert_eq!(accounts, 0, "the plain module never asks");
    assert_eq!(presence, 1);
    assert_eq!(fake.call_count(), 1);
    route.close();
}

// ---------------------------------------------------------------------------
// The bounds.
// ---------------------------------------------------------------------------

/// The queue's depth, and that hitting it leaves a readout.
///
/// The gate holds the workers at the presence service so the queue actually
/// fills: three sends are in flight and the rest wait, which is the shape the
/// bound exists for. Nothing is refused silently and nothing in flight is lost.
#[tokio::test]
async fn the_queue_is_bounded_and_reports_under_its_own_id() {
    assert_eq!(
        GRID_SEND_QUEUE, 64,
        "docs/limits/im.grid-send-queue.md documents sixty-four"
    );
    let fake = Fake::start(Semaphore::new(0)).await;
    fake.where_is(&[THERE]);
    fake.servers(&[Some(fake.receive.clone())]);
    let route = GridSendRoute::build(fake.settings(false, KEY));

    // One message at a time, each waited for until it is held at the presence
    // service by the gate.
    //
    // Enqueuing all three at once would not do. A worker that waits for a send
    // to finish before it takes the next message still reaches three in flight
    // that way, because its refill runs before it blocks and the three are
    // already in the queue; trickling them is both the shape a running region
    // has and the shape that tells the two workers apart. A send that finishes
    // at once would likewise leave nothing waiting, and a bound nobody reaches
    // proves nothing.
    for expected in 1..=GRID_SEND_WORKERS {
        route.send(&message(AGENT)).expect("the route took it");
        arrives("a send held at the presence service", || {
            (fake.presence_count() >= expected).then_some(())
        })
        .await;
    }
    // The pin's three and not a fourth.
    let in_flight = after(|| fake.presence_count()).await;
    assert_eq!(in_flight, GRID_SEND_WORKERS, "the concurrency is held");

    let mut admitted = 0;
    loop {
        match route.send(&message(AGENT)) {
            Ok(()) => admitted += 1,
            Err(GridSendError::QueueFull) => break,
            Err(other) => panic!("the route failed for a reason that is not the bound: {other}"),
        }
        // The guard against a loop that cannot end.
        assert!(
            admitted <= GRID_SEND_QUEUE + GRID_SEND_WORKERS,
            "more than the bound was admitted"
        );
    }
    assert_eq!(
        admitted, GRID_SEND_QUEUE,
        "the queue admitted its own bound; the three in flight had already left \
         it, so nothing was lost to the count"
    );
    assert!(
        ferroan_diag::metrics().contains("im.grid-send-queue"),
        "the bound left its readout"
    );
    assert_eq!(
        route.undelivered(),
        0,
        "a full queue is this region's own load and not the grid's verdict, so \
         the undeliverable hook is not raised for a message never tried"
    );

    // The cap holds while the queue is full and the gate is shut, which is the
    // only moment it can be read: the three in flight stay three and the other
    // sixty-one wait on the queue. A worker that spawned on arrival would drain
    // the queue into posts here and this would read sixty-seven. The wait is
    // what lets the worker run at all — the loop above is synchronous and this
    // test's runtime is current-thread, so nothing before this point yields to
    // it, and the assertion above is read while the worker is still parked.
    let held = after(|| fake.presence_count()).await;
    assert_eq!(
        held, GRID_SEND_WORKERS,
        "the three in flight are the three, with the whole queue behind them"
    );

    // Open the gate and let everything through: the bound refused one message
    // and lost none of the others.
    let total = in_flight + admitted;
    fake.gate.add_permits(total);
    arrives("every admitted send", || {
        (fake.call_count() >= total).then_some(())
    })
    .await;
    assert_eq!(fake.call_count(), total);
    route.close();
}

/// A closed route takes nothing more, and that answer is not a bound: the diag
/// catalog's ids are sizes and the route's own life is not one, so the shutdown
/// arm answers without a readout. That absence is not asserted here — the diag
/// state is a process-wide ring and another test in this file refuses the queue
/// bound — and the variant is what says which arm ran.
///
/// Closing ends the queue and does not drop what is in it: the send already held
/// is still made.
#[tokio::test]
async fn a_closed_route_takes_nothing_more_and_still_finishes_what_it_held() {
    let fake = Fake::start(Semaphore::new(0)).await;
    fake.where_is(&[THERE]);
    fake.servers(&[Some(fake.receive.clone())]);
    let route = GridSendRoute::build(fake.settings(false, KEY));

    route.send(&message(AGENT)).expect("the route took it");
    route.close();
    let error = route
        .send(&message(AGENT))
        .expect_err("a closed route takes nothing");
    assert!(
        matches!(error, GridSendError::WorkerGone),
        "a shutdown is not the queue's bound: {error}"
    );

    fake.gate.add_permits(GRID_SEND_WORKERS);
    arrives("the send the route held", || {
        (fake.call_count() == 1).then_some(())
    })
    .await;
    assert_eq!(route.undelivered(), 0);
    route.close();
}

/// 589's recursion turned into a loop that [`GRID_SEND_ATTEMPTS`] bounds, and the
/// readout that goes with its exhaustion.
///
/// The presence service names a *different* region on every call and the receiving
/// region refuses every send, which is the cycle the pin's recursion leaves open:
/// 589 re-enters with the region just tried as the previous one, so nothing but
/// the remembered map bounds it and a recipient who keeps moving is followed
/// forever. The counts are the witness and they are exact rather than a floor —
/// sixteen looks up, sixteen reads a region and sixteen posts, then one
/// undeliverable and one store. The reading is taken a [`QUIET`] later and not at
/// the sixteenth call, so a route that ran the loop shorter reads fewer of each
/// and a route that ran it further has moved past all three by then.
#[tokio::test]
async fn a_recipient_who_keeps_moving_is_stopped_by_the_attempt_cap() {
    assert_eq!(
        GRID_SEND_ATTEMPTS, 16,
        "docs/limits/im.grid-attempts.md documents sixteen region tries, and the \
         route reads the decision core's figure and not one of its own"
    );
    let fake = Fake::start(Semaphore::new(1000)).await;
    let moving: Vec<Uuid> = (0..u128::try_from(GRID_SEND_ATTEMPTS).expect("a small count"))
        .map(moving_region)
        .collect();
    fake.where_is(&moving);
    fake.servers(&[Some(fake.receive.clone())]);
    fake.answers(&[false]);
    let store = Store::new();
    let route = GridSendRoute::build(fake.settings(false, KEY));
    route.subscribe(store.hook());

    route.send(&message(AGENT)).expect("the route took it");

    arrives("the last try", || {
        (fake.call_count() >= GRID_SEND_ATTEMPTS).then_some(())
    })
    .await;
    let (presence, grid, calls) =
        after(|| (fake.presence_count(), fake.grid_count(), fake.call_count())).await;
    assert_eq!(
        (presence, grid, calls),
        (GRID_SEND_ATTEMPTS, GRID_SEND_ATTEMPTS, GRID_SEND_ATTEMPTS),
        "one lookup, one region read and one post per try, and no try more"
    );
    assert_eq!(
        route.undelivered(),
        1,
        "the cap ends the loop the way 540 and 547 end it"
    );
    let kept = store.kept();
    assert_eq!(kept.len(), 1, "the hook ran once");
    assert_eq!(kept[0].to_agent_id, AGENT);
    assert!(
        ferroan_diag::metrics().contains("im.grid-attempts"),
        "the exhaustion left its readout under the id the decision core raises for \
         the same exhaustion"
    );
    assert_eq!(route.remembered(AGENT), None, "no try succeeded");
    route.close();
}

/// The remember bound, and that hitting it costs a lookup and not a delivery.
///
/// 567-575's map has no cap, no eviction and no expiry at the pin, so a region
/// that carries grid messages holds one entry per recipient it ever reached for
/// for as long as it runs. Ferroan holds [`GRID_SEND_REMEMBERS`] and stops
/// remembering past it. Two phases, because the bound is reached by *filling* the
/// map and which entry it refuses depends on the order the three workers happen to
/// finish in: the first thousand and twenty-four distinct recipients are all sent
/// and all of them are remembered, which no order can take away while there are
/// only that many keys, since the map is empty to begin with and grows by one per
/// recipient; then the thousand and twenty-fifth is sent, and it is delivered
/// exactly like the others and remembered by none.
///
/// The counts are exact for the same reason the case above's are: each of these
/// messages is one lookup, one region read and one post, with no retry and nothing
/// dropped or duplicated on the way through a queue sixty-four deep.
#[tokio::test]
async fn the_remembered_map_stops_at_its_bound_and_loses_no_message() {
    /// One more recipient than the map holds.
    const CROWD: usize = GRID_SEND_REMEMBERS + 1;
    assert_eq!(
        GRID_SEND_REMEMBERS, 1024,
        "docs/limits/im.grid-send-remembers.md documents a thousand and twenty-four"
    );
    let fake = Fake::start(Semaphore::new(1000)).await;
    fake.where_is(&[THERE]);
    fake.servers(&[Some(fake.receive.clone())]);
    let route = GridSendRoute::build(fake.settings(false, KEY));

    // Half the queue at a time. All of them at once would be refused by the queue
    // bound, which is not what this case is about, and the wait between batches is
    // what lets the three workers drain what was put in front of them.
    let mut sent = 0;
    while sent < GRID_SEND_REMEMBERS {
        let batch = (GRID_SEND_REMEMBERS - sent).min(GRID_SEND_QUEUE / 2);
        for offset in 0..batch {
            route
                .send(&message(crowded_agent(sent + offset)))
                .expect("the route took it");
        }
        let through = sent + batch;
        arrives("the batch reached the receiving region", || {
            (fake.call_count() >= through).then_some(())
        })
        .await;
        sent = through;
    }
    // Wait on the map and not on the call, as the second-lookup case above does:
    // the call reaches the receiving region before the success is written, and a
    // batch counted by calls could be done while the map is not.
    arrives("every recipient remembered", || {
        (0..GRID_SEND_REMEMBERS)
            .all(|index| route.remembered(crowded_agent(index)).is_some())
            .then_some(())
    })
    .await;
    let (presence, grid, calls) =
        after(|| (fake.presence_count(), fake.grid_count(), fake.call_count())).await;
    assert_eq!(
        (presence, grid, calls),
        (
            GRID_SEND_REMEMBERS,
            GRID_SEND_REMEMBERS,
            GRID_SEND_REMEMBERS
        ),
        "one lookup, one region read and one delivery for each of them"
    );
    assert_eq!(route.undelivered(), 0, "every one of them was delivered");

    route
        .send(&message(crowded_agent(GRID_SEND_REMEMBERS)))
        .expect("the route took it");
    arrives("the message past the bound", || {
        (fake.call_count() >= CROWD).then_some(())
    })
    .await;
    let (presence, grid, calls) =
        after(|| (fake.presence_count(), fake.grid_count(), fake.call_count())).await;
    assert_eq!(
        (presence, grid, calls),
        (CROWD, CROWD, CROWD),
        "the bound changed what the region remembers and not what a recipient gets"
    );
    assert_eq!(
        route.remembered(crowded_agent(GRID_SEND_REMEMBERS)),
        None,
        "the entry is dropped and the send kept, which is the whole of the bound"
    );
    assert!(
        ferroan_diag::metrics().contains("im.grid-send-remembers"),
        "the soft bound left its readout"
    );
    assert_eq!(route.undelivered(), 0, "and nothing became undeliverable");
    route.close();
}
