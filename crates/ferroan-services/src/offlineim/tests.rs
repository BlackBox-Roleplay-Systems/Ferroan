// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The pinned `POST /offlineim` replies, the stored `Message` text, and the
//! cross-read with the pinned offline IM plugins.
//!
//! `fixtures/offlineim/service.json` is the whole sequence the pinned connector
//! answered on a loopback `BaseHttpServer` over the pinned SQLite `im_offline`
//! store. Every step is replayed here against the Rust router over a copy of
//! `fixtures/db/sqlite/IM_Store.db`: the request, the status, the content type
//! and the reply bytes, and for the steps that watch, the rows the step is scoped
//! to. A store the pin accepted also has to have written exactly the `Message`
//! text the pin wrote, which is compared with `encode` on the same step, so the
//! writer is checked against the C# writer and not against this reader.
//!
//! Seeds are written with the `REPLACE INTO` the pinned generic table handler
//! writes, `TMStamp` included, because the store never writes that column, and
//! their age is relative to the run as the oracle's was. The default-cap step gets
//! a database of its own: it ran against a second connector with no
//! `MaxOfflineIMs` and depends only on its own recipient. MySQL and PostgreSQL are
//! the cross-read below, which is how the other stores in this crate are checked
//! on those two.
//!
//! The fixture cannot reach the configuration, so the tests at the end read it:
//! the connector entry that selects the route, `[Messaging]` over
//! `[DatabaseService]`, the refusals the pin makes, and the shard header.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use ferroan_config::Config;
use ferroan_db::Pool;
use ferroan_http::{Field, FieldMap};
use serde_json::Value;
use sqlx::Row;
use tower::ServiceExt;
use uuid::Uuid;

use super::http::OfflineImHttp;
use super::message::{MESSAGE_BYTE_CAP, StoredMessage, decode, encode};
use super::open::OfflineImError;
use super::service::{AT_CAP, OfflineImService};
use super::store::{
    Column, MAX_GET_BYTES, MAX_ROWS, OfflineImStore, OfflineRow, StoreError, strict_d_cell,
    try_parse_cell,
};

/// The migration resource the pin's three offline IM stores name.
const STORE: &str = "IM_Store";
/// The table the `[Messaging] Realm` key names, which is what the store reads.
const REALM: &str = "im_offline";
/// A reply the reader holds in full. The largest the pin produced is a few
/// hundred bytes; this only has to be past anything a request can ask for.
const BODY_CAP: usize = 4 * 1024 * 1024;

const SENDER: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const RECIPIENT: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
/// The principal the cross-read's expiry leg seeds; no other leg writes it.
const AGED: &str = "5b5b5b5b-5b5b-45b5-85b5-5b5b5b5b5b5b";

static MYSQL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static POSTGRES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// ---------------------------------------------------------------------------
// The captured HTTP sequence
// ---------------------------------------------------------------------------

#[tokio::test]
async fn offlineim_service_matches_the_pin() {
    let doc = fixture();
    assert_eq!(doc["backend"], "sqlite", "the fixture is the SQLite run");
    assert_eq!(doc["realm"], REALM);
    let cap = doc["cap"].as_i64().expect("cap");
    let principals: Vec<String> = doc["principals"]
        .as_array()
        .expect("principals")
        .iter()
        .map(|name| name.as_str().expect("a principal").to_string())
        .collect();
    let (_dir, pool, path) = open_sqlite().await;
    let sqlite = pool.sqlite().expect("sqlite").clone();
    let service = OfflineImService::new(OfflineImStore::new(pool, REALM).expect("store"), cap);
    // The pin's `ServiceAuth` refuses a shard header unless
    // `AllowllHTTPRequestIn` is set, and the fixture was recorded without it.
    let app = OfflineImHttp::new(service, true).into_router();

    let steps = doc["steps"].as_array().expect("steps");
    let mut ran = 0;
    for (index, step) in steps.iter().enumerate() {
        match step["op"].as_str().expect("op") {
            "post" => {
                replay_post(&app, &sqlite, &principals, step, index).await;
                ran += 1;
            }
            "seed" => {
                replay_seed(&sqlite, &principals, step, index).await;
                ran += 1;
            }
            "count" => {
                replay_count(&path, &sqlite, &principals, step, index).await;
                ran += 1;
            }
            "deleteold" => {
                replay_delete_old(&path, &sqlite, &principals, step, index).await;
                ran += 1;
            }
            // Its own test, against a database of its own.
            "default-cap" => {}
            other => panic!("step {index} has op {other}"),
        }
    }
    assert_eq!(ran + 1, steps.len(), "every step but the default cap ran");
}

#[tokio::test]
async fn offlineim_default_cap_is_twenty_five() {
    let doc = fixture();
    let step = doc["steps"]
        .as_array()
        .expect("steps")
        .iter()
        .find(|step| step["op"] == "default-cap")
        .expect("the default cap step");
    let (_dir, pool, path) = open_sqlite().await;
    let max = step["max"].as_i64().expect("max");
    assert_eq!(max, doc["default_cap"].as_i64().expect("default_cap"));
    let app = OfflineImHttp::new(
        OfflineImService::new(OfflineImStore::new(pool, REALM).expect("store"), max),
        true,
    )
    .into_router();

    let principal = step["principal"].as_str().expect("principal");
    let bodies = step["bodies"].as_array().expect("bodies");
    let results = step["results"].as_array().expect("results");
    assert_eq!(bodies.len(), results.len());
    assert_eq!(bodies.len() as i64, max + 1, "one store past the cap");

    let mut stored = 0i64;
    let mut reason = String::new();
    for (index, body) in bodies.iter().enumerate() {
        let response = app
            .clone()
            .oneshot(post("/offlineim", body.as_str().expect("body"), false))
            .await
            .expect("response");
        let text = String::from_utf8(bytes(response).await.to_vec()).expect("utf8");
        if text.contains("<RESULT>True</RESULT>") {
            stored += 1;
        } else {
            reason = reason_of(&text);
        }
        assert_eq!(
            results[index].as_bool(),
            Some(text.contains("<RESULT>True</RESULT>")),
            "store {index} of {principal} at the default cap"
        );
    }
    assert_eq!(stored, step["stored"].as_i64().expect("stored"));
    assert_eq!(reason, step["reason"].as_str().expect("reason"));
    assert_eq!(reason, AT_CAP, "the refusal is the pin's own text");

    let counted = OfflineImStore::new(open_pool(&path).await, REALM)
        .expect("store")
        .count(Uuid::parse_str(principal).expect("principal"))
        .await
        .expect("count");
    assert_eq!(counted, step["count"].as_i64().expect("count"));
}

/// The absent cap key: `[Messaging]` present and `MaxOfflineIMs` not, which is
/// the shape a deployed grid runs and the only path that reaches `DEFAULT_MAX`.
/// The other two config tests miss it - `offlineim_default_cap_is_twenty_five`
/// builds its service from the fixture's own `max` and never reads the config,
/// and `open_reads_messaging_over_database_service` sets the key to 3 - so
/// neither would notice `DEFAULT_MAX` changing. The loop is driven by the
/// capture's `default_cap` and not by a literal, so the port's fallback is
/// compared with the pin's recorded 25: lowering `DEFAULT_MAX` turns the first
/// loop assertion red and raising it turns the last one red.
#[tokio::test]
async fn the_absent_cap_key_falls_back_to_the_recorded_default() {
    let doc = fixture();
    let default = doc["default_cap"].as_i64().expect("default_cap");
    let (_dir, path) = sqlite_copy();
    let base = database_service(&path);
    let http = OfflineImHttp::open(&ini(&format!("{base}[Messaging]\n")))
        .await
        .expect("open");

    let mut wrote = 0i64;
    for index in 0..default {
        let (written, reason) = http
            .service()
            .store_message(&stored(SENDER, RECIPIENT, &format!("d{index}")))
            .await
            .expect("store");
        assert!(written, "store {index} of {default}: {reason}");
        wrote += 1;
    }
    assert_eq!(
        wrote, default,
        "the default cap stored fewer than the pin's"
    );

    let (written, reason) = http
        .service()
        .store_message(&stored(SENDER, RECIPIENT, "one past the default"))
        .await
        .expect("store");
    assert!(!written, "the message past the default cap was stored");
    assert_eq!(reason, AT_CAP, "the refusal is the pin's own text");
    http.closer().close().await;
}

