// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Replay the pinned `POST /mutelist` observations.
//!
//! [tools/friends-oracle](../../../tools/friends-oracle/README.md) runs the
//! pin's `MuteListService` and `MuteListServerPostHandler` on a real HTTP
//! server over SQLite, MySQL and PostgreSQL, and records every reply, every
//! row and the stamp the handler chose for itself. These tests send the same
//! bodies to Ferroan and compare. The expected bytes and rows come from C#.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

use axum::body::{Body, to_bytes};
use axum::http::{Request, header};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ferroan_config::Config;
use ferroan_db::{Backend, Pool};
use ferroan_services::MuteListHttp;
use ferroan_services::account::Clock;
use serde_json::Value;
use sqlx::Row;
use tower::ServiceExt;
use uuid::Uuid;

/// The stamp a step records stands in for the one C# stored, because the handler
/// reads `Util.UnixTimeSinceEpoch()` itself and the measured second cannot be
/// committed: the oracle checks that the row carries the clock's own second, then
/// records a fixed number in its place. The replay sets its clock to that number
/// before sending the step, so the row and every later snapshot carry it.
struct StepClock(AtomicI32);

impl Clock for StepClock {
    fn unix_time(&self) -> i32 {
        self.0.load(Ordering::Relaxed)
    }
}

/// Ferroan refuses `Pooling` and `Maximum Pool Size`; the C# oracle keeps them.
fn ferroan_connection(ado: &str) -> String {
    ado.split(';')
        .filter(|part| {
            let key = part
                .split_once('=')
                .map(|(name, _)| name)
                .unwrap_or(part)
                .trim()
                .to_ascii_lowercase()
                .replace(' ', "");
            key != "pooling" && key != "maximumpoolsize" && !part.trim().is_empty()
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// `MuteListService` reads its storage the way the pin does: `[DatabaseService]`
/// first, then `[MuteListStore]`.
fn config(provider: &str, connection: &str) -> Config {
    let mut config = Config::default();
    config.set(
        "MuteListService",
        "LocalServiceModule",
        "OpenSim.Services.MuteListService.dll:MuteListService",
    );
    config.set("DatabaseService", "StorageProvider", provider);
    config.set("DatabaseService", "ConnectionString", connection);
    config
}

fn fixture(file: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/mutelist")
        .join(file);
    let value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["pin"], ferroan_http::REFERENCE_TRANQUILLITY_REVISION);
    assert_eq!(value["suite"].as_str(), Some("mutelist"));
    value
}

#[tokio::test]
async fn sqlite_mutelist_http_matches_the_pin() {
    let dir = ferroan_testkit::TempDir::new("ferroan-mutelist");
    let path = dir.path().join("MuteListStore.db");
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/MuteListStore.db");
    std::fs::copy(&source, &path).unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let clock = Arc::new(StepClock(AtomicI32::new(0)));
    let http = MuteListHttp::open_with_clock(
        &config("OpenSim.Data.SQLite.dll", &connection),
        Arc::clone(&clock) as Arc<dyn Clock>,
    )
    .await
    .unwrap();
    let pool = Pool::connect(Backend::Sqlite, &connection).await.unwrap();
    replay(&http, &pool, "sqlite", &fixture("service.json"), &clock).await;
    // The service opened the pool from configuration; close it before the
    // guard removes the folder, and fail on a leftover (docs/TESTING.md).
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

#[tokio::test]
async fn mysql_mutelist_http_matches_the_pin() {
    let Ok(ado) = std::env::var("FERROAN_FRIENDS_ADO_MYSQL") else {
        eprintln!("FERROAN_FRIENDS_ADO_MYSQL unset; MySQL HTTP comparison skipped");
        return;
    };
    let connection = ferroan_connection(&ado);
    let clock = Arc::new(StepClock(AtomicI32::new(0)));
    let http = MuteListHttp::open_with_clock(
        &config("OpenSim.Data.MySQL.dll", &connection),
        Arc::clone(&clock) as Arc<dyn Clock>,
    )
    .await
    .unwrap();
    let pool = Pool::connect(Backend::Mysql, &connection).await.unwrap();
    replay(
        &http,
        &pool,
        "mysql",
        &fixture("service-mysql.json"),
        &clock,
    )
    .await;
    pool.close().await;
    http.closer().close().await;
}

#[tokio::test]
async fn postgres_mutelist_http_matches_the_pin() {
    let Ok(ado) = std::env::var("FERROAN_FRIENDS_ADO_POSTGRES") else {
        eprintln!("FERROAN_FRIENDS_ADO_POSTGRES unset; PostgreSQL HTTP comparison skipped");
        return;
    };
    let connection = ferroan_connection(&ado);
    let clock = Arc::new(StepClock(AtomicI32::new(0)));
    let http = MuteListHttp::open_with_clock(
        &config("OpenSim.Data.PGSQL.dll", &connection),
        Arc::clone(&clock) as Arc<dyn Clock>,
    )
    .await
    .unwrap();
    let pool = Pool::connect(Backend::Postgres, &connection).await.unwrap();
    replay(
        &http,
        &pool,
        "postgres",
        &fixture("service-postgres.json"),
        &clock,
    )
    .await;
    pool.close().await;
    http.closer().close().await;
}

/// The fixture's lowercase hex, back to bytes.
fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("hex"), 16).expect("a hex pair")
        })
        .collect()
}

