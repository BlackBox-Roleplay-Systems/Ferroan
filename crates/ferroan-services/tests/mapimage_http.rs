// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The map image branches the recording does not carry.
//!
//! `mapimage_replay.rs` replays every recorded step; this file holds the
//! branches the oracle never ran, each with the source of its expectation:
//! the pin's own code path where the branch exists unrecorded (the tail
//! content-type switch, the root answer, the any-method exact match that puts
//! a HEAD on the add handler, the shard gate on the remove connector, the
//! `StreamReader` BOM drop), or the port's own documented bound where the pin
//! has none (the form body cap, the decoded upload cap, the pixel cap, the
//! coordinate cap on the remove side, the served file size cap, the name
//! containment), or a start refusal of `open` that no recorded step reaches
//! (the absent section, the missing `LocalServiceModule`, the unparseable
//! `HasProxy`, `BasicHttpAuthentication` and the `GridService` key without
//! the process's grid handle), each asserted against the
//! `MapImageError::Config` text the crate README and `docs/found/Q30.md`
//! state as the refusal. A bound refusal answers the response family its
//! handler already uses for a rejected upload, and leaves its readout in
//! `ferroan_diag::metrics()`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ferroan_config::Config;
use ferroan_services::grid::{GridService, GridSettings, SystemClock};
use ferroan_services::regions::{NullRegionData, RegionStore};
use ferroan_services::{MapImageError, MapImageHttp, MapImageService};
use ferroan_testkit::TempDir;
use tower::ServiceExt;

/// The zero scope every default lands on.
const ZERO: &str = "00000000-0000-0000-0000-000000000000";

/// `Util.sucessResultSuccess` (Util.cs 778), the recorded 79-byte document.
const SUCCESS: &[u8] =
    b"<?xml version =\"1.0\"?><ServerResponse><Result>Success</Result></ServerResponse>";

/// The pin's `Util.failureResult` for "Bad request." — the recorded 110-byte
/// document, which the add handler, the remove handler's missing-key answer
/// and the coordinate refusals all carry.
const BAD_REQUEST: &[u8] =
    b"<?xml version =\"1.0\"?><ServerResponse><Result>Failure</Result><Message>Bad request.</Message></ServerResponse>";

/// The pin's "Unexpected server error" — the recorded 121-byte document the
/// connector answers when the service throws or its grid lookup does.
const UNEXPECTED: &[u8] = b"<?xml version =\"1.0\"?><ServerResponse><Result>Failure</Result><Message>Unexpected server error</Message></ServerResponse>";

/// The wire's default content type (`HttpResponse.cs` 10).
const WIRE_HTML: &str = "text/html;charset=UTF-8";

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mapimage")
}

fn read_fixture(relative: &str) -> Vec<u8> {
    let path = fixture_root().join(relative);
    std::fs::read(&path).unwrap_or_else(|error| panic!("the fixture {relative} reads: {error}"))
}

fn peer() -> SocketAddr {
    "127.0.0.1:40001".parse().expect("the peer address")
}

struct Answer {
    status: u16,
    content_type: String,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: header::HeaderName) -> Option<String> {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    }
}

/// A served-connector router over a fresh tiles folder: all three connectors,
/// the shard gate on (the pin's default — `AllowllHTTPRequestIn` off).
fn http_on(tiles: PathBuf) -> Router {
    let service = MapImageService::new(tiles, Duration::from_millis(50));
    MapImageHttp::new(service, None, true).into_router()
}

async fn send(
    app: &Router,
    method: Method,
    path: &str,
    content_type: Option<&str>,
    shard: bool,
    body: Vec<u8>,
) -> Answer {
    let mut builder = Request::builder()
        .method(method)
        .uri(format!("http://mapimage.local{path}"));
    if let Some(content_type) = content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }
    if shard {
        builder = builder.header("X-SecondLife-Shard", "q30-http");
    }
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

/// `mapimage.post-body`: the pin streams the form body without a cap; the
/// port bounds the read and answers the empty 413 the grid's body bound
/// answers, with the readout the bound carries.
#[tokio::test]
async fn a_body_past_the_post_cap_answers_413_with_the_readout() {
    let dir = TempDir::new("ferroan-q30-post-body");
    let app = http_on(dir.path().join("maptiles"));
    let answer = send(
        &app,
        Method::POST,
        "/map",
        Some("application/x-www-form-urlencoded"),
        false,
        vec![b'x'; 25_000_001],
    )
    .await;
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE.as_u16());
    assert_eq!(answer.content_type, WIRE_HTML);
    assert!(answer.body.is_empty(), "the 413 carries no body");
    assert!(
        ferroan_diag::metrics().contains("mapimage.post-body"),
        "the refusal left its readout"
    );
}

