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

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU32;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use ferroan_http::xmlrpc::{Call, ReplyBody, XmlValue, parse_call, serialize_reply};
use ferroan_http::{Field, FieldMap, build_xml_response, read_body};
use ferroan_region::grid_send::{GridSendRoute, GridSendSettings};
use ferroan_region::instant_message_door::ScriptInstantMessage;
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

const XML_TYPE: HeaderName = HeaderName::from_static("content-type");
const XML_VALUE: HeaderValue = HeaderValue::from_static("application/xml");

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

/// The three services the route asks on its way to the wire, all on one port:
/// presence, which says where the recipient is; the grid, which says which
/// server that region lives on; and the region itself, which takes the call and
/// answers the way 620-635 tests. This is the plain shape of the harness
/// `tests/grid_send.rs` carries in full — one answer for one agent, no retries,
/// no bound and no gate — and the door case needs nothing else of it.
struct Services {
    /// `http://127.0.0.1:<port>` with no trailing slash: the presence and grid
    /// clients append their own path to what they are handed.
    base: String,
    /// The port's number, for the region row's own `serverHttpPort`.
    port: u16,
    /// Where the grid sends a message for the region it knows: this same port,
    /// and the trailing slash the pin's `GridRegion.ServerURI` setter adds.
    receive: String,
    /// Every `grid_instant_message` body the region took, in order.
    received: Mutex<Vec<Vec<u8>>>,
}

impl Services {
    /// Bind the port, serve the three paths and hand back the handle.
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
        });
        let app = axum::Router::new()
            .route("/presence", post(presence))
            .route("/grid", post(grid))
            // Only the slashed form: `parse_region_server` appends the slash the
            // pin's setter would have added, so an unslashed registration would
            // never be reached and would answer 404 instead of failing loudly.
            .route("/im/", post(receiving_region))
            .with_state(Arc::clone(&services));
        tokio::spawn(async move {
            axum::serve(socket, app).await.expect("the listener serves");
        });
        services
    }

    /// The settings `startup.rs` builds for the plain module over a region with
    /// no `[UserAccountService]`, which is the module that never asks it.
    fn settings(&self) -> GridSendSettings {
        GridSendSettings {
            grid_server_uri: self.base.clone(),
            presence_server_uri: self.base.clone(),
            user_account_server_uri: String::new(),
            scope_id: Uuid::nil(),
            message_key: KEY.to_owned(),
            hypergrid: false,
            undeliverable: None,
        }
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

/// `PresenceServerPostHandler.cs` 237's row: one `presence0`, which is the form
/// `get_agents` reads as a row and the only one it reads.
async fn presence(State(_services): State<Arc<Services>>, body: Body) -> Response {
    let form = posted(body).await;
    let mut row = FieldMap::new();
    row.insert(
        "UserID".to_owned(),
        Field::Str(asked_agent(&form).to_string()),
    );
    row.insert("RegionID".to_owned(), Field::Str(THERE.to_string()));
    let mut reply = FieldMap::new();
    reply.insert("presence0".to_owned(), Field::Map(row));
    document(&reply)
}

/// The `/grid` document narrowed to the cells `parse_region_server` reads and
/// pointed at this port's `/im/`.
async fn grid(State(services): State<Arc<Services>>, body: Body) -> Response {
    let _ = posted(body).await;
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
    row.insert(
        "serverHttpPort".to_owned(),
        Field::Str(services.port.to_string()),
    );
    row.insert("serverURI".to_owned(), Field::Str(services.receive.clone()));
    let mut reply = FieldMap::new();
    reply.insert("result".to_owned(), Field::Map(row));
    document(&reply)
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
    let reply = serialize_reply(&ReplyBody::Param(XmlValue::struct_of(vec![(
        "success".to_owned(),
        XmlValue::Text("TRUE".to_owned()),
    )])));
    (
        StatusCode::OK,
        [(XML_TYPE, HeaderValue::from_static("text/xml"))],
        reply,
    )
        .into_response()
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