/// The review's FIX, driven through the real router and not only through the
/// replay loop: `HandleGet` answers the NULL document only when the
/// `PrincipalID` key is absent (`OfflineIMServiceRobustConnector.cs`
/// 142-143 at Pin10). A `PrincipalID[]` term parses to a list, so the key is
/// present, the pin reaches `new UUID(request["PrincipalID"].ToString())` at
/// 146, a list's `ToString()` is the type name and not a UUID, the
/// constructor throws into the handler's catch (110-115), and the failure
/// result (186-215) is the answer. The fixture records both outcomes apart —
/// `get without principal` is the NULL document and `get list principal` the
/// failure document — and this test compares the port with those two
/// recordings, checks the two-term list and the `DELETE` form the pin folds
/// into the same failure document, and reads a hyphenated id, so the failure
/// is the list's and not a refusal of the route. The cap is the pin's default
/// and its value is immaterial: no body here stores.
#[tokio::test]
async fn a_get_whose_principal_is_present_and_not_a_text_is_the_failure_document() {
    let doc = fixture();
    let reply_of = |label: &str| -> Vec<u8> {
        let step = doc["steps"]
            .as_array()
            .expect("steps")
            .iter()
            .find(|step| step["label"].as_str() == Some(label))
            .unwrap_or_else(|| panic!("the {label} step"));
        hex(step["reply"].as_str().expect("reply"))
    };
    let failure = reply_of("get list principal");
    let null_document = reply_of("get without principal");
    assert_ne!(
        failure, null_document,
        "the two recordings are the two outcomes"
    );
    assert!(
        String::from_utf8_lossy(&failure).contains("<RESULT>False</RESULT>"),
        "the recorded list reply is the failure document"
    );
    let (_dir, pool, _path) = open_sqlite().await;
    let service = OfflineImService::new(OfflineImStore::new(pool, REALM).expect("store"), 25);
    let app = OfflineImHttp::new(service, true).into_router();
    for body in [
        format!("METHOD=GET&PrincipalID[]={RECIPIENT}"),
        format!("METHOD=GET&PrincipalID[]={RECIPIENT}&PrincipalID[]={SENDER}"),
        format!("METHOD=DELETE&UserID[]={SENDER}"),
    ] {
        let response = app
            .clone()
            .oneshot(post("/offlineim", &body, false))
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK, "{body} status");
        assert_eq!(
            bytes(response).await.as_ref(),
            failure.as_slice(),
            "{body} reply"
        );
    }
    // The absent key is still the NULL document the pin records for it...
    let response = app
        .clone()
        .oneshot(post("/offlineim", "METHOD=GET", false))
        .await
        .expect("response");
    assert_eq!(
        bytes(response).await.as_ref(),
        null_document.as_slice(),
        "the absent key"
    );
    // ...and a hyphenated id still reads, so the failure above is the list's.
    let response = app
        .oneshot(post(
            "/offlineim",
            &format!("METHOD=GET&PrincipalID={RECIPIENT}"),
            false,
        ))
        .await
        .expect("response");
    let text = String::from_utf8_lossy(&bytes(response).await).to_string();
    assert!(
        text.contains("<RESULT type=\"List\" />"),
        "the hyphenated id read: {text}"
    );
}

async fn replay_post(
    app: &Router,
    sqlite: &sqlx::sqlite::SqlitePool,
    principals: &[String],
    step: &Value,
    index: usize,
) {
    let label = step["label"].as_str().expect("label");
    let body = step["body"].as_str().expect("body");
    let response = app
        .clone()
        .oneshot(post(
            step["path"].as_str().expect("path"),
            body,
            step["shard"].as_bool().unwrap_or(false),
        ))
        .await
        .expect("response");
    let status = StatusCode::from_u16(
        u16::try_from(step["status"].as_u64().expect("status")).expect("status a u16"),
    )
    .expect("status");
    assert_eq!(response.status(), status, "{label} status");
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or(""),
        step["contentType"].as_str().expect("contentType"),
        "{label} content type"
    );
    let reply = bytes(response).await;
    assert_eq!(
        reply.as_ref(),
        hex(step["reply"].as_str().expect("reply")).as_slice(),
        "{label} reply"
    );
    let _ = index;

    let Some(rows) = step.get("rows") else { return };
    let scope = step["scope"].as_str().expect("scope");
    let snapshot = snapshot(sqlite, scope, principals).await;
    assert_eq!(&snapshot, rows, "{label} rows");
    if !body.starts_with("METHOD=STORE") || !contains(&reply, "<RESULT>True</RESULT>") {
        return;
    }
    // A store the pin accepted wrote exactly the document the pin wrote.
    let fields = ferroan_http::parse_query_string(body).expect("form");
    let message = StoredMessage::from_fields(&fields).expect("message");
    let written = encode(&message).expect("encode");
    assert!(
        rows.as_array()
            .expect("array")
            .contains(&serde_json::json!({
                "field": "PrincipalID",
                "principal": scope,
                "from": message.from_agent_id.to_string(),
                "message": written,
            })),
        "{label} stored {written}"
    );
}

async fn replay_seed(
    sqlite: &sqlx::sqlite::SqlitePool,
    principals: &[String],
    step: &Value,
    index: usize,
) {
    let label = step["label"].as_str().expect("label");
    let message = step["message"].as_str().expect("message");
    // The pinned generic table handler writes the declared fields and then every
    // entry of the data dictionary, so `TMStamp` is a column here and not a
    // default when the seed names one.
    let aged = step.get("days").and_then(Value::as_i64);
    let sql = if aged.is_some() {
        format!(
            "REPLACE INTO `{REALM}` (`PrincipalID`,`FromID`,`Message`,`TMStamp`) VALUES (?1,?2,?3,?4)"
        )
    } else {
        format!("REPLACE INTO `{REALM}` (`PrincipalID`,`FromID`,`Message`) VALUES (?1,?2,?3)")
    };
    let mut query = sqlx::query(&sql)
        .bind(step["principal"].as_str().expect("principal"))
        .bind(step["from"].as_str().expect("from"))
        .bind(message);
    if let Some(days) = aged {
        query = query.bind(stamp(days));
    }
    query
        .execute(sqlite)
        .await
        .unwrap_or_else(|error| panic!("{label}: {error}"));
    assert_eq!(
        step["stored"].as_bool(),
        Some(true),
        "{label} was stored by the pin"
    );
    let _ = index;
    if let Some(rows) = step.get("rows") {
        let scope = step["scope"].as_str().expect("scope");
        assert_eq!(
            snapshot(sqlite, scope, principals).await,
            *rows,
            "{label} rows"
        );
    }
}

async fn replay_count(
    path: &std::path::Path,
    sqlite: &sqlx::sqlite::SqlitePool,
    principals: &[String],
    step: &Value,
    index: usize,
) {
    let label = step["label"].as_str().expect("label");
    let store = OfflineImStore::new(open_pool(path).await, REALM).expect("store");
    let principal = Uuid::parse_str(step["principal"].as_str().expect("principal")).expect("uuid");
    let counted = store.count(principal).await.expect("count");
    assert_eq!(counted, step["count"].as_i64().expect("count"), "{label}");
    if let Some(rows) = step.get("rows") {
        let scope = step["scope"].as_str().expect("scope");
        assert_eq!(
            snapshot(sqlite, scope, principals).await,
            *rows,
            "{label} rows"
        );
    }
    let _ = index;
}

async fn replay_delete_old(
    path: &std::path::Path,
    sqlite: &sqlx::sqlite::SqlitePool,
    principals: &[String],
    step: &Value,
    index: usize,
) {
    let label = step["label"].as_str().expect("label");
    OfflineImStore::new(open_pool(path).await, REALM)
        .expect("store")
        .delete_old()
        .await
        .expect("delete old");
    let scope = step["scope"].as_str().expect("scope");
    assert_eq!(
        snapshot(sqlite, scope, principals).await,
        step["rows"],
        "{label} rows"
    );
    let _ = index;
}

fn post(path: &str, body: &str, shard: bool) -> Request<Body> {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if shard {
        builder = builder.header("X-SecondLife-Shard", "fixture");
    }
    builder.body(Body::from(body.to_string())).expect("request")
}

async fn bytes(response: axum::response::Response) -> axum::body::Bytes {
    axum::body::to_bytes(response.into_body(), BODY_CAP)
        .await
        .expect("body")
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    String::from_utf8_lossy(haystack).contains(needle)
}

fn reason_of(xml: &str) -> String {
    let Some(at) = xml.find("<REASON>") else {
        return String::new();
    };
    let rest = &xml[at + "<REASON>".len()..];
    let end = rest.find("</REASON>").unwrap_or(rest.len());
    rest[..end].to_string()
}

fn hex(text: &str) -> Vec<u8> {
    let text = text.as_bytes();
    let mut out = Vec::with_capacity(text.len() / 2);
    let mut index = 0;
    while index + 1 < text.len() {
        let high = (text[index] as char).to_digit(16).expect("hex");
        let low = (text[index + 1] as char).to_digit(16).expect("hex");
        out.push((high * 16 + low) as u8);
        index += 2;
    }
    out
}

/// The rows a snapshot holds. The oracle lists a row under a field only when
/// that field's value is one of the principals it reads by, so the same rule is
/// applied here: `*` is every principal in the fixture's list, and anything else
/// is the one principal.
async fn snapshot(sqlite: &sqlx::sqlite::SqlitePool, scope: &str, principals: &[String]) -> Value {
    let sql = format!("SELECT PrincipalID, FromID, Message FROM `{REALM}`");
    let mut entries = Vec::new();
    for row in sqlx::query(&sql).fetch_all(sqlite).await.expect("rows") {
        let principal: String = row.try_get("PrincipalID").expect("principal");
        let from: String = row.try_get("FromID").expect("from");
        let message: String = row.try_get("Message").expect("message");
        for (field, value) in [("PrincipalID", &principal), ("FromID", &from)] {
            let listed = if scope == "*" {
                principals.iter().any(|name| name == value)
            } else {
                value == scope
            };
            if listed {
                entries.push(serde_json::json!({
                    "field": field,
                    "principal": principal,
                    "from": from,
                    "message": message,
                }));
            }
        }
    }
    entries.sort_by(|left, right| order(left).cmp(&order(right)));
    Value::Array(entries)
}

