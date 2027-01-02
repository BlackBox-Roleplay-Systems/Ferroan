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
//! the pin's grid service would. Every message the script path produces goes
//! through the door the way a running region produces it; the one exception is the
//! test at the end of this file, which calls the production handler directly
//! because no script can produce the dialog that test needs.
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
//! The **notice** at 227-241 is witnessed here, but not through a script.
//! `llInstantMessage` is dialog 19 (`InstantMessageDialog.MessageFromObject`,
//! `LSLSystemAPI.cs` 1696), and `UndeliveredMessage` 227 sends the sender nothing
//! but dialog 0, so the door's own path can only ever prove the notice's absence.
//! `the_sender_is_told_what_the_store_answered` therefore drives a recorded
//! dialog-0 case through [`undeliverable`], the handler the door's offline thread
//! calls, and reads the packet off the seated sender's feed against the
//! recording's own `notice=` token. What the script path witnesses of 227 is the
//! other half: the sender **is** seated, with a feed of its own, and dialog 19
//! still sends it nothing. A third arm that told every stored sender about the
//! store's answer puts a packet on that feed and fails here.
//!
//! The **sender's seat**, and with it 229's `FindClient` 158-167, is witnessed
//! only for the row a running region can produce. That walk answers a client for a
//! presence holding the sender's id and **not** a child's, and
//! `ferroan_region::instant_message_door::finds_a_client` is the port's copy of
//! it: the delivery thread calls it over the one seat row a frame answers, and
//! `tests/instant_message_fixtures.rs` reads the same function over the recording's
//! scene list rather than restating it, so the rule cannot drift between the two.
//! Its child and absent rows are not reachable from a running region, and the
//! handler test seats a root for the same reason the script path can only seat a
//! root. A dialog-0 message has one other producer, the bot door
//! (`ferroan_scene::frame::scene_bot_actions`' `SendInstantMessageForBot` body),
//! and that door's own gate — `bot_door_gate` and then the record and presence
//! reads in `SendInstantMessageForBot` — refuses a sender holding no bot record or
//! no presence, so nothing is raised for one; and a sender who could be a child or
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
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use ferroan_config::Config;
use ferroan_protocol::msgs::ImprovedInstantMessage;
use ferroan_region::config::RegionConfig;
use ferroan_region::grid::PresenceClient;
use ferroan_region::grid_send::{GridSendRoute, GridSendSettings};
use ferroan_region::instant_message_door::{OfflineArm, ScriptInstantMessage, undeliverable};
use ferroan_region::offline_message::{OFFLINE_MODULE, OfflineMessages};
use ferroan_scene::instant_message::OutboundMessage;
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

/// The recipient who **is** here, for the test that holds a store open and watches
/// a local delivery go past it (Q869). A `Uuid` and not a `u128` because the
/// script's own key is it, as `ABSENT`'s is.
const SEATED: Uuid = Uuid::from_u128(0x869_0003);

