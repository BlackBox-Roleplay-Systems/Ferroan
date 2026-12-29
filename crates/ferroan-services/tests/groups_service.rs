// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Replay the Pin10 `POST /groups` observations from `fixtures/groups`
//! (written by `cargo xtask groups service-generate` from the pinned
//! `GroupsServiceRobustConnector` over SQLite).
//!
//! Both sides seed the same two databases through their own production write
//! path: this file writes `fixtures/groups/seed.json` through `GroupsStore` and
//! `GridUserStore`, and the oracle writes the same rows through `IGroupsData`
//! and `IGridUserData`. Q33a's cross-read is what makes those two agree, so
//! the comparison below is between the connector's replies and not between two
//! hand-fed numbers.
//!
//! `fixtures/groups/change-notices.json` (written by the same oracle run, from
//! the pinned `GroupsChangeNotice` classes over the same two databases) holds
//! the change-notice observations Q33f replays: the `POST /groups` steps whose
//! replies carry the tell branch and the key gate, the `POST /groups-changed`
//! steps the region's receiver answers, the notifier's posts through the seams
//! its constructor exposes, and one capture of the real post on the wire.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::http::{Request, StatusCode, header};
use ferroan_config::Config;
use ferroan_db::{Backend, Pool};
use ferroan_http::{Field, FieldMap, parse_query_string};
use ferroan_services::account::{
    Account, AccountPlugins, AccountService, AccountStore, SystemClock,
};
use ferroan_services::griduser::{GridUser, GridUserStore};
use ferroan_services::groups::{
    BanData, ChangeNotifier, GATHER, GroupData, GroupsCache, GroupsChangeNotifier,
    GroupsChangedHandler, GroupsHttp, GroupsService, GroupsServiceHGConnector, GroupsStoreBackend,
    HG_REQUEST_BYTES, HgError, HgGroupsHttp, KEY_HEADER, MembershipData, NoticeData, NoticeOrigin,
    PATH, Poster, PrincipalData, RoleData, RoleMembershipData, ServerLister, agents_of,
    group_record, groups_of, members_record, register_cache, role_members_record, roles_record,
};
use ferroan_services::offlineim::{StoredMessage, decode, position_text};
use serde_json::Value;
use sqlx::Row;
use tower::ServiceExt;
use uuid::Uuid;

const FIXTURE: &str = include_str!("../../../fixtures/groups/service.json");
const SEED: &str = include_str!("../../../fixtures/groups/seed.json");
/// The change-notice observations of the same oracle run (Q33f).
const NOTICES: &str = include_str!("../../../fixtures/groups/change-notices.json");

/// The three caps `docs/LIMITS.md` names for the Groups service, as literals
/// rather than as the constants `ferroan_services::groups` exports.
///
/// Every bound test below sends a size derived from one of these and the
/// product compares its own constant against it, so a cap moved by one turns
/// the refusal red on an accepted reply or the acceptance red on a refused
/// one. Deriving both sides from the one exported constant would move them
/// together: a cap of 4,095 rows would satisfy a test that sends 4,095 and one
/// that sends 4,096, and neither would notice that the document promises
/// 4,096. The literals are what makes the promise checked.
const REQUEST_BYTES: usize = 1024 * 1024;
const QUERY_BYTES: usize = 8192;
const REPLY_ROWS: i64 = 4096;

/// How many bans `group` already holds, so a test that needs the list to reach
/// an exact size can say how many to add. The seeded fixture holds two for the
/// group the row-bound tests use, and reading the count keeps those tests at
/// their target if the fixture changes.
async fn ban_count(pool: &Pool, group: &str) -> i64 {
    sqlx::query_scalar("select count(*) from os_groups_bans where GroupID = ?")
        .bind(group)
        .fetch_one(pool.sqlite().expect("a SQLite pool"))
        .await
        .expect("the ban count")
}

fn temp_dir(name: &str) -> ferroan_testkit::TempDir {
    ferroan_testkit::TempDir::new(name)
}

fn connection(path: &Path) -> String {
    format!("Data Source={};Version=3;", path.display())
}

fn config(groups_db: &Path, user_db: &Path) -> Config {
    let mut config = Config::default();
    config.set("Groups", "StorageProvider", "OpenSim.Data.SQLite.dll");
    config.set("Groups", "ConnectionString", &connection(groups_db));
    config.set("Groups", "Realm", "os_groups");
    config.set(
        "GridUserService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set("GridUserService", "ConnectionString", &connection(user_db));
    config.set("GridUserService", "Realm", "GridUser");
    config
}

fn uuid(text: &Value) -> Uuid {
    Uuid::parse_str(text.as_str().expect("a uuid string")).expect("a uuid")
}

fn dict(node: &Value) -> BTreeMap<String, String> {
    let mut data = BTreeMap::new();
    if let Some(fields) = node.as_object() {
        for (key, value) in fields {
            data.insert(
                key.clone(),
                value.as_str().expect("a string value").to_string(),
            );
        }
    }
    data
}

fn rows<'a>(seed: &'a Value, name: &str) -> Vec<&'a Value> {
    seed[name]
        .as_array()
        .unwrap_or_else(|| panic!("the seed holds no {name} array"))
        .iter()
        .collect()
}

/// Write the seed through the two stores, exactly as the oracle writes it
/// through the two plugins.
async fn seed(groups_db: &Path, user_db: &Path) {
    let pool = Pool::open(
        Backend::Sqlite,
        &connection(groups_db),
        &["os_groups_Store"],
    )
    .await
    .expect("groups pool");
    let store = GroupsStoreBackend::open(pool, "os_groups").expect("groups store");
    let user_pool = Pool::open(Backend::Sqlite, &connection(user_db), &["GridUserStore"])
        .await
        .expect("grid user pool");
    let griduser = GridUserStore::open(user_pool).expect("grid user store");
    let seed: Value = serde_json::from_str(SEED).expect("seed.json");
    seed_rows(&store, &griduser, &seed).await;
    store.close().await;
    griduser.close().await;
}

/// Write a seed's rows through the two stores — the groups half and the
/// grid user half — exactly as the oracle writes it through the two plugins.
/// Shared with the MySQL and PostgreSQL replays, which seed through their own
/// engine's stores before replaying the same fixture (Q33f), and with the
/// hypergrid replay, which seeds `fixtures/groups/hg-seed.json` through the
/// same two (Q37f1).
async fn seed_rows(store: &GroupsStoreBackend, griduser: &GridUserStore, seed: &Value) {
    for row in rows(seed, "groups") {
        store
            .store_group(&GroupData {
                group_id: uuid(&row["group_id"]),
                data: dict(&row["data"]),
            })
            .await
            .expect("store_group");
    }
    for row in rows(seed, "roles") {
        store
            .store_role(&RoleData {
                group_id: uuid(&row["group_id"]),
                role_id: uuid(&row["role_id"]),
                data: dict(&row["data"]),
            })
            .await
            .expect("store_role");
    }
    for row in rows(seed, "membership") {
        store
            .store_member(&MembershipData {
                group_id: uuid(&row["group_id"]),
                principal_id: row["principal_id"]
                    .as_str()
                    .expect("a principal")
                    .to_string(),
                data: dict(&row["data"]),
            })
            .await
            .expect("store_member");
    }
    for row in rows(seed, "rolemembership") {
        store
            .store_role_member(&RoleMembershipData {
                group_id: uuid(&row["group_id"]),
                role_id: uuid(&row["role_id"]),
                principal_id: row["principal_id"]
                    .as_str()
                    .expect("a principal")
                    .to_string(),
            })
            .await
            .expect("store_role_member");
    }
    for row in rows(seed, "principals") {
        store
            .store_principal(&PrincipalData {
                principal_id: row["principal_id"]
                    .as_str()
                    .expect("a principal")
                    .to_string(),
                active_group_id: uuid(&row["active_group_id"]),
            })
            .await
            .expect("store_principal");
    }
    for row in rows(seed, "notices") {
        store
            .store_notice(&NoticeData {
                group_id: uuid(&row["group_id"]),
                notice_id: uuid(&row["notice_id"]),
                data: dict(&row["data"]),
            })
            .await
            .expect("store_notice");
    }
    for row in rows(seed, "bans") {
        store
            .store_ban(&BanData {
                group_id: uuid(&row["group_id"]),
                principal_id: row["principal_id"]
                    .as_str()
                    .expect("a principal")
                    .to_string(),
                data: dict(&row["data"]),
            })
            .await
            .expect("store_ban");
    }
    for row in rows(seed, "griduser") {
        griduser
            .store(&GridUser {
                user_id: row["user_id"].as_str().expect("a user id").to_string(),
                data: dict(&row["data"]),
            })
            .await
            .expect("store grid user");
    }
}

/// Send every recorded exchange to the Rust router and compare the status, the
/// content type and the reply bytes, and — for a write step — the eight-table
/// dump behind it.
///
/// The reply and the dump are normalized the way the oracle normalizes what it
/// records (`tools/groups-oracle/GroupsServiceCases.cs`): the three ids a
/// created group drew are replaced by the placeholders the fixture holds, a
/// stamp cell or element inside this run's window becomes `<stamp>`, and the
/// dump's rows are sorted after that replacement, so neither run's clock or
/// dice is in the comparison and the seed's stamps — years outside any window —
/// stay as themselves. The Rust side discovers its own three ids from its own
/// reply and its own store, exactly as the oracle does.
async fn replay(http: &GroupsHttp, pool: &Pool, fixture: &str) -> usize {
    let fixture: Value = serde_json::from_str(fixture).expect("fixture");
    assert_eq!(
        fixture["pin"],
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
        "the fixture was not recorded at the pin in docs/REFERENCES.md"
    );
    assert_eq!(fixture["backend"], "sqlite");
    let router = http.clone().into_router();
    let mut state = RunState {
        start: chrono::Utc::now(),
        randoms: Vec::new(),
        groups_created: 0,
    };
    let mut replayed = 0;
    for step in fixture["steps"].as_array().expect("steps") {
        let label = step["label"].as_str().expect("a label");
        let recorded = step["body"].as_str().unwrap_or("");
        let request = Request::builder()
            .method(step["method"].as_str().expect("a method"))
            .uri(step["target"].as_str().expect("a target"));
        let body = substitute_body(recorded, &state);
        let response = router
            .clone()
            .oneshot(request.body(Body::from(body)).expect("a body"))
            .await
            .expect("a response");
        assert_eq!(
            response.status().as_u16() as u64,
            step["status"].as_u64().expect("a status"),
            "{label}"
        );
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            step["contentType"].as_str().expect("a content type"),
            "{label}"
        );
        let bytes = to_bytes(response.into_body(), 1 << 20)
            .await
            .expect("a body");
        let mut text = String::from_utf8(bytes.to_vec()).expect("a utf-8 reply");
        let dumped = step.get("dump").is_some_and(|dump| !dump.is_null());
        if dumped && recorded.contains("METHOD=PUTGROUP") && recorded.contains("OP=ADD") {
            discover_randoms(pool, &text, &mut state).await;
        }
        let now = chrono::Utc::now();
        normalize_reply(&mut text, &state, now);
        let hex: String = text
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(hex, step["reply"].as_str().expect("a reply"), "{label}");
        if dumped {
            let actual = take_dump(pool, &state, now).await;
            assert_eq!(actual, step["dump"], "{label}: the rows the write left");
        }
        replayed += 1;
    }
    replayed
}

/// The seconds a stamp may fall outside the run's own window and still be the
/// run's — the oracle's `StampMarginSeconds`, and for the reason it gives: an
/// NTP step or a loaded-host pause, with the seed stamps some 95 million
/// seconds back and outside any margin that keeps the window honest.
const STAMP_MARGIN_SECONDS: i64 = 300;

/// What a run carries that the fixture cannot: the window its stamps are
/// judged against, and the ids its created groups drew, each as the
/// placeholder it is recorded under.
struct RunState {
    start: chrono::DateTime<chrono::Utc>,
    randoms: Vec<(String, String)>,
    groups_created: usize,
}

/// The eight `os_groups_Store` tables in dump order — the oracle's
/// `DumpQueries`, the same SQL down to the casts, so both sides read the same
/// strings out of the same engine.
const DUMP_QUERIES: &[(&str, &str)] = &[
    (
        "os_groups_bans",
        "select cast(GroupID as text), cast(PrincipalID as text), cast(BanTime as text) from os_groups_bans",
    ),
    (
        "os_groups_groups",
        "select cast(GroupID as text), cast(Location as text), cast(Name as text), cast(Charter as text), \
         cast(InsigniaID as text), cast(FounderID as text), cast(MembershipFee as text), \
         cast(OpenEnrollment as text), cast(ShowInList as text), cast(AllowPublish as text), \
         cast(MaturePublish as text), cast(OwnerRoleID as text) from os_groups_groups",
    ),
    (
        "os_groups_invites",
        "select cast(InviteID as text), cast(GroupID as text), cast(RoleID as text), cast(PrincipalID as text), \
         cast(TMStamp as text) from os_groups_invites",
    ),
    (
        "os_groups_membership",
        "select cast(GroupID as text), cast(PrincipalID as text), cast(SelectedRoleID as text), \
         cast(Contribution as text), cast(ListInProfile as text), cast(AcceptNotices as text), \
         cast(AccessToken as text) from os_groups_membership",
    ),
    (
        "os_groups_notices",
        "select cast(GroupID as text), cast(NoticeID as text), cast(TMStamp as text), cast(FromName as text), \
         cast(Subject as text), cast(Message as text), cast(HasAttachment as text), cast(AttachmentType as text), \
         cast(AttachmentName as text), cast(AttachmentItemID as text), cast(AttachmentOwnerID as text) \
         from os_groups_notices",
    ),
    (
        "os_groups_principals",
        "select cast(PrincipalID as text), cast(ActiveGroupID as text) from os_groups_principals",
    ),
    (
        "os_groups_roles",
        "select cast(GroupID as text), cast(RoleID as text), cast(Name as text), cast(Description as text), \
         cast(Title as text), cast(Powers as text) from os_groups_roles",
    ),
    (
        "os_groups_rolemembership",
        "select cast(GroupID as text), cast(RoleID as text), cast(PrincipalID as text) from os_groups_rolemembership",
    ),
];

/// Every row of the eight tables after one step, normalized and sorted the way
/// the oracle's `DumpTables` records it. The case texts stay inside the BMP,
/// where the Rust side's UTF-8 byte order and the oracle's ordinal UTF-16
/// order agree.
async fn take_dump(pool: &Pool, state: &RunState, now: chrono::DateTime<chrono::Utc>) -> Value {
    let mut tables = Vec::new();
    for (table, sql) in DUMP_QUERIES {
        let rows = sqlx::query(sql)
            .fetch_all(pool.sqlite().expect("a SQLite pool"))
            .await
            .expect("the dump query");
        let mut out: Vec<Vec<String>> = Vec::new();
        for row in rows {
            let mut cells: Vec<String> = Vec::new();
            for index in 0..row.columns().len() {
                cells.push(
                    row.try_get::<String, _>(index)
                        .unwrap_or_else(|error| panic!("{table} cell {index}: {error}")),
                );
            }
            for (placeholder, id) in &state.randoms {
                for cell in cells.iter_mut() {
                    *cell = cell.replace(id.as_str(), placeholder.as_str());
                }
            }
            stamp_cell(table, &mut cells, state, now);
            out.push(cells);
        }
        out.sort();
        tables.push(Value::Array(vec![
            Value::String((*table).to_string()),
            Value::Array(
                out.into_iter()
                    .map(|row| Value::Array(row.into_iter().map(Value::String).collect()))
                    .collect(),
            ),
        ]));
    }
    Value::Array(tables)
}

/// The volatile cells of one dump row, as the oracle's `SubstituteStampCell`
/// replaces them: the notices' and bans' stamp columns are integer seconds of
/// the write and the invitations' `TMStamp` is the column's
/// `CURRENT_TIMESTAMP` text; a cell inside the window becomes `<stamp>` and a
/// seed cell stays.
fn stamp_cell(
    table: &str,
    row: &mut [String],
    state: &RunState,
    now: chrono::DateTime<chrono::Utc>,
) {
    let index = match table {
        "os_groups_notices" => Some(2), // TMStamp
        "os_groups_bans" => Some(2),    // BanTime
        "os_groups_invites" => Some(4), // TMStamp
        _ => None,
    };
    let Some(index) = index.filter(|index| *index < row.len()) else {
        return;
    };
    let value = row[index].clone();
    let inside = if table == "os_groups_invites" {
        // SQLite writes `CURRENT_TIMESTAMP` as "yyyy-MM-dd HH:mm:ss" UTC, a
        // fixed format that orders as text.
        let start = (state.start - chrono::Duration::seconds(STAMP_MARGIN_SECONDS))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        let end = (now + chrono::Duration::seconds(STAMP_MARGIN_SECONDS))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        value >= start && value <= end
    } else {
        in_window_seconds(&value, state, now)
    };
    if inside {
        row[index] = "<stamp>".to_string();
    }
}

fn in_window_seconds(value: &str, state: &RunState, now: chrono::DateTime<chrono::Utc>) -> bool {
    let Ok(seconds) = value.parse::<i64>() else {
        return false;
    };
    seconds >= state.start.timestamp() - STAMP_MARGIN_SECONDS
        && seconds <= now.timestamp() + STAMP_MARGIN_SECONDS
}

/// The reply's own volatile values, as the oracle's `NormalizeReply` replaces
/// them: the discovered ids and the `<Timestamp>` and `<BanTime>` elements.
fn normalize_reply(text: &mut String, state: &RunState, now: chrono::DateTime<chrono::Utc>) {
    for (placeholder, id) in &state.randoms {
        *text = text.replace(id.as_str(), placeholder.as_str());
    }
    normalize_stamp_element(text, "Timestamp", state, now);
    normalize_stamp_element(text, "BanTime", state, now);
}

fn normalize_stamp_element(
    text: &mut String,
    element: &str,
    state: &RunState,
    now: chrono::DateTime<chrono::Utc>,
) {
    let open = format!("<{element}>");
    let close = format!("</{element}>");
    let mut at = 0;
    while let Some(position) = text[at..].find(open.as_str()) {
        let start = at + position + open.len();
        let Some(relative) = text[start..].find(close.as_str()) else {
            break;
        };
        let end = start + relative;
        let inside = in_window_seconds(&text[start..end], state, now);
        if inside {
            text.replace_range(start..end, "<stamp>");
            at = start + "<stamp>".len();
        } else {
            at = end;
        }
    }
}

/// The three ids a successful `PUTGROUP` `ADD` drew, discovered from this
/// run's own reply and store the way the oracle's `DiscoverRandoms` does: the
/// reply's `GroupID` and `OwnerRoleID` elements and the one role of the new
/// group that is neither. A refused add answers no record and discovers
/// nothing. Every successful add discovers its own three; a second group's
/// ids carry the numeric suffix the same way, as the oracle's comment names.
async fn discover_randoms(pool: &Pool, text: &str, state: &mut RunState) {
    let Some(group_id) = element(text, "GroupID") else {
        return;
    };
    let Some(owner_role_id) = element(text, "OwnerRoleID") else {
        return;
    };
    if group_id.is_empty() || owner_role_id.is_empty() {
        return;
    }
    let officers: Vec<String> = sqlx::query_scalar(
        "select RoleID from os_groups_roles where GroupID = ? and RoleID <> ? \
         and RoleID <> '00000000-0000-0000-0000-000000000000'",
    )
    .bind(group_id.as_str())
    .bind(owner_role_id.as_str())
    .fetch_all(pool.sqlite().expect("a SQLite pool"))
    .await
    .expect("the officers role query");
    assert_eq!(
        officers.len(),
        1,
        "the new group holds exactly one role past Everyone and Owners"
    );
    let suffix = if state.groups_created == 0 {
        String::new()
    } else {
        (state.groups_created + 1).to_string()
    };
    state
        .randoms
        .push((format!("<group{suffix}>"), group_id.clone()));
    state
        .randoms
        .push((format!("<owner-role{suffix}>"), owner_role_id));
    state
        .randoms
        .push((format!("<officers{suffix}>"), officers[0].clone()));
    state.groups_created += 1;
}

/// The text between `<name>` and its close, as the oracle's `Element` reads it.
fn element(text: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = text.find(open.as_str())? + open.len();
    let end = start + text[start..].find(close.as_str())?;
    Some(text[start..end].to_string())
}

/// The recorded body's placeholders stand for this run's own ids, as the
/// oracle's `SubstituteBody` substitutes them before sending.
fn substitute_body(body: &str, state: &RunState) -> String {
    let mut body = body.to_string();
    for (placeholder, id) in &state.randoms {
        body = body.replace(placeholder.as_str(), id.as_str());
    }
    body
}

/// The two databases the oracle opens, seeded here and opened again by
/// `GroupsHttp::open` from the configuration.
struct Sealed {
    dir: ferroan_testkit::TempDir,
    groups_db: PathBuf,
    user_db: PathBuf,
}

fn sealed(name: &str) -> Sealed {
    let dir = temp_dir(name);
    let groups_db = dir.path().join("os_groups_Store.db");
    let user_db = dir.path().join("GridUserStore.db");
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite");
    std::fs::copy(fixtures.join("os_groups_Store.db"), &groups_db).expect("copy groups fixture");
    std::fs::copy(fixtures.join("GridUserStore.db"), &user_db).expect("copy grid user fixture");
    Sealed {
        dir,
        groups_db,
        user_db,
    }
}

#[tokio::test]
async fn sqlite_groups_http_matches_pin10() {
    let sealed = sealed("ferroan-groups-service");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    // The dump and discovery queries run against the same file the connector
    // writes, on a second connection of the test's own, as the replay's
    // per-step reads do between the connector's writes.
    let pool = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a dump pool");
    let replayed = replay(&http, &pool, FIXTURE).await;
    // A fixture whose steps silently stopped matching would still pass, and a
    // floor left at the read half's count would pass a regenerated file that
    // dropped the write half with it. The fixture holds 221 steps at this tip,
    // 84 reads and 137 write and readback steps, so the floor sits just under
    // the whole: a regeneration that loses the writes goes red here, and one
    // that grows the file cannot lower it.
    assert!(replayed >= 200, "only {replayed} steps replayed");
    pool.close().await;
    http.close().await;
    sealed.dir.assert_removed();
}

/// The reply bytes the pinned connector answered for one labelled step of
/// `fixtures/groups/service.json`, as lower-case hex.
fn recorded(label: &str) -> String {
    let fixture: Value = serde_json::from_str(FIXTURE).expect("fixture");
    for step in fixture["steps"].as_array().expect("steps") {
        if step["label"].as_str() == Some(label) {
            return step["reply"].as_str().expect("a reply").to_string();
        }
    }
    panic!("the fixture holds no step labelled {label:?}");
}

/// Send one body and answer its bytes as lower-case hex, the form the fixture
/// stores.
async fn post(http: &GroupsHttp, body: &str) -> String {
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(body.to_owned()))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status(), 200, "the reply to {body}");
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Send one body and answer its text, the form the created-group, stamp and
/// cap tests read.
async fn post_text(http: &GroupsHttp, body: &str) -> String {
    let hex = post(http, body).await;
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().chunks(2) {
        bytes.push(
            u8::from_str_radix(std::str::from_utf8(pair).expect("a hex pair"), 16)
                .expect("a hex byte"),
        );
    }
    String::from_utf8(bytes).expect("a utf-8 reply")
}