/// The bytes the pin recorded for one step of a fixture. A test that sends the
/// same request asserts these exact bytes rather than a substring: every
/// document this route answers, a served reply and the Failure document alike,
/// carries `<ServerResponse>`, so a substring check passes for a Failure and
/// proves nothing about what was served.
fn recorded_reply(file: &str, label: &str) -> Vec<u8> {
    let fixture = fixture(file);
    for step in fixture["steps"].as_array().expect("steps") {
        if step["label"].as_str() == Some(label) {
            return unhex(step["reply"].as_str().expect("reply"));
        }
    }
    panic!("the fixture has no step {label:?}");
}

/// A reply with the lines of its mute list sorted, used on the PostgreSQL path
/// alone: SQLite and MySQL are compared byte for byte, because SQLite reads in
/// rowid order and MySQL in primary-key order and the seed steps fix both.
/// `MuteListRequest` appends one line per row in the order `Get` returned them,
/// and none of the three mute-list queries has an `ORDER BY`; PostgreSQL reads its
/// heap, where a row lands depends on the space the runs before it left, so on that
/// one backend the line order is not part of what the pin promises.
///
/// Sorting the lines gives up that order and nothing else. Each line is still
/// compared exactly, the `result` element and the rest of the document stay as they
/// are, and the table snapshot after every recorded step is read with an `ORDER BY`.
/// The sort is not inert where it runs: the recorded MySQL and PostgreSQL lists
/// reach two lines, while SQLite's `PRIMARY KEY(AgentID)` leaves its widest at one.
fn canonical(reply: &[u8]) -> String {
    let whole = String::from_utf8_lossy(reply).into_owned();
    let open = whole.find("<result>");
    let Some(start) = open else { return whole };
    let close = whole[start..].find("</result>");
    let Some(end) = close else { return whole };
    let payload = &whole[start + "<result>".len()..start + end];
    let decoded = STANDARD.decode(payload);
    let Ok(decoded) = decoded else { return whole };
    let mut lines: Vec<String> = String::from_utf8_lossy(&decoded)
        .split('\n')
        .map(str::to_string)
        .collect();
    lines.sort();
    let mut out = whole[..start + "<result>".len()].to_string();
    out.push_str(&lines.join("\n"));
    out.push_str(&whole[start + end..]);
    out
}

