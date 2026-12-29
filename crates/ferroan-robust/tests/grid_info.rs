// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Replay the recorded grid info surface.
//!
//! `cargo xtask grid service-generate` records the pinned `GridInfoHandlers`
//! on the loopback server — the three REST routes on both methods and the
//! root XML-RPC dispatch — into `fixtures/grid/gridinfo.json`. The surface
//! reads config only, so both providers record the same steps and either
//! run's generation writes the file. This test replays them through
//! [`mount_root_and_status`] — the mount `ferroan-robust` makes, the merged
//! root dispatch beside `status_router` — on a real listener and compares the
//! status, the content type, the `Connection` and CORS headers and the reply
//! bytes.
//!
//! The XML-RPC replies carry struct members whose live order changes every
//! process (.NET randomizes string hashes), so the fixture records them in
//! the ordinal key order the oracle canonicalizes to, and the replay
//! compares Ferroan's bytes — [`ferroan_http::serialize_reply`] writes the
//! members in that order — against it. The request bodies travel as hex
//! because the gzip steps compress one.
//!
//! Beside the replay, the root dispatch's two refusals of its own bound —
//! the wire body and the decompressed body past `http.post-body` — are
//! exercised on the same real listener: the fixture records no oversized
//! body, so nothing else in this file reaches those paths.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write as _;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use axum::serve;
use ferroan_config::Config;
use ferroan_robust::status::{StatusRoutes, grid_info_root_table, mount_root_and_status};
use ferroan_services::root::RootDispatch;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// One HTTP exchange over a real connection, answered and closed.
struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> String {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    }
}

fn fixture(file: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/grid")
        .join(file);
    let value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["pin"], ferroan_http::REFERENCE_TRANQUILLITY_REVISION);
    assert_eq!(value["suite"].as_str(), Some("grid-info"));
    value
}

/// The config the recorded run read the surface from: the ini dump through
/// the same setter the services replay uses, so no ini parsing sits between
/// the recording and the router.
fn config_from_fixture(fixture: &Value) -> Config {
    let mut config = Config::default();
    for entry in fixture["ini"].as_array().unwrap() {
        config.set(
            entry[0].as_str().unwrap(),
            entry[1].as_str().unwrap(),
            entry[2].as_str().unwrap(),
        );
    }
    config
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn exchange(
    addr: SocketAddr,
    method: &str,
    path: &str,
    request_headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    let mut request =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    for (name, value) in request_headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if !body.is_empty() {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    stream.write_all(request.as_bytes()).await.expect("write");
    if !body.is_empty() {
        stream.write_all(body).await.expect("body");
    }
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read");
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("a response head");
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body = raw[split + 4..].to_vec();
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .expect("a status line");
    let headers = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        })
        .collect();
    Reply {
        status,
        headers,
        body,
    }
}

/// The mount under test: the grid-info connector's XML-RPC method on the one
/// owner of `/`, beside `status_router`'s three simple-stream routes. This is
/// the production assembly's grid-info half — `ferroan-robust`'s `main` folds
/// the login and profiles arms into the same dispatch before it calls
/// [`mount_root_and_status`] — so the recording replays through the path the
/// process serves and not through a copy of it. The routes this listener
/// serves are the fixture's own: grid info yes, helo no.
fn router_for(config: &Config) -> axum::Router {
    mount_root_and_status(
        axum::Router::new(),
        config,
        RootDispatch::new().with_xml_rpc(grid_info_root_table(config)),
        StatusRoutes {
            grid_info: true,
            helo: false,
        },
    )
}

