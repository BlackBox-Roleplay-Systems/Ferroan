// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q869 (row P5.115): the running region, a real script and a real store.
//!
//! [`crate::offline_message`] is the pin's third arm and
//! `tests/instant_message_fixtures.rs` proves its bytes against the recording
//! `tools/instant-message-oracle` took from the pin's own assemblies. That
//! comparison drives [`OfflineMessages::store`] and [`OfflineMessages::notice`]
//! directly, so it cannot see the two things a running region adds: that an
//! undelivered message *reaches* the arm at all, and that what the arm posts is
//! the message the region built and not a copy of it. This file is that proof,
//! and it is deliberately not the fixture test moved: it starts a region the way
//! the region start does, builds the module from an ini the way `startup.rs`
//! builds it, installs the door through the same entry
//! [`ScriptInstantMessage::install`] `startup.rs` calls, starts a real Phlox
//! script on a stored part and reads the request off a loopback store the way
//! the pin's grid service would. Nothing here calls the arm, the connector or
//! `stored` directly.
//!
//! # What the recording witnesses here
//!
//! The field **set and its order** are not invented by this test: they are read
//! out of `fixtures/instant-message/literals.json`, the line the pin's own
//! `OfflineIMRegionModule.UndeliveredMessage` 206-241 produced over a real
//! `OfflineIMServiceRemoteConnector` posting to a real listener, and the
//! run's body is compared key for key against it. A field the port dropped,
//! reordered or renamed fails here and not only in the fixture test. The
//! escaping is witnessed the same way: the sender's name carries an ampersand
//! and a space, and the recording's `off-encode` case is the pin's own
//! `ServerUtils.BuildQueryString` 355-414 answer for that pair, so the run's
//! `FromAgentName` is compared against the same spelling rather than against a
//! Rust literal this file chose.
//!
//! Every **value** is the region's own and distinct on purpose, as in
//! `tests/instant_message_door.rs`: the sender is the prim's owner and not its
//! creator, the name is the prim's and not a constant, the session is the prim's
//! UUID, the estate is the loaded region settings' and not the region's, and the
//! text is the script's. A handler that read the creator, a constant, the wrong
//! of the two ids or a rebuilt bucket reads a different value here.
//!
//! # What this test cannot witness
//!
//! The **notice**. `llInstantMessage` is dialog 19
//! (`InstantMessageDialog.MessageFromObject`, `LSLSystemAPI.cs` 1696), and
//! `UndeliveredMessage` 227 sends the sender nothing but dialog 0. The region's
//! one production producer of a dialog-0 message is the bot door
//! (`ferroan_scene::frame::scene_bot_actions`' `SendInstantMessageForBot`
//! body), and an NPC it created holds no viewer feed for the notice to be read
//! off, so the notice's arrival at a real viewer is witnessed by the recording's
//! `off-agent-saved`, `off-agent-refused`, `off-agent-false` and `off-encode`
//! lines, recomputed from the port by the fixture test, and by the unit test
//! beside `crate::offline_message` — and not here. What this file witnesses of
//! 227 is the other half of it: the sender **is** seated, with a feed of its
//! own, and dialog 19 still sends it nothing. A third arm that told every stored
//! sender about the store's answer puts a packet on that feed and fails here.
//!
//! The **sender's seat**, and with it 229's `FindClient` 158-167, cannot be
//! witnessed here either, and for the same reason rather than a worse one. That
//! walk answers a client for a presence holding the sender's id and **not** a
//! child's, and `ferroan_region::instant_message_door::finds_a_client` is the
//! port's copy of it: the delivery thread calls it over the one seat row a frame
//! answers, and `tests/instant_message_fixtures.rs` reads the same function over
//! the recording's scene list rather than restating it, so the rule cannot drift
//! between the two. Its child and absent rows are not reachable from a running
//! region. A dialog-0 message has one producer, the bot door, and that door's own
//! gate — `bot_door_gate` and then the record and presence reads in
//! `SendInstantMessageForBot` — refuses a sender holding no bot record or no
//! presence, so nothing is raised for one; and a sender who could be a child or
//! gone never carries dialog 0, `llInstantMessage` being dialog 19 and refused at
//! 227 before the walk runs. The three answers are witnessed by the unit test
//! beside `crate::instant_message_door` and by the fixture's `off-child-sender`
//! and `off-sender-absent` lines.
//!
//! The store's own two refusals — a `RESULT` of `NULL` or `false` — are recorded
//! the same way and are not repeated over a socket here; the fixture test runs
//! all seventeen cases.

