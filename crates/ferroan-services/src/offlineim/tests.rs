// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `POST /offlineim` against `fixtures/offlineim/service.json`, the three
//! stores, and the configuration the pin reads.
//!
//! The fixture is the pinned `OfflineIMServiceRobustConnector` answering on a
//! loopback port: every step is one request, and the steps that watch the row
//! set record what the pinned plugin reads back. The replay drives the real
//! router and compares the status, the content type and the reply bytes, then
//! the rows the Rust store holds for the same principals.
//!
//! SQLite always runs, on a copy of `fixtures/db/sqlite/IM_Store.db` through the
//! ini the pin reads. MySQL and PostgreSQL run the same replay when
//! `FERROAN_MYSQL_URL` or `FERROAN_POSTGRES_URL` is set and skip with a printed
//! reason otherwise; they open a store from the URL, as the house store tests
//! do, because ferroan-db reads an ADO string from a configuration and a sqlx
//! URL from an environment variable. The cross-read runs when
//! `cargo xtask offlineim cross` sets `FERROAN_OFFLINEIM_CROSS`.
//!
//! The parsers the STORE form runs on a request field are compared with
//! `fixtures/offlineim/parsers.json` in `message.rs`, beside the parsers.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use ferroan_config::Config;
use ferroan_db::{Backend, Pool};
use tower::ServiceExt;
use uuid::Uuid;

use super::message::{DecodeFailure, MESSAGE_BYTE_CAP, StoredMessage, decode, encode};
use super::open::reset_delete_old;
use super::service::{AT_CAP, OfflineImService, ServiceError};
use super::store::{MAX_GET_BYTES, MAX_ROWS, OfflineImStore, OfflineRow, StoreError};
use super::{OfflineImHttp, uuid_text};
use crate::connector::Selection;

/// The largest reply a test reads back. The fixture's own largest is twenty-five
/// stored messages; `the_widest_admitted_body_is_stored_and_read_back` asks for
/// more, because one admitted `STORE` writes about four MiB into a row and the
/// reply escapes that text again.
const REPLY_BYTES: usize = 8 * 1024 * 1024;

/// The realm every fixture and every test here uses.
const REALM: &str = "im_offline";

const SENDER: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const RECIPIENT: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const OTHER: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";

/// Opening a service runs the process-wide two-week expiry once, so the opens
/// are serialised and the once-per-process test can hold the same lock.
static OPEN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// One database at a time, so a replay does not fight a cross-read.
static MYSQL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static POSTGRES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn offlineim_service_matches_the_pin() {
    let document = fixture("service.json");
    assert_eq!(document["backend"].as_str(), Some("sqlite"));
    let world = sqlite_world(document["cap"].as_i64(), &document).await;
    replay(&world, &document).await;
    world.close().await;
}

#[tokio::test]
async fn offlineim_service_mysql_matches_the_pin() {
    let Some(document) = recorded_fixture("service-mysql.json", "MySQL") else {
        return;
    };
    let Some(world) = url_world("FERROAN_MYSQL_URL", "MySQL", &document).await else {
        return;
    };
    let _guard = MYSQL.lock().await;
    clear(&world).await;
    replay(&world, &document).await;
    world.close().await;
}

#[tokio::test]
async fn offlineim_service_postgres_matches_the_pin() {
    let Some(document) = recorded_fixture("service-postgres.json", "PostgreSQL") else {
        return;
    };
    let Some(world) = url_world("FERROAN_POSTGRES_URL", "PostgreSQL", &document).await else {
        return;
    };
    let _guard = POSTGRES.lock().await;
    clear(&world).await;
    replay(&world, &document).await;
    world.close().await;
}

/// A fixture a database that is not running cannot be checked against, and the
/// run says so rather than passing.
fn recorded_fixture(name: &str, label: &str) -> Option<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/offlineim")
        .join(name);
    if !path.is_file() {
        eprintln!(
            "{} is missing; the {label} offline IM replay was not run",
            path.display()
        );
        return None;
    }
    let document = fixture(name);
    assert_eq!(
        document["backend"].as_str(),
        Some(match label {
            "MySQL" => "mysql",
            _ => "postgres",
        })
    );
    Some(document)
}

fn fixture(name: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/offlineim")
        .join(name);
    let text = std::fs::read_to_string(&path).expect("offline IM fixture");
    let document: serde_json::Value = serde_json::from_str(&text).expect("fixture json");
    assert_eq!(
        document["pin"].as_str().expect("pin"),
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION
    );
    assert_eq!(document["realm"].as_str(), Some(REALM));
    document
}

/// Where a world's store came from, so a second service can open the same
/// database the way the pin's second listener does.
enum Source {
    Sqlite(PathBuf),
    Url(String),
}

/// One replay world: the router the fixture drives, the service behind it for
/// the row reads the fixture also records, and the principals those rows are
/// read by.
struct World {
    /// The folder a SQLite copy lives in, held so the file outlives the pools.
    _dir: Option<ferroan_testkit::TempDir>,
    source: Source,
    http: OfflineImHttp,
    app: Router,
    closer: ferroan_db::PoolCloser,
    principals: Vec<String>,
    /// Every stored text the row snapshots refer to, by the index a row carries.
    messages: Vec<String>,
}

impl World {
    fn new(
        http: OfflineImHttp,
        source: Source,
        dir: Option<ferroan_testkit::TempDir>,
        document: &serde_json::Value,
    ) -> Self {
        let closer = http.closer();
        let app = http.clone().into_router();
        let principals = strings(document, "principals");
        let messages = strings(document, "messages");
        Self {
            _dir: dir,
            source,
            http,
            app,
            closer,
            principals,
            messages,
        }
    }

    fn service(&self) -> &OfflineImService {
        self.http.service()
    }

    fn store(&self) -> &OfflineImStore {
        self.service().store()
    }

    /// A second service over the same database. The SQLite arm is opened from an
    /// ini with no `[Messaging]` keys, which is the pin's default cap and its
    /// default realm, so `open.rs` supplies `DEFAULT_MAX` and not `default_cap`.
    /// The two URL arms reach their pool through the URL the replay was handed
    /// and have no ini to read a cap from, so `url_service` builds them with
    /// `default_cap` passed to `OfflineImService::new`, which stores it as it is
    /// (`service.rs` 72, 84). `reads_the_default_from_a_config` says which of
    /// the two arms the step below can check a default on.
    async fn reopen(&self, default_cap: i64) -> (OfflineImHttp, ferroan_db::PoolCloser) {
        match &self.source {
            Source::Sqlite(path) => {
                let http = open_world(&sqlite_ini(path, None)).await;
                let closer = http.closer();
                (http, closer)
            }
            Source::Url(url) => url_service(url, default_cap).await,
        }
    }

    /// Whether `reopen` opens the second service from a configuration, and so
    /// whether the cap it runs at came from `open.rs`'s `DEFAULT_MAX` rather than
    /// from the argument. Only the SQLite arm can be opened that way.
    fn reads_the_default_from_a_config(&self) -> bool {
        matches!(self.source, Source::Sqlite(_))
    }

    async fn close(self) {
        self.closer.close().await;
    }
}

async fn sqlite_world(cap: Option<i64>, document: &serde_json::Value) -> World {
    let dir = ferroan_testkit::TempDir::new("ferroan-offlineim");
    let path = fixture_copy(dir.path());
    let http = open_world(&sqlite_ini(&path, cap)).await;
    World::new(http, Source::Sqlite(path), Some(dir), document)
}

/// A second pool on the same file, for a test that seeds rows faster than one
/// statement per row: `Pool` is not `Clone`, and the store behind a world holds
/// the only connection it has.
async fn open_pool(path: &Path) -> Pool {
    ferroan_db::open_sqlite_file(path, &["IM_Store"])
        .await
        .expect("pool")
}

/// A copy of the committed IM_Store fixture, which holds the migrated schema and
/// no rows.
fn fixture_copy(dir: &Path) -> PathBuf {
    let path = dir.join("IM_Store.db");
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/IM_Store.db");
    std::fs::copy(&source, &path).expect("copy fixture");
    path
}

fn sqlite_ini(path: &Path, cap: Option<i64>) -> String {
    let mut ini = format!(
        "[DatabaseService]\n\
         StorageProvider = OpenSim.Data.SQLite.dll\n\
         ConnectionString = Data Source={};Version=3\n",
        path.display()
    );
    if let Some(cap) = cap {
        ini.push_str(&format!("[Messaging]\nMaxOfflineIMs = {cap}\n"));
    }
    ini
}

/// Build the service the pin would build from this ini, behind the lock that
/// keeps the process-wide expiry predictable.
async fn open_world(ini: &str) -> OfflineImHttp {
    let _guard = OPEN.lock().await;
    open_world_locked(ini).await
}

/// `open_world` with that lock already held. A test that clears the process-wide
/// flag holds it for a whole run, because the order of the opens is part of the
/// behavior and another test's open in between would consume this one's expiry.
async fn open_world_locked(ini: &str) -> OfflineImHttp {
    let config = Config::parse(ini).expect("ini");
    OfflineImHttp::open(&config)
        .await
        .expect("offline IM service")
}

async fn url_world(var: &str, label: &str, document: &serde_json::Value) -> Option<World> {
    let url = std::env::var(var).ok().filter(|url| !url.is_empty());
    let Some(url) = url else {
        eprintln!("{var} is unset or empty; the {label} offline IM replay was not run");
        return None;
    };
    let cap = document["cap"].as_i64().expect("cap");
    let (http, _closer) = url_service(&url, cap).await;
    Some(World::new(http, Source::Url(url), None, document))
}

async fn url_service(url: &str, cap: i64) -> (OfflineImHttp, ferroan_db::PoolCloser) {
    let pool = Pool::connect_sqlx_url(url)
        .await
        .unwrap_or_else(|error| panic!("connect: {error}"));
    let closer = pool.closer();
    pool.require_stores(&["IM_Store"])
        .await
        .unwrap_or_else(|error| panic!("IM_Store schema: {error}"));
    let store = OfflineImStore::new(pool, REALM).expect("store");
    (
        OfflineImHttp::new(Arc::new(OfflineImService::new(store, cap)), true),
        closer,
    )
}

/// Empty the recorded principals, which is what the oracle does before it runs.
async fn clear(world: &World) {
    for principal in &world.principals {
        world
            .service()
            .delete_messages(uuid(principal))
            .await
            .expect("clear");
    }
}

/// One recorded list of strings: the principals the snapshots query and the
/// stored texts a row's `message` index refers to.
fn strings(document: &serde_json::Value, key: &str) -> Vec<String> {
    document[key]
        .as_array()
        .expect(key)
        .iter()
        .map(|value| value.as_str().expect(key).to_string())
        .collect()
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("recorded uuid {text}: {error}"))
}