/// `mapimage.data-bytes`: the pin runs `Convert.FromBase64String` over an
/// unbounded field; the port bounds the decoded length first — `n` base64
/// characters carry at most `ceil(n / 4) * 3` bytes, so 8,000,001 characters
/// bound to 6,000,003 over the 6,000,000 cap — and answers the handler's own
/// parse-failure family, the "Bad request." document at 200.
#[tokio::test]
async fn a_data_field_past_its_cap_is_refused_before_the_decode() {
    let dir = TempDir::new("ferroan-q30-data-bytes");
    let app = http_on(dir.path().join("maptiles"));
    let mut body = b"X=31&Y=31&DATA=".to_vec();
    body.extend_from_slice(&vec![b'A'; 8_000_001]);
    let answer = send(
        &app,
        Method::POST,
        "/map",
        Some("application/x-www-form-urlencoded"),
        false,
        body,
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK.as_u16());
    assert_eq!(answer.content_type, WIRE_HTML);
    assert_eq!(answer.body, BAD_REQUEST);
    assert!(
        ferroan_diag::metrics().contains("mapimage.data-bytes"),
        "the refusal left its readout"
    );
    // Nothing was written: the refusal precedes the decode and the store.
    assert!(
        !dir.path()
            .join("maptiles")
            .join(ZERO)
            .join("map-1-31-31-objects.jpg")
            .exists(),
        "a refused upload left a tile"
    );
}

/// `mapimage.image-size`: the pin has no pixel cap — it decodes whatever
/// Skia accepts — so the port probes the header first and answers the pin's
/// own exception path, the "Unexpected server error" document. The upload is
/// a real 4097x4096 PNG: 16,781,312 pixels over the 16,777,216 cap, and the
/// probe must read those dimensions off the header and refuse before any
/// pixel allocation. (A hand-built JPEG header does not work: the decoder
/// rejects the truncated stream and the refusal then fires for the wrong
/// reason — measured, not assumed.)
#[tokio::test]
async fn an_image_past_the_pixel_cap_answers_the_pin_s_exception_path() {
    let dir = TempDir::new("ferroan-q30-image-size");
    let app = http_on(dir.path().join("maptiles"));
    let mut png = Vec::new();
    image::DynamicImage::new_rgba8(4097, 4096)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("the oversized PNG encodes");
    let encoded = STANDARD
        .encode(&png)
        .replace('+', "%2B")
        .replace('/', "%2F")
        .replace('=', "%3D");
    let mut body = b"X=31&Y=31&DATA=".to_vec();
    body.extend_from_slice(encoded.as_bytes());
    let answer = send(
        &app,
        Method::POST,
        "/map",
        Some("application/x-www-form-urlencoded"),
        false,
        body,
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK.as_u16());
    assert_eq!(answer.content_type, WIRE_HTML);
    assert_eq!(answer.body, UNEXPECTED);
    assert!(
        ferroan_diag::metrics().contains("mapimage.image-size"),
        "the refusal left its readout, got: {}",
        ferroan_diag::metrics()
    );
}

/// `mapimage.coords` on the remove side: the pin's `Int32.TryParse` takes
/// any coordinate, so 9,999,999 would remove a tile at that coordinate; the
/// port refuses, and answers the family its handler already uses for a
/// rejected coordinate request — the missing-key 400 with the same document.
#[tokio::test]
async fn a_remove_coordinate_past_the_cap_answers_400() {
    let dir = TempDir::new("ferroan-q30-remove-coords");
    let app = http_on(dir.path().join("maptiles"));
    let answer = send(
        &app,
        Method::POST,
        "/removemap",
        Some("application/x-www-form-urlencoded"),
        false,
        b"X=9999999&Y=0".to_vec(),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST.as_u16());
    assert_eq!(answer.content_type, WIRE_HTML);
    assert_eq!(answer.body, BAD_REQUEST);
    assert!(
        ferroan_diag::metrics().contains("mapimage.coords"),
        "the refusal left its readout"
    );
}