/// A stored id column the pin reads with OpenMetaverse's `UUID(string)`
/// constructor answers the same record when its text carries a valid id
/// followed by more: `GroupsService.cs` 800 reads `FounderID`, 789 reads
/// `SelectedRoleID` and 1209 reads `AttachmentItemID` with it, and the
/// constructor ignores the tail. Each column below is put to a value no write
/// path produces — the pin's own columns hold `UUID.ToString()` output — with
/// the one statement that changes that column, and the reply is then compared
/// byte for byte with the step of the fixture that recorded the same request
/// against the clean value. Before the constructor mirror existed the first of
/// the three answered the 212-byte failure document and the comparison was red
/// on all three.
///
/// `rules::owner_role_of` is the one id the pin reads with `UUID.TryParse`
/// (`GroupRules.cs` 155), and `omv_uuid_ctor_matches_the_probed_constructor_
/// spellings` holds that the two mirrors do not collapse into one.
#[tokio::test]
async fn a_stored_id_with_a_tail_answers_the_recorded_record() {
    let sealed = sealed("ferroan-groups-id-tail");
    seed(&sealed.groups_db, &sealed.user_db).await;

    const EAST: &str = "00000000-0000-4000-8000-00000000000a";
    const NOBODY: &str = "00000000-0000-4000-8000-ffffffffffff";
    const MEMBER: &str = "00000000-0000-4000-8000-000000000001";
    const NOTICE: &str = "00000000-0000-4000-8000-0000000000a2";
    /// One stored column, the odd text put in it, the row it belongs to, the
    /// request that reads it and the fixture step that recorded it.
    struct Tail {
        statement: &'static str,
        value: &'static str,
        row: [&'static str; 2],
        body: String,
        label: &'static str,
    }
    let tails = [
        Tail {
            statement: "update os_groups_groups set FounderID = ? where GroupID = ?",
            value: "00000000-0000-4000-8000-000000000002x",
            row: [EAST, ""],
            body: format!("METHOD=GETGROUP&RequestingAgentID={NOBODY}&GroupID={EAST}"),
            label: "getgroup by id",
        },
        Tail {
            statement: "update os_groups_membership set SelectedRoleID = ? \
                        where GroupID = ? and PrincipalID = ?",
            value: "00000000-0000-0000-0000-000000000000x",
            row: [EAST, MEMBER],
            body: format!(
                "METHOD=GETMEMBERSHIP&RequestingAgentID={NOBODY}&AgentID={MEMBER}&GroupID={EAST}"
            ),
            label: "membership one",
        },
        Tail {
            statement: "update os_groups_notices set AttachmentItemID = ? where NoticeID = ?",
            value: "00000000-0000-4000-8000-0000000000b2x",
            row: [NOTICE, ""],
            body: format!("METHOD=GETNOTICES&RequestingAgentID={NOBODY}&NoticeID={NOTICE}"),
            label: "notices one with attachment",
        },
    ];

    let pool = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a groups pool");
    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    for tail in &tails {
        let mut query = sqlx::query(tail.statement).bind(tail.value);
        for key in tail.row {
            if !key.is_empty() {
                query = query.bind(key);
            }
        }
        query
            .execute(pool.sqlite().expect("a SQLite pool"))
            .await
            .expect("the column");
        assert_eq!(
            post(&http, &tail.body).await,
            recorded(tail.label),
            "the {} step's record must not change when a stored id carries a tail",
            tail.label
        );
    }
    pool.close().await;
    http.close().await;
    sealed.dir.assert_removed();
}

/// The block of one member of a `GETGROUPMEMBERS` reply, located by the
/// `AgentID` the reply emits. The reply is a numbered list, so the block runs
/// from the `<m-N` that opens it to the `</m-N` that closes it, and its fields
/// are alphabetical — which is what makes the `IsOwner` and `OnlineStatus`
/// after an `AgentID` belong to that member and not to its neighbour.
fn member_block(reply: &str, principal: &str) -> String {
    let needle = format!("<AgentID>{principal}</AgentID>");
    let at = reply
        .find(&needle)
        .unwrap_or_else(|| panic!("the reply holds no {needle}"));
    let open = reply[..at]
        .rfind("<m-")
        .expect("a block opens before the id");
    let close = reply[at..]
        .find("</m-")
        .map(|offset| at + offset)
        .expect("a block closes after the id");
    reply[open..close].to_string()
}

/// One role block of a `GETGROUPROLES` reply, located by the role's name: the
/// same rfind/find walk `member_block` does over the `r-` numbering.
fn role_block(reply: &str, name: &str) -> String {
    let needle = format!("<Name>{name}</Name>");
    let at = reply
        .find(&needle)
        .unwrap_or_else(|| panic!("the reply holds no {needle}"));
    let open = reply[..at]
        .rfind("<r-")
        .expect("a block opens before the name");
    let close = reply[at..]
        .find("</r-")
        .map(|offset| at + offset)
        .expect("a block closes after the name");
    reply[open..close].to_string()
}

/// One column, one case rule, four lookups. `group_members` folds the
/// principal-id column with `id_key` at the two sites that build its lookups —
/// the `held_by` entry and the `grid_users` entry — and at the two that read
/// them back, and the rule is the ASCII fold rather than Rust's Unicode
/// `to_lowercase` because the pin's `StringComparer.OrdinalIgnoreCase` answers
/// false for (`k`, U+212A) — measured under .NET 10.0.114 and recorded in
/// `docs/found/Q33d.md`.
///
/// `one_case_rule_folds_the_comparison_and_both_lookup_keys` pins that rule as a
/// free function, and its own doc names the gap this closes: a site restored to
/// `to_lowercase` leaves it green, and so does the whole recorded replay,
/// because all 102,580 bytes of `fixtures/groups/service.json` are ASCII. So each
/// of the four sites is turned on from both sides here, with two principals one
/// character apart — the ASCII `k` and U+212A KELVIN SIGN, 36 characters each —
/// both made members of the group, and one role membership and one grid user
/// written under the Kelvin spelling alone.
///
/// The member written under the ASCII `k` must hold **no** role and find **no**
/// grid user, because the only rows that hold them are written under the Kelvin
/// sign; a site that *builds* a lookup with `to_lowercase` merges the two
/// spellings into one key and this turns red on `IsOwner` or `OnlineStatus`. The
/// member written under the Kelvin sign must hold **both**, since its own rows
/// key to themselves under either rule; a site that *reads* one with
/// `to_lowercase` folds the key it looks up and not the one stored, finds
/// nothing, and turns the same two fields red. Between the two members all four
/// sites are caught from the side that catches them: a build site merges the two
/// spellings into one key, which gives the ASCII member a role it does not hold
/// and takes the Kelvin member's, so both members turn red; a read site
/// folds only the key it looks up, which takes the Kelvin member's and leaves
/// the ASCII member's alone, so one turns red.
///
/// The third member is the seed's own owner, asserted `IsOwner` true so the two
/// answers above cannot both be satisfied by a reply that found no owner at all.
#[tokio::test]
async fn group_members_folds_one_column_by_one_rule_at_every_lookup() {
    const EAST: &str = "00000000-0000-4000-8000-00000000000a";
    const NOBODY: &str = "00000000-0000-4000-8000-ffffffffffff";
    const OWNER: &str = "00000000-0000-4000-8000-000000000002";
    const NIL: &str = "00000000-0000-0000-0000-000000000000";
    /// The two spellings of one principal. `to_lowercase` folds the last
    /// character of each onto the other; the pin's comparer does not.
    const ASCII_K: &str = "00000000-0000-4000-8000-ff000000000k";
    const KELVIN_K: &str = "00000000-0000-4000-8000-ff000000000\u{212a}";

    let sealed = sealed("ferroan-groups-fold");
    seed(&sealed.groups_db, &sealed.user_db).await;

    // The owners role the group names, read rather than written here: the role
    // membership below must parse to the id `owner_role_of` answers, and
    // `is_owner` compares the two.
    let groups = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a groups pool");
    let owner_role: String =
        sqlx::query_scalar("select OwnerRoleID from os_groups_groups where GroupID = ?")
            .bind(EAST)
            .fetch_one(groups.sqlite().expect("a SQLite pool"))
            .await
            .expect("the owners role");
    assert!(
        !owner_role.is_empty(),
        "the seeded group names no owners role"
    );

    // Two members, one character apart. Both are members of the group; the role
    // membership and the grid user are written once each, under the Kelvin
    // spelling, so the ASCII member can only reach them through a fold that
    // merges the two and the Kelvin member reaches them under either.
    for member in [ASCII_K, KELVIN_K] {
        sqlx::query(
            "insert into os_groups_membership (GroupID, PrincipalID, SelectedRoleID, \
             Contribution, ListInProfile, AcceptNotices, AccessToken) \
             values (?, ?, ?, 0, 1, 1, '')",
        )
        .bind(EAST)
        .bind(member)
        .bind(NIL)
        .execute(groups.sqlite().expect("a SQLite pool"))
        .await
        .expect("the membership");
    }
    sqlx::query(
        "insert into os_groups_rolemembership (GroupID, RoleID, PrincipalID) \
         values (?, ?, ?)",
    )
    .bind(EAST)
    .bind(&owner_role)
    .bind(KELVIN_K)
    .execute(groups.sqlite().expect("a SQLite pool"))
    .await
    .expect("the role membership");
    groups.close().await;

    // The grid user, through the store the seed writes with: `Online` is what
    // `online_status` answers from, and the user id is bound as text, which is
    // the column both lookup sites key on.
    let users = Pool::open(
        Backend::Sqlite,
        &connection(&sealed.user_db),
        &["GridUserStore"],
    )
    .await
    .expect("a grid user pool");
    let store = GridUserStore::open(users).expect("a grid user store");
    store
        .store(&GridUser {
            user_id: KELVIN_K.to_owned(),
            data: BTreeMap::from([("Online".to_string(), "True".to_string())]),
        })
        .await
        .expect("store the grid user");
    store.close().await;

    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(format!(
                    "METHOD=GETGROUPMEMBERS&RequestingAgentID={NOBODY}&GroupID={EAST}"
                )))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status(), 200, "the reply to the members read");
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    let reply = std::str::from_utf8(&bytes).expect("utf-8").to_string();

    let ascii = member_block(&reply, ASCII_K);
    let kelvin = member_block(&reply, KELVIN_K);
    let owner = member_block(&reply, OWNER);
    // Collected rather than asserted one at a time, so a revert reports every
    // field it moves and not only the first one: a build site moves both members'
    // answers and a read site the Kelvin member's.
    let mut wrong: Vec<String> = Vec::new();
    for (block, field, want, why) in [
        (
            &ascii,
            "IsOwner",
            "False",
            "the member written under the ASCII k holds the owners role, and \
             the only row that holds it is written under the Kelvin sign",
        ),
        (
            &ascii,
            "OnlineStatus",
            "",
            "the member written under the ASCII k found a grid user, and the \
             only one is written under the Kelvin sign",
        ),
        (
            &kelvin,
            "IsOwner",
            "True",
            "the member written under the Kelvin sign holds no role, though the \
             row that holds the owners role is written under its own spelling",
        ),
        (
            &kelvin,
            "OnlineStatus",
            "Online",
            "the member written under the Kelvin sign found no grid user, and the \
             only one is written under its own spelling",
        ),
        (
            &owner,
            "IsOwner",
            "True",
            "the seeded owner is not an owner, so the four answers above would \
             not be evidence of anything",
        ),
    ] {
        let tag = format!("<{field}>{want}</{field}>");
        if !block.contains(&tag) {
            wrong.push(format!("{block} holds no {tag}: {why}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "the four lookups over the principal-id column do not fold by one rule: \
         {wrong:#?}"
    );

    http.close().await;
    sealed.dir.assert_removed();
}

/// The grid user's `Online` and `Login` cells, end to end: `bool.Parse` and
/// `int.Parse` of the pinned runtime take spellings Rust's `str::trim`
/// answers differently, and these are the two columns whose stored text
/// reaches the service unnormalized on every backend — the groups tables'
/// integer columns are cast by the store's read, as the pin's plugin integer
/// reads are, so the four integer sites are pinned at the unit level
/// (`the_six_cell_reads_take_the_probed_runtime_text`) and over the raw-text
/// reads the PostgreSQL store answers.
///
/// Every spelling is one the .NET 10.0.15 probe answers (`docs/found/Q33d.md`
/// records the run): `Online` `True\0` and `\0True` are `bool.Parse` true —
/// a trailing NUL after the word, and a leading NUL, neither of which the
/// integer rule takes and `str::trim` keeps — and `False\u{a0}` with
/// `Login` `\t1700000000\0` answers the date, the whitespace character
/// outside the six trimming and the NUL after the tab trimming. The refuse
/// group's `Online` `\u{1c}True` is outside `White_Space`, so `bool.Parse`
/// throws, `Dispatch`'s catch answers the failure document, and the whole
/// read is refused — a fix that trimmed every control character, or the
/// integer rule applied to the boolean, answers one of the four differently.
///
/// Under `str::trim` the accept group's three members all fail to parse and
/// the first read answers the failure document instead, so `member_block`
/// panics on the missing `<AgentID>`; under the integer rule applied to
/// `Online` the trailing-NUL cell survives while the leading-NUL and NBSP
/// cells are refused — a leading NUL sits outside that rule's trailing-only
/// position and the NBSP outside its six whitespace characters — so those
/// reads answer failure documents and `member_block` panics there too; under
/// a trim of every control character, the refuse group answers a member
/// block instead of the failure document.
#[tokio::test]
async fn the_online_and_login_cells_answer_the_probed_spellings_over_http() {
    const ACCEPT: &str = "00000000-0000-4000-8000-00000000ff01";
    const REJECT: &str = "00000000-0000-4000-8000-00000000ff02";
    const NOBODY: &str = "00000000-0000-4000-8000-ffffffffffff";
    const NIL: &str = "00000000-0000-4000-8000-000000000000";
    const M_ONLINE_NUL: &str = "00000000-0000-4000-8000-00000000ff11";
    const M_LEADING_NUL: &str = "00000000-0000-4000-8000-00000000ff12";
    const M_TRIM_BOTH: &str = "00000000-0000-4000-8000-00000000ff13";
    const M_CONTROL: &str = "00000000-0000-4000-8000-00000000ff21";

    let sealed = sealed("ferroan-groups-cell-edges");
    seed(&sealed.groups_db, &sealed.user_db).await;

    let groups = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a groups pool");
    for (group, name) in [(ACCEPT, "cell-edge accept"), (REJECT, "cell-edge reject")] {
        sqlx::query("insert into os_groups_groups (GroupID, Name, MembershipFee) values (?, ?, 0)")
            .bind(group)
            .bind(name)
            .execute(groups.sqlite().expect("a SQLite pool"))
            .await
            .expect("the group");
    }
    for (member, group) in [
        (M_ONLINE_NUL, ACCEPT),
        (M_LEADING_NUL, ACCEPT),
        (M_TRIM_BOTH, ACCEPT),
        (M_CONTROL, REJECT),
    ] {
        sqlx::query(
            "insert into os_groups_membership (GroupID, PrincipalID, SelectedRoleID, \
             Contribution, ListInProfile, AcceptNotices, AccessToken) \
             values (?, ?, ?, 0, 1, 1, '')",
        )
        .bind(group)
        .bind(member)
        .bind(NIL)
        .execute(groups.sqlite().expect("a SQLite pool"))
        .await
        .expect("the membership");
    }
    groups.close().await;

    // The grid users, through the store the seed writes with: every `Online`
    // spelling below is one the probe answers, and the `Login` text the
    // probe's `int.Parse` takes.
    let users = Pool::open(
        Backend::Sqlite,
        &connection(&sealed.user_db),
        &["GridUserStore"],
    )
    .await
    .expect("a grid user pool");
    let store = GridUserStore::open(users).expect("a grid user store");
    for (user_id, online, login) in [
        (M_ONLINE_NUL, "True\0", None),
        (M_LEADING_NUL, "\0True", None),
        (M_TRIM_BOTH, "False\u{a0}", Some("\t1700000000\0")),
        (M_CONTROL, "\u{1c}True", None),
    ] {
        let mut data = BTreeMap::from([("Online".to_string(), online.to_string())]);
        if let Some(login) = login {
            data.insert("Login".to_string(), login.to_string());
        }
        store
            .store(&GridUser {
                user_id: user_id.to_owned(),
                data,
            })
            .await
            .expect("store the grid user");
    }
    store.close().await;

    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(format!(
                    "METHOD=GETGROUPMEMBERS&RequestingAgentID={NOBODY}&GroupID={ACCEPT}"
                )))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status(), 200, "the reply to the members read");
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    let reply = std::str::from_utf8(&bytes).expect("utf-8").to_string();

    let mut wrong: Vec<String> = Vec::new();
    for (member, field, want, why) in [
        (
            M_ONLINE_NUL,
            "OnlineStatus",
            "Online",
            "the trailing NUL the probe's bool.Parse answers true",
        ),
        (
            M_LEADING_NUL,
            "OnlineStatus",
            "Online",
            "the leading NUL the probe's bool.Parse answers true",
        ),
        (
            M_TRIM_BOTH,
            "OnlineStatus",
            "11/14/2023",
            "the NBSP-trimmed False and the tab-and-NUL Login the probe's int.Parse takes",
        ),
    ] {
        let block = member_block(&reply, member);
        let tag = format!("<{field}>{want}</{field}>");
        if !block.contains(&tag) {
            wrong.push(format!("{block} holds no {tag}: {why}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "the Online and Login cells do not take the probed text: {wrong:#?}"
    );

    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(format!(
                    "METHOD=GETGROUPMEMBERS&RequestingAgentID={NOBODY}&GroupID={REJECT}"
                )))
                .expect("a body"),
        )
        .await
        .expect("a response");
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    let text = std::str::from_utf8(&bytes).expect("utf-8").to_string();
    assert!(
        text.contains("<RESULT>NULL</RESULT>") && text.contains("<REASON>Unknown method</REASON>"),
        "the refused Online cell answers the failure document, got {text}"
    );

    http.close().await;
    sealed.dir.assert_removed();
}

/// Whether the process reported a refusal of `id`. Every bound in this file
/// promises a readout through `docs/LIMITS.md`, and a refusal that reports
/// nothing is the same defect as no refusal at all once a grid is running: the
/// status and the reply alone stay green when the `refuse` call is dropped.
fn refused(id: &str) -> bool {
    ferroan_diag::metrics().contains(&format!(
        "ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}}"
    ))
}

/// The body bound answers 413 before the body is copied, and reports it. The
/// two assertions cover two defects: with no cap the body is read and the
/// parser answers the failure document with a 200, and with the cap and no
/// refusal the status is 413 while no limit id reports.
#[tokio::test]
async fn groups_refuses_a_body_past_the_request_limit() {
    let sealed = sealed("ferroan-groups-limit");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let body = "x".repeat(REQUEST_BYTES + 1);
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(body))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status(), 413);
    assert!(
        refused(ferroan_diag::GROUPS_REQUEST_BYTES),
        "groups.request-bytes reported the refusal"
    );
    http.close().await;
    sealed.dir.assert_removed();
}

/// The `FINDGROUPS` `Query` bound refuses past its cap and answers the failure
/// document, because the pin never sees the text to throw on. The readout is
/// the second half of that promise, as in the body bound above.
#[tokio::test]
async fn groups_refuses_a_query_past_the_search_limit() {
    let sealed = sealed("ferroan-groups-query");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let query = "E".repeat(QUERY_BYTES + 1);
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(format!(
                    "METHOD=FINDGROUPS&RequestingAgentID=00000000-0000-0000-0000-000000000000&Query={query}"
                )))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status(), 200);
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    let text = std::str::from_utf8(&bytes).expect("utf-8");
    assert!(
        text.contains("<REASON>Unknown method</REASON>"),
        "the refusal answers the failure document, got {text}"
    );
    assert!(
        refused(ferroan_diag::GROUPS_QUERY_BYTES),
        "groups.query-bytes reported the refusal"
    );
    http.close().await;
    sealed.dir.assert_removed();
}

/// `http.fields`, the one bound the shared form parser applies that this
/// connector answers rather than propagates, and so the only body that reaches
/// the parser's failure arm at `http.rs` 143.
///
/// No oracle step can carry it, which is why this is a Rust test and not a
/// fixture step. The pin's `ServerUtils.ParseQueryString` (`ServerUtils.cs`
/// 293-353) splits on `&`, decodes each half with `HttpUtility.UrlDecode`,
/// which does not throw on a bad escape, and keeps every name it is given: it
/// has no field cap, no list cap and no path that throws, so a body the two
/// sides answer alike never reaches the arm, and `fixtures/groups/service.json`
/// records only steps whose replies the two compare byte for byte. A body past
/// this cap is one the pin answers in full and Ferroan refuses, which is a
/// divergence the fixture cannot hold and `docs/found/Q33d.md` records.
///
/// The cap is a literal, `ferroan_http::MAX_FIELDS`, for the reason the three
/// Groups caps above are literals: the parser refuses on the name past the cap,
/// so the body carries 4,097 of them and the assertion is about the answer a
/// cap of 4,096 gives. Raising the cap past the body's 4,099 names parses the
/// form, `GETGROUP` runs and answers `Group not found`, and this turns red on
/// the reason.
#[tokio::test]
async fn groups_answers_the_failure_document_past_the_field_limit() {
    let sealed = sealed("ferroan-groups-fields");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let mut body =
        String::from("METHOD=GETGROUP&RequestingAgentID=00000000-0000-0000-0000-000000000000");
    for index in 0..=4096 {
        body.push('&');
        body.push('f');
        body.push_str(&index.to_string());
        body.push_str("=1");
    }
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(body))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status(), 200);
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    let text = std::str::from_utf8(&bytes).expect("utf-8");
    assert!(
        text.contains("<RESULT>NULL</RESULT>") && text.contains("<REASON>Unknown method</REASON>"),
        "a body past the field cap answers the failure document, got {text}"
    );
    assert!(
        refused(ferroan_diag::HTTP_FIELDS),
        "http.fields reported the refusal"
    );
    http.close().await;
    sealed.dir.assert_removed();
}

/// `groups.reply-rows`: one row past the bound on the lightest of the seven
/// numbered reads. The store's own bounds (Q577) count rows and text per
/// read and never fire here, so the rows are written straight into
/// `os_groups_bans` in one transaction until the group's list is exactly the
/// cap plus one, which is the fixture's two bans plus 4,095. Raising or
/// removing the cap turns this red on the reply, and so does a read wired to a
/// handler that never checks it: the reply is this test's own evidence for both.
/// The readout is not. `ferroan_diag`'s counters are process wide, these tests
/// share a process, and the seven-read test below raises the same id, so
/// `refused(GROUPS_REPLY_ROWS)` asks whether the process reported a refusal of
/// the id and not whether this request did. Dropping this read's `refuse` call
/// alone turns this red only while no sibling has raised the id first; the
/// seven-read test below does, so once it has run this test stays green on a
/// handler that never reports, its reply being the failure document either way.
/// Dropping the call everywhere is the mutation that turns this red on the
/// readout without depending on order. The acceptance tests below give the same
/// reason for asserting no `!refused(..)`, and this test sends the cap's own
/// one row past it, so with the acceptance test the two together pin the cap at
/// 4,096 rather than at whatever the constant says.
#[tokio::test]
async fn groups_refuses_a_reply_past_the_row_bound() {
    let sealed = sealed("ferroan-groups-rows");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let group = "00000000-0000-4000-8000-00000000000a";
    let pool = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a groups pool");
    let seeded = ban_count(&pool, group).await;
    let insert = REPLY_ROWS + 1 - seeded;
    assert!(
        insert > 0,
        "the fixture holds {seeded} bans, at or past the cap"
    );
    {
        let mut tx = pool
            .sqlite()
            .expect("a SQLite pool")
            .begin()
            .await
            .expect("a transaction");
        for index in 0..insert {
            sqlx::query(
                "insert into os_groups_bans (GroupID, PrincipalID, BanTime) \
                 values (?, ?, '0')",
            )
            .bind(group)
            .bind(format!("00000000-0000-4000-8000-f0000000{index:04x}"))
            .execute(&mut *tx)
            .await
            .expect("insert a ban");
        }
        tx.commit().await.expect("the commit");
    }
    pool.close().await;

    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(format!(
                    "METHOD=GETBANS&RequestingAgentID=00000000-0000-4000-8000-000000000002&GroupID={group}"
                )))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status(), 200);
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    let text = std::str::from_utf8(&bytes).expect("utf-8");
    assert!(
        text.contains("<REASON>Unknown method</REASON>"),
        "the refusal answers the failure document, got {text}"
    );
    assert!(
        !text.contains("<BANS"),
        "the refusal must not carry a list, got {text}"
    );
    assert!(
        refused(ferroan_diag::GROUPS_REPLY_ROWS),
        "groups.reply-rows reported the refusal"
    );
    http.close().await;
    sealed.dir.assert_removed();
}

/// An id for a flood row. The seed's ids end `00000000000a`, `000000000001` and
/// the like, and the ban tests' end `f0000000xxxx`, so an `ff` prefix collides
/// with neither and the rows the flood writes are the only ones it writes.
fn flood_id(index: i64) -> String {
    format!("00000000-0000-4000-8000-ff{index:010x}")
}