async fn replay(world: &World, document: &serde_json::Value) {
    let steps = document["steps"].as_array().expect("steps");
    for (index, step) in steps.iter().enumerate() {
        let label = step["label"].as_str().unwrap_or("unlabelled");
        match step["op"].as_str().expect("op") {
            "post" => post_step(world, step, index, label).await,
            "seed" => seed_step(world, step, index, label).await,
            "count" => {
                let principal = uuid(step["principal"].as_str().expect("principal"));
                let count = world.store().count(principal).await.expect("count");
                assert_eq!(
                    count,
                    step["count"].as_i64().expect("count"),
                    "step {index} {label}"
                );
                watch(world, step, index, label).await;
            }
            "deleteold" => {
                world.service().delete_old().await.expect("delete old");
                watch(world, step, index, label).await;
            }
            "default-cap" => default_cap_step(world, document, step, index, label).await,
            other => panic!("step {index} {label}: unrecorded op {other}"),
        }
    }
}

async fn post_step(world: &World, step: &serde_json::Value, index: usize, label: &str) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(step["path"].as_str().expect("path"));
    if step["shard"].as_bool().unwrap_or(false) {
        builder = builder.header("X-SecondLife-Shard", "fixture");
    }
    let response = world
        .app
        .clone()
        .oneshot(
            builder
                .body(Body::from(step["body"].as_str().expect("body").to_string()))
                .expect("request"),
        )
        .await
        .expect("response");
    let status = step["status"].as_u64().expect("status");
    assert_eq!(
        response.status(),
        StatusCode::from_u16(u16::try_from(status).expect("status fits")).expect("status"),
        "step {index} {label}"
    );
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some(step["contentType"].as_str().expect("contentType")),
        "step {index} {label}"
    );
    let bytes = axum::body::to_bytes(response.into_body(), REPLY_BYTES)
        .await
        .expect("body");
    compare_reply(
        world,
        &bytes,
        step["reply"].as_str().expect("reply"),
        index,
        label,
    );
    watch(world, step, index, label).await;
}

/// The reply Ferroan wrote against the reply the pin wrote for the same step.
///
/// A `METHOD=GET` reply numbers the delivered messages `im-0`, `im-1`, ... in
/// the order the store returned them, and neither side orders them:
/// `PGSQLGenericTableHandler.Get` 190 is `SELECT * FROM {realm} WHERE
/// "{field}" = :{field}` with no `ORDER BY`, so PostgreSQL hands the rows back
/// in heap order, which follows where an update left each tuple rather than
/// where it was inserted. The recorded file holds the order the pinned
/// connector got; Ferroan's own statements place the same tuples differently, and
/// the two orders were measured against each other in the server log with the
/// statement sequence identical. SQLite and MySQL return the rows in row and
/// primary key order, which both sides reproduce, so those replies are compared
/// byte for byte and a PostgreSQL one is compared with its entries in any order.
fn compare_reply(world: &World, bytes: &[u8], recorded: &str, index: usize, label: &str) {
    if world.store().backend() == Backend::Postgres {
        assert_eq!(
            canonical(&text(bytes)),
            canonical(&text(&unhex(recorded))),
            "step {index} {label}"
        );
        return;
    }
    assert_eq!(hex(bytes), recorded, "step {index} {label}");
}

/// A reply as text. Both sides write XML, so a reply that is not UTF-8 becomes
/// text no recorded reply can equal rather than a comparison that hides it.
fn text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(value) => value.to_string(),
        Err(error) => format!("<not utf-8 at byte {}: {error}>", error.valid_up_to()),
    }
}

/// The recorded hex of a reply back to its bytes.
fn unhex(recorded: &str) -> Vec<u8> {
    assert!(
        recorded.len().is_multiple_of(2),
        "recorded reply of {} characters is not a whole number of bytes",
        recorded.len()
    );
    recorded
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("hex a fixture wrote"), 16)
                .expect("recorded reply")
        })
        .collect()
}

/// One reply with its list entries sorted by payload and renumbered from
/// `im-0`, so two replies that hold the same entries in another order compare
/// equal while every other byte still has to match. A reply with no list entry
/// comes back unchanged.
fn canonical(reply: &str) -> String {
    let Some(first) = reply.find("<im-") else {
        return reply.to_string();
    };
    let mut payloads = Vec::new();
    let mut rest = &reply[first..];
    // The opening tag ends at the first `>`, and no payload holds a raw one:
    // the serializer escapes `<`, `>` and `&`.
    while let Some(gap) = rest.find('>') {
        let Some(close) = rest[gap..].find("</im-") else {
            break;
        };
        payloads.push(rest[gap + 1..gap + close].to_string());
        let Some(end) = rest[gap + close..].find('>') else {
            break;
        };
        rest = &rest[gap + close + end + 1..];
    }
    let tail = rest.to_string();
    payloads.sort();
    let mut out = String::from(&reply[..first]);
    for (index, payload) in payloads.iter().enumerate() {
        out.push_str(&format!("<im-{index} type=\"List\">{payload}</im-{index}>"));
    }
    out.push_str(&tail);
    out
}

/// Seed a row the service has no method to write, age it when the step says so,
/// and compare what the store then holds.
async fn seed_step(world: &World, step: &serde_json::Value, index: usize, label: &str) {
    let principal = uuid(step["principal"].as_str().expect("principal"));
    let from = uuid(step["from"].as_str().expect("from"));
    let message = step["message"].as_str().expect("message").to_string();
    let stored = world
        .store()
        .store(&OfflineRow {
            principal_id: principal,
            from_id: from,
            message: message.clone(),
        })
        .await
        .expect("store");
    assert_eq!(
        Some(stored),
        step["stored"].as_bool(),
        "step {index} {label}"
    );
    if let Some(days) = step.get("days").and_then(|days| days.as_i64()) {
        age(world.store(), principal, from, &message, days).await;
    }
    watch(world, step, index, label).await;
}

/// The pin's default cap on a second service over the same database, and the
/// twenty-sixth store's refusal.
async fn default_cap_step(
    world: &World,
    document: &serde_json::Value,
    step: &serde_json::Value,
    index: usize,
    label: &str,
) {
    let (second, closer) = world
        .reopen(document["default_cap"].as_i64().expect("default_cap"))
        .await;
    let cap = second.service().max();
    let app = second.into_router();
    // The cap is a check of Ferroan's own default on the one arm that reads it
    // from a configuration: `open.rs` answers a `[Messaging]` that names no
    // `MaxOfflineIMs` with `DEFAULT_MAX`, and that is the path the pin's default
    // comes through, so the value compared below is the pin's recorded one and
    // not a value this test handed in. The two URL arms are built with the
    // recording's `default_cap` passed straight to `OfflineImService::new`, which
    // stores it as it is, so asserting it back would compare the recording with
    // itself and could not fail; what checks the cap on those arms is the 26
    // replies below, whose twenty-sixth is the pin's refusal, compared byte for
    // byte against what the pin sent.
    if world.reads_the_default_from_a_config() {
        assert_eq!(
            cap,
            step["max"].as_i64().expect("max"),
            "step {index} {label}: the configured default is not the pin's"
        );
    }
    let bodies = step["bodies"].as_array().expect("bodies");
    let replies = step["replies"].as_array().expect("replies");
    assert_eq!(bodies.len(), replies.len(), "step {index} {label}");
    for (position, body) in bodies.iter().enumerate() {
        let (status, _content_type, bytes) =
            send(&app, "/offlineim", body.as_str().expect("body"), false).await;
        assert_eq!(status, 200, "step {index} {label} store {position}");
        assert_eq!(
            hex(&bytes),
            replies[position].as_str().expect("reply"),
            "step {index} {label} store {position}"
        );
    }
    closer.close().await;

    let stored = step["stored"].as_i64().expect("stored");
    let principal = uuid(step["principal"].as_str().expect("principal"));
    // The rows the store holds, which is not the number of accepted stores on
    // PostgreSQL: a second message from the same sender to the same recipient
    // replaces the first (TB334), so the pin accepted all 26 there and holds one
    // row, while SQLite and MySQL accept 25 and hold 25.
    assert_eq!(
        world.store().count(principal).await.expect("count"),
        step["count"].as_i64().expect("count"),
        "step {index} {label}"
    );
    // The refusal reason, and only when a store was refused: the recorded replies
    // above are compared byte for byte, so what they accepted is already checked.
    let reason = step["reason"].as_str().expect("reason");
    if usize::try_from(stored).expect("a count") == bodies.len() {
        assert!(
            reason.is_empty(),
            "step {index} {label}: {reason} with no refusal"
        );
    } else {
        assert_eq!(reason, AT_CAP, "step {index} {label}");
    }
    watch(world, step, index, label).await;
}

/// Compare the rows the Rust store holds with the rows the pinned plugin read
/// back. A step whose row set did not move records nothing, and the recording
/// holds both identifier columns and is ordered; the `PrincipalID` view of every
/// recorded principal is every row the fixture can hold, and it is ordered the
/// same way.
async fn watch(world: &World, step: &serde_json::Value, index: usize, label: &str) {
    let Some(recorded_rows) = step.get("rows") else {
        return;
    };
    let recorded: Vec<[String; 4]> = recorded_rows
        .as_array()
        .expect("rows")
        .iter()
        .filter(|row| row["field"].as_str() == Some("PrincipalID"))
        .map(|row| {
            let at = usize::try_from(row["message"].as_u64().expect("message index"))
                .unwrap_or_else(|error| panic!("step {index} {label}: message index {error}"));
            [
                row["field"].as_str().expect("field").to_string(),
                row["principal"].as_str().expect("principal").to_string(),
                row["from"].as_str().expect("from").to_string(),
                world
                    .messages
                    .get(at)
                    .unwrap_or_else(|| panic!("step {index} {label}: no recorded message {at}"))
                    .clone(),
            ]
        })
        .collect();
    let mut held: Vec<[String; 4]> = Vec::new();
    for principal in &world.principals {
        for row in world
            .store()
            .get(uuid(principal))
            .await
            .unwrap_or_else(|error| panic!("rows for {principal}: {error}"))
        {
            held.push([
                "PrincipalID".to_string(),
                principal.clone(),
                row.from_id.to_string(),
                row.message,
            ]);
        }
    }
    held.sort();
    let mut expected = recorded;
    expected.sort();
    assert_eq!(held, expected, "step {index} {label}");
}

/// Set one row's `TMStamp` to `days` ago. The fixture records the age and not
/// the stamp, because both sides compute their own now and the expiry compares
/// the two at fourteen days. The stored text is part of the match as well as the
/// two identifiers, so an update ages the one row its seed wrote and not a later
/// row that shares its recipient and sender.
async fn age(store: &OfflineImStore, principal: Uuid, from: Uuid, message: &str, days: i64) {
    let realm = store.realm();
    let statement = match store.backend() {
        Backend::Sqlite => format!(
            "UPDATE `{realm}` SET TMStamp = datetime('now', ?) \
             WHERE PrincipalID = ? AND FromID = ? AND Message = ?"
        ),
        Backend::Mysql => format!(
            "UPDATE `{realm}` SET TMStamp = DATE_SUB(NOW(), INTERVAL ? DAY) \
             WHERE PrincipalID = ? AND FromID = ? AND Message = ?"
        ),
        Backend::Postgres => format!(
            "UPDATE \"{realm}\" SET \"TMStamp\" = CURRENT_TIMESTAMP - make_interval(days => $1) \
             WHERE \"PrincipalID\" = $2 AND \"FromID\" = $3 AND \"Message\" = $4"
        ),
    };
    let pool = store.pool();
    let result = match store.backend() {
        Backend::Sqlite => sqlx::query(&statement)
            .bind(format!("-{days} days"))
            .bind(principal.to_string())
            .bind(from.to_string())
            .bind(message)
            .execute(pool.sqlite().expect("sqlite pool"))
            .await
            .map(|done| done.rows_affected()),
        Backend::Mysql => sqlx::query(&statement)
            .bind(days)
            .bind(principal.to_string())
            .bind(from.to_string())
            .bind(message)
            .execute(pool.mysql().expect("mysql pool"))
            .await
            .map(|done| done.rows_affected()),
        Backend::Postgres => sqlx::query(&statement)
            .bind(days as i32)
            .bind(principal)
            .bind(from)
            .bind(message)
            .execute(pool.postgres().expect("postgres pool"))
            .await
            .map(|done| done.rows_affected()),
    };
    result.unwrap_or_else(|error| panic!("age the row: {error}"));
}

