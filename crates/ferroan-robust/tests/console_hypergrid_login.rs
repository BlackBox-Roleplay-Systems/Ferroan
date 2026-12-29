// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Q37a2b, finding 2 as the manager ruled on it (29 December 2026): the
//! hypergrid linker's four console commands stay where the pin puts them — in
//! the authenticated remote console session — and a session that has not logged
//! in cannot dispatch one.
//!
//! The pin has one command table. `RemoteConsole.cs` 317 resolves every
//! registered command out of it for a session, and the only way a session comes
//! to exist is `HandleHttpStartSession`'s own check of `ConsoleUser` and
//! `ConsolePass` against the posted `USER` and `PASS` (399–409), which answers
//! 401 `text/plain` with no body and hands out no `SessionID` when either is
//! wrong or missing. `HandleHttpSessionCommand` then refuses anything whose
//! `ID` is absent (534–535), is not a uuid (538–539) or names no live
//! connection (544–545), each 404 `text/plain` with no body, and only past
//! those does it queue the posted text for the console worker (552–557).
//! `HypergridLinker.cs` 118–129 registers these four like any other command, so
//! the login above is the whole of their gate.
//!
//! This is a separate test binary from `console_hypergrid_registration.rs`
//! because `ferroan_log::install` takes the process's tracing subscriber once
//! and that file's one test already holds it; each `tests/*.rs` is its own
//! binary, so the two each get a `Guard` and neither's registrations leak into
//! the other's.
//!
//! The witness is the scrollback and not the status code alone. A refused post
//! is refused before the console worker exists, so what it must not do is write
//! a console line; `ReadResponses` serves the one scrollback shared by every
//! session and a session that has just logged in has `seen = 0`, so its **first**
//! read carries every line the console has written since the process started —
//! including any line a refused post wrote. The control at the end dispatches
//! the same command from a logged-in session and reads its four usage lines,
//! which is what stops the first assertion passing for the wrong reason: a
//! command that was never registered, or one that answers nothing, would leave
//! the scrollback empty too.

use std::net::Ipv4Addr;

use axum::serve;
use ferroan_config::Config;
use ferroan_services::grid::GridHttp;

/// The word all four of the lines `link-region` answers with when it is given no
/// argument begin with (`HypergridLinker.cs` 610, `LinkRegionCmdUsage`), and the
/// text the scrollback assertions look for. A zero-word `link-region` reaches
/// them: the command's own arm takes `args.len() < 3` and only one and two words
/// go on to the link file.
///
/// The needle is the bare word and not a whole line, because `ReadResponses`
/// escapes each record's text (`xml_escape`, `console.rs` 1063–1075) and three of
/// the four lines carry `<…>` placeholders that come back as `&lt;…&gt;`. Counting
/// the word instead counts the records: four lines are four `<Line>` entries and
/// one entry whatever they were joined into.
const USAGE: &str = "Usage";
/// One scrollback record, as `/ReadResponses` renders it.
const LINE: &str = "<Line Number=";

/// The grid the four register on: `[GridService] HypergridLinker` on, so
/// `GridService::linker` is `Some` and the registrations run, with the gatekeeper
/// the sibling file uses. Nothing here links a region — the command under test
/// answers its usage line before it reaches the network — so the address is
/// never dialled.
fn linked_config() -> Config {
    let mut config = Config::default();
    config.set(
        "GridService",
        "LocalServiceModule",
        "OpenSim.Services.GridService.dll:GridService",
    );
    config.set("GridService", "StorageProvider", "OpenSim.Data.Null.dll");
    config.set("GridService", "ConnectionString", "!static");
    config.set("GridService", "HypergridLinker", "true");
    config.set("Hypergrid", "GatekeeperURI", "http://127.0.0.1:9/");
    config
}

/// The `SessionID` `/StartSession/` issued, between its own tags.
fn session_id(document: &str) -> String {
    document
        .split("<SessionID>")
        .nth(1)
        .expect("a session that logged in carries an id")
        .split("</SessionID>")
        .next()
        .expect("and it is closed")
        .to_string()
}

