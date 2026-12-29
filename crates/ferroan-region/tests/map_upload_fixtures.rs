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

/// The tile the row's acceptance names, and the parameters the pin's map image
/// service is measured with. Both are committed: `tools/http-oracle` reads them
/// at `map-generate` and recomputes them at `map-verify`, and the tests below
/// hold them to what the production worker draws and posts.
fn tiles_dir() -> PathBuf {
    fixture_dir().join("tiles")
}

fn tile_input() -> Value {
    let path = tiles_dir().join("ferroan-prim-256.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "{}: the tile input is not readable: {error}",
            path.display()
        )
    }))
    .unwrap_or_else(|error| panic!("the tile input is not JSON: {error}"))
}

fn committed_tile() -> Vec<u8> {
    let path = tiles_dir().join("ferroan-prim-256.jpg");
    std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "{}: the committed tile is not readable: {error}",
            path.display()
        )
    })
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The bitmap [`ferroan_region::map_upload::upload_region_tile`] draws for the
/// evidence frame, the same drawing with no prims as the control, and the prims
/// the first was drawn from.
async fn drawn_pair() -> (
    ferroan_modules::Bitmap,
    ferroan_modules::Bitmap,
    Vec<ferroan_modules::Prim>,
) {
    let frame = ferroan_region::map_upload::evidence_frame()
        .expect("a region with a heightmap starts a frame");
    let pending = frame
        .map_tile_snapshot()
        .expect("the frame answers a reading");
    let snapshot = pending
        .wait()
        .await
        .expect("the frame thread answers")
        .expect("a region with a heightmap draws a tile");
    let prims = snapshot.prims.clone();
    let colours = ferroan_modules::MapColours::defaults();
    let with = ferroan_modules::create_map_tile(
        &snapshot.terrain,
        false,
        &colours,
        &|_id: uuid::Uuid| Ok(None),
        &snapshot.prims,
        snapshot.region_size,
    )
    .expect("the evidence region draws");
    let without = ferroan_modules::create_map_tile(
        &snapshot.terrain,
        false,
        &colours,
        &|_id: uuid::Uuid| Ok(None),
        &[],
        snapshot.region_size,
    )
    .expect("the same region without its prim draws");
    frame.stop();
    (with, without, prims)
}

/// The dot colour the pin draws a prim in: the inverse of its default texture's
/// RGBA, `MapImageModule.cs` 335–352, which `crates/ferroan-modules`'
/// `prim_pass::dot_colour` carries. Derived here from the scene's own texture and
/// not read out of the drawing, so a census at this colour compares two
/// independent runs of the same rule and not one against itself.
fn dot_colour(texture: [f32; 4]) -> [u8; 3] {
    let mut out = [0u8; 3];
    for (index, channel) in texture.iter().take(3).enumerate() {
        // The pin's cast saturates in both directions on .NET 9 x64, which is
        // Rust's own `as`, and its subtraction is unchecked.
        out[index] = 255i32.wrapping_sub((*channel * 255.0) as i32) as u8;
    }
    out
}

/// How many pixels of `bitmap` are within `tolerance` per channel of `colour`,
/// and the box they fill.
fn census(
    bitmap: &ferroan_modules::Bitmap,
    colour: [u8; 3],
    tolerance: u8,
) -> (usize, Option<[i32; 4]>) {
    let within = |channel: u8, wanted: u8| {
        (i32::from(channel) - i32::from(wanted)).unsigned_abs() <= u32::from(tolerance)
    };
    let mut count = 0_usize;
    let mut bounds = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in 0..bitmap.height() {
        for x in 0..bitmap.width() {
            let Some(pixel) = bitmap.get_pixel(x, y) else {
                continue;
            };
            let near = within(pixel.red, colour[0])
                && within(pixel.green, colour[1])
                && within(pixel.blue, colour[2]);
            if near {
                count += 1;
                bounds.0 = bounds.0.min(x);
                bounds.1 = bounds.1.min(y);
                bounds.2 = bounds.2.max(x);
                bounds.3 = bounds.3.max(y);
            }
        }
    }
    (
        count,
        (count > 0).then_some([bounds.0, bounds.1, bounds.2, bounds.3]),
    )
}