fn order(entry: &Value) -> (&str, &str, &str, &str) {
    (
        entry["field"].as_str().unwrap_or(""),
        entry["principal"].as_str().unwrap_or(""),
        entry["from"].as_str().unwrap_or(""),
        entry["message"].as_str().unwrap_or(""),
    )
}

/// The `TMStamp` the oracle would have written for a row aged `days`, in the
/// format its `yyyy-MM-dd HH:mm:ss` produces.
fn stamp(days: i64) -> String {
    let when = chrono::Utc::now() - chrono::Duration::try_days(days).expect("a day");
    when.format("%Y-%m-%d %H:%M:%S").to_string()
}

fn fixture() -> Value {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/offlineim/service.json");
    let text = std::fs::read_to_string(&path).expect("fixture");
    serde_json::from_str(&text).expect("json")
}

async fn open_sqlite() -> (ferroan_testkit::TempDir, Pool, std::path::PathBuf) {
    let dir = ferroan_testkit::TempDir::new("ferroan-offlineim");
    let path = dir.path().join("IM_Store.db");
    let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite/IM_Store.db");
    std::fs::copy(&source, &path).expect("copy");
    let pool = ferroan_db::open_sqlite_file(&path, &[STORE])
        .await
        .expect("pool");
    (dir, pool, path)
}

/// A second pool on the same file. `Pool` is not `Clone`, and the pin opens one
/// connection per connector, so the count and expiry steps read through their own.
async fn open_pool(path: &std::path::Path) -> Pool {
    ferroan_db::open_sqlite_file(path, &[STORE])
        .await
        .expect("pool")
}

async fn open_url(var: &str, label: &str) -> Option<OfflineImStore> {
    let Ok(url) = std::env::var(var) else {
        eprintln!("{var} is unset; the {label} offline IM store was not run");
        return None;
    };
    let pool = Pool::connect_sqlx_url(&url).await.expect("pool");
    pool.require_stores(&[STORE]).await.expect("stores");
    Some(OfflineImStore::new(pool, REALM).expect("store"))
}

// ---------------------------------------------------------------------------
// The writers and the parsers, against the literals the oracle recorded
// ---------------------------------------------------------------------------

fn form(pairs: &[(&str, &str)]) -> FieldMap {
    let mut fields = FieldMap::new();
    for (key, value) in pairs {
        fields.insert((*key).to_string(), Field::Str((*value).to_string()));
    }
    fields
}

fn text(fields: &FieldMap, key: &str) -> String {
    match fields.get(key) {
        Some(Field::Str(value)) => value.clone(),
        other => panic!("{key} is {other:?}"),
    }
}

#[test]
fn stored_text_follows_the_pinned_writer() {
    // The writer's exact document is not restated here: the replay compares
    // `encode` against the `Message` text every accepted store step recorded,
    // byte for byte. The `store minimal` snapshot is the pin's document for a
    // store that supplied nothing but its recipient — the declaration, both
    // prefix declarations, the nil sender, the zero session, region and from
    // identifiers and every empty element self-closing with the space — and
    // every other recorded document is the same writer over different fields.
    // An all-default literal stood here until the oracle's `xml-default` probe
    // refuted its premise: the serializer omits a null string element outright,
    // so the document `new GridInstantMessage()` writes holds neither
    // `<fromAgentName />` nor `<message />`, and the shape this port's default
    // holds — empty strings, the elements present — is the store path's, which
    // the fixture records. The probe and its verdict are in
    // tools/offlineim-oracle/README.md.

    // A carriage return becomes one line feed and a CRLF pair becomes one; a tab,
    // a non-ASCII character and DEL pass through. `&`, `<` and `>` become
    // entities and a quote does not.
    let message = StoredMessage {
        message: "a\rb\r\nc\td <&> é \"quote\"".to_string(),
        ..Default::default()
    };
    let written = encode(&message).expect("encode");
    assert!(
        written.contains("<message>a\nb\nc\td &lt;&amp;&gt; é \"quote\"</message>"),
        "the escaping and the line ends: {written}"
    );
    assert!(
        !written.contains('\r'),
        "no carriage return survives: {written}"
    );

    // A character XML 1.0 does not allow is refused, and the pin's writer throws
    // on each of these. DEL and U+0080 are allowed and are not refused.
    for refused in [
        '\0', '\u{7}', '\u{8}', '\u{b}', '\u{c}', '\u{1b}', '\u{1f}', '\u{fffe}',
    ] {
        let message = StoredMessage {
            message: format!("a{refused}b"),
            ..Default::default()
        };
        assert!(
            encode(&message).is_err(),
            "U+{:04X} must be refused",
            refused as u32
        );
    }
    for allowed in ['\t', '\n', '\u{7f}', '\u{80}', ' '] {
        let message = StoredMessage {
            message: allowed.to_string(),
            ..Default::default()
        };
        assert!(
            encode(&message).is_ok(),
            "U+{:04X} must be allowed",
            allowed as u32
        );
    }

    // The bucket is base64 in the column, and the position axes carry the
    // serializer's spelling of the special values.
    let message = StoredMessage {
        binary_bucket: vec![0x0a, 0x0b, 0x0c],
        position: (f32::INFINITY, f32::NEG_INFINITY, f32::NAN),
        ..Default::default()
    };
    let written = encode(&message).expect("encode");
    assert!(
        written.contains("<binaryBucket>CgsM</binaryBucket>"),
        "{written}"
    );
    assert!(
        written.contains("<Position><X>INF</X><Y>-INF</Y><Z>NaN</Z></Position>"),
        "{written}"
    );
}

#[test]
fn bucket_and_position_text_follow_the_pin() {
    // `Utils.HexStringToBytes(text, true)` drops every character that is not a hex
    // digit and then reads pairs from the left, so it never fails and an odd or
    // non-hex input loses its tail. `"0x0a0b"` reading as `00 a0` is what
    // separates that from reading pairs of the raw text.
    for (bucket, expected) in [
        ("", ""),
        ("0", ""),
        ("0a", "0A"),
        ("0a0b0c", "0A 0B 0C"),
        ("abc", "AB"),
        ("abcde", "AB CD"),
        ("zz", ""),
        ("0x0a0b", "00 A0"),
        ("ab cd", "AB CD"),
        ("1z2z", "12"),
        (" 0a", "0A"),
        ("ffff", "FF FF"),
    ] {
        let fields = form(&[("BinaryBucket", bucket)]);
        let message = StoredMessage::from_fields(&fields).expect("bucket");
        assert_eq!(
            message
                .binary_bucket
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<Vec<_>>()
                .join(" "),
            expected,
            "HexStringToBytes({bucket:?})"
        );
        // `Utils.BytesToHexString(data, len, null)` is upper case with one space
        // between bytes, which is what the reply carries. The reply's `Position`
        // is `Vector3.ToString()`, which `Vector3.Parse` will not read back, so
        // only the bucket is compared here.
        assert_eq!(
            text(&message.to_fields(), "BinaryBucket"),
            expected,
            "{bucket:?} out"
        );
    }

    // `Vector3.Parse` with `NumberStyles.Float`: a sign, digits, an optional point
    // and an optional exponent, and nothing after the third axis. The word `NaN`
    // is taken; `Infinity`, `inf`, a hex float and a digit separator are refused,
    // and a value past the range becomes an infinity.
    for (position, expected) in [
        ("0,0,0", "<0, 0, 0>"),
        (" 1 , 2 , 3 ", "<1, 2, 3>"),
        (".5,0,0", "<0.5, 0, 0>"),
        ("5.,0,0", "<5, 0, 0>"),
        ("+1,0,0", "<1, 0, 0>"),
        ("1.5,-2.25,3", "<1.5, -2.25, 3>"),
        ("1e8,0,0", "<100000000, 0, 0>"),
        ("1e9,0,0", "<1E+09, 0, 0>"),
        ("1e15,0,0", "<1E+15, 0, 0>"),
        ("1e-4,0,0", "<0.0001, 0, 0>"),
        ("1e-5,0,0", "<1E-05, 0, 0>"),
        ("0.00005,0,0", "<5E-05, 0, 0>"),
        ("1e40,0,0", "<∞, 0, 0>"),
        ("-1e400,0,0", "<-∞, 0, 0>"),
        ("NaN,0,0", "<NaN, 0, 0>"),
        ("nan,0,0", "<NaN, 0, 0>"),
    ] {
        let fields = form(&[("Position", position)]);
        let message = StoredMessage::from_fields(&fields)
            .unwrap_or_else(|error| panic!("Vector3.Parse({position:?}): {error}"));
        assert_eq!(
            text(&message.to_fields(), "Position"),
            expected,
            "Vector3.ToString() of {position:?}"
        );
    }
    for refused in [
        "",
        "1,2",
        "1,2,3,4",
        "1e,0,0",
        "1_0,0,0",
        "0x1p3,0,0",
        "Infinity,0,0",
        "-Infinity,0,0",
        "a,0,0",
        "1,,3",
    ] {
        let fields = form(&[("Position", refused)]);
        assert!(
            StoredMessage::from_fields(&fields).is_err(),
            "Vector3.Parse({refused:?}) must be refused"
        );
    }

    // The other form parsers, each of which the pin lets throw into its failure
    // result.
    for (key, refused) in [
        ("Dialog", "999"),
        ("Dialog", "-1"),
        ("FromGroup", "yes"),
        ("Offline", "x"),
        ("EstateID", "-1"),
        ("Timestamp", "1.5"),
        ("FromAgentID", "not-a-uuid"),
        ("ToAgentID", "not-a-uuid"),
        ("SessionID", "nope"),
        ("RegionID", "nope"),
    ] {
        let fields = form(&[("ToAgentID", RECIPIENT), (key, refused)]);
        assert!(
            StoredMessage::from_fields(&fields).is_err(),
            "{key}={refused:?} must be refused"
        );
    }
    // A `name[]` term parses to a list, and `otmp is string` is false for it, so
    // the field keeps its default rather than failing.
    let mut fields = form(&[("ToAgentID", RECIPIENT)]);
    fields.insert(
        "Dialog".to_string(),
        Field::List(vec!["0".to_string(), "1".to_string()]),
    );
    let message = StoredMessage::from_fields(&fields).expect("a list leaves the field alone");
    assert_eq!(message.dialog, 0);
    assert_eq!(message.to_agent_id.to_string(), RECIPIENT);
}

