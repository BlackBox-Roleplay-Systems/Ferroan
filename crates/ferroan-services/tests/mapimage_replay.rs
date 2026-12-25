// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Replay the pinned map image recording end to end.
//!
//! `cargo xtask mapimage generate` records the three public connectors of
//! `OpenSim.Server.Handlers` (add, get, remove) and the service itself over a
//! loopback server into `fixtures/mapimage/observations.json`, with every tile
//! file the pin wrote kept as a fixture and named by SHA-256. These tests
//! replay the recorded phases — the empty server, the adds, the tile gets, the
//! removes, the grid-check server and the direct service calls — against the
//! Rust handler on its router and the Rust service on the same folder, and
//! compare the status, the content type, the recorded headers, the reply
//! bytes and the tile folder's key set after each zoom phase.
//!
//! Two comparison rules carry the pin's own behaviour:
//!
//! * A reply whose fixture name starts with `map-` is a generated tile. The
//!   pin encodes with Skia at 4:2:0 sampling and this build with the house
//!   encoder at 4:4:4, so equal bytes are impossible; D-Q30 compares the
//!   decoded pixels instead (per-channel mean absolute difference at most
//!   20.0, worst channel difference at most 160). Every other reply — the
//!   water tile, the planted files, the nine zeros — is compared byte for
//!   byte.
//! * Three steps deviate on purpose: the port bounds the upload coordinates
//!   the pin takes any `Int32` for (`mapimage.coords`, `docs/found/Q30.md`).
//!   Each is asserted against the port's own contract in place of the
//!   recording, at the point in the phase order where the pin ran it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{HeaderMap, Request, header};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ferroan_config::Config;
use ferroan_services::grid::{GridService, GridSettings, SystemClock};
use ferroan_services::regions::{NullRegionData, RegionData, RegionStore};
use ferroan_services::{MapImageHttp, MapImageService};
use ferroan_testkit::TempDir;
use image::GenericImageView;
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use tower::ServiceExt;
use uuid::Uuid;

/// The scope the oracle planted its five odd-named files under.
const SCOPE_A: &str = "11111111-2222-3333-4444-555555555555";

/// `mapimage.coords`, the bound the three deviation steps run against.
const MAX_COORD: i64 = 8_388_608;

/// The failure document the pin's `Util.failureResult` builds for
/// "Bad request." (`MapAddServerConnector.cs`'s catch, and the remove
/// handler's missing-key answer carries the same message).
const BAD_REQUEST: &[u8] =
    b"<?xml version =\"1.0\"?><ServerResponse><Result>Failure</Result><Message>Bad request.</Message></ServerResponse>";

/// The wire's default content type. The fixtures record .NET's normalized
/// spelling `text/html; charset=UTF-8`; the socket carries this one.
const WIRE_HTML: &str = "text/html;charset=UTF-8";

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mapimage")
}

/// The recording, with the house fixture convention asserted before a byte
/// is trusted: the pin revision and the suite name.
fn fixture() -> Value {
    let path = fixture_root().join("observations.json");
    let value: Value = serde_json::from_slice(&std::fs::read(&path).expect("the fixture reads"))
        .expect("it parses");
    assert_eq!(
        value["pin"],
        ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
        "the recording is from a different pin"
    );
    assert_eq!(value["suite"].as_str(), Some("mapimage"));
    // Every input and the water tile the steps carry by reference must be
    // the bytes the recording hashed.
    for (name, entry) in value["inputs"].as_object().expect("the inputs object") {
        let bytes = read_fixture(&format!("inputs/{name}"));
        assert_eq!(
            sha256(&bytes),
            entry["sha256"].as_str().unwrap(),
            "the input {name} drifted"
        );
    }
    let water = read_fixture("water.jpg");
    assert_eq!(
        sha256(&water),
        value["water"]["sha256"].as_str().unwrap(),
        "the water fixture drifted"
    );
    value
}

fn phase<'a>(fixture: &'a Value, name: &str) -> &'a Value {
    fixture["phases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the fixture has no {name} phase"))
}

fn read_fixture(relative: &str) -> Vec<u8> {
    let path = fixture_root().join(relative);
    std::fs::read(&path).unwrap_or_else(|error| panic!("the fixture {relative} reads: {error}"))
}

fn sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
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

