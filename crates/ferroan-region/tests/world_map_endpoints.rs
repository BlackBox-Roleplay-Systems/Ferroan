// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The world map's two HTTP surfaces, driven over a real listener.
//!
//! Both are wired the way `serve` wires them and no other way: the `MapLayer`
//! capability goes through [`CapsRegistry::with_grants`] over the grant set
//! [`caps_policy::cap_grants`] builds, an agent is registered against it, the
//! seed answers the URL a viewer then posts to, and the body is compared with
//! the bytes the pinned `LLSDHelpers.SerialiseLLSDReply` wrote
//! (`fixtures/world-map/layer.json`). The `regionImage` method goes through the
//! `/index.php` route `RegionImage::routes` builds, against a stand-in asset
//! service that counts its reads.
//!
//! Every value asserted here is read back from that recording, which
//! `tools/world-map-oracle` writes from the pinned code; the pin's files are
//! named in the test that uses them.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::IntoResponse;
use axum::routing::get;
use base64::Engine;
use ferroan_client::CapsRegistry;
use ferroan_llsd::from_xml;
use ferroan_region::caps_policy;
use ferroan_region::remote_asset::AssetClient;
use ferroan_region::world_map::{
    INDEX_PHP_PATH, MAP_LAYER_CAP, RegionImage, map_layer_service, region_image_method,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use uuid::Uuid;

/// A JPEG start-of-image marker and enough of a header to be one. The bytes are
/// never decoded here: `IsJpeg` (`WorldMapModule.cs` 1242-1245) reads only the
/// first three, and the handler sends the buffer as it stored it (1180-1184).
const JPEG: &[u8] = &[
    0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
    0x00, 0x01, 0x00, 0x00,
];

/// A JPEG 2000 codestream start. The pin decodes a real codestream and
/// re-encodes it at quality 95 (1185-1209); Ferroan has neither CoreJ2K nor
/// Skia and answers the 404 instead, which `docs/found/Q646.md` records. Six
/// bytes are not a codestream the decoder can finish, so this shape is the
/// 404 on both sides; the divergence is a tile that really decodes.
const J2K: &[u8] = &[0xFF, 0x4F, 0xFF, 0x51, 0x00, 0x2C, 0x00, 0x00];

fn fixture(name: &str) -> Value {
    let path = fixture_path(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures/world-map")
        .join(name)
}

/// The recording is what the pinned oracle wrote at Pin10: its digest is the
/// SHA-256 of the file's own bytes, in the repository's format.
#[test]
fn the_layer_recording_is_what_the_pin_wrote() {
    let path = fixture_path("layer.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let recorded = std::fs::read_to_string(fixture_path("layer-digest.txt"))
        .unwrap_or_else(|error| panic!("layer-digest.txt: {error}"));
    assert_eq!(
        recorded.trim(),
        digest,
        "fixtures/world-map/layer.json is not the file the pinned oracle wrote"
    );
    let revision = fixture("layer.json")["revision"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        revision.starts_with("7dbaf74dd6"),
        "the recording is from {revision}, not from Pin10"
    );
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client")
}

/// Count the refusals one limit id has reported, read from the registry
/// [`ferroan_diag::refuse`] writes into and [`ferroan_diag::metrics`] renders.
/// Zero when the registry carries no such row, which is its state before any
/// call has crossed that bound.
///
/// A caller compares two reads rather than asserting one value: the registry is
/// process-wide and every test in this binary shares it, so a delta is the claim
/// that survives a concurrent refusal while an exact count is not. The same
/// helper is in `crates/ferroan-region/src/grid.rs` and
/// `crates/ferroan-region/src/experience.rs`.
fn limit_refusals(limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    for line in ferroan_diag::metrics().lines() {
        if let Some(count) = line.strip_prefix(&prefix) {
            return count
                .trim()
                .parse()
                .unwrap_or_else(|error| panic!("the {limit} counter did not parse: {error}"));
        }
    }
    0
}

/// The region server ini the grants and the routes are built from, with the
/// world map's four keys left at their shipped defaults.
fn config() -> ferroan_config::Config {
    ferroan_config::Config::parse(
        "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
         [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
         [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
         [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
         [Map]\nGenerateMaptiles=false\n",
    )
    .expect("config")
}

/// Binds an ephemeral loopback port and returns its base URL and the listener,
/// so a registry can be built over the URL it will be served on: the granted
/// cap URLs are built from the base at registration time.
async fn bind() -> (String, TcpListener) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("port").port();
    (format!("http://127.0.0.1:{port}"), listener)
}

async fn serve(app: Router) -> String {
    let (base, listener) = bind().await;
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    base
}

/// `WorldMapModule.OnRegisterCaps` (272) registers `MapLayer` on every agent's
/// cap set at a random path. The grant comes from the same `cap_grants` the
/// region builds, the path from the same registry, and the body from the same
/// pinned serializer the recording holds: a viewer asks for the name at the
/// seed, is answered with its URL, and posts to it.
#[tokio::test]
async fn the_map_layer_cap_answers_a_post_with_the_pinned_layer() {
    let config = config();
    let grants = caps_policy::cap_grants(&config).expect("grants");
    assert!(
        grants.contains(MAP_LAYER_CAP),
        "cap_grants does not grant MapLayer, so no seed would answer the name"
    );

    let agent = Uuid::parse_str("11111111-2222-3333-4444-555555555555").expect("agent");
    let (base, listener) = bind().await;
    let registry =
        CapsRegistry::with_grants(&base, grants, Some(map_layer_service())).expect("registry");
    registry
        .register_agent("/CAPS/q646test0000/", agent)
        .expect("register");
    tokio::spawn(async move {
        axum::serve(listener, registry.router())
            .await
            .expect("serve");
    });

    // The seed answers a name only when the client asked for it, with the URL
    // the registry allocated for it (`caps.rs` 835-860).
    let http = client();
    let seed = http
        .post(format!("{base}/CAPS/q646test0000/"))
        .header(CONTENT_TYPE, "application/llsd+xml")
        .body("<llsd><array><string>MapLayer</string></array></llsd>")
        .send()
        .await
        .expect("seed");
    assert_eq!(seed.status(), StatusCode::OK);
    let bytes = seed.bytes().await.expect("seed body");
    let parsed = from_xml(&bytes).expect("seed llsd");
    let url = parsed.get(MAP_LAYER_CAP).to_osd_string();
    assert!(
        url.starts_with(&format!("{base}/")),
        "the granted URL {url:?} is not on this region's listener"
    );
    assert!(
        url.len() > base.len() + "/CAPS/".len(),
        "the granted URL {url:?} carries no random path"
    );

    // 291-294: a POST is the 200 with the serialized layer. The handler names no
    // content type, so the pin's writer falls back to
    // `HttpResponse.DefaultContentType` (10, used at 262).
    let posted = http
        .post(&url)
        .body(String::new())
        .send()
        .await
        .expect("post");
    let status = posted.status();
    let content_type = posted.headers()[CONTENT_TYPE].to_owned();
    let body = posted.bytes().await.expect("body");

    // Every expected value below is read back from the recording. None is
    // compared with what this port builds: `map_layer_reply` is what
    // `map_layer_service` answers with, so an assertion against it could only
    // fail if the transport mangled bytes, and the content type is read off the
    // recording rather than typed here for the same reason.
    let recorded = fixture("layer.json");
    let verbs = recorded["map_layer"]["verbs"].as_array().expect("verbs");
    let verb = verbs
        .iter()
        .find(|row| row["verb"] == Value::String("POST".to_owned()))
        .expect("no POST row");
    assert_eq!(verb["status"].as_i64(), Some(200));
    assert_eq!(status, StatusCode::OK);
    assert!(verb["content_type_set"].is_null());
    assert_eq!(
        content_type,
        verb["default_content_type"]
            .as_str()
            .expect("the recorded default content type"),
        "the pin's writer sends the default content type beside the body"
    );
    assert_eq!(
        verb["body"].as_str().expect("body").as_bytes(),
        body.as_ref(),
        "Ferroan's MapLayer body is not the bytes the pinned serializer wrote"
    );
    assert_eq!(
        verb["body_sha256"].as_str().expect("digest"),
        format!("{:x}", Sha256::digest(&body)),
        "the recorded digest is not the body's"
    );

    // 286-290: every other verb the recording carries is the 404 with no body.
    // Four rows are not driven here, because the listener answers them before it
    // forwards them or no request line carries them at all;
    // `the_map_layer_handler_refuses_the_verbs_the_listener_never_forwards`
    // drives each through the service and compares it with its own recorded row.
    for row in verbs {
        // The recording's absent-verb row is a JSON null, which no request line
        // carries and which the test below drives through the handler instead.
        let Some(text) = row["verb"].as_str() else {
            assert!(
                row["status"].as_i64() == Some(404),
                "the absent verb is refused"
            );
            continue;
        };
        if text.is_empty() || text == "POST" {
            continue;
        }
        // OPTIONS is the listener's answer and not the handler's, so comparing
        // it here would compare a server against a handler.
        // `BaseHttpServer.cs` 622-637 answers every OPTIONS with 200 and the
        // three CORS headers and returns at 636, ahead of the 704 trim and the
        // 706 handler lookup, and 605 is the only declaration of
        // `HandleRequest` in the pin — no class overrides it. The row is a true
        // fact about `WorldMapModule.cs` 286-290's own `HttpMethod != "POST"`
        // comparison, which `tools/world-map-oracle/LayerCases.cs` 83 witnesses
        // by handing the verb to the handler itself, so the test below compares
        // it with the handler rather than dropping it. The preflight the
        // listener does answer is witnessed on a granted cap URL by
        // `a_granted_path_answers_a_preflight_and_a_trailing_slash`
        // (`tests/simulator_features.rs` 981), against `registered_caps`.
        if text == "OPTIONS" {
            continue;
        }
        let answered = http
            .request(
                reqwest::Method::from_bytes(text.as_bytes()).expect("verb"),
                &url,
            )
            .send()
            .await
            .expect("verb");
        let recorded_status = row["status"].as_u64().expect("status");
        assert_eq!(
            answered.status(),
            StatusCode::from_u16(u16::try_from(recorded_status).expect("a status fits u16"))
                .expect("a recorded status is a valid one"),
            "verb {text:?} did not answer the recorded status"
        );
        assert!(
            answered.bytes().await.expect("body").is_empty(),
            "verb {text:?} answered a body where the pin answers none"
        );
    }

    // The layer itself, read back off the pinned static by the oracle, and the
    // agent data beside it.
    let layer = &recorded["map_layer"]["layer"];
    assert_eq!(layer["left"].as_i64(), Some(0));
    assert_eq!(layer["right"].as_i64(), Some(30_000));
    assert_eq!(layer["top"].as_i64(), Some(30_000));
    assert_eq!(layer["bottom"].as_i64(), Some(0));
    assert_eq!(
        layer["image_id"].as_str(),
        Some("00000000-0000-1111-9999-000000000006")
    );
    assert_eq!(
        recorded["map_layer"]["agent_data"]["flags"].as_i64(),
        Some(0)
    );
}

/// The recorded verb rows whose answer is the handler's own and not the
/// listener's, each driven through the service and compared with its own row.
///
/// Four of them. OPTIONS is the one a client can send: `BaseHttpServer.cs`
/// 622-637 answers every OPTIONS with the preflight and the three CORS headers
/// and returns at 636, ahead of the 704 trim and the 706 handler lookup, and 605
/// is the only declaration of `HandleRequest` in the pin, so no capability
/// server intercepts before it and the handler never sees the verb. The empty
/// verb and the request that carries no method are the two no request line can
/// send at all. The lower-case `post` is a fifth row the listener does answer,
/// with the same 404; it is driven here too, because the comparison at 286-290
/// is ordinal and case-sensitive and that is the fact the row records.
///
/// Every one is a true fact about `WorldMapModule.cs` 286-290's own
/// `HttpMethod != "POST"` comparison, which
/// `tools/world-map-oracle/LayerCases.cs` 83 witnesses by handing each verb to
/// the handler itself. Comparing each with the row the recording took from the
/// pin is what keeps a recorded row asserted; dropping one would leave the
/// pin's comparison checked by nothing but the rows a client can send.
#[tokio::test]
async fn the_map_layer_handler_refuses_the_verbs_the_listener_never_forwards() {
    let (base, listener) = bind().await;
    let grants = caps_policy::cap_grants(&config()).expect("grants");
    let registry =
        CapsRegistry::with_grants(&base, grants, Some(map_layer_service())).expect("registry");
    registry
        .register_agent("/CAPS/q646test0000/", Uuid::nil())
        .expect("register");
    tokio::spawn(async move {
        axum::serve(listener, registry.router())
            .await
            .expect("serve");
    });

    let exchange = |method: &str| ferroan_client::CapExchange {
        name: MAP_LAYER_CAP.to_owned(),
        path: format!("/{}", Uuid::new_v4()),
        method: method.to_owned(),
        query: String::new(),
        range: None,
        body: Vec::new(),
        agent_id: Uuid::nil(),
        peer: None,
    };

    let recorded = fixture("layer.json");
    let verbs = recorded["map_layer"]["verbs"].as_array().expect("verbs");
    // The row a verb belongs to. A row the recording lost is a failure and not
    // an empty comparison, so the loop below cannot run over nothing.
    let row_for = |verb: Option<&str>| {
        verbs
            .iter()
            .find(|row| row["verb"].as_str() == verb)
            .unwrap_or_else(|| panic!("the recording carries no {verb:?} row"))
    };

    let service = map_layer_service();
    for (method, row) in [
        ("OPTIONS", row_for(Some("OPTIONS"))),
        ("", row_for(Some(""))),
        ("", row_for(None)),
        ("post", row_for(Some("post"))),
    ] {
        let recorded_status = row["status"].as_i64().expect("a recorded status");
        let answer = service(exchange(method)).await;
        assert!(
            answer.handled,
            "a matched name takes the no-handler branch, so {method:?} proves nothing"
        );
        assert_eq!(
            answer.status.as_u16(),
            u16::try_from(recorded_status).expect("a recorded status fits a u16"),
            "the handler answered {method:?} with a status the pin's handler does not"
        );
        assert!(
            answer.body.is_empty(),
            "the handler answered {method:?} with a body the pin does not send"
        );
    }

    // An unclaimed name is the chain's miss, not this cap's 404.
    let answer = service(ferroan_client::CapExchange {
        name: "OtherCap".to_owned(),
        ..exchange("POST")
    })
    .await;
    assert!(!answer.handled);
}

/// A region's own map tile, served by the method `AddHandlers` (231-235)
/// registers. The asset service is a stand-in that counts its reads, so a cache
/// hit is observable and the pin's `myMapImageJPEG` (72, 1164-1165) is pinned
/// rather than assumed.
struct Assets {
    base: String,
    reads: Arc<AtomicUsize>,
}

async fn asset_service(body: Option<Vec<u8>>) -> Assets {
    let reads = Arc::new(AtomicUsize::new(0));
    let app = Router::new().route(
        "/assets/{id}",
        get({
            let reads = Arc::clone(&reads);
            move || {
                let reads = Arc::clone(&reads);
                let body = body.clone();
                async move {
                    reads.fetch_add(1, Ordering::SeqCst);
                    match body {
                        None => StatusCode::NOT_FOUND.into_response(),
                        Some(bytes) => {
                            let document = format!(
                                "<AssetBase><Data>{}</Data></AssetBase>",
                                base64::engine::general_purpose::STANDARD.encode(bytes)
                            );
                            (StatusCode::OK, [(CONTENT_TYPE, "text/xml")], document).into_response()
                        }
                    }
                }
            }
        }),
    );
    let base = serve(app).await;
    Assets { base, reads }
}

fn image_for(region: Uuid, tile: Uuid, base: &str) -> Arc<RegionImage> {
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client");
    Arc::new(RegionImage::new(region, tile, AssetClient::new(base, http)))
}

async fn url_for(image: &Arc<RegionImage>) -> String {
    let base = serve(image.routes()).await;
    format!("{base}{INDEX_PHP_PATH}?method={}", image.method())
}

/// `AddHandlers` (231-233) builds the name from the region id's own text with
/// its dashes removed, and the linking grid builds the same name to fetch a
/// region's image (`GatekeeperService.cs` 277-279).
#[test]
fn the_region_image_name_is_the_pins_lower_case_one() {
    let recorded = fixture("layer.json");
    let rows = recorded["region_image"]["method_names"]
        .as_array()
        .expect("method names");
    assert!(
        rows.len() >= 3,
        "the recording carries {} names",
        rows.len()
    );
    for row in rows {
        let id = Uuid::parse_str(row["id"].as_str().expect("id")).expect("id");
        assert_eq!(
            region_image_method(id),
            row["method"].as_str().expect("method"),
            "the name built for {id} is not the one the pin registers"
        );
    }
}

/// The stored JPEG, over a real listener, with every refusal the handler makes.
#[tokio::test]
async fn the_region_image_method_serves_the_stored_jpeg() {
    let region = Uuid::parse_str("a1b2c3d4-e5f6-0718-293a-4b5c6d7e8f90").expect("region");
    let tile = Uuid::parse_str("11111111-2222-3333-4444-555555555555").expect("tile");
    let assets = asset_service(Some(JPEG.to_vec())).await;
    let image = image_for(region, tile, &assets.base);
    let url = url_for(&image).await;
    let http = client();

    // 1233-1236: the JPEG, its content type and the 200.
    let answered = http.get(&url).send().await.expect("get");
    assert_eq!(answered.status(), StatusCode::OK);
    assert_eq!(answered.headers()[CONTENT_TYPE], "image/jpeg");
    let body = answered.bytes().await.expect("body");
    assert_eq!(
        body.as_ref(),
        JPEG,
        "the stored bytes were not sent as they are"
    );
    assert_eq!(assets.reads.load(Ordering::SeqCst), 1);

    // 1164-1165 and 1222-1226: the cached JPEG is sent as it is, so the asset
    // service is read once and not again.
    let again = http.get(&url).send().await.expect("get");
    assert_eq!(again.status(), StatusCode::OK);
    assert_eq!(again.bytes().await.expect("body").as_ref(), JPEG);
    assert_eq!(
        assets.reads.load(Ordering::SeqCst),
        1,
        "the module's one-entry cache did not hold"
    );

    // 1155-1159: a method other than GET is the 404.
    let posted = http.post(&url).send().await.expect("post");
    assert_eq!(posted.status(), StatusCode::NOT_FOUND);
    assert!(posted.bytes().await.expect("body").is_empty());

    // The dispatcher's own cases are driven from the recording in
    // `every_recorded_query_string_answers_what_the_pins_dispatch_decides`.
}

/// Every query string the oracle recorded, driven through the route and compared
/// with what the pin's own dispatch decides for it.
///
/// The recording is the pin's `OSHttpRequest` over the pin's
/// `OSHttpServer.HttpRequest`: `query_string_count` is `QueryString.Count`, the
/// gate at 2305-2309; `has_about_flag` is `QueryFlags.Contains("about")`, the
/// gate at 2310-2314; `has_method` and `method` are
/// `QueryAsDictionary.TryGetValue("method", …)`, the gate at 2315-2319; and
/// `cut_at_comma` is the name after 2321-2323's cut, which 2331-2336 then looks
/// up in an ordinal dictionary. Three of the thirteen answer the registered name
/// and the rest answer the 404.
///
/// The three the pin **redirects** are the divergence, and they are asserted at
/// the 404 Ferroan answers rather than at the pin's 302: a request with no query
/// at all and one carrying `about` both leave the dispatcher before any name is
/// read, and [docs/found/Q646.md](../../../docs/found/Q646.md) records that
/// Ferroan refuses them. `?method` with no value is the one case where the two
/// agree on the status for different reasons — the pin's collection holds no
/// `method` key at all, and Ferroan's parser holds an empty one — and the
/// recording's `has_method` is false there, so the rule below lands on the same
/// 404 either way.
#[tokio::test]
async fn every_recorded_query_string_answers_what_the_pins_dispatch_decides() {
    let region = Uuid::parse_str("a1b2c3d4-e5f6-0718-293a-4b5c6d7e8f90").expect("region");
    let tile = Uuid::parse_str("11111111-2222-3333-4444-555555555555").expect("tile");
    let assets = asset_service(Some(JPEG.to_vec())).await;
    let image = image_for(region, tile, &assets.base);
    let (base, listener) = bind().await;
    tokio::spawn(async move {
        axum::serve(listener, image.routes()).await.expect("serve");
    });
    let name = region_image_method(region);
    let http = client();

    let recorded = fixture("layer.json");
    let rows = recorded["region_image"]["dispatch"]
        .as_array()
        .expect("dispatch cases");
    assert!(
        rows.len() >= 10,
        "the recording carries {} cases",
        rows.len()
    );
    let mut answered = 0;
    for row in rows {
        let query = row["query"].as_str().expect("query").to_owned();
        let count = row["query_string_count"].as_u64().expect("count");
        let about = row["has_about_flag"].as_bool().expect("about flag");
        let has_method = row["has_method"].as_bool().expect("has method");
        let cut = row["cut_at_comma"].as_str().unwrap_or("");
        // The pin's own gates, in the order ProcessRequest reads them: the two
        // redirects and the missing key first, then the blank test at
        // 2325-2329 and the ordinal lookup at 2331-2336.
        let expected = if count == 0 || about || !has_method || cut.trim().is_empty() || cut != name
        {
            StatusCode::NOT_FOUND
        } else {
            answered += 1;
            StatusCode::OK
        };
        let request_url = if query.is_empty() {
            format!("{base}{INDEX_PHP_PATH}")
        } else {
            format!("{base}{INDEX_PHP_PATH}{query}")
        };
        let responded = http.get(&request_url).send().await.expect("get");
        assert_eq!(
            responded.status(),
            expected,
            "{query:?} answered {} where the pin's dispatch decides {expected}",
            responded.status()
        );
        let body = responded.bytes().await.expect("body");
        if expected == StatusCode::OK {
            assert_eq!(
                body.as_ref(),
                JPEG,
                "{query:?} reached the method and did not send the stored tile"
            );
        } else {
            assert!(
                body.is_empty(),
                "{query:?} answered a body where the pin's dispatch refuses"
            );
        }
    }
    assert_eq!(
        answered, 3,
        "the recording's three cases that reach the registered name"
    );
    assert_eq!(
        assets.reads.load(Ordering::SeqCst),
        1,
        "the tile is read once"
    );
}

/// Where each of the two bounds a query string carries reports, and how many
/// times.
///
/// `index_php` reads the query through `ferroan_http::parse_query_string`, and
/// both bounds are the parser's: `parse_query` refuses a query past
/// `http.query-bytes` (1 MiB) and past `http.fields` (4096) after calling
/// `ferroan_diag::refuse` for the id it crossed
/// (`crates/ferroan-http/src/query.rs` 218-231 and 288-301), so the readout is
/// written inside the parser and the handler's `Err` arm answers the 404 without
/// reporting a second time. The field bound is driven end to end over the real
/// listener and the byte bound at the call the route makes, because the listener
/// cannot carry a query past the byte bound — see the comment on that half.
///
/// Neither half is visible from the status alone, so each is measured in three
/// directions:
///
/// * the id moves **exactly once** for one refused query, so a handler that
///   reported the id itself — which would double every count this route causes —
///   reddens the `== 1`;
/// * the bound is **live on the route**, so a dispatcher that dropped the parse
///   and read the query some other way would answer the 200 the registered name
///   earns and redden the status;
/// * the refusal reaches the asset service **nowhere**, so the tile read count
///   stays at the one the first request made.
///
/// The pin sets no bound on this query string at all
/// (`BaseHttpServer.cs` 2296-2345 reads `QueryString` with no length test), so
/// what is compared here is Ferroan's own requirement in AGENTS.md section 6 —
/// every size from outside is bounded before it is used and reports through the
/// diagnostics helper with a stable limit id — and not a pin behaviour.
#[tokio::test]
async fn the_query_bounds_report_once_under_their_own_limit_ids() {
    let region = Uuid::parse_str("a1b2c3d4-e5f6-0718-293a-4b5c6d7e8f90").expect("region");
    let tile = Uuid::parse_str("11111111-2222-3333-4444-555555555555").expect("tile");
    let assets = asset_service(Some(JPEG.to_vec())).await;
    let image = image_for(region, tile, &assets.base);
    let (base, listener) = bind().await;
    tokio::spawn(async move {
        axum::serve(listener, image.routes()).await.expect("serve");
    });
    let name = region_image_method(region);
    let http = client();

    // The registered name on its own is the 200 and reads the tile once, so
    // every refusal below is the bound's and not the route's, and the read count
    // the refusals must not move has a value to be measured against.
    let served = http
        .get(format!("{base}{INDEX_PHP_PATH}?method={name}"))
        .send()
        .await
        .expect("get");
    assert_eq!(served.status(), StatusCode::OK);
    assert_eq!(served.bytes().await.expect("body").as_ref(), JPEG);
    assert_eq!(assets.reads.load(Ordering::SeqCst), 1);

    // `http.fields`: every field past the parser's 4096, each term short enough
    // that the byte bound cannot be the one that fires. The name is in front, so
    // a query with no field bound would earn the 200.
    let many_fields = (0..=ferroan_http::MAX_FIELDS)
        .map(|index| format!("f{index}=x"))
        .collect::<Vec<_>>()
        .join("&");
    let query = format!("method={name}&{many_fields}");
    assert!(
        query.len() < ferroan_http::MAX_QUERY_BYTES,
        "the field case is {} bytes and must stay under the byte bound",
        query.len()
    );
    let fields_before = limit_refusals(ferroan_diag::HTTP_FIELDS);
    let bytes_before = limit_refusals(ferroan_diag::HTTP_QUERY_BYTES);
    let refused = http
        .get(format!("{base}{INDEX_PHP_PATH}?{query}"))
        .send()
        .await
        .expect("get");
    assert_eq!(
        refused.status(),
        StatusCode::NOT_FOUND,
        "a query one field past the bound answered {} on this route",
        refused.status()
    );
    assert!(
        refused.bytes().await.expect("body").is_empty(),
        "the field refusal answered a body"
    );
    assert_eq!(
        limit_refusals(ferroan_diag::HTTP_FIELDS) - fields_before,
        1,
        "the field bound reported once for one request"
    );
    assert_eq!(
        limit_refusals(ferroan_diag::HTTP_QUERY_BYTES),
        bytes_before,
        "the field refusal also moved the byte bound's counter"
    );
    assert!(
        ferroan_diag::render().contains("http.fields action=refuse"),
        "the field refusal left no readout naming its id"
    );

    // `http.query-bytes`: the same parse call carries the byte bound, and it
    // reports the same way. This half is driven at the call and not through the
    // listener, because no request can carry a query past it: `http::Uri` refuses
    // a URI over 65,534 bytes (`http` 1.5 `src/uri/mod.rs` 145 and 296) and the
    // listener answers such a request line 414 before axum reads any query
    // (`hyper` 1.12 `src/proto/h1/role.rs` 34, 190-191 and 501), so the query
    // that reaches `index_php` is capped some fifteen times below this bound.
    // reqwest will not even build the request, measured: `ErrorKind::Builder`,
    // source "Parsed Url is not a valid Uri". The bound is the parser's and the
    // readout is the parser's, and [docs/found/Q646.md](../../../docs/found/Q646.md)
    // records the measurement for this route.
    let over = "p".repeat(ferroan_http::MAX_QUERY_BYTES + 1);
    let fields_before = limit_refusals(ferroan_diag::HTTP_FIELDS);
    let bytes_before = limit_refusals(ferroan_diag::HTTP_QUERY_BYTES);
    assert!(
        matches!(
            ferroan_http::parse_query_string(&over),
            Err(ferroan_http::HttpError::Limit { what: "query", .. })
        ),
        "the parser the route calls did not refuse a query past its byte bound"
    );
    assert_eq!(
        limit_refusals(ferroan_diag::HTTP_QUERY_BYTES) - bytes_before,
        1,
        "the byte bound reported once for one refused query"
    );
    assert_eq!(
        limit_refusals(ferroan_diag::HTTP_FIELDS),
        fields_before,
        "the byte refusal also moved the field bound's counter"
    );
    assert!(
        ferroan_diag::render().contains("http.query-bytes action=refuse"),
        "the byte refusal left no readout naming its id"
    );

    // Neither refusal reached the asset service: the tile the first request
    // cached is still the only read.
    assert_eq!(
        assets.reads.load(Ordering::SeqCst),
        1,
        "a refused query read the tile"
    );
}

/// The three refusals that need a different stored tile, and the two paths a
/// request can take that never reach a registered method.
#[tokio::test]
async fn the_region_image_method_refuses_what_the_pin_refuses() {
    let region = Uuid::parse_str("a1b2c3d4-e5f6-0718-293a-4b5c6d7e8f90").expect("region");
    let tile = Uuid::parse_str("11111111-2222-3333-4444-555555555555").expect("tile");

    // 1155-1159: a zero `TerrainImageID` is the 404, and the asset service is
    // never reached.
    let assets = asset_service(Some(JPEG.to_vec())).await;
    let image = image_for(region, Uuid::nil(), &assets.base);
    let url = url_for(&image).await;
    let answered = client().get(&url).send().await.expect("get");
    assert_eq!(answered.status(), StatusCode::NOT_FOUND);
    assert_eq!(assets.reads.load(Ordering::SeqCst), 0);

    // 1172-1176: an asset the service does not hold is the same 404.
    let assets = asset_service(None).await;
    let image = image_for(region, tile, &assets.base);
    let url = url_for(&image).await;
    let answered = client().get(&url).send().await.expect("get");
    assert_eq!(answered.status(), StatusCode::NOT_FOUND);
    assert_eq!(assets.reads.load(Ordering::SeqCst), 1);

    // 1185-1209: a tile that is not a JPEG is decoded and re-encoded at
    // quality 95 by the pin. Ferroan has neither CoreJ2K nor Skia, so it is the
    // 404, and `docs/found/Q646.md` records the divergence.
    let assets = asset_service(Some(J2K.to_vec())).await;
    let image = image_for(region, tile, &assets.base);
    let url = url_for(&image).await;
    let answered = client().get(&url).send().await.expect("get");
    assert_eq!(answered.status(), StatusCode::NOT_FOUND);
    assert_eq!(assets.reads.load(Ordering::SeqCst), 1);

    // A region with no asset service at all is the same 404: the pin's
    // `AssetService.Get` would throw into the catch at 1211-1216.
    let image = Arc::new(RegionImage::new(region, tile, None));
    let url = url_for(&image).await;
    let answered = client().get(&url).send().await.expect("get");
    assert_eq!(answered.status(), StatusCode::NOT_FOUND);
}

/// The `IsJpeg` gate (1242-1245), driven through the handler for every byte
/// shape the oracle recorded. The length test is `> 3`, so a bare three-byte
/// marker is not a JPEG and the pin decodes it; Ferroan answers the 404.
#[tokio::test]
async fn the_jpeg_gate_matches_every_recorded_shape() {
    let region = Uuid::parse_str("a1b2c3d4-e5f6-0718-293a-4b5c6d7e8f90").expect("region");
    let tile = Uuid::parse_str("11111111-2222-3333-4444-555555555555").expect("tile");
    let recorded = fixture("layer.json");
    let gates = recorded["region_image"]["jpeg_gate"]
        .as_array()
        .expect("gates");
    assert!(!gates.is_empty());
    for row in gates {
        let bytes = unhex(row["bytes"].as_str().expect("bytes"));
        let pinned = row["is_jpeg"].as_bool().expect("is_jpeg");
        let assets = asset_service(Some(bytes.clone())).await;
        let image = image_for(region, tile, &assets.base);
        let url = url_for(&image).await;
        let answered = client().get(&url).send().await.expect("get");
        let expected = if pinned {
            StatusCode::OK
        } else {
            StatusCode::NOT_FOUND
        };
        assert_eq!(
            answered.status(),
            expected,
            "{:02X?} answered {} where the pin's gate says {}",
            bytes,
            answered.status(),
            pinned
        );
        if pinned {
            assert_eq!(
                answered.bytes().await.expect("body").as_ref(),
                bytes.as_slice()
            );
        }
    }
}

/// `Convert.ToHexString`, which the oracle records the gate's input as, writes
/// upper case; both spellings are read so a lower-case recording would not pass
/// as a different byte string.
fn unhex(text: &str) -> Vec<u8> {
    let text = text.as_bytes();
    assert!(
        text.len().is_multiple_of(2),
        "{text:?} is not a byte string"
    );
    (0..text.len() / 2)
        .map(|index| {
            let digit = |byte: u8| -> u8 {
                match byte {
                    b'0'..=b'9' => byte - b'0',
                    b'a'..=b'f' => byte - b'a' + 10,
                    b'A'..=b'F' => byte - b'A' + 10,
                    other => panic!("{other:#04x} is not a hex digit"),
                }
            };
            digit(text[index * 2]) << 4 | digit(text[index * 2 + 1])
        })
        .collect()
}