/// The first half of the row's acceptance, on the drawing itself: **the tile
/// posted for the scene in P5.58 includes that visible prim.** The census runs
/// at tolerance 0, on the bitmap before any encode, so every pixel counted is a
/// pixel the prim was painted at its dot colour exactly and not a blend of it
/// with the water underneath. The control is the same scene with no prims, so
/// what is counted is the prim's whole contribution and not a colour the terrain
/// also reaches.
///
/// `the_worker_posts_the_tile_the_fixture_commits` below proves the bytes the
/// worker posts are the encode of this bitmap, and the oracle's census of the
/// decoded bytes is compared against this one's box, so the two halves of the
/// acceptance are the same block of pixels and not two claims about one.
#[tokio::test]
async fn the_drawn_tile_carries_the_visible_prim() {
    let (with, without, prims) = drawn_pair().await;
    assert_eq!(prims.len(), 1, "the evidence scene carries one prim");
    let colour = dot_colour(
        prims[0]
            .texture_rgba
            .expect("the prim carries a default texture"),
    );
    let (count, bounds) = census(&with, colour, 0);
    let (control, _) = census(&without, colour, 0);
    assert!(
        count > 0,
        "the drawn tile carries no pixel of the prim's dot colour {colour:?}"
    );
    assert_eq!(
        control, 0,
        "the terrain alone carries {} pixels of the prim's dot colour",
        control
    );
    // Solid: every pixel in the box is the dot colour, so the box is the prim's
    // whole projected volume and not its outline.
    let bounds = bounds.expect("a census with a count has a box");
    let area = usize::try_from((bounds[2] - bounds[0] + 1) * (bounds[3] - bounds[1] + 1))
        .expect("the box fits a usize");
    assert_eq!(count, area, "the prim's block is not solid");
}

/// The binding between the drawing and the fixture: **the bytes the production
/// worker posts are the bytes the oracle is given.** `upload_region_tile` is the
/// entry point the worker's own drawing runs, over a real frame on its own
/// thread (D6) and a real socket, and the tile is recovered from the post's `DATA`
/// term the way the pin's `ServerUtils.ParseQueryString` recovers it — through
/// Ferroan's own `url_decode`, which is the port of that method — so this compares
/// what went out on the wire and not a buffer the test encoded itself.
#[tokio::test]
async fn the_worker_posts_the_tile_the_fixture_commits() {
    let input = tile_input();
    let committed = committed_tile();
    let (port, task, seen) = responder(
        200,
        "<ServerResponse><Result>success</Result><Message>OK</Message></ServerResponse>".to_owned(),
    )
    .await;
    let client = MapUploadClient::new(&format!("http://127.0.0.1:{port}"), None).expect("a client");
    let frame = ferroan_region::map_upload::evidence_frame()
        .expect("a region with a heightmap starts a frame");
    let report = ferroan_region::map_upload::upload_region_tile(&frame, &client)
        .await
        .expect("the evidence region uploads");
    task.abort();
    frame.stop();
    assert_eq!(
        (
            report.uploaded,
            report.cells,
            report.subtiles,
            report.aborted
        ),
        (1, 1, 0, false),
        "one 256 m cell, posted and accepted, nothing aborted"
    );
    let bodies = seen.lock().unwrap();
    assert_eq!(bodies.len(), 1, "the region posted exactly one tile");
    let data = bodies[0]
        .body
        .split("&DATA=")
        .nth(1)
        .expect("the post carries a DATA term")
        .split('&')
        .next()
        .expect("the DATA term");
    let posted = base64::engine::general_purpose::STANDARD
        .decode(ferroan_http::url_decode(data))
        .expect("the DATA term is base64");
    assert_eq!(
        posted, committed,
        "what the worker posts is not the tile the fixture commits"
    );
    assert_eq!(
        digest(&posted),
        field(&input, &["tile_sha256"], "the tile input"),
        "the committed tile is not the tile the input names"
    );
    assert_eq!(
        posted.len() as u64,
        input["tile_length"]
            .as_u64()
            .expect("the input carries the tile's length"),
        "the committed tile's length is not what the worker posted"
    );
}

