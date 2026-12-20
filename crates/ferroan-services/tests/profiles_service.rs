// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Replay the Pin10 `POST /` observations of the profiles service.
//!
//! [tools/profiles-oracle](../../../tools/profiles-oracle/README.md) runs the
//! pin's `UserProfilesConnector`, `UserProfilesService` and the SQLite
//! `UserProfilesData` plugin on a real `BaseHttpServer` and records every step
//! of the 61-call sequence — status, content type and reply bytes — in
//! `fixtures/profiles/service.json`. These tests send the same bodies, in the
//! same order, to Ferroan's `ProfilesHttp` over a copy of the committed schema
//! fixture, and compare. Nothing here is a Ferroan round trip: the expected
//! bytes come from C# at the pin.
//!
//! `cargo xtask profiles service-verify` sets `FERROAN_PROFILES_SERVICE_CAPTURE`
//! to a fresh capture the oracle just recorded, and this file replays that
//! instead: the same 61 steps against the pin as it runs today. The recorded
//! `clock` field of a step is the wall stamp the pin's classifieds write put
//! in that step's reply; the test pins the store's clock to it before the step
//! runs, so the stamped bytes compare exactly rather than by the seconds the
//! two runs took (the oracle records the field for exactly this,
//! `ServiceCases.cs` 252-258).
//!
//! The relaxation is keyed on what the variable names, not on its presence
//! ([`capture_guard`]): the task writes three captures into
//! `.scratch/profiles-oracle/`, each named for the store its oracle run
//! recorded on, and a named capture must record the store its name names. The
//! committed path keeps asserting the SQLite recording, so a fixture swapped
//! for a MySQL or PostgreSQL recording is refused rather than replayed over a
//! store the recording never saw.
//!
//! The capture's `backend` field picks the store the replay runs over (Q34f):
//! SQLite over copies of the committed fixtures, MySQL and PostgreSQL over the
//! one dedicated database the `cargo xtask profiles service-verify mysql|postgres`
//! task recorded on, whose connection string the task carries in
//! `FERROAN_PROFILES_SERVICE_MYSQL` or `FERROAN_PROFILES_SERVICE_POSTGRES`.
//! Every server-backed test shares that database, so each one's `fresh` first
//! empties the six tables the oracle's `Clear` starts a recording from — the
//! state the recording began in — and the task runs the target single-threaded
//! so one test's clear cannot land inside another test's replay. The account
//! service stays the SQLite fixture copy on all three backends: the oracle
//! records against an empty one there too.
//!
//! The tests below the replay cover the paths the capture does not: the trust
//! gate from a caller outside the trust list (every captured call comes from
//! the loopback) across all eighteen registered names, the section checks the
//! connector's constructor makes before anything loads, the cast texts the
//! `cast_errors` array of `fixtures/profiles/scalars.json` records for a
//! `params` that is not a map — the whole `-32604` reply each earns from the
//! pin's server the trust recording carries and this file replays — the
//! account provider this build degrades to the pin's settings-error answer,
//! the route's own body bound, and the five strict-constructor sites'
//! refusals.
//!
//! Four of them read a second recording, `fixtures/profiles/trust.json`, for
//! the observations the 61 steps carry none of: what the pin's server answers
//! with an empty JSON-RPC handler table and with the connector a section that
//! is not enabled builds, what the trust gate sees when the request body
//! carries the two caller keys the dispatch places itself, what the five
//! `new UUID(request["<key>"].AsString())` sites answer when the key they read
//! is absent or is not a UUID, and what the server's catch answers each of the
//! six non-map `params` bodies the hard `(OSDMap)` cast throws for.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use axum::body::{Body, Bytes, to_bytes};
use axum::http::{Method, Request, header};
use ferroan_config::Config;
use ferroan_db::{Backend, Pool};
use ferroan_services::ProfilesError;
use ferroan_services::ProfilesHttp;
use ferroan_services::profiles::wire::MAX_RPC_BODY_BYTES;
use serde_json::{Value, json};
use tower::ServiceExt;

/// The backend a named capture must record, read off the file name the task
/// gave it. `cargo xtask profiles service-verify` and its `mysql`/`postgres`
/// legs write exactly three captures into `.scratch/profiles-oracle/`, each
/// named for the store its oracle run recorded on
/// (`asset_oracle.rs`'s `service-fresh.json`, `service-mysql-fresh.json` and
/// `service-postgres-fresh.json`). A name outside those three is not a fresh
/// recording of this repository's tasks, so the replay refuses it rather than
/// opening the store the recording's own `backend` field happens to name.
fn named_backend(path: &Path) -> Result<&'static str, String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    match name {
        "service-fresh.json" => Ok("sqlite"),
        "service-mysql-fresh.json" => Ok("mysql"),
        "service-postgres-fresh.json" => Ok("postgres"),
        other => Err(format!(
            "{} is not one of the three captures `cargo xtask profiles service-verify` \
             writes (service-fresh.json, service-mysql-fresh.json, \
             service-postgres-fresh.json), so FERROAN_PROFILES_SERVICE_CAPTURE names no \
             fresh recording of this run (got {other:?})",
            path.display()
        )),
    }
}

/// The guard `capture()` applies to the recording it is about to replay, as a
/// decision rather than an assertion so a test can read it case by case
/// ([`the_capture_guard_reads_the_name_and_the_recording`]).
///
/// Without a named capture the committed fixture is the SQLite recording and
/// nothing else. With one, the recording must be the fresh capture the task
/// wrote for the store its file name names: the variable's presence relaxes
/// nothing by itself, so the committed path cannot be talked into accepting a
/// MySQL or PostgreSQL recording — which would otherwise pick the store `fresh`
/// opens from a field of the file the variable replaced.
fn capture_guard(named: Option<&Path>, backend: &str) -> Result<(), String> {
    let Some(path) = named else {
        return if backend == "sqlite" {
            Ok(())
        } else if backend.is_empty() {
            Err("the committed capture names no backend".to_string())
        } else {
            Err(format!(
                "the committed capture records the {backend} store and not sqlite"
            ))
        };
    };
    let expected = named_backend(path)?;
    if backend.is_empty() {
        return Err(format!(
            "{} names no backend, and its name says {expected}",
            path.display()
        ));
    }
    if backend != expected {
        return Err(format!(
            "{} records the {backend} store and its name says {expected}",
            path.display()
        ));
    }
    Ok(())
}

