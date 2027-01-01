// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q847 (row P4.F3.5a): the running region, a real script and a real viewer.
//!
//! Q369 (P4.F3.5) proved the `llInstantMessage` body against the pin's own
//! recording on the frame's request channel (`frame/tests/instant_message_replay.rs`)
//! and installed nothing, so every call in a shipped region returned at the nil
//! door (`docs/found/Q838.md`). This test is the proof this row asks for, and
//! it is deliberately not that test moved: it starts a region the way the
//! region start does, installs the door through the same entry
//! [`ScriptInstantMessage::install`] `startup.rs` calls, starts a real Phlox
//! script on a stored part, and reads the packet off the recipient's own viewer
//! feed. Nothing here calls the door, the frame's handler or
//! `viewer_message` directly — the message the recipient gets arrived because a
//! script said it.
//!
//! Every field the pin's body sets is compared (`LSLSystemAPI.cs` 1688-1708 at
//! Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), against values the rig
//! makes distinct on purpose: the prim's owner is not the recipient, the prim's
//! name is not the message, the region id is not the estate's parent, and the
//! position is not the origin. A handler that read the creator instead of the
//! owner, the item instead of the prim, a constant instead of the loaded region
//! settings, or the frame's own placeholder reads a different value here. The
//! one field no two runs share, the timestamp, is bounded against the wall clock
//! the test read before the start rather than compared to a constant, because
//! `set_wallclock_override` is the frame's own test hook and not part of its
//! public API.
//!
//! The second recipient holds no presence, which is the pin's second and third
//! arm's input. Q847 counted it and dropped it, the hypergrid send and the
//! offline store neither installed (`docs/found/Q847.md`); Q944 (P5.120) gave
//! the second arm the route, and the last case here runs the same script over
//! one, so that message reaches the wire instead of the count. The call is made
//! *first* in every case, so the delivery thread's FIFO order means the
//! recipient's packet is proof it was already counted: nothing arrives for it
//! and `undelivered` reads one.
//!
//! The sink's two answers a running region cannot reach — a full queue and a
//! closed route — are the two unit tests beside
//! `crate::instant_message_door`.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use ferroan_config::Config;
use ferroan_http::xmlrpc::{Call, ReplyBody, XmlValue, parse_call, serialize_reply};
use ferroan_http::{Field, FieldMap, build_xml_response, read_body};
use ferroan_region::config::RegionConfig;
use ferroan_region::grid_send::{
    GridSendJob, GridSendOffRegionDoor, GridSendRoute, GridSendSettings,
};
use ferroan_region::instant_message_door::{OfflineArm, ScriptInstantMessage};
use ferroan_region::offline_message::OFFLINE_MODULE;
use ferroan_scene::instant_message::OutboundMessage;
use ferroan_scene::terse::ViewerFeed;
use ferroan_scene::{
    AvatarLook, AvatarPacket, DeleteRights, EngineLayout, INV_TYPE_LSL, InventoryItem, ObjectGroup,
    ObjectPart, Presence, RegionNote, RegionScriptItem, RegionScriptOutcome, RegionSink,
    TerrainFrame, ViewerLink, blank_part,
};
use uuid::Uuid;

/// The recipient who is here: attached and logged in below.
const RECIPIENT: Uuid = Uuid::from_u128(0x847_0001);
/// The recipient who is not, the one whose message is counted and dropped.
const ABSENT: Uuid = Uuid::from_u128(0x847_0002);
/// The prim's owner, which the pin sends as `fromAgentID` (1690).
const OWNER: u128 = 0x847_0003;
/// The stored prim the script runs on. Its UUID is the pin's `imSessionID`
/// (1692) and reaches the packet's `id`, which is why it is not nil: the XOR
/// branch at `LLClientView.cs` 1196-1200 is unreachable from a script caller.
const PRIM: u128 = 0x847_0010;
/// The prim's one running LSL item, the script's own.
const ITEM: u128 = 0x847_0011;
/// The region the frame was told it is (`set_im_region`), which is the packet's
/// `region_id` and not the estate's.
const REGION: Uuid = Uuid::from_u128(0x847_0020);
/// The region name the bucket's text is built from, read off the frame's region
/// settings and not a constant in the handler.
const SIM_NAME: &str = "Q847 Region";
/// The estate's parent id, read off the same settings.
const ESTATE: u32 = 7;
/// The prim's position, which is both the packet's `position` and the last
/// three numbers of the bucket's text.
const POSITION: [f32; 3] = [96.0, 96.0, 20.0];
/// The prim's name, which the pin sends as `fromAgentName` (1694) — the viewer
/// shows the object's profile from it.
const PRIM_NAME: &str = "Q847 Sender";
/// The script's text. The pin cuts it at 1023 bytes (`CapInstantMessage`, 1695,
/// over `MaxInstantMessageBytes` at 1713) and terminates it with a NUL on the
/// wire (`Util.osUTF8Getbytes`, `LLClientView.cs` 1211); both cuts are Q369's
/// and are not what this test is for.
const TEXT: &str = "hello from the script";
/// The text the script sends to the recipient who is not here. One value, read
/// by `source()` and by the case that follows that message onto the wire.
const ABSENT_TEXT: &str = "nobody here";
/// The region the presence service says the absent recipient holds, which is
/// the one the grid is then asked for a server of.
const THERE: Uuid = Uuid::from_u128(0x847_0030);
/// `[Messaging] MessageKey`, which the encoder writes last of its members.
const KEY: &str = "not-a-real-key";
/// How long the wire is given: the script puts two 2000 ms sleeps on the clock
/// before its second call, and the machine this runs on carries other lanes.
const ARRIVAL: Duration = Duration::from_secs(30);
/// How long a joined case lets the run have to do nothing more before it takes a
/// reading that is expected to stay put. The same figure and the same reason
/// `tests/grid_send.rs` gives it: a count that was going to stay put stays put
/// through this, and a second call that was never going to happen has a full
/// second to happen in.
const QUIET: Duration = Duration::from_secs(1);