async fn send(app: &Router, path: &str, body: &str, shard: bool) -> (u16, String, Vec<u8>) {
    let mut builder = Request::builder().method("POST").uri(path);
    if shard {
        builder = builder.header("X-SecondLife-Shard", "fixture");
    }
    let response = app
        .clone()
        .oneshot(builder.body(Body::from(body.to_string())).expect("request"))
        .await
        .expect("response");
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let bytes = axum::body::to_bytes(response.into_body(), REPLY_BYTES)
        .await
        .expect("body");
    (status, content_type, bytes.to_vec())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit((byte >> 4) as u32, 16).unwrap_or('0'));
        out.push(char::from_digit((byte & 0x0f) as u32, 16).unwrap_or('0'));
    }
    out
}

fn store_form(to: &str, from: &str, message: &str) -> String {
    format!(
        "METHOD=STORE&ToAgentID={to}&FromAgentID={from}&FromAgentName=Sender&SessionID={from}\
         &RegionID={from}&Dialog=0&FromGroup=False&Offline=0&EstateID=0&Position=0,0,0\
         &Timestamp=1700000000&Message={message}"
    )
}

/// A stored document the pinned serializer would have written, for the rows a
/// test seeds directly.
fn readable_message() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <GridInstantMessage xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
         xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\
         <fromAgentID>{SENDER}</fromAgentID><fromAgentName>Sender</fromAgentName>\
         <toAgentID>{RECIPIENT}</toAgentID><dialog>0</dialog><fromGroup>false</fromGroup>\
         <message>hello</message><imSessionID>{SENDER}</imSessionID><offline>0</offline>\
         <Position><X>0</X><Y>0</Y><Z>0</Z></Position><binaryBucket />\
         <ParentEstateID>0</ParentEstateID><RegionID>{SENDER}</RegionID>\
         <timestamp>1700000000</timestamp><toAgentID>{RECIPIENT}</toAgentID>\
         </GridInstantMessage>"
    )
}

const FAILURE: &str =
    "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>False</RESULT>\n</ServerResponse>";

/// The tests that read the diagnostics counter hold this for their whole run, so
/// one test's hit cannot land between another test's two reads. It is taken
/// before any other lock in this module, so no test waits for this one while
/// holding a lock this one waits for.
static READOUT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// How many times one limit id has refused, from the counter the readout keeps.
///
/// The readout is process-global and several tests in this binary refuse the same
/// id, so asserting that the id appears in it passes on a neighbour's hit and
/// does not fail when this call's `refuse` is removed. The printed line is worse
/// than that: `ferroan_diag` prints one per id per `RATE_INTERVAL`, so a second
/// hit inside the minute counts and does not print, and a test reading the line
/// fails on its own when a neighbour went first. The counter moves on every hit,
/// printed or not.
fn refusals(id: &str) -> u64 {
    let needle = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&needle))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

// --- the service, the stores and the configuration -------------------------

#[tokio::test]
async fn a_recipient_at_the_cap_is_refused_with_the_pins_reason() {
    let world = sqlite_world(Some(1), &principals()).await;
    let (_status, _type, stored) = send(
        &world.app,
        "/offlineim",
        &store_form(RECIPIENT, SENDER, "first"),
        false,
    )
    .await;
    assert!(
        String::from_utf8_lossy(&stored).contains("<RESULT>True</RESULT>"),
        "{}",
        String::from_utf8_lossy(&stored)
    );

    let (_status, _type, refused) = send(
        &world.app,
        "/offlineim",
        &store_form(RECIPIENT, SENDER, "second"),
        false,
    )
    .await;
    let text = String::from_utf8_lossy(&refused).to_string();
    assert!(text.contains("<RESULT>False</RESULT>"), "{text}");
    assert!(
        text.contains(&format!("<REASON>{AT_CAP}</REASON>")),
        "{text}"
    );

    // The refusal leaves the set as it was.
    assert_eq!(
        world.store().count(uuid(RECIPIENT)).await.expect("count"),
        1
    );
    let held = world.store().get(uuid(RECIPIENT)).await.expect("get");
    assert_eq!(held.len(), 1);
    assert!(held[0].message.contains("<message>first</message>"));
    world.close().await;
}

#[tokio::test]
async fn a_get_reads_the_set_then_deletes_it_and_an_unreadable_row_holds_it() {
    let world = sqlite_world(Some(5), &principals()).await;
    let store = world.store();
    for principal in [RECIPIENT, OTHER] {
        store
            .store(&OfflineRow {
                principal_id: uuid(principal),
                from_id: uuid(SENDER),
                message: readable_message(),
            })
            .await
            .expect("store");
    }
    // One row the serializer cannot read, for the other principal.
    store
        .store(&OfflineRow {
            principal_id: uuid(OTHER),
            from_id: uuid(SENDER),
            message: "<GridInstantMessage".to_string(),
        })
        .await
        .expect("store the unreadable row");

    // A readable set is delivered, and only then deleted.
    let (_status, _type, bytes) = send(
        &world.app,
        "/offlineim",
        &format!("METHOD=GET&PrincipalID={RECIPIENT}"),
        false,
    )
    .await;
    let delivered = String::from_utf8_lossy(&bytes).to_string();
    assert!(delivered.contains("<RESULT type=\"List\">"), "{delivered}");
    assert!(
        delivered.contains("<Message>hello</Message>"),
        "{delivered}"
    );
    assert_eq!(store.count(uuid(RECIPIENT)).await.expect("count"), 0);

    // The unreadable set is not delivered and not deleted.
    let (_status, _type, bytes) = send(
        &world.app,
        "/offlineim",
        &format!("METHOD=GET&PrincipalID={OTHER}"),
        false,
    )
    .await;
    assert_eq!(String::from_utf8_lossy(&bytes), FAILURE);
    assert_eq!(store.count(uuid(OTHER)).await.expect("count"), 2);
    world.close().await;
}

#[tokio::test]
async fn a_row_past_the_message_cap_is_refused_and_reported() {
    let _readout = READOUT.lock().await;
    let world = sqlite_world(Some(5), &principals()).await;
    let store = world.store();
    // Not the cap, so the length the refusal carries is this row's own and not a
    // restatement of the bound.
    let long = MESSAGE_BYTE_CAP + 4096;
    store
        .store(&OfflineRow {
            principal_id: uuid(RECIPIENT),
            from_id: uuid(SENDER),
            message: "x".repeat(long),
        })
        .await
        .expect("store the long row");

    // The bound sits on the store read, before the text reaches the decoder, so
    // a row past the cap never becomes a `StoredMessage` and never reaches a
    // reply. The assertions below would pass on the decoder's own guard alone,
    // which leaves this one untested; a mutation that drops it has to fail here.
    let before = refusals(ferroan_diag::OFFLINEIM_MESSAGE_BYTES);
    let refusal = store
        .get(uuid(RECIPIENT))
        .await
        .expect_err("the store read a row past the cap");
    let StoreError::Message { cap, got } = &refusal else {
        panic!("{refusal:?} was not the message bound");
    };
    assert_eq!(
        *cap, MESSAGE_BYTE_CAP,
        "the bound was not the documented cap"
    );
    assert_eq!(
        *got, long,
        "the readout did not carry the length it refused"
    );

    let (_status, _type, bytes) = send(
        &world.app,
        "/offlineim",
        &format!("METHOD=GET&PrincipalID={RECIPIENT}"),
        false,
    )
    .await;
    assert_eq!(String::from_utf8_lossy(&bytes), FAILURE);
    // The bound reports through the diagnostics helper, and the row stays. Two
    // hits and not one: the read above and the read the refused `GET` makes.
    assert_eq!(
        refusals(ferroan_diag::OFFLINEIM_MESSAGE_BYTES),
        before + 2,
        "the refusal left no readout of its own"
    );
    assert_eq!(store.count(uuid(RECIPIENT)).await.expect("count"), 1);
    world.close().await;
}

/// `decode` bounds the text it is handed, not only the store read that feeds
/// it. The test above cannot see this guard, because `get` refuses the row
/// first, so a mutation that drops it would pass every other test in the module.
///
/// The readout assertion counts this call's own hit. Asserting only that the id
/// appears somewhere in the readout would pass on the hits the other tests in
/// this binary leave, including one that dropped this `refuse`.
#[tokio::test]
async fn the_decoder_refuses_an_over_long_document_itself() {
    let _readout = READOUT.lock().await;
    let before = refusals(ferroan_diag::OFFLINEIM_MESSAGE_BYTES);
    let error = decode(&"x".repeat(MESSAGE_BYTE_CAP + 1))
        .expect_err("the decoder parsed an over-long document");
    assert!(
        matches!(error, DecodeFailure::Document),
        "{error:?} was not the decoder's refusal"
    );
    assert_eq!(
        refusals(ferroan_diag::OFFLINEIM_MESSAGE_BYTES),
        before + 1,
        "the refusal left no readout of its own"
    );
}

/// A bare store over a copy of the committed schema, for a bound test that
/// needs the store and a second connection on the same file and no router.
async fn bare_store() -> (ferroan_testkit::TempDir, OfflineImStore, PathBuf) {
    let dir = ferroan_testkit::TempDir::new("ferroan-offlineim-bounds");
    let path = fixture_copy(dir.path());
    let pool = open_pool(&path).await;
    let store = OfflineImStore::new(pool, REALM).expect("store");
    (dir, store, path)
}

/// A principal holding more rows than `offlineim.rows` allows. The read asks for
/// one row more than the cap, so the refusal reports what the table held and not
/// the cap alone, and the rows stay for the two-week expiry to remove.
#[tokio::test]
async fn rows_past_the_cap_are_refused() {
    let _readout = READOUT.lock().await;
    let (_dir, store, path) = bare_store().await;
    let recipient = uuid(RECIPIENT);
    let past = MAX_ROWS + 1;

    // One statement rather than `past` round trips, which would make this the
    // slowest test in the suite. The CTE emits its anchor and one row per step,
    // so it seeds `past + 1` rows: the table holds one more than the `LIMIT`
    // returns, which is what tells the readout's real count apart from the cap
    // plus one a refusal that only looked at the stream would report.
    // `Pool` is not `Clone`, so the seed takes a second connection on the file.
    let sql = format!(
        "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < {past}) \
         REPLACE INTO `{REALM}` (`PrincipalID`,`FromID`,`Message`) \
         SELECT ?, ?, 'message ' || i FROM n"
    );
    let seeder = open_pool(&path).await;
    sqlx::query(&sql)
        .bind(RECIPIENT)
        .bind(SENDER)
        .execute(seeder.sqlite().expect("sqlite"))
        .await
        .expect("seed");
    seeder.closer().close().await;

    let before = refusals(ferroan_diag::OFFLINEIM_ROWS);
    let error = store.get(recipient).await.expect_err("past the cap");
    assert!(
        matches!(
            error,
            StoreError::Rows { cap, got } if cap == MAX_ROWS && got == past + 1
        ),
        "{error:?}"
    );
    assert_eq!(
        refusals(ferroan_diag::OFFLINEIM_ROWS),
        before + 1,
        "the refusal left no readout of its own"
    );
    assert_eq!(
        store.count(recipient).await.expect("count"),
        (past + 1) as i64,
        "the refusal removed rows"
    );
}