use std::io::{BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ferroan_config::Config;
use ferroan_region::instant_message_door::ScriptInstantMessage;
use ferroan_region::offline_message::{OFFLINE_MODULE, OfflineMessages};
use ferroan_scene::terse::ViewerFeed;
use ferroan_scene::{
    AvatarLook, AvatarPacket, DeleteRights, EngineLayout, INV_TYPE_LSL, InventoryItem, ObjectGroup,
    ObjectPart, Presence, RegionNote, RegionScriptItem, RegionScriptOutcome, RegionSink,
    TerrainFrame, ViewerLink, blank_part,
};
use serde_json::Value;
use uuid::Uuid;

/// The sender: the stored prim's owner, which the pin sends as `fromAgentID`
/// (`LSLSystemAPI.cs` 1690) and which 229's `FindClient` looks for. Seated here
/// with a feed of its own so that the notice's absence is a witness and not an
/// accident of nobody being home.
const SENDER: u128 = 0x869_0001;
/// The recipient, who holds no presence: the message is undeliverable and the
/// arm's input. A `Uuid` and not a `u128` because the script's own key is it —
/// `LSLSystemAPI.cs` 1681-1682 parses the argument as a UUID and refuses anything
/// else, so a decimal literal here would leave the call with nothing to send.
const ABSENT: Uuid = Uuid::from_u128(0x869_0002);
/// The stored prim the script runs on. Its UUID is the pin's `imSessionID`
/// (1692) and so the stored `SessionID`.
const PRIM: u128 = 0x869_0010;
/// The prim's one running LSL item.
const ITEM: u128 = 0x869_0011;
/// The region the frame was told it is (`set_im_region`), which is the stored
/// `RegionID` and not the estate's.
const REGION: Uuid = Uuid::from_u128(0x869_0020);
/// The region name the bucket's text is built from, read off the frame's region
/// settings and not a constant in the handler.
const SIM_NAME: &str = "Q869 Region";
/// The estate's parent id, read off the same settings: the stored `EstateID`.
const ESTATE: u32 = 9;
/// The prim's position, which is both the stored `Position` and the last three
/// numbers of the bucket's text.
const POSITION: [f32; 3] = [128.0, 64.0, 22.5];
/// The prim's name, which the pin sends as `fromAgentName` (1694) and the store
/// writes as `FromAgentName`. The ampersand and the space are the pair the
/// recording's `off-encode` case carries, so the escaping is compared against
/// the pin's own answer and not against a literal chosen here.
const PRIM_NAME: &str = "Q869 & Sons";
/// The script's text, which is the stored `Message`.
const TEXT: &str = "hello from the script";

/// The script the region starts: one call to a recipient who is not here.
fn source() -> String {
    format!(
        "default {{\n    state_entry() {{\n        llInstantMessage(\"{ABSENT}\", \"{TEXT}\");\n    }}\n}}\n"
    )
}

/// The stored part the region rezzes into: a blank prim carrying the sender's
/// name, the owner and the position above, and one running LSL item.
fn sender_part() -> ObjectPart {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(PRIM);
    part.owner_id = Uuid::from_u128(SENDER);
    part.name = PRIM_NAME.to_owned();
    part.group_position = POSITION;
    part.items.push(InventoryItem {
        item_id: Uuid::from_u128(ITEM),
        parent_part_id: Uuid::nil(),
        asset_id: Uuid::nil(),
        parent_id: Uuid::nil(),
        inv_type: INV_TYPE_LSL,
        asset_type: 7,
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
    });
    part
}

/// A running region holding the stored prim and the region settings the arm's
/// stored fields are read from.
async fn region() -> Arc<TerrainFrame> {
    let frame = Arc::new(
        TerrainFrame::with_objects(
            None,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![sender_part()],
            }]),
            None,
        )
        .unwrap(),
    );
    frame
        .set_region_info_model(ferroan_scene::RegionInfoModel {
            sim_name: SIM_NAME.to_owned(),
            estate: ferroan_scene::EstateInfo {
                parent_estate_id: ESTATE,
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap()
        .wait()
        .await
        .unwrap();
    frame.set_im_region(REGION).unwrap().wait().await.unwrap();
    frame
}

/// Attach `agent` to `feed` and log them in, the way a viewer's login leaves
/// them: a presence the frame's `seated` answers for and an open circuit whose
/// feed the test reads.
async fn seat(frame: &Arc<TerrainFrame>, agent: Uuid, feed: &Arc<ViewerFeed>) {
    frame
        .attach(
            agent,
            ViewerLink {
                feed: Arc::clone(feed),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                circuit_open: Arc::new(AtomicBool::new(true)),
                look: Arc::new(AvatarLook {
                    first_name: "Rita".into(),
                    last_name: "Sender".into(),
                    title: String::new(),
                    visual_params: vec![1],
                    texture: vec![2],
                    height: 1.8,
                    hover: 0.0,
                }),
                teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
                rights: DeleteRights::default(),
                god: ferroan_scene::GodController::default(),
            },
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    frame
        .post_login(
            agent,
            Presence {
                position: POSITION,
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0, 0.0, 0.0],
                control_flags: 0,
                draw_distance: 255.0,
            },
            Uuid::nil(),
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
}

/// The store the arm posts to: a loopback listener that keeps every request body
/// it is sent and answers each with the reply the pinned service answers for a
/// message it saved.
///
/// The shape is `tools/instant-message-oracle`'s `StoreProbe` and the fixture
/// test's, for the same reason: the pin's `MakeRequest` 162-176 is synchronous
/// and blocks its caller, so the store listens on another thread. The port is
/// found by binding `:0`.
struct StoreProbe {
    url: String,
    posts: Arc<AtomicUsize>,
    bodies: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// The reply the pinned Robust connector's service answers for a message it
/// saved: `OfflineIMServiceRobustConnector` writes `True`, and
/// `ServerUtils.ParseXmlResponse` 509-526 reads it into the dictionary
/// `StoreMessage` 132 tests.
const SAVED: &str =
    "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>True</RESULT>\n</ServerResponse>";

impl StoreProbe {
    fn new() -> Self {
        Self::with_reply(SAVED)
    }

    fn with_reply(reply: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        // Non-blocking, because `TcpListener` carries no read timeout and a plain
        // `accept` would park the thread past `dispose`, which joins.
        listener.set_nonblocking(true).unwrap();
        let posts = Arc::new(AtomicUsize::new(0));
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (served, seen, halted) = (Arc::clone(&posts), Arc::clone(&bodies), Arc::clone(&stop));
        let reply = reply.to_owned();
        let thread = std::thread::spawn(move || {
            while !halted.load(Ordering::SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                };
                // `accept` hands over a socket carrying the listener's own status
                // flags, so the request would be read non-blocking and the reply
                // written half. Back to blocking, and a read timeout so a client
                // that connects and says nothing cannot hold `dispose`, which joins.
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                served.fetch_add(1, Ordering::SeqCst);
                if let Some(text) = request_body(&mut stream) {
                    seen.lock().unwrap().push(text);
                }
                let _ = write_reply(&mut stream, &reply);
            }
        });
        Self {
            url,
            posts,
            bodies,
            stop,
            thread: Some(thread),
        }
    }

    /// The `[Messaging]` section the pin's `Initialise` 50-81 reads and the one
    /// [`OfflineMessages::from_config`] reads off the same keys: the module name
    /// and the URL this probe answers on.
    fn settings(&self) -> Config {
        Config::parse(&format!(
            "[Messaging]\nOfflineMessageModule={module}\nOfflineMessageURL={url}\n",
            module = OFFLINE_MODULE,
            url = self.url,
        ))
        .unwrap()
    }

    fn posts(&self) -> usize {
        self.posts.load(Ordering::SeqCst)
    }

    fn bodies(&self) -> Vec<String> {
        self.bodies.lock().unwrap().clone()
    }

    fn dispose(self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread {
            thread.join().unwrap();
        }
    }
}

/// The request's body, read by its own `Content-Length` and not by the close. The
/// header block is capped because a client that never ended it would otherwise
/// grow it without bound.
fn request_body(stream: &mut TcpStream) -> Option<String> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while head.len() < 64 * 1024 && reader.read(&mut byte).ok()? == 1 {
        head.push(byte[0]);
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8(head).ok()?;
    let mut length = 0usize;
    for line in text.lines() {
        // The status line carries no colon, and a header block is read for the
        // one header this needs rather than required to be all headers.
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    // The body is bounded before it is kept, as every outside size here is: a
    // caller that declared more than the reader's own cap is refused rather than
    // buffered.
    let length = length.min(1024 * 1024);
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).ok()?;
    String::from_utf8(body).ok()
}

fn write_reply(stream: &mut TcpStream, reply: &str) -> std::io::Result<()> {
    stream.write_all(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\n\
             Content-Length: {length}\r\nConnection: close\r\n\r\n",
            length = reply.len(),
        )
        .as_bytes(),
    )?;
    stream.write_all(reply.as_bytes())?;
    stream.flush()
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/instant-message/{name}"))
}

/// One case's recorded line out of `fixtures/instant-message/literals.json`, the
/// text `tools/instant-message-oracle` wrote from the pin's own assemblies.
fn recorded_line(id: &str) -> String {
    let literals: Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("literals.json")).unwrap()).unwrap();
    literals["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["id"].as_str() == Some(id))
        .unwrap_or_else(|| panic!("the recording carries no case {id}"))["line"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// One case's recorded input field out of `fixtures/instant-message/cases.json`,
/// the values `tools/instant-message-oracle` handed the pin's own module.
fn recorded_field(id: &str, field: &str) -> String {
    let cases: Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("cases.json")).unwrap()).unwrap();
    cases
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["id"].as_str() == Some(id))
        .unwrap_or_else(|| panic!("the recording carries no case {id}"))["fields"][field]
        .as_str()
        .unwrap_or_else(|| panic!("the case {id} records no {field}"))
        .to_owned()
}