/// The second half of the row's acceptance, read out of what the pin's own map
/// image service answered: **a fetch of that tile from the map service returns
/// it.** The service is the pin's `MapImageService`, not the region connector
/// whose `GetMapTile` throws, and the tile is the one above, so neither end is a
/// Ferroan round trip.
///
/// Three things carry the assertion. `missing.is_water_jpeg` is the control: a
/// fetch of a file no tile was posted under answers the ocean `WaterJPEG`
/// byte for byte, so a service that answered water for everything would fail
/// `fetch.is_water_jpeg` and pass nothing else. `pixels.posted.bounds` and
/// `pixels.fetched.bounds` are the same block measured by two decoders — Rust's
/// `tiny-skia` bitmap on the left and the pin's SkiaSharp on a JPEG the pin
/// re-encoded at quality 80 on the right — and the counts are the pin's own, so
/// the prim is shown to be in the bytes that came back and not only in the bytes
/// that went out.
///
/// The recording carries values this test does not re-read. `water.sha256`,
/// `fetch.length` and `fetch.sha256` name bytes the Rust side never holds, and
/// the two counts are read as "the decoder found the prim" and not as the
/// recorded number. Those belong to `cargo xtask http map-verify`, which
/// recomputes every file in the folder byte for byte from the pin; this test's
/// half is the binding between the recording and the frame Ferroan draws and the
/// worker posts.
#[tokio::test]
async fn the_pin_map_service_returns_the_posted_tile_and_not_the_ocean() {
    let path = fixture_dir().join("service/round-trip.json");
    let recorded: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("{}: the recording is not readable: {error}", path.display())
        }))
        .unwrap_or_else(|error| panic!("the recording is not JSON: {error}"));
    let input = tile_input();
    let committed = committed_tile();

    assert_eq!(
        recorded["revision"].as_str(),
        Some(ferroan_http::REFERENCE_TRANQUILLITY_REVISION),
        "the recording was not made at the pin this port claims"
    );
    assert_eq!(
        field(&recorded, &["input", "sha256"], "the recording"),
        digest(&committed),
        "the recording is not of the tile the fixture commits"
    );
    assert_eq!(
        recorded["input"]["length"].as_u64(),
        Some(committed.len() as u64),
        "the recording's tile is not the length of the tile the fixture commits"
    );

    // The service took the tile: `AddMapTile` 97–151 refuses a body that is not
    // an image, a J2K, or a 256 by 256 bitmap, and sets `reason` when it does.
    assert_eq!(
        recorded["add"]["accepted"].as_bool(),
        Some(true),
        "the pin's service refused the tile"
    );
    assert_eq!(
        field(&recorded, &["add", "reason"], "the recording"),
        "",
        "the pin's service refused the tile and said why"
    );
    assert_eq!(
        recorded["input"]["decoded"],
        serde_json::json!([256, 256]),
        "the tile is not the 256 by 256 bitmap the service insists on at 116"
    );

    // The fetch. `.jpg` is `Path.GetExtension` of the file the service wrote
    // (246–249), lower-cased at 184.
    assert_eq!(
        field(&recorded, &["fetch", "format"], "the recording"),
        ".jpg",
        "the service answered a format other than the one it writes"
    );
    assert!(
        !recorded["fetch"]["is_water_jpeg"]
            .as_bool()
            .expect("a bool"),
        "the fetch answered the ocean image rather than the tile"
    );
    assert_eq!(
        recorded["fetch"]["decoded"],
        serde_json::json!([256, 256]),
        "what came back is not a 256 by 256 bitmap"
    );
    // The control: a file no tile was posted under answers `WaterJPEG`, so the
    // assertion above is not one a service that answers water always would pass.
    assert!(
        recorded["missing"]["is_water_jpeg"]
            .as_bool()
            .expect("a bool"),
        "a fetch of a file that was never posted did not answer the ocean image, so the control is not the control"
    );

    // The prim, in the bytes that came back.
    let tolerance = input["tolerance"]
        .as_u64()
        .expect("the input carries the tolerance") as u8;
    let declared: Vec<u64> = input["prim_colour"]
        .as_array()
        .expect("the input carries the prim's colour")
        .iter()
        .map(|channel| channel.as_u64().expect("a channel"))
        .collect();
    let (with, _, prims) = drawn_pair().await;
    let colour = dot_colour(
        prims[0]
            .texture_rgba
            .expect("the prim carries a default texture"),
    );
    assert_eq!(
        declared,
        vec![
            u64::from(colour[0]),
            u64::from(colour[1]),
            u64::from(colour[2])
        ],
        "the recording measures a prim colour the evidence scene does not draw"
    );
    let measured = census(&with, colour, tolerance)
        .1
        .expect("the drawn block has a box");
    let posted = recorded["pixels"]["posted"]["bounds"]
        .as_array()
        .unwrap_or_else(|| panic!("the recording carries no posted box"));
    let fetched = recorded["pixels"]["fetched"]["bounds"]
        .as_array()
        .unwrap_or_else(|| panic!("the recording carries no fetched box"));
    let numbers = |values: &[Value]| -> [i32; 4] {
        values
            .iter()
            .map(|value| value.as_i64().expect("a coordinate") as i32)
            .collect::<Vec<i32>>()
            .try_into()
            .expect("four coordinates")
    };
    assert!(
        recorded["pixels"]["posted"]["count"]
            .as_u64()
            .expect("a count")
            > 0,
        "the pin's decoder found no prim in the tile it was posted"
    );
    assert!(
        recorded["pixels"]["fetched"]["count"]
            .as_u64()
            .expect("a count")
            > 0,
        "the pin's decoder found no prim in the tile it handed back"
    );
    assert_eq!(
        numbers(posted),
        numbers(fetched),
        "the block the service handed back is not the block it was posted"
    );
    assert_eq!(
        numbers(posted),
        measured,
        "the pin's decoder and Rust's disagree about where the prim is"
    );
}

