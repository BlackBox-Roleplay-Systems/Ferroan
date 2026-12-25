// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Replay the recorded hypergrid pair's Ferroan-served surfaces (Q37a1b).
//!
//! `cargo xtask live hg-pair` records two HG grids from the pinned harness
//! template into `fixtures/hg-baseline/baselines.json`: `/helo` on GET,
//! HEAD and POST, grid info in both forms plus the root XML-RPC call, and
//! the root's refusal of a body that is not XML-RPC. This test replays
//! those steps through [`mount_root_and_status`] — the mount `ferroan-robust`
//! makes, since `/` has one owner and `status_router` mounts no route for it —
//! on a real listener, per grid and
//! from that grid's own `ini` projection, and compares the status, the
//! content type, the `Connection`, the CORS and `X-Handlers-Provided`
//! headers and the reply bytes — the same discipline
//! `tests/grid_info.rs` carries for the plain grid.
//!
//! What the fixture records and this test does not replay: the console
//! `link-region` outputs and the `regions` dumps, which
//! `crates/ferroan-services/src/grid/hypergrid_linker/tests.rs` drives through
//! the linker and compares against the recording; only the command's own entry,
//! the usage text and the XML link file, stays with Q37a2b.
//! The gatekeeper's `link_region` probes are replayed, though not from
//! here: `crates/ferroan-services/src/grid/gatekeeper/tests.rs` compares all
//! six recorded replies through the port's own document builders, and
//! `tests/gatekeeper_registration.rs` posts grid a's "unknown name" request
//! to the shipped binary and compares the reply's bytes. The replies' struct
//! members ride in ordinal key order because the live member order changes
//! every process — the rule `fixtures/grid/gridinfo.json` already carries.
//!
//! The `ini` projection is the config Ferroan reads: `/helo` answers when
//! `[HeloService]` is present (C# switches on the `[ServiceList]` entry
//! alone), and the grid info reads the `[GridInfoService]` keys plus
//! `[Hypergrid]` `HomeURI`/`GatekeeperURI`. The fixture README states the
//! mapping; the ports are the run's fixed tokens, and the recorded replies
//! carry those same tokens because the router reads them from this config.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use axum::serve;
use ferroan_config::Config;
use ferroan_robust::status::{
    StatusRoutes, grid_info_enabled, grid_info_root_table, helo_enabled, mount_root_and_status,
};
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

fn fixture() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/hg-baseline/baselines.json");
    let value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["pin"], ferroan_http::REFERENCE_TRANQUILLITY_REVISION);
    assert_eq!(value["suite"].as_str(), Some("hg-baselines"));
    value
}

