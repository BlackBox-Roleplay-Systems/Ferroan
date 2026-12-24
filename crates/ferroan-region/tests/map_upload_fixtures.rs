// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The map upload's wire against the pin's own connector, recorded by
//! `tools/http-oracle`'s map cases (`cargo xtask http map-generate`) from the
//! pin's real `MapImageServicesConnector.AddMapTile` at the revision
//! `ferroan_http::REFERENCE_TRANQUILLITY_REVISION` names.
//!
//! Every row compares two things the recording carries. The **request**: the
//! bytes the pinned connector POSTed to `<uri>/map`, which Ferroan's
//! [`MapUploadClient::add_map_tile`] must answer byte for byte, method, path and
//! content type included — so the escapes are the pin's measured ones and not a
//! reading of `HttpUtility.UrlEncode`. The **answer**: the `accepted` flag the
//! pinned connector returned for the reply the row injects, which Ferroan must
//! read the same way.
//!
//! The tile each row posts is not typed here. It is recovered from the recording
//! — `request.read_back.DATA` is the base64 string the pin's own
//! `ServerUtils.ParseQueryString` read back out of the body it received — and the
//! recovery is proved by digest and length against the two fields the recording
//! carries for the tile it actually sent (`sent.tile_sha256`, `sent.tile_length`).
//! A row whose recovered tile does not hash to the pin's own fails, so this test
//! cannot pass by posting a tile the pin never posted. The read-back is the
//! fixture's only use here beyond that: byte equality of the body already
//! witnesses that the pin's five terms and Ferroan's five are the same five.
//!
//! One comparison the recording cannot make is called out rather than fudged. The
//! connector's `out string reason` is set only on the `failure` branch (196–201);
//! every other refusal leaves it the empty string it was initialised to at 150.
//! So for those rows the fixture witnesses that Ferroan refuses and carries the
//! pin's reason only where the pin has one. Which of the pin's five debug lines
//! in `AddMapTile` (191, 199, 202, 208, 213) a given reply takes is not
//! observable through its return value;
//! [docs/found/Q675.md](../../../docs/found/Q675.md) records that, and
//! `the_reply_shapes_answer_as_the_pin_does` in the crate's unit tests carries
//! the branch each reply takes from the source.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Request;
use axum::response::IntoResponse;
use axum::routing::any;
use base64::Engine;
use ferroan_region::map_upload::{MapUploadClient, UploadFailure};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// What the responder saw, field for field as the recording names them.
#[derive(Debug)]
struct Seen {
    method: String,
    path: String,
    content_type: Option<String>,
    body: String,
}

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/map-upload")
}

/// The manifest's case names, in the order the oracle wrote them, after checking
/// the manifest is a format this test reads and was made at the pin Ferroan's own
/// port claims.
fn manifest() -> Vec<String> {
    let text = std::fs::read_to_string(fixture_dir().join("manifest.txt"))
        .expect("the map-upload manifest is readable");
    let mut lines = text.lines();
    let format = lines.next().expect("an empty manifest").to_owned();
    let revision = lines
        .next()
        .expect("a manifest with no revision")
        .to_owned();
    let _source = lines.next().expect("a manifest with no source note");
    assert_eq!(
        format, "format 1",
        "the manifest is a format this test does not read"
    );
    assert_eq!(
        revision,
        format!("revision {}", ferroan_http::REFERENCE_TRANQUILLITY_REVISION),
        "the fixtures were not generated at the pin this port claims"
    );
    lines
        .map(str::to_owned)
        .filter(|name| !name.is_empty())
        .collect()
}

fn case(name: &str) -> Value {
    let path = fixture_dir().join(format!("{name}.json"));
    serde_json::from_str(
        &std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{name}: the recorded case is not readable: {error}")),
    )
    .unwrap_or_else(|error| panic!("{name}: the recorded case is not JSON: {error}"))
}

/// A field every row must carry, or the row is not the recording it looks like.
fn field<'a>(value: &'a Value, path: &[&str], name: &str) -> &'a str {
    let mut node = value;
    for key in path {
        node = &node[key];
    }
    node.as_str()
        .unwrap_or_else(|| panic!("{name}: the recording carries no {}", path.join(".")))
}

/// The tile the pin posted, recovered from its own read-back and proved by the
/// digest and length it recorded for what it posted.
fn recorded_tile(name: &str, value: &Value) -> Vec<u8> {
    let data = field(value, &["request", "read_back", "DATA"], name);
    let tile = base64::engine::general_purpose::STANDARD
        .decode(data)
        .unwrap_or_else(|error| panic!("{name}: the recorded DATA is not base64: {error}"));
    let hex: String = Sha256::digest(&tile)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        hex,
        field(value, &["sent", "tile_sha256"], name),
        "{name}: the recovered tile is not the one the pin posted"
    );
    assert_eq!(
        tile.len() as u64,
        value["sent"]["tile_length"]
            .as_u64()
            .unwrap_or_else(|| panic!("{name}: no recorded tile length")),
        "{name}: the recovered tile is not the length the pin posted"
    );
    tile
}

/// A loopback responder that records what it was sent and answers with the reply
/// the row injects.
async fn responder(
    status: u16,
    reply: String,
) -> (u16, tokio::task::JoinHandle<()>, Arc<Mutex<Vec<Seen>>>) {
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = socket.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&seen);
    let reply = Arc::new(reply);
    let answered = Arc::clone(&reply);
    let app = Router::new().route(
        "/map",
        any(move |request: Request| {
            let recorder = Arc::clone(&recorder);
            let answered = Arc::clone(&answered);
            async move {
                let (parts, body) = request.into_parts();
                let bytes = axum::body::to_bytes(body, 1 << 20).await.unwrap();
                recorder.lock().unwrap().push(Seen {
                    method: parts.method.as_str().to_owned(),
                    path: parts.uri.path().to_owned(),
                    content_type: parts
                        .headers
                        .get(axum::http::header::CONTENT_TYPE)
                        .and_then(|value| value.to_str().ok())
                        .map(str::to_owned),
                    body: String::from_utf8(bytes.to_vec()).unwrap(),
                });
                (
                    axum::http::StatusCode::from_u16(status).unwrap(),
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    answered.to_string(),
                )
                    .into_response()
            }
        }),
    );
    let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
    (port, task, seen)
}