#[test]
fn decode_refuses_what_the_serializer_refuses() {
    const ROOT: &str = "<GridInstantMessage xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">";

    // A truncated document, which the fixture seeded and the pin answered with
    // its failure result and left the row in place.
    assert!(decode("<GridInstantMessage").is_err());
    assert!(decode(&format!("{ROOT}</GridInstantMessage>")).is_ok());
    // A root that is not the class, and a root in a namespace.
    assert!(decode("<Other/>").is_err());
    assert!(decode("<GridInstantMessage xmlns=\"http://other\"/>").is_err());
    // A child inside a scalar field, which the pinned reader throws on.
    assert!(
        decode(&format!(
            "{ROOT}<message><b/></message></GridInstantMessage>"
        ))
        .is_err()
    );
    // The three special position values, in the serializer's spelling.
    let decoded = decode(&format!(
        "{ROOT}<Position><X>INF</X><Y>-INF</Y><Z>NaN</Z></Position></GridInstantMessage>"
    ))
    .expect("special positions");
    assert_eq!(decoded.position.0, f32::INFINITY);
    assert_eq!(decoded.position.1, f32::NEG_INFINITY);
    assert!(decoded.position.2.is_nan());
    // A bucket is base64 in the column.
    assert_eq!(
        decode(&format!(
            "{ROOT}<binaryBucket>CgsM</binaryBucket></GridInstantMessage>"
        ))
        .expect("bucket")
        .binary_bucket,
        vec![0x0a, 0x0b, 0x0c]
    );
    // A member written twice keeps the first value, and an element with no member
    // is skipped with its whole subtree.
    assert_eq!(
        decode(&format!(
            "{ROOT}<message>first</message><message>second</message><Extra><deep>text</deep></Extra></GridInstantMessage>"
        ))
        .expect("doubled")
        .message,
        "first"
    );
    // Elements in another order read the same, and a member the document omits
    // stays at its default.
    assert_eq!(
        decode(&format!(
            "{ROOT}<message>sparse</message><timestamp>7</timestamp></GridInstantMessage>"
        ))
        .expect("sparse")
        .timestamp,
        7
    );
    // An unclosed document is refused rather than read as far as it goes.
    assert!(decode(&format!("{ROOT}<message>open")).is_err());
    // A row past the cap is refused before any of it is read.
    let mut huge = String::from("<?xml version=\"1.0\"?><GridInstantMessage><message>");
    while huge.len() <= MESSAGE_BYTE_CAP {
        huge.push('x');
    }
    huge.push_str("</message></GridInstantMessage>");
    assert!(decode(&huge).is_err());
}

/// The widest body the HTTP layer admits, in the shape that grows furthest in
/// the column.
///
/// A raw `&` cannot reach a value: `parse_query` splits on `&` before it
/// decodes, so an ampersand arrives as `%26`, three body bytes for five column
/// bytes. A raw `<` or `>` arrives as one body byte and the pinned writer
/// escapes it to four. The column is therefore at most four times the body
/// plus the envelope the writer opens and closes the document with, and the cap
/// has to carry that envelope: a row the service wrote and then refused to read
/// stays in the table until the two-week expiry removes it, and every `GET` for
/// that principal fails while it is there.
#[test]
fn the_largest_admitted_body_stays_under_the_cap() {
    let head = format!("METHOD=STORE&FromAgentID={SENDER}&ToAgentID={RECIPIENT}&Message=");
    let body = format!(
        "{head}{}",
        "<".repeat(ferroan_http::MAX_QUERY_BYTES - head.len())
    );
    assert_eq!(body.len(), ferroan_http::MAX_QUERY_BYTES);

    let fields = ferroan_http::parse_query_string(&body).expect("the body parses");
    let message = StoredMessage::from_fields(&fields).expect("the message parses");
    let text = encode(&message).expect("the writer accepts it");
    assert!(
        text.len() <= MESSAGE_BYTE_CAP,
        "the widest admitted body writes {} bytes, past the {MESSAGE_BYTE_CAP} byte cap",
        text.len()
    );
    // The reader the store bounds reads the same text back.
    assert_eq!(
        decode(&text)
            .expect("the reader reads it back")
            .message
            .len(),
        message.message.len()
    );
}

#[test]
fn reply_fields_are_the_thirteen_the_pin_builds() {
    let mut message = StoredMessage::default();
    message.from_agent_id = Uuid::parse_str(SENDER).expect("uuid");
    message.from_agent_name = "Sender".to_string();
    message.to_agent_id = Uuid::parse_str(RECIPIENT).expect("uuid");
    message.dialog = 32;
    message.from_group = true;
    message.message = "notice".to_string();
    message.im_session_id = message.from_agent_id;
    message.position = (1.25, -2.5, 3.0);
    message.binary_bucket = vec![1, 2, 3];
    message.parent_estate_id = 7;
    message.region_id = message.from_agent_id;
    message.timestamp = 1_700_000_000;

    let fields = message.to_fields();
    let keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "BinaryBucket",
            "Dialog",
            "FromAgentID",
            "FromAgentName",
            "FromGroup",
            "SessionID",
            "Message",
            "Offline",
            "EstateID",
            "Position",
            "RegionID",
            "Timestamp",
            "ToAgentID",
        ],
        "the order OfflineIMDataUtils builds the dictionary in"
    );
    assert_eq!(text(&fields, "BinaryBucket"), "01 02 03");
    assert_eq!(text(&fields, "Position"), "<1.25, -2.5, 3>");
    assert_eq!(text(&fields, "FromGroup"), "True");
    assert_eq!(text(&fields, "Dialog"), "32");

    // The same thirteen keys come back out of a form, except `Position`: the
    // reply carries `Vector3.ToString()`, which `Vector3.Parse` will not read
    // back, and the pin has the same one-way field. A form built the way a region
    // builds it does round-trip.
    let mut parsed = FieldMap::new();
    for (key, value) in &fields {
        let Field::Str(value) = value else {
            panic!("{key} is not a string")
        };
        parsed.insert(key.clone(), Field::Str(value.clone()));
    }
    parsed.insert(
        "Position".to_string(),
        Field::Str("1.25,-2.5,3".to_string()),
    );
    assert_eq!(
        StoredMessage::from_fields(&parsed).expect("message"),
        message
    );
}

// ---------------------------------------------------------------------------
// The cross-read with the pinned plugins
// ---------------------------------------------------------------------------

#[tokio::test]
async fn offlineim_plugins_cross_read() {
    let Ok(oracle) = std::env::var("FERROAN_OFFLINEIM_ORACLE") else {
        eprintln!("FERROAN_OFFLINEIM_ORACLE is unset; the offline IM cross-read was not run");
        return;
    };
    if oracle.is_empty() || std::env::var("FERROAN_OFFLINEIM_CROSS").ok().as_deref() != Some("1") {
        eprintln!("FERROAN_OFFLINEIM_CROSS is unset; the offline IM cross-read was not run");
        return;
    }
    let (_dir, pool, path) = open_sqlite().await;
    let ado = format!("Data Source={};Version=3;Pooling=False;", path.display());
    cross_one(
        &oracle,
        "sqlite",
        &ado,
        OfflineImStore::new(pool, REALM).expect("store"),
        path.to_str().expect("a utf-8 path"),
    )
    .await;

    if let Ok(ado) = std::env::var("FERROAN_OFFLINEIM_ADO_MYSQL") {
        if let Some(store) = open_url("FERROAN_MYSQL_URL", "MySQL").await {
            let url = std::env::var("FERROAN_MYSQL_URL").expect("open_url read it");
            let _guard = MYSQL.lock().await;
            cross_one(&oracle, "mysql", &ado, store, &url).await;
        }
    } else {
        eprintln!("FERROAN_OFFLINEIM_ADO_MYSQL is unset; the MySQL cross-read was not run");
    }
    if let Ok(ado) = std::env::var("FERROAN_OFFLINEIM_ADO_POSTGRES") {
        if let Some(store) = open_url("FERROAN_POSTGRES_URL", "PostgreSQL").await {
            let url = std::env::var("FERROAN_POSTGRES_URL").expect("open_url read it");
            let _guard = POSTGRES.lock().await;
            cross_one(&oracle, "postgres", &ado, store, &url).await;
        }
    } else {
        eprintln!("FERROAN_OFFLINEIM_ADO_POSTGRES is unset; the PostgreSQL cross-read was not run");
    }
}

