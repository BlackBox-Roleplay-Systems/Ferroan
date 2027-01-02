// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q868 (row P5.114): an instant message that arrives from another region
//! reaches a viewer here, over a socket, through a running region.
//!
//! `fixtures/instant-message` records the pinned C#'s decision and
//! `tests/instant_message_fixtures.rs` replays it; neither opens a listener,
//! installs a handler on a frame or reads a viewer's feed. This file is the
//! other half the row asks for. It starts a region the way
//! [`ferroan_region::startup`] does, builds the handler through the same
//! [`Handler::new`] `startup.rs` calls, serves it the way `main.rs` serves a
//! listener, posts a real `grid_instant_message` body to it over a real socket
//! and reads the packet off the recipient's own viewer feed. Nothing here calls
//! the handler, `MessageTransfer::accept_message`, `on_incoming` or
//! `viewer_message` directly except where a caller address the loopback socket
//! cannot present is the point, and that case says so.
//!
//! What a unit test cannot prove is what these are for. The name is answered on
//! the region's own root with no password and no address check, which is the
//! pin's dictionary lookup at `BaseHttpServer.cs` 1209-1213 running before
//! `RemoteAdminPlugin.InvokeXmlRpcMethod` 215-242 and not after it. The gate
//! reaches the handler's `registered` flag and not the shape of the mount:
//! `attach` installs the layer whatever the gate says, and a shared admin
//! simply takes no handler. On a port whose own root dispatch holds no
//! XML-RPC dispatcher, then, a module the gate turned off still answers a
//! well-formed call with the pin's method-not-found fault at 1262-1269 and not
//! with the 404 the bare port gave, which survives only for a body that does
//! not deserialise or a name of only whitespace. The dialog filter at
//! `InstantMessageModule.cs` 146-156 refuses a dialog the viewer never shows
//! while the reply still says `"TRUE"`, because the pin raises the event and
//! the event's subscriber returns. `im.offline` reaches the packet as
//! the body left it, because 158-159 needs a client and `OnGridInstantMessage`
//! 196-204 passes null. The key `[Messaging] MessageKey` holds is compared
//! before the object is built, and the body bound answers 413 on both mounts,
//! the shared one being handed a body the admin's wider cap already admitted.
//!
//! The two subscriptions Q907 added are witnessed over the same socket and the
//! same seated viewer. `InventoryTransferModule.cs` 507-512 posts the four
//! inventory answers and `LureModule.cs` 203-213 forwards the three teleport
//! invitations, and neither runs the two edits `InstantMessageModule` makes at
//! 158-163, so a body carrying a zero timestamp reaches the viewer as a zero and
//! an invitation's `im_session_id` reaches it as the fake parcel id the
//! accepting side parses back. The two inventory *offers*, 4 and 9, are here as
//! well (Q907), over the same socket and the same seated viewer, with the
//! inventory service `InventoryTransferModule.cs` 445, 457, 483 and 491 read
//! through unreachable for most of them, so the two missing-copy paths are the
//! ones witnessed — 447-448's and 459-460's drop for `InventoryOffered`,
//! 499-502's one-byte bucket for `TaskInventoryOffered`. What an unreachable
//! service cannot show is the bulk update a reachable one answers with, and
//! [`OfferStub`] is that reachable one: it answers a folder read whose contents
//! read then fails, and an item read that answers a row. The order a reachable
//! service's *folder* answer writes goes out as a packet a feed carries, so
//! `the_bulk_update_precedes_the_offer_that_announces_it` reads it there, because
//! `Scene::deliver_offer` is where the order is written and a viewer feed is the
//! only place it can be read back in sequence. An item's update is not such a
//! packet — 451 and 461 hand the row to `SendBulkUpdateInventory`, which queues
//! an element on the recipient's event queue — so
//! `an_item_offer_sends_the_row_the_service_answered` reads that order off the
//! give sink the frame queues it through.
//!
//! The pin is `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (REFERENCES.md). The
//! four files behind what these tests drive are `MessageTransferModule.cs` and
//! `InstantMessageModule.cs` under
//! `Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/`, and
//! `InventoryTransferModule.cs` and `LureModule.cs` under the avatar folders
//! beside them.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::extract::State;
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use ferroan_http::control_plane::ControlPlaneAccess;
use ferroan_http::{Field, FieldMap, build_xml_response};
use ferroan_region::config::{Messaging, RemoteAdminSettings};
use ferroan_region::grid_instant_message::{self, Handler};
use ferroan_region::grid_send::{GridSendRoute, GridSendSettings};
use ferroan_region::groups::GroupsClient;
use ferroan_region::inventory::InventoryClient;
use ferroan_region::offer_drive::{OFFER_JOBS, OfferJob};
use ferroan_region::remote_admin::{RemoteAdmin, Reply};
use ferroan_scene::land_id;
use ferroan_scene::terse::ViewerFeed;
use ferroan_scene::{
    AvatarLook, AvatarPacket, DeleteRights, GodController, ObjectGroup, Presence, TerrainFrame,
    ViewerLink, instant_message::OutboundMessage,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use uuid::Uuid;

/// The recipient who is here.
const RECIPIENT: Uuid = Uuid::from_u128(0x868_0001);
/// The second recipient, who takes the message whose timestamp the pin fills.
const OTHER: Uuid = Uuid::from_u128(0x868_0002);
/// The sender in the region that posted, which the packet carries as the agent
/// block's id and is not either recipient.
const SENDER: Uuid = Uuid::from_u128(0x868_0003);
/// The session id, which is not nil, so the packet's `id` is it and not the XOR
/// `LLClientView.cs` 1197-1200 writes for a nil one.
const SESSION: Uuid = Uuid::from_u128(0x868_0004);
/// The region the *sending* region named. The packet carries this and not the
/// region this one is.
const REMOTE_REGION: Uuid = Uuid::from_u128(0x868_0005);
/// An address the published set does not name. The loopback socket cannot
/// present it, so the two cases that need it call the handler directly.
fn outsider() -> IpAddr {
    IpAddr::from([10, 0, 0, 8])
}
/// The estate's parent the body carries.
const ESTATE: u32 = 4;
/// The bucket the body carries, which the packet copies and does not re-encode.
const BUCKET: [u8; 1] = [7];
/// The sender's name and the text, neither of which is anything else's.
const NAME: &str = "Remote Sender";
const TEXT: &str = "hello from the next region over";
/// The timestamp the body carries, which 162-163 leaves alone.
const STAMP: u32 = 1_710_000_000;
/// The longest the wait for a packet the frame's own thread must post.
const ARRIVAL: Duration = Duration::from_secs(30);
/// The window that proves nothing arrives for a dialog the filter refuses. The
/// post happens before the reply is written, so by the time the socket answers
/// the frame has the message; the window is for the frame's own delivery thread.
const QUIET: Duration = Duration::from_millis(1_500);
/// The longest the wait for the send worker to write the region it remembered.
/// The worker writes the map after `post` returns and `post` returns after the
/// reply this viewer has already heard, so the map is always behind the feed and
/// by however long the reply's tail takes under load.
const REMEMBERED: Duration = Duration::from_secs(5);

/// `InstantMessageResponse` 441-448: one member `success`, and nothing else.
/// The spelling is `XmlRpcResponseSerializer`'s with `Formatting.None`.
fn reply_word(success: bool) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><params><param>\
         <value><struct><member><name>success</name><value><string>{}</string></value>\
         </member></struct></value></param></params></methodResponse>",
        if success { "TRUE" } else { "FALSE" }
    )
}

/// A `grid_instant_message` call carrying the fifteen members `ContainsKey`
/// tests at `MessageTransferModule.cs` 243-251, in the pin's order.
fn call(dialog: &str, offline: &str, timestamp: &str, to: Uuid) -> String {
    let members = [
        ("from_agent_id", SENDER.to_string()),
        ("to_agent_id", to.to_string()),
        ("im_session_id", SESSION.to_string()),
        ("timestamp", timestamp.to_owned()),
        ("from_agent_name", NAME.to_owned()),
        ("message", TEXT.to_owned()),
        ("dialog", dialog.to_owned()),
        ("from_group", "TRUE".to_owned()),
        ("offline", offline.to_owned()),
        ("parent_estate_id", ESTATE.to_string()),
        ("position_x", "1".to_owned()),
        ("position_y", "2".to_owned()),
        ("position_z", "3".to_owned()),
        ("region_id", REMOTE_REGION.to_string()),
        ("binary_bucket", "Bw==".to_owned()),
    ];
    let mut out = String::from(
        "<methodCall><methodName>grid_instant_message</methodName><params><param>\
         <value><struct>",
    );
    for (name, value) in members {
        out.push_str("<member><name>");
        out.push_str(name);
        out.push_str("</name><value><string>");
        out.push_str(&value);
        out.push_str("</string></value></member>");
    }
    out.push_str("</struct></value></param></params></methodCall>");
    out
}

/// The same body under another method name, for the two names the shared
/// server answers differently from `grid_instant_message`.
fn named(name: &str) -> String {
    call("AA==", "AA==", "1", RECIPIENT).replace("grid_instant_message", name)
}

/// The same call carrying the sixteenth member `MessageTransferModule.cs`
/// 253-264 reads while the module holds a key. The pin's `ContainsKey` test at
/// 243-251 does not reach it, so [`call`] leaves it out and every case that
/// needs one adds it here rather than posting a body the other cases do not.
fn keyed(body: &str, key: &str) -> String {
    body.replace(
        "</struct></value></param></params></methodCall>",
        &format!(
            "<member><name>message_key</name><value><string>{key}</string></value></member>\
             </struct></value></param></params></methodCall>"
        ),
    )
}

/// The same call with the session id the body carries replaced, for the
/// invitations whose `im_session_id` is not a session. `LureModule.cs` 158-162
/// fills that field with the fake parcel id of the lure target and 203-213
/// forwards it unchanged, so the value the viewer must read back is the one the
/// body arrived with.
fn lured(body: &str, id: Uuid) -> String {
    body.replace(&SESSION.to_string(), &id.to_string())
}

/// The node an offer names. It is the id 443, 455 and 457 read out of the bucket
/// for `InventoryOffered` and the id 482 and 490 read out of `im_session_id` for
/// `TaskInventoryOffered`, so one uuid serves both dialogs, both reads, and a
/// service that cannot answer names it either way.
const OFFERED: Uuid = Uuid::from_u128(0x907_0006);
/// `AssetType.Texture`, which is what `fixtures/instant-message/cases.json`'s
/// `off-item` case puts at `binaryBucket[0]` (`AP////////////////////8=`) and
/// what `fixtures/give/cases.json`'s `enums.assetType` block — read from the
/// OpenMetaverse build Tranquillity ships — names `0`. 435-437's switch names
/// only `Folder` 8, `Link` 24 and `LinkFolder` 25, so every other byte reaches
/// 453's `else` and the read at 457 is a `GetItem` and not a `GetFolder`.
const ITEM_ASSET_TYPE: i8 = 0;
/// The asset and the creator of the row [`OfferStub`] answers a `GETITEM` with,
/// neither of which is any other case's uuid, so an element that carried one of
/// them in another slot reads wrong.
const ITEM_ASSET: Uuid = Uuid::from_u128(0x907_0007);
const ITEM_CREATOR: Uuid = Uuid::from_u128(0x907_0008);
/// The row [`OfferStub`] answers a `GETITEM` with, and deliberately not
/// [`OFFERED`], which is the id the bucket names and 443 and 455 read out of it.
/// 461 hands this row to `SendBulkUpdateInventory` and 467 writes its own `ID` —
/// 761's `BuildItem`, parsed out of the reply — into the rewritten bucket, so
/// which of the two a port writes is the whole of what distinguishes it from one
/// that copies the request's bytes. [`rewritten_item_bucket`] is what 465-467
/// leaves behind.
const ITEM_NODE: Uuid = Uuid::from_u128(0x907_0009);
/// The `binary_bucket` member as [`call`] writes it: one byte, `[7]`, which 431
/// refuses for `InventoryOffered` and 474 admits for `TaskInventoryOffered`.
const ONE_BYTE_MEMBER: &str =
    "<member><name>binary_bucket</name><value><string>Bw==</string></value></member>";

/// The seventeen-byte bucket 431 admits: an asset type byte and a node's sixteen
/// bytes at offset 1, the shape 443 and 455 read. The type is a folder's, so 441's
/// branch is the one taken and the read is a `GetFolder` of [`OFFERED`].
fn offer_bucket() -> Vec<u8> {
    let mut bucket = vec![ferroan_scene::inventory_transfer::ASSET_TYPE_FOLDER as u8];
    bucket.extend_from_slice(OFFERED.as_bytes());
    bucket
}

/// The same seventeen bytes with [`ITEM_ASSET_TYPE`] in the type slot, which is
/// the byte `off-item` carries and the one 441's `else` at 453 takes, so 457's
/// read is the item's and not the folder's. These are the bytes the wire carried
/// and not what 469 posts: [`rewritten_item_bucket`] is what the rewrite leaves.
fn item_offer_bucket() -> Vec<u8> {
    let mut bucket = vec![ITEM_ASSET_TYPE as u8];
    bucket.extend_from_slice(OFFERED.as_bytes());
    bucket
}

/// What 465-467 leaves `im.binaryBucket` holding for [`item_offer_bucket`]: 466's
/// type byte and 467's `copyID`, which is the row [`OfferStub`] answered and not
/// the id the bucket named. The two differ in the sixteen bytes 467 writes and
/// agree in length, so a port that copies the request's chunk instead of the row's
/// passes a recorded line that carries only the length, which is why the stub
/// answers a row of another id.
fn rewritten_item_bucket() -> Vec<u8> {
    let mut bucket = vec![ITEM_ASSET_TYPE as u8];
    bucket.extend_from_slice(ITEM_NODE.as_bytes());
    bucket
}

/// The same call carrying another `binary_bucket`, base64 as the wire carries it.
/// The two offer cases need a bucket [`call`] does not write, and a body built
/// here rather than a shared constant keeps every other case posting the same
/// bytes it posted before.
fn bucketed(body: &str, bucket: &[u8]) -> String {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let member = format!(
        "<member><name>binary_bucket</name><value><string>{}</string></value></member>",
        STANDARD.encode(bucket)
    );
    assert!(
        body.contains(ONE_BYTE_MEMBER),
        "the body carries no `binary_bucket` member to replace"
    );
    body.replace(ONE_BYTE_MEMBER, &member)
}

/// Post one body to `base` and read the acknowledgement. Every case that uses it
/// expects `"TRUE"`, which is what `MessageTransferModule.cs` 409 answers: the
/// reply is the presence search's and not the subscriptions' doing, so a dialog
/// that reaches a recipient here and is taken by nobody still answers `"TRUE"`.
async fn acknowledged(client: &reqwest::Client, base: &str, body: &str) {
    let posted = client
        .post(base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(body.to_owned())
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true)
    );
}

/// A running region with no stored objects: the presences are all the pin's
/// loop at 402-411 searches for.
async fn region() -> Arc<TerrainFrame> {
    Arc::new(TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None).unwrap())
}

/// A handler for a region whose `[Messaging]` gates all left their module on: the
/// name is in the dictionary `PostInitialise` 103-109 fills and all three
/// subscriptions are on the dispatch point — `InstantMessageModule`'s text one,
/// `InventoryTransferModule`'s answers and `LureModule`'s invitations. A test that
/// needs one of them off reaches the gate through [`grid_instant_message::attach`]
/// or through [`Handler::new`] itself, which is where the config readers are
/// separate.
///
/// The group subscription is `None` here, which is `GroupsModule.RegionLoaded`
/// 130-131 returning on `!m_groupsEnabled` and not a gap in this harness: Q942's
/// first finding is witnessed in
/// `src/grid_instant_message.rs`, over a handler built with it on, and the five
/// fixture cases behind it are `src/group_notice_delivery/tests.rs`.
fn handler(frame: &Arc<TerrainFrame>) -> Handler {
    handler_with(frame, None)
}

/// [`handler`] with an offer worker's queue behind the inventory arm (Q907).
/// `None` is the arm with nowhere to hand an offer, which is what a region whose
/// frame never started the worker looks like from here; the tests that need the
/// hand-over pass a sender from [`offer_worker`].
fn handler_with(frame: &Arc<TerrainFrame>, offers: Option<mpsc::Sender<OfferJob>>) -> Handler {
    Handler::new(
        Some(Arc::clone(frame)),
        ControlPlaneAccess::default(),
        &Messaging {
            enabled: true,
            message_key: String::new(),
            text_subscriber: true,
            inventory_subscriber: true,
            lure_subscriber: true,
        },
        offers,
        None,
    )
}

/// An offer worker whose inventory service cannot be reached, and the sender the
/// arm holds (Q907).
///
/// `http://127.0.0.1:1` is a port nothing listens on, so every read the worker
/// makes fails at once and `InventoryClient` answers the transport error, which
/// `offer_drive` reads the way the pin's connector reads a caught exception: as a
/// missing copy. What that witnesses is 447-448's and 459-460's drop for
/// `InventoryOffered`, and 485-486's and 493-495's post without an update for
/// `TaskInventoryOffered`. What it cannot witness is the bulk update a reachable
/// service answers with, and `the_bulk_update_precedes_the_offer_that_announces_it`
/// below is where that order is read back.
///
/// The handle comes back beside the sender so a test holds the worker for as long
/// as it holds the frame. Dropping the handle does not stop the task, and a task
/// that outlived its test would post into a feed nothing reads.
async fn offer_worker(
    frame: &Arc<TerrainFrame>,
) -> (mpsc::Sender<OfferJob>, tokio::task::JoinHandle<()>) {
    let inventory = InventoryClient::new("http://127.0.0.1:1", reqwest::Client::new())
        .expect("a URI is a URI whether anything listens behind it or not");
    let (sender, inbox) = mpsc::channel(OFFER_JOBS);
    let worker = ferroan_region::offer_drive::spawn(Arc::clone(frame), inbox, inventory);
    (sender, worker)
}

