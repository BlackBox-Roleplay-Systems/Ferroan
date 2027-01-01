// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q914's first part and Q972's second in a running region: two viewers, one
//! friends service, and the five doors that turn a viewer's packet into rows and
//! into packets on somebody else's feed.
//!
//! Every case's **offer** leg starts from a **datagram**, and four cases read
//! the friend id of an accept or a decline off one the same way.
//! [`ferroan_protocol::build_packet`] writes the packet the way the circuit's
//! own encoder does, [`ferroan_protocol::parse_packet`] reads it back the way
//! the serve loop does and [`Msg::decode`](ferroan_protocol::Msg::decode) the
//! way the arm does, so what reaches the region is the field the arm reads and
//! not a value the test invented. Five cases hand `accept` or `decline` an id
//! no datagram carried — the not-here case, the child-only case, the
//! off-connector case and the two store cases that go through `the_three_doors`
//! — because the gate each of them tests sits above the packet; the road a 297
//! or a 298 takes through the circuit to those two arms is walked instead by
//! `a_friendship_packet_walks_the_dispatch_to_both_viewers_and_the_service` in
//! `src/main.rs`. The three packets are 297, 298 and a 254 whose dialog is 38,
//! and the field each one carries is the one `LLClientView.cs` 9151-9173 and
//! 9126-9149 read at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
//!
//! Q972's two doors add two more datagrams here — a 300 whose one field is
//! `ExBlock.OtherID` (9175-9181) and a 320 whose two are the first `Rights`
//! block's `AgentRelated` and `RelatedRights` (12427-12433) — and one thing the
//! other three do not have: the packet the **asker** is answered with. A 297's
//! (322) is a list of ids a circuit builds out of a `ScenePresenceNotifications`
//! and a 298's is nothing at all, but `RemoveFriendship` 812 and `GrantRights`
//! 919 each write one packet on the caller's own circuit, so the answer carries
//! the values `send_terminate_friend` and `send_change_user_rights` in
//! `crates/ferroan-client/src/circuit_friends.rs` need and a case here reads
//! them out of a [`SceneAnswer`] instead of off a feed. What a feed carries is
//! the **friend's** copy, built in `crates/ferroan-region/src/friends.rs` and
//! framed by the `avatar_payloads` arm — and the session that arm stamps is a
//! circuit's, which a region test does not have, so the walk in `src/main.rs`
//! witnesses it and a case here reads the nil the region wrote.
//!
//! What each case then witnesses is the whole of a door: the rows the friends
//! service holds afterwards, read out of the table rather than read back through
//! the connector, the packets on **both** viewers' feeds, and the answer the
//! caller's circuit gets. [`ferroan_services::friends::FriendsHttp`] is the
//! service the region talks to and it is the pin's own schema, so "what is
//! stored" is a row and not a call. The last two cases run against [`DeadEnd`]
//! instead — an endpoint that answers every call with the pin's own failure
//! document, or with a 500 and an empty body — and take the methods it recorded
//! in place of a table, because what they witness is a door that delivers
//! whatever the store said. [`Accounts`] is the second service, for the
//! same reason: the name on a delivered message is `GetFriendshipRequesterName`'s
//! (728-732) and `client.Name`'s (451) read off `UserAccountService`, so a case
//! that wants to know where that name came from has to stand one up and seed it
//! with a name nothing else on the path carries.
//!
//! The cross-region leg is not here and cannot be: a friend on another region of
//! the grid needs `GridService.GetRegionByUUID` and a connector that posts to
//! that region's server URI, and Q914's brief makes both avatars in one region
//! the first part. `a_friend_who_is_not_here_is_counted_and_nothing_is_sent`
//! records what the region does instead, and
//! `a_friend_who_is_only_a_child_is_counted_and_hears_nothing` records the same
//! for a friend the region holds only as a view child, which
//! `LocateClientObject`'s `!IsChildAgent` (581) refuses. Q972's two doors have
//! the same two shapes in `a_friend_who_is_not_here_still_answers_both_new_doors`
//! and `a_friend_who_is_only_a_child_hears_no_termination_and_no_rights_change`,
//! and the termination is not like the three above it on that branch: 812 has
//! gone out by the time 819 asks, so `NotHere` still answers a payload where an
//! accept's and a decline's answer nothing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU32;
use std::time::{Duration, Instant};

use ferroan_client::friends::{
    DIALOG_FRIENDSHIP_ACCEPTED, DIALOG_FRIENDSHIP_DECLINED, DIALOG_FRIENDSHIP_OFFERED,
    Packet as OfferPacket,
};
use ferroan_client::{SceneAnswer, SceneReply};
use ferroan_config::Config;
use ferroan_db::{Backend, Pool};
use ferroan_protocol::msgs::{
    AcceptFriendship, ChangeUserRights, DeclineFriendship, GrantUserRights, ImprovedInstantMessage,
    OfflineNotification, OnlineNotification, TerminateFriendship, accept_friendship,
    change_user_rights, decline_friendship, grant_user_rights, improved_instant_message,
    terminate_friendship,
};
use ferroan_protocol::{Msg, parse_packet};
use ferroan_region::friends::{
    FriendsCache, FriendsClient, Friendships, NAME_UNKNOWN, Outcome, friendship_accept,
    friendship_decline, friendship_grant_rights, friendship_offer, friendship_terminate,
};
use ferroan_scene::terse::ViewerFeed;
use ferroan_scene::{
    AvatarLook, AvatarPacket, DeleteRights, EstateInfo, GodController, Presence, RegionInfoModel,
    TerrainFrame, ViewerLink,
};
use ferroan_services::FriendsHttp;
use ferroan_services::account::{
    Account, AccountHttp, AccountPlugins, AccountService, AccountStore, SystemClock,
};
use sqlx::Row;
use uuid::Uuid;

/// The viewer whose circuit posts the packet. On the offer that is the offerer;
/// on the accept and the decline it is the viewer **answering** an offer, and the
/// pin's `friendID` (734-738, 775-802) is the one who raised it — 736's own log
/// reads "{client.AgentId} accepted friendship from {friendID}". The identifier
/// is named for the offer case and this is the general definition, so the two
/// halves read as independent scenarios and not as one story continued.
const OFFERER: Uuid = Uuid::from_u128(0x914_0001);
/// The viewer whose feed the message lands on: `ToAgentID` on the offer and
/// `friendID` on the accept and the decline, which is the party the offer was
/// raised against there and the party it is answered to here.
const FRIEND: Uuid = Uuid::from_u128(0x914_0002);
/// A viewer the region holds no presence for, the cross-region case's subject.
const AWAY: Uuid = Uuid::from_u128(0x914_0003);
/// The region's own uuid, which `GridInstantMessage.cs` 98 stamps.
const REGION: Uuid = Uuid::from_u128(0x914_0010);
/// The estate's parent, `EstateInfo`'s default and the value the pin's stock
/// region carries. The offer packet below carries it too, so a stamp that
/// echoed the packet instead of reading the frame would carry this and not
/// [`LIVE_ESTATE`].
const ESTATE: u32 = 1;
/// The parent the frame answers, deliberately **not** the default
/// [`Friendships::new`] takes at the region's start. 97 (`GridInstantMessage.cs`)
/// stamps the estate parent per message, so the three delivered messages carry
/// this and a stamp that fell back to the startup constant answers [`ESTATE`]
/// instead. `src/friends.rs`'s own test module witnesses both arms of that read
/// on the module's `stamp` directly.
const LIVE_ESTATE: u32 = 4242;
/// The offer's text, as a viewer's own UI would write it.
const OFFER_TEXT: &str = "Will you be my friend?";
/// The offer's raw `MessageBlock.Offline` byte (9143), and **3** and not 1 on
/// purpose: `offer_datagram` mirrors 9143's `!= 0` and `GridInstantMessage.cs`
/// 88-91 writes a `bool` as 1, so the delivered message carries
/// [`OFFER_OFFLINE_SENT`] and a mirror that copied the byte instead would carry
/// 3 and redden there. The real read of 9143 belongs to the circuit, whose arm
/// is `pub(super)` to `ferroan-client` and witnessed through `State::handle` by
/// `circuit_tests.rs`; this case cannot reach it and does not claim to.
const OFFER_OFFLINE: u8 = 3;
/// The `Offline` byte the delivered message carries: what 88-91's `bool` writes
/// and what [`OFFER_OFFLINE`] becomes on the way.
const OFFER_OFFLINE_SENT: u8 = 1;
/// The offer's `MessageBlock.Position` (9144). Three values exactly
/// representable in `f32`, so the comparison is between the same numbers and
/// not between two roundings of them.
const OFFER_POSITION: [f32; 3] = [128.5, 96.25, 20.0];
/// The offer's `MessageBlock.BinaryBucket` (9145).
const OFFER_BUCKET: [u8; 5] = [1, 2, 3, 254, 255];
/// `account.FirstName + " " + account.LastName` (731), the name the **offer**
/// alone carries: 703 rewrites the packet's own `FromAgentName` with
/// `GetFriendshipRequesterName(agentID)` (728-732), and that reach is the only
/// account read on any of the three doors. [`Accounts`] seeds the store with the
/// two halves of this literal and splits it to do so, because 731 concatenates
/// them and a case holding `"Olive"` and `"Smith"` beside the joined string it
/// asserts could let the three drift.
///
/// **Neither half is a name any other door puts on a message.** The accept and
/// the decline carry [`OFFERER_LOGIN_NAME`] instead — `LLClientView.Name` (451),
/// read off the `IClientAPI` the packet arrived on — and the two names are
/// different strings on purpose, so a door that reads the account where the pin
/// reads the client is caught rather than answered with the same name twice.
const ACCOUNT_NAME: &str = "Olive Smith";
/// The last name every viewer [`seat`] logs in carries, and the one half of
/// [`OFFERER_LOGIN_NAME`] that is not the first name.
const VIEWER_LAST: &str = "Viewer";
/// The two halves [`seat`] logs the offerer in with — the same two every
/// `cache_friends(OFFERER, ..)` call below stores — and the join of them, which
/// is `FirstName + " " + LastName`, i.e. `LLClientView.Name` (`LLClientView.cs`
/// 451) and what `AddFriendship` (755) and `OnDenyFriendRequest` (786) pass.
///
/// The join is written out and not derived, so that a reader sees the string a
/// delivered message is compared with. Drift between the three reddens rather
/// than passing quietly: the halves are what the module stores, so a first name
/// that moved here and not there delivers a name no assertion expects.
const OFFERER_FIRST: &str = "Oliver";
const OFFERER_LAST: &str = VIEWER_LAST;
const OFFERER_LOGIN_NAME: &str = "Oliver Viewer";
/// An account URI nothing listens on. The connect is refused at once, which is
/// the pin's null account at 731 and so [`NAME_UNKNOWN`]'s witness; the
/// alternative — a service that answers with no `result` map — is the same
/// branch reached a different way and this is the way the finding names.
const NO_ACCOUNT_SERVICE: &str = "http://127.0.0.1:1/";