/// One row past the cap in every table a numbered read selects from, so each of
/// the reads `groups_refuses_a_reply_past_the_row_bound_at_every_read` covers
/// has rows of its own to refuse. Every count is read before the transaction
/// opens and its insert sized against it, as `ban_count` does, so a fixture that
/// grows a row leaves the table at the cap plus one rather than at two caps plus
/// one.
///
/// The rows are ones a record can be built from, so a read whose bound is gone
/// answers a list instead of failing on a column the flood left empty: the
/// memberships for `agent` name the flooded groups, the role memberships for
/// `agent` name the flooded roles, and a flooded group carries a nil id in the
/// three columns the membership record parses as `FounderID`, `InsigniaID` and
/// `SelectedRoleID`, because an empty text there is a refusal of its own and
/// would answer the failure document the bound answers too — which is what made
/// the membership case pass for the wrong reason until the mutation run named
/// it.
///
/// Two tables are not flooded. The group's own membership rows are not, because
/// `GETGROUPMEMBERS` carries no count of the service's since Q824; the role
/// memberships still are, because `GETAGENTROLES` reads them by `PrincipalID`
/// alone and the count is taken on the `GroupID` and `PrincipalID` pair, of which
/// the group holds at least as many rows. The notices are not, because since
/// Q824 `GETNOTICES` answers the newest of a list past the cap instead of
/// refusing it, and `a_notice_list_past_the_cap_answers_the_newest_rows` seeds
/// the notices of a group of its own, with stamps that differ so that "newest"
/// is something a reply can be read against.
async fn flood_every_read(pool: &Pool, group: &str, agent: &str) {
    let nil = "00000000-0000-0000-0000-000000000000";

    // The counts are read before the transaction opens, on the pool's other
    // connections. This SQLite is in its rollback-journal mode, so a read that
    // arrives while the transaction holds the write lock waits out
    // `busy_timeout` and then answers `database is locked`, which is what a
    // count taken between two of the insert loops did.
    let listed: i64 = sqlx::query_scalar(
        "select count(*) from os_groups_groups where ShowInList = 1 \
         and lower(Name) like '%flood%'",
    )
    .fetch_one(pool.sqlite().expect("a SQLite pool"))
    .await
    .expect("the listed group count");
    let memberships: i64 =
        sqlx::query_scalar("select count(*) from os_groups_membership where PrincipalID = ?")
            .bind(agent)
            .fetch_one(pool.sqlite().expect("a SQLite pool"))
            .await
            .expect("the membership count");
    let roles: i64 = sqlx::query_scalar("select count(*) from os_groups_roles where GroupID = ?")
        .bind(group)
        .fetch_one(pool.sqlite().expect("a SQLite pool"))
        .await
        .expect("the role count");
    let role_memberships: i64 = sqlx::query_scalar(
        "select count(*) from os_groups_rolemembership \
         where GroupID = ? and PrincipalID = ?",
    )
    .bind(group)
    .bind(agent)
    .fetch_one(pool.sqlite().expect("a SQLite pool"))
    .await
    .expect("the role membership count");
    let group_insert = REPLY_ROWS + 1 - listed;
    let membership_insert = REPLY_ROWS + 1 - memberships;
    let role_insert = REPLY_ROWS + 1 - roles;
    let role_member_insert = REPLY_ROWS + 1 - role_memberships;
    assert!(
        group_insert > 0,
        "the seed lists {listed} groups matching the flood, at or past the cap"
    );
    assert!(
        membership_insert > 0,
        "the seed holds {memberships} memberships of the agent, at or past the cap"
    );
    assert!(
        role_insert > 0,
        "the seed holds {roles} roles of the group, at or past the cap"
    );
    assert!(
        role_member_insert > 0,
        "the seed holds {role_memberships} of the agent's roles in the group, at or past the cap"
    );

    let mut tx = pool
        .sqlite()
        .expect("a SQLite pool")
        .begin()
        .await
        .expect("a transaction");
    flood_rows(
        &mut tx,
        "insert into os_groups_groups (GroupID, Location, Name, Charter, \
         InsigniaID, FounderID, MembershipFee, OpenEnrollment, ShowInList, \
         AllowPublish, MaturePublish, OwnerRoleID) values ",
        "(?, '', ?, '', ?, ?, 0, '', 1, 0, 0, ?)",
        &(0..group_insert)
            .map(|index| {
                vec![
                    flood_id(index),
                    format!("flood-{index}"),
                    nil.to_owned(),
                    nil.to_owned(),
                    nil.to_owned(),
                ]
            })
            .collect::<Vec<Vec<String>>>(),
    )
    .await;
    flood_rows(
        &mut tx,
        "insert into os_groups_membership (GroupID, PrincipalID, SelectedRoleID, \
         Contribution, ListInProfile, AcceptNotices, AccessToken) values ",
        "(?, ?, ?, 0, 1, 1, ?)",
        &(0..membership_insert)
            .map(|index| {
                vec![
                    flood_id(index),
                    agent.to_owned(),
                    nil.to_owned(),
                    nil.to_owned(),
                ]
            })
            .collect::<Vec<Vec<String>>>(),
    )
    .await;
    flood_rows(
        &mut tx,
        "insert into os_groups_roles (GroupID, RoleID, Name, Description, Title, Powers) \
         values ",
        "(?, ?, ?, '', ?, 0)",
        &(0..role_insert)
            .map(|index| {
                vec![
                    group.to_owned(),
                    flood_id(index),
                    format!("flood-{index}"),
                    format!("title-{index}"),
                ]
            })
            .collect::<Vec<Vec<String>>>(),
    )
    .await;
    flood_rows(
        &mut tx,
        "insert into os_groups_rolemembership (GroupID, RoleID, PrincipalID) values ",
        "(?, ?, ?)",
        &(0..role_member_insert)
            .map(|index| vec![group.to_owned(), flood_id(index), agent.to_owned()])
            .collect::<Vec<Vec<String>>>(),
    )
    .await;
    tx.commit().await.expect("the commit");
}

/// Rows per statement in the flood. The placeholder lists `flood_every_read`
/// passes bind five, four, four and three values, the widest being
/// `os_groups_groups`' `(?, '', ?, '', ?, ?, 0, '', 1, 0, 0, ?)`, so 64 rows of
/// it is 320 parameters. That leaves the batch far under the limit the SQLite
/// this crate builds takes: `libsqlite3-sys` 0.30.1 vendors 3.46.0, whose
/// default `SQLITE_MAX_VARIABLE_NUMBER` is 32766 and which nothing in this
/// repository overrides. One statement per row is 4,097 prepares and round trips
/// per table — minutes of the first table alone on a machine other lanes are
/// building on.
const FLOOD_BATCH: usize = 64;

/// Insert `rows` in batches, one statement per batch: `head` names the table and
/// its columns and ends at `values `, `per_row` is one row's placeholder list,
/// and each row is the values for that list in order.
async fn flood_rows(
    tx: &mut sqlx::sqlite::SqliteTransaction<'_>,
    head: &str,
    per_row: &str,
    rows: &[Vec<String>],
) {
    for chunk in rows.chunks(FLOOD_BATCH) {
        let mut sql = String::from(head);
        for position in 0..chunk.len() {
            if position > 0 {
                sql.push(',');
            }
            sql.push_str(per_row);
        }
        let mut query = sqlx::query(&sql);
        for row in chunk {
            for value in row {
                query = query.bind(value.as_str());
            }
        }
        query.execute(&mut **tx).await.expect("the flood rows");
    }
}

/// `groups.reply-rows` at the other four reads the limit's row in
/// `docs/LIMITS.md` names. The test above pushes `GETBANS` past the cap; the
/// same cap bounds `GETGROUPROLES`, `GETAGENTROLES`, `FINDGROUPS` and the
/// membership list `GETMEMBERSHIP` with `ALL`, and a read wired to a handler
/// that never calls `bound` or `bound_rows` would leave those four answering in
/// full with every other test in this file green.
///
/// Three reads are not among them, and each left for a reason of its own.
/// `GETGROUPMEMBERS` and `GETROLEMEMBERS` carry no count of the service's since
/// Q824: the pin answers every member and every role membership of a group, so
/// `a_group_of_5000_members_in_two_roles_answers_every_row` reads them past the
/// cap instead. `GETNOTICES` did until the same item (Q824), and now answers the
/// newest of a list past the cap with a readout rather than the failure
/// document, which `a_notice_list_past_the_cap_answers_the_newest_rows` reads.
///
/// What each case proves is its own reply: the failure document, and a
/// `<RESULT>` carrying no value, which a list never does. The readout is
/// asserted once for the whole test rather than per case, for the reason the
/// acceptance tests give at their own head — `ferroan_diag`'s counters are
/// process wide and these tests share a process, so a per-case `refused(..)`
/// would be satisfied by a sibling. The cases are collected rather than asserted
/// one at a time so that the assertion names every read that answered a list,
/// not only the first, which is what makes one mutation of `bound_rows` prove
/// all four.
#[tokio::test]
async fn groups_refuses_a_reply_past_the_row_bound_at_every_read() {
    let sealed = sealed("ferroan-groups-rows-every");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let group = "00000000-0000-4000-8000-00000000000a";
    let agent = "00000000-0000-4000-8000-000000000001";
    let pool = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a groups pool");
    flood_every_read(&pool, group, agent).await;
    pool.close().await;

    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let cases = [
        (
            "FINDGROUPS",
            format!("METHOD=FINDGROUPS&RequestingAgentID={agent}&Query=flood"),
        ),
        (
            "GETGROUPROLES",
            format!("METHOD=GETGROUPROLES&RequestingAgentID={agent}&GroupID={group}"),
        ),
        (
            "GETAGENTROLES",
            format!(
                "METHOD=GETAGENTROLES&RequestingAgentID={agent}&GroupID={group}&AgentID={agent}"
            ),
        ),
        (
            "GETMEMBERSHIP",
            format!("METHOD=GETMEMBERSHIP&RequestingAgentID={agent}&AgentID={agent}&ALL=true"),
        ),
    ];
    let mut answered: Vec<(&str, String)> = Vec::new();
    for (method, body) in &cases {
        let response = http
            .clone()
            .into_router()
            .oneshot(
                Request::post("/groups")
                    .body(Body::from(body.clone()))
                    .expect("a body"),
            )
            .await
            .expect("a response");
        assert_eq!(
            response.status(),
            200,
            "{method}: a refused read is answered, not an HTTP error"
        );
        let bytes = to_bytes(response.into_body(), 8 << 20)
            .await
            .expect("a body");
        let text = std::str::from_utf8(&bytes).expect("utf-8");
        // A read that answered in full carries 4,097 numbered records, and a
        // failure message the size of one of those is unreadable.
        if !text.contains("<RESULT>NULL</RESULT>")
            || !text.contains("<REASON>Unknown method</REASON>")
        {
            answered.push((*method, text.chars().take(200).collect()));
        }
    }
    assert!(
        answered.is_empty(),
        "these reads answered a list past the cap instead of the failure document: {answered:#?}"
    );
    assert!(
        refused(ferroan_diag::GROUPS_REPLY_ROWS),
        "groups.reply-rows reported the refusals"
    );
    http.close().await;
    sealed.dir.assert_removed();
}

/// The three bounds each accept exactly at their limit, which no refusal test
/// above can show: a cap of 4,095 rows, an 8,191-byte `Query` or a body one
/// byte under 1 MiB would refuse the limit value and still pass every refusal
/// test, because each of those sends one row, one byte or one body past its cap
/// rather than the cap itself. Each test below sends the cap and asserts the
/// reply the cap is meant to allow, so the three bounds are pinned to their
/// `docs/LIMITS.md` values from both sides.
///
/// None of them asserts that the readout stayed quiet. `ferroan_diag`'s
/// counters are process wide and these tests share a process with the three
/// refusal tests above, so a `!refused(..)` assertion would race them; the
/// reply each one asserts is the evidence that no refusal happened.
///
/// `groups.request-bytes` and `groups.query-bytes` are the same limit twice:
/// `ferroan_http::MAX_QUERY_BYTES` is 1 MiB too, and `parse_query_string`
/// refuses past it with its own id, so a body one byte over would answer the
/// HTTP bound's refusal rather than this one's. The first test below stays at
/// the limit, where both accept, and its `GETGROUP` names a
/// `RequestingAgentID` because `HandleGetGroup` answers `Bad network data`
/// without one (the pin's 301-302) — a reply that would read as a bound
/// failure and is not.
#[tokio::test]
async fn groups_accepts_a_body_at_the_request_limit() {
    let sealed = sealed("ferroan-groups-limit-accept");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let prefix = "METHOD=GETGROUP&RequestingAgentID=00000000-0000-4000-8000-ffffffffffff&GroupID=00000000-0000-4000-8000-00000000000a&p=";
    let body = format!("{prefix}{}", "x".repeat(REQUEST_BYTES - prefix.len()));
    assert_eq!(
        body.len(),
        REQUEST_BYTES,
        "the body is the limit, not a byte under or over it"
    );
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(body))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(
        response.status(),
        200,
        "a body at the limit is read, not answered with a 413"
    );
    let bytes = to_bytes(response.into_body(), 4 << 20)
        .await
        .expect("a body");
    let text = std::str::from_utf8(&bytes).expect("utf-8");
    assert!(
        text.contains("<GroupName>East</GroupName>"),
        "the whole body was parsed and reached the handler, got {text}"
    );
    http.close().await;
    sealed.dir.assert_removed();
}

/// `groups.query-bytes`: a `Query` of exactly the limit is searched, and the
/// answer is the no-hits document the pin gives a search that matches nothing,
/// which a refused query never reaches. The text is longer than every group
/// name the seed holds, so the search cannot match whatever the seed says.
#[tokio::test]
async fn groups_accepts_a_query_at_the_search_limit() {
    let sealed = sealed("ferroan-groups-query-accept");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let query = "z".repeat(QUERY_BYTES);
    assert_eq!(query.len(), QUERY_BYTES);
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(format!(
                    "METHOD=FINDGROUPS&RequestingAgentID=00000000-0000-4000-8000-ffffffffffff&Query={query}"
                )))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status(), 200);
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    let text = std::str::from_utf8(&bytes).expect("utf-8");
    assert!(
        text.contains("<REASON>No hits</REASON>"),
        "the query at the limit was searched, got {text}"
    );
    http.close().await;
    sealed.dir.assert_removed();
}

/// `groups.reply-rows`: exactly the cap is answered in full. The count of `b-`
/// elements is the cap, so a cap of 4,095 turns this red on the count and a cap
/// of 4,097 turns `groups_refuses_a_reply_past_the_row_bound` red on its reply.
/// The number of rows to add is read from the store rather than written as a
/// constant, so the test stays at the cap if the fixture's own bans change.
#[tokio::test]
async fn groups_accepts_a_reply_at_the_row_bound() {
    let sealed = sealed("ferroan-groups-rows-accept");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let group = "00000000-0000-4000-8000-00000000000a";
    let pool = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a groups pool");
    let seeded = ban_count(&pool, group).await;
    let insert = REPLY_ROWS - seeded;
    assert!(
        insert > 0,
        "the fixture holds {seeded} bans, at or past the cap"
    );
    {
        let mut tx = pool
            .sqlite()
            .expect("a SQLite pool")
            .begin()
            .await
            .expect("a transaction");
        for index in 0..insert {
            sqlx::query(
                "insert into os_groups_bans (GroupID, PrincipalID, BanTime) \
                 values (?, ?, '0')",
            )
            .bind(group)
            .bind(format!("00000000-0000-4000-8000-f0000000{index:04x}"))
            .execute(&mut *tx)
            .await
            .expect("insert a ban");
        }
        tx.commit().await.expect("the commit");
    }
    pool.close().await;

    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(format!(
                    "METHOD=GETBANS&RequestingAgentID=00000000-0000-4000-8000-000000000002&GroupID={group}"
                )))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status(), 200);
    let bytes = to_bytes(response.into_body(), 4 << 20)
        .await
        .expect("a body");
    let text = std::str::from_utf8(&bytes).expect("utf-8");
    assert!(
        text.contains("<BANS type=\"List\">"),
        "a list at the cap is still a list, got {}",
        &text[..text.floor_char_boundary(200)]
    );
    assert_eq!(
        text.matches("<b-").count(),
        REPLY_ROWS as usize,
        "every row at the cap is answered, not the first few and not one short"
    );
    http.close().await;
    sealed.dir.assert_removed();
}

/// A principal of the crowd group below, and a role of it: a `c8` and a `c9`
/// tail, which the seed's ids, the flood's `ff` and the ban tests' `f0000000`
/// each leave alone.
fn crowd_principal(index: i64) -> String {
    format!("00000000-0000-4000-8000-c8{index:010x}")
}

fn crowd_role(index: i64) -> String {
    format!("00000000-0000-4000-8000-c9{index:010x}")
}

/// The group Q824's first point names: `members` principals, each holding one
/// of `roles` roles of the group. It answers the two lists the point raises —
/// `GETGROUPMEMBERS`' `members` rows and `GETROLEMEMBERS`' `members * roles` —
/// in full.
///
/// The group is one this writes rather than the fixture's, so both counts are
/// exact: the two handlers read by `GroupID` alone, and the seeded East group
/// already holds members and role memberships of its own. The rows carry the
/// same columns the flood writes, with nil in the three a record parses, so
/// every row answers a record instead of a refusal of its own.
async fn flood_crowd_group(pool: &Pool, group: &str, members: i64, roles: i64) -> Vec<String> {
    let nil = "00000000-0000-4000-8000-000000000000";
    let role_ids: Vec<String> = (0..roles).map(crowd_role).collect();
    let principals: Vec<String> = (0..members).map(crowd_principal).collect();
    let mut tx = pool
        .sqlite()
        .expect("a SQLite pool")
        .begin()
        .await
        .expect("a transaction");
    flood_rows(
        &mut tx,
        "insert into os_groups_groups (GroupID, Location, Name, Charter, \
         InsigniaID, FounderID, MembershipFee, OpenEnrollment, ShowInList, \
         AllowPublish, MaturePublish, OwnerRoleID) values ",
        "(?, '', ?, '', ?, ?, 0, '', 1, 0, 0, ?)",
        &[vec![
            group.to_owned(),
            "q824-crowd".to_owned(),
            nil.to_owned(),
            nil.to_owned(),
            nil.to_owned(),
        ]],
    )
    .await;
    flood_rows(
        &mut tx,
        "insert into os_groups_roles (GroupID, RoleID, Name, Description, Title, Powers) values ",
        "(?, ?, ?, '', ?, 0)",
        &role_ids
            .iter()
            .enumerate()
            .map(|(position, role)| {
                vec![
                    group.to_owned(),
                    role.clone(),
                    format!("q824-role-{position}"),
                    "q824-title".to_owned(),
                ]
            })
            .collect::<Vec<Vec<String>>>(),
    )
    .await;
    flood_rows(
        &mut tx,
        "insert into os_groups_membership (GroupID, PrincipalID, SelectedRoleID, \
         Contribution, ListInProfile, AcceptNotices, AccessToken) values ",
        "(?, ?, ?, 0, 1, 1, ?)",
        &principals
            .iter()
            .map(|principal| {
                vec![
                    group.to_owned(),
                    principal.clone(),
                    nil.to_owned(),
                    nil.to_owned(),
                ]
            })
            .collect::<Vec<Vec<String>>>(),
    )
    .await;
    let mut held: Vec<Vec<String>> = Vec::new();
    for principal in &principals {
        for role in &role_ids {
            held.push(vec![group.to_owned(), role.clone(), principal.clone()]);
        }
    }
    flood_rows(
        &mut tx,
        "insert into os_groups_rolemembership (GroupID, RoleID, PrincipalID) values ",
        "(?, ?, ?)",
        &held,
    )
    .await;
    tx.commit().await.expect("the commit");
    principals
}

/// A group of 5,000 members, each in two roles (Q824): both member lists answer
/// every row, past the 4,096 `groups.reply-rows` used to bound them before.
///
/// The pin's notice fan-out walks the member list of the whole group
/// (`GroupsModule.cs` 516, `foreach (GroupMembersData member in
/// m_groupData.GetGroupMembers(...))`), and the region reads a groups limit as
/// a store failure that leaves the membership map empty, so a cap of 4,096
/// there stopped a notice at the 4,097th member and made every group cell of a
/// larger group read as non-member. What bounds these two lists now is the
/// store's own `groups.store-rows` and `groups.store-row-bytes`, which refuse
/// a read past 100,000 rows or 64 MiB of text.
///
/// The requester is one of the 5,000, so neither list is filtered: an outsider
/// reads only the members of a visible role, and these two roles carry no
/// powers at all.
#[tokio::test]
async fn a_group_of_5000_members_in_two_roles_answers_every_row() {
    const MEMBERS: i64 = 5_000;
    const ROLES: i64 = 2;
    const GROUP: &str = "00000000-0000-4000-8000-000000000c84";

    let sealed = sealed("ferroan-groups-crowd");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let pool = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a groups pool");
    let principals = flood_crowd_group(&pool, GROUP, MEMBERS, ROLES).await;
    pool.close().await;
    let insider = principals[0].clone();

    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    for (method, tag, want) in [
        ("GETGROUPMEMBERS", "<m-", MEMBERS as usize),
        ("GETROLEMEMBERS", "<rm-", (MEMBERS * ROLES) as usize),
    ] {
        let response = http
            .clone()
            .into_router()
            .oneshot(
                Request::post("/groups")
                    .body(Body::from(format!(
                        "METHOD={method}&RequestingAgentID={insider}&GroupID={GROUP}"
                    )))
                    .expect("a body"),
            )
            .await
            .expect("a response");
        assert_eq!(
            response.status(),
            200,
            "{method}: a group past the old cap is answered, not an HTTP error"
        );
        let bytes = to_bytes(response.into_body(), 8 << 20)
            .await
            .expect("a body");
        let text = std::str::from_utf8(&bytes).expect("utf-8");
        assert!(
            !text.contains("<REASON>"),
            "{method}: {want} rows is a list, not the failure document"
        );
        assert_eq!(
            text.matches(tag).count(),
            want,
            "{method}: every row of the list is answered, not the first 4,096 and \
             not one short"
        );
    }
    http.close().await;
    sealed.dir.assert_removed();
}

/// The `TMStamp` the first seeded notice carries. Each notice after it is one
/// second later, so the newest of a group is its last index and the order a
/// reply answers is an order the seed fixed.
const NOTICE_STAMP: i64 = 1_700_000_000;

/// The agent every `GETNOTICES` below asks as. The handler reads its presence
/// and nothing else, so this is the seed's first agent rather than a member of
/// either group.
const NOTICE_REQUESTER: &str = "00000000-0000-4000-8000-000000000001";

/// `count` notices of one group, each with a `TMStamp` one second after the last
/// and a subject naming its index, so a reply can be read against which notices
/// it kept and which it dropped.
///
/// `GETNOTICES` reads the notices table and nothing else — the handler takes the
/// `GroupID` and calls `GetGroupNotices`, which asks the store for the group's
/// rows — so the group itself is not created here.
///
/// `tag` separates two groups' notice ids, which `os_groups_notices` requires:
/// `NoticeID` is unique across the table and not within a group, so the two
/// groups of `a_notice_list_past_the_cap_answers_the_newest_rows` would collide
/// on the same index without one.
async fn flood_notices(pool: &Pool, group: &str, tag: &str, count: i64) {
    let nil = "00000000-0000-0000-0000-000000000000";
    let mut tx = pool
        .sqlite()
        .expect("a SQLite pool")
        .begin()
        .await
        .expect("a transaction");
    flood_rows(
        &mut tx,
        "insert into os_groups_notices (GroupID, NoticeID, TMStamp, FromName, Subject, \
         Message, HasAttachment, AttachmentType, AttachmentName, AttachmentItemID, \
         AttachmentOwnerID) values ",
        "(?, ?, ?, 'flood', ?, 'flood', 0, 0, '', ?, '')",
        &(0..count)
            .map(|index| {
                vec![
                    group.to_owned(),
                    format!("00000000-0000-4000-8000-{tag}{index:010x}"),
                    (NOTICE_STAMP + index).to_string(),
                    format!("notice-{index}"),
                    nil.to_owned(),
                ]
            })
            .collect::<Vec<Vec<String>>>(),
    )
    .await;
    tx.commit().await.expect("the commit");
}

/// One group's `GETNOTICES` reply, as text.
async fn notices_reply(http: &GroupsHttp, group: &str) -> String {
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/groups")
                .body(Body::from(format!(
                    "METHOD=GETNOTICES&RequestingAgentID={NOTICE_REQUESTER}&GroupID={group}"
                )))
                .expect("a body"),
        )
        .await
        .expect("a response");
    assert_eq!(
        response.status(),
        200,
        "a notice list is answered, not an HTTP error"
    );
    let bytes = to_bytes(response.into_body(), 8 << 20)
        .await
        .expect("a body");
    std::str::from_utf8(&bytes).expect("utf-8").to_owned()
}