/// The pool holds `MAX_POOL_CONNECTIONS` connections and the read streams its
/// rows on one of them, while the refusal counts the table once more for the
/// readout. A stream that is still open holds its connection, so counting inside
/// the loop asks the pool for a second one while holding the first, and this many
/// concurrent over-cap reads run its eight out: each count waits out
/// `ACQUIRE_TIMEOUT` (10 s) and fails, which the refusal's own fallback turns
/// into the cap plus one, so the readout an operator gets says nothing about how
/// far past the bound the table is and every one of the reads costs ten seconds.
/// All of them return the refusal with the table's real count, and all of them
/// report it, once the stream is dropped before the count. The 60 s bound is a
/// backstop for a read that never returns at all; the run that tells the two
/// apart fails on the count below, in about the ten seconds the acquire waits.
#[tokio::test]
async fn concurrent_reads_past_the_cap_do_not_wait_on_each_other() {
    let _readout = READOUT.lock().await;
    let (_dir, store, path) = bare_store().await;
    let recipient = uuid(RECIPIENT);
    let past = MAX_ROWS + 1;

    let sql = format!(
        "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < {past}) \
         REPLACE INTO `{REALM}` (`PrincipalID`,`FromID`,`Message`) \
         SELECT ?, ?, 'message ' || i FROM n"
    );
    let seeder = open_pool(&path).await;
    sqlx::query(&sql)
        .bind(RECIPIENT)
        .bind(SENDER)
        .execute(seeder.sqlite().expect("sqlite"))
        .await
        .expect("seed");
    seeder.closer().close().await;

    let before = refusals(ferroan_diag::OFFLINEIM_ROWS);
    let reads = (0..ferroan_db::MAX_POOL_CONNECTIONS)
        .map(|_| store.get(recipient))
        .collect::<Vec<_>>();
    let results = tokio::time::timeout(
        Duration::from_secs(60),
        futures_util::future::join_all(reads),
    )
    .await
    .expect(
        "a read did not come back inside 60 s at all; this is the backstop for a \
         read that hangs, and the count below is what catches one that reports the \
         cap plus one because its count could not get a connection",
    );
    assert_eq!(results.len(), ferroan_db::MAX_POOL_CONNECTIONS as usize);
    for result in &results {
        assert!(
            matches!(
                result,
                Err(StoreError::Rows { cap, got }) if *cap == MAX_ROWS && *got == past + 1
            ),
            "{result:?}"
        );
    }
    assert_eq!(
        refusals(ferroan_diag::OFFLINEIM_ROWS),
        before + results.len() as u64,
        "every read left a readout of its own"
    );
}

/// The aggregate `offlineim.rows` and `offlineim.message-bytes` bound between
/// them neither: rows at the per-row cap cross `offlineim.get-bytes` in one more
/// row than fits under it, and the read refuses rather than build a reply from
/// all of them.
#[tokio::test]
async fn the_bytes_one_read_returns_are_bounded() {
    let _readout = READOUT.lock().await;
    let (_dir, store, path) = bare_store().await;
    let recipient = uuid(RECIPIENT);
    // Twelve rows at the per-row cap sit under the aggregate; the thirteenth
    // crosses it. The CTE emits its anchor and one row per step, so it seeds one
    // more than this and the table holds thirteen.
    let rows = (MAX_GET_BYTES / MESSAGE_BYTE_CAP) + 1;
    let total = (rows as u64) * (MESSAGE_BYTE_CAP as u64);

    // One string bound `rows` times through one statement, so this test holds
    // one copy of it rather than one per row.
    let huge = "x".repeat(MESSAGE_BYTE_CAP);
    let sql = format!(
        "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < {rows}) \
         REPLACE INTO `{REALM}` (`PrincipalID`,`FromID`,`Message`) SELECT ?, ?, ? FROM n"
    );
    let seeder = open_pool(&path).await;
    sqlx::query(&sql)
        .bind(RECIPIENT)
        .bind(SENDER)
        .bind(&huge)
        .execute(seeder.sqlite().expect("sqlite"))
        .await
        .expect("seed");
    seeder.closer().close().await;

    let before = refusals(ferroan_diag::OFFLINEIM_GET_BYTES);
    let error = store.get(recipient).await.expect_err("past the aggregate");
    assert!(
        matches!(
            error,
            StoreError::Bytes { cap, got } if cap == MAX_GET_BYTES && got as u64 == total
        ),
        "{error:?}"
    );
    assert_eq!(
        refusals(ferroan_diag::OFFLINEIM_GET_BYTES),
        before + 1,
        "the refusal left no readout of its own"
    );
    assert_eq!(
        store.count(recipient).await.expect("count"),
        (rows + 1) as i64,
        "the refusal removed rows"
    );
}

/// A `STORE` that would take one principal past the aggregate the read bounds.
///
/// `offlineim.get-bytes` sits on the read, and the write that fills a principal
/// is the only other thing that moves that number, so `store_message` refuses a
/// message that would cross it. Twelve rows at the per-row cap leave 4,194,304
/// bytes under the 64 MiB aggregate and the widest body the HTTP layer admits
/// writes 4,194,477 — 173 bytes more. A message that leaves the total under the
/// bound is still accepted, so the guard is on the total and not on the
/// principal being full. The pin reads every row and has no aggregate bound, so
/// what this reproduces is Ferroan's own two halves agreeing on one number and
/// not the reference.
#[tokio::test]
async fn a_store_past_the_aggregate_is_refused_before_it_writes() {
    let _readout = READOUT.lock().await;
    let world = sqlite_world(Some(25), &principals()).await;
    let Source::Sqlite(path) = &world.source else {
        panic!("this test seeds a SQLite file");
    };
    let recipient = uuid(RECIPIENT);

    // Twelve rows at the per-row cap in one statement, as the read's own bound
    // test does. They are written straight into the table because no admitted
    // request can produce twelve of them: the widest one writes 4,194,477 bytes.
    let huge = "x".repeat(MESSAGE_BYTE_CAP);
    // The CTE emits its anchor and one row per step, so `i < 11` seeds twelve.
    let steps = 11i64;
    let seeded = steps + 1;
    let sql = format!(
        "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < {steps}) \
         REPLACE INTO `{REALM}` (`PrincipalID`,`FromID`,`Message`) SELECT ?, ?, ? FROM n"
    );
    let seeder = open_pool(path).await;
    sqlx::query(&sql)
        .bind(RECIPIENT)
        .bind(SENDER)
        .bind(&huge)
        .execute(seeder.sqlite().expect("sqlite"))
        .await
        .expect("seed");
    seeder.closer().close().await;
    assert_eq!(
        world
            .store()
            .stored_bytes(recipient)
            .await
            .expect("the seeded total"),
        seeded * MESSAGE_BYTE_CAP as i64,
        "the seed did not land"
    );

    // The widest admitted body crosses the aggregate by 173 bytes, and is
    // refused before it is written, on the id the read reports.
    let head = format!("METHOD=STORE&FromAgentID={SENDER}&ToAgentID={RECIPIENT}&Message=");
    let body = format!(
        "{head}{}",
        "<".repeat(ferroan_http::MAX_QUERY_BYTES - head.len())
    );
    let before = refusals(ferroan_diag::OFFLINEIM_GET_BYTES);
    let (status, _content_type, bytes) = send(&world.app, "/offlineim", &body, false).await;
    assert_eq!(status, 200);
    assert_eq!(
        String::from_utf8_lossy(&bytes).to_string(),
        FAILURE,
        "a store past the aggregate wrote a row"
    );
    assert_eq!(
        refusals(ferroan_diag::OFFLINEIM_GET_BYTES),
        before + 1,
        "the refusal left no readout of its own"
    );
    assert_eq!(
        world.store().count(recipient).await.expect("count"),
        seeded,
        "the refusal wrote a row"
    );

    // A message that leaves the total under the bound is still accepted.
    let (status, _content_type, bytes) = send(
        &world.app,
        "/offlineim",
        &format!("METHOD=STORE&FromAgentID={SENDER}&ToAgentID={RECIPIENT}&Message=one more"),
        false,
    )
    .await;
    assert_eq!(status, 200);
    assert!(
        String::from_utf8_lossy(&bytes).contains("<RESULT>True</RESULT>"),
        "a store inside the aggregate was refused"
    );
    assert_eq!(
        world.store().count(recipient).await.expect("count"),
        seeded + 1,
        "the accepted store wrote no row"
    );
    world.close().await;
}

/// The widest body the HTTP layer admits, through the router and back.
///
/// Four times the request bound was this cap before the measurement, and that
/// body writes past it: a request the layer admits has to be a row this service
/// stores and reads back, because a row it stores and then refuses on every read
/// holds that principal's whole set until the two-week expiry removes it, and
/// `GetMessages` decodes every row before it deletes any.
#[tokio::test]
async fn the_widest_admitted_body_is_stored_and_read_back() {
    let world = sqlite_world(Some(25), &principals()).await;
    let head = format!("METHOD=STORE&FromAgentID={SENDER}&ToAgentID={RECIPIENT}&Message=");
    let padding = "<".repeat(ferroan_http::MAX_QUERY_BYTES - head.len());
    let body = format!("{head}{padding}");
    assert_eq!(body.len(), ferroan_http::MAX_QUERY_BYTES);

    let (status, _content_type, stored) = send(&world.app, "/offlineim", &body, false).await;
    assert_eq!(status, 200);
    let text = String::from_utf8_lossy(&stored).to_string();
    assert!(text.contains("<RESULT>True</RESULT>"), "{text}");

    // The row it wrote is inside the read bound, and the reader reads it back to
    // the text the form carried.
    let held = world.store().get(uuid(RECIPIENT)).await.expect("get");
    assert_eq!(held.len(), 1);
    assert!(
        held[0].message.len() <= MESSAGE_BYTE_CAP,
        "the widest admitted body writes {} bytes, past the {MESSAGE_BYTE_CAP} byte cap",
        held[0].message.len()
    );
    assert_eq!(
        decode(&held[0].message)
            .expect("the reader read it back")
            .message,
        padding
    );

    // And the GET that reads the set back answers instead of refusing.
    let (_status, _content_type, bytes) = send(
        &world.app,
        "/offlineim",
        &format!("METHOD=GET&PrincipalID={RECIPIENT}"),
        false,
    )
    .await;
    let delivered = String::from_utf8_lossy(&bytes).to_string();
    assert!(
        delivered.contains("<RESULT type=\"List\">"),
        "the widest admitted body's set was not delivered"
    );
    assert_eq!(
        world.store().count(uuid(RECIPIENT)).await.expect("count"),
        0
    );
    world.close().await;
}

