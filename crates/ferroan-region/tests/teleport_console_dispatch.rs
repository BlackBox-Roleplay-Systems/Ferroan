// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The teleport console command through the real console dispatch: the
//! registration `main.rs` performs, a live `ferroan_log::Guard`, the session
//! and the command over HTTP, and the served line the frame's rule answered.
//! The dispatch under test is production's — `run_command`'s `spawn_blocking`
//! in ferroan-log's console, where the frame's `Pending::blocking_wait` is
//! safe — not a reproduction of it, wired the way
//! `the_monitor_report_command_answers_through_the_console_router` in
//! `status.rs` wires `monitor report`. This file is its own test binary
//! because `ferroan_log::install` initialises the process-wide subscriber
//! once, and the lib-test binary already carries that caller.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use ferroan_region::teleport_console::{TELEPORT_HELP, register_teleport_commands};
use ferroan_scene::TerrainFrame;

const AGENT: &str = "4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55";

#[tokio::test]
async fn the_teleport_command_answers_through_the_console_router() {
    let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
    let settings = ferroan_log::Settings::remote_console(
        "ferroan-region",
        "console-test-user",
        "console-test-pass",
    );
    let guard = ferroan_log::install(&settings).expect("the console log guard");
    register_teleport_commands(&guard, Some(&frame));
    let router = guard.console_router().expect("the console router");
    let listen = ferroan_log::listen(router)
        .await
        .expect("the console listener");
    let client = reqwest::Client::new();
    let base = format!("http://{}", listen.addr);

    // The session opens with the help tree, and the registered entry is in
    // it: the help text the command serves with the session.
    let start = client
        .post(format!("{base}/StartSession/"))
        .body("USER=console-test-user&PASS=console-test-pass")
        .send()
        .await
        .unwrap();
    assert_eq!(start.status(), reqwest::StatusCode::OK);
    let start = start.text().await.unwrap();
    assert!(start.contains(TELEPORT_HELP), "{start}");
    let id = start
        .split("<SessionID>")
        .nth(1)
        .and_then(|rest| rest.split("</SessionID>").next())
        .expect("the session id");

    // The command runs on the open session: the real frame answers the
    // absent agent with the frame's rule, and the served line carries the
    // console's sentence for it. A dispatch that ran the closure on a
    // runtime worker would panic `blocking_wait` there and serve
    // `Command failed` instead, reddening this line.
    let run = client
        .post(format!("{base}/SessionCommand/"))
        .body(format!("ID={id}&COMMAND=teleport%20home%20{AGENT}"))
        .send()
        .await
        .unwrap();
    assert_eq!(run.status(), reqwest::StatusCode::OK);
    assert!(run.text().await.unwrap().contains("<Result>OK</Result>"));
    let read = client
        .post(format!("{base}/ReadResponses/{id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(read.status(), reqwest::StatusCode::OK);
    let served = read.text().await.unwrap();
    assert!(
        served.contains(&format!(
            "teleport: home refused for {AGENT}: no presence for the agent"
        )),
        "the served line is not the frame's refusal: {served}"
    );
}