/// How many times a limit id has reported one action through ferroan-diag, the
/// readout every bound promises. `refused` asks whether an id appears at all,
/// which cannot tell one test's hit from a sibling's in the same process; a
/// snapshot around one request and the difference from it can. This id reports
/// an action no bound in this file reports, so the delta is the assertion that
/// names the truncation and not merely a counter that moved.
fn limit_hits(id: &str, action: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// A notice list past `groups.notice-list-rows` answers its newest rows with a
/// readout instead of the failure document (Q824), and a list at the cap answers
/// all of them and reports nothing.
///
/// The pin caps neither list: `GetGroupNotices` walks the `NoticeData[]`
/// `RetrieveNotices` returned and numbers it `n-` in that order, and no
/// backend's `RetrieveNotices` carries an `ORDER BY`. So which rows a list past
/// the cap keeps is Ferroan's own reading of the bound — the notice's own
/// `TMStamp`, the Unix seconds the record carries as `Timestamp`, newest first,
/// ties keeping the store's order — and the readout is what makes the dropped
/// rows visible rather than silently gone. The two arms are one test because
/// what separates them is one comparison, and a bound written `>=` instead of
/// `>` answers the arm at the cap one row short and reports a hit it should not.
#[tokio::test]
async fn a_notice_list_past_the_cap_answers_the_newest_rows() {
    const AT_CAP: i64 = 4_096;
    const FULL: &str = "00000000-0000-4000-8000-000000000c85";
    const CROWDED: &str = "00000000-0000-4000-8000-000000000c86";

    let sealed = sealed("ferroan-groups-notice-cap");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let pool = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a groups pool");
    flood_notices(&pool, FULL, "e5", AT_CAP).await;
    flood_notices(&pool, CROWDED, "e6", AT_CAP + 1).await;
    // The premise of the two arms, counted in the store rather than assumed
    // from the seed: one group holds exactly the cap and the other one row past
    // it, and nothing else holds a notice of either.
    for (group, want) in [(FULL, AT_CAP), (CROWDED, AT_CAP + 1)] {
        let held: i64 =
            sqlx::query_scalar("select count(*) from os_groups_notices where GroupID = ?")
                .bind(group)
                .fetch_one(pool.sqlite().expect("a SQLite pool"))
                .await
                .expect("the notice count");
        assert_eq!(held, want, "{group} holds what its arm reads");
    }
    pool.close().await;

    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let before = limit_hits(ferroan_diag::GROUPS_NOTICE_LIST_ROWS, "truncate");

    let text = notices_reply(&http, FULL).await;
    assert!(
        !text.contains("<REASON>"),
        "a list at the cap is a list, not the failure document"
    );
    assert_eq!(
        text.matches("<n-").count(),
        AT_CAP as usize,
        "a list at the cap answers every notice"
    );
    assert_eq!(
        limit_hits(ferroan_diag::GROUPS_NOTICE_LIST_ROWS, "truncate"),
        before,
        "a list at the cap is not past it, so it reports nothing"
    );

    let text = notices_reply(&http, CROWDED).await;
    assert!(
        !text.contains("<REASON>"),
        "a notice list past the cap is a list, not the failure document"
    );
    assert_eq!(
        text.matches("<n-").count(),
        AT_CAP as usize,
        "a list past the cap answers the cap, not all 4,097 and not one short"
    );
    assert!(
        text.contains(&format!("notice-{}", AT_CAP)),
        "the newest notice is one of the rows kept"
    );
    assert!(
        !text.contains("notice-0"),
        "the oldest notice is the one the bound drops"
    );
    assert_eq!(
        limit_hits(ferroan_diag::GROUPS_NOTICE_LIST_ROWS, "truncate"),
        before + 1,
        "the truncation reports the count the list would have reached"
    );
    http.close().await;
    sealed.dir.assert_removed();
}

/// The three powers constants of a created group, on the wire, and the
/// randomness of two creations.
///
/// The fixture's `putgroup add` dump pins the stored `Powers` column of the
/// three roles and the reply pins the group record; what no recorded step
/// carries is the roles list of a created group read back over the wire — the
/// pin's own `RetrieveRoles` (SQLiteGroupsData.cs 111) has no `ORDER BY`, so
/// that reply's block order answers in the order the store happens to answer
/// two random role ids in, and `docs/found/Q33e.md` records the run that
/// measured one order swap in ten generate runs. This test reads the reply
/// block by block, by name, so the assertion holds under either order, and it
/// creates two groups so the three `UUID.Random()` draws (`GroupsService.cs`
/// 183, 192 and 197) are shown to be the run's own randomness: non-nil,
/// distinct within a group, and distinct between the two.
#[tokio::test]
async fn a_created_group_answers_its_roles_powers_over_the_wire() {
    const OWNER: &str = "00000000-0000-4000-8000-000000000002";
    const NOBODY: &str = "00000000-0000-4000-8000-ffffffffffff";
    const NIL: &str = "00000000-0000-0000-0000-000000000000";
    // The masks `CreateGroup` stores, as the dump behind `putgroup add`
    // records them and as OpenMetaverse's enum answers (the dump
    // `docs/found/Q33e.md` carries).
    const EVERYONE: &str = "62672565501952";
    const OFFICERS: &str = "560750921775310";
    const OWNERS: &str = "4503599627370494";

    let sealed = sealed("ferroan-groups-created-roles");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");

    let mut draws: Vec<(String, String, String)> = Vec::new();
    for name in ["Wire Group One", "Wire Group Two"] {
        let reply = post_text(
            &http,
            &format!(
                "METHOD=PUTGROUP&OP=ADD&RequestingAgentID={OWNER}&GroupName={}\
                 &Charter=w&ShownInList=True&InsigniaID={NOBODY}&MembershipFee=0\
                 &OpenEnrollment=True&AllowPublish=False&MaturePublish=False&FounderID={OWNER}",
                name.replace(' ', "%20")
            ),
        )
        .await;
        let group_id = element(&reply, "GroupID").expect("the created group's id");
        let owner_role_id = element(&reply, "OwnerRoleID").expect("the owners role id");
        for (what, id) in [("group", &group_id), ("owners role", &owner_role_id)] {
            assert_ne!(id, NIL, "the created group's {what} is nil");
            assert!(
                Uuid::parse_str(id).is_ok(),
                "the created group's {what} {id} is not an id"
            );
        }
        assert_ne!(group_id, owner_role_id, "the two draws collided");

        let roles = post_text(
            &http,
            &format!("METHOD=GETGROUPROLES&RequestingAgentID={NOBODY}&GroupID={group_id}"),
        )
        .await;
        assert_eq!(
            roles.matches("<r-").count(),
            3,
            "a created group holds exactly three roles, got {roles}"
        );
        let mut officers = String::new();
        for (role, powers) in [
            ("Everyone", EVERYONE),
            ("Officers", OFFICERS),
            ("Owners", OWNERS),
        ] {
            let block = role_block(&roles, role);
            assert!(
                block.contains(&format!("<Powers>{powers}</Powers>")),
                "the {role} role of {name} answers {powers} on the wire, got {block}"
            );
            if role == "Officers" {
                officers = element(&block, "RoleID").expect("the officers role id");
            }
        }
        assert_ne!(officers, NIL, "the officers role is nil");
        assert_ne!(
            officers, group_id,
            "the officers draw collided with the group"
        );
        assert_ne!(
            officers, owner_role_id,
            "the officers draw collided with the owners role"
        );
        draws.push((group_id, owner_role_id, officers));
    }
    for (what, first, second) in [
        ("group", &draws[0].0, &draws[1].0),
        ("owners role", &draws[0].1, &draws[1].1),
        ("officers role", &draws[0].2, &draws[1].2),
    ] {
        assert_ne!(first, second, "two creations drew the same {what}");
    }
    http.close().await;
    sealed.dir.assert_removed();
}

/// The three volatile cells are the run's own clock.
///
/// The fixture records them as `<stamp>`, which proves the two sides wrote the
/// same shape and not that either wrote its own time: a write that stamped
/// zero, or a constant, would leave that literal on both sides and the
/// comparison would stay green. This test drives one write of each kind over
/// HTTP and reads the cell each left in this run's store: the notice's
/// `TMStamp` is `((uint)Util.UnixTimeSinceEpoch()).ToString()`
/// (`GroupsService.cs` 1156), the ban's `BanTime` the signed `int` seconds
/// (1313), and the invite's `TMStamp` the column's `CURRENT_TIMESTAMP` text —
/// and each must fall inside the window around this test's own two `Utc::now`
/// reads, the assertion the replay's normalization makes and then discards.
#[tokio::test]
async fn the_write_stamps_are_the_runs_own_clock() {
    const EAST: &str = "00000000-0000-4000-8000-00000000000a";
    const OWNER: &str = "00000000-0000-4000-8000-000000000002";
    const LAND: &str = "00000000-0000-4000-8000-000000000010";
    const NOTICE: &str = "00000000-0000-4000-8000-00000000ff01";
    const BANNED: &str = "00000000-0000-4000-8000-00000000ff02";
    const INVITE: &str = "00000000-0000-4000-8000-00000000ff03";
    const INVITEE: &str = "00000000-0000-4000-8000-00000000ff04";

    let sealed = sealed("ferroan-groups-stamps");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");

    let start = chrono::Utc::now();
    let notice = post_text(
        &http,
        &format!(
            "METHOD=ADDNOTICE&RequestingAgentID={OWNER}&GroupID={EAST}&NoticeID={NOTICE}\
             &FromName=Ann&Subject=s&Message=m&HasAttachment=False"
        ),
    )
    .await;
    assert!(
        notice.contains("<RESULT>True</RESULT>"),
        "the notice was written, got {notice}"
    );
    let ban = post_text(
        &http,
        &format!("METHOD=BAN&OP=ADD&RequestingAgentID={OWNER}&GroupID={EAST}&AgentIDs={BANNED}"),
    )
    .await;
    assert!(
        ban.contains("<RESULT>true</RESULT>"),
        "the ban was written, got {ban}"
    );
    let invite = post_text(
        &http,
        &format!(
            "METHOD=INVITE&OP=ADD&RequestingAgentID={OWNER}&InviteID={INVITE}\
             &GroupID={EAST}&RoleID={LAND}&AgentID={INVITEE}"
        ),
    )
    .await;
    assert!(
        invite.contains("<RESULT>True</RESULT>"),
        "the invite was written, got {invite}"
    );
    let end = chrono::Utc::now();

    let pool = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a stamp pool");
    let stamp: i64 = sqlx::query_scalar("select TMStamp from os_groups_notices where NoticeID = ?")
        .bind(NOTICE)
        .fetch_one(pool.sqlite().expect("a SQLite pool"))
        .await
        .expect("the notice stamp");
    assert!(
        seconds_in_window(stamp, start, end),
        "the notice's TMStamp {stamp} is not the run's own clock [{}, {}]",
        start.timestamp(),
        end.timestamp()
    );
    let ban_time: i64 = sqlx::query_scalar(
        "select BanTime from os_groups_bans where GroupID = ? and PrincipalID = ?",
    )
    .bind(EAST)
    .bind(BANNED)
    .fetch_one(pool.sqlite().expect("a SQLite pool"))
    .await
    .expect("the ban time");
    assert!(
        seconds_in_window(ban_time, start, end),
        "the ban's BanTime {ban_time} is not the run's own clock"
    );
    let invite_stamp: String =
        sqlx::query_scalar("select TMStamp from os_groups_invites where InviteID = ?")
            .bind(INVITE)
            .fetch_one(pool.sqlite().expect("a SQLite pool"))
            .await
            .expect("the invite stamp");
    let low = (start - chrono::Duration::seconds(STAMP_MARGIN_SECONDS))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    let high = (end + chrono::Duration::seconds(STAMP_MARGIN_SECONDS))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    assert!(
        invite_stamp >= low && invite_stamp <= high,
        "the invite's TMStamp {invite_stamp} is not the run's own clock [{low}, {high}]"
    );
    pool.close().await;
    http.close().await;
    sealed.dir.assert_removed();
}

/// `MaxBans` 500 (`GroupsService.cs` 1266, enforced at 1303) from both sides,
/// with the readout.
///
/// The fixture records the ordinary ban path and leaves the cap to this test:
/// a flood of five hundred rows in the fixture would carry no evidence the
/// replay does not already have, and the cap is one integer the flood would
/// only restate. The two calls below pin it with literals, as the row-bound
/// tests do: the first stores the 500th ban and is refused the 501st inside
/// the same call — `"true"` with exactly one row added — and the second is
/// refused outright at the cap, `"false"` with none. Raising the cap by one
/// turns the second call's `"false"` into `"true"` and the count red; lowering
/// it turns the first call's stored row red. The readout is the second half of
/// the promise and no sibling test raises this id, so `refused` here is this
/// test's own evidence.
#[tokio::test]
async fn the_ban_cap_refuses_at_five_hundred_and_reports() {
    const EAST: &str = "00000000-0000-4000-8000-00000000000a";
    const OWNER: &str = "00000000-0000-4000-8000-000000000002";
    const CAP: i64 = 500;

    let sealed = sealed("ferroan-groups-ban-cap");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let pool = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a flood pool");
    let seeded = ban_count(&pool, EAST).await;
    let insert = CAP - 1 - seeded;
    assert!(
        insert > 0,
        "the fixture holds {seeded} bans, at or past the cap minus one"
    );
    {
        let mut tx = pool
            .sqlite()
            .expect("a SQLite pool")
            .begin()
            .await
            .expect("a transaction");
        flood_rows(
            &mut tx,
            "insert into os_groups_bans (GroupID, PrincipalID, BanTime) values ",
            "(?, ?, '0')",
            &(0..insert)
                .map(|index| {
                    vec![
                        EAST.to_owned(),
                        format!("00000000-0000-4000-8000-f0000000{index:04x}"),
                    ]
                })
                .collect::<Vec<Vec<String>>>(),
        )
        .await;
        tx.commit().await.expect("the commit");
    }
    pool.close().await;

    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");
    let first = post_text(
        &http,
        &format!(
            "METHOD=BAN&OP=ADD&RequestingAgentID={OWNER}&GroupID={EAST}\
             &AgentIDs=00000000-0000-4000-8000-ff0000000001,00000000-0000-4000-8000-ff0000000002"
        ),
    )
    .await;
    assert!(
        first.contains("<RESULT>true</RESULT>"),
        "the 500th ban is stored inside the call, got {first}"
    );
    let second = post_text(
        &http,
        &format!(
            "METHOD=BAN&OP=ADD&RequestingAgentID={OWNER}&GroupID={EAST}\
             &AgentIDs=00000000-0000-4000-8000-ff0000000003"
        ),
    )
    .await;
    assert!(
        second.contains("<RESULT>false</RESULT>"),
        "the call at the cap is refused outright, got {second}"
    );
    http.close().await;

    let pool = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a count pool");
    let count = ban_count(&pool, EAST).await;
    assert_eq!(
        count, CAP,
        "exactly the 500th ban is stored: {} rows",
        count
    );
    assert!(
        refused(ferroan_diag::GROUPS_MAX_BANS),
        "groups.max-bans reported the refusal"
    );
    pool.close().await;
    sealed.dir.assert_removed();
}

/// `groups.ban-entries`' count bound. The pin splits `AgentIDs` with no count
/// bound (connector 571) and the body bound caps bytes, not the work each
/// entry costs, so Ferroan bounds the split itself — a `take` builds at most
/// 4,097 entries whatever the body carries — refuses past 4,096 before the
/// first statement and answers the failure document as `groups.query-bytes`
/// does. The two calls cover the
/// two defects: with no cap at all the 4,097-entry request enters
/// `ban_agents` and answers the pin's `"false"`; with the cap one below the
/// bound the 4,096-entry request is refused and the readout fires a call too
/// early. Both literals are the bound and one past it, never the constant.
#[tokio::test]
async fn the_ban_entry_cap_refuses_past_four_thousand_ninety_six() {
    const OWNER: &str = "00000000-0000-4000-8000-000000000002";
    const EAST: &str = "00000000-0000-4000-8000-00000000000a";

    let sealed = sealed("ferroan-groups-ban-entries");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let http = GroupsHttp::open(&config(&sealed.groups_db, &sealed.user_db))
        .await
        .expect("open the groups connector");

    // 4,096 entries, each the requester's own id: the request is within the
    // bound, every entry takes the pin's self skip, no ban statement runs and
    // the answer is the pin's "false".
    let at = post_text(
        &http,
        &format!(
            "METHOD=BAN&OP=ADD&RequestingAgentID={OWNER}&GroupID={EAST}&AgentIDs={}",
            vec![OWNER; 4096].join(",")
        ),
    )
    .await;
    assert!(
        at.contains("<RESULT>false</RESULT>"),
        "the within-bound request is processed, got {at}"
    );
    assert!(
        !refused(ferroan_diag::GROUPS_BAN_ENTRIES),
        "the within-bound request reports nothing"
    );

    // 4,097 entries: refused before any statement runs, with the readout.
    let over = post_text(
        &http,
        &format!(
            "METHOD=BAN&OP=ADD&RequestingAgentID={OWNER}&GroupID={EAST}&AgentIDs={}",
            vec![OWNER; 4097].join(",")
        ),
    )
    .await;
    assert!(
        over.contains("<REASON>Unknown method</REASON>"),
        "the past-bound request is refused, got {over}"
    );
    assert!(
        refused(ferroan_diag::GROUPS_BAN_ENTRIES),
        "groups.ban-entries reported the refusal"
    );
    http.close().await;
    sealed.dir.assert_removed();
}

/// Whether `seconds` falls inside the window around the test's own two reads,
/// with the replay's margin.
fn seconds_in_window(
    seconds: i64,
    start: chrono::DateTime<chrono::Utc>,
    end: chrono::DateTime<chrono::Utc>,
) -> bool {
    seconds >= start.timestamp() - STAMP_MARGIN_SECONDS
        && seconds <= end.timestamp() + STAMP_MARGIN_SECONDS
}

// ---------------------------------------------------------------------------
// The MySQL and PostgreSQL replays (Q33f): the same 221 recorded exchanges
// replayed on the two other engines, through the connector `GroupsHttp::open`
// builds for them. Each test is gated on its environment variable — the
// convention the database-bound groups tests follow (`FERROAN_MYSQL_URL` and
// `FERROAN_POSTGRES_URL`, the URLs CI sets and the cross-read tasks publish) —
// and skips with a printed reason when the variable is unset; once set, every
// way of not getting a working database fails the test rather than reporting a
// replay it never ran, as `mysql_tests.rs`' helper does.
//
// What these compare is what an engine can change about a recorded answer: the
// status, the content type and the reply bytes, with the SQLite recording's
// own normalization — the created-group placeholders and the stamps inside the
// run's window. The eight-table dumps are not compared: their SQL is SQLite's
// (`cast(col as text)` over `pool.sqlite()`), and what a dump proves — the
// rows a write left — is what each engine's cross-read proves against the
// pinned plugin row for row (`docs/found/Q33b.md`, `docs/found/Q33c.md`). The
// fixture's own `backend` field stays `sqlite` because that is where it was
// recorded; these tests assert the pin and not the backend.
//
// One engine difference the pin itself has is shifted, not compared away: the
// version 6 schema types `AccessToken` as `uuid NOT NULL`, so the pin's own
// plugin stores the seed's empty token as the zero GUID and answers it back
// spelled out, where the SQLite and MySQL text columns keep `""`. The
// PostgreSQL replay shifts the recorded empty element to the zero spelling
// (`EMPTY_TOKEN_ELEMENT` and `ZERO_TOKEN_ELEMENT` below) and counts the steps
// it touched; the probe of the pin's plugin that proves it answers the same is
// logged in `docs/found/Q33f.md`.
// ---------------------------------------------------------------------------

/// The Tranquillity connection string `Pool::connect` reads, from the sqlx URL
/// the two variables carry. The convention URLs are
/// `scheme://user:password@host:port/database?…`, with the throwaway convention
/// credentials; the ADO form names the same fields the pin's plugin strings
/// name, and carries the SSL mode the convention's URLs carry — disabled on
/// both engines. A URL-encoded password is not the convention's; nothing here
/// is printed.
fn ado_from_url(url: &str, mysql: bool) -> String {
    let rest = url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or_else(|| panic!("the URL carries no scheme"));
    let (auth, host_part) = rest
        .rsplit_once('@')
        .unwrap_or_else(|| panic!("the URL carries no credentials"));
    let (user, password) = auth
        .split_once(':')
        .unwrap_or_else(|| panic!("the URL's credentials carry no password"));
    let host_part = host_part
        .split_once('?')
        .map(|(host_part, _query)| host_part)
        .unwrap_or(host_part);
    let (authority, database) = host_part
        .split_once('/')
        .unwrap_or_else(|| panic!("the URL carries no database"));
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, port),
        None => (authority, if mysql { "3306" } else { "5432" }),
    };
    let ssl = if mysql {
        "SslMode=Disabled"
    } else {
        "SSL Mode=Disable"
    };
    format!(
        "Server={host};Port={port};Database={database};User ID={user};Password={password};{ssl}"
    )
}

/// Empty the eight `os_groups_*` tables, the convention the database-bound
/// groups tests follow (`docs/found/Q33b.md` names it and weighs the two
/// safer patterns it did not take): the database the variable names is the
/// database the run owns and may empty. The grid user rows need no wipe: the
/// seed's three are upserted by id and every read is by id, so rows another
/// test left cannot change a recorded answer.
async fn wipe_groups_tables(pool: &Pool) {
    for table in [
        "os_groups_bans",
        "os_groups_groups",
        "os_groups_invites",
        "os_groups_membership",
        "os_groups_notices",
        "os_groups_principals",
        "os_groups_roles",
        "os_groups_rolemembership",
    ] {
        let statement = format!("delete from {table}");
        let result = match pool.backend() {
            Backend::Sqlite => sqlx::query(&statement)
                .execute(pool.sqlite().expect("a SQLite pool"))
                .await
                .map(|_| ()),
            Backend::Mysql => sqlx::query(&statement)
                .execute(pool.mysql().expect("a MySQL pool"))
                .await
                .map(|_| ()),
            Backend::Postgres => sqlx::query(&statement)
                .execute(pool.postgres().expect("a PostgreSQL pool"))
                .await
                .map(|_| ()),
        };
        result.unwrap_or_else(|error| panic!("the wipe of {table}: {error}"));
    }
}

/// The created group's three ids, discovered the way the SQLite replay
/// discovers them but through the store rather than a SQLite statement: the
/// one role past Everyone and the Owners role the reply names.
async fn discover_randoms_backend(store: &GroupsStoreBackend, text: &str, state: &mut RunState) {
    let Some(group_id) = element(text, "GroupID") else {
        return;
    };
    let Some(owner_role_id) = element(text, "OwnerRoleID") else {
        return;
    };
    if group_id.is_empty() || owner_role_id.is_empty() {
        return;
    }
    let group = Uuid::parse_str(&group_id).expect("the created group's id");
    let roles = store
        .retrieve_roles(group)
        .await
        .expect("the created group's roles");
    let owner = owner_role_id.as_str();
    let everyone = "00000000-0000-0000-0000-000000000000";
    let officers: Vec<String> = roles
        .iter()
        .map(|role| role.role_id.to_string())
        .filter(|id| id.as_str() != owner && id.as_str() != everyone)
        .collect();
    assert_eq!(
        officers.len(),
        1,
        "the new group holds exactly one role past Everyone and Owners"
    );
    let suffix = if state.groups_created == 0 {
        String::new()
    } else {
        (state.groups_created + 1).to_string()
    };
    state
        .randoms
        .push((format!("<group{suffix}>"), group_id.clone()));
    state
        .randoms
        .push((format!("<owner-role{suffix}>"), owner_role_id));
    state
        .randoms
        .push((format!("<officers{suffix}>"), officers[0].clone()));
    state.groups_created += 1;
}