/// The script the store-pending test starts: one call to a recipient who is not
/// here and one to a recipient who is, in that order.
///
/// The order is the point. The frame queues both and the delivery thread takes
/// them in order, so the first is handed to the offline worker and its store is
/// held, and the second is a local delivery that a single worker over both halves
/// of the door would have had to reach only after the first one's reply — which
/// is not what `MessageTransferModule.cs` 168 before 463 does.
fn source_two() -> String {
    format!(
        "default {{\n    state_entry() {{\n        llInstantMessage(\"{ABSENT}\", \"{TEXT}\");\n        \
         llInstantMessage(\"{SEATED}\", \"{TEXT}\");\n    }}\n}}\n"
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
        owner_changed: false,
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
    let pose = Presence {
        position: POSITION,
        rotation: [0.0, 0.0, 0.0, 1.0],
        velocity: [0.0, 0.0, 0.0],
        control_flags: 0,
        draw_distance: 255.0,
    };
    frame
        .attach(
            agent,
            ViewerLink {
                feed: Arc::clone(feed),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                circuit_open: Arc::new(AtomicBool::new(true)),
                look: Arc::new(AvatarLook {
                    outfit: Default::default(),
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
        .post_login(agent, pose, Uuid::nil())
        .unwrap()
        .wait()
        .await
        .unwrap();
    // The arrival, and not the login alone: `Request::Pose` writes the pin's
    // constructor flag and leaves the presence a child until `CompleteMovement`
    // clears it (`frame.rs` 15747 and `arrive_at_rest`), so a seated viewer here is
    // a child to 158-167's `FindClient` and 229 refuses to tell them anything. The
    // door's own delivery path reads only `is_none` and never sees the difference;
    // the notice does, and `grid_instant_message.rs` 980-986 seats its recipient
    // through the same three calls.
    frame
        .arrive(agent, pose, [1.0, 0.0, 0.0])
        .unwrap()
        .wait()
        .await
        .unwrap();
}

/// One loopback service the tests stand up in place of a grid service: a
/// listener on `:0` that answers every request with `reply`, keeps every request
/// body it is sent, and runs on its own thread until [`Service::dispose`].
///
/// The shape is `tools/instant-message-oracle`'s `StoreProbe` and the fixture
/// test's, for the same reason: the pin's `MakeRequest` 162-176 is synchronous and
/// blocks its caller, so the service listens on another thread. `TcpListener`
/// carries no read timeout, so it is set non-blocking and a plain `accept` cannot
/// park the thread past the join; each accepted stream goes back to blocking with
/// a read timeout, so a client that connects and says nothing cannot hold it
/// either.
///
/// `gate` is `Some` only for a service a test wants to **hold**: the thread waits
/// for it before writing each reply, so the region can be watched with a call
/// still pending (Q869). `None` answers at once.
struct Service {
    url: String,
    log: Arc<Mutex<Log>>,
    stop: Arc<AtomicBool>,
    gate: Option<Arc<AtomicBool>>,
    thread: JoinHandle<()>,
}

/// What one service has taken: the requests it accepted and the bodies of the
/// ones it could read.
///
/// Both go up in the one critical section and never apart, and that is the whole
/// of the design (Q964). A test waits for one witness and reads the other —
/// [`Service::calls`] before [`Service::bodies`], and [`Service::bodies`] before
/// [`Service::calls`] — so published as two, each order leaves a window in which
/// the first is up and the second is not and the test reads the empty side. A
/// count that can be read without the log beside it is a count a reader can be
/// ahead of.
struct Log {
    calls: usize,
    bodies: Vec<String>,
}

impl Service {
    fn calls(&self) -> usize {
        self.log.lock().unwrap().calls
    }

    /// Every body the service has read, in the order it read them.
    fn bodies(&self) -> Vec<String> {
        self.log.lock().unwrap().bodies.clone()
    }

    /// Let a held service's replies through. A service that was never held
    /// answers at once and this does nothing.
    fn release(&self) {
        if let Some(gate) = &self.gate {
            gate.store(true, Ordering::SeqCst);
        }
    }

    fn dispose(self) {
        self.stop.store(true, Ordering::SeqCst);
        // Opened as well as stopped, so a test that forgot to release cannot
        // leave the thread waiting inside a reply it will never write.
        self.release();
        self.thread.join().unwrap();
    }
}

fn listen(reply: String, gate: Option<Arc<AtomicBool>>) -> Service {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    // Non-blocking, because `TcpListener` carries no read timeout and a plain
    // `accept` would park the thread past `dispose`, which joins.
    listener.set_nonblocking(true).unwrap();
    let log = Arc::new(Mutex::new(Log {
        calls: 0,
        bodies: Vec::new(),
    }));
    let stop = Arc::new(AtomicBool::new(false));
    // `gate` goes into the closure by move, so the field at the end of this
    // function takes its own handle on the same flag.
    let held = gate.clone();
    let (taken, halted) = (Arc::clone(&log), Arc::clone(&stop));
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
            // The read runs outside the lock: it waits on a socket for up to the
            // ten seconds above, and the log is held for a push and an increment.
            let text = request_body(&mut stream);
            // The body and the count that stands for it go up in the one critical
            // section, and not one after the other: a test waits for one witness
            // and reads the other, in either direction, so published apart each
            // order leaves a window in which the test reads the side that has not
            // landed yet (Q964).
            let mut log = taken.lock().unwrap();
            if let Some(text) = text {
                log.bodies.push(text);
            }
            // A connection whose body could not be read is still a request this
            // service took, and the count has always counted it.
            log.calls += 1;
            drop(log);
            // A held service answers nothing until the test releases it, which
            // is the whole point of holding it: the region's caller is blocked
            // inside the request and can be watched doing something else.
            if let Some(gate) = &held {
                while !halted.load(Ordering::SeqCst) && !gate.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            if halted.load(Ordering::SeqCst) {
                continue;
            }
            let _ = write_reply(&mut stream, &reply);
        }
    });
    Service {
        url,
        log,
        stop,
        gate,
        thread,
    }
}

/// The store the arm posts to: a loopback listener that keeps every request body
/// it is sent and answers each with the reply the pinned service answers for a
/// message it saved.
struct StoreProbe {
    service: Service,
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
        Self {
            service: listen(reply.to_owned(), None),
        }
    }

    /// A store that takes every request and answers none until
    /// [`StoreProbe::release`], so a test can watch what the region does while a
    /// store call is still pending (Q869).
    fn held() -> Self {
        Self {
            service: listen(SAVED.to_owned(), Some(Arc::new(AtomicBool::new(false)))),
        }
    }

    fn url(&self) -> &str {
        &self.service.url
    }

    /// The `[Messaging]` section the pin's `Initialise` 50-81 reads and the one
    /// [`OfflineMessages::from_config`] reads off the same keys: the module name
    /// and the URL this probe answers on.
    fn settings(&self) -> Config {
        Config::parse(&format!(
            "[Messaging]\nOfflineMessageModule={module}\nOfflineMessageURL={url}\n",
            module = OFFLINE_MODULE,
            url = self.url(),
        ))
        .unwrap()
    }

    fn posts(&self) -> usize {
        self.service.calls()
    }

    fn bodies(&self) -> Vec<String> {
        self.service.bodies()
    }

    fn release(&self) {
        self.service.release();
    }

    fn dispose(self) {
        self.service.dispose();
    }
}

/// The presence service the arm's confirmation asks (Q869): the same loopback
/// shape over the reply `PresenceServicesConnector.GetAgents` 302-363 decodes.
///
/// `tools/instant-message-oracle`'s offline cases never reach this — its scene
/// registers an `IPresenceService` whose `GetAgents` answers `null`
/// (`Program.cs` 637-651), which is the confirmed-absent path below — so the
/// online half has no recorded case and is stood up here instead, over the row
/// shape `fixtures/http-status/presence-getagents-200.json` records.
struct PresenceProbe {
    service: Service,
}

/// The row `GetAgents` answers for an agent the grid holds, in the shape
/// `PresenceServicesConnector.cs` 302-363 decodes and `fixtures/http-status/
/// presence-getagents-200.json` records: one `presence0` list entry carrying the
/// agent's id and the region they are in. A `RegionID` of `UUID.Zero` is the
/// agent with no region, which `PresenceClient`'s row leaves nil and which
/// `online_elsewhere` reads as no region of its own.
fn online_reply(region: Uuid) -> String {
    format!(
        "<?xml version=\"1.0\"?><ServerResponse><presence0 type=\"List\">\
         <UserID>00000000-0000-4000-8000-000000000001</UserID>\
         <RegionID>{region}</RegionID>\
         </presence0></ServerResponse>"
    )
}

impl PresenceProbe {
    /// A service holding the recipient in a region of its own: the pin's
    /// `upd != null` at `MessageTransferModule.cs` 519-549, whose message goes
    /// over the grid and whose outcome here is unknown, so the store is untouched.
    ///
    /// Its reply is held until [`PresenceProbe::release`], and that is what makes
    /// the store's count a witness rather than a race: the lookup at 519 is in
    /// flight, so a region that stored before asking has already stored by the
    /// time the test reads it.
    fn online(region: Uuid) -> Self {
        Self {
            service: listen(online_reply(region), Some(Arc::new(AtomicBool::new(false)))),
        }
    }

    /// A service answering an empty list: the `upd == null` at 544-549, which is
    /// the pin's one confirmed undeliverable and the only answer it stores on.
    fn absent() -> Self {
        Self {
            service: listen(
                "<?xml version=\"1.0\"?><ServerResponse></ServerResponse>".to_owned(),
                None,
            ),
        }
    }

    /// Let a held service's replies through.
    fn release(&self) {
        self.service.release();
    }

    fn url(&self) -> &str {
        &self.service.url
    }

    fn calls(&self) -> usize {
        self.service.calls()
    }

    /// The form the arm posted, so the test can read which agent it asked about.
    fn bodies(&self) -> Vec<String> {
        self.service.bodies()
    }

    fn dispose(self) {
        self.service.dispose();
    }
}

/// The region the presence probe answers with: a region of this one's grid that
/// is not this one, which is what arm 2 would have sent over.
const REMOTE_REGION: Uuid = Uuid::from_u128(0x869_0030);

/// The arm the door runs over these two services: the store `startup.rs` builds
/// off the probe's ini and the presence connector over the other probe's URL, on
/// this test's own runtime.
///
/// The runtime is multi-threaded and held, as the region's is: the two threads the
/// door spawns are not async contexts, so `store` and the presence lookup each run
/// through `Handle::block_on`.
fn offline_arm(settings: &Config, presence: &PresenceProbe) -> OfflineArm {
    OfflineArm::new(
        OfflineMessages::from_config(settings, tokio::runtime::Handle::current())
            .unwrap()
            .expect("the ini selects the offline module and gives it a URL"),
        // The ini names no transfer module, which is the ordinary grid's
        // absent-key default; the hypergrid selection is the test below's and
        // it builds its arm through the production constructor.
        false,
        PresenceClient::new(presence.url()),
        tokio::runtime::Handle::current(),
    )
}

/// The `RegionConfig` the production constructor reads: the ini shape
/// `region_inbound_fuzz.rs`'s own tests build — one `from_configs` reads and
/// nothing binds — over this test's presence probe, with the `[Messaging]`
/// section the caller chooses. The arm the hypergrid test builds comes through
/// [`OfflineArm::from_config`] and not [`OfflineArm::new`], because which of
/// the pin's two transfer modules the region runs is read off that ini inside
/// the constructor `startup.rs` calls.
fn arm_config(messaging: &str, presence: &str) -> RegionConfig {
    let server = Config::parse(&format!(
        "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
         [GridService]\nGridServerURI=http://127.0.0.1:9000\n\
         [PresenceService]\nPresenceServerURI={presence}\n\
         [GridUserService]\nGridUserServerURI=http://127.0.0.1:9000\n\
         [Map]\nGenerateMaptiles=false\n\
         [Messaging]\n{messaging}"
    ))
    .expect("the fixture ini parses");
    let regions = Config::parse(
        "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000002\n\
         Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
         ExternalHostName=127.0.0.1\n",
    )
    .expect("the fixture regions parse");
    RegionConfig::from_configs(&server, &regions).expect("the region config builds")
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
    let presence = PresenceProbe::absent();
    let frame = region().await;
    let sender_feed = frame.new_feed();
    // The sender is here and the recipient is not: 229's `FindClient` would find
    // the sender, and 227's dialog test is what keeps the notice from going.
    seat(&frame, Uuid::from_u128(SENDER), &sender_feed).await;

    // The same entry the region start runs, with the arm `startup.rs` builds and
    // hands to it. The runtime is this test's own and multi-threaded, as the
    // region's is: the delivery threads are not async contexts, so `store` and the
    // presence lookup each run through a held handle.
    let arm = offline_arm(&probe.settings(), &presence);
    let mut route = ScriptInstantMessage::install(&frame, None, Some(arm))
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
    assert!(!route.is_open(), "close joined both delivery threads");
    drop(sender_feed);
    // After the join: the delivery thread is the only caller of either service,
    // and disposing a listener under it would leave a request without an answer.
    presence.dispose();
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
    let presence = PresenceProbe::absent();
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, Uuid::from_u128(SENDER), &feed).await;

    let arm = offline_arm(&probe.settings(), &presence);
    let mut route = ScriptInstantMessage::install(&frame, None, Some(arm))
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
    presence.dispose();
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
        probe.url()
    ))
    .unwrap();
    // The selection gate, which is the whole of `OfflineArm::from_config`'s
    // `None` branch: it answers `None` when the store is `None`, and `startup.rs`
    // passes that straight to `install`. Building a `RegionConfig` here would need
    // every key `from_configs` requires to prove a branch this one line answers.
    let offline = OfflineMessages::from_config(&config, tokio::runtime::Handle::current()).unwrap();
    assert!(
        offline.is_none(),
        "the core module's name selects no V2 module (55-56)"
    );
    let mut route = ScriptInstantMessage::install(&frame, None, None)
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