/// A running region with nothing in it but the two settings the messages carry.
async fn region() -> Arc<TerrainFrame> {
    let frame = Arc::new(TerrainFrame::with_objects(None, Arc::new(vec![]), None).unwrap());
    frame
        .set_region_info_model(RegionInfoModel {
            sim_name: "Q914 Region".to_owned(),
            estate: EstateInfo {
                parent_estate_id: LIVE_ESTATE,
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

/// Attach `agent` to `feed`, log them in **and land them**, the way a viewer's
/// login leaves them: a presence the frame's `seated` answers for, an open
/// circuit whose feed the test reads, and the child flag cleared by the arrival
/// below. `first` is the first half of the look's name and `Viewer` the last, so
/// the join of the two is what `LLClientView.Name` (451) shows for this viewer
/// and what the accept and the decline put on their message; the offer carries
/// [`ACCOUNT_NAME`] instead, which is the account service's and nothing to do
/// with either half.
async fn seat(frame: &Arc<TerrainFrame>, agent: Uuid, feed: &Arc<ViewerFeed>, first: &str) {
    frame
        .attach(
            agent,
            ViewerLink {
                feed: Arc::clone(feed),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                circuit_open: Arc::new(AtomicBool::new(true)),
                look: Arc::new(AvatarLook {
                    first_name: first.to_owned(),
                    last_name: VIEWER_LAST.to_owned(),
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
    frame
        .post_login(agent, seated_pose(), Uuid::nil())
        .unwrap()
        .wait()
        .await
        .unwrap();
    // The arrival, which is what makes this a viewer and not a login hold.
    // `Request::Pose` writes the pin's constructor flag — `ScenePresence` sets
    // `IsChildAgent = true` at 1185 — and nothing clears it until
    // `MakeRootAgent` (1484), which every real login reaches through
    // `Circuit::login_position`'s `SceneCall::Arrive` (`circuit.rs` 7862) and
    // which lands here as `arrive_at_rest`. `LocateClientObject` (581) tests
    // exactly that flag, so a seat that stops at the pose is a child to every
    // door below and `a_friend_who_is_only_a_child_is_counted_and_hears_nothing`
    // is the case that says so on purpose.
    frame
        .arrive(agent, seated_pose(), [1.0, 0.0, 0.0])
        .unwrap()
        .wait()
        .await
        .unwrap();
}

/// The pose a login posts and a view child is re-seated at: one place for the
/// two, so a case that turns a root into a child moves the flag and not the
/// body. `draw_distance` is the frame's own 255 default and the rotation the
/// identity quaternion.
fn seated_pose() -> Presence {
    Presence {
        position: [96.0, 96.0, 20.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        velocity: [0.0, 0.0, 0.0],
        control_flags: 0,
        draw_distance: 255.0,
    }
}

/// The task serving the friends listener, which a case stops through
/// [`Serving::stop`] and which this stops on the way out too.
///
/// `Drop` cannot await, so it aborts and leaves the task to finish cancelling.
/// [`Serving::stop`] is the path a case that reaches its end takes, and it
/// aborts **and** joins, so nothing is still serving the store while the temp
/// directory removes it. A case that failed an assertion before its `stop` gets
/// the abort alone — still before the directory goes, which is the ordering that
/// left the store file behind.
///
/// The handle sits in an `Option` because `JoinHandle`'s future takes it by
/// value and a type with a `Drop` cannot be moved out of: [`Serving::stop`] takes
/// the handle out and joins it, and `Drop` then finds an empty slot.
struct Serving(Option<tokio::task::JoinHandle<()>>);

impl Serving {
    /// Aborts the listener and joins it.
    async fn stop(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.abort();
            let _ = handle.await;
        }
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        if let Some(handle) = &self.0 {
            handle.abort();
        }
    }
}

/// The pin's friends service on a loopback port, over the same SQLite schema its
/// own test opens, and the pool a case reads the table back through.
///
/// `serving` is the first field so that it is also the first thing dropped: the
/// listener stops before [`ferroan_testkit::TempDir`] takes the store with it.
struct Service {
    serving: Serving,
    uri: String,
    http: FriendsHttp,
    pool: Pool,
    dir: ferroan_testkit::TempDir,
}

impl Service {
    async fn start() -> Self {
        let dir = ferroan_testkit::TempDir::new("q914-friends");
        let path = dir.path().join("FriendsStore.db");
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/db/sqlite/FriendsStore.db");
        std::fs::copy(&source, &path).unwrap();
        let connection = format!("Data Source={};Version=3;", path.display());
        let mut config = Config::default();
        config.set(
            "FriendsService",
            "LocalServiceModule",
            "OpenSim.Services.FriendsService.dll:FriendsService",
        );
        config.set(
            "FriendsService",
            "StorageProvider",
            "OpenSim.Data.SQLite.dll",
        );
        config.set("FriendsService", "ConnectionString", &connection);
        config.set("FriendsService", "Realm", "Friends");
        let http = FriendsHttp::open(&config).await.unwrap();
        let pool = Pool::connect(Backend::Sqlite, &connection).await.unwrap();
        let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let router = http.clone().into_router();
        let serving = tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        Self {
            serving: Serving(Some(serving)),
            uri: format!("http://{addr}"),
            http,
            pool,
            dir,
        }
    }

    /// The rows the table holds, in the order the pin's own join answers them.
    async fn rows(&self) -> Vec<(String, String, String, String)> {
        let rows = sqlx::query(
            "select PrincipalID, Friend, Flags, Offered from Friends order by PrincipalID, Friend",
        )
        .fetch_all(self.pool.sqlite().expect("a SQLite pool"))
        .await
        .unwrap();
        rows.into_iter()
            .map(|row| {
                (
                    row.get::<String, _>(0),
                    row.get::<String, _>(1),
                    row.get::<String, _>(2),
                    row.get::<String, _>(3),
                )
            })
            .collect()
    }

    async fn stop(mut self) {
        // The listener first, so the store behind it is not being served while
        // the pool closes and the temp directory is removed.
        self.serving.stop().await;
        self.pool.close().await;
        self.http.closer().close().await;
        self.dir.assert_removed();
    }
}

/// What an endpoint that will not help does to a call: **refuses** it, answering
/// the pin's own failure document, or **fails** it, answering nothing at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unhelpful {
    Refuses,
    Fails,
}

/// A friends endpoint on a loopback port that records the method of every call
/// it took and then does not help.
///
/// [`Unhelpful::Refuses`] answers every call with
/// [`FAILURE_XML`](ferroan_services::friends::FAILURE_XML), the document the
/// pin's own service answers when a store or a delete did not happen
/// (`Util.DocToBytes` of `FailureResult()`), with a 200 in front of it: a
/// service that refuses is reachable and says no. [`Unhelpful::Fails`] answers
/// every call with a 500 and an empty body, which is what a service that is not
/// answering produces and what `SynchronousRestFormsRequester` throws on; the
/// connector's catch at 167-175 and 222-230 logs it and answers `false`, and
/// 149-152 does the same for a read.
///
/// Neither is a real store, and that is the point. A case built on [`Service`]
/// cannot ask what a region does when the store says no, because [`Service`]
/// says yes. The refusal is the review's third finding one step removed from
/// its cause: a service that requires credentials refuses the writes a
/// connector sends without them (`FriendsServicesConnector.cs` 80 initialises
/// `m_Auth` and 113, 169 and 224 pass it), and the credentials themselves are
/// Q952. The failure is the same finding one step earlier, where the call never
/// produced a reply to refuse.
///
/// `methods` is what makes a refusal a refusal and not a door that never tried:
/// a case reads back the methods the endpoint saw, so "the store was refused"
/// is a recorded call and not an inference from an empty table.
struct DeadEnd {
    /// First field, for the reason [`Service`] gives.
    serving: Serving,
    uri: String,
    methods: Arc<std::sync::Mutex<Vec<String>>>,
}

impl DeadEnd {
    async fn start(shape: Unhelpful) -> Self {
        let methods = Arc::new(std::sync::Mutex::new(Vec::new()));
        let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let recorded = Arc::clone(&methods);
        let router = axum::Router::new().route(
            "/friends",
            axum::routing::post(move |body: String| {
                let recorded = Arc::clone(&recorded);
                async move {
                    let fields = ferroan_http::parse_query_string(&body)
                        .unwrap_or_else(|error| panic!("the form did not parse: {error}"));
                    let method = match fields.get("METHOD") {
                        Some(ferroan_http::Field::Str(method)) => method.clone(),
                        _ => String::new(),
                    };
                    recorded
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .push(method);
                    match shape {
                        Unhelpful::Refuses => (
                            axum::http::StatusCode::OK,
                            ferroan_services::friends::FAILURE_XML.to_vec(),
                        ),
                        Unhelpful::Fails => {
                            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
                        }
                    }
                }
            }),
        );
        let serving = tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        Self {
            serving: Serving(Some(serving)),
            uri: format!("http://{addr}"),
            methods,
        }
    }

    fn uri(&self) -> &str {
        &self.uri
    }

    /// The methods the endpoint saw, in the order it saw them.
    fn methods(&self) -> Vec<String> {
        self.methods
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    async fn stop(mut self) {
        self.serving.stop().await;
    }
}

/// The account service the **offer** asks for its name, on a loopback port and
/// over the pin's own schema, in the same shape [`Service`] gives the friends
/// table.
///
/// `GetFriendshipRequesterName` (728-732) reads
/// `UserAccountService.GetUserAccount`, and it is the only account read on the
/// three-door path: `AddFriendship` (755) and `OnDenyFriendRequest` (786) pass
/// `client.Name` (`LLClientView.cs` 451), which is the login name and never
/// reaches this service. So the name on an offered message is a fact about the
/// account service and about nothing else on the path, and [`Accounts`] is what
/// makes it checkable: seeded with the two halves of [`ACCOUNT_NAME`], served
/// for real, and answered with a name no other part of a case carries — which is
/// what lets `the_null_account_names_the_offer_and_the_login_names_the_accept` hold
/// the two doors apart on one unreachable service.
///
/// `serving` is the first field for the reason [`Service`] gives, and the pool
/// closes through [`AccountHttp::closer`] because the service moved into the
/// router and `AccountStore::closer` is not public.
struct Accounts {
    serving: Serving,
    uri: String,
    closer: ferroan_db::PoolCloser,
    dir: ferroan_testkit::TempDir,
}

impl Accounts {
    /// The service, holding the one account the offerer is.
    async fn start() -> Self {
        let dir = ferroan_testkit::TempDir::new("q914-accounts");
        let path = dir.path().join("UserAccount.db");
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/db/sqlite/UserAccount.db");
        std::fs::copy(&source, &path).unwrap();
        let connection = format!("Data Source={};Version=3;", path.display());
        let pool = Pool::connect(Backend::Sqlite, &connection).await.unwrap();
        let store = AccountStore::new(pool, "UserAccounts").unwrap();
        let service = AccountService::open(store, Arc::new(SystemClock), AccountPlugins::none())
            .await
            .unwrap();
        // Seeded through the service and not through SQL, so the row is the one
        // `store_user` writes and the one the pin's own `SQLiteUserAccountData`
        // would have written. The two cells are the halves of the one literal
        // every witness asserts on, split here so that they cannot drift from it.
        let (first, last) = ACCOUNT_NAME
            .split_once(' ')
            .expect("the seeded account's name is two words");
        service
            .store_user(&Account {
                first_name: first.to_owned(),
                last_name: last.to_owned(),
                email: "olive@example.test".to_owned(),
                principal_id: OFFERER,
                scope_id: Uuid::nil(),
                user_level: 0,
                user_flags: 0,
                user_title: None,
                user_country: None,
                local_to_grid: true,
                service_urls: Vec::new(),
                created: 1_700_000_000,
                display_name: None,
                name_changed: 0,
            })
            .await
            .unwrap();
        // Neither write door is opened: a case reaches this service only to read
        // an account, and a region that could be told to write one through the
        // friends path would be a second thing under test.
        let http = AccountHttp::new(service, false, false, true);
        let closer = http.closer();
        let router = http.into_router();
        let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let serving = tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        Self {
            serving: Serving(Some(serving)),
            uri: format!("http://{addr}"),
            closer,
            dir,
        }
    }

    async fn stop(mut self) {
        self.serving.stop().await;
        self.closer.close().await;
        self.dir.assert_removed();
    }
}

/// A text field off a delivered message, read the way the pin reads one: the
/// circuit's encoder NUL-pads the two fixed-width name and message cells and
/// `Util.FieldToString` / `Utils.BytesToString` (9132-9133) drop the padding,
/// so a trailing NUL is not part of the comparison.
fn field_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_end_matches('\0')
        .to_owned()
}

/// A friends connector over `service` and an account reach over `accounts_uri`,
/// and the module built from the two.
///
/// The three keys [`FriendsClient::from_config`] requires are here in full: the
/// `[Modules]` section that reaches `InitModule` (`FriendsModule.cs` 152-166),
/// the connector `[Friends]` names and that `LoadPlugin` resolves to the class
/// Ferroan ships (186-224, `ServerUtils.cs`), and the section the connector
/// itself reads (62-81). A config missing any of the last two is a region that
/// does not start, which `src/friends.rs`'s own gate test witnesses shape by
/// shape.
///
/// `accounts_uri` is a parameter and not a field of [`Service`] because the one
/// case that wants the account service **unreachable** still wants a real
/// friends service: [`NO_ACCOUNT_SERVICE`] against [`Service::start`] is the
/// shape [`NAME_UNKNOWN`]'s witness needs, and the pin has no configuration in
/// which one service is up and the other is not answered.
fn module(service: &Service, accounts_uri: &str) -> Arc<Friendships> {
    module_over(&service.uri, accounts_uri)
}

/// The same module over **any** friends URI. [`DeadEnd`] needs it because the two
/// endpoints its cases drive are not a [`Service`], and the three keys are the
/// ones [`FriendsClient::from_config`] requires wherever they point: the module
/// gate at 152-166, the connector `LoadPlugin` resolves at 186-224 and the
/// section the connector reads at 62-81. A URI that answers nothing still opens
/// the connector, because `Initialise` checks the section is there and the URI
/// is not empty (74-78) and never reaches the service.
fn module_over(uri: &str, accounts_uri: &str) -> Arc<Friendships> {
    let mut config = Config::default();
    config.set("Modules", "FriendsModule", "FriendsModule");
    config.set(
        "Friends",
        "Connector",
        "OpenSim.Services.Connectors.dll:FriendsServicesConnector",
    );
    config.set("FriendsService", "FriendsServerURI", uri);
    let client = FriendsClient::from_config(&config).unwrap();
    assert!(
        client.registered(),
        "the connector opened from the test's three keys"
    );
    Arc::new(Friendships::new(
        client,
        Arc::new(std::sync::Mutex::new(FriendsCache::default())),
        ferroan_region::grid::LaneAccountNames::new(accounts_uri),
        REGION,
    ))
}

/// The reply a door's `SceneAnswer` carries.
///
/// One wait and two `expect`s for four extractors, because every door answers on
/// a spawned future and each case wants a different variant out of it. The
/// thirty seconds is Q914's and is generous by a wide margin: what it waits for
/// is a frame post and an HTTP call to a listener on `127.0.0.1`.
async fn reply(answer: SceneAnswer) -> SceneReply {
    let reply = answer.reply();
    tokio::time::timeout(Duration::from_secs(30), reply)
        .await
        .expect("the region answered")
        .expect("the reply resolved")
}

/// The (322) the caller's circuit is answered with, or a panic naming the answer.
async fn notices(answer: SceneAnswer) -> (Vec<Uuid>, Vec<Uuid>) {
    match reply(answer).await {
        SceneReply::PresenceNotifications(notices) => (notices.online, notices.offline),
        other => panic!("the answer was {other:?}, not a pair of notification lists"),
    }
}

/// The friend a termination's answer names, or a panic naming the answer.
///
/// Q914's three doors answer a presence list, because all three of their sends
/// go out through the frame or through `apply_generic_answer`; Q972's two write a
/// packet the caller's own circuit builds, and `LLClientView.SendTerminateFriend`
/// (4167-4174) takes nothing but a uuid, so the reply carries that uuid and the
/// requester is not in it — the circuit reads `AgentData.AgentID` off its own
/// `expect` at 4170.
async fn terminated(answer: SceneAnswer) -> Uuid {
    match reply(answer).await {
        SceneReply::TerminateFriend(friend) => friend,
        other => panic!("the answer was {other:?}, not a termination"),
    }
}

/// The pair a rights grant's answer names — the friend and the rights the region
/// stored — or a panic naming the answer. `SendChangeUserRights` (13438-13452)
/// takes both, and again the requester is not among them: 13442 stamps
/// `AgentData.AgentID` from the circuit's own `expect`.
async fn granted(answer: SceneAnswer) -> (Uuid, i32) {
    match reply(answer).await {
        SceneReply::ChangeUserRights { friend, rights } => (friend, rights),
        other => panic!("the answer was {other:?}, not a rights change"),
    }
}

/// An answer that carries **nothing**, which is the module's gate and not a
/// delivery. [`SceneReply::Missing`] is what the two circuit extractors answer
/// when the region's `Option` is `None`, and on the grant that `None` is
/// `NoService`, `NoList` or `NoFriend` — the pin's three returns before 919 —
/// while on the termination it is `NoService` alone, 812 being unconditional
/// once the gate has been passed.
async fn missing(answer: SceneAnswer) {
    match reply(answer).await {
        SceneReply::Missing => {}
        other => panic!("the answer was {other:?}, not the module's gate"),
    }
}

/// The first instant-message packet off `feed` before `deadline`, or `None`.
/// Every other packet the frame sent is taken and dropped, as the arrival seeds
/// the feed too.
async fn message(feed: &ViewerFeed, deadline: Instant) -> Option<ImprovedInstantMessage> {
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

/// Every packet off `feed` that `pick` recognises, in the order the frame wrote
/// them. The packets `pick` refused are dropped, as [`message`] drops them; the
/// ones it accepted are all kept.
///
/// [`message`] is Q914's and names one variant in its body. Q972's four packets
/// are read by several cases and one door writes **two** at once, so the variant
/// goes in as a closure and a list comes back. `LocalGrantRights` (1028-1054)
/// pushes the notice at 1038 or 1040 and the (321) at 1044 into one
/// `TerrainFrame::send_viewer_packets` batch, and a reader that took one packet
/// and dropped the rest would be relying on the frame delivering them in two
/// ticks.
///
/// A negative case gets a real wait: with nothing found the loop runs the whole
/// `deadline`, so an emptiness assertion below is worth the time the caller says
/// it costs. Once something **has** been found the loop still drains for half a
/// second and then stops, so a positive case does not pay the full deadline for
/// a batch it already holds.
async fn packets_on<T>(
    feed: &ViewerFeed,
    deadline: Instant,
    pick: impl Fn(AvatarPacket) -> Option<T>,
) -> Vec<T> {
    let mut found = Vec::new();
    let mut settle: Option<Instant> = None;
    while Instant::now() < deadline {
        for packet in feed.take_avatar_packets(64) {
            if let Some(taken) = pick(packet) {
                found.push(taken);
            }
        }
        match settle {
            Some(until) if Instant::now() >= until => break,
            None if !found.is_empty() => settle = Some(Instant::now() + Duration::from_millis(500)),
            _ => {}
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    found
}

/// What Q972's rights door writes to the friend, in the order 1028-1054 writes it:
/// the notice at 1038 or 1040, then the (321) at 1044.
///
/// One type for all three, so that one read of the feed names whichever arrived
/// and names them in the order they arrived. 1035-1041 runs before 1043-1044 and
/// both are pushed into the same `TerrainFrame::send_viewer_packets` batch, so a
/// case that read one variant per call would have its first call dropping the
/// second. A case that wants to know the friend heard nothing asserts on an empty
/// list of these and not on three.
#[derive(Debug)]
enum RightsPacket {
    /// `LLClientView.SendAgentOnline` (3446-3462), at 1038.
    Online(OnlineNotification),
    /// `LLClientView.SendAgentOffline` (3464-3478), at 1040.
    Offline(OfflineNotification),
    /// `LLClientView.SendChangeUserRights` (13438-13452), at 1044.
    Change(ChangeUserRights),
}

fn rights_packet(packet: AvatarPacket) -> Option<RightsPacket> {
    match packet {
        AvatarPacket::OnlineNotification(notice) => Some(RightsPacket::Online(notice)),
        AvatarPacket::OfflineNotification(notice) => Some(RightsPacket::Offline(notice)),
        AvatarPacket::ChangeUserRights(packet) => Some(RightsPacket::Change(packet)),
        _ => None,
    }
}

/// Drops what the **seats** put on `feeds`, so that an emptiness assertion below
/// is a claim about a door and not about a login.
///
/// A seat is not silent at the pin either. `CompleteMovement` runs
/// `SyncViewerState`, `SendLayerData` and `SendInitialAvatarDataToAllAgents`
/// after `MakeRootAgent` (`ScenePresence.cs` 1484) clears `IsChildAgent`, and
/// the frame's `announce` at the end of `Request::Arrive` puts the new avatar on
/// every other seated viewer's feed — so the second `seat` seeds the first. A
/// re-seat as a view child sends `SendInitialData` too, as `Request::ViewChild`'s
/// own doc says. [`message`] already drops everything that is not an instant
/// message for the same reason; the emptiness assertions cannot, because for them
/// an empty feed *is* the finding, and the review's FIX 1 is precisely a case
/// where the finding is that nothing arrived.
fn drop_seeding(feeds: &[&ViewerFeed]) {
    for feed in feeds {
        feed.take_avatar_packets(usize::MAX);
    }
}

/// A 297 datagram carrying `friend` in its transaction field, read back through
/// the same three calls the circuit's arm makes.
///
/// `HandlerAcceptFriendship` (`LLClientView.cs` 9151-9167) reads
/// `TransactionBlock.TransactionID` at 9159 and nothing else on the friendship
/// path, and the delegate that carries it is declared
/// `FriendActionDelegate(IClientAPI, UUID transactionID, List<UUID>)`
/// (`IClientAPI.cs` 304-305) while the module's parameter is named `friendID`
/// (`FriendsModule.cs` 734). The test builds the packet the way the viewer does
/// — the friend's key in the transaction field — and reads it back the way the
/// region does.
fn accept_datagram(friend: Uuid) -> Uuid {
    let packet = AcceptFriendship {
        agent_data: accept_friendship::AgentData {
            agent_id: OFFERER,
            session_id: Uuid::nil(),
        },
        transaction_block: accept_friendship::TransactionBlock {
            transaction_id: friend,
        },
        folder_data: Vec::new(),
        omitted_trailing_blocks: 0,
    };
    let mut out = Vec::new();
    ferroan_protocol::build_packet(&packet, 1, true, false, &[], &mut out).unwrap();
    let incoming = parse_packet(&out).unwrap();
    assert_eq!(incoming.id, AcceptFriendship::ID, "the packet is a 297");
    let decoded = incoming.decode::<AcceptFriendship>().unwrap();
    decoded.transaction_block.transaction_id
}

/// A 298 datagram, read back as `HandlerDeclineFriendship` (9169-9173) reads it.
fn decline_datagram(friend: Uuid) -> Uuid {
    let packet = DeclineFriendship {
        agent_data: decline_friendship::AgentData {
            agent_id: OFFERER,
            session_id: Uuid::nil(),
        },
        transaction_block: decline_friendship::TransactionBlock {
            transaction_id: friend,
        },
    };
    let mut out = Vec::new();
    ferroan_protocol::build_packet(&packet, 1, true, false, &[], &mut out).unwrap();
    let incoming = parse_packet(&out).unwrap();
    assert_eq!(incoming.id, DeclineFriendship::ID, "the packet is a 298");
    let decoded = incoming.decode::<DeclineFriendship>().unwrap();
    decoded.transaction_block.transaction_id
}

/// A 300 datagram carrying `friend` in its `ExBlock`, read back as
/// `HandlerTerminateFriendship` (`LLClientView.cs` 9175-9181) reads it.
///
/// 9178 reads `ExBlock.OtherID` and nothing else. `AgentData` carries both ids and
/// the template gives 300 an `ID_CHECK { agent: 0, session: 16 }`, so both were
/// matched against this circuit before the handler ran and the handler reads
/// neither of them; the datagram is built with `OFFERER` in `AgentData` and a nil
/// session because that is what a viewer's own packet carries, and what the region
/// writes back into those two fields is a finding of the cases below and not of
/// this builder.
fn terminate_datagram(friend: Uuid) -> Uuid {
    let packet = TerminateFriendship {
        agent_data: terminate_friendship::AgentData {
            agent_id: OFFERER,
            session_id: Uuid::nil(),
        },
        ex_block: terminate_friendship::ExBlock { other_id: friend },
    };
    let mut out = Vec::new();
    ferroan_protocol::build_packet(&packet, 1, true, false, &[], &mut out).unwrap();
    let incoming = parse_packet(&out).unwrap();
    assert_eq!(incoming.id, TerminateFriendship::ID, "the packet is a 300");
    let decoded = incoming.decode::<TerminateFriendship>().unwrap();
    decoded.ex_block.other_id
}

/// A 320 datagram carrying `friend` and `rights`, read back as
/// `HandleGrantUserRights` (`LLClientView.cs` 12427-12433) reads it: the first
/// `Rights` block's `AgentRelated` and `RelatedRights`, and no other block however
/// many the packet carries.
///
/// The pair comes back and not the uuid alone because this door has two fields and
/// a case that reads one off a datagram wants both the read the arm makes and the
/// value that goes into the store. A **zero-block** 320 is not built here: the pin
/// indexes `Rights[0]` with no length check and the action throws inside the job
/// engine, `JobEngine.ProcessRequests` (244-252) catches it and nothing is sent,
/// and `the_two_termination_and_rights_packets_post_what_the_arms_declare` in
/// `crates/ferroan-client/src/circuit_tests.rs` is the case that witnesses that
/// nothing.
fn rights_datagram(friend: Uuid, rights: i32) -> (Uuid, i32) {
    let packet = GrantUserRights {
        agent_data: grant_user_rights::AgentData {
            agent_id: OFFERER,
            session_id: Uuid::nil(),
        },
        rights: vec![grant_user_rights::Rights {
            agent_related: friend,
            related_rights: rights,
        }],
        omitted_trailing_blocks: 0,
    };
    let mut out = Vec::new();
    ferroan_protocol::build_packet(&packet, 1, true, false, &[], &mut out).unwrap();
    let incoming = parse_packet(&out).unwrap();
    assert_eq!(incoming.id, GrantUserRights::ID, "the packet is a 320");
    let decoded = incoming.decode::<GrantUserRights>().unwrap();
    let block = decoded
        .rights
        .first()
        .expect("the one block the datagram carries");
    (block.agent_related, block.related_rights)
}

/// A 254 datagram whose dialog is 38, read back as
/// `HandlerImprovedInstantMessage` (9126-9149) reads it.
///
/// The four payload cells the handler copies into the `GridInstantMessage` and
/// `ForwardFriendshipOffer` does not rewrite — `FromGroup` (9140), `Offline`
/// (9143), `Position` (9144) and `BinaryBucket` (9145) — each carry a value
/// their default is not, so a delivered message holding one is evidence that
/// `offer_message` rebuilt the message around them and not that it dropped
/// them. `Offline` is [`OFFER_OFFLINE`], 3, for the extra reason named at that
/// constant.
fn offer_datagram(to: Uuid) -> OfferPacket {
    let packet = ImprovedInstantMessage {
        agent_data: improved_instant_message::AgentData {
            agent_id: OFFERER,
            session_id: Uuid::nil(),
        },
        message_block: improved_instant_message::MessageBlock {
            from_group: true,
            to_agent_id: to,
            parent_estate_id: ESTATE,
            region_id: REGION,
            position: ferroan_types::Vec3::from(OFFER_POSITION),
            offline: OFFER_OFFLINE,
            dialog: DIALOG_FRIENDSHIP_OFFERED,
            id: Uuid::nil(),
            timestamp: 0,
            from_agent_name: OFFERER_LOGIN_NAME.as_bytes().to_vec(),
            message: OFFER_TEXT.as_bytes().to_vec(),
            binary_bucket: OFFER_BUCKET.to_vec(),
        },
        estate_block: Default::default(),
        omitted_trailing_blocks: 0,
    };
    let mut out = Vec::new();
    ferroan_protocol::build_packet(&packet, 1, true, false, &[], &mut out).unwrap();
    let incoming = parse_packet(&out).unwrap();
    assert_eq!(
        incoming.id,
        ImprovedInstantMessage::ID,
        "the packet is a 254"
    );
    let decoded = incoming.decode::<ImprovedInstantMessage>().unwrap();
    let block = &decoded.message_block;
    assert_eq!(
        block.dialog, DIALOG_FRIENDSHIP_OFFERED,
        "the dialog the arm tests for"
    );
    OfferPacket {
        from_agent: decoded.agent_data.agent_id,
        to_agent: block.to_agent_id,
        // `Utils.BytesToString` (9133), which keeps an embedded NUL and drops
        // one trailing one; the bytes built above carry neither.
        message: String::from_utf8_lossy(&block.message).into_owned(),
        from_group: block.from_group,
        offline: u8::from(block.offline != 0),
        position: block.position.to_array(),
        bucket: block.binary_bucket.clone(),
    }
}

/// **The accept, end to end.** A 297 stores both directions with `CanSeeOnline`,
/// messages its `friendID` with dialog 39 — 751's "Notify the friend", and the
/// viewer who raised the offer, not the one answering it — and answers the caller
/// with a (322) naming that same `friendID` (757). The caller is the viewer
/// answering: 736's log reads "{client.AgentId} accepted friendship from
/// {friendID}", so the packet comes off the acceptor's circuit. On this case that
/// caller is `OFFERER` and `friendID` is `FRIEND`, per the note on the two
/// constants; nothing below reads the two as the ends of one offer.
#[tokio::test]
async fn the_accept_stores_both_directions_and_reaches_both_viewers() {
    let service = Service::start().await;
    let accounts = Accounts::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    let module = module(&service, &accounts.uri);
    // `OnNewClient` (352-373) caches the list before any door can read it, and
    // the cache is what the offer's duplicate test reads.
    assert!(
        module
            .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
            .await
    );
    assert!(module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await);

    let friend = accept_datagram(FRIEND);
    assert_eq!(friend, FRIEND, "the field the arm reads is the friend");
    let (online, offline) = notices(friendship_accept(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        friend,
    ))
    .await;
    assert_eq!(
        online,
        vec![FRIEND],
        "757's SendAgentOnline names the friend and nothing else"
    );
    assert!(offline.is_empty(), "no 323 on this door");

    // The message the friend hears: `LocalFriendshipApproved` (973-994), whose
    // eighth constructor argument is the *sender's own* uuid as text (980).
    let sent = message(&friend_feed, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the friend heard the accept");
    assert_eq!(sent.agent_data.agent_id, OFFERER, "from the acceptor");
    assert_eq!(sent.message_block.to_agent_id, FRIEND);
    assert_eq!(
        sent.message_block.dialog, DIALOG_FRIENDSHIP_ACCEPTED,
        "39, measured on the deployed enumeration"
    );
    assert_eq!(
        field_text(&sent.message_block.message),
        OFFERER.to_string(),
        "980 passes userID.ToString() as the message"
    );
    // 755 passes `client.Name` (451), the acceptor's own login name, and the
    // account service above is **up and would answer** [`ACCOUNT_NAME`] — so this
    // comparison is the one that separates the two reads. A door that went to the
    // account here, which is what this port did before FIX 2, delivers `Olive
    // Smith` and reddens.
    assert_eq!(
        field_text(&sent.message_block.from_agent_name),
        OFFERER_LOGIN_NAME,
        "755's client.Name, the seated viewer's login name and not the account's"
    );
    assert_eq!(
        sent.message_block.region_id, REGION,
        "GridInstantMessage.cs 98 stamps the region"
    );
    assert_eq!(
        sent.message_block.parent_estate_id, LIVE_ESTATE,
        "97 stamps the estate parent, and the frame answers it per message"
    );

    // Nothing on the caller's own feed: 757's packet goes out on the caller's
    // circuit and not through the frame, and the frame holds nothing for it.
    assert!(
        offerer_feed.take_avatar_packets(64).is_empty(),
        "the acceptor hears nothing on the frame's feed"
    );

    // What is stored: both directions, each with CanSeeOnline (1).
    let rows = service.rows().await;
    assert_eq!(
        rows,
        vec![
            (
                OFFERER.to_string(),
                FRIEND.to_string(),
                "1".to_owned(),
                "0".to_owned()
            ),
            (
                FRIEND.to_string(),
                OFFERER.to_string(),
                "1".to_owned(),
                "0".to_owned()
            ),
        ],
        "StoreFriendships (1144-1148) writes both halves"
    );

    accounts.stop().await;
    service.stop().await;
}

/// **The decline, end to end.** A 298 deletes both directions, answers the caller
/// with nothing, and messages its `friendID` with dialog 40 — 996-1010 finds that
/// viewer by id, and 777's log names that viewer as the party the friendship was
/// denied **to**, which is the one who raised the offer. On this case that
/// `friendID` is `FRIEND` and the caller is `OFFERER`, per the note on the two
/// constants.
#[tokio::test]
async fn the_decline_deletes_both_directions_and_reaches_the_offerer() {
    let service = Service::start().await;
    let accounts = Accounts::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    let module = module(&service, &accounts.uri);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;
    module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await;
    // A friendship already stored, so the decline has something to delete. The
    // accept's own message is taken off `FRIEND`'s feed here, because the
    // decline's is the one this case reads.
    let accepted = accept_datagram(FRIEND);
    let (online, _) = notices(friendship_accept(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        accepted,
    ))
    .await;
    assert_eq!(online, vec![FRIEND]);
    // 996-1010 sends to `friendID`, which on this door is the viewer whose offer
    // is being declined and is `FRIEND`, so the accept's own message is taken off
    // `friend_feed` here and the decline's is the one this case reads.
    let _ = message(&friend_feed, Instant::now() + Duration::from_millis(500)).await;
    assert_eq!(service.rows().await.len(), 2, "both directions stored");

    let friend = decline_datagram(FRIEND);
    assert_eq!(friend, FRIEND);
    let (online, offline) = notices(friendship_decline(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        friend,
    ))
    .await;
    assert!(
        online.is_empty() && offline.is_empty(),
        "the pin sends the caller nothing"
    );

    let sent = message(&friend_feed, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the viewer whose offer was declined heard it");
    assert_eq!(
        sent.agent_data.agent_id, OFFERER,
        "997 sends userID, the decliner"
    );
    assert_eq!(sent.message_block.to_agent_id, FRIEND, "998 sends friendID");
    assert_eq!(sent.message_block.dialog, DIALOG_FRIENDSHIP_DECLINED, "40");
    assert_eq!(
        field_text(&sent.message_block.message),
        OFFERER.to_string(),
        "1003 passes userID.ToString() as the message"
    );
    // 786 is 755's expression on the other door: the decliner's own `client.Name`
    // (451), which on this case is the seated caller's login name and the caller
    // is `OFFERER`. The account service is up, seeds its one account for
    // `OFFERER` and would answer [`ACCOUNT_NAME`] for it, so this too separates
    // the two reads.
    assert_eq!(
        field_text(&sent.message_block.from_agent_name),
        OFFERER_LOGIN_NAME,
        "786's client.Name, the decliner's login name and not the account's"
    );
    assert_eq!(
        sent.message_block.parent_estate_id, LIVE_ESTATE,
        "97 stamps the estate parent, and the frame answers it per message"
    );

    assert!(
        service.rows().await.is_empty(),
        "DeleteFriendship (1150-1155) removes both directions"
    );

    accounts.stop().await;
    service.stop().await;
}

/// **The offer, end to end.** A 254 whose dialog is 38 stores the backwards half
/// with no rights and messages the friend, and the caller's circuit is answered
/// with nothing.
#[tokio::test]
async fn the_offer_stores_the_backwards_half_and_reaches_the_friend() {
    let service = Service::start().await;
    let accounts = Accounts::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    let module = module(&service, &accounts.uri);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;
    module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await;

    let packet = offer_datagram(FRIEND);
    assert_eq!(packet.from_agent, OFFERER, "9136 reads AgentData.AgentID");
    assert_eq!(packet.to_agent, FRIEND, "9138 reads MessageBlock.ToAgentID");
    // The four payload cells 9140-9145 copy are witnessed below on the
    // **delivered** block and against the constants, not against `packet`:
    // `offer_datagram` builds this `Packet` in the test, so an assertion on it
    // would re-read the test's own line and the circuit that really does 9140-9145
    // is `circuit_tests.rs`'s, which drives `State::handle`.
    let answer = friendship_offer(module.clone(), Arc::clone(&frame), packet);
    let reply = tokio::time::timeout(Duration::from_secs(30), answer.reply())
        .await
        .expect("the region answered")
        .expect("the reply resolved");
    assert!(
        matches!(reply, SceneReply::Applied),
        "OnInstantMessage returns void and the caller's circuit writes nothing: {reply:?}"
    );

    let sent = message(&friend_feed, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the friend heard the offer");
    assert_eq!(sent.agent_data.agent_id, OFFERER);
    assert_eq!(sent.message_block.dialog, DIALOG_FRIENDSHIP_OFFERED, "38");
    assert_eq!(
        sent.message_block.id, OFFERER,
        "702 puts the offerer's own id in the session, the hack the pin's comment at 700-701 describes"
    );
    assert_eq!(
        sent.message_block.parent_estate_id, LIVE_ESTATE,
        "97 stamps the estate parent off the frame; the packet this case posts carries {ESTATE}"
    );
    // 702-703 rewrite two fields and the scene constructor at 74-103 stamps
    // three, so the message the friend hears is the packet's own with those five
    // replaced. These are the ones that were **not** replaced, and each is
    // compared with the constant the datagram was built from and not with
    // `packet`, so a rebuild that dropped or defaulted one reddens here.
    assert_eq!(
        field_text(&sent.message_block.message),
        OFFER_TEXT,
        "9133's BytesToString text, which 698-726 does not touch"
    );
    assert!(
        sent.message_block.from_group,
        "9140's FromGroup, which 698-726 does not touch"
    );
    assert_eq!(
        sent.message_block.offline, OFFER_OFFLINE_SENT,
        "the packet's own 1 carried through, not defaulted to 0 and not the raw {OFFER_OFFLINE}"
    );
    assert_eq!(
        sent.message_block.position.to_array(),
        OFFER_POSITION,
        "9144's Position, which 698-726 does not touch"
    );
    assert_eq!(
        sent.message_block.binary_bucket, OFFER_BUCKET,
        "9145's BinaryBucket, which 698-726 does not touch"
    );
    assert_eq!(
        field_text(&sent.message_block.from_agent_name),
        ACCOUNT_NAME,
        "703 replaces the packet's own name with the account's, and the account answers {ACCOUNT_NAME}"
    );

    // What is stored: the backwards half only, and with no rights. The store
    // answers TheirFlags from the reverse row, so the offerer now stands on the
    // friend's list marked -1 — an outstanding offer, which is what
    // SendFriendsOnlineIfNeeded (473-476) re-sends at login.
    let rows = service.rows().await;
    assert_eq!(
        rows,
        vec![(
            FRIEND.to_string(),
            OFFERER.to_string(),
            "0".to_owned(),
            "0".to_owned()
        )],
        "StoreBackwards (1139-1142) writes one half with no rights"
    );

    accounts.stop().await;
    service.stop().await;
}

/// **The two names an unreachable account leaves.** `GetFriendshipRequesterName`
/// (728-732) answers `"Unknown"` for a null `UserAccountService.GetUserAccount`,
/// and that is the account reach's whole contribution: the offer takes it, while
/// the accept (755) and the decline (786) take `client.Name` (`LLClientView.cs`
/// 451) off the circuit the packet arrived on and never ask. The account reach is
/// [`NO_ACCOUNT_SERVICE`], which is refused at once — the pin's null account by
/// the road its connector's catch takes.
///
/// So one module and one dead service carry **two different names** on two
/// messages, and the case is the review's FIX 2 in one place: before it, all
/// three doors came to one `joined_name` and the accept delivered [`NAME_UNKNOWN`]
/// off an account that had nothing to do with 755. The offer's assertion is still
/// worth its keep on its own terms — the packet this file builds carries
/// [`OFFERER_FIRST`]'s own name in `FromAgentName`, so an `Unknown` there is 731's
/// branch and not an echo.
#[tokio::test]
async fn the_null_account_names_the_offer_and_the_login_names_the_accept() {
    let service = Service::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    let module = module(&service, NO_ACCOUNT_SERVICE);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;
    module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await;

    // 694 → 703, the offer's own rewrite.
    let packet = offer_datagram(FRIEND);
    assert_eq!(
        module.offer(&frame, &packet).await,
        Outcome::DeliveredLocally,
        "the friend holds a presence, so 961-963's gate is open"
    );
    let offered = message(&friend_feed, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the friend heard the offer");
    assert_eq!(
        field_text(&offered.message_block.from_agent_name),
        NAME_UNKNOWN,
        "731's null-account branch, and not the packet's own {OFFERER_LOGIN_NAME}"
    );

    // 755, the accept's. The offer left the backwards half stored, so this is a
    // second delivery to the same feed and not a repeat of the first.
    let accepted = accept_datagram(FRIEND);
    let (online, _) = notices(friendship_accept(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        accepted,
    ))
    .await;
    assert_eq!(online, vec![FRIEND]);
    let approved = message(&friend_feed, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the friend heard the accept");
    assert_eq!(
        approved.message_block.dialog, DIALOG_FRIENDSHIP_ACCEPTED,
        "the second message is the accept's, so the first assertion above was about the offer's"
    );
    // 755, which never asks: the same dead account that answered `Unknown` above
    // is not on this road at all, and the name is the seated viewer's login name.
    assert_eq!(
        field_text(&approved.message_block.from_agent_name),
        OFFERER_LOGIN_NAME,
        "755's client.Name, which the null account above never reaches"
    );

    service.stop().await;
}

/// **The termination, end to end.** A 300 deletes both directions (806), writes
/// the asker a (300) of its own at 812 and — the friend being here — writes the
/// friend its own at 1018, which is `LocalFriendshipTerminated` (1012-1026)
/// answering true and so 820's `return` running before the grid leg at 822-829.
///
/// The two (300)s are the same wire form and differ in one field, and the field is
/// the finding. `SendTerminateFriend` stamps `m_agentId` at 4170, so each viewer is
/// told the friendship ended **by itself** and holds the other in `ExBlock`: the
/// asker's names `OFFERER` and the friend's names `FRIEND`. This case reads the
/// friend's off the frame's feed, so `AgentData.AgentID` is `FRIEND` and
/// `ExBlock.OtherID` is `OFFERER`.
///
/// `AgentData.SessionID` is nil here and not the friend's. 4171 stamps `SessionId`,
/// which neither builder can hold: the region writes nil into the packet it frames
/// and the `avatar_payloads` arm in `crates/ferroan-client/src/circuit.rs` stamps
/// the receiving circuit's own session over it, and a region test has no circuit
/// for that arm to run in.
/// `a_friendship_packet_walks_the_dispatch_to_both_viewers_and_the_service` in
/// `src/main.rs` reads the same packet off a session a real `UseCircuitCode` seated
/// and asserts the stamp, and
/// `the_two_termination_and_rights_packets_post_what_the_arms_declare` in
/// `crates/ferroan-client/src/circuit_tests.rs` reads the asker's copy and asserts
/// the session `send_terminate_friend` put in it.
#[tokio::test]
async fn the_termination_deletes_both_directions_and_reaches_both_viewers() {
    let service = Service::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    // No account service. Neither of Q972's two doors reads a name: 807's alert is
    // unreachable at the pin and no dialog is sent on either door, so a case that
    // seeded one would be seeding a read nothing makes.
    let module = module(&service, NO_ACCOUNT_SERVICE);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;
    module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await;

    // A friendship already stored, so 806 has two rows to remove. The accept's own
    // dialog 39 is taken off `friend_feed` here, because the termination's (300) is
    // the one this case reads. Its (322) at 757 rides the answer and not the feed.
    let (online, _) = notices(friendship_accept(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        FRIEND,
    ))
    .await;
    assert_eq!(online, vec![FRIEND]);
    let _ = message(&friend_feed, Instant::now() + Duration::from_millis(500)).await;
    assert_eq!(service.rows().await.len(), 2, "both directions stored");

    let friend = terminate_datagram(FRIEND);
    assert_eq!(friend, FRIEND, "the field 9178 reads is the friend");
    let echoed = terminated(friendship_terminate(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        friend,
    ))
    .await;
    assert_eq!(
        echoed, FRIEND,
        "812's exfriendID rides the answer back, and the circuit writes it into the \
         asker's own (300) at 4172"
    );

    let sent = packets_on(
        &friend_feed,
        Instant::now() + Duration::from_secs(5),
        |packet| match packet {
            AvatarPacket::TerminateFriendship(termination) => Some(termination),
            _ => None,
        },
    )
    .await;
    assert_eq!(sent.len(), 1, "1018 wrote one (300) and nothing else");
    let termination = &sent[0];
    assert_eq!(
        termination.agent_data.agent_id, FRIEND,
        "4170's m_agentId on the **friend's** circuit: each side is told the \
         friendship ended by itself and not by the other, and 4172 holds the other"
    );
    assert_eq!(
        termination.agent_data.session_id,
        Uuid::nil(),
        "4171's SessionId, which the region cannot hold and the `avatar_payloads` \
         arm stamps over on a circuit"
    );
    assert_eq!(
        termination.ex_block.other_id, OFFERER,
        "4172's ExBlock.OtherID is the asker"
    );

    assert!(
        offerer_feed.take_avatar_packets(64).is_empty(),
        "812's packet rides the answer and not the frame, so the asker's own feed \
         carries nothing"
    );

    // What is stored, and what the two caches hold afterwards.
    assert!(
        service.rows().await.is_empty(),
        "806's DeleteFriendship (1150-1155) removes both directions"
    );
    let cached = module.cached_friends(OFFERER);
    assert!(
        cached.is_empty(),
        "810's RecacheFriends re-read the asker's list after 806 emptied it, and \
         1020's re-read the friend's: {cached:?}"
    );

    service.stop().await;
}

/// **The rights, end to end.** A 320 stores the new value in **one** direction
/// (908's `StoreRights` is 1133-1137's single `StoreFriend`, and not 742's two),
/// answers the requester a (321) at 919 under the pin's own comment at 918
/// ("Always send this back to the original client"), and — the friend being here —
/// writes the notice at 1040 and the (321) at 1044.
///
/// The rights granted are **0**, `FriendRights.None`, so 1033's XOR is 1 ^ 0 = 1,
/// 1034's bit moved, and 1037's question — whether the *new* rights carry
/// CanSeeOnline — fails: the friend is told `SendAgentOffline` (3464-3478) and not
/// `SendAgentOnline` (3446-3462). Both are one id in an array and both are reliable
/// and `Task`.
///
/// Both (321)s name the **requester** in `AgentData.AgentID`, because 13442 stamps
/// that field from the `agentID` argument and both call sites pass the requester —
/// 919 passes `requester` and 1044 passes `LocalGrantRights`' own `userID`, which
/// is the same person. The two packets are byte-identical and the two circuits
/// agree on both fields.
#[tokio::test]
async fn the_grant_stores_one_direction_and_reaches_both_viewers() {
    let service = Service::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    let module = module(&service, NO_ACCOUNT_SERVICE);
    // `OnNewClient` (352-373) caches the list before any door can read it, and 899
    // is the first thing this door does.
    assert!(
        module
            .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
            .await
    );

    // A friendship already stored, with CanSeeOnline on both halves: 742's
    // `StoreFriendships` writes 1 into each, and 915's read of `friend.MyFlags` is
    // that 1 — which is what makes 1033's XOR run 1 ^ 0 and not 0 ^ 0. 748's
    // recache re-read the offerer's list now that 742 has written to it.
    let (online, _) = notices(friendship_accept(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        FRIEND,
    ))
    .await;
    assert_eq!(online, vec![FRIEND]);
    let _ = message(&friend_feed, Instant::now() + Duration::from_millis(500)).await;
    assert_eq!(service.rows().await.len(), 2, "both directions stored");
    // The friend's list is cached **after** the accept, so 1047's
    // `UpdateLocalCache` has a row to write into and 915's read is not the only
    // place the 1 is witnessed.
    assert!(module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await);

    let (friend, asked) = rights_datagram(FRIEND, 0);
    assert_eq!(friend, FRIEND, "the first block's AgentRelated");
    assert_eq!(asked, 0, "the first block's RelatedRights");
    let (echoed_friend, echoed_rights) = granted(friendship_grant_rights(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        friend,
        asked,
    ))
    .await;
    assert_eq!(
        echoed_friend, FRIEND,
        "919's friendID rides the answer back"
    );
    assert_eq!(
        echoed_rights, 0,
        "919's rights, which 916 has already written over MyFlags and 919 passes as \
         the `rights` argument and not as the row's"
    );

    let heard = packets_on(
        &friend_feed,
        Instant::now() + Duration::from_secs(5),
        rights_packet,
    )
    .await;
    assert_eq!(
        heard.len(),
        2,
        "one post for the whole batch, and 1035-1041 runs before 1043-1044"
    );
    let notice = match &heard[0] {
        RightsPacket::Offline(notice) => notice,
        other => panic!(
            "1037 asks whether the **new** rights carry CanSeeOnline and 0 does not, \
             so 1040's SendAgentOffline ran and not 1038's SendAgentOnline: {other:?}"
        ),
    };
    assert_eq!(notice.agent_block.len(), 1, "1039 sends one id in an array");
    assert_eq!(
        notice.agent_block[0].agent_id, OFFERER,
        "1039 passes userID, the **requester**: the friend is told who went offline"
    );
    let changed = match &heard[1] {
        RightsPacket::Change(packet) => packet,
        other => panic!("1044's (321) is the second packet of the batch: {other:?}"),
    };
    assert_eq!(
        changed.agent_data.agent_id, OFFERER,
        "13442 stamps the requester on **both** circuits, because 1044's userID is \
         the requester too"
    );
    assert_eq!(
        changed.rights,
        vec![change_user_rights::Rights {
            agent_related: FRIEND,
            related_rights: 0,
        }],
        "13444-13451 builds an array of one, and this packet and the (321) at 919 \
         are byte-identical"
    );

    assert!(
        offerer_feed.take_avatar_packets(64).is_empty(),
        "919's packet rides the answer and not the frame"
    );

    // What is stored: 908's one direction, and the 1 the accept wrote into the
    // other left standing for the friend to correct.
    let rows = service.rows().await;
    assert_eq!(
        rows,
        vec![
            (
                OFFERER.to_string(),
                FRIEND.to_string(),
                "0".to_owned(),
                "0".to_owned()
            ),
            (
                FRIEND.to_string(),
                OFFERER.to_string(),
                "1".to_owned(),
                "0".to_owned()
            ),
        ],
        "StoreRights (1133-1137) writes **one** direction and not the two 742 writes"
    );

    // And the two caches, which is where 916 and 1047 are separately visible: 916
    // writes the requester's own row and 1047 the friend's row for them.
    let mine = module
        .cached_friends(OFFERER)
        .into_iter()
        .find(|row| row.friend == FRIEND.to_string())
        .expect("the offerer's list still holds the friend");
    assert_eq!(mine.my_flags, 0, "916's MyFlags = rights");
    let theirs = module
        .cached_friends(FRIEND)
        .into_iter()
        .find(|row| row.friend == OFFERER.to_string())
        .expect("the friend's list still holds the requester");
    assert_eq!(
        theirs.their_flags, 0,
        "1047's UpdateLocalCache (1096-1109) wrote the rights the requester granted \
         into the friend's row for them, and it ran because the post was taken"
    );

    service.stop().await;
}

/// **The other branch of 1037.** The row holds 0 after a grant cleared
/// CanSeeOnline, and the viewer ticks the box again: 1033's XOR is 0 ^ 1 = 1, 1034's
/// bit moved, and 1037's question — whether the *new* rights carry CanSeeOnline —
/// now succeeds, so 1038's `SendAgentOnline` (3446-3462) runs and the friend is told
/// the **requester** is online. 1044's (321) follows as it did on the way down.
///
/// 3446-3462 and 3464-3478 are the same walk with the other packet, one id in an
/// array either way, and both are reliable and `Task`; the difference the case
/// witnesses is which one 1037 picks and that the row it read at 915 was the 0 the
/// previous grant stored and not the 1 the accept did.
///
/// Both grants are driven through [`Friendships::grant_rights`] and not through the
/// wrapper, because the thing this reads is each one's `Outcome` and the wrapper
/// discards it into a `tracing` line.
#[tokio::test]
async fn a_grant_that_restores_the_online_bit_sends_the_online_notice() {
    let service = Service::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    let module = module(&service, NO_ACCOUNT_SERVICE);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;
    let (online, _) = notices(friendship_accept(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        FRIEND,
    ))
    .await;
    assert_eq!(online, vec![FRIEND], "757's (322), on the accept's answer");
    let _ = message(&friend_feed, Instant::now() + Duration::from_millis(500)).await;
    assert!(module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await);
    assert_eq!(
        service.rows().await.len(),
        2,
        "both directions stored with 1"
    );

    // The way down, which is the setup and the previous case's finding: 915 reads
    // the 1 the accept stored, 908 writes 0 and 916 writes 0 over the cached row.
    let (outcome, changed) = module.grant_rights(&frame, OFFERER, FRIEND, 0).await;
    assert_eq!(
        outcome,
        Outcome::DeliveredLocally,
        "1049's true, with the (323) and the (321) both posted"
    );
    assert_eq!(changed, Some((FRIEND, 0)));
    let heard = packets_on(
        &friend_feed,
        Instant::now() + Duration::from_secs(5),
        rights_packet,
    )
    .await;
    assert_eq!(heard.len(), 2, "the notice and the (321), as one batch");
    assert!(
        matches!(heard[0], RightsPacket::Offline(_)),
        "1037's test failed on the way down: {heard:?}"
    );

    // And the way up, off a row whose MyFlags is now the 0 the last store wrote.
    let (outcome, changed) = module.grant_rights(&frame, OFFERER, FRIEND, 1).await;
    assert_eq!(outcome, Outcome::DeliveredLocally, "1049's true again");
    assert_eq!(changed, Some((FRIEND, 1)));

    let heard = packets_on(
        &friend_feed,
        Instant::now() + Duration::from_secs(5),
        rights_packet,
    )
    .await;
    assert_eq!(heard.len(), 2, "1035-1041 and 1043-1044, in that order");
    let notice = match &heard[0] {
        RightsPacket::Online(notice) => notice,
        other => panic!(
            "1037 asks whether the **new** rights carry CanSeeOnline and 1 does, so \
             1038's SendAgentOnline ran and not 1040's SendAgentOffline: {other:?}"
        ),
    };
    assert_eq!(notice.agent_block.len(), 1, "1038 sends one id in an array");
    assert_eq!(
        notice.agent_block[0].agent_id, OFFERER,
        "1038 passes userID, the **requester**: the friend is told who came online"
    );
    let changed_packet = match &heard[1] {
        RightsPacket::Change(packet) => packet,
        other => panic!("1044's (321) is the second packet of the batch: {other:?}"),
    };
    assert_eq!(
        changed_packet.rights,
        vec![change_user_rights::Rights {
            agent_related: FRIEND,
            related_rights: 1,
        }],
        "1044 passes newRights, and 916 has already written 1 over MyFlags"
    );
    assert_eq!(
        changed_packet.agent_data.agent_id, OFFERER,
        "13442 stamps the requester, as it did on the way down"
    );

    assert!(
        service
            .rows()
            .await
            .iter()
            .any(
                |(principal, friend, flags, _)| principal == &OFFERER.to_string()
                    && friend == &FRIEND.to_string()
                    && flags == "1"
            ),
        "908's StoreRights wrote the 1 back into the offerer's row: {:#?}",
        service.rows().await
    );
    assert_eq!(
        module
            .cached_friends(OFFERER)
            .into_iter()
            .find(|row| row.friend == FRIEND.to_string())
            .map(|row| row.my_flags),
        Some(1),
        "916's write, off the 0 the previous grant left"
    );
    assert_eq!(
        module
            .cached_friends(FRIEND)
            .into_iter()
            .find(|row| row.friend == OFFERER.to_string())
            .map(|row| row.their_flags),
        Some(1),
        "1047's write, which ran on both grants"
    );

    assert!(
        offerer_feed.take_avatar_packets(64).is_empty(),
        "919 rides the answer on both grants and neither door writes to the requester's \
         own feed"
    );

    service.stop().await;
}

/// **A grant of a bit the notice does not carry.** 1033's XOR is 1 ^ 3 = 2, which
/// is `FriendRights.CanSeeOnMap` and not `CanSeeOnline` — the name the pin's own
/// 848 uses and the one the deployed assembly carries, there being no
/// `CanSeeWhenOffline` in it — so 1034's `onlineBitChanged` is false and **no
/// notice is written**, while 1043's `changedRights != 0` is true and the (321)
/// is. The friend hears one packet and not two, and the rights in it are 3.
///
/// This is the branch 1034 exists for. Read against `newRights` alone it would have
/// sent a notice on every grant that carried CanSeeOnline, including one that did
/// not change it; 1034 gates on the difference and not on the value.
#[tokio::test]
async fn a_grant_of_a_bit_the_notice_does_not_carry_still_sends_the_rights() {
    let service = Service::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    let module = module(&service, NO_ACCOUNT_SERVICE);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;
    let (online, _) = notices(friendship_accept(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        FRIEND,
    ))
    .await;
    assert_eq!(online, vec![FRIEND]);
    let _ = message(&friend_feed, Instant::now() + Duration::from_millis(500)).await;
    assert!(module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await);

    let (friend, asked) = rights_datagram(FRIEND, 3);
    let (echoed_friend, echoed_rights) = granted(friendship_grant_rights(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        friend,
        asked,
    ))
    .await;
    assert_eq!(echoed_friend, FRIEND);
    assert_eq!(
        echoed_rights, 3,
        "919's rights argument, unchanged by the XOR"
    );

    let heard = packets_on(
        &friend_feed,
        Instant::now() + Duration::from_secs(5),
        rights_packet,
    )
    .await;
    assert_eq!(
        heard.len(),
        1,
        "1034's gate held the notice back and 1043's did not hold the (321): {heard:?}"
    );
    let changed = match &heard[0] {
        RightsPacket::Change(packet) => packet,
        other => panic!("the one packet is 1044's (321): {other:?}"),
    };
    assert_eq!(
        changed.rights,
        vec![change_user_rights::Rights {
            agent_related: FRIEND,
            related_rights: 3,
        }],
        "1044 passes newRights, and 916 has already written 3 over MyFlags"
    );

    assert!(
        service
            .rows()
            .await
            .iter()
            .any(
                |(principal, friend, flags, _)| principal == &OFFERER.to_string()
                    && friend == &FRIEND.to_string()
                    && flags == "3"
            ),
        "908's StoreRights wrote 3 into the offerer's row: {:#?}",
        service.rows().await
    );
    let mine = module
        .cached_friends(OFFERER)
        .into_iter()
        .find(|row| row.friend == FRIEND.to_string())
        .expect("the offerer's list still holds the friend");
    assert_eq!(mine.my_flags, 3, "916's write");
    let theirs = module
        .cached_friends(FRIEND)
        .into_iter()
        .find(|row| row.friend == OFFERER.to_string())
        .expect("the friend's list still holds the requester");
    assert_eq!(
        theirs.their_flags, 3,
        "1047's write, which runs on this branch too"
    );

    assert!(
        offerer_feed.take_avatar_packets(64).is_empty(),
        "919 rides the answer"
    );

    service.stop().await;
}

/// **A grant that moves nothing at all.** The row already holds 3 and the viewer
/// grants 3 again: 1033's XOR is 0, so 1034's bit did not move and 1043's
/// `changedRights != 0` is false, and the whole batch is **empty**. No notice, no
/// (321), and 1047's `UpdateLocalCache` still runs and 1049 still returns true.
///
/// The (321) at 919 is the half that survives, because 918-919 sits **above** 926
/// under the pin's own comment and knows nothing about the local leg. So the
/// requester is told the rights changed and the friend is not, which is the pin's
/// behaviour and not a gap in the port: `send_viewer_packets` was never called, and
/// an empty batch is a frame taking a request and writing nothing.
///
/// The grant of 3 is the previous case run twice over, and is here because the
/// second grant needs a row whose `MyFlags` is not the value being granted.
#[tokio::test]
async fn a_grant_that_moves_nothing_sends_the_rights_and_tells_no_one() {
    let service = Service::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    let module = module(&service, NO_ACCOUNT_SERVICE);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;
    let (online, _) = notices(friendship_accept(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        FRIEND,
    ))
    .await;
    assert_eq!(online, vec![FRIEND]);
    let _ = message(&friend_feed, Instant::now() + Duration::from_millis(500)).await;
    assert!(module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await);

    // 915 reads 1 and 916 writes 3, so the row now holds what the next grant asks
    // for and 1033's XOR runs 3 ^ 3.
    let (friend, asked) = rights_datagram(FRIEND, 3);
    let (echoed_friend, echoed_rights) = granted(friendship_grant_rights(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        friend,
        asked,
    ))
    .await;
    assert_eq!(echoed_friend, FRIEND);
    assert_eq!(echoed_rights, 3);
    let heard = packets_on(
        &friend_feed,
        Instant::now() + Duration::from_secs(5),
        rights_packet,
    )
    .await;
    assert_eq!(heard.len(), 1, "the first grant moved the bit");

    let (friend, asked) = rights_datagram(FRIEND, 3);
    let (echoed_friend, echoed_rights) = granted(friendship_grant_rights(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        friend,
        asked,
    ))
    .await;
    assert_eq!(
        echoed_friend, FRIEND,
        "919 runs whether or not anything moved"
    );
    assert_eq!(echoed_rights, 3);

    let heard = packets_on(
        &friend_feed,
        Instant::now() + Duration::from_millis(500),
        rights_packet,
    )
    .await;
    assert!(
        heard.is_empty(),
        "1033's XOR is 0, so neither 1038 nor 1040 ran and 1043's gate held the (321) \
         back: {heard:?}"
    );

    let mine = module
        .cached_friends(OFFERER)
        .into_iter()
        .find(|row| row.friend == FRIEND.to_string())
        .expect("the offerer's list still holds the friend");
    assert_eq!(mine.my_flags, 3, "916 wrote the same value over the row");
    let theirs = module
        .cached_friends(FRIEND)
        .into_iter()
        .find(|row| row.friend == OFFERER.to_string())
        .expect("the friend's list still holds the requester");
    assert_eq!(
        theirs.their_flags, 3,
        "1047 ran on the empty batch too, because `local_grant_rights` takes an \
         empty batch for sent and 1049 returns true with it"
    );

    assert!(
        service.rows().await.len() == 2,
        "908's store ran twice over the same value: {:#?}",
        service.rows().await
    );

    service.stop().await;
}

/// **A grant over an empty list, and over a list with no row for the friend.** Two
/// of the three refusals `GrantRights` (891-946) can make before it writes
/// anything: 900-901's `friends.Length == 0`, which answers with no log line and no
/// packet, and 904-905's null `GetFriend`, which answers 943-946's `LogDebug` and
/// nothing else. Neither reaches 908's store, 916's write, 919's (321) or 926's
/// local leg, and both answer `SceneReply::Missing`, so the circuit writes nothing.
///
/// The termination at the end is the contrast `RemoveFriendship` (804-832) gives:
/// it reads **no list at all**, so the same two viewers and the same table with no
/// row for `FRIEND` still remove the relation, still write 812's (300) and still
/// answer `DeliveredLocally`.
#[tokio::test]
async fn a_rights_grant_with_no_list_or_no_row_stores_nothing() {
    let service = Service::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    let module = module(&service, NO_ACCOUNT_SERVICE);

    // 900-901. Nothing is cached and nothing is stored, so `GetFriendsFromCache`
    // (1079-1088) answers `EMPTY_FRIENDS` for an agent the dictionary does not hold
    // and the door stops before it reads a single row. This is the door called
    // directly and not through [`friendship_grant_rights`], because the refusal
    // below answers the same `SceneReply::Missing` and both refusals answer it:
    // the outcome is the only thing that tells 901's return, which read no row,
    // from 905's, which read one and found no match.
    assert_eq!(
        module.grant_rights(&frame, OFFERER, FRIEND, 1).await,
        (Outcome::NoList, None),
        "901's return, before 904 reads a row, 908 stores one or 926 writes a packet"
    );

    // A relation that holds a row for a **third** viewer, so 900's empty test
    // passes and 904 is the question that refuses. The offer stores the backwards
    // half alone (691) and the accept then stores both (742); AWAY is not seated, so
    // 755's local leg answers false and no message goes anywhere.
    assert_eq!(
        module.offer(&frame, &offer_datagram(AWAY)).await,
        Outcome::NotHere,
        "AWAY holds no presence here, so 694's forward took the grid leg"
    );
    let (outcome, notices) = module.accept(&frame, OFFERER, AWAY).await;
    assert_eq!(
        outcome,
        Outcome::NotHere,
        "755's gate refuses a friend who is not here"
    );
    assert!(
        notices.online.is_empty() && notices.offline.is_empty(),
        "757's send is inside the found branch"
    );
    assert_eq!(service.rows().await.len(), 2, "742's two stores ran");
    // The fill runs **after** the accept, because `RecacheFriends` (1116-1125)
    // answers without fetching for an agent the cache does not hold and the accept's
    // own 748 therefore read nothing.
    assert!(
        module
            .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
            .await
    );

    // 904-905: the offerer's list holds AWAY and not FRIEND, so `GetFriend`'s
    // foreach (948-956) finds no row whose `Friend` is FRIEND's text.
    missing(friendship_grant_rights(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        FRIEND,
        1,
    ))
    .await;
    assert_eq!(
        service.rows().await.len(),
        2,
        "neither refusal reached 908's store, and 916's write had no row to land on"
    );
    assert!(
        offerer_feed.take_avatar_packets(64).is_empty(),
        "919's (321) rides the answer, and both refusals answered nothing at all"
    );
    assert!(
        friend_feed.take_avatar_packets(64).is_empty(),
        "and no notice and no (321) went to the friend either: 926 never ran"
    );

    // The contrast. 804-832 reads no list, 806 deletes two rows that were never
    // there, 810 re-reads the offerer's list and 819's `LocateClientObject(FRIEND)`
    // finds the friend seated, so the door delivers.
    let (outcome, echoed) = module.terminate(&frame, OFFERER, FRIEND).await;
    assert_eq!(
        outcome,
        Outcome::DeliveredLocally,
        "1012-1026 found the friend here, so 820's return ran and 822-829 did not"
    );
    assert_eq!(
        echoed,
        Some(FRIEND),
        "812's payload, whichever way 819 answered"
    );
    let sent = packets_on(
        &friend_feed,
        Instant::now() + Duration::from_secs(5),
        |packet| match packet {
            AvatarPacket::TerminateFriendship(termination) => Some(termination),
            _ => None,
        },
    )
    .await;
    assert_eq!(
        sent.len(),
        1,
        "1018 wrote the friend's (300) for a friendship the table never held"
    );
    assert_eq!(
        sent[0].agent_data.agent_id, FRIEND,
        "4170 on the friend's circuit"
    );
    assert_eq!(sent[0].ex_block.other_id, OFFERER, "4172");
    assert_eq!(
        service.rows().await.len(),
        2,
        "806's two deletes removed two rows that were not there, and the \
         offerer-to-AWAY pair stands"
    );

    service.stop().await;
}

/// **A friend who is not here.** The pin asks presence and forwards to the other
/// region; that leg is not ported, so the region counts the miss and sends
/// nothing, and the rows the door wrote before it stand.
#[tokio::test]
async fn a_friend_who_is_not_here_is_counted_and_nothing_is_sent() {
    let service = Service::start().await;
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, OFFERER, &feed, OFFERER_FIRST).await;

    drop_seeding(&[&feed]);

    // No account service: this case reads the outcome and the store, and the
    // name its accept looks up on the way to `NotHere` is asserted nowhere.
    let module = module(&service, NO_ACCOUNT_SERVICE);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;

    let (outcome, notices) = module.accept(&frame, OFFERER, AWAY).await;
    assert_eq!(
        outcome,
        Outcome::NotHere,
        "the pin's fall-through answers false"
    );
    assert!(
        notices.online.is_empty(),
        "757's send is inside the found branch"
    );
    assert_eq!(
        service.rows().await.len(),
        2,
        "742's StoreFriendships ran before the presence question"
    );
    assert!(feed.take_avatar_packets(64).is_empty(), "nothing was sent");

    service.stop().await;
}

/// **A friend who is not here, on the two doors whose packet goes out whichever
/// way the local leg answered.** `LocateClientObject` (574-587) answers `null` for
/// AWAY, so `LocalFriendshipTerminated` (1012-1026) returns false at 1025 and
/// `RemoveFriendship` takes 822-829's grid leg — but 812 has already gone out, so
/// this is the one branch where the termination still answers a payload.
/// `LocalGrantRights` (1028-1054) returns false at 1052 and `GrantRights` takes
/// 929-940's, and 919 has already written the (321).
///
/// Both refusals answer a payload and neither writes a packet, which is what
/// separates this case from one where the door never ran: the rows the first half
/// wrote still stand, and 908's one-direction store is visible in them until the
/// termination's 806 removes both directions.
///
/// Only `OFFERER` is seated. AWAY holds no presence at all rather than a child one,
/// so this is 1014 and 1030's `frame.seated` answering an error and not 581's flag.
#[tokio::test]
async fn a_friend_who_is_not_here_still_answers_both_new_doors() {
    let service = Service::start().await;
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, OFFERER, &feed, OFFERER_FIRST).await;

    drop_seeding(&[&feed]);

    let module = module(&service, NO_ACCOUNT_SERVICE);
    // 904 needs a row for AWAY on the offerer's list, and 742's `StoreFriendships`
    // is the only thing that puts one there. 748's recache finds the cache empty and
    // answers without fetching, so the fill is explicit and runs after the accept.
    let (outcome, notices) = module.accept(&frame, OFFERER, AWAY).await;
    assert_eq!(
        outcome,
        Outcome::NotHere,
        "755's gate refuses a friend who is not here, so the accept took 762-771"
    );
    assert!(
        notices.online.is_empty() && notices.offline.is_empty(),
        "757's send is inside the found branch"
    );
    assert!(
        module
            .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
            .await
    );

    let (outcome, changed) = module.grant_rights(&frame, OFFERER, AWAY, 0).await;
    assert_eq!(
        outcome,
        Outcome::NotHere,
        "1052's false: 926's local leg found no presence and 927's return never ran"
    );
    assert_eq!(
        changed,
        Some((AWAY, 0)),
        "919's payload rides the answer whether or not the friend is here"
    );
    let rows = service.rows().await;
    assert_eq!(
        rows,
        vec![
            (
                OFFERER.to_string(),
                AWAY.to_string(),
                "0".to_owned(),
                "0".to_owned()
            ),
            (
                AWAY.to_string(),
                OFFERER.to_string(),
                "1".to_owned(),
                "0".to_owned()
            ),
        ],
        "908's StoreRights wrote **one** direction and left the friend's row at the 1 \
         the accept stored: {rows:#?}"
    );

    let (outcome, echoed) = module.terminate(&frame, OFFERER, AWAY).await;
    assert_eq!(
        outcome,
        Outcome::NotHere,
        "1025's false: 819 found no presence, so 820's return never ran and 822-829 is \
         the grid leg this port does not have"
    );
    assert_eq!(
        echoed,
        Some(AWAY),
        "812's payload survives its own grid leg, which is the branch that makes this \
         the only door answering a payload on a miss"
    );
    assert!(
        service.rows().await.is_empty(),
        "806's DeleteFriendship removed both directions"
    );

    assert!(
        feed.take_avatar_packets(64).is_empty(),
        "neither door wrote to a feed: 919's and 812's packets ride the answers, and \
         the two local legs found nobody to write to"
    );

    service.stop().await;
}

/// **A friend who is here as a child only.** `LocateClientObject` (574-587)
/// answers `null` for a presence that is a child agent — 581's `!IsChildAgent`,
/// and the pin's own comment on all three callers says "as root agent" (965,
/// 979, 1002) — so `LocalFriendshipOffered`, `LocalFriendshipApproved` and
/// `LocalFriendshipDenied` each return false and each door takes its grid leg,
/// which this port does not have. A view child keeps the viewer entry the root
/// had, so its feed is live and the difference is observable in both
/// directions: the feed stays empty and the outcome is the miss, where the root
/// above gets the message and `DeliveredLocally`. The rows each door writes
/// *before* the presence question still stand, which is what separates this
/// case from one where the door never ran.
#[tokio::test]
async fn a_friend_who_is_only_a_child_is_counted_and_hears_nothing() {
    let service = Service::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let child_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &child_feed, "Florence").await;
    // The same agent, now a view child of the offerer's session: the flag is set,
    // the actor is not, and the viewer entry the feed hangs off stays.
    frame
        .seat_view_child(FRIEND, seated_pose(), OFFERER)
        .expect("the re-seat posts")
        .wait()
        .await
        .expect("the re-seat answers");

    drop_seeding(&[&offerer_feed, &child_feed]);

    let module = module(&service, NO_ACCOUNT_SERVICE);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;

    // 694's forward, whose local leg is 961-963's gate.
    assert_eq!(
        module.offer(&frame, &offer_datagram(FRIEND)).await,
        Outcome::NotHere,
        "the gate refuses a child, so the offer takes the grid leg at 710-725"
    );
    assert_eq!(
        service.rows().await.len(),
        1,
        "691's StoreBackwards ran before the presence question"
    );

    // 755's local leg, and 757's (322) inside it.
    let (outcome, notices) = module.accept(&frame, OFFERER, FRIEND).await;
    assert_eq!(outcome, Outcome::NotHere, "975's gate refuses the child");
    assert!(
        notices.online.is_empty() && notices.offline.is_empty(),
        "757's send is inside the found branch, so the acceptor is told nothing"
    );
    assert_eq!(
        service.rows().await.len(),
        2,
        "742's StoreFriendships wrote both directions, the offer's backwards row now with rights"
    );

    // 786's local leg, which answers no packet whatever.
    let (outcome, notices) = module.decline(&frame, OFFERER, FRIEND).await;
    assert_eq!(outcome, Outcome::NotHere, "998's gate refuses the child");
    assert!(
        notices.online.is_empty() && notices.offline.is_empty(),
        "the decline sends nothing even when it delivers"
    );
    assert!(
        service.rows().await.is_empty(),
        "779's DeleteFriendship removed both directions"
    );

    assert!(
        child_feed.take_avatar_packets(64).is_empty(),
        "the child holds a live viewer feed, so a message that reached it would be here"
    );
    assert!(
        offerer_feed.take_avatar_packets(64).is_empty(),
        "and the offerer's own feed carries no alert: 678-687's duplicate test needs a \
         row on the offerer's list, which the backwards write does not put there"
    );

    service.stop().await;
}

/// **A friend who is here as a child only, on the two doors that would otherwise
/// write to a feed they hold.** `LocateClientObject` (574-587) refuses at 581's
/// `!IsChildAgent`, and 1017's own comment — "the friend in this sim as root agent"
/// — says so for the termination. `LocalGrantRights` (1028-1054) carries no such
/// comment and 1030 calls the same method, so both doors are gated by the same flag
/// and neither is gated by the comment.
///
/// A view child holds a viewer feed of its own here, so without the gate the (300),
/// the notice and the (321) would go to a presence the pin answers `null` for and
/// both doors would answer `DeliveredLocally` on it. What separates this case from
/// one where the door never ran is 916: it sits above 926, so the requester's cached
/// row carries the new rights whether or not the friend is here, and 908's store
/// wrote a row the local leg never reported back on.
#[tokio::test]
async fn a_friend_who_is_only_a_child_hears_no_termination_and_no_rights_change() {
    let service = Service::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let child_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &child_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &child_feed]);

    let module = module(&service, NO_ACCOUNT_SERVICE);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;
    // A friendship stored while the friend is still a root, so 915's read of
    // `myFlags` is the 1 `StoreFriendships` wrote and 1033's XOR would run 1 ^ 0.
    let (outcome, notices) = module.accept(&frame, OFFERER, FRIEND).await;
    assert_eq!(
        outcome,
        Outcome::DeliveredLocally,
        "755's gate found the friend as a root, and 757's (322) rides the answer"
    );
    assert_eq!(notices.online, vec![FRIEND]);
    let _ = message(&child_feed, Instant::now() + Duration::from_millis(500)).await;
    assert!(module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await);

    // The same agent, now a view child of the offerer's session: the flag is set,
    // the actor is not, and the viewer entry the feed hangs off stays.
    frame
        .seat_view_child(FRIEND, seated_pose(), OFFERER)
        .expect("the re-seat posts")
        .wait()
        .await
        .expect("the re-seat answers");
    // A re-seat sends `SendInitialData` of its own, so the feeds are dropped again
    // and the emptiness assertions below are claims about the two doors.
    drop_seeding(&[&offerer_feed, &child_feed]);

    let (outcome, changed) = module.grant_rights(&frame, OFFERER, FRIEND, 0).await;
    assert_eq!(
        outcome,
        Outcome::NotHere,
        "1052's false: 1030's LocateClientObject refused the child, and 938's \
         connector call is the grid leg this port does not have"
    );
    assert_eq!(
        changed,
        Some((FRIEND, 0)),
        "919 runs above 926 and knows nothing about the local leg"
    );
    assert_eq!(
        service
            .rows()
            .await
            .iter()
            .find(
                |(principal, friend, _, _)| principal == &OFFERER.to_string()
                    && friend == &FRIEND.to_string()
            )
            .map(|(_, _, flags, _)| flags.clone()),
        Some("0".to_owned()),
        "908's store ran and wrote **one** direction, above 926 and so knowing \
         nothing about the local leg"
    );
    assert_eq!(
        module
            .cached_friends(FRIEND)
            .into_iter()
            .find(|row| row.friend == OFFERER.to_string())
            .map(|row| row.their_flags),
        Some(1),
        "1047's UpdateLocalCache never ran: it sits inside 1026's local branch and \
         1030's LocateClientObject refused the child, so the friend's cached row \
         still carries the 1 StoreFriendships wrote at 742 and not the 0 the grant \
         asked for"
    );
    assert_eq!(
        module
            .cached_friends(OFFERER)
            .into_iter()
            .find(|row| row.friend == FRIEND.to_string())
            .map(|row| row.my_flags),
        Some(0),
        "916's write is above 926, so the requester's own cached row carries the new \
         rights whether or not the friend is here"
    );

    let (outcome, echoed) = module.terminate(&frame, OFFERER, FRIEND).await;
    assert_eq!(
        outcome,
        Outcome::NotHere,
        "1025's false: 1014's LocateClientObject refused the child, so 820's return \
         never ran and 822-829 is the grid leg"
    );
    assert_eq!(
        echoed,
        Some(FRIEND),
        "812's payload, whichever way 819 answered"
    );
    assert!(
        service.rows().await.is_empty(),
        "806's DeleteFriendship removed both directions"
    );

    assert!(
        child_feed.take_avatar_packets(64).is_empty(),
        "the child holds a live viewer feed, so a (300), a notice or a (321) that \
         reached it would be here"
    );
    assert!(
        offerer_feed.take_avatar_packets(64).is_empty(),
        "and neither rides the asker's feed: 812's and 919's ride the answers"
    );

    service.stop().await;
}

/// **A module the ini never selected.** `module` above is the file's only other
/// builder and it selects the module, names the connector and reaches a real
/// service, so the shape where none of that happened had no witness until this
/// case: `FriendsModule.Initialise` (152-166) gates on the `[Modules]` section
/// and on the key inside it, and a region whose ini selected no friends module
/// answers `Outcome::NoService` at every door — nothing below the gate runs, so
/// no row, no message and no packet, on the store and on the viewer's feed
/// alike. The config below carries a connector and a live service URI, which is
/// the shape that used to open the connector here and is why this case is worth
/// having: the URI is not what selects the module. What a config that *did*
/// select the module and then could not reach a service answers is not
/// `NoService` but a configuration error, and such a region never starts;
/// `src/friends.rs`'s gate test witnesses the ten shapes of that.
#[tokio::test]
async fn an_off_connector_answers_no_service_at_every_door() {
    let service = Service::start().await;
    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, OFFERER, &feed, OFFERER_FIRST).await;

    drop_seeding(&[&feed]);

    let mut config = Config::default();
    config.set(
        "Modules",
        "FriendsModule",
        "OpenSim.Region.CoreModules.Avatar.Friends.OtherModule",
    );
    config.set(
        "Friends",
        "Connector",
        "OpenSim.Services.Connectors.dll:FriendsServicesConnector",
    );
    config.set("FriendsService", "FriendsServerURI", &service.uri);
    let client = match FriendsClient::from_config(&config) {
        Ok(client) => client,
        Err(why) => panic!(
            "a module that is off is never a config error, whatever the other two \
             sections name: {why}"
        ),
    };
    assert!(
        !client.registered(),
        "152-166 loads the module only when `[Modules] FriendsModule` names it"
    );
    let module = Arc::new(Friendships::new(
        client,
        Arc::new(std::sync::Mutex::new(FriendsCache::default())),
        ferroan_region::grid::LaneAccountNames::new(NO_ACCOUNT_SERVICE),
        REGION,
    ));
    assert!(
        !module.registered(),
        "and the module built from it is off too, which is the gate all five doors \
         test first"
    );

    assert_eq!(
        module.offer(&frame, &offer_datagram(FRIEND)).await,
        Outcome::NoService,
        "OnInstantMessage (667-696) is reached only through OnNewClient's subscription (354)"
    );
    let (outcome, notices) = module.accept(&frame, OFFERER, FRIEND).await;
    assert_eq!(
        outcome,
        Outcome::NoService,
        "AddFriendship (740-773) never ran, so neither 757 nor 770 sent"
    );
    assert!(
        notices.online.is_empty() && notices.offline.is_empty(),
        "and the answer carries no (322) for the acceptor's own circuit"
    );
    let (outcome, notices) = module.decline(&frame, OFFERER, FRIEND).await;
    assert_eq!(
        outcome,
        Outcome::NoService,
        "OnDenyFriendRequest (775-802) never ran either"
    );
    assert!(
        notices.online.is_empty() && notices.offline.is_empty(),
        "the decline answers no packet whatever, so this is the same empty pair"
    );
    // Q972's two, whose subscriptions are 361 and 362 and whose payload is the
    // thing the answer carries. `None` is the gate and not a delivery: 812 and 919
    // sit behind it, so neither the (300) nor the (321) is written on the asker's
    // circuit and both `friendship_terminate` and `friendship_grant_rights` answer
    // `SceneReply::Missing`.
    let (outcome, echoed) = module.terminate(&frame, OFFERER, FRIEND).await;
    assert_eq!(
        outcome,
        Outcome::NoService,
        "OnTerminateFriendship is subscribed at 361 beside the other four, so \
         RemoveFriendship (804-832) never ran and neither 812 nor 819 did"
    );
    assert_eq!(
        echoed, None,
        "812's payload sits behind the same gate as 812 itself"
    );
    let (outcome, changed) = module.grant_rights(&frame, OFFERER, FRIEND, 0).await;
    assert_eq!(
        outcome,
        Outcome::NoService,
        "OnGrantUserRights is subscribed at 362, so GrantRights (891-946) never ran \
         and 908's StoreRights stored nothing"
    );
    assert_eq!(
        changed, None,
        "and 919's (321) is behind the gate too, the three pin returns before it never \
         having been reached"
    );

    assert!(
        service.rows().await.is_empty(),
        "no door reached the store: 691's StoreBackwards, 742's StoreFriendships, \
         908's StoreRights and 806's DeleteFriendship all sit behind the gate"
    );
    assert!(
        feed.take_avatar_packets(64).is_empty(),
        "and nothing went to the seated viewer"
    );

    service.stop().await;
}

/// **A viewer who is already a friend.** `OnInstantMessage` (678-687) reads the
/// offerer's cached list, finds the row and alerts them instead of storing or
/// forwarding anything.
#[tokio::test]
async fn an_offer_to_someone_already_on_the_list_alerts_and_stores_nothing() {
    let service = Service::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    // No account service, as in the case above: the accept here exists to put a
    // row on the offerer's list and its message is drained unread.
    let module = module(&service, NO_ACCOUNT_SERVICE);
    module
        .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
        .await;
    module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await;
    let accepted = accept_datagram(FRIEND);
    let (online, _) = notices(friendship_accept(
        module.clone(),
        Arc::clone(&frame),
        OFFERER,
        accepted,
    ))
    .await;
    assert_eq!(online, vec![FRIEND]);
    let _ = message(&friend_feed, Instant::now() + Duration::from_millis(500)).await;
    // What `AddFriendship`'s `RecacheFriends` (748) left behind, read as it
    // stands: the accept's own recache re-read the offerer's list, and
    // `Friendships::cache_friends` would not — its `FriendsCache::begin`
    // answers false for an agent the cache already holds and it returns before
    // fetching, so the call that used to sit here re-read nothing.
    let cached = module.cached_friends(OFFERER);
    assert!(
        cached.iter().any(|row| row.friend == FRIEND.to_string()),
        "the cache holds the friendship the accept stored: {cached:?}"
    );

    let packet = offer_datagram(FRIEND);
    let outcome = module.offer(&frame, &packet).await;
    assert_eq!(outcome, Outcome::AlreadyFriends, "682-687");
    assert!(
        message(&friend_feed, Instant::now() + Duration::from_millis(500))
            .await
            .is_none(),
        "no message went to the friend"
    );
    // 684: `SendAgentAlertMessage(text, false)`, which the frame carries as
    // `ViewerAlert::Dialog` and the circuit builds as an `AgentAlertModal`.
    let alert = offerer_feed
        .take_avatar_packets(64)
        .into_iter()
        .find_map(|packet| match packet {
            AvatarPacket::AgentAlertModal(text, modal) => Some((text, modal)),
            _ => None,
        });
    let (text, modal) = alert.expect("684's alert reached the offerer");
    assert_eq!(text, ferroan_region::friends::ALERT_ALREADY_A_FRIEND);
    assert!(!modal, "684 passes false");
    assert_eq!(
        service.rows().await.len(),
        2,
        "StoreBackwards at 691 did not run"
    );

    service.stop().await;
}

/// The calls the three doors make over an endpoint that records them, in the
/// order they are made: the two login fills `OnNewClient` (352-373) starts for
/// the seated viewers, 691's `StoreBackwards`, 742's two `StoreFriendships`,
/// 748's and 987's `RecacheFriends`, and 779's two `DeleteFriendships`.
///
/// It is the same list for both shapes below, because [`DeadEnd`] records the
/// method before it answers and not after: what the case witnesses is that every
/// write was **asked for**, which is the half of "the store was refused" that an
/// empty table cannot show on its own.
fn door_calls() -> Vec<String> {
    [
        "getfriends",
        "getfriends",
        "storefriend",
        "storefriend",
        "storefriend",
        "getfriends",
        "getfriends",
        "deletefriend",
        "deletefriend",
    ]
    .iter()
    .map(|method| (*method).to_owned())
    .collect()
}

/// All three doors over one unhelpful endpoint, and what both viewers get off
/// them.
///
/// The doors are driven through [`Friendships`] and not through the three
/// `friendship_*` wrappers, because the thing this reads is each one's
/// [`Outcome`]: the wrappers discard it into a `tracing` line. The cases above
/// walk the wrappers, and the region's own dispatch is walked by FIX 6's case in
/// `src/main.rs`.
async fn the_three_doors(
    module: &Arc<Friendships>,
    frame: &Arc<TerrainFrame>,
    offerer_feed: &Arc<ViewerFeed>,
    friend_feed: &Arc<ViewerFeed>,
) {
    // 678-687 reads the offerer's cached list. The endpoint answered the read
    // with its own failure document, which `get_friends` walks for `friend<i>`
    // elements at 125-147 and finds none in, so the list is empty and 684's
    // alert does not fire.
    assert_eq!(
        module.offer(frame, &offer_datagram(FRIEND)).await,
        Outcome::DeliveredLocally,
        "691's store was refused and 694's forward went on: LocalFriendshipOffered \
         (960-971) answered true because the friend holds a presence here"
    );
    let offered = message(friend_feed, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the friend heard the offer");
    assert_eq!(
        offered.message_block.dialog, DIALOG_FRIENDSHIP_OFFERED,
        "38, and the message at 966 is built after the store at 691"
    );
    assert_eq!(
        offered.message_block.to_agent_id, FRIEND,
        "9138's ToAgentID"
    );
    assert_eq!(
        field_text(&offered.message_block.from_agent_name),
        ACCOUNT_NAME,
        "703's GetFriendshipRequesterName (728-732) is the one account read on the \
         three doors, and the friends endpoint is not it"
    );

    let (outcome, online) = module.accept(frame, OFFERER, FRIEND).await;
    assert_eq!(
        outcome,
        Outcome::DeliveredLocally,
        "742's two stores were refused and 755 and 757 ran anyway"
    );
    assert_eq!(
        online.online,
        vec![FRIEND],
        "757's SendAgentOnline names the friend whatever the store answered"
    );
    assert!(online.offline.is_empty(), "no 323 on this door");
    let approved = message(friend_feed, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the friend heard the accept");
    assert_eq!(
        approved.message_block.dialog, DIALOG_FRIENDSHIP_ACCEPTED,
        "39, measured on the deployed enumeration"
    );
    assert_eq!(
        approved.agent_data.agent_id, OFFERER,
        "974 sends userID, the acceptor"
    );
    assert_eq!(
        approved.message_block.to_agent_id, FRIEND,
        "978 sends friendID"
    );
    assert_eq!(
        field_text(&approved.message_block.message),
        OFFERER.to_string(),
        "980 passes userID.ToString() as the message"
    );
    assert_eq!(
        field_text(&approved.message_block.from_agent_name),
        OFFERER_LOGIN_NAME,
        "755's client.Name (451), which is the seated viewer's login name and not \
         the account's"
    );

    let (outcome, online) = module.decline(frame, OFFERER, FRIEND).await;
    assert_eq!(
        outcome,
        Outcome::DeliveredLocally,
        "779's two deletes were refused and 786 ran anyway"
    );
    assert!(
        online.online.is_empty() && online.offline.is_empty(),
        "the decline answers the caller nothing"
    );
    let denied = message(friend_feed, Instant::now() + Duration::from_secs(30))
        .await
        .expect("the viewer whose offer was declined heard it");
    assert_eq!(
        denied.message_block.dialog, DIALOG_FRIENDSHIP_DECLINED,
        "40"
    );
    assert_eq!(
        denied.agent_data.agent_id, OFFERER,
        "997 sends userID, the decliner"
    );
    assert_eq!(
        denied.message_block.to_agent_id, FRIEND,
        "998 sends friendID"
    );
    assert_eq!(
        field_text(&denied.message_block.message),
        OFFERER.to_string(),
        "1003 passes userID.ToString() as the message"
    );
    assert_eq!(
        field_text(&denied.message_block.from_agent_name),
        OFFERER_LOGIN_NAME,
        "786's client.Name (451), the decliner's own"
    );

    // No alert to anybody. 684's is the only alert on these three doors and it
    // sits behind a list the endpoint left empty, and `RemoveFriendship`'s 807
    // ("Unable to terminate friendship on this sim.") is unreachable at the pin
    // because `DeleteFriendship` returns its own `true` at 1154 and not the
    // service's answer — which is also why nothing below turns on one.
    assert!(
        offerer_feed.take_avatar_packets(64).is_empty(),
        "the acceptor hears nothing on the frame's feed: 757's packet goes out on \
         the caller's circuit and 770 is the grid leg"
    );
}

/// Both shapes of an unhelpful endpoint, over both viewers and all three doors.
async fn the_three_doors_over_an_unhelpful_endpoint(shape: Unhelpful) {
    let endpoint = DeadEnd::start(shape).await;
    let accounts = Accounts::start().await;
    let frame = region().await;
    let offerer_feed = frame.new_feed();
    let friend_feed = frame.new_feed();
    seat(&frame, OFFERER, &offerer_feed, OFFERER_FIRST).await;
    seat(&frame, FRIEND, &friend_feed, "Frida").await;

    drop_seeding(&[&offerer_feed, &friend_feed]);

    let module = module_over(endpoint.uri(), &accounts.uri);
    assert!(
        module
            .cache_friends(OFFERER, OFFERER_FIRST, OFFERER_LAST)
            .await,
        "the endpoint answers the read as unhelpfully as the write, and 398's \
         fill still publishes the entry and its name"
    );
    assert!(module.cache_friends(FRIEND, "Frida", VIEWER_LAST).await);

    the_three_doors(&module, &frame, &offerer_feed, &friend_feed).await;

    assert_eq!(
        endpoint.methods(),
        door_calls(),
        "every write the three doors make was asked for, in the pin's order, with \
         the two login fills beside it"
    );

    accounts.stop().await;
    endpoint.stop().await;
}

/// **A store the service refuses, and both viewers are told anyway.**
///
/// The review's third finding: a region whose service calls are authenticated can
/// acknowledge friendships it never stored, because the connector sent no
/// credentials — Pin10 `FriendsServicesConnector.cs` 80 initialises `m_Auth` and
/// 113, 169 and 224 pass it on the reads, the stores and the deletes — so a
/// service that requires them refuses the writes, and the local accept went on to
/// send dialog 39 and the online notice.
///
/// The credentials themselves are Q952, one door for all the region's service
/// clients, and are not implemented here. What this case witnesses is the half
/// the manager kept: **a refused store has the effect it has at the pin, and that
/// effect is seen in what both viewers get.** At the pin the answer is discarded
/// twice over — `StoreFriendships` (1144-1148) is `void`, and `DeleteFriendship`
/// (1150-1155) calls `Delete` twice and returns its own `true` at 1154 — so
/// `AddFriendship` (742) and `OnDenyFriendRequest` (779) reach 755, 757 and 786
/// whatever the service said.
///
/// [`DeadEnd`] refuses every call with the pin's own `FailureResult()` document,
/// which is what a service that says no answers, and records the methods it saw.
/// The deliveries are the ones [`the_accept_stores_both_directions_and_reaches_both_viewers`]
/// reads off a store that said yes, field for field, and the recorded calls are
/// what makes the refusal a refusal and not a door that never tried.
#[tokio::test]
async fn a_store_the_service_refuses_reaches_both_viewers_anyway() {
    the_three_doors_over_an_unhelpful_endpoint(Unhelpful::Refuses).await;
}

/// **A store that fails, and both viewers are told anyway.** The same finding one
/// step earlier, where the call never produced a reply to refuse: a 500 with an
/// empty body is what a service that is not answering gives, `SynchronousRestFormsRequester`
/// throws on it, and the connector's catch at 149-152 (the read), 167-175 (the
/// store) and 222-230 (the delete) logs and answers `false`. Every delivery and
/// every recorded call is the refusing shape's, because nothing below 742, 779
/// and 691 reads the answer.
#[tokio::test]
async fn a_store_that_fails_reaches_both_viewers_anyway() {
    the_three_doors_over_an_unhelpful_endpoint(Unhelpful::Fails).await;
}
