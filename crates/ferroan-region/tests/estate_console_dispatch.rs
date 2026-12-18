// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The estate console commands through the real console dispatch (Q727): the
//! registration `main.rs` performs, a live `ferroan_log::Guard`, the session and
//! the five commands over HTTP, and what each one serves — or does not serve.
//!
//! The dispatch under test is production's: `run_command`'s `spawn_blocking` in
//! `ferroan-log`'s console, where a handler's `Pending::blocking_wait` is safe,
//! and the word-prefix match `CommandConsole.ResolveCommand` makes of the typed
//! words (`CommandConsole.cs` 422-463). This file is its own test binary because
//! `ferroan_log::install` initialises the process-wide subscriber once and the
//! lib-test binary already carries that caller; it is one test function because
//! the scrollback is shared per process and `/ReadResponses` drains it with a
//! per-session cursor, so two tests here would read each other's lines. The
//! phases below therefore run in order and each one drains what the last left.
//!
//! What the fixture cannot show, this does: that a command reaches its handler
//! at all, that the four setters answer with **nothing** the way the pin's do
//! (`EstateManagementCommands.cs` 89-243 never call `Output`), that a throw
//! answers the usage line question 19 decided instead of taking the console
//! down, that the coordinate filter runs against the region the frame
//! reports rather than against a hand-built one — both of its legs, the match
//! and the miss, in phase 4 — and that a command body past
//! the console's own bound is refused before the module is reached (phase 12,
//! the byte bound the five commands ride and add no copy of their own). The
//! report's exact text is transcribed here from the pin's format string and
//! cross-checked against the pin's own answer in the `console` fixture group,
//! which `crates/ferroan-region`'s `estate_console` replay test reads.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tokio::sync::mpsc;
use uuid::Uuid;

use ferroan_region::estate_console::{
    ESTATE_CONSOLE_HELP, HEIGHTS_USAGE, PBR_USAGE, TEXTURE_USAGE, WATER_USAGE,
    register_estate_console_commands,
};
use ferroan_region::region_info_write::RegionWriteJob;
use ferroan_scene::{ALL_CORNERS, ConsoleWrite, TerrainFrame};

const USER: &str = "estate-console-test-user";
const PASS: &str = "estate-console-test-pass";
/// The estate owner a stored row would carry. With no user-management module
/// ported the report answers `UnknownUMM2` and this uuid, which is the pin's own
/// text for an id its `UserManager` holds no user for
/// (`UserManagementModule.cs` 403).
const OWNER: &str = "4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55";
/// The region's coordinates, installed with `set_region_location` so the
/// coordinate filter has a pair to match and a pair to miss.
const HERE: [u32; 2] = [1000, 1000];
/// `estate show`'s three rows for the model installed below, transcribed from
/// `"{0,-20} {1,-7} {2,-20}\n"` (`EstateManagementCommands.cs` 251-260): a field
/// is left-justified in its width and never cut, so the 48-unit owner text runs
/// past the last field's 20.
const REPORT_ROWS: [&str; 3] = [
    "Estate information for region ConsoleDispatch",
    "Estate Name          ID      Owner               ",
    "Console Estate       7       UnknownUMM2 4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55",
];
/// What `/ReadResponses` answers when the command served no line.
const NOTHING_NEW: &str = "<?xml version=\"1.0\"?><ConsoleSession/>";