/// Whether a numbered-list reply's blocks carry the pairing and the rows of
/// another, in any order. The blocks are the `<rm-3 type="List">…</rm-3>`
/// children of a `<RESULT type="List">` document, each block's inner text kept
/// whole so the pairing inside a row survives; the block order does not,
/// because a read whose statement carries no `ORDER BY` answers in the engine's
/// plan's order and the pin's own statements carry none on any engine —
/// `docs/found/Q33c.md` names the class for PostgreSQL, and Q33e dropped one
/// SQLite read whose order flipped in about one run in ten. A document with no
/// numbered blocks never takes this path: single records, maps and the failure
/// document compare byte for byte.
fn numbered_blocks(text: &str) -> Vec<String> {
    const OPEN: &str = " type=\"List\">";
    let mut blocks = Vec::new();
    let mut rest = text;
    while let Some(open_end) = rest.find(OPEN) {
        let head = &rest[..open_end];
        let body = open_end + OPEN.len();
        let Some(bracket) = head.rfind('<') else {
            rest = &rest[body..];
            continue;
        };
        let name = &head[bracket + 1..];
        // A numbered block's name: lower-case letters, one `-`, digits.
        let numbered = name.contains('-')
            && name.split_once('-').is_some_and(|(head, tail)| {
                !head.is_empty()
                    && head.chars().all(|c| c.is_ascii_lowercase())
                    && !tail.is_empty()
                    && tail.chars().all(|c| c.is_ascii_digit())
            });
        if !numbered {
            rest = &rest[body..];
            continue;
        }
        let close = format!("</{name}>");
        let Some(close_at) = rest[body..].find(close.as_str()) else {
            rest = &rest[body..];
            continue;
        };
        blocks.push(rest[body..body + close_at].to_string());
        rest = &rest[body + close_at + close.len()..];
    }
    blocks
}

/// The recorded reply's hex as the text it is, for the comparison that works
/// in text. A fixture whose hex does not decode is a corrupted fixture and
/// fails here, loudly, rather than reading as a difference.
fn recorded_text(reply_hex: &str) -> String {
    let bytes: Vec<u8> = (0..reply_hex.len())
        .step_by(2)
        .map(|at| {
            u8::from_str_radix(reply_hex.get(at..at + 2).expect("a hex pair"), 16)
                .expect("a hex digit")
        })
        .collect();
    String::from_utf8(bytes).expect("the recorded reply is utf-8")
}

/// The document with every numbered block's whole span removed — the opening
/// tag's `<`, the rows and the closing tag — leaving the text outside the
/// blocks: the part that must match byte for byte when the rows' order is the
/// only allowed difference. The scan mirrors [`numbered_blocks`] exactly, so
/// the two functions agree on what a numbered block is: an unnumbered
/// `type="List"` element (`<RESULT type="List">`, `<BANS type="List">`) is
/// outside-block text on both sides.
fn numbered_free(text: &str) -> String {
    const OPEN: &str = " type=\"List\">";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open_end) = rest.find(OPEN) {
        let head = &rest[..open_end];
        let body = open_end + OPEN.len();
        let Some(bracket) = head.rfind('<') else {
            out.push_str(&rest[..body]);
            rest = &rest[body..];
            continue;
        };
        let name = &head[bracket + 1..];
        // A numbered block's name: lower-case letters, one `-`, digits.
        let numbered = name.contains('-')
            && name.split_once('-').is_some_and(|(head, tail)| {
                !head.is_empty()
                    && head.chars().all(|c| c.is_ascii_lowercase())
                    && !tail.is_empty()
                    && tail.chars().all(|c| c.is_ascii_digit())
            });
        if !numbered {
            out.push_str(&rest[..body]);
            rest = &rest[body..];
            continue;
        }
        let close = format!("</{name}>");
        let Some(close_at) = rest[body..].find(close.as_str()) else {
            out.push_str(&rest[..body]);
            rest = &rest[body..];
            continue;
        };
        out.push_str(&rest[..bracket]);
        rest = &rest[body + close_at + close.len()..];
    }
    out.push_str(rest);
    out
}

/// How an actual reply's text answers a recorded reply's text: byte for byte
/// (`true`), or the same numbered blocks in the engine's own order (`false`)
/// — which is the whole of the accommodation the replay documents: every
/// byte outside the blocks must match too, so a reply that differs in any
/// single-value element or structure is refused even when its rows are the
/// same. `None` is the difference the comparison exists to catch.
fn compare_reply(recorded: &str, actual: &str) -> Option<bool> {
    if actual == recorded {
        return Some(true);
    }
    // The blocks may answer in the engine's order; nothing outside them may
    // differ. Without this the fallback below would pass a reply whose
    // non-block text moved while its rows happened to match.
    if numbered_free(recorded) != numbered_free(actual) {
        return None;
    }
    let mut got = numbered_blocks(actual);
    let mut want = numbered_blocks(recorded);
    if got.is_empty() || got.len() != want.len() {
        return None;
    }
    got.sort();
    want.sort();
    if got == want {
        // The accommodation, and nothing else: the same rows, answered in
        // the engine's own order. The caller counts this as the reordered
        // case, so a block-content difference must not arrive here — it is
        // the `None` below, the difference the comparison exists to catch.
        Some(false)
    } else {
        None
    }
}

/// The empty `<AccessToken>` element the SQLite recording holds, and the zero
/// GUID spelling the PostgreSQL engine answers for it. The version 6 schema
/// types the column `uuid NOT NULL` (`fixtures/db/postgres/schema.sql` 625),
/// and the pin's `CreateParameterValue` (`PGSQLManager.cs` 199-205) turns a
/// value that is not a `UUID` into one through `UUID.TryParse` — which `""`
/// fails, leaving `Zero` — so the pin's own plugin stores the seed's empty
/// token as the zero GUID and reads it back spelled out. The probe that proves
/// it is logged in `docs/found/Q33f.md`, and the port's `omv_uuid`
/// (`model.rs`) is the same `TryParse`-or-nil rule the plugin converts through.
/// SQLite and MySQL type the column as text, so their recordings and their
/// engines keep `""` — the MySQL replay compared byte for byte without a
/// shift — and only the PostgreSQL replay shifts, and only from the empty
/// spelling, so a recording that already carries a token compares as itself.
///
/// The shift is keyed on the dispatch case, not on the recording alone: it
/// answers only the replies that echo the membership row's own token
/// ([`MEMBER_TOKEN_METHODS`]), because `GETGROUPMEMBERS` answers the empty
/// element on every engine — the pin's `GetGroupMembers` never assigns
/// `m.AccessToken`, so its `Sanitize(null)` is the same spelling PostgreSQL
/// holds for the row — and shifting those recordings would corrupt bytes the
/// pin itself answers. That is the CI failure of 16 December 2026 on PR #777:
/// the blanket shift moved the first `GETGROUPMEMBERS` step's five empty
/// elements to the zero GUID, the engine answered the empty spelling the pin
/// answers, and the comparison refused the reply that matched the recording
/// byte for byte.
const EMPTY_TOKEN_ELEMENT: &str = "<AccessToken></AccessToken>";
const ZERO_TOKEN_ELEMENT: &str = "<AccessToken>00000000-0000-0000-0000-000000000000</AccessToken>";

/// The dispatch cases whose reply echoes the membership row's own access
/// token, and only those: `HandleGetMembership` (389), `HandleAddAgentToGroup`
/// (330, reading the row back at 353) and `HandleSetActive` (710, whose GROUP
/// op goes through `SetAgentActiveGroup`, `GroupsService.cs` 726-746) all
/// answer through `MembershipOf` (`GroupsService.cs` 783-815), which copies
/// `membership.Data["AccessToken"]` (794) — the stored column, the zero GUID
/// on PostgreSQL wherever the seed or a join wrote the empty spelling.
/// `GetGroupMembers` (`GroupsService.cs` 302-380) never assigns
/// `m.AccessToken`, so `GroupMembersData`'s `Sanitize(member.AccessToken)`
/// (`GroupsExtendedData.cs` 300, over 103-106) answers the empty element on
/// every engine, PostgreSQL included; `UPDATEMEMBERSHIP` answers `"true"`
/// (connector 753, 766) and `INVITE` (773) the invite's own fields, and
/// neither carries a token. The set is the connector's dispatch
/// (`GroupsServiceRobustConnector.cs` 200-241) read for the cases that
/// serialize `GroupMembershipData` and no case that serializes
/// `GroupMembersData` (468) or anything else.
const MEMBER_TOKEN_METHODS: [&str; 3] = ["GETMEMBERSHIP", "ADDAGENTTOGROUP", "SETACTIVE"];

/// The request body's `METHOD` value — the dispatch key the pin's handler
/// reads (`GroupsServiceRobustConnector.cs` 165-168) — and nothing else: a
/// body whose key is the list spelling `METHOD[]` (the fixture's "method a
/// list" step, which the pin answers a failure document to) or that carries
/// no method at all answers `None`. The fixture's methods are plain
/// upper-case ASCII and never percent-encoded, so the value is compared as
/// written.
fn form_method(body: &str) -> Option<&str> {
    body.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == "METHOD").then_some(value)
    })
}

/// The PostgreSQL recording shift as its own decision, so the test pins it:
/// the empty `<AccessToken>` element becomes the zero GUID the engine stores
/// — counted, for the replay's report — and only for the dispatch cases whose
/// reply echoes the membership row's token. Everywhere else the recorded text
/// is the recording unchanged.
fn shift_member_tokens(recorded: &str, method: Option<&str>) -> (String, usize) {
    if !method.is_some_and(|method| MEMBER_TOKEN_METHODS.contains(&method)) {
        return (recorded.to_string(), 0);
    }
    let empties = recorded.matches(EMPTY_TOKEN_ELEMENT).count();
    if empties == 0 {
        return (recorded.to_string(), 0);
    }
    (
        recorded.replace(EMPTY_TOKEN_ELEMENT, ZERO_TOKEN_ELEMENT),
        empties,
    )
}

/// Send every recorded exchange to the connector the engine's stores built and
/// compare the status, the content type and the reply bytes — with the SQLite
/// recording's own normalization and, on PostgreSQL, the engine's own
/// access-token spelling — but not the dumps, for the reasons the section
/// header names. Returns the steps replayed, the replies that matched only in
/// their numbered rows' order, and the recorded steps whose empty access token
/// the PostgreSQL engine's zero GUID stands in for.
async fn replay_backend(
    http: &GroupsHttp,
    store: &GroupsStoreBackend,
    fixture: &str,
) -> (usize, usize, usize) {
    let fixture: Value = serde_json::from_str(fixture).expect("fixture");
    assert_eq!(
        fixture["pin"],
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
        "the fixture was not recorded at the pin in docs/REFERENCES.md"
    );
    let router = http.clone().into_router();
    let mut state = RunState {
        start: chrono::Utc::now(),
        randoms: Vec::new(),
        groups_created: 0,
    };
    let postgres = store.backend() == Backend::Postgres;
    let mut replayed = 0;
    let mut reordered = 0;
    let mut token_shifted = 0;
    for step in fixture["steps"].as_array().expect("steps") {
        let label = step["label"].as_str().expect("a label");
        let recorded = step["body"].as_str().unwrap_or("");
        // The dispatch key the PostgreSQL token shift is keyed on, read while
        // the body is still in scope; `recorded` below shadows it with the
        // reply text.
        let method = form_method(recorded);
        let request = Request::builder()
            .method(step["method"].as_str().expect("a method"))
            .uri(step["target"].as_str().expect("a target"));
        let body = substitute_body(recorded, &state);
        let response = router
            .clone()
            .oneshot(request.body(Body::from(body)).expect("a body"))
            .await
            .expect("a response");
        assert_eq!(
            response.status().as_u16() as u64,
            step["status"].as_u64().expect("a status"),
            "{label}"
        );
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            step["contentType"].as_str().expect("a content type"),
            "{label}"
        );
        let bytes = to_bytes(response.into_body(), 1 << 20)
            .await
            .expect("a body");
        let mut text = String::from_utf8(bytes.to_vec()).expect("a utf-8 reply");
        // The creation steps discover from this run's own store, as the SQLite
        // replay discovers from its own pool; every other step carries no ids
        // this run drew.
        if recorded.contains("METHOD=PUTGROUP") && recorded.contains("OP=ADD") {
            discover_randoms_backend(store, &text, &mut state).await;
        }
        let now = chrono::Utc::now();
        normalize_reply(&mut text, &state, now);
        let hex: String = text
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let reply_hex = step["reply"].as_str().expect("a reply");
        let mut recorded = recorded_text(reply_hex);
        if postgres {
            let (shifted, empties) = shift_member_tokens(&recorded, method);
            recorded = shifted;
            token_shifted += empties;
        }
        match compare_reply(&recorded, &text) {
            Some(true) => {}
            Some(false) => reordered += 1,
            None => panic!(
                "{label}: the reply differs beyond the numbered rows' order\n\
                 actual:   {hex}\n                 recorded: {reply_hex}"
            ),
        }
        replayed += 1;
    }
    (replayed, reordered, token_shifted)
}

/// The comparison the two engine replays answer with, on the shape the
/// accommodation exists for: one result element around one numbered block per
/// row — the `<rm-N type="List">` rows a MySQL or PostgreSQL plan answers in
/// its own order — and a single-value field outside the blocks. The first
/// fallback this test pins is the one the review flagged: a difference
/// outside the blocks used to pass whenever the blocks happened to match, so
/// the skeleton comparison is what refuses it, with the rows' order still the
/// only difference allowed through.
#[test]
fn the_reply_comparison_allows_only_the_rows_order_to_differ() {
    let recorded = concat!(
        "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\">",
        "<rm-0 type=\"List\"><RoleID>r1</RoleID><MemberID>m1</MemberID></rm-0>",
        "<rm-1 type=\"List\"><RoleID>r2</RoleID><MemberID>m2</MemberID></rm-1>",
        "</RESULT><COUNT>2</COUNT></ServerResponse>"
    );
    // Byte for byte is the first answer.
    assert_eq!(compare_reply(recorded, recorded), Some(true));
    // The rows in the engine's own order: the whole of the accommodation.
    let reordered = recorded.replace(
        "<rm-0 type=\"List\"><RoleID>r1</RoleID><MemberID>m1</MemberID></rm-0><rm-1 type=\"List\"><RoleID>r2</RoleID><MemberID>m2</MemberID></rm-1>",
        "<rm-1 type=\"List\"><RoleID>r2</RoleID><MemberID>m2</MemberID></rm-1><rm-0 type=\"List\"><RoleID>r1</RoleID><MemberID>m1</MemberID></rm-0>",
    );
    assert_ne!(reordered, recorded, "the test's own reordered document");
    assert_eq!(compare_reply(recorded, &reordered), Some(false));
    // The single-value field moved, the rows are the same: outside-block
    // text must match byte for byte even when the blocks do.
    let outside = recorded.replace("<COUNT>2</COUNT>", "<COUNT>3</COUNT>");
    assert_eq!(
        compare_reply(recorded, &outside),
        None,
        "a difference outside the blocks is refused"
    );
    // ... and together with reordered rows, which is the shape the old
    // fallback would have passed as the engine's order.
    let both = reordered.replace("<COUNT>2</COUNT>", "<COUNT>3</COUNT>");
    assert_eq!(
        compare_reply(recorded, &both),
        None,
        "reordered rows do not excuse a difference outside the blocks"
    );
    // A row's own content changed: not the same rows any more.
    let row_changed = recorded.replace("<MemberID>m2</MemberID>", "<MemberID>m9</MemberID>");
    assert_eq!(compare_reply(recorded, &row_changed), None);
    // A block removed: the counts no longer match.
    let dropped = recorded.replace(
        "<rm-1 type=\"List\"><RoleID>r2</RoleID><MemberID>m2</MemberID></rm-1>",
        "",
    );
    assert_eq!(compare_reply(recorded, &dropped), None);
    // An unnumbered `type="List"` element is outside-block text on both
    // sides, so a change inside it is refused too.
    let unnumbered = recorded.replace(
        "<RESULT type=\"List\">",
        "<RESULT type=\"List\" extra=\"1\">",
    );
    assert_eq!(compare_reply(recorded, &unnumbered), None);
}

/// The PostgreSQL shift's own decision, on the fixture's real steps: the
/// three membership dispatch cases shift the recording's empty token to the
/// zero GUID the engine stores, and `GETGROUPMEMBERS` — the step the CI of
/// 16 December 2026 (PR #777) failed on — does not, because its reply's empty
/// elements are the pin's `Sanitize(null)`, the same spelling on every
/// engine. A wrong implementation in either direction goes red here: shifting
/// the member replies would corrupt the recording the pin itself answers, and
/// not shifting the membership replies would hide the engine's zero-GUID
/// storage from the comparison.
#[test]
fn the_postgres_token_shift_answers_only_the_membership_replies() {
    let fixture: Value = serde_json::from_str(FIXTURE).expect("fixture");
    let step = |label: &str| {
        fixture["steps"]
            .as_array()
            .expect("steps")
            .iter()
            .find(|step| step["label"].as_str() == Some(label))
            .unwrap_or_else(|| panic!("the fixture holds a step {label}"))
    };
    // The CI failure's own step: the first `GETGROUPMEMBERS`. Its five empty
    // elements are the recording as the pin answers it, on every engine.
    let members = step("members zero requester");
    let members_reply = recorded_text(members["reply"].as_str().expect("a reply"));
    let members_method = form_method(members["body"].as_str().expect("a body"));
    assert_eq!(members_method, Some("GETGROUPMEMBERS"));
    let (kept, count) = shift_member_tokens(&members_reply, members_method);
    assert_eq!(count, 0, "the member reply does not shift");
    assert_eq!(kept, members_reply, "the member reply is the recording");

    // The three membership dispatch cases shift, on their own real steps.
    for label in [
        "membership one",
        "addagent self open",
        "setactive group self",
    ] {
        let s = step(label);
        let reply = recorded_text(s["reply"].as_str().expect("a reply"));
        let method = form_method(s["body"].as_str().expect("a body"));
        let (shifted, count) = shift_member_tokens(&reply, method);
        assert!(count >= 1, "{label} shifts its empty token");
        assert!(
            !shifted.contains(EMPTY_TOKEN_ELEMENT),
            "{label} leaves no empty element"
        );
        assert!(
            shifted.contains(ZERO_TOKEN_ELEMENT),
            "{label} holds the zero spelling"
        );
    }

    // Methods whose reply carries no row token never shift, even given a
    // membership-shaped recording: the shift is keyed on the dispatch case.
    let membership_reply = concat!(
        "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\">",
        "<AcceptNotices>True</AcceptNotices><AccessToken></AccessToken>",
        "<Active>True</Active><ActiveRole>00000000-0000-0000-0000-000000000000</ActiveRole>",
        "</RESULT></ServerResponse>"
    );
    for method in [
        "UPDATEMEMBERSHIP",
        "INVITE",
        "GETGROUP",
        "FINDGROUPS",
        "NOSUCHMETHOD",
        "",
    ] {
        let (kept, count) = shift_member_tokens(membership_reply, Some(method));
        assert_eq!(count, 0, "{method} carries no row token");
        assert_eq!(kept, membership_reply, "{method} keeps the recording");
    }
    // No method at all — the list spelling and the method-less bodies — never
    // shifts either.
    let (kept, count) = shift_member_tokens(membership_reply, None);
    assert_eq!(count, 0);
    assert_eq!(kept, membership_reply);

    // A recording that already carries a token compares as itself.
    let with_token = membership_reply.replace(
        EMPTY_TOKEN_ELEMENT,
        "<AccessToken>00000000-0000-4000-8000-0000000000aa</AccessToken>",
    );
    let (kept, count) = shift_member_tokens(&with_token, Some("GETMEMBERSHIP"));
    assert_eq!(count, 0);
    assert_eq!(kept, with_token);

    // The dispatch key is read exactly: the method first or later in the
    // body, the list spelling and the method-less body.
    assert_eq!(form_method("METHOD=GETGROUP&GroupID=x"), Some("GETGROUP"));
    assert_eq!(
        form_method("RequestingAgentID=x&METHOD=GETMEMBERSHIP&GroupID=y"),
        Some("GETMEMBERSHIP")
    );
    assert_eq!(form_method("METHOD[]=GETGROUP&RequestingAgentID=x"), None);
    assert_eq!(form_method("RequestingAgentID=x"), None);
    assert_eq!(form_method(""), None);
}

/// The ini the two gated replays open through: the engine's plugin names in
/// both sections, the connection string the URL converted to, and the two
/// realms the stores read.
fn backend_config(provider: &str, ado: &str) -> Config {
    let mut config = Config::default();
    config.set("Groups", "StorageProvider", provider);
    config.set("Groups", "ConnectionString", ado);
    config.set("Groups", "Realm", "os_groups");
    config.set("GridUserService", "StorageProvider", provider);
    config.set("GridUserService", "ConnectionString", ado);
    config.set("GridUserService", "Realm", "GridUser");
    config
}

/// The 221 recorded exchanges replayed on MySQL: the connector
/// `GroupsHttp::open` builds for `OpenSim.Data.MySQL.dll`, seeded through
/// `MysqlGroupsStore` and `GridUserStore` on the engine, and compared with the
/// SQLite recording's statuses, content types and reply bytes.
#[tokio::test]
async fn mysql_groups_service_replays_pin10() {
    let Ok(url) = std::env::var("FERROAN_MYSQL_URL") else {
        eprintln!("FERROAN_MYSQL_URL is unset; the MySQL groups service replay was not run");
        return;
    };
    if url.is_empty() {
        eprintln!("FERROAN_MYSQL_URL is empty; the MySQL groups service replay was not run");
        return;
    }
    let pool = Pool::connect_sqlx_url(&url)
        .await
        .unwrap_or_else(|error| panic!("FERROAN_MYSQL_URL did not open: {error}"));
    if pool.backend() != Backend::Mysql {
        panic!("FERROAN_MYSQL_URL does not name a MySQL database");
    }
    pool.require_stores(&["os_groups_Store", "GridUserStore"])
        .await
        .expect("the database is not at the versions this build expects");
    wipe_groups_tables(&pool).await;
    let store = GroupsStoreBackend::open(pool, "os_groups").expect("the MySQL groups store");
    let user_pool = Pool::connect_sqlx_url(&url)
        .await
        .expect("the second MySQL connection");
    let griduser = GridUserStore::new(user_pool, "GridUser").expect("the MySQL grid user store");
    let seed: Value = serde_json::from_str(SEED).expect("seed.json");
    seed_rows(&store, &griduser, &seed).await;
    let ado = ado_from_url(&url, true);
    let http = GroupsHttp::open(&backend_config("OpenSim.Data.MySQL.dll", &ado))
        .await
        .expect("open the groups connector on MySQL");
    let (replayed, reordered, _) = replay_backend(&http, &store, FIXTURE).await;
    // The fixture holds 221 steps at this tip; the floor sits just under the
    // whole, as the SQLite replay's does, so a regeneration that drops a half
    // goes red here.
    assert!(replayed >= 200, "only {replayed} steps replayed");
    eprintln!("{reordered} replies answered their numbered rows in the engine's own order");
    http.close().await;
    store.close().await;
    griduser.close().await;
}

/// The 221 recorded exchanges replayed on PostgreSQL: the connector
/// `GroupsHttp::open` builds for `OpenSim.Data.PGSQL.dll`, seeded through
/// `PgGroupsStore` and `GridUserStore` on the engine, and compared with the
/// SQLite recording's statuses, content types and reply bytes.
#[tokio::test]
async fn postgres_groups_service_replays_pin10() {
    let Ok(url) = std::env::var("FERROAN_POSTGRES_URL") else {
        eprintln!(
            "FERROAN_POSTGRES_URL is unset; the PostgreSQL groups service replay was not run"
        );
        return;
    };
    if url.is_empty() {
        eprintln!(
            "FERROAN_POSTGRES_URL is empty; the PostgreSQL groups service replay was not run"
        );
        return;
    }
    let pool = Pool::connect_sqlx_url(&url)
        .await
        .unwrap_or_else(|error| panic!("FERROAN_POSTGRES_URL did not open: {error}"));
    if pool.backend() != Backend::Postgres {
        panic!("FERROAN_POSTGRES_URL does not name a PostgreSQL database");
    }
    pool.require_stores(&["os_groups_Store", "GridUserStore"])
        .await
        .expect("the database is not at the versions this build expects");
    wipe_groups_tables(&pool).await;
    let store = GroupsStoreBackend::open(pool, "os_groups").expect("the PostgreSQL groups store");
    let user_pool = Pool::connect_sqlx_url(&url)
        .await
        .expect("the second PostgreSQL connection");
    let griduser = GridUserStore::new(user_pool, "GridUser").expect("the grid user store");
    let seed: Value = serde_json::from_str(SEED).expect("seed.json");
    seed_rows(&store, &griduser, &seed).await;
    let ado = ado_from_url(&url, false);
    let http = GroupsHttp::open(&backend_config("OpenSim.Data.PGSQL.dll", &ado))
        .await
        .expect("open the groups connector on PostgreSQL");
    let (replayed, reordered, token_shifted) = replay_backend(&http, &store, FIXTURE).await;
    assert!(replayed >= 200, "only {replayed} steps replayed");
    eprintln!("{reordered} replies answered their numbered rows in the engine's own order");
    eprintln!("{token_shifted} empty access tokens compared as the zero GUID the engine stores");
    http.close().await;
    store.close().await;
    griduser.close().await;
}