/// Start the region's one stored script and wait for it to run, which is what
/// puts a message through the door.
async fn start_script(frame: &Arc<TerrainFrame>, source: &str) {
    let sink: RegionSink = Box::new(|_note| {});
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(ITEM),
                part_id: Uuid::from_u128(PRIM),
                asset_id: Uuid::nil(),
            },
            source.as_bytes(),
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
}

/// Wait until a presence service has taken `count` requests **and read a body
/// out of each**, and say whether it did. True at the deadline is not a failure on
/// its own: the caller decides which of its two answers waits for a lookup that
/// may never come.
///
/// The body is waited for and not only the count, because [`listen`] takes a
/// request when it accepts the stream and records what it read afterwards, so a
/// caller that waits on the count alone can read [`PresenceProbe::bodies`] in the
/// window between the two and find an empty list. The window is real and the
/// loaded-host order is the common one: the serving thread is descheduled inside
/// `request_body`, the waiting task wakes on the count first, and an assertion on
/// the first body then reads `None` and fails naming a cause — the sender rather
/// than the recipient — the run never had. Q907's gate lost `cargo xtask check`
/// to exactly that, at a tip whose own code the merge had not touched.
async fn wait_for_lookups(presence: &PresenceProbe, count: usize, deadline: Instant) -> bool {
    let settled = || presence.calls() >= count && presence.bodies().len() >= count;
    while Instant::now() < deadline && !settled() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    settled()
}