const XML_TYPE: HeaderName = HeaderName::from_static("content-type");
const XML_VALUE: HeaderValue = HeaderValue::from_static("application/xml");
/// The reply the pinned Robust connector's service answers for a message it
/// saved: `OfflineIMServiceRobustConnector` writes `True`, and
/// `ServerUtils.ParseXmlResponse` 509-526 reads it into the dictionary
/// `StoreMessage` 132 tests. The same reply `tests/offline_message.rs`'s store
/// probe answers, and not a second spelling of it.
const SAVED: &str =
    "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>True</RESULT>\n</ServerResponse>";

/// The script the region starts: the absent recipient first, the present one
/// second, so the delivery thread's order makes the second arrival proof the
/// first was already counted. Each call puts the pin's 2000 ms on the clock
/// before it sends (1680), which is why the wait below is measured in seconds.
///
/// The two keys are the constants above rather than literals of their own, so
/// the key the script passes and the key the packet is compared against are one
/// value and cannot drift apart.
fn source() -> String {
    format!(
        "default {{\n    state_entry() {{\n        \
         llInstantMessage(\"{ABSENT}\", \"{ABSENT_TEXT}\");\n        \
         llInstantMessage(\"{RECIPIENT}\", \"{TEXT}\");\n    }}\n}}\n"
    )
}