// ---------------------------------------------------------------------------
// The change notices (Q33f, P1.10f): `fixtures/groups/change-notices.json`,
// written by `tools/groups-oracle/ChangeNoticeCases.cs` from the pinned
// `GroupsChangeNotice` classes, `GroupsServiceRobustConnector`'s tell branch
// and key gate, and the pin's own test seams.
// ---------------------------------------------------------------------------

/// The change-notices fixture, parsed, with its pin and backend checked the
/// way `replay` checks them.
fn notices() -> Value {
    let fixture: Value = serde_json::from_str(NOTICES).expect("change-notices fixture");
    assert_eq!(
        fixture["pin"],
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
        "the fixture was not recorded at the pin in docs/REFERENCES.md"
    );
    assert_eq!(fixture["backend"], "sqlite");
    fixture
}

/// The fixture's steps of one kind, in the order the oracle ran them.
fn steps_of_kind<'a>(fixture: &'a Value, kind: &str) -> Vec<&'a Value> {
    fixture["steps"]
        .as_array()
        .expect("steps")
        .iter()
        .filter(|step| step["kind"].as_str() == Some(kind))
        .collect()
}

/// Bytes as the fixture stores them: lower-case hex.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The recorder the oracle's groups handler tells, in the port's place: the
/// groups and avatars each step's tell branch named, drained per step.
#[derive(Default)]
struct ToldRecorder {
    told: Mutex<Vec<(Uuid, Option<String>)>>,
}