/// One recorded case, read out of `cases.json`.
fn recorded_case(id: &str) -> Value {
    let cases: Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("cases.json")).unwrap()).unwrap();
    cases
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["id"].as_str() == Some(id))
        .unwrap_or_else(|| panic!("the recording carries no case {id}"))
        .clone()
}

/// The reply the recording's store answered this case with: the case's own
/// `reply` where it carries one, and the pin's saved reply where it does not,
/// which is every case but the refused and the two `false` ones.
fn recorded_reply(id: &str) -> String {
    recorded_case(id)["reply"]
        .as_str()
        .unwrap_or(SAVED)
        .to_owned()
}

/// The message the pin raised for a recorded case, as the port's handler takes
/// it: the `UndeliverableMessage` 206-241 carries, field for field out of the
/// case rather than out of literals this file wrote.
fn recorded_outbound(id: &str) -> OutboundMessage {
    let fields = &recorded_case(id)["fields"];
    let text = |name: &str| {
        fields[name]
            .as_str()
            .unwrap_or_else(|| panic!("the case records no {name}"))
            .to_owned()
    };
    let uuid = |name: &str| {
        Uuid::parse_str(&text(name))
            .unwrap_or_else(|error| panic!("the case's {name} is not a UUID: {error}"))
    };
    let byte = |name: &str| {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(text(name))
            .unwrap_or_else(|error| panic!("the case's {name} is not base64: {error}"));
        *bytes.first().unwrap_or(&0)
    };
    OutboundMessage {
        from_agent_id: uuid("from_agent_id"),
        from_agent_name: text("from_agent_name"),
        to_agent_id: uuid("to_agent_id"),
        dialog: byte("dialog"),
        from_group: text("from_group") == "TRUE",
        message: text("message"),
        im_session_id: uuid("im_session_id"),
        offline: byte("offline"),
        position: [
            text("position_x").parse().unwrap(),
            text("position_y").parse().unwrap(),
            text("position_z").parse().unwrap(),
        ],
        binary_bucket: base64::engine::general_purpose::STANDARD
            .decode(text("binary_bucket"))
            .unwrap(),
        parent_estate_id: text("parent_estate_id").parse().unwrap(),
        region_id: uuid("region_id"),
        timestamp: text("timestamp").parse().unwrap(),
    }
}