/// The stored part the region rezzes into: a blank prim carrying the sender's
/// name, the owner and the position above, and one running LSL item.
fn sender_part() -> ObjectPart {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(PRIM);
    part.owner_id = Uuid::from_u128(OWNER);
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

/// A running region holding the stored prim and the region settings the
/// handler reads: the name the bucket is built from and the estate's parent,
/// and the region id the packet carries.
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
                    outfit: Default::default(),
                    first_name: "Rita".into(),
                    last_name: "Receiver".into(),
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

/// The first instant-message packet off `feed` before `deadline`, or `None`.
///
/// Every other packet the frame sent is taken and dropped: the arrival seeds
/// the feed too, and this test reads one packet off it.
async fn wait_for_message(
    feed: &ViewerFeed,
    deadline: Instant,
) -> Option<ferroan_protocol::msgs::ImprovedInstantMessage> {
    while Instant::now() < deadline {
        for packet in feed.take_avatar_packets(64) {
            if let AvatarPacket::InstantMessage(message) = packet {
                return Some(*message);
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    None
}

/// A region whose script messages a viewer who is here, and a viewer who is
/// not: the packet the first gets, field by field, and the count the second
/// leaves.
#[tokio::test]
async fn the_running_region_delivers_a_scripts_message() {
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;

    // The same entry the region start runs, before the script is started: a
    // script that calls on its first drive finds the door already on the frame.
    let mut route = ScriptInstantMessage::install(&frame, None, None)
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

    // Two 2000 ms sleeps ahead of the second send, then the queue's hop and the
    // frame's own post. The deadline is generous because the machine this runs
    // on carries twelve other lanes.
    let Some(message) = wait_for_message(&feed, Instant::now() + Duration::from_secs(30)).await
    else {
        panic!("the recipient never got the script's message");
    };

    // `LLClientView.cs` 1167-1256: the agent block is the sender and a zero
    // session (1183), and everything below it is the body `llInstantMessage`
    // built at 1688-1708.
    let (agent, block) = (&message.agent_data, &message.message_block);
    assert_eq!(
        agent.agent_id,
        Uuid::from_u128(OWNER),
        "the prim's owner, not its creator"
    );
    assert_eq!(agent.session_id, Uuid::nil(), "1183 writes UUID.Zero here");
    assert_eq!(block.to_agent_id, RECIPIENT);
    assert_eq!(
        block.dialog, 19,
        "InstantMessageDialog.MessageFromObject (1696)"
    );
    assert!(!block.from_group, "1697 hardcodes false");
    assert_eq!(block.offline, 1, "1702");
    assert_eq!(block.id, Uuid::from_u128(PRIM), "1692, the prim's own UUID");
    assert_eq!(block.parent_estate_id, ESTATE);
    assert_eq!(block.region_id, REGION);
    assert_eq!(block.position.to_array(), POSITION);
    assert_eq!(
        block.from_agent_name,
        format!("{PRIM_NAME}\0").into_bytes(),
        "the name at LSLSystemAPI.cs 1694 and its NUL at LLClientView.cs 1206"
    );
    assert_eq!(
        block.message,
        format!("{TEXT}\0").into_bytes(),
        "the text at LSLSystemAPI.cs 1695 and its NUL at LLClientView.cs 1211"
    );
    assert_eq!(
        block.binary_bucket,
        format!(
            "{SIM_NAME}/{}/{}/{}\0",
            POSITION[0] as i32, POSITION[1] as i32, POSITION[2] as i32
        )
        .into_bytes(),
        "the pin's bucket text and its NUL (1706-1707): the recording's own bucket \
         is `ImRegion/12/40/23` plus `00` \
         (`fixtures/script-oracle/instant-message.txt` 16)"
    );
    assert_eq!(message.omitted_trailing_blocks, 0);

    // The timestamp is the only field no two runs share and the only one the
    // frame's public API cannot be pinned to (`set_wallclock_override` is the
    // scene's own test hook): bounded against the wall clock read before the
    // start, which witnesses it is the frame's clock and not a constant.
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(
        u64::from(block.timestamp) >= before && u64::from(block.timestamp) <= after,
        "the timestamp {} is outside the run's {before}..{after}",
        block.timestamp
    );

    // The absent recipient: the delivery thread took its message before the
    // recipient's, found no presence, and counted it. The pin would have sent
    // it to the grid and then to the offline store (183, 186-205); neither arm
    // is installed, so this count is the readout of what the row leaves open.
    assert_eq!(
        route.undelivered(),
        1,
        "the second call's recipient holds no presence here"
    );

    let mut notes = Vec::new();
    while let Ok(note) = rx.recv_timeout(Duration::from_millis(200)) {
        notes.push(note);
    }
    assert!(
        notes
            .iter()
            .all(|note| !matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
        "the script died instead of delivering: {notes:?}"
    );

    route.close();
    assert!(!route.is_open(), "close joined the delivery thread");
}

/// A region with the door installed and no recipient seated: the call still
/// answers, the message is counted, and the region is still running. This is
/// the state Q369 shipped in — every call in a shipped region returned at the
/// nil door and no recipient could tell that apart from a message the grid took
/// — and the count is what tells the two apart.
#[tokio::test]
async fn a_message_to_nobody_is_counted_and_the_region_goes_on() {
    let frame = region().await;
    let feed = frame.new_feed();

    let mut route = ScriptInstantMessage::install(&frame, None, None)
        .await
        .expect("the door installs on a running region");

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

    // Both recipients are absent here and the route was installed with no offline
    // module, so the count is two and nothing is on any feed. The wait is the
    // count reaching two, not a sleep: the delivery thread raises it after it has
    // taken both messages.
    let deadline = Instant::now() + Duration::from_secs(30);
    while route.undelivered() < 2 && Instant::now() < deadline {
        for packet in feed.take_avatar_packets(64) {
            if let AvatarPacket::InstantMessage(_) = packet {
                panic!("an instant message reached a region with nobody in it");
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(route.undelivered(), 2, "neither recipient holds a presence");

    let mut notes = Vec::new();
    while let Ok(note) = rx.recv_timeout(Duration::from_millis(200)) {
        notes.push(note);
    }
    assert!(
        notes
            .iter()
            .all(|note| !matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
        "the script died: {notes:?}"
    );

    route.close();
}

/// One pop from a queue of answers, keeping the last one for every later call.
///
/// A case primes the answers it cares about in order and lets the run finish on
/// the last, which is what a service that keeps telling the same thing does. An
/// empty queue answers `None`, and each handler names the default it reads then —
/// which for an empty queue is the answer this file's first three cases were
/// written against.
fn take<T: Clone>(queue: &mut VecDeque<T>) -> Option<T> {
    if queue.len() <= 1 {
        queue.front().cloned()
    } else {
        queue.pop_front()
    }
}

/// What one `/presence` call answers.
#[derive(Clone, Copy)]
enum Where {
    /// `PresenceServerPostHandler.cs` 237's row: the agent holds a region of
    /// their own, which is `MessageTransferModule.cs` 519's `upd != null` and a
    /// recipient this region sends over.
    Region(Uuid),
    /// 197's empty branch, which 520's `Length > 0` reads as no presence and
    /// 544-549 raises the undeliverable event for.
    Nobody,
    /// A throw `PresenceServicesConnector.cs` 318 raises and 328-331 catches,
    /// which leaves the reply at 312's empty string and so answers nothing at
    /// 362 — an empty array, which 520 reads the same way as 197. Answered here
    /// as a status `service_form` cannot accept, because an unreachable service
    /// is a transport error on the wire and that is what `get_agents` carries as
    /// the empty array.
    Unreachable,
}

/// The five services both arms ask, all on one loopback port: presence, which
/// says where the recipient is; the grid, which says which server that region
/// lives on; the account service, which says whether a hypergrid recipient is
/// local; the region itself, which takes the call and answers the way 620-635
/// tests; and the offline store, which takes Q869's third arm.
///
/// This is the harness `tests/grid_send.rs` carries in full, over five paths and
/// with one addition — the store. `Fake` wires its own probe to the route's
/// undeliverable hook, which is the seam the route exposes and not what a region
/// runs: a region subscribes the offline worker through
/// [`ScriptInstantMessage::install`], and the cases below install that.
struct Services {
    /// `http://127.0.0.1:<port>` with no trailing slash: the presence, grid and
    /// account clients append their own path to what they are handed.
    base: String,
    /// The port's number, for the region row's own `serverHttpPort`.
    port: u16,
    /// Where the grid sends a message for the region it knows: this same port,
    /// and the trailing slash the pin's `GridRegion.ServerURI` setter adds.
    receive: String,
    /// Every `grid_instant_message` body the region took, in order.
    received: Mutex<Vec<Vec<u8>>>,
    /// Every `METHOD=STORE` form the offline store took, in order.
    stored: Mutex<Vec<String>>,
    presence_calls: AtomicUsize,
    grid_calls: AtomicUsize,
    account_calls: AtomicUsize,
    store_calls: AtomicUsize,
    /// Where the agent is, one answer per call and the last repeated.
    where_is: Mutex<VecDeque<Where>>,
    /// Which server a region lives on, one answer per call and the last
    /// repeated. `None` is a region the grid does not know.
    servers: Mutex<VecDeque<Option<String>>>,
    /// Whether the account service knows the recipient, one answer per call and
    /// the last repeated. This is `IsLocalGridUser`'s row and not its answer:
    /// the route reads the row and inverts it.
    locals: Mutex<VecDeque<bool>>,
    /// Whether the send succeeds, one answer per call and the last repeated.
    answers: Mutex<VecDeque<bool>>,
}

impl Services {
    /// Bind the port, serve the five paths and hand back the handle.
    async fn start() -> Arc<Self> {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("an ephemeral loopback port");
        let address: SocketAddr = socket.local_addr().expect("the bound address");
        let services = Arc::new(Self {
            base: format!("http://{address}"),
            port: address.port(),
            receive: format!("http://{address}/im/"),
            received: Mutex::new(Vec::new()),
            stored: Mutex::new(Vec::new()),
            presence_calls: AtomicUsize::new(0),
            grid_calls: AtomicUsize::new(0),
            account_calls: AtomicUsize::new(0),
            store_calls: AtomicUsize::new(0),
            where_is: Mutex::new(VecDeque::new()),
            servers: Mutex::new(VecDeque::new()),
            locals: Mutex::new(VecDeque::new()),
            answers: Mutex::new(VecDeque::new()),
        });
        let app = axum::Router::new()
            .route("/presence", post(presence))
            .route("/grid", post(grid))
            .route("/accounts", post(accounts))
            // Only the slashed form: `parse_region_server` appends the slash the
            // pin's setter would have added, so an unslashed registration would
            // never be reached and would answer 404 instead of failing loudly.
            .route("/im/", post(receiving_region))
            .route("/offlineim", post(offline_store))
            .with_state(Arc::clone(&services));
        tokio::spawn(async move {
            axum::serve(socket, app).await.expect("the listener serves");
        });
        services
    }

    /// The settings `startup.rs` builds for the plain module over a region with
    /// no `[UserAccountService]`, which is the module that never asks it.
    ///
    /// The joined cases below do not use this: they build the settings off a
    /// [`RegionConfig`] through [`join`], the way `startup.rs` does, because the
    /// point of those cases is that a region reads both arms out of one ini.
    fn settings(&self) -> GridSendSettings {
        GridSendSettings {
            grid_server_uri: self.base.clone(),
            presence_server_uri: self.base.clone(),
            user_account_server_uri: String::new(),
            scope_id: Uuid::nil(),
            message_key: KEY.to_owned(),
            hypergrid: false,
        }
    }

    fn where_is(&self, answers: &[Where]) {
        *self.where_is.lock().expect("unpoisoned") = answers.to_vec().into();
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

    fn presence_calls(&self) -> usize {
        self.presence_calls.load(Ordering::SeqCst)
    }

    fn grid_calls(&self) -> usize {
        self.grid_calls.load(Ordering::SeqCst)
    }

    fn account_calls(&self) -> usize {
        self.account_calls.load(Ordering::SeqCst)
    }

    fn store_calls(&self) -> usize {
        self.store_calls.load(Ordering::SeqCst)
    }

    /// Every form the offline store took, in order.
    fn stored(&self) -> Vec<String> {
        self.stored.lock().expect("unpoisoned").clone()
    }

    fn call_count(&self) -> usize {
        self.received.lock().expect("unpoisoned").len()
    }

    /// The calls the region took, parsed back as the pin's request.
    fn calls(&self) -> Vec<Call> {
        self.received
            .lock()
            .expect("unpoisoned")
            .iter()
            .map(|body| parse_call(body).expect("the body is a call"))
            .collect()
    }
}

/// The agent the presence service was asked for, out of the posted form. Read
/// rather than assumed, so a route that asked for someone else is answered for
/// someone else and the case says so instead of passing on a coincidence.
fn asked_agent(form: &str) -> Uuid {
    form.split("uuids[]=")
        .nth(1)
        .and_then(|rest| Uuid::parse_str(rest.split('&').next().unwrap_or_default()).ok())
        .unwrap_or(Uuid::nil())
}

async fn posted(body: Body) -> String {
    let bytes = read_body(body, ferroan_http::MAX_XML_CHARS)
        .await
        .expect("the posted body is within the cap");
    String::from_utf8_lossy(&bytes).into_owned()
}

fn document(fields: &FieldMap) -> Response {
    let xml = build_xml_response(fields).expect("the reply builds");
    (StatusCode::OK, [(XML_TYPE, XML_VALUE)], xml).into_response()
}

/// The presence document, which is `PresenceServerPostHandler.cs` 237's row for a
/// region the agent holds and 197's empty branch for one they do not. The row is
/// the only form `get_agents` reads.
fn presence_document(agent: Uuid, region: Option<Uuid>) -> FieldMap {
    let mut reply = FieldMap::new();
    match region {
        Some(region) => {
            let mut row = FieldMap::new();
            row.insert("UserID".to_owned(), Field::Str(agent.to_string()));
            row.insert("RegionID".to_owned(), Field::Str(region.to_string()));
            reply.insert("presence0".to_owned(), Field::Map(row));
        }
        None => {
            reply.insert("result".to_owned(), Field::Str("null".to_owned()));
        }
    }
    reply
}

async fn presence(State(services): State<Arc<Services>>, body: Body) -> Response {
    let form = posted(body).await;
    services.presence_calls.fetch_add(1, Ordering::SeqCst);
    let answer =
        take(&mut services.where_is.lock().expect("unpoisoned")).unwrap_or(Where::Region(THERE));
    match answer {
        Where::Region(region) => document(&presence_document(asked_agent(&form), Some(region))),
        Where::Nobody => document(&presence_document(asked_agent(&form), None)),
        // 316-331's catch is a throw from `MakeRequest`, and what the wire gives
        // for one is a status the client cannot read as a reply.
        Where::Unreachable => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// The `/grid` document narrowed to the cells `parse_region_server` reads and
/// pointed at this port's `/im/`; a `None` server is a region the grid does not
/// know, which is 594's warning and 596's undeliverable.
fn grid_document(uri: Option<&str>, port: u16) -> FieldMap {
    let mut reply = FieldMap::new();
    match uri {
        Some(uri) => {
            let mut row = FieldMap::new();
            row.insert("uuid".to_owned(), Field::Str(THERE.to_string()));
            row.insert("locX".to_owned(), Field::Str("8192".to_owned()));
            row.insert("locY".to_owned(), Field::Str("8192".to_owned()));
            row.insert("sizeX".to_owned(), Field::Str("256".to_owned()));
            row.insert("sizeY".to_owned(), Field::Str("256".to_owned()));
            row.insert("regionName".to_owned(), Field::Str("Q847 Next".to_owned()));
            row.insert("access".to_owned(), Field::Str("13".to_owned()));
            row.insert(
                "owner_uuid".to_owned(),
                Field::Str(Uuid::from_u128(OWNER).to_string()),
            );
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

async fn grid(State(services): State<Arc<Services>>, body: Body) -> Response {
    let _ = posted(body).await;
    services.grid_calls.fetch_add(1, Ordering::SeqCst);
    let receive = services.receive.clone();
    let uri = take(&mut services.servers.lock().expect("unpoisoned")).unwrap_or(Some(receive));
    document(&grid_document(uri.as_deref(), services.port))
}

/// `UserManagementModule.cs` 1326's account row: a resident the account service
/// knows, whose names the route drops because 1326 tests the account and not its
/// contents. A miss is a `result` that is not a map, which is the pin's own empty
/// branch writing the string `null` and `get_account`'s `Ok(None)`.
fn account_document(known: bool) -> FieldMap {
    let mut reply = FieldMap::new();
    if known {
        let mut row = FieldMap::new();
        row.insert("FirstName".to_owned(), Field::Str("Ann".to_owned()));
        row.insert("LastName".to_owned(), Field::Str("Smith".to_owned()));
        reply.insert("result".to_owned(), Field::Map(row));
    } else {
        reply.insert("result".to_owned(), Field::Str("null".to_owned()));
    }
    reply
}

async fn accounts(State(services): State<Arc<Services>>, body: Body) -> Response {
    let _ = posted(body).await;
    services.account_calls.fetch_add(1, Ordering::SeqCst);
    let known = take(&mut services.locals.lock().expect("unpoisoned")).unwrap_or(true);
    document(&account_document(known))
}

/// The region the grid pointed the message at: `doIMSending` 610-647's other
/// end. The body is kept whole so the case can parse it back, and the answer is
/// the one 620-635 tests.
async fn receiving_region(State(services): State<Arc<Services>>, body: Body) -> Response {
    let bytes = read_body(body, ferroan_http::MAX_XML_CHARS)
        .await
        .expect("the posted body is within the cap");
    services
        .received
        .lock()
        .expect("unpoisoned")
        .push(bytes.to_vec());
    let success = take(&mut services.answers.lock().expect("unpoisoned")).unwrap_or(true);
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

/// The offline store Q869's third arm posts to:
/// `OfflineIMServiceRemoteConnector`'s `STORE`, over
/// `{OfflineMessageURL}/offlineim` and answered with [`SAVED`]. The form is kept
/// whole so a case can read the cells the pin's `StoredMessage::to_fields`
/// wrote, which is what says the message that was stored is the message that was
/// sent.
async fn offline_store(State(services): State<Arc<Services>>, body: Body) -> Response {
    let form = posted(body).await;
    services.store_calls.fetch_add(1, Ordering::SeqCst);
    services.stored.lock().expect("unpoisoned").push(form);
    (StatusCode::OK, [(XML_TYPE, XML_VALUE)], SAVED).into_response()
}

/// One `name=value` pair's raw text out of a stored form, the way the wire carries
/// it and not decoded.
fn field(body: &str, key: &str) -> String {
    body.split('&')
        .find_map(|pair| pair.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("the stored form carries no {key}: {body}"))
        .to_owned()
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

/// The door's second arm over a real route: the script's first call is for an
/// agent who is not here, and the message reaches the region the grid named
/// instead of being counted and dropped.
///
/// This is the one behaviour Q944 changes in the door and the one neither of the
/// cases above reaches, because both install no route. Nothing here is asserted
/// about what the route then makes of the message beyond the call arriving: the
/// presence lookup, the grid lookup, the one retry and both undeliverable doors
/// are `tests/grid_send.rs`'s, and the packet the second recipient gets is the
/// first case's field by field. What this witnesses is the hand-off — the
/// delivery thread finding no seat, raising the count and putting the message on
/// the route — and that the route it was handed is the one these services answer
/// on, so a door installed over a route nobody serves would fail here.
#[tokio::test]
async fn a_scripts_message_for_an_agent_who_is_not_here_reaches_the_wire() {
    let services = Services::start().await;
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;

    let route = GridSendRoute::build(services.settings());
    let mut door = ScriptInstantMessage::install(&frame, Some(route), None)
        .await
        .expect("the door installs on a running region");
    assert_eq!(door.undelivered(), 0);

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

    // The absent recipient's message is on the wire, carrying what the script
    // said, the region the frame was told it is and the configured key.
    let call = arrives("a call at the region the grid named", || {
        services.calls().first().cloned()
    })
    .await;
    assert_eq!(call.method, "grid_instant_message");
    assert_eq!(member(&call, "to_agent_id"), ABSENT.to_string());
    assert_eq!(member(&call, "message"), ABSENT_TEXT);
    assert_eq!(member(&call, "region_id"), REGION.to_string());
    assert_eq!(member(&call, "message_key"), KEY);
    // The second arm counted the message it handed over: the count Q847 left as
    // the readout of what the row leaves open is raised on the way to the
    // route, and not instead of it.
    assert_eq!(door.undelivered(), 1);

    // The present recipient's packet is on their own feed, so the delivery
    // thread ran both arms in order and the first went to the route rather than
    // to the frame. The two are not interchangeable, and this run holds both.
    let message = wait_for_message(&feed, Instant::now() + ARRIVAL)
        .await
        .expect("the recipient never got the script's message");
    assert_eq!(message.message_block.to_agent_id, RECIPIENT);

    let mut notes = Vec::new();
    while let Ok(note) = rx.recv_timeout(Duration::from_millis(200)) {
        notes.push(note);
    }
    assert!(
        notes
            .iter()
            .all(|note| !matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
        "the script died: {notes:?}"
    );

    door.close();
    assert!(!door.is_open(), "close joined the delivery thread");
}

/// The pin's two `[Messaging] MessageTransferModule` names, as
/// `MessageTransferModule.Initialise` 70-88 and `HGMessageTransferModule.Name`
/// 115-118 read them.
const PLAIN_MODULE: &str = "MessageTransferModule";
const HYPERGRID_MODULE: &str = "HGMessageTransferModule";

/// The `RegionConfig` `startup.rs` reads: the ini shape
/// `tests/offline_message.rs`'s `arm_config` builds — one `from_configs` reads
/// and nothing binds — over this port, with the `[Messaging]` section naming
/// either transfer module and the offline module the pin's
/// `OfflineIMRegionModule` selects.
///
/// `hypergrid` writes `MessageTransferModule=HGMessageTransferModule` and points
/// `[UserAccountService]` here, because the locality read at
/// `HGMessageTransferModule.cs` 173 only happens when there is something to read:
/// `foreign()` answers every recipient local on an empty URI, which is the
/// region that registers no `IUserManagement` and the plain module's own default.
fn config(services: &Services, hypergrid: bool) -> RegionConfig {
    let account = if hypergrid {
        services.base.clone()
    } else {
        String::new()
    };
    let module = if hypergrid {
        HYPERGRID_MODULE
    } else {
        PLAIN_MODULE
    };
    let server = Config::parse(&format!(
        "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
         [GridService]\nGridServerURI={base}\n\
         [GridUserService]\nGridUserServerURI={base}\n\
         [PresenceService]\nPresenceServerURI={base}\n\
         [UserAccountService]\nUserAccountServerURI={account}\n\
         [Map]\nGenerateMaptiles=false\n\
         [Messaging]\nMessageTransferModule={module}\nMessageKey={key}\n\
         OfflineMessageModule={offline}\nOfflineMessageURL={base}\n",
        base = services.base,
        account = account,
        module = module,
        key = KEY,
        offline = OFFLINE_MODULE,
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

/// The route and the door, joined the way `startup.rs` 845-926 joins them.
struct Joined {
    /// The route both senders reach and the one the frame's off-region slot
    /// holds. Kept out of the door so a case can hand the route a job the frame
    /// would have handed it.
    route: Arc<GridSendRoute>,
    /// The door, which holds the delivery thread, the offline worker and the
    /// subscription that joins the two.
    door: ScriptInstantMessage,
}

/// `startup.rs` over one configuration: build the route where the key names
/// either transfer module, mount the off-region door on it, open the store from
/// the same ini and install both into the door — which is where the subscription
/// happens and so where the two arms are joined.
///
/// Both arms are always installed here. A region whose `[Messaging]` names no
/// transfer module builds no route and no store, and that is the shape the three
/// cases above run; the cases below are the shape a region that selected either
/// module actually starts in, and the join between them is what they witness.
async fn join(frame: &Arc<TerrainFrame>, services: &Services, hypergrid: bool) -> Joined {
    let config = config(services, hypergrid);
    let route = if config.messaging.enabled || config.hypergrid_transfer {
        let route = GridSendRoute::build(GridSendSettings {
            grid_server_uri: config.grid_server_uri.clone(),
            presence_server_uri: config.presence_server_uri.clone(),
            user_account_server_uri: config.user_account_server_uri.clone(),
            scope_id: config.scope_id,
            message_key: config.messaging.message_key.clone(),
            hypergrid: config.hypergrid_transfer,
        });
        // Q666's slot, which is Q944's row: the give's off-region arm reaches the
        // wire through it (`InventoryTransferModule.cs` 260-271), and
        // `startup.rs` 863 is the only production caller of `GridSendOffRegionDoor`.
        frame
            .set_off_region_send_door(Some(Arc::new(GridSendOffRegionDoor::new(Arc::clone(
                &route,
            )))))
            .expect("the frame takes the off-region door")
            .wait()
            .await
            .expect("the off-region door installs");
        route
    } else {
        panic!("the ini names a transfer module, so the region builds a route");
    };
    let arm = OfflineArm::from_config(&config, tokio::runtime::Handle::current())
        .expect("the ini reads")
        .expect("the ini selects the offline module and gives it a URL");
    let door = ScriptInstantMessage::install(frame, Some(Arc::clone(&route)), Some(arm))
        .await
        .expect("the door installs on a running region");
    Joined { route, door }
}

/// The script for one case: a single `llInstantMessage` to `agent`, and nothing
/// else. The pin puts 2000 ms on the clock before the call sends (1680), which is
/// why every wait below is measured in seconds.
fn source_for(agent: Uuid, text: &str) -> String {
    format!(
        "default {{\n    state_entry() {{\n        llInstantMessage(\"{agent}\", \"{text}\");\n    }}\n}}\n"
    )
}

/// The same call twice, for the case whose second message has to be sent after the
/// first one has been remembered. The two are 2000 ms apart on the script's own
/// clock and the route's whole send is loopback, so the first is finished and
/// remembered before the second is enqueued; the presence count below is what says
/// so, and a run that got the order wrong reads two lookups and fails.
fn source_twice(agent: Uuid, text: &str) -> String {
    format!(
        "default {{\n    state_entry() {{\n        \
         llInstantMessage(\"{agent}\", \"{text}\");\n        \
         llInstantMessage(\"{agent}\", \"{text}\");\n    }}\n}}\n"
    )
}

/// Start `script` on the stored prim, as a region's walk starts its first item.
///
/// The returned channel carries the script's own death. A door that panicked on
/// the delivery thread would put a `Killed` or a `Fault` on it, and a case whose
/// only reading is a count at a loopback service would not otherwise hear it.
async fn start_sender(frame: &Arc<TerrainFrame>, script: &str) -> mpsc::Receiver<RegionNote> {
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
            script.as_bytes(),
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
    rx
}

/// The script ran to the end of both calls without dying.
fn assert_survived(notes: &mut mpsc::Receiver<RegionNote>) {
    let mut dead = Vec::new();
    while let Ok(note) = notes.recv_timeout(Duration::from_millis(200)) {
        if matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_)) {
            dead.push(note);
        }
    }
    assert!(dead.is_empty(), "the script died: {dead:?}");
}

/// Let the run have [`QUIET`] to do nothing more, then take the reading.
async fn after<T>(reading: impl FnOnce() -> T) -> T {
    tokio::time::sleep(QUIET).await;
    reading()
}

/// The offer a give across a region boundary makes: dialog 4, `InventoryOffered`,
/// which no script produces and which `OfflineIMRegionModule.cs` 208-213 stores.
fn offer(to: Uuid) -> OutboundMessage {
    OutboundMessage {
        from_agent_id: Uuid::from_u128(OWNER),
        from_agent_name: PRIM_NAME.to_owned(),
        to_agent_id: to,
        dialog: 4,
        from_group: false,
        message: TEXT.to_owned(),
        im_session_id: Uuid::from_u128(PRIM),
        offline: 0,
        position: POSITION,
        binary_bucket: Vec::new(),
        parent_estate_id: ESTATE,
        region_id: REGION,
        timestamp: 1_710_000_000,
    }
}

// The six cases below are review FIX 1's five and a sixth of this file's own,
// each over the door with both arms installed from one `RegionConfig` through
// `join`, which is the shape `startup.rs` starts a region in.
//
// What the six witness together is the join and nothing else. Every service the
// route asks is `tests/grid_send.rs`'s already, over its own probe wired straight
// to the route's hook; what no test here had was a region holding a route and a
// store at once, so the review measured four rows on code where the seat miss fed
// the arm directly and the route heard nothing — a failed send lost, and one
// message delivered from a remembered region stored as well. The expectations
// below are the pin's: `MessageTransferModule.cs` 531-549 and 589-600 end in
// `HandleUndeliverableMessage` 186-205, which raises `OnUndeliveredMessage` and
// `OfflineIMRegionModule.cs` 109 subscribes 206-241 to it;
// `HGMessageTransferModule.cs` 199-200 raises the same event after a failed send
// to a local user and 201-202 answers a foreigner's failure without one.
//
// The witnesses are the store's own form and the services' call counts, and not
// the door's count: `undelivered` rises on the seat miss whatever the route then
// makes of the message, which is why a probe wired to the hook could be green
// while a region stored nothing.

/// A plain region and a send the far region refuses: one store, after the send and
/// not beside it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plain_region_stores_once_when_the_far_region_refuses_the_send() {
    let services = Services::start().await;
    services.where_is(&[Where::Region(THERE)]);
    services.servers(&[Some(services.receive.clone())]);
    services.answers(&[false]);
    let frame = region().await;

    let mut joined = join(&frame, &services, false).await;
    let mut notes = start_sender(&frame, &source_for(ABSENT, ABSENT_TEXT)).await;

    arrives("the refused send", || {
        (services.call_count() == 1).then_some(())
    })
    .await;
    arrives("the store", || (services.store_calls() == 1).then_some(())).await;
    let (posts, stored, undelivered) = after(|| {
        (
            services.call_count(),
            services.stored(),
            joined.door.undelivered(),
        )
    })
    .await;

    assert_eq!(
        posts, 1,
        "one post, and it is the one the far region refused"
    );
    assert_eq!(stored.len(), 1, "one store after the failed send");
    assert_eq!(field(&stored[0], "METHOD"), "STORE");
    assert_eq!(field(&stored[0], "ToAgentID"), ABSENT.to_string());
    assert_eq!(
        field(&stored[0], "Dialog"),
        "19",
        "MessageFromObject (1696)"
    );
    // The pin's `ServerUtils.BuildQueryString` spells a space `+`. The table it
    // spells the rest of the alphabet in is read off the recording by
    // `tests/offline_message.rs`'s `pin_query_escape`, which is the file the
    // store's own form is compared against byte for byte; this is the one
    // character that text happens to need.
    assert_eq!(
        field(&stored[0], "Message"),
        ABSENT_TEXT.replace(' ', "+"),
        "the text the script said, in the store's own spelling"
    );
    assert_eq!(
        undelivered, 1,
        "the seat miss was counted once, on the way to the route"
    );
    assert_survived(&mut notes);

    joined.door.close();
    joined.route.close();
}

/// The hypergrid selection and a **local** recipient whose send failed: one store.
///
/// The presence count is the second witness and the one that says the arm did not
/// repeat a question the route had answered. The route asks twice — once to place
/// the recipient and once for the retry at 589, which finds the same region it has
/// just tried and so resolves to nothing — and [`undeliverable_routed`] asks
/// nothing, because `online_elsewhere` is the ordinary module's 519 lookup and the
/// route's `locate` has already run it. An arm fed from the seat miss instead of
/// from the event would put a third call here.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn under_the_hypergrid_selection_a_local_recipient_whose_send_failed_is_stored() {
    let services = Services::start().await;
    services.where_is(&[Where::Region(THERE)]);
    services.servers(&[Some(services.receive.clone())]);
    services.locals(&[true]);
    services.answers(&[false]);
    let frame = region().await;

    let mut joined = join(&frame, &services, true).await;
    let mut notes = start_sender(&frame, &source_for(ABSENT, ABSENT_TEXT)).await;

    arrives("the refused send", || {
        (services.call_count() == 1).then_some(())
    })
    .await;
    arrives("the store", || (services.store_calls() == 1).then_some(())).await;
    let (accounts, presence, grid, stored) = after(|| {
        (
            services.account_calls(),
            services.presence_calls(),
            services.grid_calls(),
            services.stored(),
        )
    })
    .await;

    assert_eq!(
        accounts, 1,
        "HGMessageTransferModule 173 reads the locality"
    );
    assert_eq!(
        presence, 2,
        "the route placed the recipient and its one retry looked up again; the \
         arm asked nothing"
    );
    assert_eq!(grid, 1, "and 553-556 read the region's server once");
    assert_eq!(stored.len(), 1, "199-200 raises the event for a local user");
    assert_eq!(field(&stored[0], "ToAgentID"), ABSENT.to_string());
    assert_survived(&mut notes);

    joined.door.close();
    joined.route.close();
}

/// The hypergrid selection and a **foreign** recipient: no post, no event and no
/// store. 201-202 answers the caller `false` and raises nothing, so the message
/// stays Q37e's and spends no local offline slot on one a home grid was still
/// routing.
///
/// Nothing arrives anywhere in this case, so its positive witness is the one read
/// the route does make — `HGMessageTransferModule.cs` 173's locality read — and
/// the seat miss counted on the way to the route, which is what makes the five
/// zeros below an answer and not an absence of one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn under_the_hypergrid_selection_a_foreign_recipient_is_sent_for_nowhere() {
    let services = Services::start().await;
    services.where_is(&[Where::Region(THERE)]);
    services.servers(&[Some(services.receive.clone())]);
    services.locals(&[false]);
    let frame = region().await;

    let mut joined = join(&frame, &services, true).await;
    let mut notes = start_sender(&frame, &source_for(ABSENT, ABSENT_TEXT)).await;

    // The locality read is this case's positive witness and not one of its zeros:
    // nothing else arrives anywhere in it, and the script's own call puts 2000 ms
    // on the clock before it sends (`LSLSystemAPI.cs` 1680), so the quiet reading
    // below has to be taken after the read and not after a sleep. The seat miss is
    // counted before the message is enqueued, so a read that has arrived implies
    // the count has risen.
    arrives("the locality read", || {
        (services.account_calls() == 1).then_some(())
    })
    .await;
    let (accounts, presence, grid, posts, stores, undelivered) = after(|| {
        (
            services.account_calls(),
            services.presence_calls(),
            services.grid_calls(),
            services.call_count(),
            services.store_calls(),
            joined.door.undelivered(),
        )
    })
    .await;

    assert_eq!(undelivered, 1, "the seat miss reached the route");
    assert_eq!(accounts, 1, "173 reads the locality before the send");
    assert_eq!(
        presence, 0,
        "201's else branch answers false and 519's lookup is never reached"
    );
    assert_eq!(grid, 0, "no region is read for a recipient never sent to");
    assert_eq!(posts, 0, "and no post is made");
    assert_eq!(
        stores, 0,
        "so the event is never raised and nothing is stored"
    );
    assert_survived(&mut notes);

    joined.door.close();
    joined.route.close();
}

/// A message delivered from a remembered region while the presence service then
/// answers nothing: delivered, and stored nowhere.
///
/// This is the review's fourth row, the one that read the wrong way: the message
/// was delivered **and** stored, so the recipient read it twice. The pin stores
/// nothing here because 567-575 answers the callback and returns without raising
/// the event, and the event is the only road to the store.
///
/// The script sends twice to the same recipient. The first message places them in
/// [`THERE`], is delivered, and 567-575 remembers the region; the second is then
/// sent to the remembered region without asking presence, and the presence service
/// is unreachable for every call after the first. The count of one presence call
/// is therefore the witness that the second send used the map and not a lookup —
/// a lookup would have found nothing, raised the event and stored a message that
/// had been delivered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_delivered_from_a_remembered_region_is_stored_nowhere() {
    let services = Services::start().await;
    services.where_is(&[Where::Region(THERE), Where::Unreachable]);
    services.servers(&[Some(services.receive.clone())]);
    let frame = region().await;

    let mut joined = join(&frame, &services, false).await;
    let mut notes = start_sender(&frame, &source_twice(ABSENT, ABSENT_TEXT)).await;

    arrives("the second delivery", || {
        (services.call_count() == 2).then_some(())
    })
    .await;
    let (posts, presence, stores) = after(|| {
        (
            services.call_count(),
            services.presence_calls(),
            services.store_calls(),
        )
    })
    .await;

    assert_eq!(posts, 2, "both messages reached the far region");
    assert_eq!(
        presence, 1,
        "the second was delivered from the region the first success remembered, \
         so the presence service was asked once and not twice"
    );
    assert_eq!(
        stores, 0,
        "a delivered message is not undeliverable: 567-575 answers and returns \
         without raising the event, so the recipient does not read it twice"
    );
    assert_survived(&mut notes);

    joined.door.close();
    joined.route.close();
}

/// An off-region inventory offer whose send failed: one store.
///
/// The pin stores dialog 4 (`OfflineIMRegionModule.cs` 208-213, with the offer
/// reaching the module through `InventoryTransferModule.cs` 260-271), and before
/// this join the offer had no path to the store at all: it went through
/// `GridSendOffRegionDoor`, whose route heard nothing, so the item was safe in the
/// recipient's inventory and the message announcing it was lost.
///
/// The job enqueued here is the one the door enqueues. `GridSendOffRegionDoor::send`
/// is `route.enqueue` plus an `OffRegionResult`, and that result is built by the
/// frame over its own request channel — `OffRegionResult::new` is `pub(crate)` in
/// `ferroan-scene` — so a `ferroan-region` test cannot hand one over and the
/// callback is left `None`, which [`GridSendRoute`]'s undeliverable path answers
/// and nothing else reads. The door's own seat is installed by [`join`] as
/// `startup.rs` installs it, and `startup.rs`'s own case asserts the slot is
/// mounted; what is witnessed here is the dialog's road to the store from there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_off_region_offer_that_fails_is_stored() {
    let services = Services::start().await;
    services.where_is(&[Where::Region(THERE)]);
    services.servers(&[Some(services.receive.clone())]);
    services.answers(&[false]);
    let frame = region().await;

    let mut joined = join(&frame, &services, false).await;
    joined
        .route
        .enqueue(GridSendJob {
            message: offer(ABSENT),
            result: None,
        })
        .expect("the route took the offer");

    arrives("the refused offer", || {
        (services.call_count() == 1).then_some(())
    })
    .await;
    arrives("the store", || (services.store_calls() == 1).then_some(())).await;
    let (posts, stored) = after(|| (services.call_count(), services.stored())).await;

    assert_eq!(
        posts, 1,
        "one post, and it is the one the far region refused"
    );
    assert_eq!(stored.len(), 1, "208-213 holds dialog 4");
    assert_eq!(field(&stored[0], "Dialog"), "4", "InventoryOffered");
    assert_eq!(field(&stored[0], "ToAgentID"), ABSENT.to_string());

    joined.door.close();
    joined.route.close();
}

/// The ordinary module's one confirmed undeliverable: presence holds the
/// recipient in no region of their own, so 534-541 has nothing to send to, 544-549
/// raises the event with no post ever made, and the store takes the message.
///
/// A sixth case and not one of the review's five. [`Where::Nobody`] and
/// [`Where::Unreachable`] are two different answers on the wire — `get_agents`
/// carries `PresenceServerPostHandler.cs` 197's empty branch as `None` and the
/// throw 328-331 catches as the empty array — and `locate` collapses them the way
/// 520's `Length > 0` does. Without a case that walks the first, the second would
/// be the only one of the two this file ever answered and the collapse would be
/// untested over the door; `tests/grid_send.rs` walks both over the route alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_recipient_presence_holds_in_no_region_is_stored_without_a_post() {
    let services = Services::start().await;
    services.where_is(&[Where::Nobody]);
    let frame = region().await;

    let mut joined = join(&frame, &services, false).await;
    let mut notes = start_sender(&frame, &source_for(ABSENT, ABSENT_TEXT)).await;

    arrives("the store", || (services.store_calls() == 1).then_some(())).await;
    let (presence, grid, posts, stored, undelivered) = after(|| {
        (
            services.presence_calls(),
            services.grid_calls(),
            services.call_count(),
            services.stored(),
            joined.door.undelivered(),
        )
    })
    .await;

    assert_eq!(presence, 1, "519's lookup ran and answered no row");
    assert_eq!(grid, 0, "534-541 has no region to send to");
    assert_eq!(posts, 0, "so no post was made");
    assert_eq!(
        stored.len(),
        1,
        "544-549 raises the event and 206-241 stores"
    );
    assert_eq!(field(&stored[0], "ToAgentID"), ABSENT.to_string());
    assert_eq!(undelivered, 1, "the seat miss was counted once");
    assert_survived(&mut notes);

    joined.door.close();
    joined.route.close();
}