/// The committed capture: the 61 pairs `fixtures/profiles/service.json`
/// records from the pin, or — when the task sets it — the fresh capture
/// `cargo xtask profiles service-verify` just recorded from the same pin. A
/// capture that is named and missing is a failure, not a skip: the task reads
/// a zero exit as the replay having run.
fn capture() -> Value {
    // The variable is read once and turned into a path once, so the file the
    // replay reads and the file the guard judges are the same value.
    let named = std::env::var("FERROAN_PROFILES_SERVICE_CAPTURE")
        .ok()
        .map(PathBuf::from);
    let path = named.clone().unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/profiles/service.json")
    });
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} unreadable: {error}", path.display()));
    let value: Value = serde_json::from_str(&text).unwrap_or_else(|error| {
        panic!("{} does not parse: {error}", path.display());
    });
    assert_eq!(
        value["pin"],
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
        "{} was recorded at another pin",
        path.display()
    );
    let backend = value["backend"].as_str().unwrap_or_default();
    if let Err(error) = capture_guard(named.as_deref(), backend) {
        panic!("{error}");
    }
    value
}

/// The connection strings Ferroan opens, without the keys it refuses: the pin's
/// connector carries `Pooling=False`, and Ferroan's SQLite ADO reader refuses
/// every key it does not know (`crates/ferroan-db/src/connect.rs`).
fn connection(database: &Path) -> String {
    format!("Data Source={};Version=3", database.display())
}

fn config(profiles_db: &Path, accounts_db: &Path) -> Config {
    config_with_accounts(profiles_db, accounts_db, "OpenSim.Data.SQLite.dll")
}

/// The oracle's section with the account provider named: SQLite is the one the
/// capture ran and the one this build opens; a provider it does not name is
/// the degradation `open_accounts` documents, and the connection string beside
/// it is then never read.
fn config_with_accounts(profiles_db: &Path, accounts_db: &Path, account_provider: &str) -> Config {
    store_config(
        "OpenSim.Data.SQLite.dll",
        &connection(profiles_db),
        accounts_db,
        account_provider,
    )
}

/// The section the oracle's `ServiceCases.Run` builds: enabled, the plugin
/// name, the profiles store on the provider and connection the caller names —
/// the SQLite fixture file on the sqlite capture, the task's dedicated database
/// on the server captures (Q34f) — and the account service the profiles service
/// loads for the empty-email lookups over the SQLite fixture copy on all three.
fn store_config(
    profiles_provider: &str,
    profiles_connection: &str,
    accounts_db: &Path,
    account_provider: &str,
) -> Config {
    let mut config = Config::default();
    config.set("UserProfilesService", "Enabled", "true");
    config.set(
        "UserProfilesService",
        "LocalServiceModule",
        "OpenSim.Services.UserProfilesService.dll:UserProfilesService",
    );
    config.set("UserProfilesService", "StorageProvider", profiles_provider);
    config.set(
        "UserProfilesService",
        "ConnectionString",
        profiles_connection,
    );
    config.set(
        "UserProfilesService",
        "UserAccountService",
        "OpenSim.Services.UserAccountService.dll:UserAccountService",
    );
    config.set("UserAccountService", "StorageProvider", account_provider);
    config.set(
        "UserAccountService",
        "ConnectionString",
        &connection(accounts_db),
    );
    config.set("UserAccountService", "Realm", "UserAccounts");
    config
}

/// The caller-state recording `fixtures/profiles/trust.json` holds, or — when
/// the task sets it — the fresh recording `cargo xtask profiles trust-verify`
/// just recorded from the same pin. A recording that is named and missing is a
/// failure, not a skip, as `capture()` above is.
fn trust_capture() -> Value {
    let path = match std::env::var("FERROAN_PROFILES_TRUST_CAPTURE") {
        Ok(path) => PathBuf::from(path),
        Err(_) => {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/profiles/trust.json")
        }
    };
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} unreadable: {error}", path.display()));
    let value: Value = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{} does not parse: {error}", path.display()));
    assert_eq!(
        value["pin"],
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
        "{} was recorded at another pin",
        path.display()
    );
    assert_eq!(
        value["backend"].as_str(),
        Some("sqlite"),
        "{}",
        path.display()
    );
    value
}

/// One recorded step by its label; a recording without it is a failure naming
/// the label, not a skip.
fn recorded_step<'a>(capture: &'a Value, label: &str) -> &'a Value {
    capture["steps"]
        .as_array()
        .expect("steps is an array")
        .iter()
        .find(|step| step["label"].as_str() == Some(label))
        .unwrap_or_else(|| panic!("the recording carries no {label:?} step"))
}

/// The scalar record `fixtures/profiles/scalars.json` holds: the oracle's
/// `scalars` mode output. Unlike the capture it carries no pin or backend
/// field to check — every value in it is a literal in `ScalarCases.cs`, read
/// off the pinned OpenMetaverse package, so the run is deterministic by
/// construction.
fn scalars() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/profiles/scalars.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} unreadable: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{} does not parse: {error}", path.display()))
}

/// The reply bytes as the fixture records them: lowercase hex.
fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        write!(text, "{byte:02x}").expect("writing hex");
    }
    text
}

/// A fresh service over the store the capture's `backend` names: SQLite over a
/// copy of the committed schema fixture, MySQL and PostgreSQL over the one
/// dedicated database the `cargo xtask profiles service-verify mysql|postgres`
/// task recorded on. Every server-backed test shares that database, so this
/// empties the six tables first — the state the oracle's `Clear` starts each
/// recording from, and the state the task's pre-replay clear leaves; a replay
/// that ran over another test's leftover rows would upsert over rows the
/// recording never saw. The task runs the target single-threaded so one test's
/// clear cannot land inside another test's replay. All three start migrated and
/// empty, and the account service stays the SQLite fixture copy. The guard
/// drops last, after the caller closes the pools.
async fn fresh(prefix: &str) -> (ferroan_testkit::TempDir, ProfilesHttp) {
    let dir = ferroan_testkit::TempDir::new(prefix);
    let accounts_db = dir.path().join("UserAccount.db");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/UserAccount.db"),
        &accounts_db,
    )
    .unwrap();
    let config = match capture()["backend"].as_str() {
        Some("sqlite") => {
            let profiles_db = dir.path().join("UserProfiles.db");
            std::fs::copy(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/db/sqlite/UserProfiles.db"),
                &profiles_db,
            )
            .unwrap();
            config(&profiles_db, &accounts_db)
        }
        Some("mysql") => {
            let connection = server_connection("FERROAN_PROFILES_SERVICE_MYSQL");
            clear_server_store("OpenSim.Data.MySQL.dll", &connection).await;
            server_config("OpenSim.Data.MySQL.dll", &connection, &accounts_db)
        }
        Some("postgres") => {
            let connection = server_connection("FERROAN_PROFILES_SERVICE_POSTGRES");
            clear_server_store("OpenSim.Data.PGSQL.dll", &connection).await;
            server_config("OpenSim.Data.PGSQL.dll", &connection, &accounts_db)
        }
        other => panic!("the capture records the unknown backend {other:?}"),
    };
    let http = ProfilesHttp::open(&config).await.unwrap();
    (dir, http)
}