/// The tail `HandleRequest` runs when no handler took the request, on the
/// raw content type, case-sensitively: the null and `text/html` arms find no
/// handler and answer the configured 404 page (the knomes string the
/// recording holds for the unmatched POST steps), the three LLSD spellings
/// run `HandleLLSDRequests`, which answers the empty 404, and every other
/// type answers the empty 200. Unrecorded at the pin: the oracle sends a
/// content type only with a body, and every recorded unmatched step had none.
#[tokio::test]
async fn the_tail_arms_answer_on_the_raw_content_type() {
    let dir = TempDir::new("ferroan-q30-tail");
    let app = http_on(dir.path().join("maptiles"));

    let no_type = send(&app, Method::POST, "/unmatched", None, false, Vec::new()).await;
    assert_eq!(no_type.status, StatusCode::NOT_FOUND.as_u16());
    assert_eq!(no_type.content_type, "text/html");
    assert_eq!(no_type.body, ferroan_http::HTTP_404.as_bytes());

    let html = send(
        &app,
        Method::POST,
        "/unmatched",
        Some("text/html"),
        false,
        Vec::new(),
    )
    .await;
    assert_eq!(html.status, StatusCode::NOT_FOUND.as_u16());
    assert_eq!(html.content_type, "text/html");
    assert_eq!(html.body, ferroan_http::HTTP_404.as_bytes());

    for llsd in [
        "application/llsd+xml",
        "application/xml+llsd",
        "application/llsd+json",
    ] {
        let answer = send(
            &app,
            Method::POST,
            "/unmatched",
            Some(llsd),
            false,
            Vec::new(),
        )
        .await;
        assert_eq!(
            answer.status,
            StatusCode::NOT_FOUND.as_u16(),
            "the {llsd} arm answers the empty 404"
        );
        assert_eq!(answer.content_type, WIRE_HTML);
        assert!(answer.body.is_empty(), "the {llsd} arm carries no body");
    }

    let json = send(
        &app,
        Method::POST,
        "/unmatched",
        Some("application/json"),
        false,
        Vec::new(),
    )
    .await;
    assert_eq!(json.status, StatusCode::OK.as_u16());
    assert_eq!(json.content_type, WIRE_HTML);
    assert!(json.body.is_empty(), "the default arm carries no body");
}

/// The pin's root branch: the map server registers no root handler, so every
/// content type it can reach answers an empty 404. The recording has no root
/// step; this is the documented approximation (`docs/found/Q30.md`).
#[tokio::test]
async fn the_root_answers_an_empty_404() {
    let dir = TempDir::new("ferroan-q30-root");
    let app = http_on(dir.path().join("maptiles"));
    let answer = send(&app, Method::GET, "/", None, false, Vec::new()).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND.as_u16());
    assert_eq!(answer.content_type, WIRE_HTML);
    assert!(answer.body.is_empty());
}

/// The OPTIONS branch runs before any handler and answers every path with
/// the three watched headers on an empty 200 (`BaseHttpServer.cs` 622–639).
/// The recording runs it on `/map` only; the rule is any path.
#[tokio::test]
async fn options_answers_the_cors_trio_on_any_path() {
    let dir = TempDir::new("ferroan-q30-options");
    let app = http_on(dir.path().join("maptiles"));
    let answer = send(&app, Method::OPTIONS, "/whatever", None, false, Vec::new()).await;
    assert_eq!(answer.status, StatusCode::OK.as_u16());
    assert_eq!(
        answer
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .as_deref(),
        Some("*")
    );
    assert_eq!(
        answer
            .header(header::ACCESS_CONTROL_ALLOW_METHODS)
            .as_deref(),
        Some("GET, POST, DELETE, PUT, OPTIONS")
    );
    assert_eq!(
        answer
            .header(header::ACCESS_CONTROL_ALLOW_HEADERS)
            .as_deref(),
        Some("Content-Type")
    );
    assert_eq!(answer.content_type, WIRE_HTML);
    assert!(answer.body.is_empty());
}