/// The one write the service does not make: a row whose `TMStamp` the
/// two-week expiry has to reach. The store never writes that column, so the
/// aged row goes in through a pool of its own on the same database — the
/// SQLite file path or the connection URL the store was opened from — with
/// the same `yyyy-MM-dd HH:mm:ss` text the oracle's `Aged` produces, in the
/// UTC the stamp helper uses.
async fn seed_aged_row(
    backend: &str,
    source: &str,
    principal: &str,
    from: &str,
    message: &str,
    days: i64,
) {
    let pool = if backend == "sqlite" {
        open_pool(std::path::Path::new(source)).await
    } else {
        Pool::connect_sqlx_url(source).await.expect("seed pool")
    };
    let when = stamp(days);
    // PostgreSQL's version 3 migration types the identifier columns `uuid`
    // and the stamp `timestamp(6)`, and a bound text refuses both; the casts
    // are the INSERT's, and the first live run of this leg is what found
    // them missing.
    let sql: String = if backend == "postgres" {
        format!(
            r#"INSERT INTO {REALM} ("PrincipalID","FromID","Message","TMStamp") VALUES ($1::uuid,$2::uuid,$3,$4::timestamp)"#
        )
    } else {
        format!(
            "INSERT INTO `{REALM}` (`PrincipalID`,`FromID`,`Message`,`TMStamp`) VALUES (?,?,?,?)"
        )
    };
    // Each backend executes its own query, because sqlx ties the statement
    // type to the concrete pool the way `get` ties its decode.
    if backend == "sqlite" {
        sqlx::query(&sql)
            .bind(principal)
            .bind(from)
            .bind(message)
            .bind(when)
            .execute(pool.sqlite().expect("sqlite pool"))
            .await
            .expect("seed aged row");
    } else if backend == "mysql" {
        sqlx::query(&sql)
            .bind(principal)
            .bind(from)
            .bind(message)
            .bind(when)
            .execute(pool.mysql().expect("mysql pool"))
            .await
            .expect("seed aged row");
    } else {
        sqlx::query(&sql)
            .bind(principal)
            .bind(from)
            .bind(message)
            .bind(when)
            .execute(pool.postgres().expect("postgres pool"))
            .await
            .expect("seed aged row");
    }
}

/// One row-cell variant, seeded through a pool of its own like
/// [`seed_aged_row`]: the spelling goes into `FromID`, the canonical
/// principal of its unused family into `PrincipalID`, and the message is the
/// marker the comparison keys on. The `Err` is the column refusing the
/// spelling — on MySQL, `char(36)` answering `Data too long` for the
/// over-long forms, which no reader ever sees.
async fn seed_row_cell(
    backend: &str,
    source: &str,
    principal: &str,
    from: &str,
) -> Result<(), String> {
    let pool = if backend == "sqlite" {
        open_pool(std::path::Path::new(source)).await
    } else {
        Pool::connect_sqlx_url(source)
            .await
            .map_err(|error| error.to_string())?
    };
    let when = stamp(0);
    // The same casts `seed_aged_row` states: the row-cell leg never runs on
    // PostgreSQL — its identifier columns are `uuid` and the cell cannot hold
    // another spelling — but the helper keeps the branch honest.
    let sql: String = if backend == "postgres" {
        format!(
            r#"INSERT INTO {REALM} ("PrincipalID","FromID","Message","TMStamp") VALUES ($1::uuid,$2::uuid,$3,$4::timestamp)"#
        )
    } else {
        format!(
            "INSERT INTO `{REALM}` (`PrincipalID`,`FromID`,`Message`,`TMStamp`) VALUES (?,?,?,?)"
        )
    };
    // Each backend executes its own query and converts inside its own branch,
    // because sqlx ties the result type to the concrete pool; the error
    // surfaces instead of panicking, and the refused group asserts on it.
    if backend == "sqlite" {
        sqlx::query(&sql)
            .bind(principal)
            .bind(from)
            .bind("row cell")
            .bind(&when)
            .execute(pool.sqlite().expect("sqlite pool"))
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    } else if backend == "mysql" {
        sqlx::query(&sql)
            .bind(principal)
            .bind(from)
            .bind("row cell")
            .bind(&when)
            .execute(pool.mysql().expect("mysql pool"))
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    } else {
        sqlx::query(&sql)
            .bind(principal)
            .bind(from)
            .bind("row cell")
            .bind(&when)
            .execute(pool.postgres().expect("postgres pool"))
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

/// The capture both the live leg and the offline replay read, with its pin
/// asserted against the revision the port compiles to.
///
/// The assertion carries the gap in its message, because a pin move is the one
/// event that can make it fire and the reader at that moment has nowhere else
/// to go: no committed command re-takes this capture, D231 in
/// `docs/DECISIONS.md` records the gap and the condition that supersedes it,
/// and `docs/found/Q425.md` records why the rebuild op is not built here. A
/// mismatch turned into a skip would be weakening a check to make a test pass,
/// and is not the remedy.
fn row_cells_capture() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/offlineim/row-cells.json");
    let capture: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("the row-cells fixture"))
            .expect("row-cells json");
    assert_eq!(
        capture["pin"].as_str().expect("pin"),
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
        "the capture was taken at another revision, and no committed command re-takes it: \
         D231 records the gap and the condition that supersedes it, and docs/found/Q425.md \
         records why the rebuild op is not built here. The 35 verdicts can be re-taken only \
         by hand, from the probe method this fixture's own `how` field names, until one is."
    );
    capture
}

/// The two pinned row-cell readers against their capture: every spelling in
/// `fixtures/offlineim/row-cells.json` is seeded into the backend's own
/// `im_offline` under a principal of its own from the unused
/// `00000000-0000-4000-8000-` family, read through the pinned plugin and
/// through the port, and the two answers must agree — the read uuid strings
/// where both serve the row, the refusal where both refuse it, and the
/// column's own `Data too long` where `char(36)` will not hold the spelling
/// at all. PostgreSQL is not a row-cell backend: its identifier columns are
/// the migration's `uuid` and the cell cannot hold another spelling, so the
/// leg does not run on it.
async fn cross_row_cells(
    oracle: &str,
    backend: &str,
    ado: &str,
    store: &OfflineImStore,
    source: &str,
) {
    let capture = row_cells_capture();
    let entries = if backend == "sqlite" {
        capture["cells"]["sqlite"].as_array().expect("sqlite cells")
    } else {
        capture["cells"]["mysql_stored"]
            .as_array()
            .expect("mysql cells")
    };
    let mut served = 0;
    let mut refused = 0;
    for (index, entry) in entries.iter().enumerate() {
        let cell = entry["cell"].as_str().expect("cell");
        let principal = format!("00000000-0000-4000-8000-{:012x}", index);
        let id = Uuid::parse_str(&principal).expect("family uuid");
        seed_row_cell(backend, source, &principal, cell)
            .await
            .unwrap_or_else(|error| panic!("{backend} seed {cell:?}: {error}"));
        let pin = csharp_get(oracle, backend, ado, &principal);
        let port = store.get(id).await;
        match (entry.get("error"), entry.get("from")) {
            (None, Some(expected)) => {
                let expected = expected.as_str().expect("from");
                let rows =
                    pin.unwrap_or_else(|stderr| panic!("{backend} pin refused {cell:?}: {stderr}"));
                assert_eq!(rows.len(), 1, "{backend} pin rows for {cell:?}");
                assert_eq!(rows[0].0, principal, "{backend} pin principal for {cell:?}");
                assert_eq!(rows[0].1, expected, "{backend} pin from for {cell:?}");
                let ported =
                    port.unwrap_or_else(|error| panic!("{backend} port refused {cell:?}: {error}"));
                assert_eq!(ported.len(), 1, "{backend} port rows for {cell:?}");
                assert_eq!(
                    ported[0].principal_id.to_string(),
                    principal,
                    "{backend} port principal for {cell:?}"
                );
                assert_eq!(
                    ported[0].from_id.to_string(),
                    expected,
                    "{backend} port from for {cell:?}"
                );
                served += 1;
            }
            (Some(error), None) => {
                let stderr = pin.expect_err("the pin served a cell it records as refusing");
                assert!(
                    stderr.contains("FormatException"),
                    "{backend} pin's refusal for {cell:?} was not the connector's: {stderr}"
                );
                let port_error = port.expect_err("the port served a cell the pin refuses");
                assert!(
                    matches!(port_error, StoreError::Row(_)),
                    "{backend} port's refusal for {cell:?} was not a row error: {port_error:?}"
                );
                assert!(
                    error.as_str().expect("error").contains("FormatException"),
                    "{backend} capture's refusal for {cell:?} was not the connector's"
                );
                refused += 1;
            }
            _ => panic!(
                "{backend} capture entry for {cell:?} carries both or neither of error and from"
            ),
        }
        store
            .delete(Column::Principal, id)
            .await
            .expect("delete the variant's row");
    }
    let mut held = 0;
    if backend == "mysql" {
        // The six over-long spellings: the column refuses them before any
        // reader sees them, which is why the capture records them as seeding
        // failures and not as reads.
        for (index, entry) in capture["cells"]["mysql_insert_refused"]
            .as_array()
            .expect("refused cells")
            .iter()
            .enumerate()
        {
            let cell = entry["cell"].as_str().expect("cell");
            assert!(
                cell.len() > 36,
                "{cell:?} is not over-long and `char(36)` would hold it"
            );
            let principal = format!("00000000-0000-4000-8000-{:012x}", 100 + index);
            let error = seed_row_cell(backend, source, &principal, cell)
                .await
                .expect_err("the column must refuse the over-long spelling");
            assert!(
                error.contains("Data too long"),
                "the column's refusal for {cell:?} was not the length one: {error}"
            );
            held += 1;
        }
    }
    eprintln!(
        "{backend} cross-read: row cells {served} served, {refused} refused, {held} held by the column"
    );
}