/// The `body=` token of a recorded line, or of a request the probe took.
fn recorded_body(line: &str) -> String {
    let start = line
        .find("body=")
        .unwrap_or_else(|| panic!("the recorded line carries no body: {line}"));
    let rest = &line[start + "body=".len()..];
    let end = rest
        .find(" notice=")
        .unwrap_or_else(|| panic!("the recorded line carries no notice: {line}"));
    rest[..end].to_owned()
}

/// The query string's keys, in the order the wire carries them.
fn keys(body: &str) -> Vec<String> {
    body.split('&')
        .map(|pair| pair.split_once('=').map_or("", |(name, _)| name).to_owned())
        .collect()
}

/// One `name=value` pair's raw text, the way the wire carries it and not decoded.
fn raw(body: &str, key: &str) -> String {
    body.split('&')
        .find_map(|pair| pair.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("the stored form carries no {key}: {body}"))
        .to_owned()
}

/// The query-string spelling `ServerUtils.BuildQueryString` gives a value, read
/// off the pin's own recording and not written out here.
///
/// `cases.json`'s `off-encode` carries what the oracle handed the pin's module
/// (`a b+c&d=e%f`) and `literals.json`'s line what the pin's store wrote
/// (`a+b%2bc%26d%3de%25f`). The table is read off that pair on every call, so a
/// pin move that changed the spelling moves the expectation the assertions below
/// compare against, and a text carrying a character neither the pair nor the
/// recording's own verbatim letters and digits cover is refused rather than
/// escaped by guess.
fn pin_query_escape(text: &str) -> String {
    let plain: Vec<char> = recorded_field("off-encode", "message").chars().collect();
    let wire: Vec<char> = raw(&recorded_body(&recorded_line("off-encode")), "Message")
        .chars()
        .collect();

    let mut table: Vec<(char, String)> = Vec::with_capacity(plain.len());
    let (mut value, mut written) = (0usize, 0usize);
    while value < plain.len() {
        let character = plain[value];
        // A `%` on the wire is always the start of an escape and never a value's
        // own: the store writes a literal percent as `%25`, which is why this is
        // tested before the character is compared and not after.
        let spelling = match wire.get(written).copied() {
            // A `%` on the wire is always the start of an escape and never a
            // value's own: the store writes a literal percent as `%25`, which is
            // why this is tested before the character is compared and not after.
            Some('%') => match wire.get(written..written + 3) {
                Some(escape) => escape.iter().collect(),
                None => panic!("the recorded pair ends inside an escape: {plain:?} -> {wire:?}"),
            },
            Some(same) if same == character => same.to_string(),
            Some(other) => other.to_string(),
            None => panic!("the recorded pair ends before the input does: {plain:?} -> {wire:?}"),
        };
        written += spelling.chars().count();
        table.push((character, spelling));
        value += 1;
    }
    assert_eq!(
        written,
        wire.len(),
        "the recorded pair does not align: {plain:?} -> {wire:?}"
    );

    text.chars()
        .map(|character| {
            if let Some((_, spelling)) = table.iter().find(|(key, _)| *key == character) {
                return spelling.clone();
            }
            // A character the pair does not carry is written as itself, which is
            // what the recording's own lines show for letters and digits
            // (`Message=hello`, `FromAgentName=Rita+Object`). Anything outside
            // that set is refused rather than escaped by guess.
            if character.is_ascii_alphanumeric() {
                return character.to_string();
            }
            panic!("the recording's off-encode pair does not cover {character:?}")
        })
        .collect()
}