/// The simple handlers match their exact path on any method, before the
/// stream match — the recorded "get /map exact" step shows it for a GET. A
/// HEAD carries no body, lands in the add handler with no fields, and the
/// handler answers the same missing-X "Bad request." document as a bodyless
/// GET. The wire then carries the document's length and no body: axum removes
/// a HEAD response's body at the router level and keeps the content-length it
/// set first (axum 0.8.9 `routing/route.rs`), which is what RFC 9110's HEAD
/// response requires. The pin's own HEAD behaviour is unrecorded.
#[tokio::test]
async fn head_map_lands_in_the_add_handler() {
    let dir = TempDir::new("ferroan-q30-head");
    let app = http_on(dir.path().join("maptiles"));
    let answer = send(&app, Method::HEAD, "/map", None, false, Vec::new()).await;
    assert_eq!(answer.status, StatusCode::OK.as_u16());
    assert_eq!(answer.content_type, WIRE_HTML);
    assert_eq!(
        answer.header(header::CONTENT_LENGTH).as_deref(),
        Some("110"),
        "the handler ran and set the Bad request document's length"
    );
    assert!(answer.body.is_empty(), "the HEAD wire carries no body");
}

/// `DisallowLlHttpRequest` (added by `ServiceAuth.Create` whenever
/// `AllowllHTTPRequestIn` is off, the default): the shard header alone is the
/// refusal, the status is the only thing the handler sets, and the response
/// keeps the server's default content type (`SimpleStreamHandler.cs` 74–110).
/// The recording shows it on the add connector; the remove connector carries
/// the same auth, and the get handler registers none.
#[tokio::test]
async fn the_shard_header_gates_the_remove_connector() {
    let dir = TempDir::new("ferroan-q30-shard-remove");
    let app = http_on(dir.path().join("maptiles"));
    let answer = send(
        &app,
        Method::POST,
        "/removemap",
        Some("application/x-www-form-urlencoded"),
        true,
        b"X=31&Y=31".to_vec(),
    )
    .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN.as_u16());
    assert_eq!(answer.content_type, WIRE_HTML);
    assert!(answer.body.is_empty(), "the refusal carries no body");
}

/// The get handler registers no auth, so the shard header does not gate it:
/// the request runs the full handler and answers the water tile for a missing
/// file, image/jpeg and all.
#[tokio::test]
async fn the_shard_header_does_not_gate_the_get_handler() {
    let dir = TempDir::new("ferroan-q30-shard-get");
    let app = http_on(dir.path().join("maptiles"));
    let answer = send(
        &app,
        Method::GET,
        &format!("/map/{ZERO}/map-1-9-9-objects.jpg"),
        None,
        true,
        Vec::new(),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK.as_u16());
    assert_eq!(answer.content_type, "image/jpeg");
    assert_eq!(answer.body, read_fixture("water.jpg"));
}

/// The pin reads the form through a `StreamReader`, which drops a leading
/// UTF-8 BOM; the port strips it the same way, so a BOM-prefixed upload is
/// the upload without it: the recorded Success document, and the tile on
/// disk under the coordinate the fields name.
#[tokio::test]
async fn a_bom_prefixed_body_adds_the_tile() {
    let dir = TempDir::new("ferroan-q30-bom");
    let tiles = dir.path().join("maptiles");
    let app = http_on(tiles.clone());
    let encoded = STANDARD.encode(read_fixture("inputs/tile-a.jpg"));
    let mut body = vec![0xEF, 0xBB, 0xBF];
    body.extend_from_slice(
        format!(
            "X=31&Y=31&DATA={}",
            encoded
                .replace('+', "%2B")
                .replace('/', "%2F")
                .replace('=', "%3D")
        )
        .as_bytes(),
    );
    let answer = send(
        &app,
        Method::POST,
        "/map",
        Some("application/x-www-form-urlencoded"),
        false,
        body,
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK.as_u16());
    assert_eq!(answer.content_type, WIRE_HTML);
    assert_eq!(answer.body, SUCCESS);
    assert!(
        tiles.join(ZERO).join("map-1-31-31-objects.jpg").is_file(),
        "the BOM-prefixed upload did not land"
    );
}