/// The server-backed replay's config: the profiles store on the provider the
/// caller names, over the connection the task's dedicated database carries in
/// the named variable, and the account service on the SQLite fixture copy.
fn server_config(provider: &str, connection: &str, accounts_db: &Path) -> Config {
    store_config(provider, connection, accounts_db, "OpenSim.Data.SQLite.dll")
}

/// The task's dedicated-database connection string, from the variable the
/// server verify task carries it in.
fn server_connection(connection_var: &str) -> String {
    std::env::var(connection_var).unwrap_or_else(|error| {
        panic!(
            "{connection_var} is unset: the server-backed replay runs over the \
             task's dedicated database ({error})"
        )
    })
}

/// The six tables the oracle's `Clear` empties before every recording
/// (`ServiceCases.cs`), emptied here before every server-backed replay: the
/// recording's steps encode transitions from that empty state, and on the
/// server backends the tests share one database, so a later test would
/// otherwise replay over the rows an earlier one wrote — a MySQL picks upsert
/// over an existing row drops the five columns the recording's insert set
/// (`docs/found/Q34.md`), which is how the 61-step replay first failed when
/// the untrusted-caller test ran before it.
const CLEARED_TABLES: [&str; 6] = [
    "classifieds",
    "userpicks",
    "usernotes",
    "userprofile",
    "userdata",
    "usersettings",
];

/// Empty the six tables over the task's dedicated database, then close the
/// pool again: the replay's own `ProfilesHttp` opens its own.
async fn clear_server_store(provider: &str, connection: &str) {
    let backend = match provider {
        "OpenSim.Data.MySQL.dll" => Backend::Mysql,
        "OpenSim.Data.PGSQL.dll" => Backend::Postgres,
        other => panic!("clear_server_store has no backend for {other:?}"),
    };
    let pool = Pool::connect(backend, connection)
        .await
        .unwrap_or_else(|error| {
            panic!("the {backend:?} replay cannot reach its database: {error}")
        });
    if let Some(raw) = pool.mysql() {
        for table in CLEARED_TABLES {
            sqlx::query(&format!("DELETE FROM {table}"))
                .execute(raw)
                .await
                .unwrap_or_else(|error| {
                    panic!("the {backend:?} replay cannot clear {table}: {error}")
                });
        }
    } else {
        let raw = pool.postgres().expect("a server pool");
        for table in CLEARED_TABLES {
            sqlx::query(&format!("DELETE FROM {table}"))
                .execute(raw)
                .await
                .unwrap_or_else(|error| {
                    panic!("the {backend:?} replay cannot clear {table}: {error}")
                });
        }
    }
    pool.close().await;
}

/// One call through the real router from one peer: the status, the content
/// type and the body bytes.
async fn call(app: &axum::Router, peer: SocketAddr, body: &str) -> (u16, String, Bytes) {
    call_shard(app, peer, body, false).await
}

/// The same call with or without the shard header the pin reads
/// (`BaseHttpServer.cs` 1460 tests the header's presence and nothing else).
async fn call_shard(
    app: &axum::Router,
    peer: SocketAddr,
    body: &str,
    shard: bool,
) -> (u16, String, Bytes) {
    call_body(app, peer, Body::from(body.as_bytes().to_vec()), shard).await
}

/// One call through the real router with a body of any shape — the string
/// forms above, and the aborted stream [`aborted_body`] builds, which no
/// `&str` can carry.
async fn call_body(
    app: &axum::Router,
    peer: SocketAddr,
    body: Body,
    shard: bool,
) -> (u16, String, Bytes) {
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri("/")
        .header(header::CONTENT_TYPE, "application/json-rpc");
    if shard {
        builder = builder.header("X-SecondLife-Shard", "fixture");
    }
    let response = app
        .clone()
        .layer(axum::extract::connect_info::MockConnectInfo(peer))
        .oneshot(builder.body(body).expect("request"))
        .await
        .expect("service");
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let body = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("body");
    (status, content_type, body)
}