/// D-Q30's pixel comparison for a generated tile: same dimensions, every
/// channel's mean absolute difference at most 20.0, the worst single channel
/// difference at most 160. The replay's own measurements (printed per
/// comparison) put the worst correct case at 16.38 — the blue channel of the
/// scope-a l2 composite, the 4:2:0-vs-4:4:4 chroma term the decision names —
/// and the worst single pixel at 128. The wrong-quadrant control in the
/// measurement probe measures 50.76 per channel and a 225 single pixel, so a
/// structural error fails both bounds with room.
fn assert_pixels_within_tolerance(got: &[u8], want: &[u8], label: &str) {
    let got_image = image::load_from_memory(got)
        .unwrap_or_else(|error| panic!("{label}: the reply is not a decodable image: {error}"));
    let want_image = image::load_from_memory(want)
        .unwrap_or_else(|error| panic!("{label}: the fixture is not a decodable image: {error}"));
    assert_eq!(
        got_image.dimensions(),
        want_image.dimensions(),
        "{label}: the image dimensions"
    );
    let got = got_image.to_rgba8();
    let want = want_image.to_rgba8();
    let mut sums = [0f64; 4];
    let mut worst = 0i64;
    // The inherent `pixels()` walks the pixel structs; the deref to the flat
    // subpixel slice would hand back one byte at a time.
    for (g, w) in got.pixels().zip(want.pixels()) {
        for channel in 0..4 {
            let difference = i64::from(g[channel]) - i64::from(w[channel]);
            sums[channel] += difference.abs() as f64;
            worst = worst.max(difference.abs());
        }
    }
    let count = got.pixels().count() as f64;
    // The printed table is the measurement record behind D-Q30's bounds: the
    // replay is deterministic over the fixtures, so these numbers are the
    // worst correct cases the bounds carry headroom over.
    let means = [
        sums[0] / count,
        sums[1] / count,
        sums[2] / count,
        sums[3] / count,
    ];
    println!(
        "{label}: mean R {:.4} G {:.4} B {:.4} A {:.4}, worst {}",
        means[0], means[1], means[2], means[3], worst
    );
    for (channel, mean) in means.iter().enumerate() {
        assert!(
            *mean <= 20.0,
            "{label}: the channel {channel} mean difference {mean:.2} is over D-Q30's 20.0"
        );
    }
    assert!(
        worst <= 160,
        "{label}: the worst channel difference {worst} is over D-Q30's 160"
    );
}

/// A reply by the recording's rule: a hex string is compared byte for byte;
/// a fixture reference is compared by pixels when its name marks a generated
/// tile (`map-…`) and byte for byte otherwise (the water tile, the planted
/// files, whose bytes the replay copies verbatim).
fn compare_reply(reply: &Value, got: &[u8], label: &str) {
    match reply {
        Value::String(hex) => {
            let want = unhex(hex);
            assert_eq!(got, want.as_slice(), "{label}: the reply bytes");
        }
        Value::Object(object) => {
            let relative = object["file"].as_str().unwrap();
            let want = read_fixture(relative);
            assert_eq!(
                sha256(&want),
                object["sha256"].as_str().unwrap(),
                "{label}: the fixture {relative} drifted"
            );
            let base = Path::new(relative)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap();
            if base.starts_with("map-") {
                assert_pixels_within_tolerance(got, &want, label);
            } else {
                assert_eq!(got, want.as_slice(), "{label}: the reply bytes");
            }
        }
        other => panic!("{label}: an unexpected reply shape: {other}"),
    }
}

fn peer() -> SocketAddr {
    "127.0.0.1:40000".parse().expect("the peer address")
}

struct Answer {
    status: u16,
    content_type: String,
    headers: HeaderMap,
    body: Vec<u8>,
}