/// A stub inventory service that answers the two reads an offer makes and nothing
/// else (Q907's review FIX).
///
/// [`offer_worker`]'s service is unreachable, so every read fails and the walk is
/// never reached: what those cases witness is 447-448's and 459-460's drop and
/// 485-486's and 493-495's post without an update. An offer whose *folder* read
/// answers and whose *contents* read then fails is a different failure with a
/// different answer at the pin, and no unreachable service can show it.
///
/// `GETFOLDER` (`XInventoryServicesConnector.cs` 630-648) answers the folder the
/// body's `ID` names, which is 443's and 455's id for dialog 4 and 482's and 490's
/// session id for dialog 9. Every other method answers an HTTP 500 with no body,
/// which [`InventoryClient`]'s post turns into `InventoryError::Transport` before
/// it reads anything, because the status is not a success. At the pin that status
/// is an exception `GetFolderContent`'s `catch` at 231-234 takes, and 236 then
/// returns the collection 203-208 built — the empty one, for a read that never
/// parsed. Only 215-216's `CheckReturn` false answers null, and only that null
/// makes `LLClientView.cs` 2738's read and 2739's `contents.Items` throw.
///
/// `GETITEM` (`XInventoryServicesConnector.cs` 536-561) answers one row, and the
/// row's own `ID` cell — 761's `BuildItem` — is what 467 writes into the rewritten
/// bucket and what 461 hands to `SendBulkUpdateInventory`. This stub answers a
/// row whose `ID` is [`ITEM_NODE`] and not the id the body named. A conforming
/// service cannot: 544 asks for one row by the id it is given. It does it anyway
/// for the reason `fixtures/instant-message/cases.json`'s `off-item` case gives
/// its node an id the bucket does not name — a recorded line carries only the
/// bucket's length, so a differing id is the only way the two can be told apart,
/// and a port that writes the id it read rather than the id the row answered
/// passes every recorded case either way.
///
/// The row's shape is `EncodeItem` (`XInventoryInConnector.cs` 736-770) as
/// `ServerUtils.BuildXmlResponse` serialises it, the transcription `give_drive`'s
/// and `iar_drive`'s own mocks write, and every field is one `build_item` reads.
///
/// `GETFOLDER` still echoes the id it was asked for, because the two folder cases
/// are about the walk and the block its first packet carries names the folder the
/// read answered; 467's rewrite is witnessed on the item arm alone.
///
/// The methods are recorded, because a stub that was never reached answers nothing
/// and every assertion in the cases below would then pass on an offer that
/// never asked for anything.
struct OfferStub {
    methods: std::sync::Mutex<Vec<String>>,
    contents: ContentsAnswer,
}

/// What the stub answers the walk's *contents* read with. The two answers are
/// the two faces the pin's `catch` takes, and they are not one answer: an HTTP
/// error never reaches a reader, while a 200 whose body the reader refuses does,
/// and only the second one tells a decode that swallows a failure apart from one
/// that keeps it.
#[derive(Clone, Copy)]
enum ContentsAnswer {
    /// An HTTP 500 with no body, which [`InventoryClient::post`] turns into
    /// `InventoryError::Transport` before it reads anything.
    HttpError,
    /// An HTTP 200 carrying [`UNPARSEABLE_CONTENTS`], which the pin's
    /// `ParseXmlResponse(Stream)` raises `XmlException` on and Ferroan's
    /// `parse_xml_response_stream` answers `InventoryError::Reply` for.
    Unparseable,
}

/// A 200 reply the pin's stream reader throws on, copied byte for byte from
/// `fixtures/http/xml-stream-uppercase-hex-ref-before-root.json`'s `input`,
/// which records that body's pin answer as `"stream_error": "XmlException"` and
/// whose `"string_parsed"` is `{}`. `crates/ferroan-http/tests/oracle_fixtures.rs`
/// replays it and asserts `parse_xml_response_stream` fails on it, so the refusal
/// is witnessed on both sides of the port and not argued here.
///
/// It is an inventory-shaped reply and not a random one: two item rows behind a
/// paragraph of text, which is what a service answers when it has a message and
/// rows to send. The upper-case `&#X` is what the reader stops at — it takes the
/// `&#`, looks for a decimal digit and finds the `X` — so the rows behind it are
/// never reached, which is the whole of the loss this round's FIX is about.
const UNPARSEABLE_CONTENTS: &str = concat!(
    "<p>Inventory unavailable &#X2014; retry later</p>",
    "<ServerResponse>",
    "<item><ID>00000000-0000-0000-0000-0000000000d1</ID><Name>one</Name></item>",
    "<item><ID>00000000-0000-0000-0000-0000000000d2</ID><Name>two</Name></item>",
    "</ServerResponse>",
);

impl OfferStub {
    fn new() -> Arc<Self> {
        Self::answering(ContentsAnswer::HttpError)
    }

    /// [`OfferStub::new`] with another answer for the contents read.
    fn answering(contents: ContentsAnswer) -> Arc<Self> {
        Arc::new(Self {
            methods: std::sync::Mutex::new(Vec::new()),
            contents,
        })
    }

    /// The `METHOD` values the stub was asked for, in order.
    fn methods(&self) -> Vec<String> {
        self.methods
            .lock()
            .expect("the stub's own mutex, held across no await")
            .clone()
    }

    fn router(self: &Arc<Self>) -> axum::Router {
        let stub = Arc::clone(self);
        axum::Router::new().route(
            "/xinventory",
            axum::routing::post(move |request: axum::extract::Request| {
                let stub = Arc::clone(&stub);
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 64 * 1024)
                        .await
                        .unwrap_or_default();
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    let method = form_field(&body, "METHOD");
                    stub.methods
                        .lock()
                        .expect("the stub's own mutex, held across no await")
                        .push(method.clone());
                    match method.as_str() {
                        "GETFOLDER" => {
                            // The folder the body names, echoed back with its own
                            // id: the walk reads the collection of the folder 445
                            // or 483 answered, and a stub that answered a fixed id
                            // would name a folder the read never asked for.
                            let id = Uuid::parse_str(&form_field(&body, "ID"))
                                .unwrap_or(Uuid::nil())
                                .to_string();
                            (
                                axum::http::StatusCode::OK,
                                format!(
                                    r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><folder type="List"><ParentID>{parent}</ParentID><Type>2</Type><Version>1</Version><Name>Offered</Name><Owner>{owner}</Owner><ID>{id}</ID></folder></ServerResponse>"#,
                                    parent = Uuid::nil(),
                                    owner = RECIPIENT,
                                ),
                            )
                        }
                        "GETITEM" => (axum::http::StatusCode::OK, item_reply()),
                        // Every other method is the contents read the walk makes,
                        // which is the failure the folder cases are about.
                        _ => match stub.contents {
                            ContentsAnswer::HttpError => (
                                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                                String::new(),
                            ),
                            ContentsAnswer::Unparseable => (
                                axum::http::StatusCode::OK,
                                UNPARSEABLE_CONTENTS.to_owned(),
                            ),
                        },
                    }
                }
            }),
        )
    }
}

/// `GETITEM`'s answer: one row of the item, `EncodeItem`
/// (`XInventoryInConnector.cs` 736-770) as `ServerUtils.BuildXmlResponse`
/// serialises it, with every field `build_item` reads. The type and inventory
/// type are [`ITEM_ASSET_TYPE`]'s, so the row agrees with the bucket byte that
/// sent it, and its `ID` is [`ITEM_NODE`] and not the one the body named.
fn item_reply() -> String {
    format!(
        r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List"><AssetID>{asset}</AssetID><AssetType>{ty}</AssetType><BasePermissions>0</BasePermissions><CreationDate>1700000000</CreationDate><CreatorId>{creator}</CreatorId><CreatorData></CreatorData><CurrentPermissions>0</CurrentPermissions><Description>Offered Item</Description><EveryOnePermissions>0</EveryOnePermissions><Flags>0</Flags><Folder>{folder}</Folder><GroupID>{group}</GroupID><GroupOwned>False</GroupOwned><GroupPermissions>0</GroupPermissions><ID>{id}</ID><InvType>{ty}</InvType><Name>Offered Item</Name><NextPermissions>0</NextPermissions><Owner>{owner}</Owner><SalePrice>0</SalePrice><SaleType>0</SaleType></item></ServerResponse>"#,
        asset = ITEM_ASSET,
        ty = ITEM_ASSET_TYPE,
        creator = ITEM_CREATOR,
        folder = Uuid::nil(),
        group = Uuid::nil(),
        id = ITEM_NODE,
        owner = RECIPIENT,
    )
}

/// One `application/x-www-form-urlencoded` field's value, or the empty text when
/// the body carried no such field. The bodies [`InventoryClient`] posts carry a
/// method name and uuids and need no escape, so a decoder that decoded nothing
/// would read them; it decodes anyway because the field it reads is the one that
/// decides the stub's answer.
fn form_field(body: &str, name: &str) -> String {
    body.split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_owned())
        .unwrap_or_default()
}

/// One offer driven over a socket against [`OfferStub`]: the kinds of packet the
/// seated viewer heard in order, the bulk update the frame sent, the message that
/// ended the wait, and the methods the stub was asked for.
///
/// The drain keeps the bulk update and not only its kind, because the difference
/// between "a packet arrived" and "the pin's folder block arrived" is the whole of
/// what a failed contents read costs: 2730 adds the folder's block before the read
/// at 2738, so an empty collection still sends that block, and a block naming
/// another folder would mean the walk ran over something the service never
/// answered.
async fn offered_over_a_stub(
    dialog: &str,
) -> (
    Vec<&'static str>,
    Option<ferroan_protocol::msgs::BulkUpdateInventory>,
    Option<ferroan_protocol::msgs::ImprovedInstantMessage>,
    Vec<String>,
) {
    offered_over_a_stub_with(dialog, ContentsAnswer::HttpError).await
}