/// The capture replayed offline: both rule functions against every recorded
/// verdict, without a live server. The cross-read leg replays the same
/// capture against the pinned plugins on the live backends; this is the gate
/// that runs everywhere.
#[test]
fn row_cells_match_the_capture() {
    let capture = row_cells_capture();
    for entry in capture["cells"]["sqlite"].as_array().expect("sqlite cells") {
        let cell = entry["cell"].as_str().expect("cell");
        let expected = Uuid::parse_str(entry["from"].as_str().expect("from")).expect("from uuid");
        assert_eq!(try_parse_cell(cell), expected, "{cell:?}");
    }
    for entry in capture["cells"]["mysql_stored"]
        .as_array()
        .expect("mysql cells")
    {
        let cell = entry["cell"].as_str().expect("cell");
        match entry.get("from") {
            Some(from) => {
                let expected = Uuid::parse_str(from.as_str().expect("from")).expect("from uuid");
                assert_eq!(
                    strict_d_cell(cell, "FromID").expect("the pin read this cell"),
                    expected,
                    "{cell:?}"
                );
            }
            None => {
                let error = strict_d_cell(cell, "FromID").expect_err("the pin refuses this cell");
                assert!(
                    matches!(error, StoreError::Row(_)),
                    "the refusal was not a row error: {error:?}"
                );
            }
        }
    }
    for entry in capture["cells"]["mysql_insert_refused"]
        .as_array()
        .expect("refused cells")
    {
        assert!(
            entry["cell"].as_str().expect("cell").len() > 36,
            "{:?} is not over-long and `char(36)` would hold it",
            entry["cell"]
        );
    }
}

/// One principal's stored texts, sorted, so the two sides compare a set.
async fn stored_messages(store: &OfflineImStore, principal: Uuid) -> Vec<String> {
    let mut messages: Vec<String> = store
        .get(principal)
        .await
        .expect("get")
        .iter()
        .map(|entry| entry.message.clone())
        .collect();
    messages.sort();
    messages
}

async fn cross_one(oracle: &str, backend: &str, ado: &str, store: OfflineImStore, source: &str) {
    wipe(&store).await;

    // Rust writes, the pinned plugin reads.
    let written = row(
        SENDER,
        RECIPIENT,
        "<GridInstantMessage>rust wrote this</GridInstantMessage>",
    );
    assert!(
        store.store(&written).await.expect("rust store"),
        "{backend} stored"
    );
    let read = csharp_rows(oracle, backend, ado, SENDER);
    assert_eq!(read.len(), 1, "{backend} rust write");
    assert_eq!(read[0].1, written.message, "{backend} rust write");
    assert_eq!(read[0].0, SENDER, "{backend} rust write");

    // The pinned plugin writes, Rust reads.
    assert!(
        csharp_store(oracle, backend, ado, RECIPIENT, SENDER, "csharp wrote this"),
        "{backend} csharp store"
    );
    let rows = store
        .get(Uuid::parse_str(RECIPIENT).expect("uuid"))
        .await
        .expect("get");
    let read: BTreeMap<_, _> = rows
        .iter()
        .map(|entry| {
            (
                (entry.principal_id.to_string(), entry.from_id.to_string()),
                entry.message.clone(),
            )
        })
        .collect();
    assert_eq!(
        read.get(&(RECIPIENT.to_string(), SENDER.to_string()))
            .map(String::as_str),
        Some("csharp wrote this"),
        "{backend} csharp write"
    );

    // The count both sides agree on, and the delete that empties it.
    let principal = Uuid::parse_str(SENDER).expect("uuid");
    assert_eq!(
        store.count(principal).await.expect("count"),
        1,
        "{backend} count"
    );
    assert_eq!(
        csharp_count(oracle, backend, ado, SENDER),
        1,
        "{backend} csharp count"
    );
    assert!(
        store
            .delete(Column::Principal, principal)
            .await
            .expect("delete")
    );
    assert_eq!(
        store.count(principal).await.expect("count"),
        0,
        "{backend} delete"
    );
    assert!(
        csharp_rows(oracle, backend, ado, SENDER).is_empty(),
        "{backend} delete"
    );

    // The two-week expiry, on both statements against the same live server:
    // the pinned plugin's `DeleteOld` first, then the port's own, each on an
    // aged row and a fresh one seeded through a pool of its own, and each
    // must take the aged row and leave the fresh one. The two statements no
    // recording had ever run are MySQL's `TMStamp < NOW() - INTERVAL 2 WEEK`
    // and PostgreSQL's `TMStamp < CURRENT_DATE - INTERVAL '2 week'`; the
    // SQLite dialect the fixture's `delete old` step reaches runs here too,
    // through the same leg, so all three are exercised on one backend set.
    let aged = Uuid::parse_str(AGED).expect("uuid");
    // The end-of-leg delete is the leg's last step, so a run that goes red
    // before it leaves this principal's rows behind and the next run seeds on
    // top of them: clear the family before the first seed, and clear it again
    // after the pin phase, whose survivor the re-seeds would otherwise land
    // beside.
    store
        .delete(Column::Principal, aged)
        .await
        .expect("delete aged leftovers");
    seed_aged_row(backend, source, AGED, SENDER, "aged row", 20).await;
    seed_aged_row(backend, source, AGED, SENDER, "recent row", 0).await;
    csharp(oracle, backend, ado, "deleteold", serde_json::json!({}));
    assert_eq!(
        stored_messages(&store, aged).await,
        vec!["recent row".to_string()],
        "{backend} pin delete old"
    );
    // The pin's DeleteOld left the recent row standing, and the port's own
    // delete_old must run against a pair it seeded itself, not against that
    // survivor.
    store
        .delete(Column::Principal, aged)
        .await
        .expect("clear the survivor before re-seeding");
    seed_aged_row(backend, source, AGED, SENDER, "aged row", 20).await;
    seed_aged_row(backend, source, AGED, SENDER, "recent row", 0).await;
    assert_eq!(
        store.delete_old().await.expect("delete old"),
        1,
        "{backend} delete old count"
    );
    assert_eq!(
        stored_messages(&store, aged).await,
        vec!["recent row".to_string()],
        "{backend} rust delete old"
    );
    // The cutoff's value and not only its direction. The pair above sits at 20
    // days and 0, so a ported statement that said one week, or three, would
    // still take the aged row, leave the fresh one and pass on all three
    // backends. A 15-day row and a 13-day row straddle the pin's 14 days on
    // every backend, and the fixture's `delete old` step brackets it the same
    // way on SQLite, where the pin's own `DeleteOld` wrote the snapshot; here
    // both statements are asked against live stores of their own, so the value
    // is compared and not inferred. One survivor per phase keeps the assertion
    // a set of one, and the margin is a whole day on each side, which is what
    // makes the pair safe under PostgreSQL's `CURRENT_DATE` basis: a midnight
    // cutoff fourteen days back is earlier than any stamp fifteen days back and
    // later than any stamp thirteen days back, at every hour of the day.
    store
        .delete(Column::Principal, aged)
        .await
        .expect("clear before the pin bracket");
    seed_aged_row(backend, source, AGED, SENDER, "over the cutoff", 15).await;
    seed_aged_row(backend, source, AGED, SENDER, "under the cutoff", 13).await;
    csharp(oracle, backend, ado, "deleteold", serde_json::json!({}));
    assert_eq!(
        stored_messages(&store, aged).await,
        vec!["under the cutoff".to_string()],
        "{backend} pin delete old bracket"
    );
    store
        .delete(Column::Principal, aged)
        .await
        .expect("clear before the port bracket");
    seed_aged_row(backend, source, AGED, SENDER, "over the cutoff", 15).await;
    seed_aged_row(backend, source, AGED, SENDER, "under the cutoff", 13).await;
    assert_eq!(
        store.delete_old().await.expect("delete old"),
        1,
        "{backend} delete old bracket count"
    );
    assert_eq!(
        stored_messages(&store, aged).await,
        vec!["under the cutoff".to_string()],
        "{backend} rust delete old bracket"
    );
    store
        .delete(Column::Principal, aged)
        .await
        .expect("delete aged principal");
    eprintln!("{backend} cross-read: expiry ran both statements");

    // A second message from the same sender to the same recipient. SQLite and
    // MySQL key `im_offline` on `ID` alone and index the two identifier columns
    // without a unique constraint, so `replace into` finds nothing to replace and
    // adds a row. PostgreSQL's generic handler updates on the columns of the
    // realm's unique index that the row carries, which for this table are
    // `PrincipalID` and `FromID`, and so replaces. Which of the two happens is
    // the pin's decision, so the writes alternate between the two implementations
    // and both are asked after every one: the count is measured, not assumed.
    let mut writes = 0;
    for (rust, text) in [
        (true, "first"),
        (false, "second"),
        (true, "third"),
        (false, "fourth"),
    ] {
        if rust {
            assert!(
                store
                    .store(&row(SENDER, RECIPIENT, text))
                    .await
                    .expect("store"),
                "{backend} rust store {text}"
            );
        } else {
            assert!(
                csharp_store(oracle, backend, ado, SENDER, RECIPIENT, text),
                "{backend} csharp store {text}"
            );
        }
        writes += 1;
        let expected = if backend == "postgres" { 1 } else { writes };
        let mut rust_rows: Vec<String> = store
            .get(Uuid::parse_str(SENDER).expect("uuid"))
            .await
            .expect("get")
            .iter()
            .map(|entry| entry.message.clone())
            .collect();
        rust_rows.sort();
        let mut pin_rows: Vec<String> = csharp_rows(oracle, backend, ado, SENDER)
            .into_iter()
            .map(|(_, message)| message)
            .collect();
        pin_rows.sort();
        assert_eq!(rust_rows, pin_rows, "{backend} rows after {text}");
        assert_eq!(
            store.count(principal).await.expect("count"),
            expected as i64,
            "{backend} rust count after {text}"
        );
        assert_eq!(
            csharp_count(oracle, backend, ado, SENDER),
            expected as i64,
            "{backend} csharp count after {text}"
        );
    }
    if backend != "postgres" {
        cross_row_cells(oracle, backend, ado, &store, source).await;
    }
    // A leg that never ran would print nothing, so each one says so.
    eprintln!("{backend} cross-read: {writes} writes, both sides agree");
    wipe(&store).await;
}