/// A `STORE` whose document is past the cap. No body the HTTP layer admits
/// reaches it, which is what the test above measures, so the guard sits on the
/// service: the writer's own length is checked before the write, and a document
/// past the cap is never in the table for a later read to refuse.
#[tokio::test]
async fn a_store_past_the_cap_is_refused_before_it_writes() {
    let _readout = READOUT.lock().await;
    let world = sqlite_world(Some(25), &principals()).await;
    let im = StoredMessage {
        from_agent_id: uuid(SENDER),
        to_agent_id: uuid(RECIPIENT),
        message: "x".repeat(MESSAGE_BYTE_CAP),
        ..Default::default()
    };
    let written = encode(&im)
        .expect("the writer wrote the widest admitted document")
        .len();
    assert!(
        written > MESSAGE_BYTE_CAP,
        "the writer produced {written} bytes, inside the cap"
    );

    let before = refusals(ferroan_diag::OFFLINEIM_MESSAGE_BYTES);
    let error = world
        .service()
        .store_message(&im)
        .await
        .expect_err("the service wrote a document past the cap");
    let ServiceError::Store(StoreError::Message { cap, got }) = &error else {
        panic!("{error:?} was not the message bound");
    };
    assert_eq!(*cap, MESSAGE_BYTE_CAP);
    assert_eq!(*got, written);
    assert_eq!(
        refusals(ferroan_diag::OFFLINEIM_MESSAGE_BYTES),
        before + 1,
        "the refusal left no readout of its own"
    );
    assert_eq!(
        world.store().count(uuid(RECIPIENT)).await.expect("count"),
        0,
        "the refusal wrote a row"
    );
    world.close().await;
}

/// One store, for the concurrent pair below.
async fn one_store(
    world: &World,
    from: u128,
    to: Uuid,
    index: u128,
) -> Result<(bool, String), ServiceError> {
    let im = StoredMessage {
        from_agent_id: Uuid::from_u128(from),
        to_agent_id: to,
        message: format!("concurrent {index}"),
        ..Default::default()
    };
    world.service().store_message(&im).await
}

/// The cap and the aggregate bound are each read from the database and compared
/// before the row is written, so two stores to one principal that run at the same
/// time each read the same held total and each pass, and the pair takes the
/// principal past a bound this service then refuses on every read. `store_message`
/// holds one lock across the count, the encode, both bounds and the write, so this
/// seeds one under a cap of four, fires eight stores at it at once and requires
/// exactly one to be accepted and the table to hold four rows. A check-then-act
/// without the lock accepts all eight and holds eleven, which is what makes this
/// the test that tells the two apart.
#[tokio::test]
async fn concurrent_stores_to_one_principal_are_accepted_one_at_a_time() {
    let world = sqlite_world(Some(4), &principals()).await;
    let recipient = uuid(RECIPIENT);
    for index in 0..3u128 {
        let im = StoredMessage {
            from_agent_id: Uuid::from_u128(index + 1),
            to_agent_id: recipient,
            message: format!("seed {index}"),
            ..Default::default()
        };
        let (stored, reason) = world
            .service()
            .store_message(&im)
            .await
            .expect("a seeded store failed");
        assert!(stored, "seed {index} was refused: {reason}");
    }
    assert_eq!(world.store().count(recipient).await.expect("count"), 3);

    let writes = (0..8u128)
        .map(|index| one_store(&world, 1000 + index, recipient, index))
        .collect::<Vec<_>>();
    let results = tokio::time::timeout(
        Duration::from_secs(60),
        futures_util::future::join_all(writes),
    )
    .await
    .expect("a store did not come back inside 60 s; the lock is the only thing that can hold one");
    let accepted = results
        .iter()
        .filter(|result| matches!(result, Ok((true, _))))
        .count();
    assert_eq!(accepted, 1, "{results:?}");
    for result in &results {
        let (stored, reason) = result.as_ref().expect("a store failed");
        assert!(*stored || reason == AT_CAP, "{result:?}");
    }
    assert_eq!(
        world.store().count(recipient).await.expect("count"),
        4,
        "the bound was passed"
    );
    world.close().await;
}

/// `fixtures/offlineim/parsers.json`, the verdicts the pinned runtime gave each
/// input. `message.rs` replays the parser lists beside its parsers; this module
/// reads the identifier one to drive the store path with.
fn parsers() -> serde_json::Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/offlineim/parsers.json");
    let text = std::fs::read_to_string(&path).expect("parsers fixture");
    let document: serde_json::Value = serde_json::from_str(&text).expect("parsers json");
    assert_eq!(
        document["pin"].as_str().expect("pin"),
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION
    );
    document["parsers"].clone()
}

/// Percent-encode one recorded input for a form body, so what the parser decodes
/// is the text the pin was asked about and not a delimiter of the form.
fn form_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The store-side identifier grammar, end to end.
///
/// `guid_matches_the_pin` in `message.rs` checks `parse_guid` against the
/// recorded verdicts. This checks that `METHOD=STORE` runs that parser and not
/// the narrower one the `GET` and `DELETE` handlers run: the two are not the same
/// call, `OfflineIMServiceRobustConnector.cs` 122 reaching
/// `OfflineIMDataUtils.GridInstantMessage`, whose four id fields are
/// `new Guid(string)` (`IOfflineIMService.cs` 59, 70, 87 and 93), while the
/// handlers run OpenMetaverse's `new UUID(string)`, which refuses the braces and
/// the parentheses that `Guid` takes. Every recorded `STORE` step carries a
/// hyphenated id, which both readers accept, so a store wired to the wrong one
/// would pass the fixture and the unit and fail here. Each case takes its
/// expected outcome from `fixtures/offlineim/parsers.json`, recorded from the
/// pinned runtime, and an accepted one is checked in the stored document and not
/// only in the reply.
#[tokio::test]
async fn the_store_reads_the_identifier_grammar_the_pin_records() {
    let _readout = READOUT.lock().await;
    let world = sqlite_world(Some(25), &principals()).await;
    let document = parsers();
    let cases = document["guid"].as_array().expect("guid cases");
    let mut stored = Vec::new();
    let mut accepted = 0usize;
    let mut refused = 0usize;
    let mut apart = 0usize;
    for (index, case) in cases.iter().enumerate() {
        let input = case["input"]
            .as_str()
            .unwrap_or_else(|| panic!("case {index} records no input"));
        let verdict = case["parsed"].as_str();
        // What the reader the `GET` path runs would make of the same text: the
        // cases where the two differ are the ones that tell the two paths apart.
        if verdict.is_some() && uuid_text::parse(input).is_none() {
            apart += 1;
        }
        let body = format!(
            "METHOD=STORE&FromAgentID={SENDER}&ToAgentID={}",
            form_encode(input)
        );
        let (status, _content_type, bytes) = send(&world.app, "/offlineim", &body, false).await;
        assert_eq!(status, 200, "case {index} {input:?}");
        let text = String::from_utf8_lossy(&bytes).to_string();
        match verdict {
            Some(expected) => {
                assert!(
                    text.contains("<RESULT>True</RESULT>"),
                    "case {index} {input:?}: the pin read it as {expected} and the store answered {text}"
                );
                stored.push(expected.to_string());
                accepted += 1;
            }
            None => {
                assert_eq!(
                    text, FAILURE,
                    "case {index} {input:?}: the pin threw FormatException and the store answered {text}"
                );
                refused += 1;
            }
        }
    }
    assert!(
        accepted > 0 && refused > 0,
        "the recording covers one outcome"
    );
    // The braces and the parentheses, which only `new Guid(string)` reads.
    assert!(
        apart >= 2,
        "only {apart} recorded ids the store reads and the GET path refuses"
    );

    // Every accepted id landed under the canonical spelling the pin recorded, in
    // the stored document and not only in the reply. The recorded inputs spell
    // three ids eight, two and one ways, so the rows are read once per distinct
    // id and there is one row per accepted request.
    let mut seen: Vec<String> = Vec::new();
    let mut held = Vec::new();
    for expected in &stored {
        if seen.iter().any(|id| id == expected) {
            continue;
        }
        seen.push(expected.clone());
        let principal = Uuid::parse_str(expected).expect("a recorded canonical id");
        held.extend(world.store().get(principal).await.expect("get"));
    }
    assert_eq!(held.len(), accepted, "one row per accepted id");
    for expected in &stored {
        assert!(
            held.iter().any(|row| row
                .message
                .contains(&format!("<toAgentID>{expected}</toAgentID>"))),
            "{expected} is not in the stored documents"
        );
    }
    world.close().await;
}

/// A `STORE` whose text holds a character XML 1.0 does not allow, for every text
/// `fixtures/offlineim/parsers.json` records the pinned writer refusing.
///
/// `XmlWriterSettings.CheckCharacters` defaults to true and the pin sets only the
/// encoding on it (`OfflineIMService.cs` 138-141), so the writer throws inside
/// `XmlSerializer.Serialize` — the call `StoreMessage` makes at line 143 — and
/// the exception reaches `OfflineIMServicePostHandler.ProcessRequest`'s outer
/// catch (`OfflineIMServiceRobustConnector.cs` 84-113), which answers
/// `FailureResult()` and stores nothing. The four `service` fixtures carry no
/// step that reaches that path, so the `writer` group records it instead: the
/// code points, the two fields, and the exception each one throws.
#[tokio::test]
async fn the_store_refuses_a_character_xml_does_not_allow() {
    let _readout = READOUT.lock().await;
    let world = sqlite_world(Some(25), &principals()).await;
    let mut refused = 0;
    let document = parsers();
    for case in document["writer"].as_array().expect("writer cases") {
        if case.get("written").is_some() {
            continue;
        }
        refused += 1;
        let (field, input) = store_field(case);
        let body = format!(
            "METHOD=STORE&FromAgentID={SENDER}&ToAgentID={RECIPIENT}&{field}={}",
            form_encode(input)
        );
        let (status, _content_type, bytes) = send(&world.app, "/offlineim", &body, false).await;
        assert_eq!(status, 200, "{field} {input:?}");
        assert_eq!(
            String::from_utf8_lossy(&bytes).to_string(),
            FAILURE,
            "{field} {input:?}: the pin threw {} and the store answered otherwise",
            case["error"]
                .as_str()
                .expect("a refusal with no exception name")
        );
    }
    assert!(
        refused >= 20,
        "the recording covers {refused} refusals, not the production's edges"
    );
    assert_eq!(
        world.store().count(uuid(RECIPIENT)).await.expect("count"),
        0,
        "a refused text wrote a row"
    );
    world.close().await;
}