/// The recorded `notice=` token of a case as pairs, in the order the pin's own
/// line writes them, and without its last one.
///
/// `stamp=clock` is the one token neither side reproduces: `GridInstantMessage.cs`
/// 101-102 stamps the clock and the recording names the branch rather than the
/// second, exactly as the `deliver` kind's `stamp` does. What the packet's own
/// timestamp is bounded against is the run's wall clock, in the test below.
///
/// `message` is the one value carrying a space of its own, so the token is cut at
/// ` message=` and at the trailing ` stamp=` and the two halves are read
/// differently rather than the whole being split on spaces.
fn recorded_notice(id: &str) -> Vec<(String, String)> {
    let line = recorded_line(id);
    let token = line
        .split_once(" notice=")
        .unwrap_or_else(|| panic!("the recorded line carries no notice: {line}"))
        .1;
    assert_ne!(
        token, "none",
        "the recording tells the sender nothing for {id}, so this case proves \
         nothing about the notice"
    );
    let (head, rest) = token
        .split_once(" message=")
        .unwrap_or_else(|| panic!("the notice for {id} carries no message"));
    let (message, stamp) = rest
        .rsplit_once(" stamp=")
        .unwrap_or_else(|| panic!("the notice for {id} carries no stamp"));
    assert_eq!(
        stamp, "clock",
        "the recording for {id} stamps its notice with anything but the clock"
    );
    let mut pairs: Vec<(String, String)> = head
        .split(' ')
        .map(|part| {
            let (key, value) = part
                .split_once('=')
                .unwrap_or_else(|| panic!("the notice for {id} carries no = in {part}"));
            (key.to_owned(), value.to_owned())
        })
        .collect();
    pairs.push(("message".to_owned(), message.to_owned()));
    pairs
}

/// A packet's text field without the NUL `LLClientView.cs` 1206 and 1211 append.
/// The recording's token is the text and not the bytes.
fn packet_text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .rposition(|byte| *byte != 0)
        .map_or(0, |last| last + 1);
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// The notice's pairs as the region posted them, read off the packet a seated
/// sender received and not off `notice()`'s return: the packet is what reached
/// them, and a handler that swapped the two ids, dropped the NUL handling or sent
/// to a third agent reads differently here.
fn notice_pairs(message: &ImprovedInstantMessage) -> Vec<(String, String)> {
    let (agent, block) = (&message.agent_data, &message.message_block);
    let position = block.position.to_array();
    vec![
        ("from".to_owned(), agent.agent_id.to_string()),
        ("to".to_owned(), block.to_agent_id.to_string()),
        ("session".to_owned(), block.id.to_string()),
        ("name".to_owned(), packet_text(&block.from_agent_name)),
        ("dialog".to_owned(), block.dialog.to_string()),
        (
            "group".to_owned(),
            if block.from_group { "TRUE" } else { "FALSE" }.to_owned(),
        ),
        ("offline".to_owned(), block.offline.to_string()),
        ("estate".to_owned(), block.parent_estate_id.to_string()),
        ("region".to_owned(), block.region_id.to_string()),
        (
            "pos".to_owned(),
            format!("{},{},{}", position[0], position[1], position[2]),
        ),
        (
            "bucket".to_owned(),
            if block.binary_bucket.is_empty() {
                "-".to_owned()
            } else {
                base64::engine::general_purpose::STANDARD.encode(&block.binary_bucket)
            },
        ),
        ("message".to_owned(), packet_text(&block.message)),
    ]
}