async fn wipe(store: &OfflineImStore) {
    for principal in [SENDER, RECIPIENT] {
        let id = Uuid::parse_str(principal).expect("uuid");
        store
            .delete(Column::Principal, id)
            .await
            .expect("wipe principal");
        store.delete(Column::From, id).await.expect("wipe from");
    }
}

fn row(principal: &str, from: &str, message: &str) -> OfflineRow {
    OfflineRow {
        principal_id: Uuid::parse_str(principal).expect("principal"),
        from_id: Uuid::parse_str(from).expect("from"),
        message: message.to_string(),
    }
}

fn csharp_rows(oracle: &str, backend: &str, ado: &str, principal: &str) -> Vec<(String, String)> {
    csharp_get(oracle, backend, ado, principal)
        .unwrap_or_else(|stderr| panic!("get {backend}: {stderr}"))
        .into_iter()
        .map(|(principal, _, message)| (principal, message))
        .collect()
}

fn csharp_count(oracle: &str, backend: &str, ado: &str, principal: &str) -> i64 {
    let value = csharp(
        oracle,
        backend,
        ado,
        "count",
        serde_json::json!({ "principal": principal }),
    );
    value["count"].as_i64().expect("count")
}

fn csharp_store(
    oracle: &str,
    backend: &str,
    ado: &str,
    principal: &str,
    from: &str,
    message: &str,
) -> bool {
    let value = csharp(
        oracle,
        backend,
        ado,
        "store",
        serde_json::json!({
            "principal": principal,
            "from": from,
            "data": { "Message": message },
        }),
    );
    value["stored"].as_bool().expect("stored")
}

fn csharp(oracle: &str, backend: &str, ado: &str, op: &str, body: Value) -> Value {
    csharp_outcome(oracle, backend, ado, op, body)
        .unwrap_or_else(|stderr| panic!("{op} {backend}: {stderr}"))
}

/// One oracle call without the success assertion: a pinned reader that threw
/// answers `Err` with the child's stderr, which is what the row-cell leg
/// compares against the port's own refusal. A reply the harness cannot parse
/// is not a refusal — that stays a panic.
fn csharp_outcome(
    oracle: &str,
    backend: &str,
    ado: &str,
    op: &str,
    body: Value,
) -> Result<Value, String> {
    let mut child = std::process::Command::new("dotnet")
        .arg(oracle)
        .arg(op)
        .env("DOTNET_NOLOGO", "1")
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .env("MSBUILDDISABLENODEREUSE", "1")
        .env("FERROAN_OFFLINEIM_BACKEND", backend)
        .env("FERROAN_OFFLINEIM_ADO", ado)
        .env("FERROAN_OFFLINEIM_REALM", REALM)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("dotnet");
    serde_json::to_writer(child.stdin.take().expect("stdin"), &body).expect("request");
    let output = child.wait_with_output().expect("wait");
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .expect("a line of json");
    Ok(serde_json::from_str(line).expect("json"))
}

/// The pinned `get` without the success assertion: `Ok` with one entry per
/// row as `(principal, from, message)` — the three strings the reply carries
/// — or `Err` with the child's stderr when the pinned reader threw.
fn csharp_get(
    oracle: &str,
    backend: &str,
    ado: &str,
    principal: &str,
) -> Result<Vec<(String, String, String)>, String> {
    let value = csharp_outcome(
        oracle,
        backend,
        ado,
        "get",
        serde_json::json!({ "principal": principal }),
    )?;
    Ok(value["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|entry| {
            (
                entry["principal"].as_str().expect("principal").to_string(),
                entry["from"].as_str().expect("from").to_string(),
                entry["data"]["Message"]
                    .as_str()
                    .expect("message")
                    .to_string(),
            )
        })
        .collect())
}
// ---------------------------------------------------------------------------
// The configuration the connector reads
// ---------------------------------------------------------------------------

/// The `[Messaging]` section the shipped example has, with the connector entry
/// that example leaves commented out.
const SHIPPED_MESSAGING: &str =
    "[Messaging]\n    OfflineIMService = \"OpenSim.Addons.OfflineIM.dll:OfflineIMService\"\n";

fn ini(text: &str) -> Config {
    Config::parse(text).expect("ini")
}

/// A copy of the SQLite fixture with no pool open on it, for a configuration
/// that opens its own. The committed file holds no `im_offline` row.
fn sqlite_copy() -> (ferroan_testkit::TempDir, std::path::PathBuf) {
    let dir = ferroan_testkit::TempDir::new("ferroan-offlineim-config");
    let path = dir.path().join("IM_Store.db");
    let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite/IM_Store.db");
    std::fs::copy(&source, &path).expect("copy");
    (dir, path)
}

/// `[DatabaseService]` as the shipped example has it, pointing at that copy.
fn database_service(path: &std::path::Path) -> String {
    format!(
        "[DatabaseService]\n    StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    ConnectionString = \"Data Source={};Version=3;\"\n",
        path.display()
    )
}

fn stored(from: &str, to: &str, text: &str) -> StoredMessage {
    let mut message = StoredMessage::default();
    message.from_agent_id = Uuid::parse_str(from).expect("uuid");
    message.from_agent_name = "Sender".to_string();
    message.to_agent_id = Uuid::parse_str(to).expect("uuid");
    message.im_session_id = message.from_agent_id;
    message.region_id = message.from_agent_id;
    message.timestamp = 1_700_000_000;
    message.message = text.to_string();
    message
}

#[test]
fn the_connector_entry_is_the_gate() {
    // The shipped `[Messaging]` is in the example ini whether or not the service
    // runs, so its presence is not the gate. Neither is a configuration with no
    // list and no startup key.
    assert!(!OfflineImHttp::selected(&ini(SHIPPED_MESSAGING)));
    assert!(!OfflineImHttp::selected(&Config::default()));

    // Another connector, and a class whose name only ends in the connector's,
    // do not select it either.
    for entry in [
        "${Const|PrivatePort}/OpenSim.Addons.Groups.dll:GroupsServiceRobustConnector",
        "820/Other.dll:MyOfflineIMServiceRobustConnector",
    ] {
        let mut config = ini(SHIPPED_MESSAGING);
        config.set("ServiceList", "OfflineIMServiceConnector", entry);
        assert!(!OfflineImHttp::selected(&config), "{entry}");
    }

    // The shipped entry with its port substituted does, with and without the
    // prefix, behind a `section@port` prefix, and in a comma-separated
    // `[Startup]` list beside another connector.
    for text in [
        "[ServiceList]\n    OfflineIMServiceConnector = \"820/OpenSim.Addons.OfflineIM.dll:OfflineIMServiceRobustConnector\"\n",
        "[ServiceList]\n    OfflineIMServiceConnector = \"OpenSim.Addons.OfflineIM.dll:OfflineIMServiceRobustConnector\"\n",
        "[ServiceList]\n    OfflineIMServiceConnector = \"Messaging@820/OpenSim.Addons.OfflineIM.dll:OfflineIMServiceRobustConnector\"\n",
        "[Startup]\n    ServiceConnectors = \"OpenSim.Server.Handlers.dll:AssetServiceConnector, OpenSim.Addons.OfflineIM.dll:OfflineIMServiceRobustConnector\"\n",
    ] {
        assert!(OfflineImHttp::selected(&ini(text)), "{text}");
    }
}