/// `mapimage.tile-file-bytes`: the pin reads a served tile file of any size;
/// the port caps the file it will read back at 8,000,000 bytes and answers
/// the missing-tile fallback — the recorded water document as image/jpeg —
/// with the readout.
#[tokio::test]
async fn a_served_file_past_the_size_cap_answers_the_water() {
    let dir = TempDir::new("ferroan-q30-tile-file-bytes");
    let tiles = dir.path().join("maptiles");
    let app = http_on(tiles.clone());
    let scope_folder = tiles.join(ZERO);
    std::fs::create_dir_all(&scope_folder).expect("the folder builds");
    std::fs::write(
        scope_folder.join("map-1-0-0-objects.jpg"),
        vec![0u8; 8_000_001],
    )
    .expect("the oversized file writes");
    let answer = send(
        &app,
        Method::GET,
        &format!("/map/{ZERO}/map-1-0-0-objects.jpg"),
        None,
        false,
        Vec::new(),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK.as_u16());
    assert_eq!(answer.content_type, "image/jpeg");
    assert_eq!(answer.body, read_fixture("water.jpg"));
    assert!(
        ferroan_diag::metrics().contains("mapimage.tile-file-bytes"),
        "the refusal left its readout"
    );
}

/// The refusals one limit id has reported, read from the metric the
/// diagnostics helper exports. A count rather than a presence check, so a
/// test can hold one case to leaving no readout and the next to leaving one.
fn limit_hits(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// The `FF D8 FF` signature followed by `markers` standalone `0x01` segments.
/// Every standalone marker costs the walk one iteration and one byte of the
/// file, so this is the smallest shape that reaches an iteration cap.
fn marker_file(markers: usize) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8, 0xFF];
    out.extend(vec![0x01; markers]);
    out
}

/// `mapimage.marker-segments`: the header walk carries an iteration cap the
/// pin does not — the pin hands the stream to Skia's `DecodeBounds` — and the
/// walk that reaches it reports. Both sides of the cap answer the recorded
/// water document as `image/jpeg` over the served path, the answer an
/// unreadable file gets at the pin, so the readout is the only thing that
/// tells a capped walk apart from a header carrying no frame at all. The cap
/// is written here rather than read from the code, which keeps the value
/// `docs/limits/mapimage.marker-segments.md` states under test: raising it
/// reddens the second half, lowering it the first.
#[tokio::test]
async fn a_walk_past_the_marker_cap_answers_the_water_with_the_readout() {
    /// The cap the limits row states for `mapimage.marker-segments`.
    const MARKER_CAP: usize = 4096;

    let dir = TempDir::new("ferroan-q30-marker-segments");
    let tiles = dir.path().join("maptiles");
    let app = http_on(tiles.clone());
    let scope_folder = tiles.join(ZERO);
    std::fs::create_dir_all(&scope_folder).expect("the folder builds");
    let planted = scope_folder.join("map-1-0-0-objects.jpg");

    // One marker short: the walk ends at end of file, which is the pin's own
    // silent answer and carries no readout.
    std::fs::write(&planted, marker_file(MARKER_CAP - 1)).expect("the file writes");
    let before = limit_hits("mapimage.marker-segments");
    let answer = send(
        &app,
        Method::GET,
        &format!("/map/{ZERO}/map-1-0-0-objects.jpg"),
        None,
        false,
        Vec::new(),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK.as_u16());
    assert_eq!(answer.content_type, "image/jpeg");
    assert_eq!(answer.body, read_fixture("water.jpg"));
    assert_eq!(
        limit_hits("mapimage.marker-segments"),
        before,
        "the walk ended at end of file, not at the cap, and left no readout"
    );

    // One past: the cap stops the walk, the answer is the same water tile,
    // and this bound's readout arrives beside it.
    std::fs::write(&planted, marker_file(MARKER_CAP)).expect("the file writes");
    let answer = send(
        &app,
        Method::GET,
        &format!("/map/{ZERO}/map-1-0-0-objects.jpg"),
        None,
        false,
        Vec::new(),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK.as_u16());
    assert_eq!(answer.content_type, "image/jpeg");
    assert_eq!(answer.body, read_fixture("water.jpg"));
    assert!(
        limit_hits("mapimage.marker-segments") > before,
        "the capped walk left its readout, got: {}",
        ferroan_diag::metrics()
    );
}