/// The instant message a feed holds within a window, read from a thread outside
/// the runtime: the notice is posted by `undeliverable` on the calling thread and
/// the feed is a queue, so no runtime is needed to pump it.
fn packet_within(feed: &ViewerFeed, window: Duration) -> Option<AvatarPacket> {
    let deadline = Instant::now() + window;
    while Instant::now() < deadline {
        for packet in feed.take_avatar_packets(64) {
            if matches!(packet, AvatarPacket::InstantMessage(_)) {
                return Some(packet);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

/// The pin's question, asked before anything is stored, over both of its answers.
///
/// `MessageTransferModule.cs` 519 looks the recipient up in the presence service,
/// and the store hangs off the three outcomes that are **confirmed** undeliverable
/// — `upd == null` at 547, an unknown region at 594-595, a recursion back to a
/// tried region at 537-540 — and not off 578's `result(true)`, which answers a
/// successful grid send and raises no `UndeliverableMessage` at all. Q869's first
/// cut asked neither question: a local seat miss put the message straight into the
/// offline database, so a recipient the grid held spent one of their limited
/// slots on a message that was already on its way.
///
/// The first phase holds the presence service open, which is the one moment such a
/// cut cannot hide: the lookup is in flight, so a region that stored before asking
/// has already stored. The second phase answers the same lookup with an empty list
/// and waits for the post, so the two counts are read at the same point in the same
/// handler and the pair is the FIX's, not two tests that happen to agree.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_a_confirmed_undeliverable_recipient_is_stored() {
    // The recipient the grid holds: 519's `upd != null`, whose message goes over
    // the grid from 578 and raises no event.
    let store = StoreProbe::new();
    let presence = PresenceProbe::online(REMOTE_REGION);
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, Uuid::from_u128(SENDER), &feed).await;
    let arm = offline_arm(&store.settings(), &presence);
    let mut route = ScriptInstantMessage::install(&frame, None, Some(arm))
        .await
        .expect("the door installs on a running region");
    start_script(&frame, &source()).await;

    assert!(
        wait_for_lookups(&presence, 1, Instant::now() + Duration::from_secs(30)).await,
        "the arm never asked the presence service about the recipient"
    );
    let asked = presence.bodies();
    assert!(
        asked
            .first()
            .is_some_and(|body| body.contains(&ABSENT.to_string())),
        "the lookup asked about the recipient at 519 and not about the sender; \
         the service had taken {} requests and read {} bodies out of them",
        presence.calls(),
        asked.len()
    );
    assert_eq!(
        store.posts(),
        0,
        "the lookup is in flight, so a region that stored without asking has \
         already stored: 519's `upd != null` leaves the store untouched"
    );

    // Let the held lookup answer and then join, so the second count is not a race:
    // the worker is done with its only message.
    presence.release();
    route.close();
    assert_eq!(
        store.posts(),
        0,
        "nothing was stored once the lookup had answered either"
    );
    assert!(
        message_within(&feed, Duration::from_millis(200))
            .await
            .is_none(),
        "a recipient the grid holds is told nothing by this region"
    );
    drop(feed);
    presence.dispose();
    store.dispose();

    // The confirmed-absent recipient: the same handler over a service answering an
    // empty list, which is 544-549's `upd == null` and the one answer the pin
    // stores on. The first test in this file carries the thirteen fields; this is
    // the count beside the phase above.
    let store = StoreProbe::new();
    let presence = PresenceProbe::absent();
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, Uuid::from_u128(SENDER), &feed).await;
    let arm = offline_arm(&store.settings(), &presence);
    let mut route = ScriptInstantMessage::install(&frame, None, Some(arm))
        .await
        .expect("the door installs on a running region");
    start_script(&frame, &source()).await;

    let body = wait_for_post(&store, Instant::now() + Duration::from_secs(30))
        .await
        .unwrap_or_else(|| {
            panic!(
                "the store took no request: undelivered={}",
                route.undelivered()
            )
        });
    assert_eq!(
        raw(&body, "ToAgentID"),
        ABSENT.to_string(),
        "the message the lookup found nobody for is the one stored"
    );
    assert_eq!(presence.calls(), 1, "one lookup, one store");
    assert_eq!(store.posts(), 1, "a confirmed undeliverable is stored once");

    route.close();
    drop(feed);
    presence.dispose();
    store.dispose();
}

/// The hypergrid selection over the same seat-missed recipient, three ways: with
/// the route `startup.rs` builds, without it, and then the ordinary module
/// without it.
///
/// Q869's review-fix round found the ordinary grid's confirmation applied to both
/// transfer modules: `HGMessageTransferModule.SendInstantMessage` (125-204)
/// decides the recipient's grid at 173 — `foreigner =
/// !UserManagementModule.IsLocalGridUser(toAgentID)` — and raises the
/// undeliverable event at 199-200 only after a **failed** send to a local-grid
/// user, so even a failed send to a foreign user produces zero stores; a foreign
/// recipient could spend a local offline slot on a message the home grid was
/// still routing.
///
/// The first phase is the one Q944's review-fix round changed, and the change is
/// its point. This test used to install no route and assert that a hypergrid
/// region stores nothing, on the ground that with arm 2 absent the routing outcome
/// is unknown for every recipient. That ground is true of the arm and false of a
/// region: `startup.rs` 845 builds the route wherever `[Messaging]` names either
/// transfer module, so every region this selection describes has one, the route
/// reads the locality at 173 and the placement at 519, and a recipient it could
/// not resolve reaches `HandleUndeliverableMessage` 186-205 exactly as the
/// ordinary module's does. One store, and the presence service asked once — by the
/// route, and not a second time by the arm.
///
/// The second phase keeps the arm on its own, which is the answer Q869 proved and
/// the one no region now reaches: with no route installed the delivery thread hands
/// the message over directly, the arm's hypergrid return answers before the gate
/// and the lookup, and nothing is stored and nothing looked up.
///
/// The third phase is Q869's ordinary answer, unchanged: the ini names no transfer
/// module — the pin's absent-key default, which `MessageTransferModule`'s own
/// `Initialise` 70-88 selects — and the confirmed-absent recipient is stored once,
/// the 519 lookup having answered first. The ordinary module **with** the route is
/// `tests/instant_message_door.rs`'s first joined case.
///
/// The expectations are the pin's and not this file's: `MessageTransferModule.cs`
/// 531-549 and 589-600 end in `HandleUndeliverableMessage` 186-205 at Pin10
/// 7dbaf74dd6d4c520d31875b7e37a31fade29323a, `HGMessageTransferModule.cs` 199-200
/// with 201-202 is the hypergrid pair, and `MessageTransferModule.cs` 519 with
/// 544-549 is the ordinary confirmation the test above witnesses over the same two
/// probes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hypergrid_selection_stores_once_the_route_is_installed_and_nothing_without_it() {
    // The hypergrid phase, with the route, through the production constructor.
    let store = StoreProbe::new();
    let presence = PresenceProbe::absent();
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, Uuid::from_u128(SENDER), &feed).await;
    let config = arm_config(
        &format!(
            "OfflineMessageModule={module}\nMessageTransferModule=HGMessageTransferModule\n\
             OfflineMessageURL={url}\n",
            module = OFFLINE_MODULE,
            url = store.url(),
        ),
        presence.url(),
    );
    let arm = OfflineArm::from_config(&config, tokio::runtime::Handle::current())
        .expect("the hypergrid ini reads")
        .expect("the hypergrid ini selects the V2 module and gives it a URL");
    // The route `startup.rs` 845 builds from this same ini, over the same two
    // service URIs. Its grid URI is a port nothing listens on and is never
    // reached: 519's lookup answers no row, so 534-541 has no region to read a
    // server for and the event is raised before 553-556 is asked.
    let grid_route = GridSendRoute::build(GridSendSettings {
        grid_server_uri: config.grid_server_uri.clone(),
        presence_server_uri: config.presence_server_uri.clone(),
        user_account_server_uri: config.user_account_server_uri.clone(),
        scope_id: config.scope_id,
        message_key: config.messaging.message_key.clone(),
        hypergrid: config.hypergrid_transfer,
    });
    let mut route = ScriptInstantMessage::install(&frame, Some(grid_route), Some(arm))
        .await
        .expect("the door installs on a running region");
    start_script(&frame, &source()).await;

    // The seat miss was counted and handed to the route, so the phase is testing
    // the join and not an unselected module: the count is the delivery thread's
    // and rises however the route and the arm answer.
    let deadline = Instant::now() + Duration::from_secs(60);
    while route.undelivered() < 1 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        route.undelivered(),
        1,
        "the message reached the route: the seat miss was counted and handed over"
    );
    wait_for_post(&store, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the hypergrid region stores the recipient it could not resolve");
    assert_eq!(store.posts(), 1, "one lookup, one store");
    assert_eq!(
        presence.calls(),
        1,
        "the route asked 519's question and the arm reached from the event asked \
         it nothing: the route had already answered it"
    );
    assert!(
        message_within(&feed, Duration::from_millis(200))
            .await
            .is_none(),
        "dialog 19 is not 227's notice, so the sender is told nothing"
    );

    route.close();
    drop(feed);
    presence.dispose();
    store.dispose();

    // The hypergrid phase with no route: the arm on its own, and the answer Q869
    // proved. No region reaches it — `startup.rs` builds the route wherever the
    // key names either module — and it is kept because the arm's hypergrid return
    // is the one place that answer is written, and because a second hand beside
    // the send is what Q944's review found storing a delivered message.
    let store = StoreProbe::new();
    let presence = PresenceProbe::absent();
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, Uuid::from_u128(SENDER), &feed).await;
    let config = arm_config(
        &format!(
            "OfflineMessageModule={module}\nMessageTransferModule=HGMessageTransferModule\n\
             OfflineMessageURL={url}\n",
            module = OFFLINE_MODULE,
            url = store.url(),
        ),
        presence.url(),
    );
    let arm = OfflineArm::from_config(&config, tokio::runtime::Handle::current())
        .expect("the hypergrid ini reads")
        .expect("the hypergrid ini selects the V2 module and gives it a URL");
    let mut route = ScriptInstantMessage::install(&frame, None, Some(arm))
        .await
        .expect("the door installs on a running region");
    start_script(&frame, &source()).await;

    let deadline = Instant::now() + Duration::from_secs(60);
    while route.undelivered() < 1 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        route.undelivered(),
        1,
        "the message reached the arm: the seat miss was counted and handed over"
    );
    // The window is the store's own round trip plus a margin, as the sibling
    // tests take it: a region that stored anyway would have posted long before
    // it closed.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(
        store.posts(),
        0,
        "HGMessageTransferModule's 199-200 raises the offline event only after a \
         failed send to a local-grid user, and arm 2 is not installed: the routing \
         outcome is unknown and a foreign recipient spends no local slot"
    );
    assert_eq!(
        presence.calls(),
        0,
        "the HG module never asks the presence service in SendInstantMessage — it \
         reads user management at 173 — and with the outcome unknown there is no \
         question for the ordinary grid's 519 lookup either"
    );
    assert!(
        message_within(&feed, Duration::from_millis(200))
            .await
            .is_none(),
        "nothing is stored, so 227 sends the sender nothing"
    );

    route.close();
    drop(feed);
    presence.dispose();
    store.dispose();

    // The ordinary grid behavior, through the same constructor: the same
    // region, the same script and the same probes, with the ini naming no
    // transfer module — the pin's absent-key default, which
    // `MessageTransferModule`'s own `Initialise` 70-88 selects — and the
    // confirmed-absent recipient is stored once, the 519 lookup having
    // answered first.
    let store = StoreProbe::new();
    let presence = PresenceProbe::absent();
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, Uuid::from_u128(SENDER), &feed).await;
    let config = arm_config(
        &format!(
            "OfflineMessageModule={module}\nOfflineMessageURL={url}\n",
            module = OFFLINE_MODULE,
            url = store.url(),
        ),
        presence.url(),
    );
    let arm = OfflineArm::from_config(&config, tokio::runtime::Handle::current())
        .expect("the ordinary ini reads")
        .expect("the ordinary ini selects the V2 module and gives it a URL");
    let mut route = ScriptInstantMessage::install(&frame, None, Some(arm))
        .await
        .expect("the door installs on a running region");
    start_script(&frame, &source()).await;

    wait_for_post(&store, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the ordinary grid stores the confirmed undeliverable recipient");
    assert_eq!(store.posts(), 1, "one lookup, one store");
    assert_eq!(presence.calls(), 1, "the 519 lookup ran before the store");

    route.close();
    drop(feed);
    presence.dispose();
    store.dispose();
}

