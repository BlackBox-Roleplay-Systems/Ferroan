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
//! `ServiceCases.cs` 236-238).
//!
//! The tests below the replay cover the paths the capture does not: the trust
//! gate from a caller outside the trust list (every captured call comes from
//! the loopback), the section checks the connector's constructor makes before
//! anything loads, and the route's own body bound.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use axum::body::{Body, Bytes, to_bytes};
use axum::http::{Method, Request, header};
use ferroan_config::Config;
use ferroan_services::ProfilesError;
use ferroan_services::ProfilesHttp;
use ferroan_services::profiles::wire::MAX_RPC_BODY_BYTES;
use serde_json::{Value, json};
use tower::ServiceExt;

/// The committed capture: the 61 pairs `fixtures/profiles/service.json`
/// records from the pin, or — when the task sets it — the fresh capture
/// `cargo xtask profiles service-verify` just recorded from the same pin. A
/// capture that is named and missing is a failure, not a skip: the task reads
/// a zero exit as the replay having run.
fn capture() -> Value {
    let path = match std::env::var("FERROAN_PROFILES_SERVICE_CAPTURE") {
        Ok(path) => PathBuf::from(path),
        Err(_) => {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/profiles/service.json")
        }
    };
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
    assert_eq!(
        value["backend"].as_str(),
        Some("sqlite"),
        "{}",
        path.display()
    );
    value
}

/// The connection strings Ferroan opens, without the keys it refuses: the pin's
/// connector carries `Pooling=False`, and Ferroan's SQLite ADO reader refuses
/// every key it does not know (`crates/ferroan-db/src/connect.rs`).
fn connection(database: &Path) -> String {
    format!("Data Source={};Version=3", database.display())
}

fn config(profiles_db: &Path, accounts_db: &Path) -> Config {
    let mut config = Config::default();
    // The section the oracle's `ServiceCases.Run` builds: enabled, the plugin
    // name, the SQLite provider and connection, and the account service the
    // profiles service loads for the empty-email lookups.
    config.set("UserProfilesService", "Enabled", "true");
    config.set(
        "UserProfilesService",
        "LocalServiceModule",
        "OpenSim.Services.UserProfilesService.dll:UserProfilesService",
    );
    config.set(
        "UserProfilesService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set(
        "UserProfilesService",
        "ConnectionString",
        &connection(profiles_db),
    );
    config.set(
        "UserProfilesService",
        "UserAccountService",
        "OpenSim.Services.UserAccountService.dll:UserAccountService",
    );
    config.set(
        "UserAccountService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set(
        "UserAccountService",
        "ConnectionString",
        &connection(accounts_db),
    );
    config.set("UserAccountService", "Realm", "UserAccounts");
    config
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

/// A fresh service over copies of the committed schema fixtures: migrated and
/// empty, the state the oracle's fresh temp files reach through the plugins'
/// own migrations. The guard drops last, after the caller closes the pools.
async fn fresh(prefix: &str) -> (ferroan_testkit::TempDir, ProfilesHttp) {
    let dir = ferroan_testkit::TempDir::new(prefix);
    let profiles_db = dir.path().join("UserProfiles.db");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/UserProfiles.db"),
        &profiles_db,
    )
    .unwrap();
    let accounts_db = dir.path().join("UserAccount.db");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/UserAccount.db"),
        &accounts_db,
    )
    .unwrap();
    let http = ProfilesHttp::open(&config(&profiles_db, &accounts_db))
        .await
        .unwrap();
    (dir, http)
}

/// One JSON-RPC `POST /` from the content type the pin accepts.
fn rpc_request(body: &str) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri("/")
        .header(header::CONTENT_TYPE, "application/json-rpc")
        .body(Body::from(body.as_bytes().to_vec()))
        .expect("request")
}

/// One call through the real router from one peer: the status, the content
/// type and the body bytes.
async fn call(app: &axum::Router, peer: SocketAddr, body: &str) -> (u16, String, Bytes) {
    let response = app
        .clone()
        .layer(axum::extract::connect_info::MockConnectInfo(peer))
        .oneshot(rpc_request(body))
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
/// names a plugin this build does not serve, which is the name the pin's type
/// check refuses — the open refuses it too.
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
/// The empty registry then answers the method the pin's server answers an
/// unregistered name with: the capture's "unknown method" step records
/// `-32600` "No handler defined for {method}", and the same envelope comes
/// back here.
#[tokio::test]
async fn a_disabled_section_registers_nothing() {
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
    let (status, _content_type, body) = call(
        &http.into_router(),
        peer,
        r#"{"jsonrpc":"2.0","id":"1","method":"picks_update","params":{}}"#,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        std::str::from_utf8(&body).expect("the envelope is text"),
        r#"{"id":"1","jsonrpc":"2.0","error":{"code":-32600,"message":"No handler defined for picks_update"}}"#
    );
}

/// `AuthorizeJsonRpc` (ControlPlaneAccess.cs 119-131) over a caller outside
/// the trust list. The capture's four shard steps witness the refusal for the
/// marker; its callers are all the loopback, so the address arm is witnessed
/// here: the eleven handlers that authorize answer the `-32601` the shard
/// steps record, and one of the seven that do not — `UserProfilesHandlers`
/// registers it without the call — reaches the store and answers the empty
/// array the capture's "avatarpicksrequest other" step records. The loopback
/// control between them is what tells the two wrong implementations apart:
/// one that authorizes nothing fails the first half, one that authorizes
/// every handler fails the second.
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
    accounts_closer.close().await;
    closer.close().await;
    dir.assert_removed();
}

/// The route's own bound: a body past the wire layer's cap stops the read, and
/// the refusal the layer answers for an over-cap body is the 500 with no body
/// and the pin's default content type — the shape the capture's two 500 steps
/// record.
#[tokio::test]
async fn a_body_past_the_cap_is_refused_with_the_500() {
    let (dir, http) = fresh("ferroan-profiles-oversize").await;
    let closer = http.closer().expect("the profiles pool");
    let accounts_closer = http.accounts_closer().expect("the account pool");
    let app = http.into_router();
    let peer = SocketAddr::from(([127, 0, 0, 1], 8080));
    let (status, content_type, body) = call(&app, peer, &"x".repeat(MAX_RPC_BODY_BYTES + 1)).await;
    assert_eq!(status, 500);
    assert_eq!(content_type, "text/html; charset=UTF-8");
    assert!(body.is_empty(), "the 500 carries no body");
    accounts_closer.close().await;
    closer.close().await;
    dir.assert_removed();
}