/// [`offered_over_a_stub`] with the contents read answered another way.
async fn offered_over_a_stub_with(
    dialog: &str,
    contents: ContentsAnswer,
) -> (
    Vec<&'static str>,
    Option<ferroan_protocol::msgs::BulkUpdateInventory>,
    Option<ferroan_protocol::msgs::ImprovedInstantMessage>,
    Vec<String>,
) {
    let frame = region().await;
    let stub = OfferStub::answering(contents);
    let service = serve(stub.router()).await;
    let inventory =
        InventoryClient::new(&service, reqwest::Client::new()).expect("the stub names an endpoint");
    let (sender, inbox) = mpsc::channel(OFFER_JOBS);
    let worker = ferroan_region::offer_drive::spawn(Arc::clone(&frame), inbox, inventory);
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    settle(&feed).await;
    let base = layer_listener(handler_with(&frame, Some(sender))).await;

    acknowledged(
        &reqwest::Client::new(),
        &base,
        &bucketed(
            &call(dialog, "AA==", &STAMP.to_string(), RECIPIENT),
            &offer_bucket(),
        ),
    )
    .await;

    let mut kinds = Vec::new();
    let mut bulk = None;
    let mut message = None;
    let deadline = Instant::now() + ARRIVAL;
    while Instant::now() < deadline && message.is_none() {
        for packet in feed.take_avatar_packets(64) {
            match packet {
                AvatarPacket::BulkUpdate(update) => {
                    kinds.push("bulk_update");
                    bulk.get_or_insert(*update);
                }
                AvatarPacket::InstantMessage(incoming) => {
                    kinds.push("instant_message");
                    message = Some(*incoming);
                }
                _ => kinds.push("other"),
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let methods = stub.methods();
    drop(worker);
    (kinds, bulk, message, methods)
}

/// Attach `agent` to `feed`, seat the login pose and then complete the arrival,
/// the way a viewer's login leaves them: a presence the frame's `seated` answers
/// for, a root, and an open circuit whose feed the test reads.
///
/// The arrival is not decoration. `ScenePresence` sets `IsChildAgent` true in
/// its constructor (1185) and only `MakeRootAgent` (1484), which
/// `CompleteMovement` reaches (2375), clears it, so a presence the frame holds
/// between the two is a child to the pin; the search at 402-411 raises on a
/// recipient that is *not* a child, finds nobody in one and answers `"FALSE"`,
/// which is what every case here would answer if it stopped at the pose.
/// `TerrainFrame::arrive` is the door the region's own login arrival runs
/// (`scene_call.rs`, `SceneCall::Arrive`).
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
                god: GodController::default(),
            },
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    let pose = Presence {
        position: [96.0, 96.0, 20.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        velocity: [0.0, 0.0, 0.0],
        control_flags: 0,
        draw_distance: 255.0,
    };
    frame
        .post_login(agent, pose, Uuid::nil())
        .unwrap()
        .wait()
        .await
        .unwrap();
    frame
        .arrive(agent, pose, [1.0, 0.0, 0.0])
        .unwrap()
        .wait()
        .await
        .unwrap();
}

/// The first instant-message packet off `feed` before `deadline`, or `None`.
/// Every other packet the frame sent is taken and dropped: the arrival seeds
/// the feed too.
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

/// The region `route` last remembered for `agent`, waiting up to `deadline` for
/// one to appear.
///
/// The remembered region is the send worker's and not the delivery's:
/// `grid_send.rs` 523 writes the map after `post` returns, and `post` returns
/// after the reply that carried this viewer's message, so the map is written
/// strictly after the packet [`wait_for_message`] waits for and nothing else
/// orders the two. A route that never remembers reads back `None` at the deadline
/// and still fails the assertion beside it.
async fn wait_remembered(route: &GridSendRoute, agent: Uuid, deadline: Instant) -> Option<Uuid> {
    loop {
        let found = route.remembered(agent);
        if found.is_some() || Instant::now() >= deadline {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Take and discard everything `feed` holds, so the packets a test's own action
/// produces are the only ones it reads back.
///
/// `seat` completes a login and the frame posts what a login posts, so those
/// packets are on the feed before any offer is sent and are not the offer's. The
/// wait is three consecutive empty drains and not one, because the frame posts on
/// its own thread and a single empty read can land between two of them.
async fn settle(feed: &ViewerFeed) {
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut quiet = 0;
    while Instant::now() < deadline && quiet < 3 {
        if feed.take_avatar_packets(256).is_empty() {
            quiet += 1;
        } else {
            quiet = 0;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// The kinds of packet `feed` sent, in the order the frame sent them, waiting up
/// to `deadline` for an `InstantMessage` to end the wait.
///
/// [`wait_for_message`] answers one question and drops everything it read on the
/// way to it. Q907's bulk update is exactly such a packet: it arrives *before* the
/// offer that announces it, and the order between the two is the whole of what
/// `InventoryTransferModule.cs` 451 and 461 fix against 469 and 504. So this keeps
/// every packet it reads and names the kind, and a reversed order reads back as
/// `["instant_message", "bulk_update"]` rather than passing as two arrivals. The
/// packet that ended the wait comes back beside the kinds, so a test that asserts
/// the order and asserts the packet's contents reads the feed once.
async fn drain_until_message(
    feed: &ViewerFeed,
    deadline: Instant,
) -> (
    Vec<&'static str>,
    Option<ferroan_protocol::msgs::ImprovedInstantMessage>,
) {
    let mut kinds = Vec::new();
    while Instant::now() < deadline {
        for packet in feed.take_avatar_packets(64) {
            match packet {
                AvatarPacket::BulkUpdate(_) => kinds.push("bulk_update"),
                AvatarPacket::InstantMessage(message) => {
                    kinds.push("instant_message");
                    return (kinds, Some(*message));
                }
                // Anything else on the feed is the arrival's own seeding and not
                // an offer; naming it keeps a stray packet from reading as an
                // absence of one.
                _ => kinds.push("other"),
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    (kinds, None)
}

/// A listener on an ephemeral loopback port, served the way `main.rs` serves
/// one: with connect info, because the pin compares the caller's address against
/// the published set and a server started without it has none to compare.
async fn serve(app: axum::Router) -> String {
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind an ephemeral port");
    serve_on(app, socket).await
}

/// [`serve`] over a listener already bound, for a test that has to name the
/// address the app serves before it builds the app — the CAPS registry takes its
/// base URL from the port it will be reached on.
async fn serve_on(app: axum::Router, socket: tokio::net::TcpListener) -> String {
    let address = socket.local_addr().expect("the bound address");
    tokio::spawn(async move {
        axum::serve(
            socket,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .expect("the listener serves");
    });
    format!("http://{address}/")
}

/// A listener serving the layer mount, which is what `startup.rs` takes when
/// `[RemoteAdmin]` is off or refused and this port has no XML-RPC dispatcher of
/// its own.
async fn layer_listener(handler: Handler) -> String {
    serve(grid_instant_message::mount(
        axum::Router::new(),
        Arc::new(handler),
    ))
    .await
}

/// A listener serving the shared server the way `main.rs` serves one when
/// `port = 0` puts the admin on the region's own port: `RemoteAdmin`'s
/// middleware owns `/`, and the dispatch answers the name before the plugin's
/// password and address checks.
async fn shared_listener(admin: Arc<RemoteAdmin>, handler: Handler) -> String {
    admin.set_grid_instant_message(Arc::new(handler)).await;
    serve(
        axum::Router::new()
            .fallback(not_found)
            .layer(axum::middleware::from_fn_with_state(
                admin,
                RemoteAdmin::middleware,
            )),
    )
    .await
}

async fn not_found() -> (axum::http::StatusCode, String) {
    (axum::http::StatusCode::NOT_FOUND, String::new())
}

/// An XML-RPC post to `base`, read as the pin's `HandleXmlRpcRequests` answers:
/// the status, whether 1260's CORS header went out, and the reply. The header is
/// read before the body, because `bytes` takes the response.
async fn xml_post(client: &reqwest::Client, base: &str, body: &str) -> (u16, bool, String) {
    let posted = client
        .post(base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(body.to_owned())
        .send()
        .await
        .expect("the port answers");
    let cors = posted.headers().contains_key("access-control-allow-origin");
    let status = posted.status().as_u16();
    let text = String::from_utf8_lossy(&posted.bytes().await.expect("the reply")).to_string();
    (status, cors, text)
}

/// The address a listener's URL names, for the posts that go over a socket of
/// their own rather than through `reqwest`.
fn address_of(base: &str) -> SocketAddr {
    base.trim_start_matches("http://")
        .trim_end_matches('/')
        .parse()
        .expect("the listener bound an address")
}

/// How long one raw post waits for the reply. A port that answers its bound has
/// answered by the time it has read what the bound asks for, so a post still
/// waiting at this point is one that never answered, and that is the failure this
/// budget reports rather than a slow host.
const REPLY_BUDGET: Duration = Duration::from_secs(60);

/// The head of one raw post: the request line, the host, the content type, an
/// optional content encoding and a declared length.
fn raw_head(address: SocketAddr, encoding: Option<&str>, declared: usize) -> String {
    let mut head = format!("POST / HTTP/1.1\r\nHost: {address}\r\nContent-Type: text/xml\r\n");
    if let Some(encoding) = encoding {
        head.push_str(&format!("Content-Encoding: {encoding}\r\n"));
    }
    head.push_str(&format!("Content-Length: {declared}\r\n\r\n"));
    head
}

/// What one raw post got back.
struct RawReply {
    /// The status line's code.
    status: u16,
    /// Everything past the blank line, which a refusal must not carry.
    body: Vec<u8>,
}

/// Write one request over a plain socket and read the reply to the end of it.
///
/// # Why a socket and not `reqwest`
///
/// A body over the cap cannot be posted with `reqwest` on every host. The port
/// answers 413 and closes while the client is still writing the body, and
/// `windows-latest` reports that out of the send as `WSAECONNABORTED` (10053), so
/// the reply is lost and the test fails on the one host whose log cannot show it;
/// Linux usually finishes the write first and reads the answer. `reqwest` offers
/// no way to write only what the port reads, and a retry or a Windows-only skip
/// would hide the bound instead of proving it, so the over-cap posts here go over
/// a socket of their own the way `an_oversized_body_is_refused` in
/// `tests/remote_admin.rs` does.
///
/// The caller writes the head and **only the bytes the port reads before it
/// answers**, so the port holds nothing unread in its receive queue when it
/// closes and the connection ends with the port's `FIN` and not with a reset.
/// `read_to_end` answering `Ok` is the witness for that budget: a port that closed
/// with bytes it had not read resets the connection, and that arrives here as an
/// error and not as an end of stream.
async fn raw_post(address: SocketAddr, head: &str, body: &[u8]) -> RawReply {
    let mut stream = tokio::net::TcpStream::connect(address)
        .await
        .expect("the port is listening");
    stream
        .write_all(head.as_bytes())
        .await
        .expect("the head goes out");
    stream.write_all(body).await.expect("the body goes out");
    stream.flush().await.expect("the request is flushed");
    let mut wire = Vec::new();
    let read = tokio::time::timeout(REPLY_BUDGET, stream.read_to_end(&mut wire)).await;
    match read {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => panic!("the port reset the connection before it answered: {error}"),
        Err(_) => panic!(
            "the port never answered a request of {} bytes within {REPLY_BUDGET:?}",
            head.len() + body.len()
        ),
    }
    let split = wire
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("the reply carries a blank line");
    let reply_head = String::from_utf8_lossy(&wire[..split]).to_string();
    let status = reply_head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .expect("the status line carries a code");
    RawReply {
        status,
        body: wire[split + 4..].to_vec(),
    }
}

/// The head and the body of one over-cap post to `address`, and so the bytes the
/// port reads before it answers.
///
/// The two mounts refuse at different places and so read different amounts, and
/// the budget has to follow or the client is writing into a socket the port has
/// already closed. The layer mount's own cap is the message cap and
/// `HttpRequest.cs` 327-328 refuses a declared length past it before a body byte
/// is read, so its budget is no body at all. The shared mount's raw cap is the
/// admin's 250 MiB, which a message-sized body does not reach, so it reads frames
/// until the message cap is crossed and its budget is the cap and one byte — the
/// opening that names the method included, because the cap the rest of the body is
/// read under is chosen by that name.
///
/// A body exactly one byte past the cap is the smallest one whose every proper
/// prefix is the cap or less, so the frame that crosses it is the one carrying its
/// last byte, and all of it has been read by the time the port answers.
fn over_cap_post(address: SocketAddr, layer: bool, sample: &[u8]) -> (String, Vec<u8>) {
    let budget = grid_instant_message::MAX_REQUEST_BODY + 1;
    assert!(
        sample.len() >= budget,
        "the sample does not reach the budget: {} of {budget}",
        sample.len()
    );
    let body = if layer {
        Vec::new()
    } else {
        sample[..budget].to_vec()
    };
    (raw_head(address, None, budget), body)
}

fn settings() -> RemoteAdminSettings {
    RemoteAdminSettings {
        enabled: true,
        port: 0,
        bind_ip_address: String::new(),
        access_password: "s3cret-pass".to_owned(),
        access_ip_addresses: Vec::new(),
        enabled_methods: "all".to_owned(),
        region_limit: None,
        create_region_enable_voice: None,
        create_region_public: None,
        region_file_template: None,
    }
}

/// The seconds since the epoch, read before a post whose timestamp the pin must
/// fill, so the packet's is bounded against the run's own clock and not against
/// a constant.
fn seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// A region, two seated viewers and a handler on the layer mount: the message
/// arrives over the socket, the reply is the pin's and every field the body
/// carried reaches the packet the viewer hears.
#[tokio::test]
async fn a_message_from_another_region_reaches_the_viewer_here() {
    let frame = region().await;
    let feed = frame.new_feed();
    let other_feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    seat(&frame, OTHER, &other_feed).await;
    let base = layer_listener(handler(&frame)).await;
    let client = reqwest::Client::new();

    // A timestamp the body carries: `if (im.timestamp == 0)` at 162 leaves it.
    let posted = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(call("AA==", "AQ==", &STAMP.to_string(), RECIPIENT))
        .send()
        .await
        .expect("the root answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true),
        "InstantMessageResponse 441-448 and nothing else"
    );

    let message = wait_for_message(&feed, Instant::now() + ARRIVAL)
        .await
        .expect("the viewer heard the message");
    let (agent, block) = (&message.agent_data, &message.message_block);
    assert_eq!(agent.agent_id, SENDER, "fromAgentID, not either recipient");
    assert_eq!(agent.session_id, Uuid::nil(), "LLClientView.cs 1183");
    assert_eq!(block.to_agent_id, RECIPIENT);
    assert_eq!(block.id, SESSION, "the session id, which is not nil");
    assert_eq!(block.dialog, 0, "InstantMessageDialog.MessageFromAgent");
    assert!(block.from_group, "the body's from_group TRUE");
    // 158-159 is `if (client != null) im.offline = 0;` and the inbound call has
    // no client, so the byte the sending region wrote survives.
    assert_eq!(block.offline, 1, "158-159 did not run");
    assert_eq!(block.parent_estate_id, ESTATE);
    assert_eq!(
        block.region_id, REMOTE_REGION,
        "the sending region's id, not this one's"
    );
    assert_eq!(block.position.to_array(), [1.0, 2.0, 3.0]);
    assert_eq!(
        block.from_agent_name,
        format!("{NAME}\0").into_bytes(),
        "the name and the NUL LLClientView.cs 1206 writes"
    );
    assert_eq!(
        block.message,
        format!("{TEXT}\0").into_bytes(),
        "the text and the NUL 1211 writes"
    );
    assert_eq!(block.binary_bucket, BUCKET, "copied, not re-encoded");
    assert_eq!(block.timestamp, STAMP, "162 left it alone");
    assert_eq!(message.omitted_trailing_blocks, 0);

    // A zero timestamp: 162-163 fills it with the clock, which is the one field
    // no two runs share and so is bounded against the run's own wall clock.
    let before = seconds();
    let posted = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(call("AA==", "AA==", "0", OTHER))
        .send()
        .await
        .expect("the root answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true)
    );
    let filled = wait_for_message(&other_feed, Instant::now() + ARRIVAL)
        .await
        .expect("the second viewer heard the message");
    let after = seconds();
    assert!(
        u64::from(filled.message_block.timestamp) >= before
            && u64::from(filled.message_block.timestamp) <= after,
        "the timestamp {} is outside the run's {before}..{after}",
        filled.message_block.timestamp
    );
    assert_eq!(
        filled.message_block.offline, 0,
        "the second body's own offline byte"
    );
}

/// The shared server answers the name with no password. The pin's dictionary
/// lookup at `BaseHttpServer.cs` 1209-1213 runs before
/// `RemoteAdminPlugin.InvokeXmlRpcMethod` 215-242, so a name a region-wide
/// module registered is answered by that module and by no auth check of the
/// plugin's; a body that would answer 200 from a registered method tells the
/// arm from the not-found fault beside it.
#[tokio::test]
async fn the_shared_server_answers_the_name_without_a_password() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let admin = Arc::new(RemoteAdmin::new(&settings()).expect("a listener"));
    let base = shared_listener(Arc::clone(&admin), handler(&frame)).await;
    let client = reqwest::Client::new();

    let posted = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        // No password member at all: the plugin's own check would refuse it.
        .body(call("KQ==", "AA==", &STAMP.to_string(), RECIPIENT))
        .send()
        .await
        .expect("the root answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true)
    );
    let message = wait_for_message(&feed, Instant::now() + ARRIVAL)
        .await
        .expect("the viewer heard the message");
    assert_eq!(message.message_block.dialog, 41, "StartTyping");
    assert_eq!(
        message.message_block.from_agent_name,
        format!("{NAME}\0").into_bytes()
    );

    // A name the plugin *did* register still reaches the plugin's own auth, so
    // the arm above is a dispatch and not a hole in one: `InvokeXmlRpcMethod`
    // 215-242 checks the password before any body runs.
    let guarded = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(named("admin_broadcast"))
        .send()
        .await
        .expect("the root answers");
    assert_eq!(guarded.status().as_u16(), 200);
    let body = String::from_utf8_lossy(&guarded.bytes().await.expect("the reply")).to_string();
    assert!(
        body.contains("missing string parameter password"),
        "a registered name is still checked: {body}"
    );

    // A name nobody registered answers the pin's fault, with the name inside
    // brackets as 1262-1269 writes it.
    let unknown = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(named("not_a_method"))
        .send()
        .await
        .expect("the root answers");
    assert_eq!(unknown.status().as_u16(), 200);
    let body = String::from_utf8_lossy(&unknown.bytes().await.expect("the reply")).to_string();
    assert!(
        body.contains("not found") && body.contains("[not_a_method]"),
        "the not-found fault carries the name: {body}"
    );
}

/// Two refusals the socket cannot show on its own.
///
/// The first is the dialog filter: a dialog the viewer never shows is refused at
/// 146-156 and no packet goes out, while the reply still says `"TRUE"`, because
/// the pin raises the event and the event's subscriber returns. The second is
/// the privilege gate at 303-304, which only dialogs 25 and 250 reach: the same
/// caller an hour away is refused one dialog and answered on the other. Both
/// need a caller the loopback socket cannot present or a wait for nothing, so
/// the first goes through the socket and the second calls the handler.
#[tokio::test]
async fn a_dialog_the_viewer_does_not_show_reaches_nobody() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let handler = handler(&frame);
    let base = layer_listener(handler.clone()).await;
    let client = reqwest::Client::new();

    // `InstantMessageDialog.GroupInvitation` 3: not one of the five.
    let posted = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(call("Aw==", "AQ==", &STAMP.to_string(), RECIPIENT))
        .send()
        .await
        .expect("the root answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true),
        "the presence search answered true and the filter is not its business"
    );
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "146-156 returned before the packet"
    );

    // The privilege gate. Dialog 250 from an address the published set does not
    // name stops at 303-304, before the object is built and before any raise.
    let refused = handler
        .reply(
            call("+g==", "AA==", &STAMP.to_string(), RECIPIENT).as_bytes(),
            outsider().into(),
        )
        .await;
    let Reply::Xml { body, .. } = refused else {
        panic!("the refusal is a reply and not a fault");
    };
    assert_eq!(
        String::from_utf8_lossy(&body),
        reply_word(false),
        "MessageTransferModule.cs 303-304 calls the gate"
    );

    // The same caller and the same body on a dialog the gate does not reach:
    // a non-privileged dialog returns true before any address check.
    let answered = handler
        .reply(
            call("AA==", "AA==", &STAMP.to_string(), RECIPIENT).as_bytes(),
            outsider().into(),
        )
        .await;
    let Reply::Xml { body, .. } = answered else {
        panic!("the answer is a reply and not a fault");
    };
    assert_eq!(String::from_utf8_lossy(&body), reply_word(true));
    let message = wait_for_message(&feed, Instant::now() + ARRIVAL)
        .await
        .expect("the gate is not on dialog 0");
    assert_eq!(message.message_block.dialog, 0);
    assert_eq!(message.message_block.to_agent_id, RECIPIENT);
}

/// The script marker, carried from the HTTP boundary to the privilege gate on
/// both mounts.
///
/// `ScriptRequestEndPoint.Of` (`ScriptRequestEndPoint.cs` 47-53) wraps the
/// caller in a marker when the request carries `X-SecondLife-Shard` and leaves
/// it alone when it does not, and `ControlPlaneAccess.IsTrustedCaller` 216-219
/// refuses a marked caller with `remote is not ScriptRequestEndPoint` — ahead of
/// and independently of `IsTrustedAddress` 133, which trusts loopback at 139.
/// So loopback, which the socket here does present and an untrusted address does
/// not, still answers `"FALSE"` on dialog 250 once the marker is on the request.
/// The reply is the only observable: 250 is not one of the five `OnInstantMessage`
/// 146-156 passes, so neither caller raises a packet and the difference is at
/// 304's `FailureResponse()` and not at the viewer's feed.
///
/// Both mounts are covered because each builds the classification itself: the
/// layer mount in its own `root` handler and the shared one in
/// `RemoteAdmin::root_with`, which `RemoteAdmin::middleware` calls. A marker
/// dropped on either would leave that mount answering as though `IsTrustedCaller`
/// had no first clause, and the other would still pass.
#[tokio::test]
async fn the_script_marker_refuses_a_dialog_the_loopback_address_would_trust() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let mounts = [
        ("the layer mount", layer_listener(handler(&frame)).await),
        (
            "the shared mount",
            shared_listener(
                Arc::new(RemoteAdmin::new(&settings()).expect("a listener")),
                handler(&frame),
            )
            .await,
        ),
    ];
    let client = reqwest::Client::new();

    for (mount, base) in mounts {
        // Unmarked: loopback is in the trusted set, so 221-226 passes the dialog
        // through to 303's address test and the presence search finds the
        // recipient seated here. The reply is true and the dialog filter is the
        // reason nothing reaches the feed.
        let plain = client
            .post(&base)
            .header(reqwest::header::CONTENT_TYPE, "text/xml")
            .body(call("+g==", "AA==", &STAMP.to_string(), RECIPIENT))
            .send()
            .await
            .expect("the root answers");
        assert_eq!(plain.status().as_u16(), 200, "{mount}");
        assert_eq!(
            String::from_utf8_lossy(&plain.bytes().await.expect("the reply")),
            reply_word(true),
            "{mount}: 139 trusts loopback and the marker is not on the request"
        );

        // Marked: the same address, the same body, and 216-218's first clause
        // refuses it before 139 is ever read. 304 returns `FailureResponse()`,
        // which is 436-438's `InstantMessageResponse(false)`.
        let marked = client
            .post(&base)
            .header(reqwest::header::CONTENT_TYPE, "text/xml")
            .header("X-SecondLife-Shard", "inworld")
            .body(call("+g==", "AA==", &STAMP.to_string(), RECIPIENT))
            .send()
            .await
            .expect("the root answers");
        assert_eq!(marked.status().as_u16(), 200, "{mount}");
        assert_eq!(
            String::from_utf8_lossy(&marked.bytes().await.expect("the reply")),
            reply_word(false),
            "{mount}: ScriptRequestEndPoint is refused on a privileged dialog"
        );
        assert!(
            wait_for_message(&feed, Instant::now() + QUIET)
                .await
                .is_none(),
            "{mount}: 304 returned before the object was built"
        );
    }
}

/// A body over the cap, whose `message` is also over `im.message-bytes`. The two
/// refusals are told apart by the answer: the bound runs before the parse and
/// answers 413 with no body, while the field cap runs after it and answers a
/// parsed `success` false.
fn oversized() -> String {
    call("AA==", "AA==", &STAMP.to_string(), RECIPIENT).replace(
        TEXT,
        &"x".repeat(grid_instant_message::MAX_REQUEST_BODY + 1),
    )
}

/// `im.grid-inbound-body` on both mounts. The layer mount refuses a declared
/// length past its own cap at `HttpRequest.cs` 327-328 and reads no body byte at
/// all; the shared-server mount's raw cap is the admin's 250 MiB, so that leg does
/// not reach it and it names the method from the body's opening and bounds the
/// rest under the same cap before it parses anything, which makes the handler's
/// own leg what refuses here and not the admin's wider one. A leg missing from
/// either answers something other than 413, and the body's own message is over
/// `im.message-bytes` so a 413 says the bound ran before the parse and not the
/// field cap after it. The order that leg has to run in is
/// [`the_shared_mount_bounds_a_grid_body_before_it_parses_it`], over a body this
/// one's parse would answer 404 for.
///
/// What the layer mount answers here is the declared length and not the frame
/// that crosses the cap, because a socket cannot send the second without also
/// sending a body the port refuses to read: the declared length is the first of
/// the two legs and the one `HttpRequest.cs` 327-328 puts ahead of it. The frame
/// leg under `Mount::Inbound`'s raw cap is
/// `a_frame_past_the_raw_bound_is_refused_before_it_is_copied` in the crate's own
/// tests, which feeds `Source` a frame past that cap; the shared mount's frame leg
/// is the one this file's next test reaches.
#[tokio::test]
async fn an_oversized_body_is_refused_before_it_is_parsed() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let handler = handler(&frame);
    let route = layer_listener(handler.clone()).await;
    let admin = Arc::new(RemoteAdmin::new(&settings()).expect("a listener"));
    let shared = shared_listener(Arc::clone(&admin), handler).await;
    let body = oversized();
    assert!(
        body.len() > grid_instant_message::MAX_REQUEST_BODY,
        "the sample is not over the cap"
    );

    for (mount, base, layer) in [("route", route, true), ("shared", shared, false)] {
        let address = address_of(&base);
        let (head, sent) = over_cap_post(address, layer, body.as_bytes());
        let posted = raw_post(address, &head, &sent).await;
        assert_eq!(posted.status, 413, "{mount} mount at {base}");
        assert!(posted.body.is_empty(), "{mount} mount answers no body");
    }

    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "a body refused before the parse delivered nothing"
    );
}

/// A body compressed the way `HandleXmlRpcRequests` 1155-1163 selects one: the
/// wire only, since it is the `Content-Encoding` header that selects the stream
/// and not the bytes.
fn gzipped(body: &str) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(body.as_bytes())
        .expect("the encoder takes the body");
    encoder.finish().expect("the stream completes")
}

/// [`oversized`] cut short before the document closes: it still names the method
/// in its opening and still runs past the cap, and the deserializer now refuses
/// it. The two properties are what tells the orders of the shared-server mount
/// apart, and [`the_shared_mount_bounds_a_grid_body_before_it_parses_it`] is the
/// test that uses it.
fn over_cap_and_unparseable() -> String {
    let mut body = oversized();
    let cut = body
        .rfind("</methodCall>")
        .expect("the sample closes the document");
    body.truncate(cut);
    body
}

/// `im.grid-inbound-body` answers **before** the shared-server mount's parse and
/// its inflate, and not only after them.
///
/// The body names the grid method in its opening and runs past the cap, but it is
/// cut short before the document closes, so the deserializer refuses it. A reader
/// that parses first — the order this mount had before the read was staged —
/// answers the 404 that 1176-1189 gives a body it could not decode and never
/// reaches a bound at all; a reader that names the method from the opening bounds
/// what follows under `im.grid-inbound-body` and answers 413. The status is the
/// witness for the order and not `ferroan_diag`'s counter: that counter is
/// process-global and `an_oversized_body_is_refused` in `tests/remote_admin.rs`
/// raises the same id from another thread of the same binary, so a delta would be
/// a race rather than a proof.
///
/// The gzip post is the half that isolates the inflate. The wire is a couple of
/// kilobytes, so the mount's own read of raw frames admits it whatever bound that
/// read runs under; only the stream's length is at issue, and only the staged
/// read can choose the cap on it before spending the admin's 250 MiB. Its budget
/// is the whole wire, which is what the decoder has to read to reach the cap it
/// crosses, and it is small enough to be written before the port reads any of it.
///
/// The last two posts are the control. A well-formed message under the cap still
/// runs through the staged read and, compressed, through the staged inflate, and
/// still answers the presence search's `TRUE` — which is what tells a bound that
/// fires from a read that no longer delivers. They are under the cap, so the port
/// reads all of them before it answers and `reqwest` carries them as it carries
/// every other post in this file.
#[tokio::test]
async fn the_shared_mount_bounds_a_grid_body_before_it_parses_it() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let handler = handler(&frame);
    let mounts = [
        (
            "the layer mount",
            layer_listener(handler.clone()).await,
            true,
        ),
        (
            "the shared mount",
            shared_listener(
                Arc::new(RemoteAdmin::new(&settings()).expect("a listener")),
                handler,
            )
            .await,
            false,
        ),
    ];
    let cut = over_cap_and_unparseable();
    assert!(
        cut.len() > grid_instant_message::MAX_REQUEST_BODY,
        "the sample is not over the cap"
    );
    assert!(
        cut.starts_with("<methodCall><methodName>grid_instant_message</methodName>"),
        "the sample must name the method in its opening"
    );
    let client = reqwest::Client::new();
    let whole = call("AA==", "AA==", &seconds().to_string(), RECIPIENT);
    let compressed = gzipped(&cut);

    for (mount, base, layer) in mounts {
        let address = address_of(&base);
        let (plain_head, plain_body) = over_cap_post(address, layer, cut.as_bytes());
        let gz_head = raw_head(address, Some("gzip"), compressed.len());
        for (shape, head, wire) in [
            ("plain", plain_head, plain_body),
            ("gzip", gz_head, compressed.clone()),
        ] {
            let posted = raw_post(address, &head, &wire).await;
            assert_eq!(
                posted.status, 413,
                "{mount}, {shape}: a body over the cap is refused before the parse \
                 that would answer 404 for it"
            );
            assert!(
                posted.body.is_empty(),
                "{mount}, {shape}: a refusal carries no body"
            );
        }

        for (shape, body) in [("plain", whole.clone()), ("gzip", whole.clone())] {
            let mut request = client
                .post(&base)
                .header(reqwest::header::CONTENT_TYPE, "text/xml");
            let wire = if shape == "gzip" {
                request = request.header(reqwest::header::CONTENT_ENCODING, "gzip");
                gzipped(&body)
            } else {
                Vec::from(body.as_bytes())
            };
            let posted = request.body(wire).send().await.expect("the root answers");
            assert_eq!(posted.status().as_u16(), 200, "{mount}, {shape}");
            assert_eq!(
                String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
                reply_word(true),
                "{mount}, {shape}: the staged read still delivers what it bounds"
            );
        }
    }
    assert!(
        wait_for_message(&feed, Instant::now() + ARRIVAL)
            .await
            .is_some(),
        "the control post reached the seated viewer"
    );
}

/// [`over_cap_and_unparseable`]'s opening is the sample's own, and a reader that
/// only ever reads that exact prefix answers this body differently. A comment
/// ahead of the method name is markup the document holds bytes in — the pin's
/// reader skips it as it skips every other — so the name behind one is the name
/// the lookup at `BaseHttpServer.cs` 1209-1213 finds, and the cap the name chose
/// is `im.grid-inbound-body` and not the admin's 250 MiB.
///
/// A byte scan of the opening answers the other way: it reads markup it does not
/// understand as a body that does not name the method, finishes the inflation
/// under the admin's bound and parses the whole document, and the parse then
/// refuses a body cut short before `</methodCall>` — so the answer is the 404 at
/// 1198-1199 and no bound is ever reached. The status is the witness for which
/// of the two ran.
fn name_behind_a_comment() -> String {
    over_cap_and_unparseable().replace(
        "<methodCall>",
        "<methodCall><!-- a comment the reader skips -->",
    )
}

/// The second order [`the_shared_mount_bounds_a_grid_body_before_it_parses_it`]
/// cannot see: the name itself stands past the cap. The body is well-formed up
/// to the point the name arrives and never closes, so the parse refuses it and
/// the answer is the 404 — for a reader that reaches the parse. A reader that
/// bounds what it reads refuses at the frame that crosses the cap, which is
/// before the name, and answers 413 for a body that named its method too late to
/// be read.
fn name_past_the_cap() -> String {
    format!(
        "<methodCall><params><param><value><string>{}</string></value></param>\
         </params><methodName>grid_instant_message</methodName>",
        "x".repeat(grid_instant_message::MAX_REQUEST_BODY + 1)
    )
}

/// Ruling 3's first and second cases, over the socket and on the shared mount.
///
/// Both bodies are over `im.grid-inbound-body` and neither parses, so the two
/// answers tell the orders apart: 404 is a reader that inflated and parsed under
/// the admin's bound and was refused by the deserializer at 1176-1189, and 413 is
/// a reader that bounded the body under the message cap before any of that.
///
/// The shared mount is the one under test. The layer mount reads its frames under
/// the same cap and `an_oversized_body_is_refused_before_it_is_parsed` already
/// answers 413 from it for a body over the cap; what neither of them can see is
/// the order, because both of these bodies are ones the layer mount's own parse
/// would answer 404 for and the shared mount's byte scan answered 404 for as
/// well.
///
/// Both bodies are posted over a socket of their own with the budget
/// [`over_cap_post`] gives the shared mount, which is the cap and one byte: the
/// name each one carries stands inside that prefix or past it, and either way the
/// port reads no more than the prefix before it answers. Sending the whole sample
/// would leave its tail unread in the port's receive queue, which is the reset
/// `raw_post` documents.
#[tokio::test]
async fn a_grid_body_the_reader_must_name_before_it_bounds_is_refused_at_the_message_cap() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let handler = handler(&frame);
    let base = shared_listener(
        Arc::new(RemoteAdmin::new(&settings()).expect("a listener")),
        handler,
    )
    .await;
    let address = address_of(&base);

    let opening = "<methodCall><methodName>grid_instant_message</methodName>";
    for (case, body) in [
        ("a comment before the name", name_behind_a_comment()),
        ("a name past the cap", name_past_the_cap()),
    ] {
        assert!(
            body.len() > grid_instant_message::MAX_REQUEST_BODY,
            "{case}: the sample is not over the cap"
        );
        assert!(
            !body.starts_with(opening),
            "{case}: the body must not carry the sample's exact opening, or the \
             ordering test above already covers it"
        );
        let (head, sent) = over_cap_post(address, false, body.as_bytes());
        let posted = raw_post(address, &head, &sent).await;
        assert_eq!(
            posted.status, 413,
            "{case}: a body over the message cap is refused under that cap and not \
             parsed under the admin's"
        );
        assert!(posted.body.is_empty(), "{case}: a refusal carries no body");
    }
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "neither body reached the seated viewer"
    );
}

/// One chunk of a `Transfer-Encoding: chunked` body, which is the framing that
/// lets a request body run past the frames written and never end: with neither a
/// `Content-Length` nor a chunking an HTTP/1.1 request body is empty, and a
/// declared length would make the port wait for bytes that are not sent.
fn chunk_of(body: &[u8]) -> Vec<u8> {
    let mut out = format!("{:x}\r\n", body.len()).into_bytes();
    out.extend_from_slice(body);
    out.extend_from_slice(b"\r\n");
    out
}

/// Ruling 3's third case: a raw body whose first frame carries the name, and
/// whose write side is never closed.
///
/// This is the frame the shared mount's collect loop spent. It read the body to
/// its end before identifying the method, so a request that names the method in
/// its first frame and then keeps sending waits for an end that does not come:
/// the port never answers and the test times out. A reader that bounds what it
/// reads refuses at the frame that crosses the message cap, answers 413, and
/// leaves the rest of the body unread.
///
/// The 64 KiB chunks put the crossing several frames in and not on the first, so
/// the refusal is witnessed at a frame boundary and not at the head. The writer's
/// errors are ignored past the crossing: the port stops reading once it has
/// refused, and what matters is that the cap was crossed before it did.
#[tokio::test]
async fn a_raw_body_that_never_ends_is_refused_at_the_frame_that_crosses_the_cap() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let handler = handler(&frame);
    let base = shared_listener(
        Arc::new(RemoteAdmin::new(&settings()).expect("a listener")),
        handler,
    )
    .await;
    let address = address_of(&base);

    // The method's opening, complete in the first frame.
    let opening = b"<methodCall><methodName>grid_instant_message</methodName>\
                   <params><param><value><string>"
        .to_vec();
    let mut stream = tokio::net::TcpStream::connect(address)
        .await
        .expect("the shared mount is listening");
    let mut head = format!(
        "POST / HTTP/1.1\r\nHost: {address}\r\nContent-Type: text/xml\r\n\
         Transfer-Encoding: chunked\r\n\r\n"
    )
    .into_bytes();
    head.extend_from_slice(&chunk_of(&opening));
    stream
        .write_all(&head)
        .await
        .expect("the request head and the first frame go out");

    let filler = vec![b'x'; 64 * 1024];
    let mut written = head.len();
    while written <= grid_instant_message::MAX_REQUEST_BODY {
        if stream.write_all(&chunk_of(&filler)).await.is_err() {
            break;
        }
        written += filler.len();
    }
    assert!(
        written > grid_instant_message::MAX_REQUEST_BODY,
        "the filler never crossed the message cap, so nothing was refused"
    );

    // The answer, read while the body is still streaming and the write side is
    // still open. The stream is split so the read half can be buffered without
    // giving up the write half, which stays open: closing it would end the body
    // and hand a reader that collects it the end it was waiting for.
    let (reader, _writer) = stream.into_split();
    let mut buffered = tokio::io::BufReader::new(reader);
    let mut line = Vec::new();
    let read = tokio::time::timeout(
        Duration::from_secs(60),
        buffered.read_until(b'\n', &mut line),
    )
    .await;
    let status = match read {
        Ok(Ok(_)) => String::from_utf8_lossy(&line).trim_end().to_string(),
        Ok(Err(error)) => panic!("the connection failed before the port answered: {error}"),
        Err(_) => panic!(
            "the port never answered a raw body that names the method in its first \
             frame and runs past the message cap: it is still collecting the body \
             it was told to bound"
        ),
    };
    assert!(
        status.starts_with("HTTP/1.1 413"),
        "{status}: a body past the cap is refused and not collected"
    );
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "a body refused before its end delivered nothing"
    );
}

/// A chunk boundary past the raw cap is refused at once, and not after the
/// drain's five seconds.
///
/// The frame that crosses the cap left the wire and the listener consumed it
/// before the refusal was decided, and the source does not retain it: the
/// drain's budget must be charged on what the listener consumed, refused frame
/// included, so that a body whose crossing frame is not in the retained count
/// still has its raw budget exhausted the moment the refusal is decided and
/// owes no wait. The count decides how long the caller waits for the 413, and
/// a chunk boundary moves it. The review measured the same 1 MiB + 1 byte
/// posted as two chunks over a socket that stays open: 1 MiB and then one byte
/// was refused in 0.36 ms, because the retained count was then the cap and the
/// budget had no room; 1 MiB minus one byte and then two was refused in
/// 5.002 s, the drain's whole budget, because the retained count was then the
/// cap minus one and the drain waited for a byte the listener had already read
/// and refused. Both shapes must answer at the same speed.
///
/// This is the other side of the drain `a_refused_body_is_read_to_its_end_
/// before_the_listener_answers` in `tests/remote_admin.rs` witnesses: a
/// compressed body that crosses the decoded cap with wire budget remaining is
/// still read to its end, and the raw budget exhausted is the one refusal that
/// is not.
#[tokio::test]
async fn a_chunk_boundary_past_the_raw_cap_is_refused_at_once() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let handler = handler(&frame);
    let base = layer_listener(handler).await;
    let address = address_of(&base);

    let cap = grid_instant_message::MAX_REQUEST_BODY;
    let mut stream = tokio::net::TcpStream::connect(address)
        .await
        .expect("the layer port is listening");
    let head = format!(
        "POST / HTTP/1.1\r\nHost: {address}\r\nContent-Type: text/xml\r\n\
         Transfer-Encoding: chunked\r\n\r\n"
    );
    stream
        .write_all(head.as_bytes())
        .await
        .expect("the head goes out");
    // The cap minus one byte and then two: the crossing sits one chunk short of
    // the retained count, which is the shape that used to cost the drain's
    // whole budget. The write side stays open, so the body ends on nothing and
    // a drain that waits has only its deadline to end it.
    stream
        .write_all(&chunk_of(&vec![b'x'; cap - 1]))
        .await
        .expect("the first chunk goes out");
    stream
        .write_all(&chunk_of(&[b'x'; 2]))
        .await
        .expect("the second chunk goes out");
    stream.flush().await.expect("the chunks are flushed");

    // The read budget is longer than the drain's five seconds, so a port that
    // waits for the drain answers inside it and the assertion below — the one
    // that tells the two counts apart — is what fails. Reading to the end is
    // also the witness for a clean close: a port that left the body it had
    // consumed unread, or that reset instead of answering, fails here and not
    // only on the status.
    let started = Instant::now();
    let (mut reader, _writer) = stream.into_split();
    let mut wire = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(8), reader.read_to_end(&mut wire)).await;
    let elapsed = started.elapsed();
    let wire = match read {
        Ok(Ok(_)) => wire,
        Ok(Err(error)) => panic!("the connection failed before the port answered: {error}"),
        Err(_) => panic!(
            "the port never answered a chunked body that crossed its raw cap within 8s: \
             it is waiting past the drain's five seconds"
        ),
    };
    let blank = wire
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("the reply carries a blank line");
    let head = String::from_utf8_lossy(&wire[..blank]).to_string();
    let status = head
        .lines()
        .next()
        .expect("the reply carries a status line")
        .to_string();
    assert!(
        status.starts_with("HTTP/1.1 413"),
        "{status}: a body past the raw cap is refused"
    );
    assert!(
        elapsed < Duration::from_secs(3),
        "the 413 waited {elapsed:?} for a drain whose raw budget the crossing frame \
         had already exhausted: the frame that crossed the cap left the wire before \
         the refusal was decided and is not in the retained count, so the drain must \
         be charged on what the listener consumed — the review measured this shape \
         at 5.002 s, the drain's whole five, against 0.36 ms for the same total one \
         chunk earlier"
    );
    assert!(
        wire[blank + 4..].is_empty(),
        "the 413 carries no body, as the recorded cases do"
    );

    // The refused body delivered nothing.
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "a body refused at the cap delivered nothing"
    );
}