/// Send one recorded step on the wire it recorded: the `wire` path as sent
/// (the `/etc/passwd` step's dot segments were collapsed by the client
/// before the pin saw them), the shard header when the step carried it, and
/// the form body the fields name. A string field value goes out exactly as
/// recorded — the raw-plus step's `+` must reach the parser as a `+` — and a
/// file reference goes out as its fixture bytes, SHA-checked, base64-encoded
/// and percent-encoded the way the recording's `pct` encoding names.
async fn send(app: &Router, step: &Value) -> Answer {
    let label = step["label"].as_str().unwrap();
    let method = step["method"].as_str().unwrap();
    let wire = step["wire"].as_str().unwrap();
    let mut builder = Request::builder()
        .method(method)
        .uri(format!("http://mapimage.local{wire}"));
    if step["shard"].as_bool().unwrap_or(false) {
        builder = builder.header("X-SecondLife-Shard", "q30-replay");
    }
    let body = match step["fields"].as_array() {
        None => Vec::new(),
        Some(fields) => {
            builder = builder.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            let mut parts = Vec::with_capacity(fields.len());
            for field in fields {
                let name = field[0].as_str().unwrap();
                let value = match &field[1] {
                    Value::String(text) => text.clone(),
                    Value::Object(file) => {
                        assert_eq!(
                            file["encoding"].as_str(),
                            Some("pct"),
                            "{label}: an encoding the replay does not know"
                        );
                        let relative = file["file"].as_str().unwrap();
                        let bytes = read_fixture(relative);
                        assert_eq!(
                            sha256(&bytes),
                            file["sha256"].as_str().unwrap(),
                            "{label}: the input {relative} drifted"
                        );
                        let encoded = STANDARD.encode(&bytes);
                        encoded
                            .replace('+', "%2B")
                            .replace('/', "%2F")
                            .replace('=', "%3D")
                    }
                    other => panic!("{label}: an unexpected field value: {other}"),
                };
                parts.push(format!("{name}={value}"));
            }
            parts.join("&").into_bytes()
        }
    };
    let request = builder.body(Body::from(body)).expect("the request builds");
    let response = app
        .clone()
        .layer(MockConnectInfo(peer()))
        .oneshot(request)
        .await
        .expect("the router answers");
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), 32 * 1024 * 1024)
        .await
        .expect("the body reads")
        .to_vec();
    Answer {
        status,
        content_type,
        headers,
        body,
    }
}

/// Compare one recorded step, with the three coordinate-bound deviations
/// answered at their point in the phase order.
async fn compare_step(app: &Router, step: &Value) {
    let label = step["label"].as_str().unwrap();
    match label {
        // The pin writes the extreme coordinate into a file name and answers
        // Success; the port refuses it past `mapimage.coords` on the pin's
        // own "Bad request." document.
        "add extreme x" => {
            let answer = send(app, step).await;
            assert_eq!(answer.status, 200, "{label}: the status");
            assert_eq!(answer.content_type, WIRE_HTML, "{label}: the content type");
            assert_eq!(
                answer.body, BAD_REQUEST,
                "{label}: the bound refuses the upload the pin wrote"
            );
            assert!(
                ferroan_diag::metrics().contains("mapimage.coords"),
                "{label}: the refusal left its readout"
            );
        }
        // The two extreme gets: the pin serves the tiles its unbounded add
        // wrote; the port never wrote them, so the missing file answers the
        // water tile the recording holds for every miss.
        "get extreme coords" | "get extreme l8" => {
            let answer = send(app, step).await;
            assert_eq!(answer.status, 200, "{label}: the status");
            assert_eq!(
                answer.content_type, "image/jpeg",
                "{label}: the content type"
            );
            assert_eq!(
                answer.body,
                read_fixture("water.jpg"),
                "{label}: the missing tile answers water where the pin served its tile"
            );
        }
        _ => {
            let answer = send(app, step).await;
            assert_eq!(
                answer.status,
                step["status"].as_u64().unwrap() as u16,
                "{label}: the status"
            );
            let recorded = step["contentType"].as_str().unwrap();
            // .NET reports the wire's `text/html;charset=UTF-8` with the
            // space its `HttpResponse` normalization adds; the socket bytes
            // are the unnormalized spelling. Every other recorded value is
            // what the socket carried.
            let want = if recorded == "text/html; charset=UTF-8" {
                WIRE_HTML
            } else {
                recorded
            };
            assert_eq!(answer.content_type, want, "{label}: the content type");
            if let Some(headers) = step["headers"].as_object() {
                for (name, value) in headers {
                    let got = answer
                        .headers
                        .get(name.as_str())
                        .and_then(|value| value.to_str().ok());
                    assert_eq!(
                        got,
                        Some(value.as_str().unwrap()),
                        "{label}: the header {name}"
                    );
                }
            }
            compare_reply(&step["reply"], &answer.body, label);
        }
    }
}

async fn run_phase(app: &Router, fixture: &Value, name: &str) {
    let steps = phase(fixture, name)["steps"].as_array().unwrap();
    for step in steps {
        compare_step(app, step).await;
    }
}

/// Every key the phase's manifest holds, less the extreme-coordinate tiles
/// the pin wrote and the port's bound refuses to write. The planted files
/// keep their keys: the replay copies them into the folder as the oracle did.
fn expected_keys(fixture: &Value, name: &str) -> BTreeSet<String> {
    let manifest = phase(fixture, name)["manifest"]
        .as_object()
        .unwrap_or_else(|| panic!("the {name} phase has no manifest"));
    manifest
        .keys()
        .filter(|key| !beyond_the_bound(key))
        .map(String::as_str)
        .map(str::to_owned)
        .collect()
}