impl ToldRecorder {
    fn take(&self) -> Vec<(Uuid, Option<String>)> {
        std::mem::take(&mut *self.told.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl ChangeNotifier for ToldRecorder {
    fn changed(&self, group_id: Uuid, agent_id: Option<&str>) {
        self.told
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((group_id, agent_id.map(str::to_string)));
    }
}

/// The region's cache as the receiver sees it: what each forget call named,
/// in order. The oracle's steps read through a `RemoteConnectorCacheWrapper`
/// whose fetch counter is the evidence about the pin's caching — Q770 ports
/// that wrapper — while the handler's own contract is the forget calls, and
/// those are what this records.
#[derive(Default)]
struct CountingCache {
    told: Mutex<Vec<(&'static str, String)>>,
}

impl CountingCache {
    fn take(&self) -> Vec<(&'static str, String)> {
        std::mem::take(&mut *self.told.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl GroupsCache for CountingCache {
    fn forget_group(&self, group: Uuid) {
        self.told
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(("group", group.to_string()));
    }

    fn forget_agent(&self, agent: &str) {
        self.told
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(("agent", agent.to_string()));
    }
}

/// The fixture's 19 `POST /groups` steps replayed against the Rust connector
/// with the recorder in the notifier's place: every reply's status, content
/// type and bytes, and the group and avatar each step's tell branch named.
///
/// The service is built the way `groups/open.rs` builds it — the two pools,
/// the two stores and the service over them — because the notifier the key
/// selects is the one piece the production factory builds from a grid service
/// the test has no regions behind, and the oracle's handler carries a
/// recorder instead. The gate steps run through the same `with_key` gate the
/// production path wires.
#[tokio::test]
async fn change_notices_groups_steps_match_pin10() {
    let sealed = sealed("ferroan-groups-change-notices");
    seed(&sealed.groups_db, &sealed.user_db).await;
    let pool = Pool::open(
        Backend::Sqlite,
        &connection(&sealed.groups_db),
        &["os_groups_Store"],
    )
    .await
    .expect("groups pool");
    let store = GroupsStoreBackend::open(pool, "os_groups").expect("groups store");
    let user_pool = Pool::open(
        Backend::Sqlite,
        &connection(&sealed.user_db),
        &["GridUserStore"],
    )
    .await
    .expect("grid user pool");
    let griduser = GridUserStore::new(user_pool, "GridUser").expect("grid user store");
    let recorder = Arc::new(ToldRecorder::default());
    let fixture = notices();
    let http = GroupsHttp::with_key(
        GroupsService::new(store, griduser),
        fixture["key"].as_str().expect("the key").to_string(),
        Some(Arc::clone(&recorder) as Arc<dyn ChangeNotifier>),
        None,
    );
    let router = http.clone().into_router();
    let state = RunState {
        start: chrono::Utc::now(),
        randoms: Vec::new(),
        groups_created: 0,
    };
    let mut replayed = 0;
    for step in steps_of_kind(&fixture, "groups") {
        let label = step["label"].as_str().expect("a label");
        let mut builder = Request::builder()
            .method(step["method"].as_str().expect("a method"))
            .uri(step["target"].as_str().expect("a target"));
        if let Some(key) = step["key"].as_str() {
            builder = builder.header(KEY_HEADER, key);
        }
        let response = router
            .clone()
            .oneshot(
                builder
                    .body(Body::from(
                        step["body"].as_str().expect("a body").to_owned(),
                    ))
                    .expect("a request"),
            )
            .await
            .expect("a response");
        assert_eq!(
            response.status().as_u16() as u64,
            step["status"].as_u64().expect("a status"),
            "{label}"
        );
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            step["contentType"].as_str().expect("a content type"),
            "{label}"
        );
        let bytes = to_bytes(response.into_body(), 1 << 20)
            .await
            .expect("a body");
        let mut text = String::from_utf8(bytes.to_vec()).expect("a utf-8 reply");
        // No step of this fixture creates a group, so nothing needs
        // discovery, and the seed's stamps sit years outside any window: the
        // normalization is the replay's own no-op on these replies.
        normalize_reply(&mut text, &state, chrono::Utc::now());
        assert_eq!(
            hex(text.as_bytes()),
            step["reply"].as_str().expect("a reply"),
            "{label}"
        );
        let told = recorder.take();
        let recorded = step["notified"]
            .as_array()
            .unwrap_or_else(|| panic!("{label}: no notified array"));
        assert_eq!(
            told.len(),
            recorded.len(),
            "{label}: told {told:?}, the fixture records {recorded:?}"
        );
        for ((group, agent), entry) in told.iter().zip(recorded) {
            assert_eq!(
                &group.to_string(),
                entry["group"].as_str().expect("a group"),
                "{label}"
            );
            match entry["agent"].as_str() {
                Some(agent_text) => assert_eq!(agent.as_deref(), Some(agent_text), "{label}"),
                None => assert_eq!(agent.as_deref(), None, "{label}"),
            }
        }
        replayed += 1;
    }
    // The fixture holds 19 groups steps at this tip; a regeneration that
    // drops one goes red here, and one that grows the file cannot lower it.
    assert!(replayed >= 19, "only {replayed} groups steps replayed");
    http.close().await;
    sealed.dir.assert_removed();
}

/// The fixture's 8 `POST /groups-changed` steps replayed against the ported
/// receiver with a cache registered: every reply's status, content type and
/// bytes, and the forget calls the handler made, compared with the pin's own
/// parse of the body — the non-circular expectation, recorded by the oracle
/// from `GroupsChangeNotice.Groups`/`Agents` and not from the handler's
/// answer.
///
/// The steps' fetch counters are the oracle's evidence about the pin's cache
/// wrapper, which Q770 ports; the rule they answer is checked here so a
/// corrupted fixture goes red on the Rust side too.
#[tokio::test]
async fn change_notices_receiver_steps_match_pin10() {
    let fixture = notices();
    let handler = GroupsChangedHandler::new(fixture["key"].as_str().expect("the key"));
    let mut replayed = 0;
    for step in steps_of_kind(&fixture, "changed") {
        let label = step["label"].as_str().expect("a label");
        let cache = Arc::new(CountingCache::default());
        register_cache(cache.clone());
        let reply = handler.handle(step["key"].as_str(), step["body"].as_str().expect("a body"));
        assert_eq!(
            reply.status as u64,
            step["status"].as_u64().expect("a status"),
            "{label}"
        );
        assert_eq!(
            reply.content_type,
            step["contentType"].as_str().expect("a content type"),
            "{label}"
        );
        assert_eq!(
            hex(&reply.body),
            step["reply"].as_str().expect("a reply"),
            "{label}"
        );
        let expect_groups: Vec<&str> = step["expect"]["groups"]
            .as_array()
            .expect("an expect groups array")
            .iter()
            .map(|group| group.as_str().expect("a group"))
            .collect();
        let expect_agents: Vec<&str> = step["expect"]["agents"]
            .as_array()
            .expect("an expect agents array")
            .iter()
            .map(|agent| agent.as_str().expect("an agent"))
            .collect();
        let mut want: Vec<(&'static str, String)> = Vec::new();
        want.extend(
            expect_groups
                .iter()
                .map(|group| ("group", (*group).to_string())),
        );
        want.extend(
            expect_agents
                .iter()
                .map(|agent| ("agent", (*agent).to_string())),
        );
        assert_eq!(cache.take(), want, "{label}: what the cache forgot");
        // The oracle's fetch rule: the wrapper re-read exactly when the
        // notice it took named what it had cached, and a refusal reads
        // nothing.
        let subject = step["subject"]["value"].as_str().expect("a subject");
        let named = expect_groups.contains(&subject) || expect_agents.contains(&subject);
        let took = step["status"].as_u64() == Some(200);
        let delta = step["fetches_after"].as_i64().expect("fetches_after")
            - step["fetches_before"].as_i64().expect("fetches_before");
        assert_eq!(
            delta,
            i64::from(took && named),
            "{label}: the fetch counter"
        );
        replayed += 1;
    }
    assert!(replayed >= 8, "only {replayed} changed steps replayed");
}

/// The fixture's 7 notifier steps replayed through the port's notifier via
/// the same seams the oracle drives: the server list, the post and the gather
/// window (`GroupsChangeNotice.cs` 207-215, "replaced in tests").
///
/// The bodies are compared as sets of groups and avatars, because the pin's
/// pending dictionaries are unordered and the port keeps insertion order —
/// a difference only in an order the pin does not guarantee (its own tests
/// sort both sides, `GroupsChangeNoticeTests.cs` 170). Where a recorded body
/// carries at most one group and one avatar the order is pinned by the
/// values themselves, and the bytes are compared exactly.
#[tokio::test]
async fn change_notices_notifier_steps_match_pin10() {
    let fixture = notices();
    let key = fixture["key"].as_str().expect("the key");
    assert_eq!(
        fixture["gather_ms_default"].as_u64(),
        Some(u64::try_from(GATHER.as_millis()).expect("the gather window")),
        "the pin's default gather window"
    );
    let mut replayed = 0;
    for step in steps_of_kind(&fixture, "notifier") {
        let label = step["label"].as_str().expect("a label");
        let servers: Vec<String> = step["servers"]
            .as_array()
            .expect("a servers array")
            .iter()
            .map(|server| server.as_str().expect("a server").to_string())
            .collect();
        let fail_prefix = step["fail_prefix"].as_str().map(str::to_string);
        let listing_fails = step["listing_fails"].as_bool().unwrap_or(false);
        let posts = Arc::new(Mutex::new(Vec::<(String, String, String)>::new()));
        let refusals = Arc::new(Mutex::new(Vec::<String>::new()));
        let lister: ServerLister = {
            let servers = servers.clone();
            Arc::new(move || {
                let servers = servers.clone();
                Box::pin(std::future::ready(if listing_fails {
                    Err("the grid is down".to_string())
                } else {
                    Ok(servers)
                }))
            })
        };
        let poster: Poster = {
            let posts = Arc::clone(&posts);
            let refusals = Arc::clone(&refusals);
            let fail_prefix = fail_prefix.clone();
            Arc::new(move |url: String, body: String, key: String| {
                let outcome = match &fail_prefix {
                    Some(prefix) if url.starts_with(prefix.as_str()) => {
                        refusals.lock().unwrap_or_else(|e| e.into_inner()).push(url);
                        Err("the seam threw".to_string())
                    }
                    _ => {
                        posts
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push((url, body, key));
                        Ok(true)
                    }
                };
                Box::pin(std::future::ready(outcome))
            })
        };
        let notifier = GroupsChangeNotifier::new(
            lister,
            key,
            Some(poster),
            Some(Duration::from_millis(
                step["gather_ms"].as_u64().expect("gather_ms"),
            )),
        );
        if step["dispose"].as_bool().unwrap_or(false) {
            notifier.dispose();
        }
        for change in step["changes"].as_array().expect("a changes array") {
            let group =
                Uuid::parse_str(change["group"].as_str().expect("a group")).expect("a group");
            notifier.changed(group, change["agent"].as_str());
        }
        // The oracle's settle: wait the recorded budget for the posts it
        // recorded, then the quiet window in which no further post may
        // arrive. A step that records no posts gets the whole budget, as the
        // oracle sleeps before its zero.
        let want_posts = step["posts"].as_array().expect("a posts array").len();
        let wait = Duration::from_millis(step["wait_ms"].as_u64().expect("wait_ms"));
        let quiet = Duration::from_millis(step["quiet_ms"].as_u64().expect("quiet_ms"));
        if want_posts == 0 {
            tokio::time::sleep(wait + quiet).await;
        } else {
            let deadline = Instant::now() + wait;
            while Instant::now() < deadline
                && posts.lock().unwrap_or_else(|e| e.into_inner()).len() < want_posts
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            tokio::time::sleep(quiet).await;
        }
        let got = posts.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let refused = refusals.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // The servers the seam refused: the listing's, trimmed, with the path
        // appended, for every one the fail prefix names.
        let mut want_refused: Vec<String> = servers
            .iter()
            .filter(|server| {
                fail_prefix
                    .as_ref()
                    .is_some_and(|prefix| server.starts_with(prefix.as_str()))
            })
            .map(|server| format!("{}{PATH}", server.trim_end_matches('/')))
            .collect();
        want_refused.sort();
        let mut got_refused = refused;
        got_refused.sort();
        assert_eq!(
            got_refused, want_refused,
            "{label}: the servers the seam refused"
        );
        // The urls that went out: the recorded posts, or the step's reached
        // list where the seam throws on a prefix and records the rest.
        let recorded: Vec<(String, String, String)> = step["posts"]
            .as_array()
            .expect("a posts array")
            .iter()
            .map(|post| {
                (
                    post["url"].as_str().expect("a url").to_string(),
                    post["body"].as_str().expect("a body").to_string(),
                    post["key"].as_str().expect("a key").to_string(),
                )
            })
            .collect();
        let mut want_urls: Vec<String> = match step["reached"].as_array() {
            Some(reached) => reached
                .iter()
                .map(|url| url.as_str().expect("a url").to_string())
                .collect(),
            None => recorded.iter().map(|post| post.0.clone()).collect(),
        };
        want_urls.sort();
        let mut got_urls: Vec<String> = got.iter().map(|post| post.0.clone()).collect();
        got_urls.sort();
        assert_eq!(got_urls, want_urls, "{label}: the posts that went out");
        for (url, body, sent_key) in &got {
            let Some((_, want_body, want_key)) = recorded.iter().find(|post| &post.0 == url) else {
                // A reached-only step records no body or key.
                continue;
            };
            assert_eq!(sent_key, want_key, "{label}: the key");
            let mut got_groups = groups_of(body);
            let mut want_groups = groups_of(want_body);
            got_groups.sort();
            want_groups.sort();
            assert_eq!(got_groups, want_groups, "{label}: the body's groups");
            let mut got_agents = agents_of(body);
            let mut want_agents = agents_of(want_body);
            got_agents.sort();
            want_agents.sort();
            assert_eq!(got_agents, want_agents, "{label}: the body's agents");
            if want_groups.len() <= 1 && want_agents.len() <= 1 {
                assert_eq!(body, want_body, "{label}: the body's bytes");
            }
        }
        replayed += 1;
    }
    assert!(replayed >= 7, "only {replayed} notifier steps replayed");
}

/// The fixture's one wire capture replayed: the port's notifier with its
/// production post against a raw loopback stub, compared with the request the
/// pin's `Post` (`WebUtil.MakeRequest`) put on the wire — the request line and
/// the body bytes exactly, and every header the fixture recorded present with
/// its recorded value (the `Host` stand-in excepted, the stub's port being
/// ephemeral on both sides). Headers the port adds beyond the pin's set are
/// not part of that contract and are not compared.
///
/// The stub runs on its own thread, so this test carries a multi-thread
/// runtime: the gather task needs a worker while the test thread waits for
/// the capture.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn change_notices_wire_matches_pin10() {
    let fixture = notices();
    let key = fixture["key"].as_str().expect("the key");
    let steps = steps_of_kind(&fixture, "wire");
    assert_eq!(steps.len(), 1, "the fixture holds one wire step");
    let step = steps[0];
    let label = step["label"].as_str().expect("a label");

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the stub");
    let addr = listener.local_addr().expect("the stub's address");
    let url = format!("http://{addr}/");
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("the stub's connection");
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while stream.read(&mut byte).expect("a read") == 1 {
            head.push(byte[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let head = String::from_utf8(head).expect("an ascii head");
        let mut lines = head.split("\r\n");
        let line = lines.next().expect("a request line").to_string();
        let mut headers = Vec::new();
        let mut length = 0usize;
        let mut expect = false;
        for line in lines {
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                length = value.parse().expect("a content length");
            }
            if name.eq_ignore_ascii_case("expect") {
                expect = true;
            }
            headers.push((name.to_string(), value.to_string()));
        }
        if expect {
            stream
                .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
                .expect("the continue");
        }
        let mut body = vec![0u8; length];
        stream.read_exact(&mut body).expect("the body");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK")
            .expect("the reply");
        stream.flush().expect("the flush");
        drop(stream);
        sender.send((line, headers, body)).expect("the capture");
    });

    // The production post, wrapped so the test sees what it answered: the
    // stub's `OK` is what makes the pin's `Post` true, and the fixture
    // records that reply.
    let outcomes = Arc::new(Mutex::new(Vec::new()));
    let production = GroupsChangeNotifier::production_poster();
    let poster: Poster = {
        let outcomes = Arc::clone(&outcomes);
        Arc::new(move |url: String, body: String, key: String| {
            let production = production.clone();
            let outcomes = Arc::clone(&outcomes);
            Box::pin(async move {
                let outcome = production(url, body, key).await;
                outcomes
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(outcome.clone());
                outcome
            })
        })
    };
    let lister: ServerLister = {
        let url = url.clone();
        Arc::new(move || {
            let url = url.clone();
            Box::pin(std::future::ready(Ok(vec![url])))
        })
    };
    let notifier = GroupsChangeNotifier::new(lister, key, Some(poster), None);
    let change = &step["changes"][0];
    notifier.changed(
        Uuid::parse_str(change["group"].as_str().expect("a group")).expect("a group"),
        change["agent"].as_str(),
    );
    let (line, headers, body) = receiver
        .recv_timeout(Duration::from_secs(10))
        .expect("the stub saw the notice");
    assert_eq!(
        line,
        step["request_line"].as_str().expect("a request line"),
        "{label}"
    );
    assert_eq!(
        hex(&body),
        step["body"].as_str().expect("a body"),
        "{label}: the bytes"
    );
    for recorded in step["headers"].as_array().expect("headers") {
        let name = recorded[0].as_str().expect("a header name");
        let value = recorded[1].as_str().expect("a header value");
        let actual = headers
            .iter()
            .find(|(actual_name, _)| actual_name.eq_ignore_ascii_case(name))
            .unwrap_or_else(|| panic!("{label}: no {name} header"));
        if name.eq_ignore_ascii_case("host") {
            assert!(
                actual.1.starts_with("127.0.0.1:"),
                "{label}: the Host is {}",
                actual.1
            );
            continue;
        }
        assert_eq!(actual.1, value, "{label}: the {name} header");
    }
    assert_eq!(
        step["reply_status"].as_u64(),
        Some(200),
        "{label}: the reply the fixture records"
    );
    assert_eq!(
        step["reply_body"].as_str(),
        Some("OK"),
        "{label}: the reply the fixture records"
    );
    // The wrapper pushes the outcome after the stub's reply lands, which is
    // after the capture the stub sent; wait the outcome out, bounded.
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline
        && outcomes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let outcomes = outcomes.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert_eq!(
        outcomes,
        vec![Ok(true)],
        "{label}: the production post answered the stub's OK"
    );
    notifier.dispose();
}

/// `groups.notice-reply-bytes` in `docs/LIMITS.md`, as a literal rather than
/// as the constant `ferroan_services::groups` exports, for the reason the
/// three caps at the top of this file are literals: the product compares its
/// own constant against this one, so the cap moving under either phase turns
/// this test red — up, and phase one's reply no longer crosses the bound;
/// down, and phase two's at-cap reply starts reporting.
const NOTICE_REPLY_BYTES: usize = 4096;

/// The refusals the process reported of the notice-reply bound, `0` when it
/// reported none. The bound tests above ask the boolean [`refused`] because
/// one ever-hit is all they can read; the two phases below need the count
/// itself — moved by exactly one, then not at all — and a missing line in
/// `ferroan_diag::metrics()` is the zero it reads as, while a malformed one
/// fails phase one's `+ 1` instead of passing vacuously.
fn notice_reply_refusals() -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{}\",action=\"refuse\"}} ",
        ferroan_diag::GROUPS_NOTICE_REPLY_BYTES
    );
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.parse().ok())
        .unwrap_or(0)
}

/// One production post through a fresh notifier against a loopback stub that
/// answers `200 OK` with `reply` as its body: the poster's outcome, and the
/// process's notice-reply refusal count as it stood before the post. The
/// notifier gets a 10 ms gather window — the bound under test is the reply
/// read, not the window — and the outcome is waited out past the poster's
/// five-second deadline, so a slow host fails on an assertion rather than on
/// the wait. The stub reads the request whole before answering, as the wire
/// test's does, and runs on its own thread.
async fn notice_post_over_stub(reply: Vec<u8>) -> (u64, Result<bool, String>) {
    let before = notice_reply_refusals();
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the stub");
    let addr = listener.local_addr().expect("the stub's address");
    let url = format!("http://{addr}/");
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("the stub's connection");
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while stream.read(&mut byte).expect("a read") == 1 {
            head.push(byte[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let head = String::from_utf8(head).expect("an ascii head");
        let mut length = 0usize;
        for line in head.split("\r\n").skip(1) {
            if let Some((name, value)) = line.split_once(':')
                && name.trim().eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().expect("a content length");
            }
        }
        let mut body = vec![0u8; length];
        stream.read_exact(&mut body).expect("the body");
        let mut response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            reply.len()
        )
        .into_bytes();
        response.extend_from_slice(&reply);
        stream.write_all(&response).expect("the reply");
        stream.flush().expect("the flush");
    });

    // The production post, wrapped so the test sees what it answered, exactly
    // as the wire test wraps it.
    let outcomes = Arc::new(Mutex::new(Vec::new()));
    let production = GroupsChangeNotifier::production_poster();
    let poster: Poster = {
        let outcomes = Arc::clone(&outcomes);
        Arc::new(move |url: String, body: String, key: String| {
            let production = production.clone();
            let outcomes = Arc::clone(&outcomes);
            Box::pin(async move {
                let outcome = production(url, body, key).await;
                outcomes
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(outcome.clone());
                outcome
            })
        })
    };
    let lister: ServerLister = {
        let url = url.clone();
        Arc::new(move || {
            let url = url.clone();
            Box::pin(std::future::ready(Ok(vec![url])))
        })
    };
    let notifier = GroupsChangeNotifier::new(
        lister,
        "the groups key",
        Some(poster),
        Some(Duration::from_millis(10)),
    );
    notifier.changed(
        Uuid::parse_str("00000000-0000-4000-8000-00000000000a").expect("a group"),
        None,
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    let outcome = loop {
        let got = outcomes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .first()
            .cloned();
        if let Some(outcome) = got {
            break outcome;
        }
        assert!(
            Instant::now() < deadline,
            "the production post never answered the stub"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    notifier.dispose();
    (before, outcome)
}

/// `groups.notice-reply-bytes`, the one bound Ferroan adds over the pin in
/// the notifier's post, and the probe that drives it: the pin's `Post`
/// (`GroupsChangeNotice.cs` 279-284) reads the region's reply whole
/// (`WebUtil.cs` 1280-1286, `ReadToEnd`) and answers `true` only for `OK`,
/// while the port tests each chunk against the remaining allowance before
/// copying it, stops the read at the cap, answers the same `false` the pin's
/// compare would and reports the hit with the length that crossed. The wire test above
/// drives the same production post, but its two-byte `OK` reply crosses no
/// bound and the notifier steps reply through the recording poster, so this
/// is what makes the bound's two halves red when either is dropped: with the
/// bound and its `refuse` call gone, phase one's reply is read whole and the
/// count never moves.
///
/// Phase one replies past the cap: the poster must answer `false` — the
/// transport's own failure answers `Err`, so this also says the stub was
/// reached and answered `200` — and the refusal count must move by exactly
/// one. Phase two replies at the cap: the pin reads it whole and its compare
/// answers `false` on the bytes, so the port answers `false` too and reports
/// nothing; a bound that fires at the cap itself, or a cap lowered under a
/// reply the pin would have read, turns this phase red.
///
/// The two phases run in one test and in order because the count is process
/// wide and the tests share the process: this file's only other
/// `production_poster` user is the wire test, whose `OK` reply cannot cross
/// any cap, and two tests would let one's refusal land inside the other's
/// count window. The stub runs on its own thread, so this test carries a
/// multi-thread runtime as the wire test does: the gather task needs a worker
/// while the test thread waits for the outcome.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn groups_refuses_a_notice_reply_past_its_bound() {
    let (before, outcome) = notice_post_over_stub(vec![b'X'; NOTICE_REPLY_BYTES + 1]).await;
    assert_eq!(
        outcome,
        Ok(false),
        "the past-cap reply is not OK; the pin's whole read answers the same false"
    );
    assert_eq!(
        notice_reply_refusals(),
        before + 1,
        "groups.notice-reply-bytes reported the refusal that stopped the read"
    );

    let (before, outcome) = notice_post_over_stub(vec![b'X'; NOTICE_REPLY_BYTES]).await;
    assert_eq!(
        outcome,
        Ok(false),
        "the at-cap reply is not OK either; the count is what separates the phases"
    );
    assert_eq!(
        notice_reply_refusals(),
        before,
        "a reply the pin reads whole within the bound reports no refusal"
    );
}

// ---------------------------------------------------------------------------
// The hypergrid groups service and its connector (Q37f1)
// ---------------------------------------------------------------------------

/// The hypergrid observations of the same oracle run (Q37f1): the steps the
/// pinned `HGGroupsService` answered on `POST /hg-groups`, and the forms the
/// pinned `GroupsServiceHGConnector` put on the wire against a recording stub.
/// Both halves read and write the same four databases the oracle's does — the
/// group store, the grid user store, the offline IM store and the account store
/// — through their own production write path: `seed_rows` writes
/// `fixtures/groups/hg-seed.json` through `GroupsStore` and `GridUserStore` as
/// the oracle writes it through the two plugins, and `seed_accounts` writes
/// the six accounts the oracle's stub answers with through `AccountService`.
const HG: &str = include_str!("../../../fixtures/groups/hg-groups.json");
/// The seed the hypergrid steps read and write. It holds the same eight arrays
/// `seed.json` holds, so `seed_rows` writes it unchanged, and the two groups
/// it holds are the ones the proxy paths turn on: a proxy and a group that is
/// not one.
const HG_SEED: &str = include_str!("../../../fixtures/groups/hg-seed.json");

/// The four databases the oracle's hypergrid half opens. `Sealed` carries the
/// two the local connector opens and seventeen call sites depend on it, so the
/// four are their own.
struct HgSealed {
    dir: ferroan_testkit::TempDir,
    groups_db: PathBuf,
    user_db: PathBuf,
    im_db: PathBuf,
    account_db: PathBuf,
}

fn hg_sealed(name: &str) -> HgSealed {
    let dir = temp_dir(name);
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite");
    let path = |name: &str| {
        let path = dir.path().join(name);
        std::fs::copy(fixtures.join(name), &path).expect("copy a fixture database");
        path
    };
    let groups_db = path("os_groups_Store.db");
    let user_db = path("GridUserStore.db");
    let im_db = path("IM_Store.db");
    let account_db = path("UserAccount.db");
    HgSealed {
        dir,
        groups_db,
        user_db,
        im_db,
        account_db,
    }
}

/// `[Startup] HomeURI`, which the universal identifiers are built against
/// (`HgGroupsCases.cs` `HomeUri`).
const HOME_URI: &str = "http://home.example/";
/// The six accounts the oracle's stub answers with, as principal id, first name
/// and last name (`HgGroupsCases.cs` `Run`, 162-174). They are written here
/// through `AccountService` rather than answered by a second stub, because the
/// store is what the port reads: `UserAccountService.GetUserAccount` looks the
/// row up in the `PrincipalID` column and hands back that row's own id
/// (`UserAccountService.cs` 285-308, 204-260), so the id asked for is the id
/// rendered, and a stub holding a second id per agent would record identifiers
/// the pin never produces.
///
/// The fifth is the foreigner `Util.UniversalIdentifier`'s two-part branch turns
/// on: its last name holds an '@' and its first name splits into two parts, so
/// the identifier joins the two with a space and drops the last name whole
/// (`Util.cs` 4490-4500). The proxy's recorded `FounderUUI` is that branch's own
/// output and the local group's is the ordinary branch beside it, so a port that
/// takes one branch for both differs on one of the two records.
const ACCOUNTS: [(&str, &str, &str); 6] = [
    (MEMBER, "Resident", "One"),
    ("00000000-0000-4000-8000-000000000002", "Owner", "Oflocal"),
    ("00000000-0000-4000-8000-000000000003", "Proxy", "Member"),
    (NEWCOMER, "New", "comer"),
    (
        "00000000-0000-4000-8000-000000000005",
        "Resident.One",
        "Of@local",
    ),
    ("00000000-0000-4000-8000-000000000006", "Remain", "Inproxy"),
];

/// Write the six accounts through `AccountService`, which is the store the
/// hypergrid connector opens and the one its two universal-identifier
/// conversions read. `AccountService::open` writes the god row before it
/// answers; no step reads it, and it is the store's own behaviour either way.
async fn seed_accounts(path: &Path) {
    let pool = Pool::open(Backend::Sqlite, &connection(path), &["UserAccount"])
        .await
        .expect("the account pool");
    let closer = pool.closer();
    let store = AccountStore::new(pool, "UserAccounts").expect("the account store");
    let service = AccountService::open(store, Arc::new(SystemClock), AccountPlugins::none())
        .await
        .expect("the account service");
    for (agent, first, last) in ACCOUNTS {
        let account = Account {
            first_name: first.to_string(),
            last_name: last.to_string(),
            email: String::new(),
            principal_id: id(agent),
            scope_id: Uuid::nil(),
            user_level: 0,
            user_flags: 0,
            user_title: None,
            user_country: None,
            local_to_grid: true,
            service_urls: Vec::new(),
            created: 0,
            display_name: None,
            name_changed: 0,
        };
        service
            .store_user(&account)
            .await
            .expect("store an account");
    }
    closer.close().await;
}

/// The ini the hypergrid connector opens from, beside the two the local
/// connector reads: the two plugin keys it loads and the `[Startup] HomeURI` the
/// universal identifiers are built against. There is no `[Network]` section, so
/// `ControlPlaneAccess` trusts the loopback and refuses nothing else
/// (`control_plane.rs` 96-134), which is what leaves the marker header as the
/// only refusal a loopback step can produce — and the fixture holds exactly two.
fn hg_config(sealed: &HgSealed) -> Config {
    let mut config = config(&sealed.groups_db, &sealed.user_db);
    config.set("Groups", "OfflineIMService", "OpenSim.Addons.OfflineIM.dll");
    config.set(
        "Groups",
        "UserAccountService",
        "OpenSim.Services.UserAccountService.dll",
    );
    config.set("Startup", "HomeURI", HOME_URI);
    config.set("Messaging", "StorageProvider", "OpenSim.Data.SQLite.dll");
    config.set("Messaging", "ConnectionString", &connection(&sealed.im_db));
    config.set("Messaging", "Realm", "im_offline");
    config.set(
        "UserAccountService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set(
        "UserAccountService",
        "ConnectionString",
        &connection(&sealed.account_db),
    );
    config
}

const MEMBER: &str = "00000000-0000-4000-8000-000000000001";
const NEWCOMER: &str = "00000000-0000-4000-8000-000000000004";
const FRESH: &str = "00000000-0000-4000-8000-0000000000a3";
const NEW_NOTICE: &str = "00000000-0000-4000-8000-0000000000c3";
const ATTACHMENT_ITEM: &str = "00000000-0000-4000-8000-0000000000d1";
const ATTACHMENT_OWNER: &str = "00000000-0000-4000-8000-000000000009";
const PROXY_TOKEN: &str = "proxy-token";
const EAST_LOCATION: &str = "http://east.example:8002/";

/// The universal user identifier the connector half drives, built from
/// `HOME_URI` so the two cannot drift: the agent's own id, a semicolon, the home
/// URI and a semicolon, and the name (`Util.cs` 4484-4505, reached from
/// `GroupsServiceHGConnectorModule.cs` 636 and 660). The caller side builds it
/// for a foreign agent and sends the bare UUID for one of this grid's own
/// (619-626, 644-661), and `VerifyToken` resolves the read half by principal id
/// (`HGGroupsService.cs` 368-383), so the shape is driven whole and the
/// recorded answers say which of the two spellings each read used.
fn requesting_agent_uui() -> String {
    format!("{MEMBER};{HOME_URI};Resident One")
}

/// An id the fixture holds.
fn id(text: &str) -> Uuid {
    Uuid::parse_str(text).expect("an id the fixture holds")
}

/// `bool.ToString()`, which is what the wire and the recorded answers both
/// carry (`HgGroupsCases.cs` `Text`).
fn bool_text(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

/// A parsed field as the text a `.ToString()` puts where the pin writes one: a
/// `bool` in title case, an integer in decimal, a text or a uuid itself.
/// `Field::csharp_text` holds the same rule inside `ferroan-http` and is
/// crate-private, and a record field is a `Str`, a `Uuid`, a `Bool` or an
/// `Int` — the container variants and the null are not record fields.
fn field_text(field: &Field) -> String {
    match field {
        Field::Str(text) | Field::Uuid(text) => text.clone(),
        Field::Bool(value) => bool_text(*value).to_string(),
        Field::Int(value) => value.to_string(),
        Field::Null | Field::List(_) | Field::Map(_) => String::new(),
    }
}

/// The two clock reads a step's stamp cells are tested against, as the oracle's
/// `Stamp` tests them: the moment the run began and the moment it ended.
struct Window {
    started: chrono::DateTime<chrono::Utc>,
    now: chrono::DateTime<chrono::Utc>,
}

/// Which of the two stamp spellings a cell carries. `os_groups_notices` declares
/// `TMStamp` an `int` and the service writes the integer seconds of the write;
/// `os_groups_invites` declares it a `timestamp` and the column's own
/// `CURRENT_TIMESTAMP` default writes SQLite's UTC text
/// (`fixtures/db/sqlite/os_groups_Store.db`). The oracle tests both against the
/// same window under both the UTC and the local reading, because the ADO driver
/// hands the second back as a `DateTime` and the row reader stringifies it in
/// the running culture; a port that reads the column back the way SQLite wrote
/// it needs only one.
#[derive(Clone, Copy)]
enum StampKind {
    Seconds,
    Text,
}

/// A cell inside this run's window either side of it, as `stamp_cell` and
/// `seconds_in_window` test the dump's.
fn stamp_in_window(value: &str, kind: StampKind, window: &Window) -> bool {
    match kind {
        StampKind::Seconds => value
            .parse::<i64>()
            .is_ok_and(|seconds| seconds_in_window(seconds, window.started, window.now)),
        StampKind::Text => {
            // SQLite writes `CURRENT_TIMESTAMP` as "yyyy-MM-dd HH:mm:ss" UTC, a
            // fixed format that orders as text.
            let low = (window.started - chrono::Duration::seconds(STAMP_MARGIN_SECONDS))
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();
            let high = (window.now + chrono::Duration::seconds(STAMP_MARGIN_SECONDS))
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();
            value >= low.as_str() && value <= high.as_str()
        }
    }
}

/// A row's `Data` as the fixture records it: the recorded keys, each the row's
/// own text, with a `<stamp>` cell matched against this run's window instead of
/// compared (`HgGroupsCases.cs` `Stamp`, `Data`). A recorded text that is not
/// the placeholder is compared as itself, which is what the seed's years-back
/// stamps are.
fn hg_data(
    recorded: &Value,
    actual: &BTreeMap<String, String>,
    kind: StampKind,
    window: &Window,
    label: &str,
) -> Value {
    let want = recorded
        .as_object()
        .unwrap_or_else(|| panic!("{label}: no data object"));
    assert_eq!(
        want.len(),
        actual.len(),
        "{label}: the row holds a different number of fields"
    );
    let mut fields = serde_json::Map::new();
    for (key, value) in want {
        let text = value
            .as_str()
            .unwrap_or_else(|| panic!("{label}: {key} is not a string"));
        let got = actual
            .get(key)
            .unwrap_or_else(|| panic!("{label}: the row holds no {key}"));
        if text == "<stamp>" {
            assert!(
                stamp_in_window(got, kind, window),
                "{label}: {key} is {got:?}, which is neither this run's clock nor the recorded text"
            );
            // The placeholder and not this run's clock, as `<invite>` above is
            // the placeholder and not the row's own: the stamp is whatever
            // second the store wrote it in, so the two sides of the comparison
            // can only meet on the placeholder the window test just accepted.
            fields.insert(key.clone(), Value::String(text.to_string()));
            continue;
        }
        fields.insert(key.clone(), Value::String(got.clone()));
    }
    Value::Object(fields)
}

/// The origin seam the pin's own property is (`HGGroupsService.cs` 58-63,
/// "Replaced in tests"), and the oracle's `NoticeOrigin`: a list of what it was
/// asked and a queue of what it answers, the four answers running out into a
/// default of yes (`HgGroupsCases.cs` 479-487).
struct RecordingOrigin {
    asked: Mutex<Vec<String>>,
    answers: Mutex<VecDeque<String>>,
}

impl RecordingOrigin {
    fn new() -> Self {
        Self {
            asked: Mutex::new(Vec::new()),
            answers: Mutex::new(VecDeque::from([
                "no".to_string(),
                "throw".to_string(),
                "yes".to_string(),
                "yes".to_string(),
            ])),
        }
    }
}

impl NoticeOrigin for RecordingOrigin {
    fn verify_notice<'a>(
        &'a self,
        location: &'a str,
        notice_id: Uuid,
        group_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<bool, HgError>> + Send + 'a>> {
        Box::pin(async move {
            self.asked
                .lock()
                .expect("the origin's record")
                .push(format!("{location} {notice_id} {group_id}"));
            let answer = self
                .answers
                .lock()
                .expect("the origin's queue")
                .pop_front()
                .unwrap_or_else(|| "yes".to_string());
            match answer.as_str() {
                "yes" => Ok(true),
                // The pin's `catch` logs and treats the notice as unconfirmed
                // (`HGGroupsService.cs` 270-278), so the error is what the
                // second ADDNOTICE case is answered with.
                "throw" => Err(HgError::Service(
                    "the origin grid did not answer".to_string(),
                )),
                _ => Ok(false),
            }
        })
    }
}

/// Send every recorded hypergrid step to the Rust router and compare the status,
/// the content type and the reply bytes of each, the header the two refusals
/// carried and the questions the origin seam was asked; then, for a proxy step,
/// the invitation row and the messages it stored, and for a notice step the
/// notice row.
async fn hg_replay(
    http: &HgGroupsHttp,
    origin: &RecordingOrigin,
    store: &GroupsStoreBackend,
    messages: &Pool,
) -> usize {
    let fixture: Value = serde_json::from_str(HG).expect("the hypergrid fixture");
    assert_eq!(
        fixture["pin"],
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
        "the fixture was not recorded at the pin in docs/REFERENCES.md"
    );
    assert_eq!(fixture["backend"], "sqlite");
    let router = http.clone().into_router();
    // The peer the pin's `BaseHttpServer` was started with. Without it the
    // handler has no address to check against and refuses, which is its own
    // documented answer (`hg.rs` 1151-1163) and not the one a step recorded.
    let peer = std::net::SocketAddr::from(([127, 0, 0, 1], 8002));
    let mut window = Window {
        started: chrono::Utc::now(),
        now: chrono::Utc::now(),
    };
    let mut last_message = 0;
    let mut replayed = 0;
    for step in fixture["steps"].as_array().expect("steps") {
        let label = step["label"].as_str().expect("a label");
        let body = step["body"].as_str().expect("a body").to_string();
        let told = origin.asked.lock().expect("the origin's record").len();
        let mut request = Request::builder()
            .method(step["method"].as_str().expect("a method"))
            .uri(step["target"].as_str().expect("a target"));
        if let Some(marker) = step["marker"].as_str() {
            request = request.header(marker, "a script's own grid");
        }
        let mut request = request.body(Body::from(body.clone())).expect("a body");
        // The peer, carried the way the listener carries it. Robust serves the
        // router with `into_make_service_with_connect_info::<SocketAddr>`
        // (`crates/ferroan-robust/src/main.rs`, `axum_serve`), which wraps every
        // request in the `ConnectInfo<SocketAddr>` extension `post_hg_groups`
        // reads (`hg.rs` 1151-1163). `MockConnectInfo` is not that: it inserts
        // its own type and only the `ConnectInfo` **extractor** falls back to it
        // (axum 0.8.9 `src/extract/connect_info.rs` 160-168), and this handler
        // reads the extension because a router mounted without one has no
        // address to check a caller against.
        request
            .extensions_mut()
            .insert(axum::extract::connect_info::ConnectInfo(peer));
        let response = router.clone().oneshot(request).await.expect("a response");
        assert_eq!(
            response.status().as_u16() as u64,
            step["status"].as_u64().expect("a status"),
            "{label}"
        );
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            step["contentType"].as_str().expect("a content type"),
            "{label}"
        );
        let bytes = to_bytes(response.into_body(), 1 << 20)
            .await
            .expect("a body");
        assert_eq!(
            hex(&bytes),
            step["reply"].as_str().expect("a reply"),
            "{label}"
        );
        window.now = chrono::Utc::now();
        hg_origin(step, origin, told, label);
        if body.contains("METHOD=POSTGROUP") {
            hg_invite(
                step,
                store,
                messages,
                &body,
                &window,
                &mut last_message,
                label,
            )
            .await;
        } else if body.contains("METHOD=ADDNOTICE") {
            hg_notice(step, store, &body, &window, label).await;
        }
        replayed += 1;
    }
    replayed
}

/// The questions the origin seam was asked by this step, as the oracle records
/// them: `null` when it was not asked, and otherwise the `"; "`-joined
/// `location notice group` of every ask it was (`HgGroupsCases.cs` 486 for the
/// per-ask text and 520-522 for the `Server` loop's `step["origin"]`).
fn hg_origin(step: &Value, origin: &RecordingOrigin, before: usize, label: &str) {
    let asked = origin.asked.lock().expect("the origin's record");
    assert_eq!(
        asked[before..].join("; "),
        step["origin"].as_str().unwrap_or(""),
        "{label}: the questions the origin was asked"
    );
}

/// The invitation row and the messages a proxy step left. The invitation's own
/// id is `UUID.Random()` (`HGGroupsService.cs` 308), so it is recorded as the
/// `<invite>` placeholder and the comparison that witnesses it is the one below,
/// on the message's session id: a port that drew its own dice twice would still
/// record two `<invite>`s. It runs on the messages this step stored, so the case
/// that stores none because its agent is already a member compares nothing — and
/// that case is the one that leaves the row from the step before it standing.
async fn hg_invite(
    step: &Value,
    store: &GroupsStoreBackend,
    messages: &Pool,
    body: &str,
    window: &Window,
    last_message: &mut i64,
    label: &str,
) {
    let fields = hg_form(body);
    let group = hg_field(&fields, "GroupID", label);
    let agent = hg_field(&fields, "AgentID", label);
    let row = store
        .retrieve_invitation_of(id(&group), &agent)
        .await
        .expect("the invitation row");
    let recorded = &step["invite"];
    let invite_id = match &row {
        None => {
            assert!(
                recorded.is_null(),
                "{label}: the step left an invitation row the fixture does not hold"
            );
            None
        }
        Some(row) => {
            assert!(
                !recorded.is_null(),
                "{label}: the fixture holds an invitation row and the step left none"
            );
            let invite_id = row.invite_id;
            let mut keys = serde_json::Map::new();
            keys.insert("invite_id".into(), Value::String("<invite>".to_string()));
            keys.insert("group_id".into(), Value::String(row.group_id.to_string()));
            keys.insert("role_id".into(), Value::String(row.role_id.to_string()));
            keys.insert(
                "principal_id".into(),
                Value::String(row.principal_id.clone()),
            );
            keys.insert(
                "data".into(),
                hg_data(&recorded["data"], &row.data, StampKind::Text, window, label),
            );
            assert_eq!(
                Value::Object(keys),
                *recorded,
                "{label}: the invitation row"
            );
            Some(invite_id)
        }
    };
    let stored = hg_new_messages(messages, last_message).await;
    let recorded = step["messages"]
        .as_array()
        .unwrap_or_else(|| panic!("{label}: no messages array"));
    assert_eq!(
        stored.len(),
        recorded.len(),
        "{label}: the step stored a different number of messages"
    );
    for (message, want) in stored.iter().zip(recorded) {
        if let Some(invite_id) = invite_id {
            assert_eq!(
                message.im_session_id, invite_id,
                "{label}: the message's session id is not the invitation row's"
            );
        }
        assert_eq!(hg_message(message), *want, "{label}: the stored message");
    }
}

/// The notice row an ADDNOTICE step left, which is where the connector's
/// `AttachmentType`-into-`attName` defect shows: `HandleAddNotice` reads
/// `AttachmentName` out of the `AttachmentType` key
/// (`HGGroupsServiceRobustConnector.cs` 381), so the case that sends both stores
/// the type under the name and the name is lost.
async fn hg_notice(
    step: &Value,
    store: &GroupsStoreBackend,
    body: &str,
    window: &Window,
    label: &str,
) {
    let fields = hg_form(body);
    let Some(notice) = fields.get("NoticeID") else {
        // The oracle's `Notice` answers null on a body with no `NoticeID`. Every
        // ADDNOTICE the fixture holds carries one, so this arm is what a
        // regenerated file that dropped it would take.
        assert!(
            step["notice"].is_null(),
            "{label}: the step left a notice the fixture does not hold"
        );
        return;
    };
    let row = store
        .retrieve_notice(id(&field_text(notice)))
        .await
        .expect("the notice row");
    let recorded = &step["notice"];
    let Some(row) = row else {
        assert!(
            recorded.is_null(),
            "{label}: the step left a notice row the fixture does not hold"
        );
        return;
    };
    assert!(
        !recorded.is_null(),
        "{label}: the fixture holds a notice row and the step left none"
    );
    let mut keys = serde_json::Map::new();
    keys.insert("group_id".into(), Value::String(row.group_id.to_string()));
    keys.insert("notice_id".into(), Value::String(row.notice_id.to_string()));
    keys.insert(
        "data".into(),
        hg_data(
            &recorded["data"],
            &row.data,
            StampKind::Seconds,
            window,
            label,
        ),
    );
    assert_eq!(Value::Object(keys), *recorded, "{label}: the notice row");
}

/// The fields of a recorded body, parsed the way the handler parses it — the
/// handler trims first — and the way the oracle reads the same body back out of
/// it to find the row the step wrote (`HgGroupsCases.cs` `Invitation`, `Notice`).
fn hg_form(body: &str) -> FieldMap {
    parse_query_string(body.trim())
        .unwrap_or_else(|error| panic!("the recorded body does not parse: {error}"))
}

fn hg_field(fields: &FieldMap, key: &str, label: &str) -> String {
    match fields.get(key) {
        Some(field) => field_text(field),
        None => panic!("{label}: the body carries no {key}"),
    }
}

/// Every message stored since the previous step, in the order they were stored,
/// read out of the `im_offline` table the invitation path wrote them to. The
/// invitation is stored with `StoreMessage` and nothing reads it back, so the
/// list is the whole evidence.
async fn hg_new_messages(messages: &Pool, last: &mut i64) -> Vec<StoredMessage> {
    let rows = sqlx::query("select ID, Message from im_offline where ID > ? order by ID")
        .bind(*last)
        .fetch_all(messages.sqlite().expect("a SQLite pool"))
        .await
        .expect("the offline IM query");
    let mut out = Vec::new();
    for row in rows {
        let id: i64 = row.get("ID");
        let text: String = row.get("Message");
        assert!(id > *last, "the offline IM ids do not increase");
        *last = id;
        out.push(
            decode(&text)
                .unwrap_or_else(|error| panic!("the stored message does not parse: {error}")),
        );
    }
    out
}

/// One stored message as the fixture records it: the thirteen keys the oracle's
/// `Messages` writes (`HgGroupsCases.cs` 657-682). `imSessionID` is the
/// invitation's random id and becomes the same `<invite>` placeholder as the row
/// above, and the position is `Vector3.Zero`, which three whole zeros render the
/// same in every culture, so neither carries this run's clock or dice into the
/// comparison.
fn hg_message(message: &StoredMessage) -> Value {
    let mut fields = serde_json::Map::new();
    fields.insert("imSessionID".into(), Value::String("<invite>".to_string()));
    fields.insert(
        "fromAgentID".into(),
        Value::String(message.from_agent_id.to_string()),
    );
    fields.insert(
        "toAgentID".into(),
        Value::String(message.to_agent_id.to_string()),
    );
    fields.insert(
        "timestamp".into(),
        Value::from(i64::from(message.timestamp)),
    );
    fields.insert(
        "fromAgentName".into(),
        Value::String(message.from_agent_name.clone()),
    );
    fields.insert("message".into(), Value::String(message.message.clone()));
    fields.insert("dialog".into(), Value::from(i64::from(message.dialog)));
    fields.insert("fromGroup".into(), Value::Bool(message.from_group));
    fields.insert("offline".into(), Value::from(i64::from(message.offline)));
    fields.insert(
        "ParentEstateID".into(),
        Value::from(i64::from(message.parent_estate_id)),
    );
    fields.insert(
        "position".into(),
        Value::String(position_text(message.position)),
    );
    fields.insert(
        "regionID".into(),
        Value::String(message.region_id.to_string()),
    );
    fields.insert(
        "binaryBucket".into(),
        Value::String(hex(&message.binary_bucket)),
    );
    Value::Object(fields)
}

/// The 52 steps the pinned `HGGroupsService` answered, replayed.
#[tokio::test]
async fn sqlite_hg_groups_http_matches_pin10() {
    let sealed = hg_sealed("ferroan-hg-groups");
    {
        let seed: Value = serde_json::from_str(HG_SEED).expect("hg-seed.json");
        let pool = Pool::open(
            Backend::Sqlite,
            &connection(&sealed.groups_db),
            &["os_groups_Store"],
        )
        .await
        .expect("groups pool");
        let store = GroupsStoreBackend::open(pool, "os_groups").expect("groups store");
        let user_pool = Pool::open(
            Backend::Sqlite,
            &connection(&sealed.user_db),
            &["GridUserStore"],
        )
        .await
        .expect("grid user pool");
        let griduser = GridUserStore::open(user_pool).expect("grid user store");
        seed_rows(&store, &griduser, &seed).await;
        store.close().await;
        griduser.close().await;
    }
    seed_accounts(&sealed.account_db).await;
    let origin = Arc::new(RecordingOrigin::new());
    let http = HgGroupsHttp::open_with_origin(&hg_config(&sealed), origin.clone())
        .await
        .expect("open the hypergrid groups connector");
    // The invitation, notice and message reads run against the same files the
    // connector writes, on connections of the test's own, as the oracle's reads
    // do between its steps.
    let groups = Pool::connect(Backend::Sqlite, &connection(&sealed.groups_db))
        .await
        .expect("a groups read pool");
    let store = GroupsStoreBackend::open(groups, "os_groups").expect("the groups read store");
    let messages = Pool::connect(Backend::Sqlite, &connection(&sealed.im_db))
        .await
        .expect("an offline IM read pool");
    let replayed = hg_replay(&http, &origin, &store, &messages).await;
    // A fixture whose steps silently stopped matching would still pass, and a
    // floor left at the read half's count would pass a regenerated file that
    // dropped the writes with it. The fixture holds 52 steps at this tip, so the
    // floor sits under the whole: a regeneration that loses the proxy or the
    // notice half goes red here, and one that grows the file cannot lower it.
    assert!(replayed >= 45, "only {replayed} hypergrid steps replayed");
    store.close().await;
    messages.close().await;
    http.close().await;
    sealed.dir.assert_removed();
}

/// What the stub took, as the fixture records it. The header list is not among
/// them: `IOSHttpRequest.Headers` is a `NameValueCollection` and enumerates its
/// keys and not pairs, the set it holds is the pin's own HTTP stack's and not the
/// connector's, and the two stacks do not send the same headers, so a list one of
/// them invented is not a contract (`HgGroupsCases.cs` 1077-1090).
struct Capture {
    method: String,
    path: String,
    body: String,
}

/// The stub's state: what it took and what it has left to answer with.
#[derive(Default)]
struct Stub {
    requests: Vec<Capture>,
    replies: VecDeque<String>,
}

/// The reason a request nobody queued for is answered with, so that such a
/// request says so and does not arrive at a case as a plausible `NULL`
/// (`HgGroupsCases.cs` `RecordingStub.ProcessRequest`). Its `REASON` is what the
/// probe below reads, and the reply is built from this so the two are one text.
const UNSERVED_REASON: &str = "no reply was queued for this request";

fn unserved() -> String {
    format!(
        "<ServerResponse><REASON>{UNSERVED_REASON}</REASON><RESULT>NULL</RESULT></ServerResponse>"
    )
}

async fn stub_handler(
    State(stub): State<Arc<Mutex<Stub>>>,
    method: axum::http::Method,
    uri: axum::http::Uri,
    body: Body,
) -> axum::response::Response {
    let bytes = to_bytes(body, HG_REQUEST_BYTES)
        .await
        .expect("the stub's own request body");
    let text = String::from_utf8(bytes.to_vec()).expect("a utf-8 request body");
    let mut stub = stub.lock().expect("the stub");
    stub.requests.push(Capture {
        method: method.to_string(),
        path: uri.path().to_string(),
        body: text,
    });
    let reply = stub.replies.pop_front().unwrap_or_else(unserved);
    drop(stub);
    axum::response::Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/xml")
        .body(Body::from(reply.into_bytes()))
        .expect("a response")
}

/// The 21 forms the pinned `GroupsServiceHGConnector` put on the wire, replayed:
/// each queued with the reply the pin's own service wrote, called, and compared
/// against the bytes the Rust connector put on the wire and the answer its call
/// returned.
///
/// The stub stands where another grid's hypergrid groups service stands and
/// answers in order across the whole half, so each case queues one reply and
/// makes one request and the queue is asserted drained after it: a reply left
/// behind would answer the case after it, and every label after that would name a
/// reply it did not get (`HgGroupsCases.cs` `Form`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hg_groups_connector_forms_match_pin10() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind the stub");
    let port = listener.local_addr().expect("the stub's address").port();
    let stub = Arc::new(Mutex::new(Stub::default()));
    let app = axum::Router::new()
        .route("/hg-groups", axum::routing::post(stub_handler))
        .with_state(Arc::clone(&stub));
    let server =
        tokio::spawn(async move { axum::serve(listener, app).await.expect("the stub server") });
    let connector = GroupsServiceHGConnector::new(&format!("http://127.0.0.1:{port}/"));

    // One request through the connector's own path before any case, because
    // `make_request` answers nothing on every error its call raises
    // (`GroupsServiceHGConnector.cs` 266-275) and a stub that cannot be reached
    // looks from a case like a refusal. `CreateProxy`'s refusal branch reads
    // `REASON`, which is what tells the two apart: an empty reason means the call
    // threw and the stub's own text means the reply was received and parsed.
    // Nothing is queued, so no case is spent on it.
    let (result, reason) = connector
        .create_proxy(
            &requesting_agent_uui(),
            NEWCOMER,
            PROXY_TOKEN,
            id(FRESH),
            EAST_LOCATION,
            "East Users",
        )
        .await
        .expect("the probe");
    assert!(!result, "the probe was not answered with a refusal");
    assert_eq!(
        reason, UNSERVED_REASON,
        "the probe did not reach the stub, so every case below would be answered by the swallow"
    );
    assert_eq!(
        stub.lock().expect("the stub").requests.len(),
        1,
        "the probe made no request the stub took"
    );

    let fixture: Value = serde_json::from_str(HG).expect("the hypergrid fixture");
    assert_eq!(
        fixture["pin"],
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
        "the fixture was not recorded at the pin in docs/REFERENCES.md"
    );
    let mut replayed = 0;
    for form in fixture["forms"].as_array().expect("forms") {
        let label = form["label"].as_str().expect("a label");
        let wants_request = !form["request"].is_null();
        let before = stub.lock().expect("the stub").requests.len();
        if wants_request {
            stub.lock()
                .expect("the stub")
                .replies
                .push_back(form["reply"].as_str().expect("a reply").to_string());
        }
        let answer = hg_form_answer(label, &connector).await;
        let stub = stub.lock().expect("the stub");
        let made = stub.requests.len() - before;
        let expected = if wants_request { "one" } else { "none" };
        assert_eq!(
            made,
            usize::from(wants_request),
            "{label}: the connector made {made} requests, and {expected} was expected"
        );
        assert!(
            stub.replies.is_empty(),
            "{label}: a queued reply was left unserved, so the case after it would be answered \
             with this one"
        );
        if wants_request {
            let captured = stub.requests.last().expect("a captured request");
            let recorded = &form["request"];
            assert_eq!(
                captured.method,
                recorded["method"].as_str().expect("a method"),
                "{label}"
            );
            assert_eq!(
                captured.path,
                recorded["path"].as_str().expect("a path"),
                "{label}"
            );
            assert_eq!(
                captured.body,
                recorded["body"].as_str().expect("a body"),
                "{label}"
            );
            assert_eq!(
                captured.body.len(),
                recorded["bodyLength"].as_u64().expect("a body length") as usize,
                "{label}: the body's UTF-8 byte count"
            );
        } else {
            assert!(
                form["reply"].is_null(),
                "{label}: the one case that makes no request has a reply"
            );
        }
        assert_eq!(answer, form["answer"], "{label}: the answer");
        drop(stub);
        replayed += 1;
    }
    // The fixture holds 21 forms at this tip. The loop counts what it walked, so
    // the floor is what a regenerated file that dropped a form cannot lower: it
    // sits under the whole, the way the steps' does.
    assert!(replayed >= 18, "only {replayed} forms replayed");
    server.abort();
}

/// The answer the connector's call for one recorded form returned, rendered the
/// way the oracle records it. The dispatch is on the label because the fixture
/// records the answer and not the call: several labels share one call and only
/// the reply the case queued separates them, and a label this file does not
/// dispatch panics rather than answering something the fixture cannot match.
async fn hg_form_answer(label: &str, connector: &GroupsServiceHGConnector) -> Value {
    let uui = requesting_agent_uui();
    match label {
        "create proxy" | "create proxy refused" | "create proxy a NULL result" => {
            let (result, reason) = connector
                .create_proxy(
                    &uui,
                    NEWCOMER,
                    PROXY_TOKEN,
                    id(FRESH),
                    EAST_LOCATION,
                    "East Users",
                )
                .await
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            let mut fields = serde_json::Map::new();
            fields.insert(
                "result".into(),
                Value::String(bool_text(result).to_string()),
            );
            fields.insert("reason".into(), Value::String(reason));
            Value::Object(fields)
        }
        // The pin discards the answer, so the recorded one is null and the
        // request the stub took is the whole evidence (`GroupsServiceHGConnector.cs`
        // 82-89).
        "remove agent" => {
            connector
                .remove_agent_from_group(NEWCOMER, id(FRESH), PROXY_TOKEN)
                .await;
            Value::Null
        }
        "get group record by id" | "get group record null" => {
            hg_record(connector, id(FRESH), "", label).await
        }
        "get group record by name" => hg_record(connector, Uuid::nil(), "East Users", label).await,
        // Neither id nor name: the connector returns before it makes a request
        // (`GroupsServiceHGConnector.cs` 93-94), so nothing goes on the wire and
        // the answer is null.
        "get group record with neither" => hg_record(connector, Uuid::nil(), "", label).await,
        "get group members" | "get group members a NULL result" => {
            let members = connector
                .get_group_members(&uui, id(FRESH), PROXY_TOKEN)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            hg_rows(&members, members_record)
        }
        "get group roles" | "get group roles a NULL result" => {
            let roles = connector
                .get_group_roles(&uui, id(FRESH), PROXY_TOKEN)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            hg_rows(&roles, roles_record)
        }
        "get role members" | "get role members a NULL result" => {
            let members = connector
                .get_group_role_members(&uui, id(FRESH), PROXY_TOKEN)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            hg_rows(&members, role_members_record)
        }
        "add notice without an attachment" | "add notice refused" => {
            Value::String(bool_text(hg_add_notice(connector, false, label).await).to_string())
        }
        "add notice with an attachment" => {
            Value::String(bool_text(hg_add_notice(connector, true, label).await).to_string())
        }
        "verify notice true"
        | "verify notice false"
        | "verify notice an empty reply"
        | "verify notice a reply that is not XML" => {
            let done = connector
                .verify_notice(id(NEW_NOTICE), id(FRESH))
                .await
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            Value::String(bool_text(done).to_string())
        }
        other => panic!("the fixture holds a form this replay does not dispatch: {other}"),
    }
}

/// `AddNotice` as the oracle's three notice cases call it
/// (`HgGroupsCases.cs` 807-816): the same eleven arguments, with the attachment
/// half either absent or the one the `AttachmentType`-into-`attName` defect
/// reads.
async fn hg_add_notice(
    connector: &GroupsServiceHGConnector,
    attachment: bool,
    label: &str,
) -> bool {
    connector
        .add_notice(
            &requesting_agent_uui(),
            id(FRESH),
            id(NEW_NOTICE),
            "Origin Grid",
            "Welcome",
            "first line\nsecond line",
            attachment,
            if attachment { 3 } else { 0 },
            if attachment { "icon.tga" } else { "" },
            if attachment {
                id(ATTACHMENT_ITEM)
            } else {
                Uuid::nil()
            },
            if attachment { ATTACHMENT_OWNER } else { "" },
        )
        .await
        .unwrap_or_else(|error| panic!("{label}: {error}"))
}

async fn hg_record(
    connector: &GroupsServiceHGConnector,
    group_id: Uuid,
    group_name: &str,
    label: &str,
) -> Value {
    let record = connector
        .get_group_record(&requesting_agent_uui(), group_id, group_name, PROXY_TOKEN)
        .await
        .unwrap_or_else(|error| panic!("{label}: {error}"));
    match record {
        None => Value::Null,
        Some(record) => hg_answer(&group_record(&record)),
    }
}

/// A list of records as the fixture records it: an array in the order the reply's
/// rows came, each its own dictionary.
fn hg_rows<T>(items: &[T], render: fn(&T) -> FieldMap) -> Value {
    Value::Array(items.iter().map(|item| hg_answer(&render(item))).collect())
}

/// One record as the dictionary the pin's `GroupsDataUtils` built and the oracle
/// recorded: every key its own text. The four renderers are `ferroan-services`'
/// own, not a second copy of the key lists, so a record this file cannot render
/// is a record the production code cannot write either.
fn hg_answer(record: &FieldMap) -> Value {
    let mut fields = serde_json::Map::new();
    for (key, field) in record {
        fields.insert(key.clone(), Value::String(field_text(field)));
    }
    Value::Object(fields)
}

/// Opens the hypergrid connector and answers the refusal's message, panicking
/// where the pin throws. Every face the test below drives is one the pin
/// refuses in its constructor, so an open is a failure and the message is the
/// answer worth comparing.
async fn hg_open_refusal(config: Config) -> String {
    let origin = Arc::new(RecordingOrigin::new());
    match HgGroupsHttp::open_with_origin(&config, origin).await {
        Ok(http) => {
            http.close().await;
            panic!("the connector opened where the pin throws");
        }
        Err(error) => error.to_string(),
    }
}

/// The connector's ini pass refuses before it can serve: the `HomeURI` chain's
/// empty answer and the two plugin keys' missing or unserved name are the pin's
/// throws at `HGGroupsServiceRobustConnector.cs` 65-66, 74-75 and 83-84, and
/// each carries its own message. None of the three was driven before, the
/// connector's own fixture setting one `[Startup] HomeURI` and both plugin keys
/// to names this build serves, so a chain that stopped at the first section, or
/// a key read with a fallback, would have stayed green.
///
/// Every face is driven through `HgGroupsHttp::open_with_origin` — the real
/// path, and not through `home_uri` or `served_module` themselves — from
/// `hg_config` with the one key changed, so the refusal is that key's and not
/// some other part of the ini. `served_module` reads both keys through
/// `setting`, whose default is the empty string, so an absent key and a key set
/// to nothing are one read; the absent spelling is driven for
/// `OfflineIMService`, the empty one for `UserAccountService`. The last two
/// faces reach `open_user_accounts` with the offline IM pool already open, so
/// they also drive the close that refusal performs on the way out.
#[tokio::test]
async fn the_connector_ini_pass_refuses_before_it_opens_a_pool() {
    let sealed = hg_sealed("ferroan-hg-ini-refusals");
    const PREFIX: &str = "[Groups.RobustHGConnector]: ";

    // `[Startup]` carries a URI and the last section of the chain, `[Groups]`,
    // carries the key set to nothing: an empty value is a value, so it
    // overwrites the URI beside it and the chain answers nothing.
    let mut ini = hg_config(&sealed);
    ini.set("Groups", "HomeURI", "");
    assert_eq!(
        hg_open_refusal(ini).await,
        format!("{PREFIX}please provide the HomeURI [Startup] or in section Groups")
    );

    // Neither `[Startup]`, `[Hypergrid]` nor `[Groups]` carries the key, and no
    // database is named anywhere: the chain answers empty before the ini is
    // read for anything else.
    let ini = config(&sealed.groups_db, &sealed.user_db);
    assert_eq!(
        hg_open_refusal(ini).await,
        format!("{PREFIX}please provide the HomeURI [Startup] or in section Groups")
    );

    // `[Groups] OfflineIMService` absent — the connector stops at the first of
    // the two plugin keys, so nothing behind it is read.
    let mut ini = config(&sealed.groups_db, &sealed.user_db);
    ini.set("Startup", "HomeURI", HOME_URI);
    assert_eq!(
        hg_open_refusal(ini).await,
        format!("{PREFIX}please provide OfflineIMService in section Groups")
    );

    // ...and naming a module this build does not serve, which is the load that
    // fails at `ServerUtils.LoadPlugin<IOfflineIMService>` (76-77).
    let mut ini = hg_config(&sealed);
    ini.set("Groups", "OfflineIMService", "OpenSim.Addons.Groups.dll");
    assert_eq!(
        hg_open_refusal(ini).await,
        format!("{PREFIX}could not load OpenSim.Addons.Groups.dll")
    );

    // `[Groups] UserAccountService` set to nothing (83-84).
    let mut ini = hg_config(&sealed);
    ini.set("Groups", "UserAccountService", "");
    assert_eq!(
        hg_open_refusal(ini).await,
        format!("{PREFIX}please provide UserAccountService in section Groups")
    );

    // ...and naming the offline IM module where the account service belongs,
    // which is a module this build serves for the other key and not for this
    // one, so the load still fails.
    let mut ini = hg_config(&sealed);
    ini.set(
        "Groups",
        "UserAccountService",
        "OpenSim.Addons.OfflineIM.dll",
    );
    assert_eq!(
        hg_open_refusal(ini).await,
        format!("{PREFIX}could not load OpenSim.Addons.OfflineIM.dll")
    );

    sealed.dir.assert_removed();
}

/// `groups.hg-request-bytes` in `docs/LIMITS.md`, as a literal rather than as
/// the constant `ferroan_services::groups` re-exports, for the reason the caps
/// at the top of this file are literals: the product compares its own constant
/// against this one, so the cap moving under either phase turns this test red —
/// up, and phase one's body no longer crosses the bound; down, and phase two's
/// at-cap body starts reporting.
const HG_REQUEST_BODY_BYTES: usize = 1024 * 1024;

/// The refusals the process reported of the request-body bound, `0` when it
/// reported none, read the way the notice bound's probe reads its own: a
/// missing line in `ferroan_diag::metrics()` is the zero it reads as, and a
/// malformed one fails phase one's `+ 1` instead of passing vacuously.
fn hg_request_refusals() -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{}\",action=\"refuse\"}} ",
        ferroan_diag::GROUPS_HG_REQUEST_BYTES
    );
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.parse().ok())
        .unwrap_or(0)
}