/// Ruling 3's fourth case, over the socket: a gzip body whose document is whole
/// and whose checksum is not.
///
/// `GzDecoder` can emit the whole document and only then read the trailer and
/// find the checksum wrong, so a reader that keeps the decoded prefix and
/// discards the error dispatches a body the standalone mount rejects. The pin
/// reads the stream inside the deserialize block at `BaseHttpServer.cs`
/// 1176-1189, whose catch logs and leaves the request null, so the answer is the
/// 404 set at 1137 — and nothing is delivered, which the feed witnesses and the
/// status alone does not.
///
/// Both mounts are posted because they answered differently before: the region's
/// own port already refused the stream at its end, and the shared mount delivered
/// the message behind it.
#[tokio::test]
async fn a_damaged_checksum_behind_a_complete_document_delivers_nothing() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let handler = handler(&frame);
    let mounts = [
        ("the layer mount", layer_listener(handler.clone()).await),
        (
            "the shared mount",
            shared_listener(
                Arc::new(RemoteAdmin::new(&settings()).expect("a listener")),
                handler,
            )
            .await,
        ),
    ];
    let body = call("AA==", "AA==", &seconds().to_string(), RECIPIENT);
    let mut wire = gzipped(&body);
    // The trailer is the last eight bytes and the checksum is the first four of
    // them. One bit in one byte is the damage, and the document in front of it is
    // whole and legal, so only the trailer can be what refuses the body.
    let checksum = wire.len() - 8;
    wire[checksum] ^= 0x01;

    let client = reqwest::Client::new();
    for (mount, base) in mounts {
        let posted = client
            .post(&base)
            .header(reqwest::header::CONTENT_TYPE, "text/xml")
            .header(reqwest::header::CONTENT_ENCODING, "gzip")
            .body(wire.clone())
            .send()
            .await
            .expect("the port answers");
        assert_eq!(
            posted.status().as_u16(),
            404,
            "{mount}: a body whose stream could not be decoded is not a body, and \
             1176-1189's catch leaves the request null"
        );
        assert!(
            posted.bytes().await.expect("the reply").is_empty(),
            "{mount}: a 404 carries no body"
        );
    }
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "a document behind a damaged checksum reached nobody"
    );
}