/// Every recorded step, in order: the rows the fixture clears, then each POST
/// with its reply and the stamp it used, then the table a step recorded. The
/// last comparison is the rows the whole run leaves behind.
async fn replay(
    http: &MuteListHttp,
    pool: &Pool,
    backend: &str,
    fixture: &Value,
    clock: &StepClock,
) {
    let router = http.clone().into_router();
    for step in fixture["steps"].as_array().expect("steps") {
        let label = step["label"].as_str().expect("label");
        if let Some(unix) = step.get("unix") {
            clock.0.store(
                i32::try_from(unix.as_i64().expect("a recorded stamp")).expect("a unix stamp"),
                Ordering::Relaxed,
            );
        }
        match step["kind"].as_str().expect("kind") {
            "sql" => execute(pool, backend, step["sql"].as_str().expect("sql")).await,
            "post" => {
                let mut request = Request::post("/mutelist")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
                if step["shard"].as_bool().expect("shard") {
                    request = request.header("X-SecondLife-Shard", "fixture");
                }
                let response = router
                    .clone()
                    .oneshot(
                        request
                            .body(Body::from(step["body"].as_str().expect("body").to_owned()))
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(
                    response.status().as_u16() as u64,
                    step["status"].as_u64().expect("status"),
                    "{label}"
                );
                assert_eq!(
                    response.headers()[header::CONTENT_TYPE],
                    step["contentType"].as_str().expect("contentType"),
                    "{label}"
                );
                let body = to_bytes(response.into_body(), ferroan_http::MAX_QUERY_BYTES)
                    .await
                    .unwrap();
                let expected = unhex(step["reply"].as_str().expect("reply"));
                if backend == "postgres" {
                    // PostgreSQL reads its heap, so the line order is the engine's;
                    // the comparison sorts the lines and nothing else.
                    assert_eq!(canonical(&body), canonical(&expected), "{label}");
                } else {
                    // SQLite reads in rowid order and MySQL in primary-key order,
                    // and the seed steps fix both, so on these two the line order is
                    // the pin's and the reply is compared byte for byte.
                    assert_eq!(body, expected, "{label}");
                }
            }
            other => panic!("{label}: unknown step kind {other}"),
        }
        if let Some(table) = step.get("table") {
            assert_eq!(table_rows(pool, backend).await, *table, "{label}");
        }
    }
    assert_eq!(
        table_rows(pool, backend).await,
        fixture["rows"],
        "the rows the run leaves behind"
    );
}

async fn execute(pool: &Pool, backend: &str, sql: &str) {
    // A block per arm: the three query-result types share nothing but `sqlx::Error`.
    match backend {
        "sqlite" => {
            sqlx::query(sql)
                .execute(pool.sqlite().expect("a SQLite pool"))
                .await
                .expect("the recorded statement");
        }
        "mysql" => {
            sqlx::query(sql)
                .execute(pool.mysql().expect("a MySQL pool"))
                .await
                .expect("the recorded statement");
        }
        _ => {
            sqlx::query(sql)
                .execute(pool.postgres().expect("a PostgreSQL pool"))
                .await
                .expect("the recorded statement");
        }
    }
}

/// The rows as JSON, every column read by name as the text the oracle reads. A
/// macro rather than a function, because the three pools hand back three row
/// types that share no trait but [`sqlx::Row`]: `String: Type<Database>` holds
/// only for each concrete one, and `columns()` is `&[&str]` on SQLite and MySQL
/// but `&[PgColumn]` on PostgreSQL. The names are the statement's own aliases,
/// in the order the statement selects them.
macro_rules! snapshot {
    ($rows:expr, [$($name:literal),*]) => {{
        let rows = $rows;
        Value::Array(
            rows.iter()
                .map(|row| {
                    let mut object = serde_json::Map::new();
                    $(
                        let text: String = row.try_get($name).expect("a text column");
                        object.insert($name.to_string(), Value::String(text));
                    )*
                    Value::Object(object)
                })
                .collect(),
        )
    }};
}

/// The `MuteList` table as text, read the way the oracle reads it: the same
/// statement, every column cast. A backend whose key is the agent rather than
/// the mute shows one row where the others show two.
async fn table_rows(pool: &Pool, backend: &str) -> Value {
    let sql = match backend {
        "mysql" => {
            "select cast(AgentID as char) as AgentID, cast(MuteID as char) as MuteID, cast(MuteName as char) as MuteName, cast(MuteType as char) as MuteType, cast(MuteFlags as char) as MuteFlags, cast(Stamp as char) as Stamp from MuteList order by AgentID, MuteID, MuteName"
        }
        "postgres" => {
            "select \"AgentID\"::text as \"AgentID\", \"MuteID\"::text as \"MuteID\", \"MuteName\"::text as \"MuteName\", \"MuteType\"::text as \"MuteType\", \"MuteFlags\"::text as \"MuteFlags\", \"Stamp\"::text as \"Stamp\" from MuteList order by \"AgentID\", \"MuteID\", \"MuteName\""
        }
        _ => {
            "select cast(AgentID as text) as AgentID, cast(MuteID as text) as MuteID, cast(MuteName as text) as MuteName, cast(MuteType as text) as MuteType, cast(MuteFlags as text) as MuteFlags, cast(Stamp as text) as Stamp from MuteList order by AgentID, MuteID, MuteName"
        }
    };
    match backend {
        "sqlite" => snapshot!(
            sqlx::query(sql)
                .fetch_all(pool.sqlite().expect("a SQLite pool"))
                .await
                .expect("the snapshot"),
            [
                "AgentID",
                "MuteID",
                "MuteName",
                "MuteType",
                "MuteFlags",
                "Stamp"
            ]
        ),
        "mysql" => snapshot!(
            sqlx::query(sql)
                .fetch_all(pool.mysql().expect("a MySQL pool"))
                .await
                .expect("the snapshot"),
            [
                "AgentID",
                "MuteID",
                "MuteName",
                "MuteType",
                "MuteFlags",
                "Stamp"
            ]
        ),
        _ => snapshot!(
            sqlx::query(sql)
                .fetch_all(pool.postgres().expect("a PostgreSQL pool"))
                .await
                .expect("the snapshot"),
            [
                "AgentID",
                "MuteID",
                "MuteName",
                "MuteType",
                "MuteFlags",
                "Stamp"
            ]
        ),
    }
}

/// `AllowllHTTPRequestIn` in the section, which is where `ServiceAuth.Create`
/// reads it after `[Network]`: the shard header is served instead of refused.
/// The fixture's "shard refused" step covers the other answer, the default.
#[tokio::test]
async fn a_script_header_is_served_when_the_section_allows_it() {
    let dir = ferroan_testkit::TempDir::new("ferroan-mutelist-shard");
    let path = dir.path().join("MuteListStore.db");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/MuteListStore.db"),
        &path,
    )
    .unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let mut cfg = config("OpenSim.Data.SQLite.dll", &connection);
    cfg.set("MuteListService", "AllowllHTTPRequestIn", "true");
    let http = MuteListHttp::open(&cfg).await.unwrap();
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/mutelist")
                .header("X-SecondLife-Shard", "fixture")
                .body(Body::from(
                    "METHOD=get&agentid=11111111-1111-4111-8111-111111111111&mutecrc=0",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    // The pin's reply to this very request, recorded without the shard header
    // against the same empty store: serving the header must produce the served
    // document and not the Failure one, and a substring check cannot tell the
    // two apart because both carry `<ServerResponse>`.
    assert_eq!(
        body,
        recorded_reply("service.json", "get with no mutes"),
        "the allowed shard header is served the pin's reply, not a Failure"
    );
    http.closer().close().await;
    dir.assert_removed();
}

/// `mutelist.rows`: one row past the bound, which needs a table that can hold
/// more than one row per agent. The pin's SQLite `MuteList` keys on `AgentID`
/// alone (TB262), so one agent holds one row there and a replay of the fixture
/// cannot reach the bound; MySQL and PostgreSQL key on (`AgentID`, `MuteID`,
/// `MuteName`) and do. This builds the SQLite table in the shape the other two
/// have — the pin's own columns, without that key — so the read loop is driven
/// past `MAX_ROWS` on a database that needs no container, and raising or removing
/// the bound fails here.
#[tokio::test]
async fn a_mute_list_read_past_the_row_bound_is_refused() {
    let _bound = BOUND_LOCK.lock().await;
    let dir = ferroan_testkit::TempDir::new("ferroan-mutelist-limit");
    let path = dir.path().join("MuteListStore.db");
    // Ferroan does not create a store file, so the test starts from a copy of the
    // committed one and replaces its table with the shape MySQL and PostgreSQL
    // have: the pin's own columns, and no `PRIMARY KEY(AgentID)`.
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/MuteListStore.db"),
        &path,
    )
    .unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let pool = Pool::connect(Backend::Sqlite, &connection).await.unwrap();
    let sqlite = pool.sqlite().expect("a SQLite pool");
    sqlx::query("drop table MuteList")
        .execute(sqlite)
        .await
        .unwrap();
    sqlx::query(
        "create table MuteList (
            AgentID char(36) not null,
            MuteID char(36) not null default '00000000-0000-0000-0000-000000000000',
            MuteName varchar(64) not null default '',
            MuteType int not null default 1,
            MuteFlags int not null default 0,
            Stamp int not null,
            unique (AgentID, MuteID, MuteName)
        )",
    )
    .execute(sqlite)
    .await
    .unwrap();
    let agent = "77777777-7777-4777-8777-777777777777";
    let mut tx = sqlite.begin().await.unwrap();
    for index in 0..4097u32 {
        sqlx::query("insert into MuteList (AgentID, MuteID, Stamp) values (?, ?, 0)")
            .bind(agent)
            .bind(format!("88888888-8888-4888-8888-{index:012x}"))
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    let store = ferroan_services::mutelist::MuteListStore::new(pool);
    let rows_before = limit_hits(ferroan_diag::MUTELIST_ROWS, "refuse");
    let bytes_before = limit_hits(ferroan_diag::MUTELIST_ROW_BYTES, "refuse");
    let error = store
        .get(Uuid::parse_str(agent).unwrap())
        .await
        .unwrap_err();
    assert!(
        matches!(error, ferroan_services::mutelist::StoreError::Limit),
        "{error:?}"
    );
    assert_eq!(
        limit_hits(ferroan_diag::MUTELIST_ROWS, "refuse") - rows_before,
        1,
        "the read reported mutelist.rows once"
    );
    assert_eq!(
        limit_hits(ferroan_diag::MUTELIST_ROW_BYTES, "refuse") - bytes_before,
        0,
        "and not mutelist.row-bytes"
    );
    store.close().await;
    dir.assert_removed();
}

/// `mutelist.row-bytes`: rows wide enough to stay under the row bound and past
/// the byte bound, in the rebuilt table the row-bound test above uses, because
/// the committed SQLite store keys on `AgentID` alone (TB262) and one agent
/// holds one row there. The read counts every character of every column of
/// every row it keeps, and the service turns all of it into reply text before
/// the base64; Ferroan stops at `MAX_ROW_BYTES` (1 MiB in
/// `crates/ferroan-services/src/mutelist/store.rs`). Four rows whose
/// `MuteName` is 300,000 characters are about 1.2 MB of column text and four
/// rows of the 4,096 the read may return, so the byte bound is what fires:
/// removing or raising it fails here, where the row bound alone cannot.
#[tokio::test]
async fn a_mute_list_read_past_the_byte_bound_is_refused() {
    let _bound = BOUND_LOCK.lock().await;
    let dir = ferroan_testkit::TempDir::new("ferroan-mutelist-bytes");
    let path = dir.path().join("MuteListStore.db");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/MuteListStore.db"),
        &path,
    )
    .unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let pool = Pool::connect(Backend::Sqlite, &connection).await.unwrap();
    let sqlite = pool.sqlite().expect("a SQLite pool");
    sqlx::query("drop table MuteList")
        .execute(sqlite)
        .await
        .unwrap();
    sqlx::query(
        "create table MuteList (
            AgentID char(36) not null,
            MuteID char(36) not null default '00000000-0000-0000-0000-000000000000',
            MuteName varchar(64) not null default '',
            MuteType int not null default 1,
            MuteFlags int not null default 0,
            Stamp int not null,
            unique (AgentID, MuteID, MuteName)
        )",
    )
    .execute(sqlite)
    .await
    .unwrap();
    let agent = "99999999-9999-4999-8999-999999999999";
    let mut tx = sqlite.begin().await.unwrap();
    for index in 0..4u32 {
        // SQLite does not enforce the column's declared width, so a row far
        // wider than the pin's `varchar(64)` `MuteName` holds one; the read
        // counts every character of it.
        let mut name = "m".repeat(299_991);
        name.push_str(&format!("{index:09x}"));
        sqlx::query("insert into MuteList (AgentID, MuteID, MuteName, Stamp) values (?, ?, ?, 0)")
            .bind(agent)
            .bind(format!("88888888-8888-4888-8888-{index:012x}"))
            .bind(name)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    let store = ferroan_services::mutelist::MuteListStore::new(pool);
    let rows_before = limit_hits(ferroan_diag::MUTELIST_ROWS, "refuse");
    let bytes_before = limit_hits(ferroan_diag::MUTELIST_ROW_BYTES, "refuse");
    let error = store
        .get(Uuid::parse_str(agent).unwrap())
        .await
        .unwrap_err();
    assert!(
        matches!(error, ferroan_services::mutelist::StoreError::Limit),
        "{error:?}"
    );
    assert_eq!(
        limit_hits(ferroan_diag::MUTELIST_ROW_BYTES, "refuse") - bytes_before,
        1,
        "the read reported mutelist.row-bytes once"
    );
    assert_eq!(
        limit_hits(ferroan_diag::MUTELIST_ROWS, "refuse") - rows_before,
        0,
        "and not mutelist.rows"
    );
    store.close().await;
    dir.assert_removed();
}