/// The line end the same writer normalizes, for every text the recording shows it
/// normalizing: a lone CR and a CRLF pair each come out as one LF, so the stored
/// document never holds `&#13;`, which is what this port wrote before the rule was
/// recorded. The whole recorded range is checked against `encode` by
/// `the_writer_matches_the_pin` in `message.rs`; this drives the line ends through
/// the router and reads them back out of the row.
#[tokio::test]
async fn the_store_writes_one_line_feed_for_a_line_end() {
    let _readout = READOUT.lock().await;
    let world = sqlite_world(Some(25), &principals()).await;
    let mut normalized = 0;
    let document = parsers();
    for case in document["writer"].as_array().expect("writer cases") {
        let Some(written) = case["written"].as_str() else {
            continue;
        };
        let input = case["input"].as_str().expect("input");
        if !input.contains('\r') {
            continue;
        }
        normalized += 1;
        let (field, _) = store_field(case);
        let body = format!(
            "METHOD=STORE&FromAgentID={SENDER}&ToAgentID={RECIPIENT}&{field}={}",
            form_encode(input)
        );
        let (status, _content_type, bytes) = send(&world.app, "/offlineim", &body, false).await;
        assert_eq!(status, 200, "{input:?}");
        let text = String::from_utf8_lossy(&bytes).to_string();
        assert!(
            text.contains("<RESULT>True</RESULT>"),
            "{input:?}: the pin wrote it and the store answered {text}"
        );
        let held = world.store().get(uuid(RECIPIENT)).await.expect("get");
        let element = case["field"].as_str().expect("field");
        let matching = held
            .iter()
            .filter(|row| element_of(&row.message, element) == Some(written))
            .count();
        assert_eq!(
            matching,
            1,
            "{input:?} was stored as {:?}, not <{element}>{written}</{element}>",
            held.iter().map(|row| &row.message).collect::<Vec<_>>()
        );
        assert!(
            !held.iter().any(|row| row.message.contains("&#13;")),
            "{input:?} was stored with an escape the pinned writer never emits"
        );
    }
    assert!(
        normalized >= 4,
        "the recording covers {normalized} line ends, not a lone CR and a CRLF pair"
    );
    world.close().await;
}

/// A `GET` whose `PrincipalID` is present but is not a text.
///
/// `HandleGet` (`OfflineIMServiceRobustConnector.cs` 142–146) answers
/// `NullResult` only when the key is absent, and a `PrincipalID[]` term parses to
/// a list under the bare name, so the key is present: the pin reaches
/// `new UUID(request["PrincipalID"].ToString())`, which throws into the
/// handler's catch and answers the failure document. `HandleDelete` has the same
/// shape and already answered it, because an absent key is the failure document
/// there too; only the `GET` folded the two cases together. No recorded step
/// reaches it — the four fixtures carry `get without principal` and
/// `get bad principal`, both scalar — so this is a Rust test and the pin's own
/// lines are the evidence.
#[tokio::test]
async fn a_get_whose_principal_is_present_and_not_a_text_is_the_failure_document() {
    let _readout = READOUT.lock().await;
    let world = sqlite_world(Some(25), &principals()).await;
    for body in [
        format!("METHOD=GET&PrincipalID[]={RECIPIENT}"),
        format!("METHOD=GET&PrincipalID[]={RECIPIENT}&PrincipalID[]={OTHER}"),
        format!("METHOD=DELETE&UserID[]={SENDER}"),
    ] {
        let (status, _content_type, bytes) = send(&world.app, "/offlineim", &body, false).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            String::from_utf8_lossy(&bytes).to_string(),
            FAILURE,
            "{body} did not answer the failure document the pin answers"
        );
    }
    // The absent key is still the NULL result, and a hyphenated id still reads,
    // so the distinction above is the list's and not a refusal of the route.
    let (_status, _content_type, bytes) = send(&world.app, "/offlineim", "METHOD=GET", false).await;
    let text = String::from_utf8_lossy(&bytes).to_string();
    assert!(
        text.contains("<RESULT>NULL</RESULT>") && text.contains("Bad network data"),
        "an absent PrincipalID answered {text}"
    );
    world.close().await;
}

/// One recorded writer case as the `STORE` form carries it: the form key the
/// connector reads, which is the element's name with its first letter capitalized
/// and is matched ordinally, and the input text.
fn store_field(case: &serde_json::Value) -> (&'static str, &str) {
    let input = case["input"].as_str().expect("input");
    match case["field"].as_str().expect("field") {
        "message" => ("Message", input),
        "fromAgentName" => ("FromAgentName", input),
        other => panic!("{other:?} is not a field a STORE form carries text in"),
    }
}

/// The text one element of a stored document holds, and `None` when the document
/// writes it self-closing or not at all.
fn element_of<'a>(document: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let at = document.find(&open)? + open.len();
    let close = format!("</{name}>");
    let end = document[at..].find(&close)? + at;
    Some(&document[at..end])
}

#[tokio::test]
async fn delete_old_removes_only_the_aged_rows() {
    let world = sqlite_world(Some(5), &principals()).await;
    let store = world.store();
    for (principal, days) in [(OTHER, 15i64), (RECIPIENT, 13)] {
        store
            .store(&OfflineRow {
                principal_id: uuid(principal),
                from_id: uuid(SENDER),
                message: readable_message(),
            })
            .await
            .expect("store");
        age(
            store,
            uuid(principal),
            uuid(SENDER),
            &readable_message(),
            days,
        )
        .await;
    }
    assert_eq!(world.service().delete_old().await.expect("delete old"), 1);
    assert_eq!(store.count(uuid(OTHER)).await.expect("count"), 0);
    assert_eq!(store.count(uuid(RECIPIENT)).await.expect("count"), 1);
    world.close().await;
}

#[tokio::test]
async fn the_process_runs_the_expiry_once() {
    // The flag is process-wide, so this test holds the lock every other open
    // takes for its whole run: an open from another test between the reset and
    // the first one below would consume this one's expiry.
    let _guard = OPEN.lock().await;
    let dir = ferroan_testkit::TempDir::new("ferroan-offlineim-once");
    let path = fixture_copy(dir.path());
    let ini = sqlite_ini(&path, None);
    reset_delete_old();

    // The first open of the process runs the two-week expiry.
    seed_aged(&path, 15).await;
    let first = open_world_locked(&ini).await;
    assert_eq!(
        count_of(&first, RECIPIENT).await,
        0,
        "the first open did not expire"
    );

    // A second aged row and a second open: the pin's static flag says no.
    seed_aged(&path, 15).await;
    let second = open_world_locked(&ini).await;
    assert_eq!(
        count_of(&second, RECIPIENT).await,
        1,
        "the expiry ran on every open"
    );

    // Cleared, as a new process would be, and it runs again.
    reset_delete_old();
    let third = open_world_locked(&ini).await;
    assert_eq!(count_of(&third, RECIPIENT).await, 0);

    first.closer().close().await;
    second.closer().close().await;
    third.closer().close().await;
    drop(dir);
}

/// Write an aged row without opening a service, so the expiry flag above is the
/// only thing the opens can change.
async fn seed_aged(path: &Path, days: i64) {
    let pool = ferroan_db::open_sqlite_file(path, &["IM_Store"])
        .await
        .expect("connect");
    sqlx::query(
        "INSERT INTO im_offline (PrincipalID, FromID, Message, TMStamp) \
         VALUES (?, ?, ?, datetime('now', ?))",
    )
    .bind(RECIPIENT)
    .bind(SENDER)
    .bind(readable_message())
    .bind(format!("-{days} days"))
    .execute(pool.sqlite().expect("sqlite pool"))
    .await
    .expect("seed the aged row");
    pool.closer().close().await;
}

async fn count_of(http: &OfflineImHttp, principal: &str) -> i64 {
    http.service()
        .store()
        .count(uuid(principal))
        .await
        .expect("count")
}

/// The PostgreSQL comparison has to be a real one. Two replies holding the same
/// entries in another order compare equal, one holding another entry does not,
/// and a reply with no list entry comes back unchanged. A comparison that
/// quietly stopped sorting — passing hex where the helper looks for `<im-`, say,
/// so it returns its input — would pass the whole PostgreSQL replay on whatever
/// order the store happened to return, and would fail here instead.
#[test]
fn the_set_comparison_sorts_entries_and_nothing_else() {
    let reply = |texts: &[&str]| {
        let mut out = String::from("<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\">");
        for (index, entry) in texts.iter().enumerate() {
            out.push_str(&format!(
                "<im-{index} type=\"List\"><Message>{entry}</Message><Position>\
                 &lt;0, 0, 0&gt;</Position></im-{index}>"
            ));
        }
        out.push_str("</RESULT></ServerResponse>");
        out
    };
    let one = reply(&["third", "one too many"]);
    let swapped = reply(&["one too many", "third"]);
    let changed = reply(&["third", "one too few"]);

    assert_eq!(canonical(&one), canonical(&one));
    assert_eq!(
        canonical(&one),
        canonical(&swapped),
        "the same entries in another order must compare equal"
    );
    assert_ne!(
        canonical(&one),
        canonical(&changed),
        "a different entry must not compare equal"
    );

    let plain = "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"String\">one</RESULT></ServerResponse>";
    assert_eq!(canonical(plain), plain, "a reply with no list entry");
    assert_ne!(
        canonical(plain),
        canonical(&plain.replace(">one<", ">two<")),
        "a reply with no list entry still compares exactly"
    );
}

#[test]
fn a_realm_is_a_table_name_and_must_be_one() {
    for realm in ["im_offline", "im_other", "IM2", "_realm"] {
        assert!(crate::sql_ident(realm), "{realm} was refused");
    }
    let long = "r".repeat(65);
    for realm in [
        "",
        "im offline",
        "1realm",
        "im-offline",
        "im_offline; drop table im_offline",
        long.as_str(),
    ] {
        assert!(!crate::sql_ident(realm), "{realm:?} was accepted");
    }
}