#[tokio::test]
async fn open_reads_messaging_over_database_service() {
    let (_dir, path) = sqlite_copy();
    let base = database_service(&path);

    // An override that is present but empty is the pin's refusal: Nini's
    // `GetString(key, current)` falls back only when the key is absent.
    let empty = format!("{base}[Messaging]\n    StorageProvider = \"\"\n");
    assert!(matches!(
        OfflineImHttp::open(&ini(&empty)).await,
        Err(OfflineImError::Config("No StorageProvider configured"))
    ));

    // `[MaxOfflineIMs]` is read from `[Messaging]` alone and defaults to 25.
    let http = OfflineImHttp::open(&ini(&format!("{base}[Messaging]\n    MaxOfflineIMs = 3\n")))
        .await
        .expect("open");
    for index in 0..3 {
        let (written, reason) = http
            .service()
            .store_message(&stored(SENDER, RECIPIENT, &format!("m{index}")))
            .await
            .expect("store");
        assert!(written, "store {index}: {reason}");
    }
    let (written, reason) = http
        .service()
        .store_message(&stored(SENDER, RECIPIENT, "one too many"))
        .await
        .expect("store");
    assert!(!written, "the fourth message was stored");
    assert_eq!(reason, AT_CAP);
    http.closer().close().await;
}

#[tokio::test]
async fn open_refuses_what_the_pin_refuses() {
    let (_dir, path) = sqlite_copy();
    let base = database_service(&path);

    for text in [
        // No provider and no connection anywhere.
        "[Messaging]\n".to_string(),
        "[DatabaseService]\n    StorageProvider = \"OpenSim.Data.SQLite.dll\"\n".to_string(),
        // A provider this build does not open.
        format!("{base}[Messaging]\n    StorageProvider = \"OpenSim.Data.PGVague.dll\"\n"),
        // A realm that is not an identifier never reaches a statement.
        format!("{base}[Messaging]\n    Realm = \"im_offline; drop table x\"\n"),
        // A cap that is not a whole number. Ferroan refuses rather than guess
        // between the default and an exception.
        format!("{base}[Messaging]\n    MaxOfflineIMs = \"twenty five\"\n"),
    ] {
        assert!(OfflineImHttp::open(&ini(&text)).await.is_err(), "{text}");
    }

    // `https_main` and an `AuthType` this build does not implement refuse to
    // start, as in the other services here.
    let tls = format!("[Network]\n    https_main = true\n{base}[Messaging]\n");
    assert!(matches!(
        OfflineImHttp::open(&ini(&tls)).await,
        Err(OfflineImError::Message(_))
    ));
}

#[tokio::test]
async fn a_shard_header_is_refused_unless_messaging_allows_it() {
    let (_dir, path) = sqlite_copy();
    let base = database_service(&path);
    let body = format!("METHOD=GET&PrincipalID={RECIPIENT}");

    let refused = OfflineImHttp::open(&ini(&format!("{base}[Messaging]\n")))
        .await
        .expect("open");
    let closer = refused.closer();
    let response = refused
        .into_router()
        .oneshot(post("/offlineim", &body, true))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "text/plain");
    assert!(bytes(response).await.is_empty());
    closer.close().await;

    let allowed = OfflineImHttp::open(&ini(&format!(
        "{base}[Messaging]\n    AllowllHTTPRequestIn = true\n"
    )))
    .await
    .expect("open");
    let closer = allowed.closer();
    let response = allowed
        .into_router()
        .oneshot(post("/offlineim", &body, true))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert!(contains(&bytes(response).await, "<RESULT"));
    closer.close().await;
}

/// A body past `http.query-bytes` is 413, which Tranquillity does not do: the
/// pin reads the whole body and then fails to parse it. The refusal is before
/// the dispatch, so no row reaches the table.
#[tokio::test]
async fn an_oversized_body_is_413_and_writes_no_row() {
    let (_dir, path) = sqlite_copy();
    let base = database_service(&path);
    let body = format!(
        "METHOD=STORE&ToAgentID={RECIPIENT}&Message={}",
        "x".repeat(ferroan_http::MAX_QUERY_BYTES)
    );
    assert!(body.len() > ferroan_http::MAX_QUERY_BYTES);

    let http = OfflineImHttp::open(&ini(&format!("{base}[Messaging]\n")))
        .await
        .expect("open");
    let closer = http.closer();
    let response = http
        .into_router()
        .oneshot(post("/offlineim", &body, false))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "text/plain");
    assert!(bytes(response).await.is_empty());
    closer.close().await;

    let second = open_pool(&path).await;
    let held: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM `{REALM}` WHERE `PrincipalID` = ?"
    ))
    .bind(RECIPIENT)
    .fetch_one(second.sqlite().expect("sqlite"))
    .await
    .expect("count");
    assert_eq!(held, 0);
}

/// The row cap on the read. Every write the service makes is inside it, because
/// `[Messaging] MaxOfflineIMs` defaults to 25, so only another writer can pass
/// it. The refusal leaves the rows where they are, and the count is not bounded
/// by the read cap.
#[tokio::test]
async fn rows_past_the_cap_are_refused() {
    let (_dir, pool, path) = open_sqlite().await;
    let store = OfflineImStore::new(pool, REALM).expect("store");
    let recipient = Uuid::parse_str(RECIPIENT).expect("recipient");
    let past = MAX_ROWS + 1;

    // One statement rather than `past` round trips, which would make the test
    // the slowest thing in the suite. `Pool` is not `Clone`, so the seed takes a
    // second connection on the same file, as the count and expiry steps do. The
    // CTE emits its anchor and one row per step, so this seeds one row more than
    // the cap: the table really holds past it, and the refusal below is the read
    // stopping at the cap rather than the table ending there.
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

    let error = store.get(recipient).await.expect_err("past the cap");
    assert!(
        matches!(error, StoreError::Rows { cap, got } if cap == MAX_ROWS && got == past),
        "{error:?}"
    );
    assert_eq!(
        store.count(recipient).await.expect("count"),
        (past + 1) as i64
    );
}

/// A row another writer left past the per-row cap. The read takes the column's
/// stored length beside the text, so the refusal happens before those bytes are
/// decoded into a string at all.
#[tokio::test]
async fn a_row_past_the_byte_cap_is_refused() {
    let (_dir, pool, path) = open_sqlite().await;
    let store = OfflineImStore::new(pool, REALM).expect("store");
    let recipient = Uuid::parse_str(RECIPIENT).expect("recipient");

    let seeder = open_pool(&path).await;
    sqlx::query(&format!(
        "REPLACE INTO `{REALM}` (`PrincipalID`,`FromID`,`Message`) VALUES (?,?,?)"
    ))
    .bind(RECIPIENT)
    .bind(SENDER)
    .bind("x".repeat(MESSAGE_BYTE_CAP + 1))
    .execute(seeder.sqlite().expect("sqlite"))
    .await
    .expect("seed");

    let error = store.get(recipient).await.expect_err("past the cap");
    assert!(
        matches!(error, StoreError::Message { cap, got }
            if cap == MESSAGE_BYTE_CAP && got == MESSAGE_BYTE_CAP + 1),
        "{error:?}"
    );
    // The row is still there for the two-week expiry to remove.
    assert_eq!(store.count(recipient).await.expect("count"), 1);
}

/// The aggregate the two caps above do not bound between them: rows at the
/// per-row cap cross `offlineim.get-bytes` in fourteen of them, and the read
/// refuses rather than build a reply from all of them.
#[tokio::test]
async fn the_bytes_one_read_returns_are_bounded() {
    let (_dir, pool, path) = open_sqlite().await;
    let store = OfflineImStore::new(pool, REALM).expect("store");
    let recipient = Uuid::parse_str(RECIPIENT).expect("recipient");
    let rows = (MAX_GET_BYTES / MESSAGE_BYTE_CAP) + 2;

    // One string bound `rows` times, so the test holds one copy of it rather
    // than one per row.
    let huge = "x".repeat(MESSAGE_BYTE_CAP);
    let seeder = open_pool(&path).await;
    let sqlite = seeder.sqlite().expect("sqlite");
    let sql = format!("REPLACE INTO `{REALM}` (`PrincipalID`,`FromID`,`Message`) VALUES (?,?,?)");
    for _ in 0..rows {
        sqlx::query(&sql)
            .bind(RECIPIENT)
            .bind(SENDER)
            .bind(&huge)
            .execute(sqlite)
            .await
            .expect("seed");
    }

    let error = store.get(recipient).await.expect_err("past the aggregate");
    assert!(
        matches!(error, StoreError::Bytes { cap, got } if cap == MAX_GET_BYTES && got > MAX_GET_BYTES),
        "{error:?}"
    );
}