/// How many rows one agent holds, read past the store so that a guard which
/// let a row through is seen rather than inferred from what a read answers.
async fn rows_held(pool: &sqlx::sqlite::SqlitePool, agent: Uuid) -> i64 {
    sqlx::query_scalar("select count(*) from MuteList where `AgentID` = ?")
        .bind(agent.to_string())
        .fetch_one(pool)
        .await
        .unwrap()
}

/// `mutelist.rows` on the write side (Q824): the store that would take one
/// agent's list past the row bound is refused before it is made, so the list a
/// later read returns is still the whole of it. Without the guard the row went
/// in, the list read past the bound, and every later request for that agent
/// answered Failure — the agent was muted nobody, and the row that caused it
/// stayed until something deleted it. The table is the row-bound test's, the
/// shape MySQL and PostgreSQL have, because the pin's SQLite `MuteList` keys on
/// `AgentID` alone (TB262) and one agent holds one row there.
///
/// Three stores are made and a read follows, and each answers for a defect the
/// others cannot see. The store that fills the list to the bound must answer
/// Success: a guard that refused every store once the list was full would pass the
/// refusal below and fail here. The store past the bound must answer `Limit` and
/// leave the row count where it was. The store of a row already held must still
/// answer Success at the full bound, which is what the count excludes that row
/// for, and a guard that counted the agent's whole list would fail here. The read
/// after all of it must still answer every row, which is the defect the item
/// names. `mutelist.rows` is read before the first store and after each of the
/// three, so the refusal's readout is this test's own rather than the read-bound
/// test's, and the two stores that go through are witnessed as reporting nothing.
#[tokio::test]
async fn a_mute_list_store_past_the_row_bound_is_refused_and_the_list_still_reads() {
    let _bound = BOUND_LOCK.lock().await;
    let dir = ferroan_testkit::TempDir::new("ferroan-mutelist-write-limit");
    let path = dir.path().join("MuteListStore.db");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/MuteListStore.db"),
        &path,
    )
    .unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let pool = Pool::connect(Backend::Sqlite, &connection).await.unwrap();
    let sqlite = pool.sqlite().expect("a SQLite pool");
    sqlx::query("drop table MuteList")
        .execute(sqlite)
        .await
        .unwrap();
    sqlx::query(
        "create table MuteList (
            AgentID char(36) not null,
            MuteID char(36) not null default '00000000-0000-0000-0000-000000000000',
            MuteName varchar(64) not null default '',
            MuteType int not null default 1,
            MuteFlags int not null default 0,
            Stamp int not null,
            unique (AgentID, MuteID, MuteName)
        )",
    )
    .execute(sqlite)
    .await
    .unwrap();
    let agent = Uuid::parse_str("77777777-7777-4777-8777-777777777777").unwrap();
    // One row short of the bound, so the store that fills it goes through the
    // production path and not through an insert this test made itself.
    const SEED: u32 = 4095;
    let mut tx = sqlite.begin().await.unwrap();
    for index in 0..SEED {
        sqlx::query("insert into MuteList (AgentID, MuteID, Stamp) values (?, ?, 0)")
            .bind(agent.to_string())
            .bind(format!("88888888-8888-4888-8888-{index:012x}"))
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    // A second handle on the same file, so the row count below is read while the
    // store the guard belongs to is alive.
    let counter = sqlite.clone();
    let store = ferroan_services::mutelist::MuteListStore::new(pool);
    let mute = |tail: u32, stamp: i32| ferroan_services::mutelist::MuteData {
        agent_id: agent,
        mute_id: Uuid::parse_str(&format!("88888888-8888-4888-8888-{tail:012x}")).unwrap(),
        mute_name: String::new(),
        mute_type: 1,
        mute_flags: 0,
        stamp,
    };
    let reported = limit_hits(ferroan_diag::MUTELIST_ROWS, "refuse");
    assert_eq!(
        store.get(agent).await.unwrap().len(),
        usize::try_from(SEED).unwrap(),
        "one row short of the bound reads as the whole list"
    );
    assert!(
        store.store(&mute(SEED, 0)).await.unwrap(),
        "the store that fills the list to the bound answers Success"
    );
    assert_eq!(
        limit_hits(ferroan_diag::MUTELIST_ROWS, "refuse") - reported,
        0,
        "the store that fills the list to the bound reports nothing"
    );
    let error = store
        .store(&mute(SEED + 1, 0))
        .await
        .expect_err("a store past the bound is refused before it is made");
    assert!(
        matches!(error, ferroan_services::mutelist::StoreError::Limit),
        "{error:?}"
    );
    assert_eq!(
        limit_hits(ferroan_diag::MUTELIST_ROWS, "refuse") - reported,
        1,
        "the guard reported mutelist.rows once"
    );
    assert_eq!(
        rows_held(&counter, agent).await,
        i64::from(SEED) + 1,
        "the refused store wrote nothing"
    );
    assert!(
        store.store(&mute(0, 7)).await.unwrap(),
        "a store of a row already held updates it however full the list is"
    );
    assert_eq!(
        limit_hits(ferroan_diag::MUTELIST_ROWS, "refuse") - reported,
        1,
        "the update reported nothing"
    );
    assert_eq!(
        rows_held(&counter, agent).await,
        i64::from(SEED) + 1,
        "the update did not add a row"
    );
    assert_eq!(
        store.get(agent).await.unwrap().len(),
        usize::try_from(i64::from(SEED) + 1).unwrap(),
        "the list a later read returns is still the whole of it, and not a Failure"
    );
    store.close().await;
    dir.assert_removed();
}