/// A local message arrives while a store call is still pending.
///
/// Q869's first cut ran the store on the delivery thread, so one unresponsive
/// offline service held every other message's delivery behind it — the review held
/// a store open for two seconds and the recipient's feed stayed empty — and once
/// the door's queue filled, later local messages were dropped at the same place.
/// The pin does not serialise the two halves: it answers a local instant message at
/// `MessageTransferModule.cs` 168 and only then enqueues the grid send at 463, and
/// `HandleUndeliverableMessage` 186-205 runs on the worker that took the message.
///
/// The store here takes the request and answers nothing until the test releases
/// it, so the offline worker is parked inside the call for the whole window: under
/// the first cut the seated recipient's message would have waited behind it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_local_message_arrives_while_a_store_is_pending() {
    let store = StoreProbe::held();
    let presence = PresenceProbe::absent();
    let frame = region().await;
    let sender_feed = frame.new_feed();
    let seated_feed = frame.new_feed();
    seat(&frame, Uuid::from_u128(SENDER), &sender_feed).await;
    seat(&frame, SEATED, &seated_feed).await;
    let arm = offline_arm(&store.settings(), &presence);
    let mut route = ScriptInstantMessage::install(&frame, None, Some(arm))
        .await
        .expect("the door installs on a running region");
    // The undeliverable one first, so the offline worker takes it and parks in the
    // store call before the deliverable one is queued.
    start_script(&frame, &source_two()).await;

    wait_for_post(&store, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the store took no request, so nothing was pending to wait behind");

    let Some(AvatarPacket::InstantMessage(message)) =
        message_within(&seated_feed, Duration::from_secs(10)).await
    else {
        panic!("the seated recipient's message waited behind the pending store call");
    };
    assert_eq!(
        message.message_block.to_agent_id, SEATED,
        "the packet is the seated recipient's and not the undeliverable one's"
    );
    assert_eq!(
        message.message_block.dialog, 19,
        "InstantMessageDialog.MessageFromObject (LSLSystemAPI.cs 1696)"
    );

    store.release();
    route.close();
    // Dialog 19, so 227 sends the sender nothing even once the store answered.
    assert!(
        message_within(&sender_feed, Duration::from_secs(3))
            .await
            .is_none()
    );
    drop(sender_feed);
    drop(seated_feed);
    presence.dispose();
    store.dispose();
}