/// Whether a manifest key names a generated tile whose coordinate is past
/// `mapimage.coords`. The name is `map-<level>-<x>-<y>-objects.jpg`; a
/// negative coordinate spells its sign with the separator, so `-1` arrives
/// as an empty part before its digits. A name the parse does not recognize is
/// kept: expecting too much fails loudly, expecting too little passes quiet.
fn beyond_the_bound(key: &str) -> bool {
    let Some(file) = key.split_once('/').map(|(_, file)| file) else {
        return false;
    };
    let Some(stem) = file
        .strip_prefix("map-")
        .and_then(|stem| stem.strip_suffix("-objects.jpg"))
    else {
        return false;
    };
    let parts: Vec<&str> = stem.split('-').collect();
    let signed = |text: &str| -> Option<i64> {
        if text.is_empty() {
            None
        } else {
            text.parse().ok()
        }
    };
    let coordinate = match parts.len() {
        3 => (signed(parts[1]), signed(parts[2])),
        // `<level> <sign> <digits> <sign> <digits>`: both coordinates negative.
        5 if parts[1].is_empty() && parts[3].is_empty() => {
            (signed(parts[2]).map(|n| -n), signed(parts[4]).map(|n| -n))
        }
        _ => (None, None),
    };
    match coordinate {
        (Some(x), Some(y)) => x.abs() > MAX_COORD || y.abs() > MAX_COORD,
        _ => false,
    }
}

fn tile_keys(dir: &Path) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    collect_keys(dir, dir, &mut keys);
    keys
}

fn collect_keys(root: &Path, dir: &Path, keys: &mut BTreeSet<String>) {
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|error| panic!("{} reads: {error}", dir.display()));
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_keys(root, &path, keys);
        } else {
            let relative = path.strip_prefix(root).unwrap();
            keys.insert(manifest_key(relative));
        }
    }
}

/// The manifest's key form: the relative path's components joined with `/`,
/// the separator the recording carries, on every host. A `Path`'s own display
/// spells the separator the host uses — `\` on Windows — so a key built from
/// it matches no manifest key there and a settled folder never reads as
/// settled.
fn manifest_key(relative: &Path) -> String {
    let mut key = String::new();
    for component in relative.components() {
        if !key.is_empty() {
            key.push('/');
        }
        key.push_str(&component.as_os_str().to_string_lossy());
    }
    key
}