/// A command's usage line as the console serves it: `xml_escape` (`console.rs`
/// 573-585) turns the pin's angle brackets into entities, so the response reads
/// as the usage line the pin's `shorthelp` holds and not as a tag.
///
/// The escape is applied to the command's own constant rather than written out
/// here. That is not circular for what this file is for: whether the constant
/// says what the pin's `shorthelp` says is proved by the lib test
/// `the_usage_lines_are_the_pins_own_shorthelp` and by the `console` fixture
/// group, and what this proves is that the dispatch reaches the handler and
/// serves its answer.
fn served_usage(usage: &str) -> String {
    usage
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[tokio::test]
async fn the_estate_console_commands_answer_through_the_console_router() {
    let frame = std::sync::Arc::new(TerrainFrame::start_without_map().unwrap());
    // The region's own state, installed the way `main.rs` installs it after the
    // settings and the estate load, so the report names this region and not a
    // fresh model's empty one.
    let model = ferroan_scene::region_info::RegionInfoModel {
        sim_name: "ConsoleDispatch".to_owned(),
        estate: ferroan_scene::EstateInfo {
            estate_name: "Console Estate".to_owned(),
            estate_id: 7,
            owner: Uuid::parse_str(OWNER).unwrap(),
            ..Default::default()
        },
        ..Default::default()
    };
    frame
        .set_region_info_model(model)
        .unwrap()
        .wait()
        .await
        .unwrap();
    frame
        .set_region_location(HERE)
        .unwrap()
        .wait()
        .await
        .unwrap();

    // The write queue the setters join, drained by hand: nothing runs the tail
    // here, so a job is the whole of what a setter did on the region's side.
    let (jobs, mut queued) = mpsc::channel(8);
    let settings = ferroan_log::Settings::remote_console("ferroan-region", USER, PASS);
    let guard = ferroan_log::install(&settings).expect("the console log guard");
    register_estate_console_commands(
        &guard,
        ferroan_region::estate_console::EstateConsole::new(jobs, frame, None),
    );
    let router = guard.console_router().expect("the console router");
    let listen = ferroan_log::listen(router)
        .await
        .expect("the console listener");
    let client = reqwest::Client::new();
    let base = format!("http://{}", listen.addr);

    /// Type one command on the open session and answer with the `<Result>` body.
    async fn say(client: &reqwest::Client, base: &str, id: &str, command: &str) -> String {
        let run = client
            .post(format!("{base}/SessionCommand/"))
            .body(format!("ID={id}&COMMAND={command}"))
            .send()
            .await
            .unwrap();
        assert_eq!(run.status(), reqwest::StatusCode::OK);
        run.text().await.unwrap()
    }

    /// Drain the session's scrollback. The cursor is the session's, so a command
    /// that served no line leaves the next read empty, and an empty read is
    /// therefore the proof of silence rather than an absence of one.
    async fn drain(client: &reqwest::Client, base: &str, id: &str) -> String {
        let read = client
            .post(format!("{base}/ReadResponses/{id}"))
            .send()
            .await
            .unwrap();
        assert_eq!(read.status(), reqwest::StatusCode::OK);
        read.text().await.unwrap()
    }

    let start = client
        .post(format!("{base}/StartSession/"))
        .body(format!("USER={USER}&PASS={PASS}"))
        .send()
        .await
        .unwrap();
    assert_eq!(start.status(), reqwest::StatusCode::OK);
    let start = start.text().await.unwrap();
    // The session opens with the help tree and all five commands are in it, each
    // exactly once: the tree `CommandConsole.ProcessTreeLevel` (545-589) writes
    // for the module's five registrations (51-84). `command_help` concatenates
    // every registration's fragment
    // onto the console's built-in tree (`crates/ferroan-log/src/console.rs`
    // 169-180), so a module that handed the console its whole tree at each of
    // its five registrations would serve the tree five times over and a
    // `contains` would still say yes. The count is the assertion.
    for help in ESTATE_CONSOLE_HELP {
        assert_eq!(
            start.matches(help).count(),
            1,
            "{help} is not served exactly once"
        );
    }
    for text in [
        "set terrain texture",
        "set terrain pbr",
        "set terrain heights",
        "set water height",
        "estate show",
    ] {
        assert_eq!(
            start
                .matches(&format!("<HelpText>{text}</HelpText>"))
                .count(),
            1,
            "the payload carries `{text}` more than once"
        );
    }
    // The console's four built-in commands (`help_tree`, `console.rs` 495-589)
    // and this module's five, and nothing between them.
    assert_eq!(start.matches("<Command>").count(), 9, "{start}");
    let id = start
        .split("<SessionID>")
        .nth(1)
        .and_then(|rest| rest.split("</SessionID>").next())
        .expect("the session id")
        .to_owned();

    // Opening the session pushed one prompt line into the scrollback, and the
    // first read serves it. Draining it here leaves phase 1's count a claim about
    // the command and not about the session.
    let opening = drain(&client, &base, &id).await;
    assert_eq!(opening.matches("<Line ").count(), 1, "{opening}");
    assert!(opening.contains("Prompt=\"true\""), "{opening}");

    // ---- phase 1: `estate show` prints the pin's three rows ----
    let answer = say(&client, &base, &id, "estate%20show").await;
    assert!(answer.contains("<Result>OK</Result>"), "{answer}");
    let served = drain(&client, &base, &id).await;
    // One `<Line>` carrying the report's three rows, because
    // `RemoteConsole.Output` stores the one text it was given in one scrollback
    // entry (222-252) and trims only the copy it prints.
    assert_eq!(served.matches("<Line ").count(), 1, "{served}");
    let after_open = &served[served.find("<Line ").expect("a served line") + "<Line ".len()..];
    let line = after_open
        .split_once('>')
        .and_then(|(_, rest)| rest.split_once("</Line>").map(|(text, _)| text))
        .unwrap_or_else(|| panic!("no closed line in {served}"));
    let rows: Vec<&str> = line.split('\n').filter(|row| !row.is_empty()).collect();
    assert_eq!(
        rows, REPORT_ROWS,
        "the report is not the pin's rows: {served}"
    );
    // The trailing newline the pin's `StringBuilder` carries, which
    // `RemoteConsole` does not trim out of the stored entry.
    assert!(
        line.ends_with('\n'),
        "the report lost its last newline: {served}"
    );
    // And nothing was queued: `estate show` reads and prints, it writes nothing.
    assert!(
        matches!(queued.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "estate show queued a write"
    );

    // ---- phase 2: a short argument answers the usage line, not a failure ----
    // TB219: 168 reads `args[3]` before the length is looked at, so the pin
    // throws. Question 19 answers with the command's usage line and the console
    // still running, which phases 3 to 10 prove by reusing this one session.
    let answer = say(&client, &base, &id, "set%20water%20height").await;
    assert!(answer.contains("<Result>OK</Result>"), "{answer}");
    let served = drain(&client, &base, &id).await;
    assert!(served.contains(&served_usage(WATER_USAGE)), "{served}");
    assert!(
        !served.contains("Command failed"),
        "the handler did not run to completion: {served}"
    );

    // ---- phase 3: a coordinate that misses names another region ----
    // 96-99 and 173-176: the command addresses another region, the handler runs
    // on to nothing, and the pin's handler prints nothing either.
    say(
        &client,
        &base,
        &id,
        "set%20water%20height%2025%201001%201000",
    )
    .await;
    assert_eq!(drain(&client, &base, &id).await, NOTHING_NEW);
    assert!(
        matches!(queued.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "a command aimed at another region queued a write"
    );

    // ---- phase 4: the coordinates that match this region ----
    // 96-99: the pair the frame reports is what the filter compares, so the
    // command that missed at 1001 1000 in phase 3 writes at 1000 1000, and a y
    // that misses on its own writes nothing while its x matches. Phase 3 is the
    // only other coordinate leg the fixture carries and `-1` wildcards in phases
    // 7 to 10, so without this phase a frame answering the wrong location — or
    // `set_region_location` no longer feeding the field `Request::EstateConsole`
    // reads at `frame.rs` 8347 — would pass every test here and in the replay,
    // which hands `terrain_decision` the fixture's location directly.
    say(
        &client,
        &base,
        &id,
        "set%20water%20height%2025%201000%201000",
    )
    .await;
    assert_eq!(
        drain(&client, &base, &id).await,
        NOTHING_NEW,
        "a setter that wrote served a line; the pin's four print nothing"
    );
    // `try_recv` and not `recv`: the handler sends the job before it answers, so
    // `say` has returned only after the send, and a frame that reported the wrong
    // location must fail this phase and not hold the test open until a harness
    // timeout did it.
    match queued
        .try_recv()
        .expect("the coordinates that match this region queued no write")
    {
        RegionWriteJob::Console(ConsoleWrite::Water { height }) => {
            assert_eq!(
                height, 25.0,
                "the coordinates that match the region did not reach the write"
            );
        }
        _ => panic!("`set water height` queued something that is not a console write"),
    }
    // And each half is compared on its own: this one misses while its x matches,
    // so a filter that tested only the x would queue here.
    say(
        &client,
        &base,
        &id,
        "set%20water%20height%2025%201000%201001",
    )
    .await;
    assert_eq!(drain(&client, &base, &id).await, NOTHING_NEW);
    assert!(
        matches!(queued.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "a y that misses this region queued a write"
    );

    // ---- phase 5: the two terrain commands and the flag that separates them ----
    // 89-127 and 128-165 are one handler over two properties, and the `pbr`
    // flag on `ConsoleWrite::Texture` is the only thing that tells the classic
    // set — whose nil id takes the region's default terrain texture when the
    // write lands — from the PBR set, whose nil id stays nil. Which flag a
    // command queues is decided by which registration's closure ran, so a swap
    // of the two `bool` arguments, or one command's words registered under the
    // other's handler, would queue a write the pin does not write and nothing
    // else in this change would see it: the replay takes the flag from the row's
    // group name and the handshake test builds the variant by hand. The nil id
    // is posted for both, because that is the argument the two sets disagree
    // about, and the short argument is posted first because 340 reads the same
    // flag to pick the usage line.
    for (command, usage) in [
        ("set%20terrain%20texture", TEXTURE_USAGE),
        ("set%20terrain%20pbr", PBR_USAGE),
    ] {
        let answer = say(&client, &base, &id, command).await;
        assert!(answer.contains("<Result>OK</Result>"), "{answer}");
        let served = drain(&client, &base, &id).await;
        assert!(
            served.contains(&served_usage(usage)),
            "{command} answered {served} and not its own usage line {usage:?}"
        );
        assert!(
            matches!(queued.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
            "a short {command} queued a write"
        );
    }
    let one = Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();
    let nil = Uuid::nil();
    for (command, corner, texture, pbr) in [
        ("set%20terrain%20texture", 0, one, false),
        ("set%20terrain%20pbr", 0, one, true),
        ("set%20terrain%20texture", 1, nil, false),
        ("set%20terrain%20pbr", 1, nil, true),
    ] {
        let what = format!("{command} {corner} {texture}");
        say(
            &client,
            &base,
            &id,
            &format!("{command} {corner} {texture}"),
        )
        .await;
        assert_eq!(
            drain(&client, &base, &id).await,
            NOTHING_NEW,
            "{what}: a setter that wrote served a line; the pin's four print nothing"
        );
        // Not `.expect(&format!(…))`, which `clippy::expect_fun_call` refuses:
        // the message is built whether or not the queue held a job.
        let write = match queued.try_recv() {
            Ok(write) => write,
            Err(error) => panic!("{what} queued no write: {error:?}"),
        };
        match write {
            RegionWriteJob::Console(ConsoleWrite::Texture {
                corner: got_corner,
                texture: got,
                pbr: got_pbr,
            }) => {
                assert_eq!(
                    got_corner, corner,
                    "{what}: the corner is not the one asked"
                );
                assert_eq!(
                    got_pbr, pbr,
                    "{what}: the wrong set, so the flag is swapped"
                );
                assert_eq!(got, texture, "{what}: another id was stored");
            }
            _ => panic!("{what} queued something that is not a texture write"),
        }
    }

    // ---- phase 7: the water height takes a group separator ----
    // 177 is `double.Parse`, which takes `1,000` as 1000 (`console parse double
    // [1,000] -> 1000`).
    say(
        &client,
        &base,
        &id,
        "set%20water%20height%201%2C000%20-1%20-1",
    )
    .await;
    assert_eq!(
        drain(&client, &base, &id).await,
        NOTHING_NEW,
        "a water height the pin parses served a line"
    );
    match queued.recv().await.expect("the queued write") {
        RegionWriteJob::Console(ConsoleWrite::Water { height }) => {
            assert_eq!(height, 1000.0, "`1,000` was not read as 1000");
        }
        _ => panic!("`set water height` queued something that is not a console write"),
    }

    // ---- phase 8: the corner refuses the separator the heights take ----
    // 201 is `int.Parse` under `NumberStyles.Integer`, which carries no group
    // separator, so a comma in `<corner>` throws where the same comma in `<min>`
    // is 1000 — the one difference between the command's own three parses that an
    // operator can see. The fixture's three rows are
    // `console parse int [1,000] -> EX:FormatException`,
    // `console parse single [1,000] -> 1000` and
    // `console parse double [1,000] -> 1000`.
    say(
        &client,
        &base,
        &id,
        "set%20terrain%20heights%201%2C000%202%2030%20-1%20-1",
    )
    .await;
    let served = drain(&client, &base, &id).await;
    assert!(served.contains(&served_usage(HEIGHTS_USAGE)), "{served}");
    assert!(
        matches!(queued.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "a corner that will not parse queued a write"
    );

    // ---- phase 9: a height that will not parse is the usage line ----
    say(
        &client,
        &base,
        &id,
        "set%20terrain%20heights%200%20abc%2030%20-1%20-1",
    )
    .await;
    let served = drain(&client, &base, &id).await;
    assert!(served.contains(&served_usage(HEIGHTS_USAGE)), "{served}");
    assert!(
        matches!(queued.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "a bad height queued a write"
    );

    // ---- phase 10: the same separator in `<min>` queues, and prints nothing ----
    say(
        &client,
        &base,
        &id,
        "set%20terrain%20heights%20-1%201%2C000%2030%20-1%20-1",
    )
    .await;
    assert_eq!(
        drain(&client, &base, &id).await,
        NOTHING_NEW,
        "a setter that wrote served a line; the pin's four print nothing"
    );
    match queued.recv().await.expect("the queued write") {
        RegionWriteJob::Console(ConsoleWrite::Heights { corner, low, high }) => {
            assert_eq!(corner, ALL_CORNERS, "corner -1 is not all corners");
            assert_eq!(
                (low, high),
                (1000.0, 30.0),
                "phase 8 refused the separator in the corner and this is the same text in the height"
            );
        }
        _ => panic!("`set terrain heights` queued something that is not a console write"),
    }

    // ---- phase 11: the console is still up after a throw ----
    let read = client
        .post(format!("{base}/ReadResponses/{id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(read.status(), reqwest::StatusCode::OK);
    assert_eq!(
        read.text().await.unwrap(),
        NOTHING_NEW,
        "the session closed after a throw"
    );

    // ---- phase 12: the command text is bounded before any handler sees it ----
    // The five handlers take `body: String`, and `DefaultBodyLimit` applies to
    // exactly the `Bytes` and `String` extractors and no other
    // (`crates/ferroan-services/src/asset/http.rs` 85-86 records that), so the
    // console's own default bound — 2 MiB — is the whole of what stops a command
    // body, and it is measured here rather than quoted. The estate commands add
    // no copy of their own: the arguments are splits of this text, and every
    // parse bounds the value it answers (`parse_int` to `i32`, the two number
    // grammars to what the type holds, `parse_uuid_head` to 16 bytes).
    let huge = "a".repeat(2 * 1024 * 1024 + 1024);
    let over = client
        .post(format!("{base}/SessionCommand/"))
        .body(format!("ID={id}&COMMAND=set water height {huge}"))
        .send()
        .await
        .expect("the oversized request answered");
    assert_eq!(
        over.status(),
        reqwest::StatusCode::PAYLOAD_TOO_LARGE,
        "the console took a command body past its bound"
    );
    // The refusal is the bound and not a handler that ran and failed: nothing
    // reached the queue, which is what separates a 413 from the usage line the
    // throws of phases 2, 8 and 9 answer.
    assert!(
        matches!(queued.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "a refused body still reached the module"
    );
    // And the session is still up, which is the half that matters: a refused
    // body must not cost the operator their session, the way the throws of
    // phases 2, 8 and 9 did not.
    let answer = say(&client, &base, &id, "set%20water%20height%2025").await;
    assert!(answer.contains("<Result>OK</Result>"), "{answer}");
}