/// A name never becomes a path without a check, at the HTTP level too: the
/// literal dot segments of `/map/<scope>/../../etc/passwd` reach the handler
/// as the third segment `..`, the name check refuses it (`mapimage.get-file-name`)
/// and the request answers the water tile — the same answer the pin gives,
/// whose `Path.Combine` walks out of the folder and finds no JPEG to serve.
/// The recorded traversal steps collapsed their dot segments client-side, so
/// the wire never carried them to the pin; this one does.
#[tokio::test]
async fn literal_dot_dot_segments_never_leave_the_tiles_folder() {
    let dir = TempDir::new("ferroan-q30-dot-dot");
    let app = http_on(dir.path().join("maptiles"));
    let answer = send(
        &app,
        Method::GET,
        &format!("/map/{ZERO}/../../etc/passwd"),
        None,
        false,
        Vec::new(),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK.as_u16());
    assert_eq!(answer.content_type, "image/jpeg");
    assert_eq!(answer.body, read_fixture("water.jpg"));
    assert!(
        ferroan_diag::metrics().contains("mapimage.get-file-name"),
        "the refusal left its readout"
    );
}

/// Drives `MapImageHttp::open` with one refusal-shaped ini and answers the
/// `MapImageError::Config` text, so each start refusal the README states is
/// pinned by the text it carries rather than by its shape alone.
async fn open_refusal(ini: &str) -> String {
    let config = Config::parse(ini).expect("the ini parses");
    match MapImageHttp::open(&config, 8002, None).await {
        Ok(_) => panic!("the refusal-shaped ini opened the start"),
        Err(MapImageError::Config(text)) => text,
    }
}

/// The section check runs before every other refusal: an ini without
/// `[MapImageService]` refuses the start with the pin's section-missing
/// text, whatever else it carries.
#[tokio::test]
async fn the_section_absent_ini_refuses_the_start() {
    let text = open_refusal("[Network]\nport=8002\n").await;
    assert_eq!(text, "No section MapImageService in config file");
}

/// `open` requires the section's `LocalServiceModule` — the pin loads the
/// service from it, this build serves it in-process — and an ini whose
/// section carries other keys but not that one refuses the start.
#[tokio::test]
async fn the_missing_local_service_module_refuses_the_start() {
    let text = open_refusal("[MapImageService]\nTilesStoragePath=maptiles\n").await;
    assert_eq!(text, "No LocalServiceModule in config file");
}

/// `HasProxy` is read under the pin's `GetBoolean` rule, whose throw fails
/// the connector's load on an unparseable value even though the stored flag
/// is never read afterwards (`docs/found/Q30.md`); the port refuses the
/// start the same way, with the parser's own text.
#[tokio::test]
async fn the_unparseable_has_proxy_refuses_the_start() {
    let text = open_refusal(
        "[MapImageService]\nLocalServiceModule=OpenSim.Services.MapImageService.dll:MapImageService\nHasProxy=perhaps\n",
    )
    .await;
    assert_eq!(text, "MapImageService HasProxy is not a boolean");
}

/// `ServiceAuth.Create` refuses `BasicHttpAuthentication`, which this build
/// does not implement (`connector::require_no_auth` over `[Network]` then
/// the section); the ini that sets it in the service section refuses the
/// start with that text.
#[tokio::test]
async fn the_basic_auth_type_refuses_the_start() {
    let text = open_refusal(
        "[MapImageService]\nLocalServiceModule=OpenSim.Services.MapImageService.dll:MapImageService\nAuthType=BasicHttpAuthentication\n",
    )
    .await;
    assert_eq!(text, "AuthType BasicHttpAuthentication is not implemented");
}

/// The `GridService` key turns the region check on and needs the process's
/// grid handle, which Robust stashes from its own grid block; an ini that
/// asks for the check without the handle refuses the start. The control
/// carries the same ini with the handle: it opens, so the refusal is the
/// missing handle and not the key.
#[tokio::test]
async fn the_grid_service_key_without_a_handle_refuses_the_start() {
    const INI: &str = "[MapImageService]\nLocalServiceModule=OpenSim.Services.MapImageService.dll:MapImageService\nGridService=OpenSim.Services.GridService.dll:GridService\n";
    let text = open_refusal(INI).await;
    assert_eq!(
        text,
        "the map image grid check needs the GridService service in this process"
    );
    let config = Config::parse(INI).expect("the ini parses");
    let store: Arc<dyn RegionStore> = Arc::new(NullRegionData::local());
    let grid = Arc::new(GridService::<dyn RegionStore, SystemClock>::new(
        store,
        Arc::new(SystemClock),
        GridSettings::default(),
        Vec::new(),
    ));
    let opened = MapImageHttp::open(&config, 8002, Some(grid))
        .await
        .expect("the same ini with the grid handle opens");
    drop(opened);
}