/// The connector list decides whether `POST /offlineim` is served. Every ini
/// shape here is one `GridServer.ini.example` can have: the stock file carries
/// `[ServiceList]` with fourteen other connectors and leaves the offline IM one
/// commented (`GridServer.ini.example` 130), so `[Messaging]` alone does not
/// publish the route there, while an ini with no connector list at all does.
#[test]
fn only_a_connector_list_naming_the_connector_publishes_the_route() {
    // The text `GridServer.ini.example` 130 names, written out here so the test
    // does not read it back from the implementation.
    const BARE: &str = "OpenSim.Addons.OfflineIM.dll:OfflineIMServiceRobustConnector";
    const OTHER_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:AssetServiceConnector";

    /// The listener `[Network] port` names in every ini below, which is where
    /// an entry with no port of its own — and an entry on port `0` — is served.
    const LISTEN_PORT: u16 = 9000;

    /// Where the route is served and the section it reads, or `None` when the
    /// connector is not served at all.
    fn route(config: &Config) -> Option<(u16, String)> {
        let selection = OfflineImHttp::selected(config, LISTEN_PORT)
            .expect("every ini here names a module the connector reads");
        match selection {
            Selection::Serve { port, section } => Some((port, section)),
            Selection::Off => None,
        }
    }

    /// The shape every entry that names the connector has: the listener
    /// `[Network] port` names, and the section the connector reads. The section
    /// is written out here and not read back from the implementation.
    fn here() -> Option<(u16, String)> {
        Some((LISTEN_PORT, "Messaging".to_owned()))
    }

    /// Resolve the `${Const|...}` tokens the shipped file writes its port
    /// prefixes with, the way [`ferroan_config::GridLoad`] does before a
    /// service reads the config. The pin's loader sees the resolved number and
    /// hands `Convert.ToUInt32` that, not the token.
    fn expanded(ini: &str) -> Config {
        let mut config = Config::parse(ini).expect("ini");
        config.expand().expect("the tokens resolve");
        config
    }

    // A list that names it, however it is written: alone, behind the port prefix
    // the stock file puts in front of every entry, quoted, among other
    // connectors, or separated by a comma, a space or a tab.
    for list in [
        BARE,
        &format!("${{Const|PrivatePort}}/{BARE}"),
        &format!("\"{BARE}\""),
        &format!("{OTHER_CONNECTOR}, ${{Const|PrivatePort}}/{BARE}"),
        &format!("${{Const|PrivatePort}}/{OTHER_CONNECTOR} {BARE}"),
        &format!("{OTHER_CONNECTOR}\t{BARE}"),
    ] {
        let config = expanded(&format!(
            "[Const]\nPrivatePort = {LISTEN_PORT}\n\
             [Startup]\nServiceConnectors = {list}\n[Messaging]\nRealm = im_offline\n"
        ));
        assert_eq!(
            route(&config),
            here(),
            "{list:?} names the connector and the route was refused"
        );
    }

    // `[ServiceList]` is appended to `[Startup] ServiceConnectors` by the pin's
    // loader, so it names the connector on its own or beside a list that does
    // not. This is the case a rule that reads `[Startup]` alone gets wrong. Each
    // ini carries `[Messaging]` too: a listed connector whose section is absent
    // is refused, as the pin refuses one it cannot load.
    for (ini, expected) in [
        (
            format!(
                "[Const]\nPrivatePort = {LISTEN_PORT}\n\
                 [Startup]\nServiceConnectors = {OTHER_CONNECTOR}\n\
                 [ServiceList]\nOfflineIMServiceConnector = ${{Const|PrivatePort}}/{BARE}\n\
                 [Messaging]\nRealm = im_offline\n"
            ),
            here(),
        ),
        (
            format!(
                "[ServiceList]\nOfflineIMServiceConnector = {BARE}\n\
                 [Messaging]\nRealm = im_offline\n"
            ),
            here(),
        ),
        // The third names a different connector, so the route is not served.
        (
            "[ServiceList]\nVoiceConnector = 8004/OpenSim.Server.Handlers.dll:FreeswitchServerConnector\n"
                .to_string(),
            None,
        ),
    ] {
        let config = expanded(&ini);
        assert_eq!(route(&config), expected, "{ini:?} was answered with the wrong verdict");
    }

    // The stock grid file: two lists, the offline IM connector commented out in
    // the second, and `[Messaging]` present. The section alone does not publish
    // the route, and the comment is not a list entry.
    let stock = expanded(
        "[Const]\nPrivatePort = 9000\n\
         [Startup]\nServiceConnectors = ${Const|PrivatePort}/OpenSim.Server.Handlers.dll:GridServiceConnector\n\
         [ServiceList]\n\
         ;; Uncomment this if you want offline IM to work\n\
         ; OfflineIMServiceConnector = \"${Const|PrivatePort}/OpenSim.Addons.OfflineIM.dll:OfflineIMServiceRobustConnector\"\n\
         AssetServiceConnector = \"${Const|PrivatePort}/OpenSim.Server.Handlers.dll:AssetServiceConnector\"\n\
         [Messaging]\nOfflineIMService = \"OpenSim.Addons.OfflineIM.dll:OfflineIMService\"\n\
         [Network]\nport = 9000\n",
    );
    assert_eq!(
        route(&stock),
        None,
        "the commented connector published the route"
    );

    // No connector list at all: the `[Messaging]` section alone publishes it, as
    // it does for the appearance and XBakes connectors, and with no section and
    // no list it publishes nothing.
    for (ini, expected) in [
        ("[Messaging]\nRealm = im_offline\n".to_string(), here()),
        ("[Network]\nport = 9000\n".to_string(), None),
        ("[Messaging]\nMaxOfflineIMs = many\n".to_string(), here()),
    ] {
        let config = expanded(&ini);
        assert_eq!(
            route(&config),
            expected,
            "{ini:?} was answered with the wrong verdict"
        );
    }
}

#[tokio::test]
async fn a_realm_that_is_not_an_identifier_never_reaches_a_statement() {
    let dir = ferroan_testkit::TempDir::new("ferroan-offlineim-realm");
    let path = fixture_copy(dir.path());
    let connection = format!("Data Source={};Version=3", path.display());
    let pool = Pool::connect(Backend::Sqlite, &connection)
        .await
        .expect("connect");
    let error = OfflineImStore::new(pool, "im_offline; drop table im_offline")
        .err()
        .expect("the realm was accepted");
    assert!(matches!(error, StoreError::Realm), "{error}");
    drop(dir);
}

#[tokio::test]
async fn the_configuration_reads_the_keys_the_pin_reads() {
    let dir = ferroan_testkit::TempDir::new("ferroan-offlineim-config");
    let path = fixture_copy(dir.path());
    let connection = format!("Data Source={};Version=3", path.display());

    // No StorageProvider is the pin's "No StorageProvider configured".
    let empty = Config::parse("[DatabaseService]\nConnectionString = x\n").expect("ini");
    let error = OfflineImHttp::open(&empty)
        .await
        .err()
        .expect("empty provider");
    assert!(error.to_string().contains("No StorageProvider"), "{error}");

    // A provider this build does not open is named, not ignored.
    let unknown = Config::parse(&format!(
        "[DatabaseService]\nStorageProvider = OpenSim.Data.UserFunctions.dll\nConnectionString = {connection}\n"
    ))
    .expect("ini");
    let error = OfflineImHttp::open(&unknown)
        .await
        .err()
        .expect("unknown provider");
    assert!(
        error.to_string().contains("SQLite, MySQL and PostgreSQL"),
        "{error}"
    );

    // An empty provider is the pin's own words, and an empty connection string
    // refuses to start rather than opening a database the pin would have to
    // guess at.
    let no_connection =
        Config::parse("[DatabaseService]\nStorageProvider = OpenSim.Data.SQLite.dll\n")
            .expect("ini");
    let error = OfflineImHttp::open(&no_connection)
        .await
        .err()
        .expect("empty connection string");
    assert!(error.to_string().contains("ConnectionString"), "{error}");

    // MaxOfflineIMs is read from [Messaging] alone, and a value that is not a
    // whole number refuses to start rather than falling back to the default.
    let bad_cap = Config::parse(&format!(
        "[DatabaseService]\nStorageProvider = OpenSim.Data.SQLite.dll\nConnectionString = {connection}\n\
         [Messaging]\nMaxOfflineIMs = many\n"
    ))
    .expect("ini");
    let error = OfflineImHttp::open(&bad_cap).await.err().expect("bad cap");
    assert!(error.to_string().contains("whole number"), "{error}");

    // The cap is read against the bound one `METHOD=GET` puts on a set, and the
    // cap is what refuses first: both cases below carry a provider this build
    // does not open, so the one above `MAX_ROWS` answers with the cap and the one
    // at it answers with the provider. A cap above the bound would admit writes
    // no read could deliver, and since `GetMessages` decodes the whole set before
    // it deletes any, those rows would stay until the two-week expiry removed
    // them — the state the per-row write guard exists to prevent, reached through
    // the configuration instead of through a document.
    let capped = |cap: &str| {
        format!(
            "[DatabaseService]\nStorageProvider = OpenSim.Data.UserFunctions.dll\n\
             ConnectionString = {connection}\n[Messaging]\nMaxOfflineIMs = {cap}\n"
        )
    };
    let over_cap = Config::parse(&capped(&(MAX_ROWS + 1).to_string())).expect("ini");
    let error = OfflineImHttp::open(&over_cap)
        .await
        .err()
        .expect("a cap above the read bound");
    assert!(
        error.to_string().contains("above the"),
        "{error} did not name the read bound"
    );
    assert!(
        error.to_string().contains(&MAX_ROWS.to_string()),
        "{error} did not carry the bound it refused"
    );
    let at_cap = Config::parse(&capped(&MAX_ROWS.to_string())).expect("ini");
    let error = OfflineImHttp::open(&at_cap)
        .await
        .err()
        .expect("a cap at the read bound");
    assert!(
        error.to_string().contains("SQLite, MySQL and PostgreSQL"),
        "a cap at the read bound was refused as if it were above it: {error}"
    );

    // [Messaging] overrides [DatabaseService]: the section names a provider this
    // build opens and the override names one it does not, so the override took
    // and the service refused to start rather than falling back to the section
    // it replaced. The pin gets here through `LoadPlugin`, which returns null
    // for a module it cannot load.
    let overridden = Config::parse(&format!(
        "[DatabaseService]\nStorageProvider = OpenSim.Data.SQLite.dll\nConnectionString = {connection}\n\
         [Messaging]\nStorageProvider = OpenSim.Data.UserFunctions.dll\n"
    ))
    .expect("ini");
    let error = OfflineImHttp::open(&overridden)
        .await
        .err()
        .expect("the override did not take");
    assert!(
        error.to_string().contains("SQLite, MySQL and PostgreSQL"),
        "{error}"
    );

    // The realm is a table name, so a realm the database does not have fails on
    // the first statement and not at open — but only once the process-wide
    // expiry has run. The pin's first service construction runs `DeleteOld`
    // against the configured realm and sets `m_Initialized` only after it
    // returns, so where this is the first service of the process a missing
    // table fails the open and the statement is never reached. This test
    // therefore holds the lock and opens a realm the database has first, to
    // consume the flag, and only then opens the missing one. Run alone it
    // failed at the open and proved nothing about the statement.
    let _guard = OPEN.lock().await;
    let held = open_world_locked(&format!(
        "[DatabaseService]\nStorageProvider = OpenSim.Data.SQLite.dll\nConnectionString = {connection}\n"
    ))
    .await;
    held.closer().close().await;
    let http = open_world_locked(&format!(
        "[DatabaseService]\nStorageProvider = OpenSim.Data.SQLite.dll\nConnectionString = {connection}\n\
         [Messaging]\nRealm = im_missing\n"
    ))
    .await;
    let error = http
        .service()
        .store()
        .get(uuid(RECIPIENT))
        .await
        .expect_err("missing realm");
    assert!(
        matches!(error, StoreError::Db(_)),
        "missing realm failed as {error}"
    );
    http.closer().close().await;
    drop(dir);
}

#[tokio::test]
async fn the_default_cap_is_the_pins_and_a_shard_header_is_refused() {
    let world = sqlite_world(None, &principals()).await;
    // No MaxOfflineIMs key, so the pin's 25 stands: twenty-five stores land and
    // the twenty-sixth is refused with the pin's reason.
    for index in 0..25 {
        let (_status, _type, bytes) = send(
            &world.app,
            "/offlineim",
            &store_form(OTHER, SENDER, &format!("m{index}")),
            false,
        )
        .await;
        assert!(
            String::from_utf8_lossy(&bytes).contains("<RESULT>True</RESULT>"),
            "store {index}"
        );
    }
    let (_status, _type, refused) = send(
        &world.app,
        "/offlineim",
        &store_form(OTHER, SENDER, "one too many"),
        false,
    )
    .await;
    let text = String::from_utf8_lossy(&refused).to_string();
    assert!(
        text.contains(&format!("<REASON>{AT_CAP}</REASON>")),
        "{text}"
    );
    assert_eq!(world.store().count(uuid(OTHER)).await.expect("count"), 25);

    // The shard header is refused before the body is read, and an over-long body
    // is 413, which Tranquillity does not do: it reads the whole stream.
    let (status, content_type, bytes) = send(&world.app, "/offlineim", "", true).await;
    assert_eq!(status, 403);
    assert_eq!(content_type, "text/plain");
    assert!(bytes.is_empty());
    let huge = "x".repeat(ferroan_http::MAX_QUERY_BYTES + 1);
    let (status, _content_type, _bytes) = send(&world.app, "/offlineim", &huge, false).await;
    assert_eq!(status, 413);
    world.close().await;
}