/// The two shapes in which a well-formed document carries the grid method's
/// element without naming the grid method: unescaped in a parameter's CDATA
/// section, and in a comment ahead of the parameters. A byte scan of the opening
/// reads both as the name, and the pin's lookup at `BaseHttpServer.cs`
/// 1201-1213 is on the name the *parse* produced, so both have to reach the
/// admin's own dispatch.
///
/// Each is `admin_broadcast` carrying the password `fixtures/remote-admin/http.json`
/// records as refused, which answers 200 with a `wrong password` fault and the
/// CORS header 1260 adds inside the branch where a method was found. That is what
/// tells the two answers apart: a handler that does not know the name answers the
/// not-found fault at 1262-1269 with no header.
fn admin_bodies_carrying_the_element() -> Vec<(&'static str, String)> {
    const ELEMENT: &str = "<methodName>grid_instant_message</methodName>";
    let head = "<methodCall><methodName>admin_broadcast</methodName>";
    let auth = "<member><name>password</name><value><string>nope</string></value></member>";
    let params = "<params><param><value><struct>";
    let tail = "</struct></value></param></params></methodCall>";
    vec![
        // The element unescaped inside a parameter's CDATA section, which the
        // deserializer reads as the parameter's text and not as a name.
        (
            "cdata",
            format!(
                "{head}{params}{auth}\
                 <member><name>message</name><value><string><![CDATA[{}]]></string></value></member>\
                 {tail}",
                ELEMENT
            ),
        ),
        // The element inside a comment ahead of the parameters, where a document
        // may hold it and the deserializer reads nothing.
        (
            "comment",
            format!(
                "{head}<!-- {element} -->{params}{auth}{tail}",
                element = ELEMENT
            ),
        ),
        // The element as an entity's value in a declaration's internal subset,
        // ahead of the root element.
        (
            "declaration",
            format!(
                "<!DOCTYPE methodCall [<!ENTITY e \"{}\">]>{head}{params}{auth}{tail}",
                ELEMENT
            ),
        ),
    ]
}

/// The shared-server mount reads a body's name off the frames as they arrive and
/// bounds the rest under the cap that name chose, while the pin looks the name up
/// only after the parse (1201-1213). A registered admin method whose body merely
/// *carries* the grid element is therefore not a grid call: it has to be answered
/// by the admin's own dispatch and not handed to a handler that answers every
/// other name with the not-found fault.
///
/// The reader's two directions are witnessed in `ferroan-llsd`'s `src/xml.rs` by
/// `head_takes_the_first_method_name_and_not_a_later_one` and
/// `head_reads_a_name_behind_another_element`, in `src/remote_admin.rs` by
/// `the_head_reads_the_name_a_document_carries` for the source's own use of the
/// reader, and here over the socket; the order the read runs in by
/// [`the_shared_mount_bounds_a_grid_body_before_it_parses_it`], whose
/// 413-against-404 is what tells a bounded read from a parsed one. The control at
/// the end is the grid call itself over this same mount, so a reader that stopped
/// reading the name altogether would not pass this file either.
#[tokio::test]
async fn an_admin_method_carrying_the_grid_element_is_not_handed_to_the_grid_handler() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let admin = Arc::new(RemoteAdmin::new(&settings()).expect("a listener"));
    let shared = shared_listener(Arc::clone(&admin), handler(&frame)).await;
    let client = reqwest::Client::new();

    for (shape, body) in admin_bodies_carrying_the_element() {
        let (status, cors, text) = xml_post(&client, &shared, &body).await;
        assert_eq!(status, 200, "{shape}: the admin answers its own method");
        assert!(
            cors,
            "{shape}: 1260 adds the header inside the branch where a method was found"
        );
        assert!(
            text.contains("wrong password"),
            "{shape}: the auth ran, and the reply is {text}"
        );
        assert!(
            !text.contains("not found"),
            "{shape}: a handler that does not know the name must not answer it, and the reply is {text}"
        );
    }

    let whole = call("AA==", "AA==", &seconds().to_string(), RECIPIENT);
    let (status, _, text) = xml_post(&client, &shared, &whole).await;
    assert_eq!(status, 200, "the grid call still answers");
    assert_eq!(
        text,
        reply_word(true),
        "the grid call still delivers through the staged read"
    );
    assert!(
        wait_for_message(&feed, Instant::now() + ARRIVAL)
            .await
            .is_some(),
        "the control post reached the seated viewer"
    );
}

/// `MessageTransferModule.PostInitialise` 103-109 at Pin10 registers the name
/// only while the module is on, and `[Messaging] MessageTransferModule` 77-80
/// is the gate in front of it: `m_Enabled` starts false (50), so a section
/// naming another handler returns at 79 and the name never reaches the
/// dictionary `BaseHttpServer.cs` 1209-1213 looks up. `attach` is the one place
/// that decides, so this drives it over a real socket in all three shapes and
/// requires each to answer what the pin answers for a name the dictionary does
/// not hold — which for the disabled one is the method-not-found fault at
/// 1262-1269, and not the 404 an unmatched post carries.
#[tokio::test]
async fn the_messaging_gate_decides_which_mount_answers_the_name() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let client = reqwest::Client::new();
    let body = call("AA==", "AA==", &STAMP.to_string(), RECIPIENT);
    let on = Messaging {
        enabled: true,
        message_key: String::new(),
        text_subscriber: true,
        inventory_subscriber: true,
        lure_subscriber: true,
    };
    let off = Messaging {
        enabled: false,
        message_key: String::new(),
        // `InstantMessageModule.RegionLoaded` 81-96 folds the subscription off
        // when the scene holds no transfer module, so the config hands it over
        // already off rather than leaving `attach` to decide. The two Q907 arms
        // fold the same way — `InventoryTransferModule.RegionLoaded` 81-96 and
        // `LureModule.RegionLoaded` 74-95 — so they are off through the same
        // fold and not through keys of their own.
        text_subscriber: false,
        inventory_subscriber: false,
        lure_subscriber: false,
    };

    // The module off, on a port whose own root dispatch has no XML-RPC
    // dispatcher. `BaseHttpServer.HandleRequest` is one dispatch and not a route
    // table, so the port still reaches the switch at 659 and the `default` case
    // at 675 still sends `/` to `HandleXmlRpcRequests`: the dictionary 1209-1213
    // looks in holds no name, and 1262-1269 answers the well-formed call with
    // the method-not-found fault — 200, `text/xml`, the connection closed, the
    // name back inside brackets, and no CORS header, because 1260 adds that only
    // inside the branch where a method was found.
    let disabled = grid_instant_message::attach(
        axum::Router::new().fallback(not_found),
        &off,
        &Some(Arc::clone(&frame)),
        &ControlPlaneAccess::default(),
        None,
        // No connector, so `group_subscriber` answers `None` and the handler's
        // dispatch point carries only what `[Messaging]` turns on. These four are
        // the `[Messaging]` gate's tests and not the groups module's: Q942's first
        // finding is witnessed over a handler built with the subscription on, in
        // `src/grid_instant_message.rs`.
        &GroupsClient::default(),
        None,
        // No offer worker behind the arm (Q907): these tests drive the raise and
        // the mount, not the service read the worker owes.
        None,
    )
    .await;
    let base = serve(disabled).await;
    let (status, cors, faulted) = xml_post(&client, &base, &body).await;
    assert_eq!(status, 200);
    assert!(
        faulted.contains("<i4>-32601</i4>") && faulted.contains("[grid_instant_message]"),
        "the pin's fault carries the code and the name: {faulted}"
    );
    assert!(
        !cors,
        "the fault is not an answered method, so 1260 sends no CORS header"
    );
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "a module the gate turned off delivered nothing"
    );
    // The same port and a body that does not parse: the deserialize at 1181
    // throws into the catch at 1184 and 1198-1199 returns before the lookup at
    // 1212, so this is the 404 with no body the port answered before the module
    // existed and not the fault. The two answers are different because the pin
    // reads the body before it reads the name.
    let posted = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body("<methodCall><methodName>")
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 404);

    // The layer mount: the port with no XML-RPC dispatcher of its own carries
    // the layer, and the name is answered on it.
    let routed = grid_instant_message::attach(
        axum::Router::new().fallback(not_found),
        &on,
        &Some(Arc::clone(&frame)),
        &ControlPlaneAccess::default(),
        None,
        // No connector, so `group_subscriber` answers `None` and the handler's
        // dispatch point carries only what `[Messaging]` turns on. These four are
        // the `[Messaging]` gate's tests and not the groups module's: Q942's first
        // finding is witnessed over a handler built with the subscription on, in
        // `src/grid_instant_message.rs`.
        &GroupsClient::default(),
        None,
        // No offer worker behind the arm (Q907): these tests drive the raise and
        // the mount, not the service read the worker owes.
        None,
    )
    .await;
    let base = serve(routed).await;
    let posted = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(body.clone())
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true)
    );
    assert_eq!(
        wait_for_message(&feed, Instant::now() + ARRIVAL)
            .await
            .expect("the layer mount delivered")
            .message_block
            .to_agent_id,
        RECIPIENT
    );
    // A well-formed call to a name the dictionary does not hold answers the
    // fault at 1262-1269 and not the 404 an unmatched post carries: the lookup at
    // 1212 is the whole of the dispatch and it runs before `InvokeXmlRpcMethod`
    // 215-242, so the name decides and not whether this region registered
    // anything.
    let (status, cors, faulted) = xml_post(&client, &base, &named("not_a_method")).await;
    assert_eq!(status, 200);
    assert!(
        faulted.contains("<i4>-32601</i4>") && faulted.contains("[not_a_method]"),
        "the pin's fault carries the code and the name: {faulted}"
    );
    assert!(
        !cors,
        "1260 adds the CORS header only where a method was found"
    );
    // A name of only whitespace returns at 1201-1203, before the lookup: the
    // 404 with no body, and not the fault the name above earns.
    let (status, _, _) = xml_post(&client, &base, &named("   ")).await;
    assert_eq!(status, 404);

    // The shared mount: the app comes back unchanged and the handler rides the
    // admin's slot, its dispatch arm answering the name before the plugin's
    // password check.
    let admin = Arc::new(RemoteAdmin::new(&settings()).expect("a listener"));
    let shared = grid_instant_message::attach(
        axum::Router::new(),
        &on,
        &Some(Arc::clone(&frame)),
        &ControlPlaneAccess::default(),
        Some(&admin),
        &GroupsClient::default(),
        None,
        // No offer worker behind the arm (Q907).
        None,
    )
    .await;
    // The app `attach` handed back carries no route of its own: `RemoteAdmin`'s
    // middleware owns `/` on this port and a route beside it would shadow the
    // admin's slot rather than ride it, so serving this app alone answers
    // nothing the handler would have answered.
    let bare = serve(shared).await;
    let posted = client
        .post(&bare)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(body.clone())
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 404);
    let base = serve(axum::Router::new().fallback(not_found).layer(
        axum::middleware::from_fn_with_state(Arc::clone(&admin), RemoteAdmin::middleware),
    ))
    .await;
    let posted = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(body)
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true),
        "the name rode the admin's slot and was answered with no password"
    );
}

/// `startup.rs` 2854-2858 merges `CapsRegistry::router` into the app and
/// 2996-3003 hands that app to [`grid_instant_message::attach`], so the region's
/// own root answers are the ones a registration has to leave alone.
/// `BaseHttpServer.HandleRequest` is one dispatch and not a route table:
/// `OPTIONS` is answered at 622-637 before the path is tested and on any path,
/// and the root check at 639 encloses the content-type switch at 659, so a JSON
/// object posted to `/` reaches `HandleJsonRpcRequests` and not the XML-RPC
/// branch. A merge of `Router::new().route("/", post(root))` takes `/` out of
/// that dispatch and answers 405 for the first and 404 for the second, neither
/// of which the port gave before the module existed.
///
/// The registry is the real one and the app the real shape, so the fallback below
/// is the production one and not a stand-in. Both answers are read twice, once
/// off a bare app and once off the attached one: the layer preserves them and does
/// not replace them, and the module's own name is answered only in the second
/// run.
#[tokio::test]
async fn attaching_the_module_leaves_the_regions_root_answers_alone() {
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind an ephemeral port");
    let address = socket.local_addr().expect("the bound address");
    let caps = ferroan_client::CapsRegistry::new(&format!("http://{address}/"))
        .expect("a registry for the port this test serves");

    let bare = serve_on(axum::Router::new().merge(caps.router()), socket).await;
    root_dispatch(&bare).await;

    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let attached = grid_instant_message::attach(
        axum::Router::new().merge(caps.router()),
        &Messaging {
            enabled: true,
            message_key: String::new(),
            text_subscriber: true,
            inventory_subscriber: true,
            lure_subscriber: true,
        },
        &Some(Arc::clone(&frame)),
        &ControlPlaneAccess::default(),
        None,
        // No connector, so `group_subscriber` answers `None` and the handler's
        // dispatch point carries only what `[Messaging]` turns on. These four are
        // the `[Messaging]` gate's tests and not the groups module's: Q942's first
        // finding is witnessed over a handler built with the subscription on, in
        // `src/grid_instant_message.rs`.
        &GroupsClient::default(),
        None,
        // No offer worker behind the arm (Q907): these tests drive the raise and
        // the mount, not the service read the worker owes.
        None,
    )
    .await;
    let base = serve(attached).await;
    root_dispatch(&base).await;

    // The XML-RPC branch, which is the one the layer takes: the name is answered
    // and the message reaches the seated viewer.
    let posted = reqwest::Client::new()
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(call("AA==", "AA==", &STAMP.to_string(), RECIPIENT))
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true),
        "the layer answered the name beside the production fallback"
    );
    assert_eq!(
        wait_for_message(&feed, Instant::now() + ARRIVAL)
            .await
            .expect("the layer delivered")
            .message_block
            .to_agent_id,
        RECIPIENT
    );
}

/// The two answers `BaseHttpServer.HandleRequest` gives at `/` that the module's
/// XML-RPC branch is not: `OPTIONS` at 622-637, before the path is tested, and a
/// JSON object at 659's `application/json-rpc` case, which is a map and answers
/// 200 with no method registered.
async fn root_dispatch(base: &str) {
    let client = reqwest::Client::new();
    let options = client
        .request(reqwest::Method::OPTIONS, base)
        .send()
        .await
        .expect("the port answers");
    assert_eq!(options.status().as_u16(), 200, "OPTIONS on {base}");
    assert!(
        options
            .headers()
            .contains_key("access-control-allow-origin"),
        "OPTIONS on {base} carries the CORS headers 622-637 sends"
    );
    let json = client
        .post(base)
        .header(reqwest::header::CONTENT_TYPE, "application/json-rpc")
        .body(r#"{"method":"nothing here","params":[]}"#)
        .send()
        .await
        .expect("the port answers");
    assert_eq!(json.status().as_u16(), 200, "a JSON object at {base}");
}

/// `[Messaging] MessageTransferModule` and `[Messaging] InstantMessageModule`
/// are two readers of one section and the pin treats them as two switches:
/// `MessageTransferModule.Initialise` 77-80 turns the transfer module off, and
/// `InstantMessageModule.Initialise` 54-64 leaves `m_enabled` false when the
/// section names another module, so `AddRegion` 68-74 adds no scene,
/// `RegionLoaded` 81-96 never subscribes, and the transfer handler stays
/// registered and keeps answering. A local root is therefore acknowledged and no
/// packet goes out.
///
/// Both shapes are driven over a socket, one listener each, with the same body
/// to the same seated recipient: the first half is the reply the transfer module
/// gives and the second is the delivery the text subscription does not make.
#[tokio::test]
async fn the_text_module_gate_turns_the_subscriber_off_and_leaves_the_name_answered() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let client = reqwest::Client::new();
    let body = call("AA==", "AA==", &STAMP.to_string(), RECIPIENT);

    let served = |text_subscriber: bool| {
        let frame = Arc::clone(&frame);
        async move {
            serve(
                grid_instant_message::attach(
                    axum::Router::new().fallback(not_found),
                    &Messaging {
                        enabled: true,
                        message_key: String::new(),
                        text_subscriber,
                        inventory_subscriber: true,
                        lure_subscriber: true,
                    },
                    &Some(frame),
                    &ControlPlaneAccess::default(),
                    None,
                    &GroupsClient::default(),
                    None,
                    // No offer worker behind the arm (Q907).
                    None,
                )
                .await,
            )
            .await
        }
    };

    let off = served(false).await;
    let posted = client
        .post(&off)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(body.clone())
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true),
        "the transfer module is still registered and still acknowledges a local root"
    );
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "a text module the gate turned off delivered a packet"
    );

    let on = served(true).await;
    let posted = client
        .post(&on)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(body)
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true)
    );
    assert_eq!(
        wait_for_message(&feed, Instant::now() + ARRIVAL)
            .await
            .expect("the text module at its default delivered")
            .message_block
            .to_agent_id,
        RECIPIENT
    );
}