/// The lock every test here that reaches `mutelist.rows` takes, in either
/// direction: the read past the bound and the write that would take the list
/// past it both report the id, and the byte-bound test asserts a zero delta on
/// it. A delta is that test's own only while nothing else crosses the id inside
/// its window, and libtest runs these tests in parallel threads of one process.
/// Measured, not reasoned: without the lock the read test watched the write
/// test's refusal land inside its own window and read a delta of two.
static BOUND_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// How many times one limit id reported one action through ferroan-diag, the
/// readout `docs/LIMITS.md` promises for every bound.
///
/// The counter is process-wide and every test in this executable shares it, so
/// asking whether an id is present is answered by any other test that crossed the
/// same id first. `mutelist.rows` is crossed twice here — by the read past the
/// bound and by the write that would take the list past it — so each test
/// snapshots the id before what it drives, reads it again after, and asserts the
/// movement. The other test's hit lands before the snapshot, so a reporting call
/// mutated away reddens the test that owns it instead of going green on someone
/// else's run; an id that never reports reads as 0 and fails the test expecting 1.
/// A delta is still only that test's own under [`BOUND_LOCK`], which every test
/// crossing `mutelist.rows` takes, because a hit that lands inside the window
/// counts too.
fn limit_hits(id: &str, action: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// `http.query-bytes`: a request body past the cap is refused before the handler
/// reads a field of it, on SQLite, which needs no container. The pin's handler
/// has no cap and answers Failure for a body it cannot parse, so this bound is
/// Ferroan's own and `docs/LIMITS.md` lists it. The two assertions cover two
/// different defects: with no cap the body is read and the parser refuses it,
/// which answers Failure with 200, and with the cap and no refusal the status is
/// 413 while no limit id reports, which `docs/LIMITS.md` promises for every
/// bound. Raising the cap turns this test red on the status and dropping the
/// refusal call turns it red on the readout; before it, nothing in the workspace
/// posted more than the cap to either route.
#[tokio::test]
async fn a_mute_list_body_past_the_query_limit_is_refused() {
    let dir = ferroan_testkit::TempDir::new("ferroan-mutelist-query-bytes");
    let path = dir.path().join("MuteListStore.db");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/MuteListStore.db"),
        &path,
    )
    .unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let http = MuteListHttp::open(&config("OpenSim.Data.SQLite.dll", &connection))
        .await
        .unwrap();
    let closer = http.closer();
    let body = "x".repeat(ferroan_http::MAX_QUERY_BYTES + 1);
    let before = limit_hits(ferroan_diag::HTTP_QUERY_BYTES, "refuse");
    let response = http
        .into_router()
        .oneshot(Request::post("/mutelist").body(Body::from(body)).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), 413);
    assert_eq!(
        limit_hits(ferroan_diag::HTTP_QUERY_BYTES, "refuse") - before,
        1,
        "http.query-bytes reported the refusal, and the handler did not read the body"
    );
    closer.close().await;
    dir.assert_removed();
}