async fn read_responses(client: &reqwest::Client, base: &str, id: &str) -> String {
    client
        .post(format!("{base}/ReadResponses/{id}/"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap()
}

#[tokio::test]
async fn a_session_that_has_not_logged_in_cannot_dispatch_the_four() {
    let settings =
        ferroan_log::Settings::remote_console("ferroan-robust", "test-console", "test-pass");
    let guard = ferroan_log::install(&settings).expect("the log installs");
    let handle = tokio::runtime::Handle::current();

    let grid = GridHttp::open(&linked_config()).await.unwrap();
    ferroan_robust::console_wiring::register_hypergrid_console_commands(
        &guard,
        grid.service().clone(),
        &handle,
    );
    assert_eq!(
        guard.console_service_commands().len(),
        4,
        "the four are on the console's command table before the login gate is \
         tested, so an empty scrollback below cannot mean they were never \
         registered"
    );

    let router = guard.console_router().expect("the console serves");
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = serve(listener, router).await;
    });
    let base = format!("http://{address}");
    let client = reqwest::Client::new();

    // The login. `RemoteConsole.cs` 399–409: an empty `ConsoleUser`, a missing
    // `USER` or `PASS`, or either differing from what the console was configured
    // with answers 401 `text/plain` with an empty body, and no session is added
    // to `m_Connections` on any of those arms.
    for (name, body) in [
        ("a wrong password", "USER=test-console&PASS=wrong-pass"),
        ("a wrong user name", "USER=someone-else&PASS=test-pass"),
        ("no credentials at all", ""),
    ] {
        let opened = client
            .post(format!("{base}/StartSession/"))
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(
            opened.status(),
            reqwest::StatusCode::UNAUTHORIZED,
            "{name} is refused with the pin's 401"
        );
        let document = opened.text().await.unwrap();
        assert!(
            !document.contains("<SessionID>"),
            "{name} hands out no session id, so there is nothing to dispatch a \
             command with: got {document:?}"
        );
    }

    // The command post. `RemoteConsole.cs` 534–545: no `ID`, an `ID` that is not
    // a uuid, and an `ID` that names no live connection each answer 404 with an
    // empty body, and the posted text is never queued — 552–557 sits behind all
    // three returns. The uuid below is well formed and was never issued, since
    // `StartSession` hands out `Uuid::new_v4` and never the nil uuid.
    for (name, body) in [
        ("no ID at all", "COMMAND=link-region"),
        (
            "an ID that is not a uuid",
            "ID=not-a-session&COMMAND=link-region",
        ),
        (
            "a well-formed ID that was never issued",
            "ID=00000000-0000-0000-0000-000000000000&COMMAND=link-region",
        ),
    ] {
        let driven = client
            .post(format!("{base}/SessionCommand/"))
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(
            driven.status(),
            reqwest::StatusCode::NOT_FOUND,
            "{name} is refused with the pin's 404"
        );
    }

    // The witness. This session logs in now and has seen nothing, so its first
    // read carries the whole scrollback — every line the console has written,
    // including anything the six refused posts above wrote had they reached the
    // console worker.
    let opened = client
        .post(format!("{base}/StartSession/"))
        .body("USER=test-console&PASS=test-pass")
        .send()
        .await
        .unwrap();
    assert!(
        opened.status().is_success(),
        "the console's own user logs in on the credentials it was configured with"
    );
    let id = session_id(&opened.text().await.unwrap());

    let before = read_responses(&client, &base, &id).await;
    assert!(
        !before.contains(USAGE),
        "the refused posts ran no command and wrote no console line; the first \
         read of a session that has seen nothing carries the whole scrollback, \
         so a line from one of them would be here: {before:?}"
    );
    assert!(
        !before.contains("link-region"),
        "nor did a refused post write the command's own text under any other \
         form: {before:?}"
    );

    // The control. The same command from this logged-in session answers its four
    // usage lines and they arrive in the next read, which is what makes the two
    // assertions above evidence of the login gate rather than of a command that
    // is not registered or that answers nothing.
    let driven = client
        .post(format!("{base}/SessionCommand/"))
        .body(format!("ID={id}&COMMAND=link-region"))
        .send()
        .await
        .unwrap();
    assert!(
        driven.status().is_success(),
        "a session that logged in dispatches the command the pin's table holds"
    );
    let after = read_responses(&client, &base, &id).await;
    assert!(
        after.contains(USAGE),
        "the logged-in session reads the usage lines the command wrote: {after:?}"
    );
    assert_eq!(
        after.matches(LINE).count(),
        4,
        "and they arrive as four records and not as one entry, each numbered as \
         the pin numbers an `Output` call (RemoteConsole.cs 229) — the boundary \
         Q37a2b's finding 3 preserves. The read carries only what this session \
         has not seen, so the prompt `/StartSession/` wrote is not in it: \
         {after:?}"
    );
}