/// `InventoryTransferModule.cs` 507-512, the switch's last four cases: an answer
/// to an offer this region sent out reaches the viewer who offered it, and the
/// module edits nothing on the way. `FindClientAndScene` at 416-421 is the same
/// presence question the handler answered before it raised, and the four cases
/// are one `SendInstantMessage` between them, so the packet carries the dialog
/// the body named and the viewer can tell an accept from a decline.
///
/// The fifth body is the one that tells the two subscriptions apart. The text
/// subscription runs `InstantMessageModule.OnInstantMessage` 141-190, and
/// 162-163 fills a zero timestamp with the clock; these four never reach it, so a
/// zero arrives at the viewer as a zero. `offline` is asserted for the same
/// reason on both paths even though 158-159 needs a client neither has: an arm
/// that posted through `deliver` rather than `deliver_untouched` would answer 0
/// for the two bodies whose byte is 1.
#[tokio::test]
async fn an_inventory_answer_from_another_region_reaches_the_viewer_as_it_arrived() {
    let frame = region().await;
    let base = layer_listener(handler(&frame)).await;
    let client = reqwest::Client::new();

    // (the dialog byte and the offline byte the body carries, the two the packet
    // must carry, the timestamp the body names): InventoryAccepted 5,
    // InventoryDeclined 6, TaskInventoryAccepted 10, TaskInventoryDeclined 11,
    // and then an accepted answer carrying nothing but a zero timestamp.
    let answers = [
        ("BQ==", "AQ==", 5u8, 1u8, STAMP),
        ("Bg==", "AQ==", 6u8, 1u8, STAMP + 1),
        ("Cg==", "AA==", 10u8, 0u8, STAMP + 2),
        ("Cw==", "AA==", 11u8, 0u8, STAMP + 3),
        ("BQ==", "AA==", 5u8, 0u8, 0),
    ];
    // One viewer each: the feed is read per body, and a packet still in flight
    // from the body before would answer the one after it.
    let viewers = [
        Uuid::from_u128(0x907_0001),
        Uuid::from_u128(0x907_0002),
        Uuid::from_u128(0x907_0003),
        Uuid::from_u128(0x907_0004),
        Uuid::from_u128(0x907_0005),
    ];

    for (to, (dialog, offline, dialog_out, offline_out, timestamp)) in viewers.iter().zip(answers) {
        let feed = frame.new_feed();
        seat(&frame, *to, &feed).await;
        acknowledged(
            &client,
            &base,
            &call(dialog, offline, &timestamp.to_string(), *to),
        )
        .await;

        let message = wait_for_message(&feed, Instant::now() + ARRIVAL)
            .await
            .expect("the viewer who offered heard the answer");
        let block = &message.message_block;
        assert_eq!(block.dialog, dialog_out, "the dialog the body named");
        assert_eq!(block.to_agent_id, *to, "416-421's recipient");
        assert_eq!(block.offline, offline_out, "the byte the wire carried");
        assert_eq!(
            block.timestamp, timestamp,
            "162-163 belongs to the text subscription and did not run"
        );
        assert_eq!(
            block.id, SESSION,
            "507-512 edited nothing, so 1197-1200's XOR did not run"
        );
        assert_eq!(
            block.binary_bucket, BUCKET,
            "only the two offers rewrite it"
        );
        assert_eq!(block.region_id, REMOTE_REGION);
        assert_eq!(block.parent_estate_id, ESTATE);
    }
}

/// `LureModule.cs` 203-213 forwards the three teleport invitations and edits
/// nothing, and the field an invitation exists for is the one 158-162 fills: a
/// RequestTeleport or a GodLikeRequestTeleport carries the lure target's fake
/// parcel id in `imSessionID`, built from the sending presence's position with Z
/// rounded up by two for the reason the comment at 152-157 gives. 192-201's
/// `OnTeleportLureRequest` parses that same id back into a handle and a position
/// when the viewer accepts, so the packet's `id` has to survive the wire as a
/// uuid `land_id` can read or the accept has nothing to teleport to.
///
/// The accept itself is already on main, reached from `scene_call.rs` through
/// `frame.teleport_lure_request`. What is witnessed here is the inbound half and
/// the value it hands over, which is the whole of what the pin's forward does.
#[tokio::test]
async fn a_teleport_invitation_from_another_region_reaches_the_viewer_carrying_its_lure_id() {
    let frame = region().await;
    let base = layer_listener(handler(&frame)).await;
    let client = reqwest::Client::new();

    // The handle and the cell 158-162 would have built from: the sending region's
    // handle and the sender's own position, Z two metres up.
    let handle = 0x0100_0000_0001_0001u64;
    let (x, y, z) = (96u32, 96u32, 22u32);
    let lure = land_id::build_fake_parcel_id_z(handle, x, y, z);

    // (the dialog byte and the dialog the packet must carry): RequestTeleport 22,
    // GodLikeRequestTeleport 25 and RequestLure 26, the three 207-209 names.
    let invites = [("Fg==", 22u8), ("GQ==", 25u8), ("Gg==", 26u8)];
    let viewers = [
        Uuid::from_u128(0x907_0011),
        Uuid::from_u128(0x907_0012),
        Uuid::from_u128(0x907_0013),
    ];

    for (to, (dialog, dialog_out)) in viewers.iter().zip(invites) {
        let feed = frame.new_feed();
        seat(&frame, *to, &feed).await;
        let body = lured(&call(dialog, "AA==", &STAMP.to_string(), *to), lure);
        acknowledged(&client, &base, &body).await;

        let message = wait_for_message(&feed, Instant::now() + ARRIVAL)
            .await
            .expect("the invited viewer heard the invitation");
        let block = &message.message_block;
        assert_eq!(block.dialog, dialog_out, "203-213 forwarded it unchanged");
        assert_eq!(block.to_agent_id, *to);
        assert_eq!(
            block.id, lure,
            "the invitation's destination, not a session"
        );
        assert_eq!(
            land_id::parse_fake_parcel_id_with_z(block.id),
            (handle, x, y, z),
            "192-201's five-argument ParseFakeParcelID reads what the wire carried"
        );
        assert_eq!(block.timestamp, STAMP, "203-213 filled nothing");
    }
}

/// The two gates `InventoryTransferModule.RegionLoaded` 81-96 and
/// `LureModule.RegionLoaded` 74-95 fold off: a `[Messaging]` section naming
/// another handler leaves that module's own subscription off while the transfer
/// module stays registered, so the name is still answered and the dialogs that
/// arm would have taken reach nobody.
///
/// Each half keeps the text subscription on and keeps the *other* arm on, which
/// is what makes each silence the one gate's and not the frame's: dialog 0
/// delivers on both listeners, and every invitation or answer whose gate is open
/// delivers on that listener too.
#[tokio::test]
async fn the_inventory_and_lure_gates_turn_their_arms_off_and_leave_the_name_answered() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let client = reqwest::Client::new();

    let served = |inventory_subscriber: bool, lure_subscriber: bool| {
        let frame = Arc::clone(&frame);
        async move {
            serve(
                grid_instant_message::attach(
                    axum::Router::new().fallback(not_found),
                    &Messaging {
                        enabled: true,
                        message_key: String::new(),
                        text_subscriber: true,
                        inventory_subscriber,
                        lure_subscriber,
                    },
                    &Some(frame),
                    &ControlPlaneAccess::default(),
                    None,
                    &GroupsClient::default(),
                    None,
                    // No offer worker behind the arm (Q907).
                    None,
                )
                .await,
            )
            .await
        }
    };

    // The inventory gate closed and the lure gate open: the two answers go
    // nowhere and the text message and the two invitations still arrive.
    let inventory_off = served(false, true).await;
    for (dialog, number) in [("BQ==", 5u8), ("Cg==", 10u8)] {
        acknowledged(
            &client,
            &inventory_off,
            &call(dialog, "AA==", &STAMP.to_string(), RECIPIENT),
        )
        .await;
        assert!(
            wait_for_message(&feed, Instant::now() + QUIET)
                .await
                .is_none(),
            "an inventory answer was posted with its gate closed: dialog {number}"
        );
    }
    for (dialog, number) in [("AA==", 0u8), ("Fg==", 22u8), ("Gg==", 26u8)] {
        acknowledged(
            &client,
            &inventory_off,
            &call(dialog, "AA==", &STAMP.to_string(), RECIPIENT),
        )
        .await;
        let message = wait_for_message(&feed, Instant::now() + ARRIVAL)
            .await
            .expect("the arm whose gate is open delivered");
        assert_eq!(message.message_block.dialog, number);
        assert_eq!(message.message_block.to_agent_id, RECIPIENT);
    }

    // The lure gate closed and the inventory gate open: the three invitations go
    // nowhere and the text message and the two answers still arrive.
    let lure_off = served(true, false).await;
    for (dialog, number) in [("Fg==", 22u8), ("GQ==", 25u8), ("Gg==", 26u8)] {
        acknowledged(
            &client,
            &lure_off,
            &call(dialog, "AA==", &STAMP.to_string(), RECIPIENT),
        )
        .await;
        assert!(
            wait_for_message(&feed, Instant::now() + QUIET)
                .await
                .is_none(),
            "a teleport invitation was posted with its gate closed: dialog {number}"
        );
    }
    for (dialog, number) in [("AA==", 0u8), ("BQ==", 5u8), ("Cw==", 11u8)] {
        acknowledged(
            &client,
            &lure_off,
            &call(dialog, "AA==", &STAMP.to_string(), RECIPIENT),
        )
        .await;
        let message = wait_for_message(&feed, Instant::now() + ARRIVAL)
            .await
            .expect("the arm whose gate is open delivered");
        assert_eq!(message.message_block.dialog, number);
        assert_eq!(message.message_block.to_agent_id, RECIPIENT);
    }
}

/// The fmt lines a captured run writes, under a lock, as `remote_admin.rs`'s
/// own tests and `tests/reset_land.rs` carry them: the registering thread's
/// default decides what the shared callsites register, so the subscriber must be
/// set before the call runs.
#[derive(Clone)]
struct CapturedLines(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for CapturedLines {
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

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
    type Writer = CapturedLines;

    fn make_writer(&'a self) -> CapturedLines {
        self.clone()
    }
}

/// Q868's finding 3 and the manager's ruling on it: the pin raises
/// `OnIncomingInstantMessage` at `MessageTransferModule.cs` 408 and the reply is
/// the presence search's at 409, so a dialog only an unbuilt subscription takes
/// is still acknowledged. `LureModule.cs` 203 takes the teleport invitations and
/// `InventoryTransferModule.cs` 507-512 the four answers, and no dialog the text
/// subscription passes is one either of them takes — so `GroupInvitation` 3
/// arrives, is raised on, is taken by nobody and leaves one warning line carrying
/// its dialog number.
///
/// Q907 moved two dialogs off this test. `InventoryTransferModule.cs` 78 takes
/// `InventoryOffered` 4 and `TaskInventoryOffered` 9 (429-506), and until that
/// row landed they were the only dialogs no arm claimed, so this test drove them
/// and asserted their silence. They are claimed now — by the inventory arm's
/// offer branch and by `ferroan_region::offer_drive`'s worker — and the five
/// tests below are what they assert instead. Dialog 3 keeps this test's subject
/// exactly: no arm claims it, and `fixtures/instant-message/cases.json`'s
/// `del-invitation` case is the pin raising on it and 515's `default: break;`
/// refusing it.
///
/// The handler is called rather than served here, and the file's header says
/// why for the one other case that does it: the capture is a thread-local
/// subscriber and the warning is written by the task that answers, so driving it
/// over a socket would capture nothing. The socket boundary for this same reply
/// is `a_dialog_the_viewer_does_not_show_reaches_nobody`.
#[tokio::test]
async fn a_message_no_built_subscription_takes_is_answered_and_reported() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let handler = handler(&frame);
    let lines = CapturedLines(std::sync::Arc::new(std::sync::Mutex::new(Vec::new())));
    let sink = lines.clone();
    let _guard = ferroan_testkit::log_capture::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || sink.clone())
            .finish(),
    );

    // `InstantMessageDialog.GroupInvitation` 3, base64 as the wire carries it.
    let body = call("Aw==", "AA==", &STAMP.to_string(), RECIPIENT);
    let reply = handler
        .reply(
            body.as_bytes(),
            std::net::IpAddr::from([127, 0, 0, 1]).into(),
        )
        .await;
    assert!(
        matches!(reply, Reply::Xml { .. }),
        "409's `successful` came from the presence search and the reply is its own"
    );
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "an invitation nobody claims reached a viewer as a text packet"
    );

    let captured =
        String::from_utf8_lossy(&lines.0.lock().unwrap_or_else(|poison| poison.into_inner()))
            .to_string();
    let reported: Vec<&str> = captured
        .lines()
        .filter(|line| line.contains("no subscription took it"))
        .collect();
    assert_eq!(
        reported.len(),
        1,
        "one warning line and no more, from {captured:?}"
    );
    assert!(
        reported[0].contains("dialog=3"),
        "the line carries the dialog number: {}",
        reported[0]
    );
}

/// The inversion Q907 makes of that record, for the dialog it moved.
///
/// `InventoryOffered` carrying [`call`]'s one-byte bucket is 431's silent return:
/// 424's switch took the message, the bucket is shorter than the seventeen bytes
/// 443 needs an id from, and the pin returned before it read the service at 445
/// or 457 and before 469 posted anything. The arm answers that where the message
/// arrives and not by queueing it, because there is no work to owe, and what the
/// handler reads is `Outcome::Owed` — the raise is over, the reply is the presence
/// search's `TRUE` at 409, and no line says a subscription took nothing, because
/// one did.
///
/// No worker is needed to say any of this, which is the point of answering it in
/// the arm: a region that started no offer worker answers the same body the same
/// way. The handler is called rather than served for the reason the test above
/// gives.
#[tokio::test]
async fn an_offer_the_pin_returns_is_taken_by_the_arm_and_reports_nothing_unclaimed() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let handler = handler(&frame);
    let lines = CapturedLines(std::sync::Arc::new(std::sync::Mutex::new(Vec::new())));
    let sink = lines.clone();
    let _guard = ferroan_testkit::log_capture::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || sink.clone())
            .finish(),
    );

    // `InstantMessageDialog.InventoryOffered` 4, base64 as the wire carries it,
    // with the one-byte bucket 431 refuses.
    let body = call("BA==", "AA==", &STAMP.to_string(), RECIPIENT);
    let reply = handler
        .reply(
            body.as_bytes(),
            std::net::IpAddr::from([127, 0, 0, 1]).into(),
        )
        .await;
    let Reply::Xml { body, .. } = reply else {
        panic!("409 answers a reply and not a fault");
    };
    assert_eq!(
        String::from_utf8_lossy(&body),
        reply_word(true),
        "the reply is the presence search's and 431's return does not reach it"
    );
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "431 returned before 469, so the viewer hears no offer"
    );

    let captured =
        String::from_utf8_lossy(&lines.0.lock().unwrap_or_else(|poison| poison.into_inner()))
            .to_string();
    assert!(
        !captured.contains("no subscription took it"),
        "424's switch took the message, so nothing is unclaimed: {captured:?}"
    );
}

/// The same arm with a body it has to hand over and no worker to hand it to.
///
/// `TaskInventoryOffered` has one guard and it is 474's empty bucket, so
/// [`call`]'s one byte is read: 478 takes the asset type, 482 or 490 reads the
/// session for the node, and the read is I/O the frame thread does none of. With
/// no queue behind the arm there is nowhere to put it, and the message is this
/// arm's and not the subscription behind it's — 424 claimed the dialog — so a
/// refusal would leave the slot for a subscriber that cannot take it. The answer
/// is Q868's finding 6 and not the pin's: the region took the message and did not
/// post it, the handler says so on the wire as `FALSE`, and both lines name the
/// dialog. The pin's own `TRUE` at 409 belongs to a region that has the worker
/// `startup.rs` starts, and the test below is that region.
#[tokio::test]
async fn an_offer_with_no_worker_to_read_it_answers_false_and_says_why() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let handler = handler(&frame);
    let lines = CapturedLines(std::sync::Arc::new(std::sync::Mutex::new(Vec::new())));
    let sink = lines.clone();
    let _guard = ferroan_testkit::log_capture::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || sink.clone())
            .finish(),
    );

    // `InstantMessageDialog.TaskInventoryOffered` 9, base64 as the wire carries it.
    let body = call("CQ==", "AA==", &STAMP.to_string(), RECIPIENT);
    let reply = handler
        .reply(
            body.as_bytes(),
            std::net::IpAddr::from([127, 0, 0, 1]).into(),
        )
        .await;
    let Reply::Xml { body, .. } = reply else {
        panic!("the handler answers a reply and not a fault");
    };
    assert_eq!(
        String::from_utf8_lossy(&body),
        reply_word(false),
        "the message was taken and not posted, which is the pair 480 turns into FALSE"
    );
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "504 never ran, so the viewer hears no offer"
    );

    let captured =
        String::from_utf8_lossy(&lines.0.lock().unwrap_or_else(|poison| poison.into_inner()))
            .to_string();
    let reported: Vec<&str> = captured
        .lines()
        .filter(|line| line.contains("was not posted"))
        .collect();
    assert_eq!(
        reported.len(),
        1,
        "one line from the handler and one from the arm, from {captured:?}"
    );
    assert!(
        reported[0].contains("dialog=9"),
        "the handler's line carries the dialog number: {}",
        reported[0]
    );
    assert!(
        captured.contains("holds no offer worker"),
        "and the arm says which of the two is missing: {captured:?}"
    );
}