/// The first instant-message packet off `feed` inside `window`, or `None`.
///
/// Every other packet the frame sent is taken and dropped: the arrival seeds the
/// feed too, and this reads one packet off it.
async fn message_within(feed: &ViewerFeed, window: Duration) -> Option<AvatarPacket> {
    let deadline = Instant::now() + window;
    while Instant::now() < deadline {
        for packet in feed.take_avatar_packets(64) {
            if matches!(packet, AvatarPacket::InstantMessage(_)) {
                return Some(packet);
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    None
}

/// The first request the store took inside the deadline, or `None`.
async fn wait_for_post(probe: &StoreProbe, deadline: Instant) -> Option<String> {
    while Instant::now() < deadline {
        if let Some(body) = probe.bodies().into_iter().next() {
            return Some(body);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    None
}

/// A script's message to a recipient who is not here, stored by the running
/// region's own third arm: the pin's thirteen fields in the pin's own order, the
/// escaping the recording carries, and no notice to a sender who is seated.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_running_region_stores_an_undelivered_scripts_message() {
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let probe = StoreProbe::new();
    let frame = region().await;
    let sender_feed = frame.new_feed();
    // The sender is here and the recipient is not: 229's `FindClient` would find
    // the sender, and 227's dialog test is what keeps the notice from going.
    seat(&frame, Uuid::from_u128(SENDER), &sender_feed).await;

    // The same entry the region start runs, with the module `startup.rs` builds
    // from the ini and hands to it. The runtime is this test's own and
    // multi-threaded, as the region's is: the delivery thread is not an async
    // context, so `store` runs the request through a held handle.
    let offline =
        OfflineMessages::from_config(&probe.settings(), tokio::runtime::Handle::current())
            .unwrap()
            .expect("the ini selects the offline module and gives it a URL");
    let mut route = ScriptInstantMessage::install(&frame, Some(offline))
        .await
        .expect("the door installs on a running region");
    assert!(route.is_open());
    assert_eq!(route.undelivered(), 0);

    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(ITEM),
                part_id: Uuid::from_u128(PRIM),
                asset_id: Uuid::nil(),
            },
            source().as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert!(
        matches!(started, RegionScriptOutcome::Started { .. }),
        "the script did not start: {started:?}"
    );

    // Two 2000 ms sleeps are not on this path — one call — but the queue's hop,
    // the frame's post, the delivery thread's presence read and the store's own
    // round trip are, and the machine this runs on carries other lanes.
    let body = wait_for_post(&probe, Instant::now() + Duration::from_secs(30))
        .await
        .unwrap_or_else(|| {
            panic!(
                "the store took no request: undelivered={}, posts={}, bodies={:?}",
                route.undelivered(),
                probe.posts(),
                probe.bodies()
            )
        });

    // The field set and its order, against the pin's own recording and not
    // against a list this file wrote: `OfflineIMDataUtils.GridInstantMessage`
    // 98-117's thirteen in insertion order and `MakeRequest` 164's `METHOD`
    // appended after them.
    let recorded = recorded_body(&recorded_line("off-object"));
    assert_eq!(
        keys(&body),
        keys(&recorded),
        "the stored form's fields are not the pin's, in the pin's order"
    );
    assert_eq!(
        keys(&body).last().map(String::as_str),
        Some("METHOD"),
        "MakeRequest 164 appends METHOD after the thirteen"
    );
    assert_eq!(raw(&body, "METHOD"), "STORE");

    // Every value the region built, against the values the test gave it.
    assert_eq!(
        raw(&body, "FromAgentID"),
        Uuid::from_u128(SENDER).to_string(),
        "the prim's owner, which the pin sends as fromAgentID (1690)"
    );
    assert_eq!(
        raw(&body, "ToAgentID"),
        ABSENT.to_string(),
        "the recipient the delivery thread found no presence for"
    );
    assert_eq!(
        raw(&body, "FromAgentName"),
        pin_query_escape(PRIM_NAME),
        "the prim's name, in the spelling the recording's own pair gives"
    );
    assert_eq!(raw(&body, "Dialog"), "19", "MessageFromObject (1696)");
    assert_eq!(raw(&body, "FromGroup"), "False", "1697 hardcodes false");
    assert_eq!(
        raw(&body, "SessionID"),
        Uuid::from_u128(PRIM).to_string(),
        "the prim's own UUID, which 1692 passes as the session"
    );
    assert_eq!(
        raw(&body, "Message"),
        pin_query_escape(TEXT),
        "the script's text (1695), in the spelling the recording's own pair gives"
    );
    assert_eq!(raw(&body, "Offline"), "1", "1702 sets it for a script call");
    assert_eq!(
        raw(&body, "EstateID"),
        ESTATE.to_string(),
        "the loaded settings"
    );
    assert_eq!(raw(&body, "RegionID"), REGION.to_string(), "set_im_region");
    // The position is this test's own; the spelling around it is the pin's, and
    // the recording's `off-object` line carries `%3c96%2c+96%2c+20%3e` for the
    // position it seated — `<` as `%3c`, `,` as `%2c`, a space as `+`.
    assert_eq!(
        raw(&body, "Position"),
        "%3c128%2c+64%2c+22.5%3e",
        "the prim's position, in the spelling the recording's off-object line \
         shows the pin use"
    );

    // The timestamp is the only field no two runs share, and the only one the
    // frame's public API cannot be pinned to: bounded against the wall clock the
    // test read before the start.
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let stamp: u64 = raw(&body, "Timestamp")
        .parse()
        .expect("the pin stores the timestamp as text");
    assert!(
        (before..=after + 1).contains(&stamp),
        "the timestamp {stamp} is outside the run's {before}..{after}"
    );

    // The bucket: the region's own text, in the hex spelling the pin's
    // `BinaryBucket` carries and escaped the same way. The text is the region
    // name and the prim's position, which is what `LSLSystemAPI.cs` 1706-1708
    // builds, and it ends in a terminator the pin's own recording carries:
    // `fixtures/script-oracle/instant-message.txt` 16 holds
    // `496d526567696f6e2f31322f34302f323300`, `ImRegion/12/40/23` and a `00`,
    // which is `Util.StringToBytes256` terminating where its `StringToBytesNoTerm`
    // neighbour does not. The store writes `im.binaryBucket` unchanged, so the
    // terminator is here too and is compared and not trimmed.
    let bucket = raw(&body, "BinaryBucket");
    let hex: Vec<u8> = bucket
        .split('+')
        .flat_map(|group| {
            group
                .as_bytes()
                .chunks(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect::<Vec<u8>>()
        })
        .collect();
    let text = String::from_utf8(hex).expect("the pin's bucket is hex of text");
    assert_eq!(
        text,
        format!("{SIM_NAME}/128/64/22\0"),
        "the bucket is the region's own location text and the prim's position, \
         not a constant and not the sender's name: {text:?}"
    );

    // 227: the sender is seated and holds a feed, and dialog 19 earns no notice.
    // The window is the store's own round trip plus a margin, so a third arm that
    // told every stored sender about the answer has had its time to do so.
    assert!(
        message_within(&sender_feed, Duration::from_secs(5))
            .await
            .is_none(),
        "dialog 19 sent the sender a notice, which 227 does not"
    );

    // The count the arm's input is read through: the delivery thread found no
    // presence for the recipient and raised the arm once.
    assert_eq!(
        route.undelivered(),
        1,
        "one undelivered message, raised once"
    );
    assert_eq!(
        probe.posts(),
        1,
        "the arm posts once: a second store would be a second `UndeliveredMessage`"
    );

    let mut notes = Vec::new();
    while let Ok(note) = rx.recv_timeout(Duration::from_millis(200)) {
        notes.push(note);
    }
    assert!(
        notes
            .iter()
            .all(|note| !matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
        "the script died instead of storing: {notes:?}"
    );

    route.close();
    assert!(!route.is_open(), "close joined the delivery thread");
    drop(sender_feed);
    probe.dispose();
}

/// The same arm over a store that refuses, and over one the module's own selection
/// gate does not select: both are the pin's answers and neither is a post the
/// region makes twice. The refusal is recorded by the fixture test's
/// `off-agent-refused` and `off-agent-false` lines; what a running region adds is
/// that the refusal reaches the arm's caller as the pin's `false` and not as a
/// throw, and that a region whose ini did not select the module posts nothing at
/// all.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refusing_store_and_an_unselected_module_post_nothing_twice() {
    let refused = "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>NULL</RESULT>\n  \
                   <REASON>Number of offline IMs has maxed out</REASON>\n</ServerResponse>";
    let probe = StoreProbe::with_reply(refused);
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, Uuid::from_u128(SENDER), &feed).await;

    let offline =
        OfflineMessages::from_config(&probe.settings(), tokio::runtime::Handle::current())
            .unwrap()
            .expect("the ini selects the offline module");
    let mut route = ScriptInstantMessage::install(&frame, Some(offline))
        .await
        .expect("the door installs on a running region");

    let sink: RegionSink = Box::new(|_note| {});
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(ITEM),
                part_id: Uuid::from_u128(PRIM),
                asset_id: Uuid::nil(),
            },
            source().as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert!(matches!(started, RegionScriptOutcome::Started { .. }));

    let body = wait_for_post(&probe, Instant::now() + Duration::from_secs(30))
        .await
        .unwrap_or_else(|| {
            panic!(
                "the store took no request: undelivered={}, posts={}",
                route.undelivered(),
                probe.posts()
            )
        });
    assert_eq!(
        keys(&body),
        keys(&recorded_body(&recorded_line("off-object"))),
        "a refusal is answered over the same posted form: the store was reached"
    );
    assert_eq!(probe.posts(), 1, "one post, answered once");
    assert_eq!(route.undelivered(), 1);
    // Dialog 19 again, so no notice; the refusal's own words are inside the
    // notice's text at 237-238 and the fixture test carries them.
    assert!(
        message_within(&feed, Duration::from_secs(3))
            .await
            .is_none()
    );

    route.close();
    probe.dispose();

    // The unselected module: the same region and the same script, with an ini
    // whose `OfflineMessageModule` names the core module instead. The pin's
    // `Initialise` 55-56 returns before it enables anything, `RegionLoaded` 98-110
    // subscribes nothing, and an undelivered message is counted and dropped as
    // Q847 shipped it.
    let probe = StoreProbe::new();
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, Uuid::from_u128(SENDER), &feed).await;
    let config = Config::parse(&format!(
        "[Messaging]\nOfflineMessageModule=OfflineMessageModule\nOfflineMessageURL={}\n",
        probe.url
    ))
    .unwrap();
    let offline = OfflineMessages::from_config(&config, tokio::runtime::Handle::current()).unwrap();
    assert!(
        offline.is_none(),
        "the core module's name selects no V2 module (55-56)"
    );
    let mut route = ScriptInstantMessage::install(&frame, offline)
        .await
        .expect("the door installs on a running region");
    let sink: RegionSink = Box::new(|_note| {});
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(ITEM),
                part_id: Uuid::from_u128(PRIM),
                asset_id: Uuid::nil(),
            },
            source().as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert!(matches!(started, RegionScriptOutcome::Started { .. }));

    // The count reaches one and the store takes nothing: the two are waited for
    // together, because the count is the delivery thread's and the post would be
    // the arm's, and a region that posted anyway would have to do it after the
    // count rose.
    let deadline = Instant::now() + Duration::from_secs(60);
    while route.undelivered() < 1 && Instant::now() < deadline {
        for packet in feed.take_avatar_packets(64) {
            let _ = packet;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(route.undelivered(), 1, "the message was still counted");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(
        probe.posts(),
        0,
        "an unselected module posts nothing: the pin enabled nothing at 55-56"
    );

    route.close();
    probe.dispose();
}