/// Wait for the zoom worker to settle the folder on the phase's manifest:
/// two consecutive reads 250 ms apart holding exactly the expected keys. The
/// pin's own snapshot waited for five quiet seconds; the fuse and the batch
/// loop make the settle observable in key-set terms instead.
async fn wait_for_keys(tiles: &Path, want: &BTreeSet<String>, what: &str) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(240);
    let mut seen: Option<BTreeSet<String>> = None;
    loop {
        let got = tile_keys(tiles);
        let settled = got == *want;
        if settled && seen.as_ref() == Some(&got) {
            return;
        }
        seen = if settled { Some(got.clone()) } else { None };
        if tokio::time::Instant::now() >= deadline {
            let missing = want.difference(&got).count();
            let extra = got.difference(want).count();
            panic!(
                "{what}: the tile folder never settled: {missing} expected keys never appeared, {extra} unexpected keys did"
            );
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// One seeded region row: the id, the name, the cell and the data pairs.
type RegionRow<'a> = (
    &'a str,
    &'a str,
    i32,
    i32,
    i32,
    i32,
    &'a [(&'a str, &'a str)],
);

/// The five regions the oracle's `OnServer` seeded, with the same identities
/// and cells: the matching address, the mismatching one, the unspecified
/// address, the missing server IP and the missing port.
async fn seed(store: &Arc<dyn RegionStore>) {
    let regions: [RegionRow; 5] = [
        (
            "11111111-0000-0000-0000-000000000001",
            "q30-match",
            0,
            0,
            256,
            512,
            &[("serverIP", "127.0.0.1"), ("serverPort", "19600")],
        ),
        (
            "22222222-0000-0000-0000-000000000001",
            "q30-mismatch",
            512,
            512,
            256,
            256,
            &[("serverIP", "203.0.113.9"), ("serverPort", "19600")],
        ),
        (
            "33333333-0000-0000-0000-000000000001",
            "q30-any",
            1024,
            1024,
            256,
            256,
            &[("serverIP", "0.0.0.0"), ("serverPort", "19600")],
        ),
        (
            "44444444-0000-0000-0000-000000000001",
            "q30-defaulthost",
            1280,
            0,
            256,
            256,
            &[("serverPort", "19600")],
        ),
        (
            "55555555-0000-0000-0000-000000000001",
            "q30-noport",
            1536,
            1536,
            256,
            256,
            &[("serverIP", "127.0.0.1")],
        ),
    ];
    for (id, name, x, y, size_x, size_y, data) in regions {
        let mut fields = BTreeMap::new();
        for &(key, value) in data {
            fields.insert(key.to_owned(), Some(value.to_owned()));
        }
        let row = RegionData::new(
            Uuid::parse_str(id).unwrap(),
            Uuid::nil(),
            name.to_owned(),
            x,
            y,
            size_x,
            size_y,
            fields,
        );
        store
            .store(Arc::new(row))
            .await
            .unwrap_or_else(|error| panic!("the seed {name} failed: {error}"));
    }
}

fn config_with(tiles: &Path) -> Config {
    let mut config = Config::default();
    config.set(
        "MapImageService",
        "TilesStoragePath",
        &tiles.to_string_lossy(),
    );
    config.set(
        "MapImageService",
        "LocalServiceModule",
        "OpenSim.Services.MapImageService.dll:MapImageService",
    );
    config
}

#[tokio::test]
async fn the_map_image_recording_replays() {
    let fixture = fixture();
    let dir = TempDir::new("ferroan-q30-replay");
    let tiles = dir.path().to_path_buf();

    // The first server: the three connectors, the shard gate, the grid off.
    let http_a = MapImageHttp::open(&config_with(&tiles), 8002, None)
        .await
        .expect("the map image server opens");
    let app_a: Router = http_a.into_router();

    run_phase(&app_a, &fixture, "empty").await;
    run_phase(&app_a, &fixture, "adds").await;

    // The five planted files, as the oracle planted them between the add
    // steps and the adds snapshot: odd names, mislabelled contents.
    std::fs::create_dir_all(tiles.join(SCOPE_A)).unwrap();
    for name in [
        "planted",
        "planted.jpg",
        "planted.png",
        "trunc.jpg",
        "small-valid.jpg",
    ] {
        std::fs::copy(
            fixture_root().join("tiles/grid").join(SCOPE_A).join(name),
            tiles.join(SCOPE_A).join(name),
        )
        .unwrap();
    }
    wait_for_keys(&tiles, &expected_keys(&fixture, "adds"), "the adds phase").await;

    run_phase(&app_a, &fixture, "get-tiles").await;
    run_phase(&app_a, &fixture, "removes").await;
    wait_for_keys(
        &tiles,
        &expected_keys(&fixture, "removes"),
        "the removes phase",
    )
    .await;
    run_phase(&app_a, &fixture, "get-after-removes").await;
    drop(app_a);

    // The second server: the same folder with the grid check on, over the
    // five seeded regions.
    let store: Arc<dyn RegionStore> = Arc::new(NullRegionData::local());
    seed(&store).await;
    let grid = Arc::new(GridService::<dyn RegionStore, SystemClock>::new(
        Arc::clone(&store),
        Arc::new(SystemClock),
        GridSettings::default(),
        Vec::new(),
    ));
    let mut config_b = config_with(&tiles);
    config_b.set(
        "MapImageService",
        "GridService",
        "OpenSim.Services.GridService.dll:GridService",
    );
    let http_b = MapImageHttp::open(&config_b, 8003, Some(grid))
        .await
        .expect("the grid-on server opens");
    let app_b: Router = http_b.into_router();

    run_phase(&app_b, &fixture, "grid-on").await;
    wait_for_keys(
        &tiles,
        &expected_keys(&fixture, "grid-on"),
        "the grid-on phase",
    )
    .await;
    run_phase(&app_b, &fixture, "get-after-grid").await;
    drop(app_b);

    // The direct phase: the service itself over the settled folder, a third
    // instance with its own zoom worker.
    let service = MapImageService::new(tiles.clone(), Duration::from_secs(5));
    for entry in phase(&fixture, "direct")["direct"].as_array().unwrap() {
        let label = entry["label"].as_str().unwrap();
        match entry["op"].as_str().unwrap() {
            "WaterProperty" => assert_eq!(
                service.water(),
                read_fixture("water.jpg"),
                "{label}: the water bytes"
            ),
            "GetMapTile" => {
                let file = entry["file"].as_str().unwrap();
                let scope = Uuid::parse_str(entry["scope"].as_str().unwrap()).unwrap();
                let (bytes, format) = service.get_map_tile(file, scope);
                assert_eq!(
                    format,
                    entry["format"].as_str().unwrap(),
                    "{label}: the format out-parameter"
                );
                compare_reply(&entry["reply"], &bytes, label);
            }
            other => panic!("{label}: an unknown op: {other}"),
        }
    }
}