/// 499-502's rewrite, over a socket, with the read the pin would make.
///
/// `TaskInventoryOffered` always delivers: 485-486 and 493-495 skip the bulk
/// update when the recipient has no copy of the node and 504 posts regardless,
/// which is the difference from `InventoryOffered`'s 447-448 and 459-460 and the
/// reason the two dialogs are not one case. The bucket the viewer hears is the
/// pin's own one byte — 499-502 allocates `new Byte[1]` and copies
/// `im.binaryBucket[0]` into it, and the comment above it says why, "this may be
/// 17 chars long here" — so the seventeen bytes [`offer_bucket`] built are cut to
/// the asset type 478 read and the id 482 read out of the session goes with them.
///
/// The service is [`offer_worker`]'s unreachable one, so the read answers nothing
/// and this is the missing-copy path. The bulk update a reachable service answers
/// with is `the_bulk_update_precedes_the_offer_that_announces_it`'s.
#[tokio::test]
async fn a_task_offer_reaches_the_viewer_with_the_one_byte_bucket_the_pin_rewrites() {
    let frame = region().await;
    let (offers, _worker) = offer_worker(&frame).await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    settle(&feed).await;
    let base = layer_listener(handler_with(&frame, Some(offers))).await;

    acknowledged(
        &reqwest::Client::new(),
        &base,
        &bucketed(
            &call("CQ==", "AQ==", &STAMP.to_string(), RECIPIENT),
            &offer_bucket(),
        ),
    )
    .await;

    let (kinds, message) = drain_until_message(&feed, Instant::now() + ARRIVAL).await;
    assert_eq!(
        kinds,
        vec!["instant_message"],
        "483's read answered nothing, so 485-486 skipped the update and 504 posted"
    );
    let message = message.expect("504 posted and the drain read it");
    let block = &message.message_block;
    assert_eq!(block.dialog, 9, "the dialog the body named");
    assert_eq!(block.to_agent_id, RECIPIENT, "416-421's recipient");
    assert_eq!(
        block.binary_bucket,
        vec![ferroan_scene::inventory_transfer::ASSET_TYPE_FOLDER as u8],
        "499-502 cut the bucket to the one byte 478 read the type from"
    );
    assert_eq!(
        block.timestamp, STAMP,
        "162-163 belongs to the text subscription and did not run"
    );
    assert_eq!(
        block.offline, 1,
        "158-159 needs a client the inbound call does not pass"
    );
}

/// 447-448's and 459-460's drop, over a socket.
///
/// `InventoryOffered` does not always deliver. 441 splits on the asset type the
/// bucket's first byte names, 445 or 457 reads the recipient's own folder or item
/// through the service, and both branches return without posting when the read
/// answers nothing: there is no copy to offer, so 451's and 461's bulk update has
/// nothing to carry and 469's message would announce an offer the recipient cannot
/// accept. The reply is still `TRUE`, because 409's `successful` is the presence
/// search's and was written before the raise.
#[tokio::test]
async fn an_offer_whose_copy_the_service_cannot_answer_is_posted_to_nobody() {
    let frame = region().await;
    let (offers, _worker) = offer_worker(&frame).await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    settle(&feed).await;
    let base = layer_listener(handler_with(&frame, Some(offers))).await;

    acknowledged(
        &reqwest::Client::new(),
        &base,
        &bucketed(
            &call("BA==", "AA==", &STAMP.to_string(), RECIPIENT),
            &offer_bucket(),
        ),
    )
    .await;

    let (kinds, message) = drain_until_message(&feed, Instant::now() + QUIET).await;
    assert!(
        kinds.is_empty() && message.is_none(),
        "447-448 returned before 469, so the viewer hears neither the update nor \
         the offer: {kinds:?}"
    );
}

/// Q907's review FIX, `InventoryOffered`: a folder whose contents read fails is
/// still delivered.
///
/// `XInventoryServicesConnector.GetFolderContent` 201-237 answers null at 215-216
/// and at 215-216 only — when `CheckReturn` is false. A timeout, a connection
/// failure, an HTTP error status or an unparseable reply is caught at 231-234, and
/// 236 returns the collection 203-208 built, which for a read that never parsed is
/// the empty one. `LLClientView.SendBulkUpdateInventoryFolderRecursive` 2730 adds
/// the folder's block *before* the read at 2738, so an empty collection sends that
/// block with no contents and no subfolders, and `InventoryTransferModule.cs` 469
/// then posts the offer. The sending region was answered `TRUE` at 402-411 and 409
/// before the raise, so nobody learns of the loss.
///
/// [`OfferStub`] answers 445's `GetFolder` and gives the walk's contents read an
/// HTTP 500, which is that caught exception. Before the fix the walk turned it into
/// no delivery and the viewer heard neither packet; the pin delivers both.
#[tokio::test]
async fn a_folder_offer_survives_a_contents_read_that_fails() {
    let (kinds, bulk, message, methods) = offered_over_a_stub("BA==").await;

    assert_eq!(
        methods,
        vec![
            "GETFOLDER".to_owned(),
            "GETMULTIPLEFOLDERSCONTENT".to_owned()
        ],
        "445 read the folder and the walk then read its contents, which is the read \
         that failed: {methods:?}"
    );
    assert_eq!(
        kinds,
        vec!["bulk_update", "instant_message"],
        "2730's folder block went out over the empty collection and 469 posted the \
         offer behind it: {kinds:?}"
    );

    let bulk = bulk.expect("the walk sent the folder's block");
    assert_eq!(
        bulk.agent_data.agent_id, RECIPIENT,
        "the recipient's own client"
    );
    assert!(
        bulk.item_data.is_empty(),
        "the contents read answered no items, so 2740's loop never ran"
    );
    let block = bulk
        .folder_data
        .first()
        .expect("2730 added the folder's block before the read");
    assert_eq!(
        block.folder_id, OFFERED,
        "the block names the folder 443 read out of the bucket and 445 asked for"
    );
    assert_eq!(
        block.name,
        b"Offered\0".to_vec(),
        "the row the stub answered, through `bulk_text`'s NUL-terminated byte field"
    );

    let message = message.expect("469 posted and the drain read it");
    assert_eq!(message.message_block.dialog, 4, "the dialog the body named");
    assert_eq!(
        message.message_block.to_agent_id, RECIPIENT,
        "416-421's recipient"
    );
    assert_eq!(
        message.message_block.binary_bucket,
        offer_bucket(),
        "465-467 rewrote the bucket to the asset type and the copy's own id, and \
         the id the service answered is the id the bucket named"
    );
    assert_eq!(
        message.message_block.timestamp, STAMP,
        "162-163 belongs to the text subscription and did not run"
    );
}

/// Q907's review FIX, `TaskInventoryOffered`: the same failed contents read, and
/// the same delivery — but here the pin posts even when the read answers nothing
/// at all, so this dialog loses a message the pin delivers after a worse failure.
///
/// 483's folder is the session id 490 reads and not the bucket's, so the block the
/// walk sends names [`SESSION`]; 499-502 still cuts the bucket to its one byte, and
/// 504 posts behind the update exactly as 469 does.
#[tokio::test]
async fn a_task_offer_survives_a_contents_read_that_fails() {
    let (kinds, bulk, message, methods) = offered_over_a_stub("CQ==").await;

    assert_eq!(
        methods,
        vec![
            "GETFOLDER".to_owned(),
            "GETMULTIPLEFOLDERSCONTENT".to_owned()
        ],
        "483 read the session's folder and the walk then read its contents: {methods:?}"
    );
    assert_eq!(
        kinds,
        vec!["bulk_update", "instant_message"],
        "2730's folder block went out over the empty collection and 504 posted the \
         offer behind it: {kinds:?}"
    );

    let bulk = bulk.expect("the walk sent the folder's block");
    let block = bulk
        .folder_data
        .first()
        .expect("2730 added the folder's block before the read");
    assert_eq!(
        block.folder_id, SESSION,
        "490 reads the folder out of `im.imSessionID` and not out of the bucket, so \
         the block names the session"
    );

    let message = message.expect("504 posted and the drain read it");
    assert_eq!(message.message_block.dialog, 9, "the dialog the body named");
    assert_eq!(
        message.message_block.binary_bucket,
        vec![ferroan_scene::inventory_transfer::ASSET_TYPE_FOLDER as u8],
        "499-502 cut the bucket to the one byte 478 read the type from"
    );
}

/// Q907's review FIX, the second half: a contents reply the reader **refuses** is
/// a failure and not a refusal, and the folder offer still goes out.
///
/// The two cases above answer an HTTP 500, which never reaches a reader. This one
/// answers a 200 whose body [`UNPARSEABLE_CONTENTS`] is, and the two answers part
/// at the decode. `MakePostDicRequest` reads a reply that names a nonzero length
/// through `ServerUtils.ParseXmlResponse(Stream)` (838-841), the overload with no
/// `catch`, and rethrows what it raises (847). `GetMultipleFoldersContent` — the
/// plural read the walk goes through — catches that at 320-323 and 325 returns the
/// array 241 built, which for a request that never parsed is all nulls, so 2730's
/// folder block still goes out and 469 still posts.
///
/// A decode that swallowed the failure read the same body as `{}`, which
/// [`check_return`] answers as `CheckReturn`'s false — the one null 215-216 gives,
/// the one the pin's walk dereferences at `LLClientView.cs` 2739 and throws on —
/// and the offer was lost while the sending region had already been answered
/// `TRUE` at 409. `folders_content` reads through `post_raw_stream` now, so the
/// refusal arrives as `InventoryError::Reply` and [`iar_drive::fetch_tree`]'s
/// failure arm walks the folder empty.
#[tokio::test]
async fn a_folder_offer_survives_a_contents_reply_the_reader_refuses() {
    let (kinds, bulk, message, methods) =
        offered_over_a_stub_with("BA==", ContentsAnswer::Unparseable).await;

    assert_eq!(
        methods,
        vec![
            "GETFOLDER".to_owned(),
            "GETMULTIPLEFOLDERSCONTENT".to_owned()
        ],
        "445 read the folder and the walk then read its contents, which is the reply \
         the reader refused: {methods:?}"
    );
    assert_eq!(
        kinds,
        vec!["bulk_update", "instant_message"],
        "the refused body is a failure and not a refusal, so 2730's folder block went \
         out over the empty collection and 469 posted the offer behind it: {kinds:?}"
    );

    let bulk = bulk.expect("the walk sent the folder's block");
    assert_eq!(
        bulk.agent_data.agent_id, RECIPIENT,
        "the recipient's own client"
    );
    assert!(
        bulk.item_data.is_empty(),
        "the reply named no row the walk could read, so 2740's loop never ran: {:?}",
        bulk.item_data
    );
    let block = bulk
        .folder_data
        .first()
        .expect("2730 added the folder's block before the read");
    assert_eq!(
        block.folder_id, OFFERED,
        "the block names the folder 443 read out of the bucket and 445 asked for"
    );

    let message = message.expect("469 posted and the drain read it");
    assert_eq!(message.message_block.dialog, 4, "the dialog the body named");
    assert_eq!(
        message.message_block.to_agent_id, RECIPIENT,
        "416-421's recipient"
    );
    assert_eq!(
        message.message_block.binary_bucket,
        offer_bucket(),
        "465-467 rewrote the bucket, and the folder the stub echoed back carries the \
         id the bucket named"
    );
    assert_eq!(
        message.message_block.timestamp, STAMP,
        "162-163 belongs to the text subscription and did not run"
    );
}

/// The same refused contents reply on the `TaskInventoryOffered` arm.
///
/// 483's folder is the session id 490 reads and not the bucket's, so the block the
/// walk sends names [`SESSION`]; 499-502 still cuts the bucket to its one byte, and
/// 504 posts behind the update exactly as 469 does. This dialog is the one that
/// loses a message the pin delivers after a worse failure, because 485-486 and
/// 493-495 skip the bulk update and 504 posts whatever the read answered — but a
/// *refusal* is not one of those answers: the pin's walk throws on the null at
/// 2739 and `EventManager.cs` 2136-2140 catches it, so nothing is posted for
/// either dialog, which is what this case keeps from happening.
#[tokio::test]
async fn a_task_offer_survives_a_contents_reply_the_reader_refuses() {
    let (kinds, bulk, message, methods) =
        offered_over_a_stub_with("CQ==", ContentsAnswer::Unparseable).await;

    assert_eq!(
        methods,
        vec![
            "GETFOLDER".to_owned(),
            "GETMULTIPLEFOLDERSCONTENT".to_owned()
        ],
        "483 read the session's folder and the walk then read its contents: {methods:?}"
    );
    assert_eq!(
        kinds,
        vec!["bulk_update", "instant_message"],
        "2730's folder block went out over the empty collection and 504 posted the \
         offer behind it: {kinds:?}"
    );

    let bulk = bulk.expect("the walk sent the folder's block");
    let block = bulk
        .folder_data
        .first()
        .expect("2730 added the folder's block before the read");
    assert_eq!(
        block.folder_id, SESSION,
        "490 reads the folder out of `im.imSessionID` and not out of the bucket, so \
         the block names the session"
    );

    let message = message.expect("504 posted and the drain read it");
    assert_eq!(message.message_block.dialog, 9, "the dialog the body named");
    assert_eq!(
        message.message_block.binary_bucket,
        vec![ferroan_scene::inventory_transfer::ASSET_TYPE_FOLDER as u8],
        "499-502 cut the bucket to the one byte 478 read the type from"
    );
}

/// Q907's order, read at the frame where it is written.
///
/// `InventoryTransferModule.cs` 451 and 461 send the bulk update and only then
/// 469 and 504 send the message, and a viewer that heard the offer first would be
/// told of a folder or an item it had not been told exists. `Scene::deliver_offer`
/// is the one place that order is written and a viewer feed is the one place it
/// can be read back in sequence, so this drives the frame's own door instead of
/// the socket: the socket tests above cannot reach it, because the service they
/// read is unreachable and so no update is ever built.
///
/// The packet is a default `BulkUpdateInventory` and not one a folder walk
/// produced. What is asserted here is *which* packet arrived first and not what is
/// in it; what a walk puts in one is `crates/ferroan-scene`'s own IAR tests'
/// subject, and the walk this row reuses is bounded by `iar_drive`'s two ceilings
/// under its own route.
#[tokio::test]
async fn the_bulk_update_precedes_the_offer_that_announces_it() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    settle(&feed).await;

    frame
        .offer_delivered(
            RECIPIENT,
            Some(ferroan_scene::inventory_transfer::OfferUpdate::Packets(
                vec![ferroan_protocol::msgs::BulkUpdateInventory::default()],
            )),
            Box::new(ferroan_protocol::msgs::ImprovedInstantMessage::default()),
            None,
        )
        .expect("the frame takes an offer whose recipient is seated");

    let (kinds, _message) = drain_until_message(&feed, Instant::now() + ARRIVAL).await;
    assert_eq!(
        kinds,
        vec!["bulk_update", "instant_message"],
        "451's or 461's update and then 469's or 504's message, in that order"
    );

    // 485-486 and 493-495 post the message with no update ahead of it, and 447-448
    // and 459-460 post nothing at all. The same door handed no update owes the
    // viewer the message and nothing before it, which is the other half of what
    // `deliver_offer`'s `Option<OfferUpdate>` means.
    frame
        .offer_delivered(
            RECIPIENT,
            None,
            Box::new(ferroan_protocol::msgs::ImprovedInstantMessage::default()),
            None,
        )
        .expect("the frame takes the second offer");
    let (kinds, _message) = drain_until_message(&feed, Instant::now() + ARRIVAL).await;
    assert_eq!(
        kinds,
        vec!["instant_message"],
        "a post with no bulk update sends the message and nothing ahead of it"
    );
}