/// The config one recorded grid ran under: the fixture's `ini` projection
/// through the same setter the services replay uses, so no ini parsing sits
/// between the recording and the router.
fn config_from_fixture(grid: &Value) -> Config {
    let mut config = Config::default();
    for entry in grid["ini"].as_array().unwrap() {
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
/// owner of `/`, beside `status_router`'s simple-stream routes. This is the
/// production assembly's grid-info half, gate and all — `ferroan-robust`'s
/// `main` registers the method on the listener the connector's entry names,
/// and on `[Network] port` when the ini carries no list, which is what both
/// these fixtures do — and folds the login and profiles arms into the same
/// dispatch before it calls [`mount_root_and_status`] — so the recording
/// replays through the path the process serves and not through a copy of it.
/// `/` has one owner, so `status_router` mounts no route for it and a router
/// built from that alone answers the fixture's root steps with a 404 the pin
/// never sent.
fn router_for(config: &Config) -> axum::Router {
    let mut root = RootDispatch::new();
    if grid_info_enabled(config) {
        root = root.with_xml_rpc(grid_info_root_table(config));
    }
    mount_root_and_status(
        axum::Router::new(),
        config,
        root,
        StatusRoutes {
            grid_info: grid_info_enabled(config),
            helo: helo_enabled(config),
        },
    )
}

#[tokio::test]
async fn the_helo_and_grid_info_baselines_replay() {
    let fixture = fixture();
    let grids = fixture["grids"].as_array().unwrap();
    assert_eq!(grids.len(), 2, "the pair fixture carries both grids");
    let mut routes = 0usize;
    let mut calls = 0usize;
    for grid in grids {
        let side = grid["side"].as_str().unwrap();
        let config = config_from_fixture(grid);
        let router = router_for(&config);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            // The connect-info extension `main`'s `axum_serve` composes: the
            // merged root reads the caller's address, which the pin's
            // `request.RemoteIPEndPoint` gives it, and a router served without
            // the extension cannot extract it and answers the 500.
            let _ = serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });
        let mut grid_routes = 0usize;
        let mut grid_calls = 0usize;
        for step in grid["steps"].as_array().unwrap() {
            let label = step["label"].as_str().unwrap();
            let want_status = step["status"].as_u64().unwrap() as u16;
            match step["kind"].as_str().unwrap() {
                "http" => {
                    grid_routes += 1;
                    let reply = exchange(
                        addr,
                        step["method"].as_str().unwrap(),
                        step["path"].as_str().unwrap(),
                        &[],
                        &[],
                    )
                    .await;
                    assert_eq!(reply.status, want_status, "grid {side} {label}: status");
                    assert_eq!(
                        reply.header("content-type"),
                        step["contentType"].as_str().unwrap(),
                        "grid {side} {label}: content type"
                    );
                    assert_eq!(
                        reply.header("connection"),
                        step["connection"].as_str().unwrap(),
                        "grid {side} {label}: connection"
                    );
                    // The two headers the step records when the pin sent
                    // one; an absent one compares as empty.
                    assert_eq!(
                        reply.header("x-handlers-provided"),
                        step.get("xHandlersProvided")
                            .and_then(Value::as_str)
                            .unwrap_or_default(),
                        "grid {side} {label}: X-Handlers-Provided"
                    );
                    assert_eq!(
                        reply.header("access-control-allow-origin"),
                        step.get("cors").and_then(Value::as_str).unwrap_or_default(),
                        "grid {side} {label}: CORS"
                    );
                    assert_eq!(
                        hex(&reply.body),
                        step["reply"].as_str().unwrap(),
                        "grid {side} {label}: reply"
                    );
                }
                "xmlrpc" => {
                    grid_calls += 1;
                    let reply = exchange(
                        addr,
                        "POST",
                        step["path"].as_str().unwrap(),
                        &[("Content-Type", step["requestContentType"].as_str().unwrap())],
                        &unhex(step["body"].as_str().unwrap()),
                    )
                    .await;
                    assert_eq!(reply.status, want_status, "grid {side} {label}: status");
                    assert_eq!(
                        reply.header("content-type"),
                        step["contentType"].as_str().unwrap(),
                        "grid {side} {label}: content type"
                    );
                    assert_eq!(
                        reply.header("connection"),
                        step["connection"].as_str().unwrap(),
                        "grid {side} {label}: connection"
                    );
                    assert_eq!(
                        reply.header("access-control-allow-origin"),
                        step.get("cors").and_then(Value::as_str).unwrap_or_default(),
                        "grid {side} {label}: CORS"
                    );
                    // The recorded bytes are the canonical member order the
                    // fixture carries (ordinal key order) and
                    // `serialize_reply` writes; the comparison is on the
                    // bytes either way.
                    assert_eq!(
                        hex(&reply.body),
                        step["reply"].as_str().unwrap(),
                        "grid {side} {label}: reply"
                    );
                }
                other => panic!("grid {side} {label}: unknown step kind {other}"),
            }
        }
        assert_eq!(
            (grid_routes, grid_calls),
            (5, 2),
            "grid {side} replayed 5 route steps and 2 XML-RPC calls"
        );
        routes += grid_routes;
        calls += grid_calls;
        server.abort();
    }
    assert_eq!(
        (routes, calls),
        (10, 4),
        "the fixture replayed 10 route steps and 4 XML-RPC calls across the pair"
    );
}