/// The folder holds exactly the case files the manifest names, so a case cannot
/// be dropped or added without the manifest moving with it. `manifest.txt` and
/// this folder's `README.md` are not cases and are not compared.
#[test]
fn the_folder_holds_exactly_the_manifest() {
    let names = manifest();
    assert!(!names.is_empty(), "the manifest names no cases");
    let mut listed = names.clone();
    listed.sort();
    let mut on_disk: Vec<String> = std::fs::read_dir(fixture_dir())
        .expect("the map-upload fixture folder is readable")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
        .collect();
    on_disk.sort();
    assert_eq!(
        on_disk, listed,
        "the fixture folder and its manifest disagree"
    );
}

/// Every recorded request is the bytes Ferroan posts, and every recorded answer
/// is the answer Ferroan reads.
#[tokio::test]
async fn every_recorded_case_matches_the_pinned_connector() {
    let names = manifest();
    let mut compared = 0_usize;
    for name in &names {
        let value = case(name);
        assert_eq!(
            value["case"].as_str(),
            Some(name.as_str()),
            "{name}: the file does not name the case it is filed under"
        );
        let tile = recorded_tile(name, &value);
        let x = value["sent"]["x"]
            .as_i64()
            .unwrap_or_else(|| panic!("{name}: no sent X"));
        let y = value["sent"]["y"]
            .as_i64()
            .unwrap_or_else(|| panic!("{name}: no sent Y"));
        assert!(
            x >= i32::MIN as i64
                && x <= i32::MAX as i64
                && y >= i32::MIN as i64
                && y <= i32::MAX as i64,
            "{name}: the recorded location does not fit an i32"
        );
        let scope = field(&value, &["sent", "scope"], name)
            .parse()
            .unwrap_or_else(|error| panic!("{name}: the recorded scope is not a UUID: {error}"));
        let status = value["injected_response"]["status"]
            .as_u64()
            .unwrap_or_else(|| panic!("{name}: no injected status")) as u16;
        let accepted = value["outcome"]["accepted"]
            .as_bool()
            .unwrap_or_else(|| panic!("{name}: no recorded outcome"));
        let reason = field(&value, &["outcome", "reason"], name).to_owned();

        let (port, task, seen) = responder(
            status,
            field(&value, &["injected_response", "body"], name).to_owned(),
        )
        .await;
        let client =
            MapUploadClient::new(&format!("http://127.0.0.1:{port}"), None).expect("a client");
        let outcome = client.add_map_tile(x as i32, y as i32, scope, &tile).await;
        task.abort();

        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1, "{name}: the post was not sent exactly once");
        let sent = &seen[0];
        assert_eq!(
            sent.method,
            field(&value, &["request", "method"], name),
            "{name}: the pinned connector did not post with this method"
        );
        assert_eq!(
            sent.path,
            field(&value, &["request", "path"], name),
            "{name}: Ferroan did not post to the endpoint the pin posts to"
        );
        assert_eq!(
            sent.content_type.as_deref(),
            Some(field(&value, &["request", "content_type"], name)),
            "{name}: the content type is not the form the pin's requester sends"
        );
        let recorded_body = field(&value, &["request", "body"], name);
        assert_eq!(
            sent.body, recorded_body,
            "{name}: Ferroan's body is not the bytes the pinned connector posted"
        );
        assert_eq!(
            sent.body.len() as u64,
            value["request"]["body_bytes"]
                .as_u64()
                .unwrap_or_else(|| panic!("{name}: no recorded body length")),
            "{name}: the body length the pin measured is not Ferroan's"
        );
        assert_eq!(
            value["request"]["decoded"]["length"].as_u64(),
            Some(tile.len() as u64),
            "{name}: the tile the pin decoded is not the tile it posted"
        );
        assert_eq!(
            field(&value, &["request", "decoded", "sha256"], name),
            field(&value, &["sent", "tile_sha256"], name),
            "{name}: the recording's two digests of the tile disagree"
        );

        match (&outcome, accepted) {
            (Ok(()), true) => {}
            (Err(UploadFailure::Service(got)), false) => {
                // The pin sets `reason` only on the failure branch; where it
                // leaves it empty the fixture witnesses the refusal and not the
                // branch, which the crate's unit tests carry from the source.
                assert!(
                    reason.is_empty() || *got == reason,
                    "{name}: Ferroan refused with {got:?}, the pin refused with {reason:?}"
                );
            }
            (Ok(()), false) => {
                panic!("{name}: the pinned connector refused this reply and Ferroan accepted it")
            }
            (Err(got), true) => panic!(
                "{name}: the pinned connector accepted this reply and Ferroan refused it with {got:?}"
            ),
            // The recording is of `AddMapTile` and nothing before it, so a
            // refusal that happens before the post — no heightmap, a drawing
            // that failed, an encode that failed — is not an answer the pin
            // gave and this row cannot witness it.
            (Err(got), false) => panic!(
                "{name}: Ferroan refused before posting ({got:?}), which the recording of AddMapTile cannot answer"
            ),
        }
        compared += 1;
    }
    assert_eq!(
        compared,
        names.len(),
        "not every recorded case was compared"
    );
}