/// Q907's review FIX: the item arm of an offer, over a socket, to the row the
/// service answered.
///
/// 441's switch reads the bucket's first byte as an `AssetType` and splits at
/// 441: `AssetType.Folder` takes the `GetFolder` at 445 and every other type
/// takes the `GetItem` at 457. Nothing above drove that second read — every
/// socket case here posted a folder-type bucket and
/// `the_bulk_update_precedes_the_offer_that_announces_it` hands the frame a
/// `Packets` update — so 457's row, `push_item`'s mapping of it, `item_event`'s
/// element and `Scene::deliver_offer`'s `Element` arm were all unexercised, and a
/// defect in any of them would have passed every test.
///
/// What the pin answers is recorded and not decoded. `off-item` in
/// `fixtures/instant-message/cases.json` carries a seventeen-byte bucket whose
/// first byte is [`ITEM_ASSET_TYPE`] and an `inventory` node, and its canonical
/// line in `fixtures/instant-message/literals.json` reads
/// `read=item copy=yes updates=1 order=update,message bucket=17`: the read the
/// pin made at 457, the row that read answered, one bulk update and the message
/// behind it. Those four are the assertions below. Its sibling `off-item-missing`
/// is the same read answering nothing, and that one is
/// `an_offer_whose_copy_the_service_cannot_answer_is_posted_to_nobody`'s.
///
/// The row the read answers is not the row the bucket named, and that is the
/// point. [`OfferStub`] gives [`ITEM_NODE`] as the row's `ID` while the bucket
/// names [`OFFERED`], which is what `off-item`'s `inventory` node does to its
/// bucket's own bytes. 467 writes `copyID` — 461's row's `ID`, parsed out of the
/// reply at `BuildItem` 761 and not the id 455 read out of the bucket — so the
/// element's `ItemID` and the posted bucket are both [`ITEM_NODE`]. A port that
/// copies the id it read rather than the id the row answered fails here and
/// passes every recorded case, because a line carries only the bucket's length.
///
/// The order is read off the give sink and not off the viewer feed, and the two
/// are drained in one pass with the sink's kind pushed first for a reason worth
/// stating. 461's update and 469's message are both posted from the frame's own
/// thread, one after the other, at `frame.rs` 23584-23588 and 23596, so a pass
/// that has seen the message has necessarily seen the element first — which is
/// also why the pass takes the feed before it drains the sink. A reversed pair is
/// therefore a defect and not the test's schedule.
#[tokio::test]
async fn an_item_offer_sends_the_row_the_service_answered() {
    let frame = region().await;
    let stub = OfferStub::new();
    let service = serve(stub.router()).await;
    let inventory =
        InventoryClient::new(&service, reqwest::Client::new()).expect("the stub names an endpoint");
    let (sender, inbox) = mpsc::channel(OFFER_JOBS);
    let worker = ferroan_region::offer_drive::spawn(Arc::clone(&frame), inbox, inventory);
    let feed = frame.new_feed();

    // The sink a give's bulk-update element is queued through, which
    // `deliver_offer`'s `Element` arm reaches and the viewer feed does not:
    // `Scene::emit_event` 23418-23434 calls it and logs and drops when no region
    // installed one. `startup.rs` 2408 points the region's own at one agent's
    // event queue; this points it at the test.
    let queued: Arc<std::sync::Mutex<Vec<(Uuid, String)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = Arc::clone(&queued);
    frame
        .set_give_sender(Arc::new(move |agent, bytes| {
            sink.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push((agent, String::from_utf8_lossy(bytes).into_owned()));
        }))
        .expect("the sink is installed")
        .wait()
        .await
        .expect("the frame installed the sink");

    seat(&frame, RECIPIENT, &feed).await;
    settle(&feed).await;
    // A login posts no give, and the sink outlives this test's action, so what it
    // holds before the post is not the offer's.
    queued
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clear();
    let base = layer_listener(handler_with(&frame, Some(sender))).await;

    acknowledged(
        &reqwest::Client::new(),
        &base,
        &bucketed(
            &call("BA==", "AA==", &STAMP.to_string(), RECIPIENT),
            &item_offer_bucket(),
        ),
    )
    .await;

    let mut kinds: Vec<&'static str> = Vec::new();
    let mut element: Option<(Uuid, String)> = None;
    let mut message = None;
    let deadline = Instant::now() + ARRIVAL;
    while Instant::now() < deadline && message.is_none() {
        // The feed is taken before the sink is drained, and the sink's kind is
        // pushed before the feed's, because the two channels carry the two halves
        // of one post and no ordering between them is published. `deliver_offer`
        // raises the element at `frame.rs` 23584-23588 and the message at 23596,
        // both on the frame's own thread, so the element is queued before the
        // message exists: a pass that has taken the message has necessarily had
        // the element too, and taking the feed first is what lets the test see
        // that. Draining the sink first left a window the other way — the frame
        // could post both between the two reads, and the pass would then hold the
        // message and no element, which is the failure this order cannot produce.
        let packets = feed.take_avatar_packets(64);
        let held: Vec<(Uuid, String)> = {
            let mut guard = queued.lock().unwrap_or_else(|poison| poison.into_inner());
            std::mem::take(&mut *guard)
        };
        for (agent, text) in held {
            kinds.push("bulk_update_element");
            element.get_or_insert((agent, text));
        }
        for packet in packets {
            match packet {
                AvatarPacket::BulkUpdate(_) => kinds.push("bulk_update"),
                AvatarPacket::InstantMessage(incoming) => {
                    kinds.push("instant_message");
                    message = Some(*incoming);
                }
                _ => kinds.push("other"),
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let methods = stub.methods();
    drop(worker);

    assert_eq!(
        methods,
        vec!["GETITEM".to_owned()],
        "441's `else` at 453 read the recipient's own item at 457 and asked for no \
         folder, which is the read `off-item`'s line names `read=item`: {methods:?}"
    );
    assert_eq!(
        kinds,
        vec!["bulk_update_element", "instant_message"],
        "461's update went to the recipient's event queue and 469 posted the offer \
         behind it, the two calls `off-item`'s line records as `updates=1 \
         order=update,message`: {kinds:?}"
    );

    let (agent, element) = element.expect("461's update reached the give sink");
    assert_eq!(agent, RECIPIENT, "461 is the recipient's own client");
    assert!(
        element.contains("<string>BulkUpdateInventory</string>"),
        "the element is the message `LLClientView.cs` 2845-2846 names and \
         `EventQueueGetHandlers.cs` 466-516 queues: {element}"
    );
    assert_eq!(
        element.matches("<key>ItemID</key>").count(),
        1,
        "one row, because 461 hands the one item the read answered to \
         `SendBulkUpdateInventory` and not a collection: {element}"
    );
    assert!(
        element.contains(&format!("<key>ItemID</key><uuid>{ITEM_NODE}</uuid>")),
        "461 hands the row 457 answered to `SendBulkUpdateInventory`, so the element \
         carries that row's own id and not the id 455 read out of the bucket: \
         {element}"
    );
    assert!(
        !element.contains(&format!("<key>ItemID</key><uuid>{OFFERED}</uuid>")),
        "and the bucket's id is nowhere in it: {element}"
    );

    let message = message.expect("469 posted and the drain read it");
    assert_eq!(message.message_block.dialog, 4, "the dialog the body named");
    assert_eq!(
        message.message_block.to_agent_id, RECIPIENT,
        "416-421's recipient"
    );
    assert_eq!(
        message.message_block.binary_bucket,
        rewritten_item_bucket(),
        "465-467 rewrote the bucket to the asset type 441 read and 467's `copyID`, \
         which is the row 457 answered and not the id 455 read out of the bucket: \
         the posted bytes are {:?} and the request's were {:?}",
        message.message_block.binary_bucket,
        item_offer_bucket()
    );
    assert_eq!(
        message.message_block.binary_bucket.len(),
        item_offer_bucket().len(),
        "the rewrite is seventeen bytes either way, which is the only part of it a \
         recorded line carries and why `off-item` cannot tell the two ids apart"
    );
    assert_eq!(
        message.message_block.timestamp, STAMP,
        "162-163 belongs to the text subscription and did not run"
    );
}

/// The key the module holds is compared before anything else runs: 253-264
/// answers the pin's `error_resp`, whose bytes are `InstantMessageResponse`
/// 441-448's, when the body carries no `message_key` or carries another.
/// `[Messaging] MessageKey` 82 is the reader and `attach` is what puts it on the
/// handler, so this drives the whole leg over a socket rather than building a
/// `MessageTransfer` by hand the way the fixture replay does.
#[tokio::test]
async fn a_body_that_does_not_carry_the_module_key_is_refused() {
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let base = serve(
        grid_instant_message::attach(
            axum::Router::new().fallback(not_found),
            &Messaging {
                enabled: true,
                message_key: "secret".to_owned(),
                text_subscriber: true,
                inventory_subscriber: true,
                lure_subscriber: true,
            },
            &Some(Arc::clone(&frame)),
            &ControlPlaneAccess::default(),
            None,
            &GroupsClient::default(),
            None,
            // No offer worker behind the arm (Q907).
            None,
        )
        .await,
    )
    .await;
    let client = reqwest::Client::new();
    let body = call("AA==", "AA==", &STAMP.to_string(), RECIPIENT);

    // A key that is not the module's: 262's comparison fails and 263 answers.
    let posted = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(keyed(&body, "nope"))
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(false),
        "253-264 answered before the object was built"
    );

    // No key member at all: 260's `Contains` fails and the answer is the same.
    let posted = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(body.clone())
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(false)
    );
    assert!(
        wait_for_message(&feed, Instant::now() + QUIET)
            .await
            .is_none(),
        "neither refusal delivered"
    );

    // The key the module holds: the guard passes and the message is delivered.
    let posted = client
        .post(&base)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(keyed(&body, "secret"))
        .send()
        .await
        .expect("the port answers");
    assert_eq!(posted.status().as_u16(), 200);
    assert_eq!(
        String::from_utf8_lossy(&posted.bytes().await.expect("the reply")),
        reply_word(true)
    );
    assert_eq!(
        wait_for_message(&feed, Instant::now() + ARRIVAL)
            .await
            .expect("the keyed body was delivered")
            .message_block
            .to_agent_id,
        RECIPIENT
    );
}

// ---------------------------------------------------------------------------
// Q944: the sending half, in the same run as the receiving half. Every case
// above posts a body a test wrote; the case below has the body written by a
// second region's own outbound route and read by this one's handler over the
// same socket, which is the only way to show the two halves agree.
// ---------------------------------------------------------------------------

/// The region the sending region's services say the recipient lives in, which
/// is the region this file serves. The frame's own id is not read by the route:
/// what makes the two ends one region is the server URI the grid service
/// answers with, and it names this listener.
const NEIGHBOUR: Uuid = Uuid::from_u128(0x868_0010);

/// The two Robust services a sending region reads, on one loopback port: where
/// the recipient is, and where the region they are in lives.
///
/// Both answers are fixed, because this run is one message along one path and a
/// service that changed its answer would be a different run. `tests/grid_send.rs`
/// is where the answers vary; what it cannot do is seat a viewer, and this is.
struct Services {
    /// Region B's listener, with no trailing slash: the pin's setter adds it.
    receive: String,
    /// The region the recipient is in, which both documents name — one constant
    /// read twice rather than two literals that could drift apart.
    region: Uuid,
}

/// `PresenceServerPostHandler.cs` 197's shape as
/// `fixtures/http-status/presence-getagents-200.json` recorded it: one row, the
/// recipient and the region.
fn presence_document(services: &Services) -> Response {
    let mut row = FieldMap::new();
    row.insert("UserID".to_owned(), Field::Str(RECIPIENT.to_string()));
    row.insert(
        "RegionID".to_owned(),
        Field::Str(services.region.to_string()),
    );
    let mut reply = FieldMap::new();
    reply.insert("presence0".to_owned(), Field::Map(row));
    document(&reply)
}

/// The `/grid` step of `fixtures/grid/service.json`, narrowed to the cells
/// `parse_region_server` reads. `serverURI` names this file's listener, so the
/// route's post lands on region B's root; the cell carries no trailing slash and
/// the setter's rule adds one.
fn grid_document(services: &Services) -> Response {
    let mut row = FieldMap::new();
    row.insert("uuid".to_owned(), Field::Str(services.region.to_string()));
    row.insert("locX".to_owned(), Field::Str("8192".to_owned()));
    row.insert("locY".to_owned(), Field::Str("8192".to_owned()));
    row.insert("sizeX".to_owned(), Field::Str("256".to_owned()));
    row.insert("sizeY".to_owned(), Field::Str("256".to_owned()));
    row.insert("regionName".to_owned(), Field::Str("Ferroan".to_owned()));
    row.insert("access".to_owned(), Field::Str("13".to_owned()));
    row.insert("owner_uuid".to_owned(), Field::Str(SENDER.to_string()));
    row.insert("serverIP".to_owned(), Field::Str("127.0.0.1".to_owned()));
    row.insert("serverHttpPort".to_owned(), Field::Str("0".to_owned()));
    row.insert("serverURI".to_owned(), Field::Str(services.receive.clone()));
    let mut reply = FieldMap::new();
    reply.insert("result".to_owned(), Field::Map(row));
    document(&reply)
}

async fn neighbour_presence(State(services): State<Arc<Services>>) -> Response {
    presence_document(&services)
}

async fn neighbour_grid(State(services): State<Arc<Services>>) -> Response {
    grid_document(&services)
}

/// A reply document, written by the pin's own encoder and served as the Robust
/// services serve one.
fn document(fields: &FieldMap) -> Response {
    let xml = build_xml_response(fields).expect("the reply builds");
    (
        StatusCode::OK,
        [(
            HeaderName::from_static("content-type"),
            HeaderValue::from_static("application/xml"),
        )],
        xml,
    )
        .into_response()
}

/// The run the item asks for: two Ferroan regions, and the second viewer hears
/// what the first region's script sent.
///
/// Region A is the outbound route and the two services. Region B is everything
/// above — a real `TerrainFrame`, a seated viewer, and the layer mount
/// `startup.rs` serves when `[RemoteAdmin]` is off — so the packet the viewer
/// reads was built by this repository's own code at both ends. Nothing between
/// them is a fake but the two Robust services, and they are fakes only because
/// a real presence and grid service would be a third region's worth of setup for
/// two cells of answer.
///
/// The message is dialog 19, `InstantMessageDialog.MessageFromObject`: what
/// `llInstantMessage` sends, and one of the five `ferroan_region::
/// instant_message::PASSED_DIALOGS` names. A script message the receiving region
/// refused at `InstantMessageModule.OnInstantMessage` 146-156 would prove
/// nothing about the run.
#[tokio::test]
async fn a_message_from_one_region_reaches_the_viewer_of_the_next() {
    // Region B, the half this file owns.
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;
    let base = layer_listener(handler(&frame)).await;

    // Region A's two services, on a port of their own, answering that the
    // recipient is in NEIGHBOUR and that NEIGHBOUR is reached at region B.
    let services = Arc::new(Services {
        receive: base.trim_end_matches('/').to_owned(),
        region: NEIGHBOUR,
    });
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("an ephemeral loopback port");
    let address: SocketAddr = socket.local_addr().expect("the bound address");
    let served = axum::Router::new()
        .route("/presence", post(neighbour_presence))
        .route("/grid", post(neighbour_grid))
        .with_state(Arc::clone(&services));
    tokio::spawn(async move {
        axum::serve(socket, served)
            .await
            .expect("the listener serves");
    });

    // Region A's outbound route, built the way `startup.rs` builds it from
    // `[Messaging]` and the service URIs. `user_account_server_uri` is empty,
    // which is no account service at all, so the locality read the hypergrid
    // selection makes never runs and every recipient is local. The message key
    // is empty and region B's handler was built with an empty key too, so the
    // guard at 253-264 does not run on either side.
    let route = GridSendRoute::build(GridSendSettings {
        grid_server_uri: format!("http://{address}"),
        presence_server_uri: format!("http://{address}"),
        user_account_server_uri: String::new(),
        scope_id: Uuid::nil(),
        message_key: String::new(),
        hypergrid: false,
    });

    route
        .send(&OutboundMessage {
            from_agent_id: SENDER,
            from_agent_name: NAME.to_owned(),
            to_agent_id: RECIPIENT,
            dialog: 19,
            from_group: false,
            message: TEXT.to_owned(),
            im_session_id: SESSION,
            offline: 0,
            position: [96.0, 96.0, 20.0],
            binary_bucket: Vec::new(),
            parent_estate_id: ESTATE,
            // The region the message starts in, which the packet carries and not
            // this one's.
            region_id: REMOTE_REGION,
            timestamp: STAMP,
        })
        .expect("the route took it");

    let message = wait_for_message(&feed, Instant::now() + ARRIVAL)
        .await
        .expect("the second viewer heard what the first region sent");
    let (agent, block) = (&message.agent_data, &message.message_block);
    assert_eq!(
        agent.agent_id, SENDER,
        "fromAgentID, the script's owner and not either recipient"
    );
    assert_eq!(agent.session_id, Uuid::nil(), "LLClientView.cs 1183");
    assert_eq!(block.to_agent_id, RECIPIENT);
    assert_eq!(block.id, SESSION, "the session id, which is not nil");
    assert_eq!(block.dialog, 19, "the dialog the route carried, unedited");
    assert!(!block.from_group, "the route's from_group false");
    assert_eq!(block.offline, 0, "158-159 ran on a null client");
    assert_eq!(block.parent_estate_id, ESTATE);
    assert_eq!(
        block.region_id, REMOTE_REGION,
        "the sending region's id, not this one's"
    );
    assert_eq!(block.position.to_array(), [96.0, 96.0, 20.0]);
    assert_eq!(
        block.from_agent_name,
        format!("{NAME}\0").into_bytes(),
        "the name and the NUL LLClientView.cs 1206 writes"
    );
    assert_eq!(
        block.message,
        format!("{TEXT}\0").into_bytes(),
        "the text and the NUL 1211 writes"
    );
    assert_eq!(block.timestamp, STAMP, "162-163 left a carried stamp alone");

    // The send succeeded, so the route remembered the region it succeeded in and
    // raised nothing: the undeliverable event is Q869's store, and a delivered
    // message must not reach it. Both lines are read after the wait and not before
    // it: the worker writes the map after the post returns and the post returns
    // after the reply this viewer has already heard, and a counter read early is
    // 0 of a send that has not finished as much as of one that succeeded.
    assert_eq!(
        wait_remembered(&route, RECIPIENT, Instant::now() + REMEMBERED).await,
        Some(NEIGHBOUR),
        "the region the success was for"
    );
    assert_eq!(route.undelivered(), 0, "the message was delivered");
    route.close();
}