/// The notice the pin's 227-241 sends, read off the seated sender's feed and
/// compared against the recording's own line, for both of the store's answers.
///
/// Q869's first cut could not be checked for this, and the review said so: every
/// message a running region produces through the script door is dialog 19, which
/// 227 answers with nothing, so a handler that sent the notice to the wrong agent
/// passed every test in the file. Changing the delivery target from the sender to
/// the absent recipient left all four fixture and running-region tests green.
///
/// The event is driven through [`undeliverable`], the production handler the door's
/// offline thread calls, over a recorded case and a dialog 227 does send for. It
/// runs on a plain test thread and not inside a runtime, as the door's own worker
/// does: 229's `FindClient` is read through `blocking_wait`, and the runtime is
/// held as a handle so the two `block_on`s inside the handler have a thread outside
/// them to run on. The viewer's outbound transport is not involved — the pin's
/// notice is a `SendInstantMessage` to a client in the region.
#[test]
fn the_sender_is_told_what_the_store_answered() {
    for case in ["off-agent-saved", "off-agent-refused"] {
        notice_for_a_recorded_case(case);
    }
}

/// One recorded case through the production handler, and the sender's feed read
/// for what the store's answer told them.
fn notice_for_a_recorded_case(case: &str) {
    // A runtime of this test's own, held as a handle and never entered: the
    // handler blocks the current thread inside it, twice, and `region` and `seat`
    // need it driven while that happens.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let handle = runtime.handle().clone();

    let store = StoreProbe::with_reply(&recorded_reply(case));
    let presence = PresenceProbe::absent();
    let frame = handle.block_on(region());
    let feed = frame.new_feed();
    let message = recorded_outbound(case);
    // 229's `FindClient` finds the sender, so the sender is seated under the id
    // the recording carries and not under one this file chose.
    handle.block_on(seat(&frame, message.from_agent_id, &feed));

    let arm = OfflineArm::new(
        OfflineMessages::from_config(&store.settings(), handle.clone())
            .unwrap()
            .expect("the ini selects the offline module and gives it a URL"),
        // The ini names no transfer module, so this is the ordinary grid's
        // arm and the 519 lookup below is the pin's question.
        false,
        PresenceClient::new(presence.url()),
        handle,
    );
    // The stamp is the one field the recording will not give a number for, so it
    // is bounded against the run's own clock and not compared against a token.
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    undeliverable(&arm, &frame, &message);

    let Some(AvatarPacket::InstantMessage(packet)) = packet_within(&feed, Duration::from_secs(10))
    else {
        panic!(
            "the seated sender was told nothing for {case}: the notice's delivery \
             target is not the sender, or the store's answer never reached 227"
        );
    };
    assert_eq!(
        notice_pairs(&packet),
        recorded_notice(case),
        "the notice {case} posted to the sender is not the notice the pin's own \
         line recorded"
    );
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(
        u64::from(packet.message_block.timestamp) >= before
            && u64::from(packet.message_block.timestamp) <= after,
        "the notice's stamp {} is outside the run's {before}..{after}",
        packet.message_block.timestamp
    );
    assert_eq!(
        store.posts(),
        1,
        "the notice and the store are one handler: a notice without a post is 227 \
         running before 208-225"
    );

    drop(feed);
    drop(frame);
    presence.dispose();
    store.dispose();
}