#[tokio::test]
async fn the_shard_key_admits_a_shard_header() {
    let dir = ferroan_testkit::TempDir::new("ferroan-offlineim-shard");
    let path = fixture_copy(dir.path());
    let ini = format!(
        "[DatabaseService]\nStorageProvider = OpenSim.Data.SQLite.dll\n\
         ConnectionString = Data Source={};Version=3\n[Messaging]\nAllowllHTTPRequestIn = True\n",
        path.display()
    );
    let http = open_world(&ini).await;
    let app = http.clone().into_router();
    let (status, _content_type, bytes) = send(
        &app,
        "/offlineim",
        &format!("METHOD=GET&PrincipalID={RECIPIENT}"),
        true,
    )
    .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    http.closer().close().await;
    drop(dir);
}

#[tokio::test]
async fn a_bad_principal_is_the_failure_result_and_an_upper_one_is_read() {
    let world = sqlite_world(Some(5), &principals()).await;
    for principal in ["not-a-uuid", "", "   ", &format!("{{{RECIPIENT}}}")] {
        let (_status, _type, bytes) = send(
            &world.app,
            "/offlineim",
            &format!("METHOD=GET&PrincipalID={principal}"),
            false,
        )
        .await;
        assert_eq!(
            String::from_utf8_lossy(&bytes),
            FAILURE,
            "{principal:?} was answered with something else"
        );
    }
    // OpenMetaverse's UUID constructor takes either case, and the constructor is
    // what the handler runs, so a 37-character text is an id here even though
    // `UUID.TryParse` would refuse it in a row.
    let long = format!("{RECIPIENT}x");
    let (_status, _type, bytes) = send(
        &world.app,
        "/offlineim",
        &format!("METHOD=GET&PrincipalID={long}"),
        false,
    )
    .await;
    // An empty set is a self-closing list, which is what the pin answers for a
    // principal with nothing stored.
    assert!(
        String::from_utf8_lossy(&bytes).contains("<RESULT type=\"List\""),
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert!(uuid_text::parse(&long).is_some());
    assert!(uuid_text::try_parse(&long).is_none());
    world.close().await;
}

#[tokio::test]
async fn delete_removes_the_messages_to_and_from_one_user() {
    let world = sqlite_world(Some(9), &principals()).await;
    let store = world.store();
    // To RECIPIENT from SENDER, to OTHER from SENDER, and to RECIPIENT from OTHER.
    for (principal, from) in [(RECIPIENT, SENDER), (OTHER, SENDER), (RECIPIENT, OTHER)] {
        store
            .store(&OfflineRow {
                principal_id: uuid(principal),
                from_id: uuid(from),
                message: readable_message(),
            })
            .await
            .expect("store");
    }
    let (_status, _type, bytes) = send(
        &world.app,
        "/offlineim",
        &format!("METHOD=DELETE&UserID={SENDER}"),
        false,
    )
    .await;
    assert!(
        String::from_utf8_lossy(&bytes).contains("<RESULT>True</RESULT>"),
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(store.count(uuid(RECIPIENT)).await.expect("count"), 1);
    assert_eq!(store.count(uuid(OTHER)).await.expect("count"), 0);
    let held = store.get(uuid(RECIPIENT)).await.expect("get");
    assert_eq!(held[0].from_id.to_string(), OTHER);
    world.close().await;
}

/// The principals a unit test watches. Its `messages` is empty: a unit test
/// reads the rows it wrote itself and compares no recorded snapshot.
fn principals() -> serde_json::Value {
    serde_json::json!({ "principals": [SENDER, RECIPIENT, OTHER], "messages": [] })
}

// --- the cross-read against the pinned plugins -----------------------------

#[tokio::test]
async fn offlineim_plugins_cross_read() {
    let oracle = std::env::var("FERROAN_OFFLINEIM_ORACLE").unwrap_or_default();
    if oracle.is_empty() || std::env::var("FERROAN_OFFLINEIM_CROSS").ok().as_deref() != Some("1") {
        eprintln!(
            "FERROAN_OFFLINEIM_ORACLE or FERROAN_OFFLINEIM_CROSS is unset; offline IM cross-read was not run"
        );
        return;
    }
    let dir = ferroan_testkit::TempDir::new("ferroan-offlineim-cross");
    let path = fixture_copy(dir.path());
    let ado = format!("Data Source={};Version=3;Pooling=False;", path.display());
    let http = open_world(&sqlite_ini(&path, None)).await;
    clear_rows(&http).await;
    cross("sqlite", &ado, &http).await;
    http.closer().close().await;
    drop(dir);

    if let Some(ado) = non_empty("FERROAN_OFFLINEIM_ADO_MYSQL") {
        if let Some(url) = non_empty("FERROAN_MYSQL_URL") {
            let _guard = MYSQL.lock().await;
            let (http, _closer) = url_service(&url, 25).await;
            clear_rows(&http).await;
            cross("mysql", &ado, &http).await;
            _closer.close().await;
        }
    } else {
        eprintln!("FERROAN_OFFLINEIM_ADO_MYSQL is unset; MySQL offline IM cross-read was not run");
    }
    if let Some(ado) = non_empty("FERROAN_OFFLINEIM_ADO_POSTGRES") {
        if let Some(url) = non_empty("FERROAN_POSTGRES_URL") {
            let _guard = POSTGRES.lock().await;
            let (http, _closer) = url_service(&url, 25).await;
            clear_rows(&http).await;
            cross("postgres", &ado, &http).await;
            _closer.close().await;
        }
    } else {
        eprintln!(
            "FERROAN_OFFLINEIM_ADO_POSTGRES is unset; PostgreSQL offline IM cross-read was not run"
        );
    }
}

fn non_empty(var: &str) -> Option<String> {
    std::env::var(var).ok().filter(|value| !value.is_empty())
}

async fn clear_rows(http: &OfflineImHttp) {
    for principal in [SENDER, RECIPIENT, OTHER] {
        http.service()
            .delete_messages(uuid(principal))
            .await
            .expect("clear");
    }
}

/// Rust writes a row and the pinned plugin reads it, then the reverse, and the
/// two agree on the count. The same sender twice is the case the three stores
/// disagree on, so it is written here too.
async fn cross(backend: &str, ado: &str, http: &OfflineImHttp) {
    let store = http.service().store();

    // Rust writes, the pin reads.
    store
        .store(&OfflineRow {
            principal_id: uuid(RECIPIENT),
            from_id: uuid(SENDER),
            message: readable_message(),
        })
        .await
        .expect("store");
    let rows = oracle(
        backend,
        ado,
        "get",
        &format!("{{\"principal\":\"{RECIPIENT}\"}}"),
    )["rows"]
        .as_array()
        .cloned()
        .expect("rows");
    assert_eq!(rows.len(), 1, "{backend}: the pin read {} rows", rows.len());
    assert_eq!(rows[0]["principal"].as_str(), Some(RECIPIENT));
    assert_eq!(rows[0]["from"].as_str(), Some(SENDER));
    assert_eq!(
        rows[0]["data"]["Message"].as_str(),
        Some(readable_message().as_str()),
        "{backend}: the stored XML the pin read is not the one Rust wrote"
    );

    // The pin writes, Rust reads.
    let stored = oracle(
        backend,
        ado,
        "store",
        &format!(
            "{{\"principal\":\"{OTHER}\",\"from\":\"{SENDER}\",\
             \"data\":{{\"Message\":{}}}}}",
            serde_json::Value::from(readable_message())
        ),
    );
    assert_eq!(stored["stored"].as_bool(), Some(true), "{backend}");
    let held = store.get(uuid(OTHER)).await.expect("get");
    assert_eq!(held.len(), 1, "{backend}: Rust read {} rows", held.len());
    assert_eq!(held[0].from_id.to_string(), SENDER);
    assert!(held[0].message.contains("<message>hello</message>"));

    // The counts agree both ways.
    let pin_count = oracle(
        backend,
        ado,
        "count",
        &format!("{{\"principal\":\"{RECIPIENT}\"}}"),
    )["count"]
        .as_i64()
        .expect("count");
    assert_eq!(pin_count, 1, "{backend}");
    assert_eq!(store.count(uuid(RECIPIENT)).await.expect("count"), 1);

    // The same sender twice. PostgreSQL's update-then-insert collapses the pair
    // that is already there and adds the new one; the other two have no unique
    // key over the pair and add both. Both sides must agree, which is the point.
    for from in [SENDER, OTHER] {
        store
            .store(&OfflineRow {
                principal_id: uuid(RECIPIENT),
                from_id: uuid(from),
                message: readable_message(),
            })
            .await
            .expect("store");
    }
    let pin = oracle(
        backend,
        ado,
        "count",
        &format!("{{\"principal\":\"{RECIPIENT}\"}}"),
    )["count"]
        .as_i64()
        .expect("count");
    let rust = store.count(uuid(RECIPIENT)).await.expect("count");
    assert_eq!(
        rust, pin,
        "{backend}: Rust and the pin disagree on the row count"
    );
    let expected = if backend == "postgres" { 2 } else { 3 };
    assert_eq!(rust, expected, "{backend} held {rust} rows, not {expected}");
}

/// One `IOfflineIMData` call against a database the pinned plugins can reach.
fn oracle(backend: &str, ado: &str, op: &str, body: &str) -> serde_json::Value {
    let path = std::env::var("FERROAN_OFFLINEIM_ORACLE").expect("FERROAN_OFFLINEIM_ORACLE");
    let mut child = std::process::Command::new("dotnet")
        .arg(&path)
        .arg(op)
        .env("DOTNET_NOLOGO", "1")
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .env("FERROAN_OFFLINEIM_BACKEND", backend)
        .env("FERROAN_OFFLINEIM_ADO", ado)
        .env("FERROAN_OFFLINEIM_REALM", REALM)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("dotnet");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(body.as_bytes())
        .expect("write the request");
    let output = child.wait_with_output().expect("wait for the oracle");
    assert!(
        output.status.success(),
        "the offline IM oracle failed: {}",
        scrub(&String::from_utf8_lossy(&output.stderr))
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    serde_json::from_str(line).unwrap_or_else(|error| panic!("json {error}: {}", scrub(&stdout)))
}

/// The oracle's own scrubbing, again, because the connection string carries a
/// password and a failure message can quote it.
fn scrub(text: &str) -> String {
    match text.to_ascii_lowercase().find("password") {
        Some(at) => format!("{}password=redacted", &text[..at]),
        None => text.to_string(),
    }
}