/// Writes the committed tile and its input.
///
/// Ignored, and run on purpose:
/// `cargo test -p ferroan-region --test map_upload_fixtures write_the_committed_tile_input -- --ignored`,
/// then `cargo xtask http map-generate`. The two tests above hold the pair to
/// what the production worker draws and posts, so a scene that changed without
/// this running fails them rather than quietly recording a round trip of a tile
/// nothing posts.
///
/// The tolerance is 24 per channel and is measured, not chosen: the pin re-encodes
/// every tile it accepts at quality 80 (`AddMapTile` 124), and at 24 the block the
/// service hands back fills the same box as the block it was posted, while at 16
/// it does not. [docs/found/Q675.md](../../../docs/found/Q675.md) carries the
/// sweep.
#[tokio::test]
#[ignore = "writes a tracked fixture; run it on purpose"]
async fn write_the_committed_tile_input() {
    const TOLERANCE: u8 = 24;
    let (with, _without, prims) = drawn_pair().await;
    let colour = dot_colour(
        prims[0]
            .texture_rgba
            .expect("the prim carries a default texture"),
    );
    let (count, _) = census(&with, colour, 0);
    assert!(
        count > 0,
        "the evidence scene draws no visible prim, so there is nothing to commit"
    );
    let tile = ferroan_modules::encode_jpeg(&with, ferroan_region::map_upload::JPEG_QUALITY)
        .expect("the encode");
    let input = serde_json::json!({
        "tile_length": tile.len(),
        "tile_sha256": digest(&tile),
        "prim_colour": [colour[0], colour[1], colour[2]],
        "tolerance": TOLERANCE,
    });
    std::fs::create_dir_all(tiles_dir()).expect("the tiles folder");
    std::fs::write(tiles_dir().join("ferroan-prim-256.jpg"), &tile).expect("the tile");
    let mut text = serde_json::to_string_pretty(&input).expect("the input serialises");
    text.push('\n');
    std::fs::write(tiles_dir().join("ferroan-prim-256.json"), text).expect("the input");
}