/// How many times a limit has refused so far, read from this process's own
/// diag readout — the same line the wire layer's tests read
/// (`wire/tests.rs`'s `refuse_count`).
fn refuse_count(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// The shape an aborted client leaves: a body stream that fails with a
/// transport error before the cap is reached. The route's read answers it the
/// same 500 with no body, and reports no limit hit, because the bound was
/// never crossed.
fn aborted_body() -> Body {
    Body::from_stream(futures_util::stream::once(async {
        Err(std::io::Error::other("the client aborted")) as Result<Bytes, std::io::Error>
    }))
}

#[tokio::test]
async fn the_sixty_one_steps_match_the_pin() {
    let (dir, http) = fresh("ferroan-profiles-service").await;
    let service = http.service().expect("the section is enabled").clone();
    // The closers before the router consumes the service, and the closes at
    // the end (docs/TESTING.md).
    let closer = http.closer().expect("the profiles pool");
    let accounts_closer = http.accounts_closer().expect("the account pool");
    let app = http.into_router();

    let fixture = capture();
    let steps = fixture["steps"].as_array().expect("steps is an array");
    assert_eq!(
        steps.len(),
        61,
        "the capture carries the 61 steps the row names"
    );
    // Every call comes from the loopback the oracle's client uses, and the
    // control-plane access trusts it without a settings entry.
    let peer = SocketAddr::from(([127, 0, 0, 1], 8080));
    let mut checked = 0;
    for step in steps {
        let label = step["label"].as_str().expect("label");
        // The step's recorded stamp, pinned for the step that runs now: a step
        // the capture carries no stamp for reads the local clock, and nothing
        // it answers depends on one.
        match step["clock"].as_i64() {
            Some(clock) => service.store().pin_clock(Some(clock)),
            None => service.store().pin_clock(None),
        }
        let mut builder = Request::builder().method(Method::POST).uri("/").header(
            header::CONTENT_TYPE,
            step["requestType"].as_str().expect("requestType"),
        );
        if step["shard"].as_bool().expect("shard") {
            // The header the oracle sends, whose presence is all the pin reads
            // (BaseHttpServer.cs 1460).
            builder = builder.header("X-SecondLife-Shard", "fixture");
        }
        let request = builder
            .body(Body::from(
                step["body"].as_str().expect("body").as_bytes().to_vec(),
            ))
            .expect("request");
        let response = app
            .clone()
            .layer(axum::extract::connect_info::MockConnectInfo(peer))
            .oneshot(request)
            .await
            .expect("service");
        let context = format!("{label}: ");
        assert_eq!(
            response.status().as_u16(),
            step["status"].as_u64().expect("status") as u16,
            "{context}status"
        );
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_string();
        assert_eq!(
            content_type,
            step["contentType"].as_str().expect("contentType"),
            "{context}content type"
        );
        let body = to_bytes(response.into_body(), 4 * 1024 * 1024)
            .await
            .expect("body");
        assert_eq!(
            hex(&body),
            step["reply"].as_str().expect("reply"),
            "{context}reply"
        );
        checked += 1;
    }
    assert_eq!(checked, steps.len(), "every step of the capture ran");

    accounts_closer.close().await;
    closer.close().await;
    dir.assert_removed();
}

/// `UserProfilesConnector.cs` 67-69: a configuration with no
/// `[UserProfilesService]` section is the pin's exception — the connector
/// never starts, and the open refuses the name.
#[tokio::test]
async fn a_config_without_the_section_is_the_pins_exception() {
    let error = ProfilesHttp::open(&Config::default())
        .await
        .err()
        .expect("the open refuses a config with no section");
    assert_eq!(
        error.to_string(),
        "No section UserProfilesService in config file"
    );
}

/// 81-84 through `ServerUtils.LoadPlugin<IUserProfilesService>`: the section
/// names a plugin this build does not serve. The pin's type check refuses the
/// name and answers null, but the connector stores that null and Robust starts
/// with the eighteen names registered, each answering `-32604` from the
/// handler's null dereference; the open here refuses instead. That is a
/// divergence and not parity, and
/// `D-Q34e-a-module-name-this-build-does-not-serve` records it, the pin's lines
/// and what measuring the per-call answer would take.
#[tokio::test]
async fn a_module_name_that_is_not_served_is_refused() {
    let mut config = Config::default();
    config.set("UserProfilesService", "Enabled", "true");
    config.set(
        "UserProfilesService",
        "LocalServiceModule",
        "OpenSim.Services.InventoryService.dll:InventoryService",
    );
    let error = ProfilesHttp::open(&config)
        .await
        .err()
        .expect("the open refuses a module it does not serve");
    assert!(
        matches!(
            error,
            ProfilesError::Config(
                "only OpenSim.Services.UserProfilesService.dll:UserProfilesService is served"
            )
        ),
        "unexpected error: {error}"
    );
}

/// 71-75: not enabled, and nothing is loaded and nothing registered — and the
/// return comes before the plugin load, so a disabled section is the pin's
/// silent disable even when its module name is one this build would refuse.
///
/// The answer the empty registry gives is the pin's own, measured rather than
/// asserted. The recording posts one body twice to a single loopback
/// `BaseHttpServer`: once before any connector touches it, so its JSON-RPC
/// handler table is empty, and once after the connector these settings build,
/// whose constructor returns at 71-75. Both answers are the same 200 with
/// `-32600` "No handler defined for picks_update", which is the fact the
/// first-pass review's check 7 questioned: `POST /` is the server's route and
/// not the connector's — `BaseHttpServer.cs` 639-667 reaches
/// `HandleJsonRpcRequests` for every request whose path is `/` whatever the
/// handler table holds, and 1479-1483 is the no-handler arm that answers
/// `-32600` — so a disabled section leaves the server answering the envelope an
/// empty table gives, and not the 404 the review predicted. The review's 404 is
/// reachable on the pin only through the other arm of that switch, a content
/// type that is not `application/json-rpc`, which the capture's two typed steps
/// record. Ferroan mounts the same route for a disabled section and answers the
/// recorded bytes here.
#[tokio::test]
async fn a_disabled_section_registers_nothing() {
    let capture = trust_capture();
    let empty = recorded_step(&capture, "empty handler table");
    let disabled = recorded_step(&capture, "disabled section");
    // The pin's two measurements: the connector's disabled state changes nothing
    // the server answers, which is what makes the empty registry the right seat
    // for it.
    assert_eq!(empty["status"], disabled["status"]);
    assert_eq!(
        empty["reply"], disabled["reply"],
        "the pin answers the empty table and the disabled section alike"
    );
    assert_eq!(disabled["status"].as_u64(), Some(200));
    assert_eq!(
        disabled["requestType"].as_str(),
        Some("application/json-rpc"),
        "the step is the JSON-RPC arm of the switch"
    );

    let mut config = Config::default();
    config.set("UserProfilesService", "Enabled", "false");
    config.set(
        "UserProfilesService",
        "LocalServiceModule",
        "OpenSim.Services.InventoryService.dll:InventoryService",
    );
    let http = ProfilesHttp::open(&config).await.unwrap();
    assert!(http.service().is_none(), "a disabled section loads nothing");
    assert!(http.closer().is_none(), "a disabled section opens no pool");
    assert!(http.accounts_closer().is_none());
    let peer = SocketAddr::from(([127, 0, 0, 1], 8080));
    let (status, content_type, body) = call(
        &http.into_router(),
        peer,
        disabled["body"].as_str().expect("body"),
    )
    .await;
    let context = format!("{}: ", disabled["label"].as_str().expect("label"));
    assert_eq!(
        status,
        disabled["status"].as_u64().expect("status") as u16,
        "{context}status"
    );
    assert_eq!(
        content_type,
        disabled["contentType"].as_str().expect("contentType"),
        "{context}content type"
    );
    assert_eq!(
        hex(&body),
        disabled["reply"].as_str().expect("reply"),
        "{context}reply"
    );
}

/// `AuthorizeJsonRpc` (ControlPlaneAccess.cs 119-131) over a caller outside
/// the trust list. The capture's four shard steps witness the refusal for the
/// marker; its callers are all the loopback, so the address arm is witnessed
/// here — in detail for one name on each side, and then across all eighteen
/// registered names. The eleven handlers that authorize answer the `-32601`
/// the shard steps record from the untrusted caller and reach their own
/// handler from the loopback; the seven that do not — `UserProfilesHandlers`
/// registers them without the call — answer both peers alike, and
/// `avatarpicksrequest` answers the empty array the capture's "avatarpicks-
/// request other" step records. The loopback control is what tells the two
/// wrong implementations apart: one that authorizes nothing fails the eleven's
/// exact-bytes check, one that authorizes every handler fails the seven's
/// byte-equality check.
#[tokio::test]
async fn an_untrusted_caller_is_refused_from_the_eleven_and_reaches_the_seven() {
    let (dir, http) = fresh("ferroan-profiles-untrusted").await;
    let closer = http.closer().expect("the profiles pool");
    let accounts_closer = http.accounts_closer().expect("the account pool");
    let app = http.into_router();
    let untrusted = SocketAddr::from(([10, 1, 2, 3], 51234));
    let loopback = SocketAddr::from(([127, 0, 0, 1], 8080));
    // The capture's first `picks_update` body: a call that succeeds when the
    // gate lets it through.
    let write = r#"{"jsonrpc":"2.0","id":"1","method":"picks_update","params":{"PickId":"55555555-5555-4555-8555-555555555555","CreatorId":"11111111-1111-4111-8111-111111111111","TopPick":true,"Name":"Top pick","OriginalName":"orig","Desc":"description","ParcelId":"33333333-3333-4333-8333-333333333333","SnapshotId":"44444444-4444-4444-8444-444444444444","ParcelName":"parcel","SimName":"sim","GlobalPos":"<1,2,3>","Gatekeeper":"","SortOrder":3,"Enabled":true}}"#;
    let (status, _content_type, body) = call(&app, untrusted, write).await;
    assert_eq!(status, 200);
    assert_eq!(
        std::str::from_utf8(&body).expect("text"),
        r#"{"id":"1","jsonrpc":"2.0","error":{"code":-32601,"message":"Method not found"}}"#,
        "an authorizing handler from outside the trust list"
    );
    // The same call from the loopback the trust policy answers without a
    // settings entry passes the same gate.
    let (status, _content_type, body) = call(&app, loopback, write).await;
    assert_eq!(status, 200);
    let reply: Value = serde_json::from_slice(&body).expect("the reply is JSON");
    assert!(
        reply.get("error").is_none(),
        "the loopback call must pass the gate: {reply}"
    );
    assert_eq!(reply["result"]["Name"], json!("Top pick"));
    // One of the seven, from the same untrusted caller: the store is reached,
    // and the empty table answers the empty array.
    let (status, _content_type, body) = call(
        &app,
        untrusted,
        r#"{"jsonrpc":"2.0","id":"1","method":"avatarpicksrequest","params":{"creatorId":"22222222-2222-4222-8222-222222222222"}}"#,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        std::str::from_utf8(&body).expect("text"),
        r#"{"id":"1","jsonrpc":"2.0","result":[]}"#,
        "a handler that does not authorize reaches the store"
    );
    // The boundary for all eighteen, not the two above: every name the
    // connector registers, from both peers. An empty `params` map reaches each
    // handler's own params check, so what the loop tells apart is only the
    // gate in front of it — the eleven answer the gate's refusal from outside
    // and their handler's answer from the loopback, and the seven answer
    // their handler from both.
    let authorizing = [
        "classified_update",
        "classified_delete",
        "picks_update",
        "picks_delete",
        "avatarnotesrequest",
        "avatar_notes_update",
        "avatar_properties_update",
        "avatar_interests_update",
        "user_preferences_request",
        "user_preferences_update",
        "user_data_update",
    ];
    let reaching = [
        "avatarclassifiedsrequest",
        "classifieds_info_query",
        "avatarpicksrequest",
        "pickinforequest",
        "avatar_properties_request",
        "image_assets_request",
        "user_data_request",
    ];
    for name in authorizing {
        let request = format!(r#"{{"jsonrpc":"2.0","id":"1","method":"{name}","params":{{}}}}"#);
        let (status, _content_type, body) = call(&app, untrusted, &request).await;
        assert_eq!(status, 200, "{name}");
        assert_eq!(
            std::str::from_utf8(&body).expect("text"),
            r#"{"id":"1","jsonrpc":"2.0","error":{"code":-32601,"message":"Method not found"}}"#,
            "{name} from outside the trust list"
        );
        let (status, _content_type, body) = call(&app, loopback, &request).await;
        assert_eq!(status, 200, "{name}");
        let reply: Value = serde_json::from_slice(&body).expect("the reply is JSON");
        assert_ne!(
            reply["error"]["code"].as_i64(),
            Some(-32601),
            "{name} from the loopback must reach its handler: {reply}"
        );
    }
    for name in reaching {
        let request = format!(r#"{{"jsonrpc":"2.0","id":"1","method":"{name}","params":{{}}}}"#);
        let (status, _content_type, from_outside) = call(&app, untrusted, &request).await;
        assert_eq!(status, 200, "{name}");
        let reply: Value = serde_json::from_slice(&from_outside).expect("the reply is JSON");
        assert_ne!(
            reply["error"]["code"].as_i64(),
            Some(-32601),
            "{name} does not authorize, so no gate can refuse it: {reply}"
        );
        let (status, _content_type, from_loopback) = call(&app, loopback, &request).await;
        assert_eq!(status, 200, "{name}");
        assert_eq!(
            from_outside, from_loopback,
            "{name} answers both peers alike: no trust gate stands in front"
        );
    }
    accounts_closer.close().await;
    closer.close().await;
    dir.assert_removed();
}

/// The two caller keys the dispatch places are **replaced**, not added to: a
/// body that carries `__opensim_remote_address` or `__opensim_llhttprequest`
/// itself does not get to answer with the value it carried. The first-pass
/// review's check 4 named the gap — every witness before this round built a body
/// omitting both keys, so nothing proved the dispatch's `insert`
/// (`wire/rpc.rs` 316-317, where `BaseHttpServer.cs` 1459-1460 places them)
/// overwrote a client-supplied entry rather than leaving a second one a `get`
/// would answer. An appending ordered map would have let any caller forge the
/// address and pass all eleven gates, so the three bodies below are the ones
/// that tell the two apart.
///
/// The recording measures the replacement at the pin, from the loopback the
/// trust list answers without a settings entry, and each body's two possible
/// answers differ:
///
/// * a body carrying `__opensim_llhttprequest: true` with **no** shard header
///   reaches its handler — the dispatch's `false` (1460) won, where the body's
///   `true` would have answered `-32601` as the capture's four shard steps record;
/// * a body carrying `__opensim_remote_address: "10.1.2.3"` reaches its handler —
///   the dispatch's `127.0.0.1` (1459, `request.RemoteIPEndPoint.Address`) won,
///   where the body's untrusted address would have answered `-32601`;
/// * a body carrying a loopback address **and** `__opensim_llhttprequest: false`,
///   posted with the shard header, is refused — the header's `true` won.
///
/// The untrusted half posts the same three bodies from `10.1.2.3`, the third
/// without its header so the refusal comes from the address arm. The pin cannot
/// be reached from a non-loopback peer by a recording that stays the same on
/// every machine — its trust list answers loopback whatever the settings hold
/// (`ControlPlaneAccess.cs` 139) — so those three answers rest on what the
/// recording measured plus the two lines that produce the value: 1459-1460 read
/// the socket's remote endpoint and the shard header and never the body, and the
/// refusal of an address outside the list is measured by the capture's own shard
/// steps and by the eighteen-name loop above. The sharp case is the third body
/// from outside: it claims `127.0.0.1` in its own params and is refused, because
/// the address the gate reads is the peer's.
#[tokio::test]
async fn a_forged_caller_key_is_replaced_by_the_dispatch() {
    let (dir, http) = fresh("ferroan-profiles-forged").await;
    let closer = http.closer().expect("the profiles pool");
    let accounts_closer = http.accounts_closer().expect("the account pool");
    let app = http.into_router();
    let loopback = SocketAddr::from(([127, 0, 0, 1], 8080));
    let untrusted = SocketAddr::from(([10, 1, 2, 3], 51234));
    let capture = trust_capture();
    for label in [
        "forged shard marker, no shard header",
        "forged untrusted address",
        "forged loopback address and false marker",
    ] {
        let step = recorded_step(&capture, label);
        let body = step["body"].as_str().expect("body");
        // The body really does carry the key it is named for, so the comparison
        // below cannot pass on a body the gate never had to judge.
        match label {
            "forged shard marker, no shard header" => {
                assert!(body.contains(r#""__opensim_llhttprequest":true"#), "{body}");
                assert!(!body.contains("__opensim_remote_address"), "{body}");
            }
            "forged untrusted address" => {
                assert!(
                    body.contains(r#""__opensim_remote_address":"10.1.2.3""#),
                    "{body}"
                );
                assert!(!body.contains("__opensim_llhttprequest"), "{body}");
            }
            "forged loopback address and false marker" => {
                assert!(
                    body.contains(r#""__opensim_remote_address":"127.0.0.1""#),
                    "{body}"
                );
                assert!(
                    body.contains(r#""__opensim_llhttprequest":false"#),
                    "{body}"
                );
            }
            other => panic!("the loop names a step this test does not describe: {other}"),
        }
        let (status, content_type, reply) = call_shard(
            &app,
            loopback,
            body,
            step["shard"].as_bool().expect("shard"),
        )
        .await;
        let context = format!("{label}: ");
        assert_eq!(
            status,
            step["status"].as_u64().expect("status") as u16,
            "{context}status"
        );
        assert_eq!(
            content_type,
            step["contentType"].as_str().expect("contentType"),
            "{context}content type"
        );
        assert_eq!(
            hex(&reply),
            step["reply"].as_str().expect("reply"),
            "{context}reply"
        );
        // The same body from outside the trust list: the gate reads the peer's
        // address, which the list does not answer, however the body describes
        // the caller.
        let (status, _content_type, reply) = call_shard(&app, untrusted, body, false).await;
        assert_eq!(status, 200, "{context}status from outside");
        assert_eq!(
            std::str::from_utf8(&reply).expect("text"),
            r#"{"id":"1","jsonrpc":"2.0","error":{"code":-32601,"message":"Method not found"}}"#,
            "{context}a body's own caller keys do not answer from outside the trust list"
        );
    }
    accounts_closer.close().await;
    closer.close().await;
    dir.assert_removed();
}

/// The five strict-constructor sites' refusals, recorded at the pin: each site
/// reads its key with `new UUID(request["<key>"].AsString())`
/// (`UserProfilesHandlers.cs` 88, 145, 199, 277 and 499 at Pin10), an absent
/// member reads as the empty string `AsString` gives and the constructor
/// refuses it with its own `Invalid UUID` message — the `uuid_text` array's
/// `""` and `"not-a-uuid"` rows of `fixtures/profiles/scalars.json` record
/// that verdict — and the server's catch (`BaseHttpServer.cs` 1471-1477) wraps
/// the throw in the `-32604` envelope. The trust recording carries the whole
/// envelope the pin answers, and the replay below compares it byte for byte,
/// so a handler wired with the `TryGetValue` form (an absent key would reach
/// the store instead of being refused), one refusing with another code or
/// text, and the `-32600` the params check answers all fail here. What the key
/// each site reads is, and what a valid key answers, are the capture's own:
/// its steps drive all five with their key present and are replayed byte for
/// byte by the test above, which is what tells a wrong key apart from this
/// one — a site reading another key answers `-32604` on a body the recording
/// carries a success for.
#[tokio::test]
async fn a_strict_uuid_site_answers_the_recorded_refusal() {
    let (dir, http) = fresh("ferroan-profiles-strict-uuid").await;
    let closer = http.closer().expect("the profiles pool");
    let accounts_closer = http.accounts_closer().expect("the account pool");
    let app = http.into_router();
    let peer = SocketAddr::from(([127, 0, 0, 1], 8080));
    let capture = trust_capture();
    let mut driven = 0;
    for (label, key, absent) in [
        (
            "strict uuid avatarclassifiedsrequest creatorId missing",
            "creatorId",
            true,
        ),
        (
            "strict uuid classified_delete classifiedId missing",
            "classifiedId",
            true,
        ),
        (
            "strict uuid avatarpicksrequest creatorId missing",
            "creatorId",
            true,
        ),
        ("strict uuid picks_delete pickId missing", "pickId", true),
        (
            "strict uuid image_assets_request avatarId missing",
            "avatarId",
            true,
        ),
        (
            "strict uuid avatarclassifiedsrequest creatorId not a uuid",
            "creatorId",
            false,
        ),
    ] {
        let step = recorded_step(&capture, label);
        let body = step["body"].as_str().expect("body");
        // The body really does carry the shape its label names — an empty
        // params map for the absent cases and the text for the invalid one —
        // so the comparison below cannot pass on a body the site never judged.
        let request: Value = serde_json::from_str(body).expect("the body is JSON");
        let params = request["params"].as_object().expect("params is a map");
        if absent {
            assert!(params.is_empty(), "{label}: the body is not absent: {body}");
        } else {
            assert_eq!(
                params.get(key),
                Some(&json!("not-a-uuid")),
                "{label}: the body does not carry the text: {body}"
            );
        }
        let (status, content_type, reply) = call(&app, peer, body).await;
        let context = format!("{label}: ");
        assert_eq!(
            status,
            step["status"].as_u64().expect("status") as u16,
            "{context}status"
        );
        assert_eq!(
            content_type,
            step["contentType"].as_str().expect("contentType"),
            "{context}content type"
        );
        assert_eq!(
            hex(&reply),
            step["reply"].as_str().expect("reply"),
            "{context}reply"
        );
        driven += 1;
    }
    assert_eq!(driven, 6, "every recorded strict-uuid step was driven");
    accounts_closer.close().await;
    closer.close().await;
    dir.assert_removed();
}

/// The cast form end-to-end: a `params` that is present but not a map reaches
/// the ten `ContainsKey` handlers' hard cast, and the reply is the whole
/// `-32604` envelope the pin's own server answers — `fixtures/profiles/trust.json`
/// records each of the six `cast_errors` bodies (`fixtures/profiles/scalars.json`,
/// the same literals) posted to `classified_delete` through the enabled
/// connector, and this test replays the recorded steps byte for byte: status,
/// content type and reply exact. The wrapper's wording and its composition are
/// therefore the pin's, not a string this test formats from its own reading of
/// `BaseHttpServer.cs` 1471-1477, and each recorded reply is also checked to
/// carry the `InvalidCastException` text the scalars record measured, so the
/// two records cannot drift apart. The UUID form and the accepted map are not
/// bodies; the arm loop in `handlers.rs` drives those two. The TryGetValue
/// form beside it answers the ParseError the capture's step 18 records, so the
/// two params-check forms are witnessed side by side.
#[tokio::test]
async fn a_non_map_params_answers_the_cast_text_the_record_carries() {
    let (dir, http) = fresh("ferroan-profiles-cast").await;
    let closer = http.closer().expect("the profiles pool");
    let accounts_closer = http.accounts_closer().expect("the account pool");
    let app = http.into_router();
    let peer = SocketAddr::from(([127, 0, 0, 1], 8080));
    let scalars = scalars();
    let trust = trust_capture();
    let rows = scalars["cast_errors"]
        .as_array()
        .expect("cast_errors is an array");
    let mut driven = 0;
    for row in rows {
        let label = row["label"].as_str().expect("label");
        // The rows without a literal are the UUID form and the accepted map.
        let Some(literal) = row["params_literal"].as_str() else {
            continue;
        };
        // The trust recording carries this same body — the row's own literal
        // inside the envelope, posted to the pin's real server — and the whole
        // `-32604` reply the pin's server answered it.
        let step = recorded_step(&trust, &format!("cast params {label}"));
        let body = step["body"].as_str().expect("body");
        // The body really does carry the row's literal as its `params`, so the
        // comparison below cannot pass on a body the cast never saw.
        assert!(
            body.contains(&format!(r#""params":{literal}"#)),
            "{label}: the recorded body does not carry the scalars literal: {body}"
        );
        let (status, content_type, reply) = call(&app, peer, body).await;
        let context = format!("{label}: ");
        assert_eq!(
            status,
            step["status"].as_u64().expect("status") as u16,
            "{context}status"
        );
        assert_eq!(
            content_type,
            step["contentType"].as_str().expect("contentType"),
            "{context}content type"
        );
        assert_eq!(
            hex(&reply),
            step["reply"].as_str().expect("reply"),
            "{context}reply"
        );
        // The pin's reply carries the cast text the scalars record measured,
        // so the two records cannot drift apart.
        let text = std::str::from_utf8(&reply).expect("text");
        assert!(
            text.contains(row["message"].as_str().expect("message")),
            "{label}: the recorded reply does not carry the cast text: {text}"
        );
        driven += 1;
    }
    assert_eq!(driven, 6, "every body the record carries was driven");
    // The TryGetValue form: the capture's own step, replayed through the same
    // router, replies byte for byte as recorded.
    let fixture = capture();
    let step = fixture["steps"]
        .as_array()
        .expect("steps is an array")
        .iter()
        .find(|step| step["label"].as_str() == Some("picks_update params array"))
        .expect("the capture carries the step");
    let (status, _content_type, body) =
        call(&app, peer, step["body"].as_str().expect("body")).await;
    assert_eq!(status, 200);
    assert_eq!(
        hex(&body),
        step["reply"].as_str().expect("reply"),
        "the TryGetValue form answers the ParseError the capture records"
    );
    accounts_closer.close().await;
    closer.close().await;
    dir.assert_removed();
}

/// A provider this build does not open degrades the way the pin's null account
/// service degrades (UserProfilesService.cs 162-189): the connector opens, the
/// methods that never touch the account service answer as they always do, and
/// the preference methods answer the settings-error string the pin's type
/// check answers — false with no result, which the handler answers `-32604`.
/// The pin opens working MySQL and PostgreSQL stores here; P1.A1 (#59) owns
/// them and docs/found/Q34e.md records the divergence.
#[tokio::test]
async fn a_mysql_account_provider_degrades_to_the_settings_error() {
    let dir = ferroan_testkit::TempDir::new("ferroan-profiles-mysql");
    let profiles_db = dir.path().join("UserProfiles.db");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/UserProfiles.db"),
        &profiles_db,
    )
    .unwrap();
    // The account file is never created: the provider is not SQLite, so the
    // open stops before it reads a connection string.
    let config = config_with_accounts(
        &profiles_db,
        &dir.path().join("UserAccount.db"),
        "OpenSim.Data.MySQL.dll:MySqlUserAccountData",
    );
    let http = ProfilesHttp::open(&config)
        .await
        .expect("the connector opens");
    assert!(
        http.accounts_closer().is_none(),
        "no account pool is opened"
    );
    let closer = http.closer().expect("the profiles pool");
    let app = http.into_router();
    let peer = SocketAddr::from(([127, 0, 0, 1], 8080));
    let (status, _content_type, body) = call(
        &app,
        peer,
        r#"{"jsonrpc":"2.0","id":"1","method":"avatarpicksrequest","params":{"creatorId":"22222222-2222-4222-8222-222222222222"}}"#,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        std::str::from_utf8(&body).expect("text"),
        r#"{"id":"1","jsonrpc":"2.0","result":[]}"#,
        "a method that never touches the account service still answers"
    );
    let (status, _content_type, body) = call(
        &app,
        peer,
        r#"{"jsonrpc":"2.0","id":"1","method":"user_preferences_update","params":{}}"#,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        std::str::from_utf8(&body).expect("text"),
        r#"{"id":"1","jsonrpc":"2.0","error":{"code":-32604,"message":"UserAccountService settings error in UserProfileService!"}}"#,
        "the preference method answers the pin's settings-error string"
    );
    closer.close().await;
    dir.assert_removed();
}

/// The route's own bound: a body past the wire layer's cap stops the read, and
/// the refusal the layer answers for an over-cap body is the 500 with no body
/// and the pin's default content type — the shape the capture's two 500 steps
/// record. The second half witnesses the read's error split: a body whose
/// stream fails before the cap is reached — the shape an aborted client
/// leaves — gets the same 500 with no body but reports no limit hit, because
/// the bound was never crossed, and the readout stays true to the bound it
/// guards. The two halves share this test so the counter deltas are read in
/// one window, and no other test in this binary posts a body that can trip
/// the bound; under the conflation this fix removed, the aborted stream
/// reported a hit here and this test fails.
#[tokio::test]
async fn a_body_past_the_cap_is_refused_with_the_500() {
    let (dir, http) = fresh("ferroan-profiles-oversize").await;
    let closer = http.closer().expect("the profiles pool");
    let accounts_closer = http.accounts_closer().expect("the account pool");
    let app = http.into_router();
    let peer = SocketAddr::from(([127, 0, 0, 1], 8080));
    let before = refuse_count(ferroan_diag::PROFILES_RPC_BYTES);
    let (status, content_type, body) = call(&app, peer, &"x".repeat(MAX_RPC_BODY_BYTES + 1)).await;
    assert_eq!(status, 500);
    assert_eq!(content_type, "text/html; charset=UTF-8");
    assert!(body.is_empty(), "the 500 carries no body");
    assert_eq!(
        refuse_count(ferroan_diag::PROFILES_RPC_BYTES),
        before + 1,
        "the capped read reports the hit once through ferroan-diag"
    );
    let (status, content_type, body) = call_body(&app, peer, aborted_body(), false).await;
    assert_eq!(status, 500);
    assert_eq!(content_type, "text/html; charset=UTF-8");
    assert!(body.is_empty(), "the 500 carries no body");
    assert_eq!(
        refuse_count(ferroan_diag::PROFILES_RPC_BYTES),
        before + 1,
        "a transport error reports no limit hit: the bound was never crossed"
    );
    accounts_closer.close().await;
    closer.close().await;
    dir.assert_removed();
}

/// The guard's decision, case by case: the committed path takes the SQLite
/// recording and nothing else, and a named capture must record the store its
/// file name names — the three names the task writes and no fourth, the
/// committed fixture's own name included, so pointing the variable at the
/// committed file relaxes nothing.
#[test]
fn the_capture_guard_reads_the_name_and_the_recording() {
    // The committed path: the variable unset, the recording must be SQLite.
    assert!(capture_guard(None, "sqlite").is_ok());
    for backend in ["mysql", "postgres", ""] {
        assert!(
            capture_guard(None, backend).is_err(),
            "the committed path is not relaxed by a {backend:?} recording"
        );
    }
    // The three names the task writes: each with the store it names, and each
    // refusing another store's recording — and no recording at all — under it.
    for (name, backend) in [
        ("service-fresh.json", "sqlite"),
        ("service-mysql-fresh.json", "mysql"),
        ("service-postgres-fresh.json", "postgres"),
    ] {
        let path = Path::new(".scratch/profiles-oracle").join(name);
        assert_eq!(named_backend(&path), Ok(backend), "{name}");
        assert!(
            capture_guard(Some(&path), backend).is_ok(),
            "{name} recording the {backend} store"
        );
        let other = if backend == "sqlite" {
            "mysql"
        } else {
            "sqlite"
        };
        assert!(
            capture_guard(Some(&path), other).is_err(),
            "{name} recording the {other} store"
        );
        assert!(
            capture_guard(Some(&path), "").is_err(),
            "{name} recording no store"
        );
    }
    // A name the task does not write is refused whatever it records.
    for name in [
        "service.json",
        "service-mysql.json",
        "service-postgres.json",
        "trust-fresh.json",
        "service-fresh.json.bak",
    ] {
        let path = Path::new("fixtures/profiles").join(name);
        assert!(named_backend(&path).is_err(), "{name}");
        assert!(
            capture_guard(Some(&path), "sqlite").is_err(),
            "{name} under the sqlite store"
        );
    }
}

/// The child of the witness below: it reads the capture the parent pointed
/// `FERROAN_PROFILES_SERVICE_CAPTURE` at and nothing else, so the guard is
/// witnessed inside `capture()` — the function the replay runs — and not only
/// in the decision table above. The suite's own run reaches it with the
/// variable unset and reads the committed fixture, the recording the replay's
/// own test reads.
#[test]
fn the_child_reads_the_named_capture() {
    let capture = capture();
    let backend = capture["backend"]
        .as_str()
        .expect("the capture names its backend");
    assert!(
        ["sqlite", "mysql", "postgres"].contains(&backend),
        "the capture records the unknown backend {backend:?}"
    );
}

/// Run the child above against one named capture: whether it came back clean,
/// and everything it printed. The child reads one JSON file and asserts, so the
/// wait needs no budget of its own.
fn run_capture_child(exe: &Path, capture: &Path) -> (bool, String) {
    let output = std::process::Command::new(exe)
        .arg("--exact")
        .arg("the_child_reads_the_named_capture")
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env("FERROAN_PROFILES_SERVICE_CAPTURE", capture)
        .output()
        .expect("run the capture child");
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    (output.status.success(), text)
}

/// The guard where it is consumed rather than in the table: a child run of this
/// binary with the variable pointed at the MySQL recording parked under the
/// SQLite leg's file name is refused, and the same child with the committed
/// SQLite recording under that name comes back clean. The control is what tells
/// the refusal apart from a child that fails for any reason, and the refusal is
/// what fails when `capture` stops applying `capture_guard` — the shape the
/// first-pass review named, where the variable's presence alone relaxed the
/// check and a swapped committed fixture was replayed unnoticed.
#[test]
fn the_named_capture_must_record_the_backend_its_name_names() {
    let exe = std::env::current_exe().expect("the test binary path");
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/profiles");

    // The mismatch: the MySQL recording under the name the SQLite leg writes.
    let mismatched = ferroan_testkit::TempDir::new("ferroan-profiles-guard-mismatch");
    std::fs::copy(
        fixtures.join("service-mysql.json"),
        mismatched.path().join("service-fresh.json"),
    )
    .unwrap();
    let (clean, text) = run_capture_child(&exe, &mismatched.path().join("service-fresh.json"));
    assert!(
        !clean,
        "the child replayed a MySQL recording under the SQLite leg's name: {text}"
    );
    assert!(
        text.contains("records the mysql store and its name says sqlite"),
        "the child named the mismatch: {text}"
    );

    // The control: the committed SQLite recording under the same name passes.
    let matched = ferroan_testkit::TempDir::new("ferroan-profiles-guard-match");
    std::fs::copy(
        fixtures.join("service.json"),
        matched.path().join("service-fresh.json"),
    )
    .unwrap();
    let (clean, text) = run_capture_child(&exe, &matched.path().join("service-fresh.json"));
    assert!(clean, "the control child failed: {text}");

    // The committed fixture under its own name is not a fresh recording, so
    // pointing the variable at it is refused rather than accepted.
    let (clean, text) = run_capture_child(&exe, &fixtures.join("service.json"));
    assert!(
        !clean,
        "the child accepted the committed fixture as a fresh recording: {text}"
    );
    assert!(
        text.contains("names no fresh recording of this run"),
        "the child named the refusal: {text}"
    );
    mismatched.assert_removed();
    matched.assert_removed();
}