#[tokio::test]
async fn the_grid_info_surface_matches_the_pin() {
    let fixture = fixture("gridinfo.json");
    let config = config_from_fixture(&fixture);
    let router = router_for(&config);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        // The connect-info extension `main`'s `axum_serve` composes: the
        // merged root reads the caller's address, which the pin's
        // `request.RemoteIPEndPoint` gives it and which a router served
        // without the extension cannot answer.
        let _ = serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });

    let mut routes = 0usize;
    let mut calls = 0usize;
    for step in fixture["steps"].as_array().unwrap() {
        let label = step["label"].as_str().unwrap();
        let want_status = step["status"].as_u64().unwrap() as u16;
        match step["kind"].as_str().unwrap() {
            "http" => {
                routes += 1;
                let reply = exchange(
                    addr,
                    step["method"].as_str().unwrap(),
                    step["path"].as_str().unwrap(),
                    &[],
                    &[],
                )
                .await;
                assert_eq!(reply.status, want_status, "{label}: status");
                assert_eq!(
                    reply.header("content-type"),
                    step["contentType"].as_str().unwrap(),
                    "{label}: content type"
                );
                assert_eq!(
                    reply.header("connection"),
                    step["connection"].as_str().unwrap(),
                    "{label}: connection"
                );
                assert_eq!(
                    hex(&reply.body),
                    step["reply"].as_str().unwrap(),
                    "{label}: reply"
                );
            }
            "xmlrpc" => {
                calls += 1;
                let mut request_headers =
                    vec![("Content-Type", step["requestContentType"].as_str().unwrap())];
                if step["gzip"].as_bool().unwrap() {
                    request_headers.push(("Content-Encoding", "gzip"));
                }
                let reply = exchange(
                    addr,
                    "POST",
                    step["path"].as_str().unwrap(),
                    &request_headers,
                    &unhex(step["body"].as_str().unwrap()),
                )
                .await;
                assert_eq!(reply.status, want_status, "{label}: status");
                assert_eq!(
                    reply.header("content-type"),
                    step["contentType"].as_str().unwrap(),
                    "{label}: content type"
                );
                assert_eq!(
                    reply.header("connection"),
                    step["connection"].as_str().unwrap(),
                    "{label}: connection"
                );
                assert_eq!(
                    reply.header("access-control-allow-origin"),
                    step["cors"].as_str().unwrap(),
                    "{label}: CORS"
                );
                // A normalized step's recorded bytes are the canonical member
                // order the fixture carries and `serialize_reply` writes; a
                // raw one (the 404s) is the empty body as sent. Either way the
                // comparison is on the bytes.
                assert_eq!(
                    hex(&reply.body),
                    step["reply"].as_str().unwrap(),
                    "{label}: reply"
                );
            }
            other => panic!("{label}: unknown step kind {other}"),
        }
    }
    assert!(
        routes == 6 && calls == 7,
        "the fixture replayed {routes} route steps and {calls} XML-RPC calls"
    );
    server.abort();
}

/// The refusals of `http.post-body` on this listener's own paths: the wire
/// body past the 1 MiB bound (`root_body_answer`'s limit arm) and the
/// decompressed body past it (`root_gunzip`'s `TooLarge` arm). Each answers
/// 413 with the server's default content type, a closed connection and an
/// empty body — the refusal family's shape, the 404s' and 405s' alike — and
/// each rises the `http.post-body` refuse counter by exactly one, the way
/// `the_range_area_bound_refuses_and_reports` pins `grid.range-area`. The
/// login root carries the same bound and the same test shape
/// (`oversized_bodies_are_refused_and_counted`); the pin reads both bodies
/// without a bound (`docs/found/Q29e.md`).
#[tokio::test]
async fn the_root_bodies_past_the_bound_are_refused_and_counted() {
    let fixture = fixture("gridinfo.json");
    let config = config_from_fixture(&fixture);
    let router = router_for(&config);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        // The connect-info extension `main`'s `axum_serve` composes: the
        // merged root reads the caller's address, which the pin's
        // `request.RemoteIPEndPoint` gives it and which a router served
        // without the extension cannot answer.
        let _ = serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });

    let before = refuse_count();

    // The wire body: one byte past the bound. The read stops at the bound,
    // so the whole body above travels and is consumed.
    let oversized = vec![b'A'; 1024 * 1024 + 1];
    let reply = exchange(
        addr,
        "POST",
        "/",
        &[("Content-Type", "text/xml")],
        &oversized,
    )
    .await;
    assert_eq!(reply.status, 413, "the wire body past the bound");
    assert_eq!(
        reply.header("content-type"),
        "text/html;charset=UTF-8",
        "the server's default content type"
    );
    assert_eq!(
        reply.header("connection"),
        "close",
        "the non-2xx switch closes the connection"
    );
    assert!(reply.body.is_empty(), "the refusal carries no body");
    assert_eq!(
        refuse_count() - before,
        1,
        "the wire-body refusal is counted once"
    );

    // The decompression bound: two megabytes of zeros gzip to a few
    // kilobytes and decode past the cap.
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(&vec![0u8; 2 * 1024 * 1024])
        .expect("write");
    let bomb = encoder.finish().expect("finish");
    let reply = exchange(
        addr,
        "POST",
        "/",
        &[("Content-Type", "text/xml"), ("Content-Encoding", "gzip")],
        &bomb,
    )
    .await;
    assert_eq!(reply.status, 413, "the decompressed body past the bound");
    assert_eq!(
        reply.header("content-type"),
        "text/html;charset=UTF-8",
        "the server's default content type"
    );
    assert_eq!(
        reply.header("connection"),
        "close",
        "the non-2xx switch closes the connection"
    );
    assert!(reply.body.is_empty(), "the refusal carries no body");
    assert_eq!(
        refuse_count() - before,
        2,
        "the decompression refusal is counted once more"
    );

    server.abort();
}

/// The `http.post-body` refuse counter, as the login root's bound test reads
/// it: the counter is process-wide, so every assertion above is a delta.
fn refuse_count() -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{}\",action=\"refuse\"}} ",
        ferroan_diag::HTTP_POST_BODY
    );
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}