/// One `POST /hg-groups` carrying `body`, with the `ConnectInfo<SocketAddr>`
/// extension the way the listener carries it, as the replays above insert it.
/// The path is the literal the fixture's steps carry: this file's imported
/// `PATH` is the change notice's, and the hypergrid module's own is not
/// re-exported.
fn hg_bound_request(body: Vec<u8>, peer: std::net::SocketAddr) -> Request<Body> {
    let mut request = Request::builder()
        .method("POST")
        .uri("/hg-groups")
        .body(Body::from(body))
        .expect("a body");
    request
        .extensions_mut()
        .insert(axum::extract::connect_info::ConnectInfo(peer));
    request
}

/// `groups.hg-request-bytes`, the bound `post_hg_groups` puts on the whole
/// `POST /hg-groups` body before a byte of it is read, and the probe that
/// drives it. The pin reads the body with a `StreamReader` and no cap
/// (connector 116-118), so no recorded step carries a 413 and the fixture
/// cannot cover this: the cap, its refusal and its report are all this port's,
/// and nothing in the suite drove them — a body over the cap was never posted,
/// and removing or raising `REQUEST_BYTES` would have left every test green.
///
/// Phase one posts one byte past the cap: the handler must answer `413` with
/// an empty body — the shape `StatusCode::PAYLOAD_TOO_LARGE` gives, no content
/// type — and the process's `groups.hg-request-bytes` refusal count must move
/// by exactly one, the `ferroan_diag::refuse` call beside it. Phase two posts
/// the cap itself: the pin reads a body that size whole, so the port must read
/// it too and answer on its content — the failure document, since the body
/// holds no `METHOD` — with `200`, a non-empty body and no refusal. A cap
/// lowered under phase two turns it red; a cap raised, or the bound or its
/// report removed, turns phase one red.
///
/// The two phases run in one test and in order because the count is process
/// wide and the tests share the process, as the notice bound's probe does; no
/// other test in this file posts a body near the cap, so no other refusal can
/// land inside this one's count window. The connector opens over the sealed
/// fixture databases but seeds nothing: neither phase reaches a dispatch, so
/// no row is read.
#[tokio::test]
async fn hg_groups_refuses_a_request_body_past_its_bound() {
    let sealed = hg_sealed("ferroan-hg-request-bytes");
    let origin = Arc::new(RecordingOrigin::new());
    let http = HgGroupsHttp::open_with_origin(&hg_config(&sealed), origin)
        .await
        .expect("open the hypergrid groups connector");
    let router = http.clone().into_router();
    let peer = std::net::SocketAddr::from(([127, 0, 0, 1], 8002));

    let before = hg_request_refusals();
    let response = router
        .clone()
        .oneshot(hg_bound_request(
            vec![b'X'; HG_REQUEST_BODY_BYTES + 1],
            peer,
        ))
        .await
        .expect("a response");
    assert_eq!(
        response.status(),
        StatusCode::PAYLOAD_TOO_LARGE,
        "a body one byte past the bound is refused before it is read"
    );
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    assert!(
        bytes.is_empty(),
        "the 413 carries no body, as the port's refusal answers"
    );
    assert_eq!(
        hg_request_refusals(),
        before + 1,
        "groups.hg-request-bytes reported the refusal that stopped the read"
    );

    let before = hg_request_refusals();
    let response = router
        .oneshot(hg_bound_request(vec![b'X'; HG_REQUEST_BODY_BYTES], peer))
        .await
        .expect("a response");
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "the cap itself is read whole and answered on its content"
    );
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    assert!(
        !bytes.is_empty(),
        "the at-cap body is answered with the failure document"
    );
    assert_eq!(
        hg_request_refusals(),
        before,
        "a body within the bound reports no refusal"
    );

    http.close().await;
    sealed.dir.assert_removed();
}
