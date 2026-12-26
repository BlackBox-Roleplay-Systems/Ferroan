// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q804: the console's confirm-prompt channel over the wire, against the bytes the
//! pinned C# console records.
//!
//! The fixture is [tools/console-prompt-oracle](../../../tools/console-prompt-oracle/README.md)'s:
//! the pin's own `RemoteConsole`, `ConsoleBase` and `CommandConsole` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, driven through the four HTTP forms
//! with a test command as the caller. This file drives Ferroan's console the same
//! five ways over a real listener and requires the same lines.
//!
//! One drive test, because `ferroan_log::install` takes the process's tracing
//! subscriber once and the scrollback is shared per process: the cases run in the
//! fixture's order and each opens the sessions the fixture's case opened, so each
//! reads only its own lines. `crates/ferroan-region/tests/estate_console_dispatch.rs`
//! is the same shape for the same reason. The second test function drives no
//! console — it hands `compare_posts` two lists it builds itself — so it needs
//! no subscriber and shares no scrollback.
//!
//! What this file cannot show is the end the pin leaves waiting and never
//! answers: a wait nobody ends. `RemoteConsole.cs` 281 has no deadline, so
//! there is no pin behaviour to record against and
//! `crates/ferroan-log/src/console.rs`'s own tests carry it, under
//! `console.prompt-wait`. The server stopping has no pin counterpart either —
//! the process simply ends — but Ferroan's end of it is witnessed here through
//! its own path: the last leg parks a handler in `ask`, drops the `Guard`
//! itself and requires the handler's line to say `ended Stopped`, which is the
//! `Guard::drop` call site's witness, in production nothing else calling
//! `stop`. The close is the other case and it is recorded: the pin's
//! `HandleHttpCloseSession` 464–509 touches no console state, so the question
//! stays open and the closed session's own post is refused, and the case below
//! drives Ferroan's release of that question and says where the two cannot
//! agree.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use serde_json::Value;

const FIXTURE: &str = include_str!("../../../fixtures/console-prompt/observations.json");
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
const USER: &str = "console-prompt-test-user";
const PASS: &str = "console-prompt-test-pass";
const ASK_HELP: &str = r#"<Level Name="ask"><Level Name="fixture"/></Level>"#;
const SHOW_HELP: &str = r#"<Level Name="show"><Level Name="fixture"/></Level>"#;
/// How long a wait for the question line runs before the case fails. The wait is
/// on the scrollback, never on a duration that changes what is compared.
const QUESTION_BUDGET: Duration = Duration::from_secs(30);

#[tokio::test]
async fn the_console_answers_every_case_the_pin_records() {
    let fixture: Value = serde_json::from_str(FIXTURE).expect("the fixture is JSON");
    assert_eq!(
        fixture["revision"].as_str(),
        Some(PIN),
        "the fixture is not the recording at the pin"
    );
    let cases = fixture["cases"].as_array().expect("the cases");
    assert_eq!(cases.len(), 5, "the recording holds five cases");

    let settings = ferroan_log::Settings::remote_console("ferroan-log", USER, PASS);
    let guard = ferroan_log::install(&settings).expect("the log installs");

    // The test caller, in the shape `LandManagementModule.HandleClearCommand`
    // 2718–2735 gives: prompt, decide on the answer, output. It clears no land —
    // that is Q703's — and the question and the default are the fixture's, so the
    // recording's own strings are what this handler prompts with.
    let question = cases[0]["question"]
        .as_str()
        .expect("the question")
        .to_owned();
    let default = cases[0]["default"]
        .as_str()
        .expect("the default")
        .to_owned();
    for case in cases {
        assert_eq!(case["question"].as_str(), Some(question.as_str()));
        assert_eq!(case["default"].as_str(), Some(default.as_str()));
    }
    guard.register_console_prompt_command(&["ask", "fixture"], ASK_HELP, {
        let question = question.clone();
        let default = default.clone();
        move |_args, handle| {
            // One line, as the oracle's caller writes it: the answer verbatim and
            // the decision `LandManagementModule.cs` 2726 makes on it. A Ferroan
            // handler returns one string and `run_command` writes one scrollback
            // line, so a caller that emitted two would leave the second with no
            // counterpart to compare.
            let (answered, decision) = match handle.ask(&question, &default) {
                ferroan_log::Answer::Text(text) => {
                    let confirmed = text.eq_ignore_ascii_case("y");
                    (text, if confirmed { "confirmed" } else { "aborted" })
                }
                ended => (format!("ended {ended:?}"), "aborted"),
            };
            format!("ask fixture answered [{answered}] = {decision}")
        }
    });
    // Registered so that a post resolved as a command instead of fed to the open
    // question leaves its line behind: case 3 requires that it does not.
    guard.register_console_command(&["show", "fixture"], SHOW_HELP, |_args| {
        "show fixture ran".to_owned()
    });

    let router = guard.console_router().expect("the console is served");
    let listen = ferroan_log::listen(router)
        .await
        .expect("the console listens");
    let console = Console::new(format!("http://{}", listen.addr));

    for case in cases {
        let name = case["name"].as_str().expect("the case name");
        match name {
            "the-question-line-and-the-y-answer" => {
                answered(&console, case, "y").await;
            }
            "the-default-on-an-empty-answer" => {
                answered(&console, case, "").await;
            }
            "an-ordinary-command-while-a-question-is-open" => {
                let window = answered(&console, case, "show fixture").await;
                assert!(
                    !window.iter().any(|line| line.text == "show fixture ran"),
                    "the post was resolved as a command: {window:?}"
                );
            }
            "a-second-session-answers" => {
                second_session(&console, case, "Y").await;
            }
            "the-asking-session-closes-while-a-question-is-open" => {
                closed_session(&console, case).await;
            }
            other => panic!("the recording holds no drive for {other}"),
        }
    }

    // The last leg is the `Guard`'s own `Drop`, and it is this file's witness
    // for the one production path that releases a handler still waiting when
    // the server goes away: `stop()` runs from `Drop` and nothing in production
    // runs it, so a question is parked here, the `Guard` is dropped with the
    // handler in `ask`, and the handler's line must say `ended Stopped`. The
    // unit test in `crates/ferroan-log/src/console.rs` calls `state.stop()`
    // directly, and before this leg existed deleting the `Drop` block left
    // every test in the crate green — measured — while a dropped server left a
    // parked handler until the 300 s bound reported `ended TimedOut`. The
    // listener stays up until the dispatch is answered, the reply needing a
    // live server, and goes down after.
    let asker = console.session().await;
    let asking = console.spawn_command(&asker, "ask fixture");
    let mut collected = Vec::new();
    // The scrollback carries the full prompt, the question with the default
    // suffix `ConsoleBase.cs` 146 formats, so the wait is on the recording's
    // own question line and not on the bare `question` field.
    wait_for_question(&console, &asker, &question_line(&cases[0]), &mut collected).await;
    drop(guard);
    let reply = asking.await.expect("the dispatch finished");
    assert_eq!(reply.0, 200, "{}", reply.1);
    let after = read(&console, &asker).await;
    assert!(
        after
            .iter()
            .any(|line| line.text == "ask fixture answered [ended Stopped] = aborted"),
        "the Guard's drop did not release the parked handler: {after:?}"
    );
    drop(listen);
}

/// The comparison takes the drive and not the replies. `compare_posts` is handed
/// the close case's forms in drive order — what recording a form when the request
/// is sent produces whatever order the replies arrive in — and the recording
/// compares clean. The same recording handed the reply order the old list was in,
/// with the `/CloseSession/` reply beating the `ask` post's — a scheduler's
/// choice and not a property of correctness — reddens on the path assertion: the
/// two forms' replies are the same OK document, so the status, content type and
/// body comparisons pass on the swap and only the path tells them apart. This is
/// the window the first-pass review's finding named, and the deterministic
/// witness for the assertion.
#[test]
fn compare_posts_takes_the_drive_order_and_catches_the_reply_order() {
    let fixture: Value = serde_json::from_str(FIXTURE).expect("the fixture is JSON");
    let case = &fixture["cases"][4];
    assert_eq!(
        case["name"].as_str(),
        Some("the-asking-session-closes-while-a-question-is-open")
    );
    let recorded = case["posts"].as_array().expect("the posts");
    let form = |index: usize| Driven {
        path: recorded[index]["path"].as_str().expect("a path").to_owned(),
        reply: std::sync::Arc::new(std::sync::Mutex::new(Some((
            recorded[index]["status"].as_u64().expect("a status") as u16,
            recorded[index]["contentType"]
                .as_str()
                .expect("a type")
                .to_owned(),
            recorded[index]["body"].as_str().expect("a body").to_owned(),
        )))),
    };

    // Drive order: the `ask` post's entry sits third, where it was driven, and
    // its reply is filled in whenever it arrives.
    let drive = Console::new("http://127.0.0.1:9".to_owned());
    for index in [0usize, 1, 2, 3, 4] {
        drive
            .driven
            .lock()
            .expect("the driven forms")
            .push(form(index));
    }
    compare_posts(&drive, case);

    // Reply order: `/CloseSession/` where the recording holds the `ask` form.
    let reply_order = Console::new("http://127.0.0.1:9".to_owned());
    for index in [0usize, 1, 3, 2, 4] {
        reply_order
            .driven
            .lock()
            .expect("the driven forms")
            .push(form(index));
    }
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        compare_posts(&reply_order, case)
    }));
    assert!(
        caught.is_err(),
        "the reply-order list compared clean: the path assertion has no teeth"
    );
}

/// One case whose answer is posted by the session that asked: the question line,
/// the answer's echo, the handler's two lines, and the two `/SessionCommand/`
/// replies.
async fn answered(console: &Console, case: &Value, answer: &str) -> Vec<Line> {
    let asker = console.session().await;
    let asking = console.spawn_command(&asker, "ask fixture");
    let mut collected = Vec::new();
    wait_for_question(console, &asker, &question_line(case), &mut collected).await;
    let (status, kind, body) = console.command(&asker, answer).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(kind, "text/xml", "{body}");
    let reply = asking.await.expect("the dispatch finished");
    assert_eq!(reply.0, 200, "{}", reply.1);
    collected.extend(read(console, &asker).await);
    compare(console, case, &collected)
}

/// One case whose answer is posted by a session that never asked: `m_InputData`
/// and `m_DataEvent` are fields of the console and not of a `ConsoleConnection`
/// (`RemoteConsole.cs` 116–125), so the second session's post answers the first
/// session's question.
async fn second_session(console: &Console, case: &Value, answer: &str) -> Vec<Line> {
    let asker = console.session().await;
    let other = console.session().await;
    let asking = console.spawn_command(&asker, "ask fixture");
    let mut collected = Vec::new();
    wait_for_question(console, &asker, &question_line(case), &mut collected).await;
    let (status, _, body) = console.command(&other, answer).await;
    assert_eq!(status, 200, "{body}");
    let reply = asking.await.expect("the dispatch finished");
    assert_eq!(reply.0, 200, "{}", reply.1);
    collected.extend(read(console, &asker).await);
    compare(console, case, &collected)
}

/// The case where the recording holds the pin's half and Ferroan's half has no
/// counterpart in it: the asking session closes, its own post is refused, and the
/// question is still open with only its own line on the console. Ferroan releases
/// the wait instead of leaving it, so the handler's line is there beside the pin's
/// and says which end it hit, and the window is one line longer than the recording's.
async fn closed_session(console: &Console, case: &Value) {
    let asker = console.session().await;
    // The session that reads the scrollback after the asker is gone. Drained here,
    // so its cursor sits before the question and its poll returns the case.
    let other = console.session().await;
    let asking = console.spawn_command(&asker, "ask fixture");
    let mut collected = Vec::new();
    wait_for_question(console, &other, &question_line(case), &mut collected).await;

    // `HandleHttpCloseSession` (464–509) answers 200 with the OK document.
    let (status, kind, body) = console.close(&asker).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(kind, "text/xml", "{body}");
    assert!(body.contains("<Result>OK</Result>"), "{body}");

    // The closed session's own post is refused, as `SessionCommand` refuses an
    // unknown id (542–546): 404, `text/plain`, no body.
    let (status, kind, body) = console.command(&asker, "y").await;
    assert_eq!(status, 404, "{body}");
    assert_eq!(kind, "text/plain", "{body}");
    assert!(body.is_empty(), "{body}");

    // The ask dispatch, reaped before the window is read: the close released the
    // wait (`Answer::SessionGone`), the handler wrote its line and the dispatch
    // finished, and the reply — the recording's third form, in the drive's own
    // order — has arrived by the time it is awaited. The handler's line is on
    // the console before `run_command` answers the post, so the read below sees
    // it and the assertion is not a race against the handler's completion.
    let reply = asking.await.expect("the dispatch finished");
    assert_eq!(reply.0, 200, "{}", reply.1);

    collected.extend(read(console, &other).await);
    let window = window_lines(&collected, &question_line(case));
    let recorded = case["lines"].as_array().expect("the lines");
    assert_eq!(
        window.len(),
        recorded.len() + 1,
        "the released question carries the handler's line beside the pin's: {window:?}"
    );
    assert!(
        window
            .last()
            .expect("a line")
            .text
            .contains("ended SessionGone"),
        "the handler was not told the session went: {window:?}"
    );
    assert!(
        !window.iter().any(|line| line.input),
        "an answer was echoed for a question nobody gave: {window:?}"
    );
    compare_posts(console, case);

    // The oracle's release post, which `Driver.Dispose` posts through a live
    // session and does not record ("the release is not a posted form"):
    // Ferroan's wait was already released by the close above, so this post is a
    // command on a live session, and it lands after the comparison the same way
    // the release sits beside the recording's.
    let (status, _, body) = console.command(&other, "y").await;
    assert_eq!(status, 200, "{body}");
}

/// The recording's question line, and the check that its first line is one.
fn question_line(case: &Value) -> String {
    let first = &case["lines"][0];
    assert_eq!(
        (
            first["prompt"].as_bool(),
            first["command"].as_bool(),
            first["input"].as_bool(),
            first["level"].as_str(),
        ),
        (Some(true), Some(false), Some(false), Some("")),
        "the recording's first line is not a question line: {first:?}"
    );
    first["text"]
        .as_str()
        .expect("the question text")
        .to_owned()
}

/// Waits for the question line through the reader's polls, collecting every line
/// they return. The reader's cursor moves, so the collection is the witness and
/// not the last poll.
async fn wait_for_question(
    console: &Console,
    reader: &str,
    question: &str,
    collected: &mut Vec<Line>,
) {
    let deadline = Instant::now() + QUESTION_BUDGET;
    loop {
        collected.extend(read(console, reader).await);
        if collected.iter().any(|line| line.text == question) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the question never arrived: {collected:?}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn read(console: &Console, id: &str) -> Vec<Line> {
    let (status, _, body) = console.poll(id).await;
    assert_eq!(status, 200, "{body}");
    parse_lines(&body)
}

/// The lines from the case's question line on, and no earlier: each session is
/// drained when it opens, so what is left is the case and nothing of the four
/// before it.
fn window_lines<'a>(collected: &'a [Line], question: &str) -> &'a [Line] {
    let hits = collected
        .iter()
        .filter(|line| line.text == question)
        .collect::<Vec<_>>();
    assert_eq!(
        hits.len(),
        1,
        "the question line is not once: {collected:?}"
    );
    let start = collected
        .iter()
        .position(|line| line.text == question)
        .expect("the question line");
    &collected[start..]
}

/// Compares Ferroan's lines and forms with the recording's, field by field.
fn compare(console: &Console, case: &Value, collected: &[Line]) -> Vec<Line> {
    let recorded = case["lines"].as_array().expect("the lines");
    let window = window_lines(collected, &question_line(case));
    assert_eq!(
        window.len(),
        recorded.len(),
        "the case produced a different number of lines: {window:?}"
    );
    // The line number is the pin's counter, `Output` pre-incrementing from 0
    // (`RemoteConsole.cs` 229), and Ferroan's counts the same way from its own
    // first line. The two do not start together — Ferroan pushes a prompt when a
    // session opens and the pin does not, and the pin echoes a dispatched command
    // as input at 309 where Ferroan echoes only `show version` — so the number is
    // recorded as evidence and the order it witnesses is what is compared.
    assert!(
        recorded
            .windows(2)
            .all(|pair| pair[0]["number"].as_u64().expect("a number")
                < pair[1]["number"].as_u64().expect("a number")),
        "the recording's line numbers do not increase"
    );
    assert!(
        window
            .windows(2)
            .all(|pair| pair[0].number < pair[1].number),
        "Ferroan's line numbers do not increase: {window:?}"
    );
    for (theirs, ours) in recorded.iter().zip(window) {
        let number = theirs["number"].as_u64().expect("a number");
        let context = format!("line {number} of {}", case["name"].as_str().expect("name"));
        assert_eq!(
            theirs["prompt"].as_bool(),
            Some(ours.prompt),
            "{context}: Prompt"
        );
        assert_eq!(
            theirs["command"].as_bool(),
            Some(ours.command),
            "{context}: Command"
        );
        assert_eq!(
            theirs["input"].as_bool(),
            Some(ours.input),
            "{context}: Input"
        );
        assert_eq!(
            theirs["text"].as_str(),
            Some(ours.text.as_str()),
            "{context}: text"
        );
        assert_eq!(
            theirs["level"].as_str(),
            Some(""),
            "{context}: the pin's level"
        );
        // The level is compared against the recording for the console's own
        // lines — the question and the answer echo — and not at all for the
        // handler's own line. The pin writes `String.Empty` for every `Output`
        // (`RemoteConsole.cs` 224–225, with 270 and 276 passing it and 309 for
        // the echo), and Ferroan's `run_command` writes the handler's line at
        // `Info` — a divergence that predates this item and that
        // `crates/ferroan-region/src/status.rs` 1701 holds for `monitor report`.
        // Asserting Ferroan's own `Info` here would take the one field the two
        // sides differ on from the code under test instead of the reference, so
        // the handler's line compares no level and the divergence is an
        // unasserted known gap recorded in
        // `docs/testing/oracles/console-prompt.md` and `docs/found/Q804.md`.
        // The guard on Ferroan's side is the crate's own unit test,
        // `a_question_is_put_on_the_console_and_the_next_post_answers_it`,
        // where `run_command`'s level is the thing under change.
        if ours.prompt || ours.input {
            assert_eq!(
                theirs["level"].as_str(),
                Some(ours.level.as_str()),
                "{context}: level"
            );
        }
    }
    // What the handler received, which is the channel's whole point: the typed
    // answer, or the default when the answer was empty (`ConsoleBase.cs` 147–148).
    let expected = case["answer"].as_str().expect("the answer");
    let confirmed = expected.eq_ignore_ascii_case("y");
    assert!(
        window.iter().any(|line| line.text
            == format!(
                "ask fixture answered [{expected}] = {}",
                if confirmed { "confirmed" } else { "aborted" }
            )),
        "the handler did not receive {expected:?}: {window:?}"
    );
    compare_posts(console, case);
    window.to_vec()
}

/// Compares the HTTP forms the case drove, in the order it drove them: the path
/// first, then the status and content type of every one, and the body of every
/// one but `/StartSession/`, whose session id, prompt and help tree are Ferroan's
/// own. The path is compared because the recording's forms are not all alike —
/// a positional zip that took the path only from the recording would pass on
/// `/CloseSession/` lined up against the `ask` post, both answered with the same
/// OK document. A poll is not a form the console's handlers answer with a reply
/// document, so `Console::poll` does not record one.
fn compare_posts(console: &Console, case: &Value) {
    let recorded = case["posts"].as_array().expect("the posts");
    let driven = console.driven.lock().expect("the driven forms");
    assert_eq!(
        driven.len(),
        recorded.len(),
        "the case drove a different number of forms: {:?}",
        driven
            .iter()
            .map(|form| form.path.as_str())
            .collect::<Vec<_>>()
    );
    for (theirs, ours) in recorded.iter().zip(driven.iter()) {
        let path = theirs["path"].as_str().expect("a path");
        let context = format!("{path} of {}", case["name"].as_str().expect("name"));
        assert_eq!(
            ours.path, path,
            "{context}: the case drove {} in its place",
            ours.path
        );
        let reply = ours.reply.lock().expect("the driven reply").clone();
        let Some((status, kind, body)) = reply else {
            panic!("{context}: the form was driven but its reply never arrived");
        };
        assert_eq!(
            theirs["status"].as_u64(),
            Some(u64::from(status)),
            "{context}: status"
        );
        assert_eq!(
            theirs["contentType"].as_str(),
            Some(kind.as_str()),
            "{context}: content type"
        );
        if path == "/StartSession/" {
            assert!(body.contains("<SessionID>"), "{context}: {body}");
            assert!(body.contains("<HelpTree>"), "{context}: {body}");
            continue;
        }
        assert_eq!(
            theirs["body"].as_str(),
            Some(body.as_str()),
            "{context}: body"
        );
    }
    drop(driven);
    console.driven.lock().expect("the driven forms").clear();
}

#[derive(Clone)]
struct Console {
    client: reqwest::Client,
    base: String,
    /// Every form driven since the last `compare_posts`, in drive order. A form
    /// is recorded when the request is sent and its reply is filled in when it
    /// arrives, because the `ask` post answers after the case's later forms and a
    /// list in reply order would line it up against the wrong recorded entry. A
    /// poll is not one: `HandleHttpUnknownSession` (512–521) answers a poll for a
    /// session that is gone, and the oracle's drains are not recorded either.
    driven: std::sync::Arc<std::sync::Mutex<Vec<Driven>>>,
}

/// One driven form: the path, recorded when the request is sent, and the reply
/// behind its own lock, filled in when it arrives. The reply is compared by the
/// entry it was driven with and not by a position in the list, so one that
/// arrives after `compare_posts` has run fills its own entry and is never read —
/// the close case's trailing post lands after the comparison, the way the
/// oracle's release sits beside its recording.
struct Driven {
    path: String,
    reply: std::sync::Arc<std::sync::Mutex<Option<(u16, String, String)>>>,
}

impl Console {
    fn new(base: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            base,
            driven: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        }
    }

    /// Opens a session and drains its first poll, so its cursor sits at the line
    /// the console is at and the case's own lines are what the polls return. The
    /// drain is a poll and is not recorded as a form.
    async fn session(&self) -> String {
        let id = self.start().await;
        let _ = self.poll(&id).await;
        id
    }

    async fn start(&self) -> String {
        let (status, _, body) = self
            .post("/StartSession/", &format!("USER={USER}&PASS={PASS}"))
            .await;
        assert_eq!(status, 200, "{body}");
        let id = between(&body, "<SessionID>", "</SessionID>").expect("a session id");
        uuid_shape(id);
        id.to_owned()
    }

    async fn command(&self, id: &str, text: &str) -> (u16, String, String) {
        self.post("/SessionCommand/", &format!("ID={id}&COMMAND={text}"))
            .await
    }

    async fn close(&self, id: &str) -> (u16, String, String) {
        self.post("/CloseSession/", &format!("ID={id}")).await
    }

    async fn poll(&self, id: &str) -> (u16, String, String) {
        self.send(&format!("/ReadResponses/{id}"), "").await
    }

    /// The `ask fixture` post, which does not answer until the question is
    /// answered: `session_command` awaits the dispatch and the dispatch awaits the
    /// handler, and the handler is waiting for the post that answers it.
    fn spawn_command(&self, id: &str, text: &str) -> tokio::task::JoinHandle<(u16, String)> {
        let console = self.clone();
        let id = id.to_owned();
        let text = text.to_owned();
        tokio::spawn(async move {
            let (status, _, body) = console.command(&id, &text).await;
            (status, body)
        })
    }

    async fn post(&self, path: &str, body: &str) -> (u16, String, String) {
        // The form is recorded when the request is sent, not when its reply
        // arrives: the `ask` post answers only once the question is answered,
        // after the case's `/CloseSession/` and 404 posts, and a list in reply
        // order would compare the recording's forms against the wrong replies.
        // The pin's own list is in drive order for the same reason its driver is
        // synchronous — every `Post` returns before the next form is driven
        // (`Driver.cs` 202–207), the `ask` command's reply being the queue's
        // `200` and not the handler's end.
        let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        self.driven.lock().expect("the driven forms").push(Driven {
            path: path.to_owned(),
            reply: std::sync::Arc::clone(&slot),
        });
        let reply = self.send(path, body).await;
        *slot.lock().expect("the driven reply") = Some(reply.clone());
        reply
    }

    async fn send(&self, path: &str, body: &str) -> (u16, String, String) {
        let reply = self
            .client
            .post(format!("{}{path}", self.base))
            .header(
                reqwest::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(body.to_owned())
            .send()
            .await
            .unwrap_or_else(|error| panic!("{path}: {error}"));
        let status = reply.status().as_u16();
        let kind = reply
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let text = reply.text().await.unwrap_or_default();
        (status, kind, text)
    }
}

/// One `<Line>` element as `/ReadResponses` sends it.
#[derive(Clone, Debug)]
struct Line {
    number: u64,
    level: String,
    prompt: bool,
    command: bool,
    input: bool,
    text: String,
}

fn parse_lines(body: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("<Line ") {
        rest = &rest[start + "<Line ".len()..];
        let open_end = rest.find('>').expect("an open tag");
        let open = &rest[..open_end];
        rest = &rest[open_end + 1..];
        let close = rest.find("</Line>").expect("a close tag");
        let text = &rest[..close];
        rest = &rest[close + "</Line>".len()..];
        out.push(Line {
            number: attr(open, "Number").parse().expect("a number"),
            level: attr(open, "Level").to_owned(),
            prompt: flag(open, "Prompt"),
            command: flag(open, "Command"),
            input: flag(open, "Input"),
            text: unescape(text),
        });
    }
    out
}

fn attr<'a>(open: &'a str, name: &str) -> &'a str {
    let needle = format!("{name}=\"");
    let start = open
        .find(&needle)
        .unwrap_or_else(|| panic!("{open} holds no {name}"))
        + needle.len();
    let end = start + open[start..].find('"').expect("a closing quote");
    &open[start..end]
}

fn flag(open: &str, name: &str) -> bool {
    attr(open, name) == "true"
}

/// The four entities `xml_escape` in `crates/ferroan-log/src/console.rs` writes,
/// undone in the order that cannot mistake `&amp;lt;` for `&lt;`. It is cited by
/// name and not by a line range because this item moves the function.
fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let rest = &text[from..];
    let to = rest.find(end)?;
    Some(&rest[..to])
}

/// The session id is a UUID, as `HandleHttpStartSession` 417 assigns one.
fn uuid_shape(id: &str) {
    assert_eq!(id.len(), 36, "{id} is not a UUID");
    assert_eq!(id.matches('-').count(), 4, "{id} is not a UUID");
    assert!(
        id.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '-'),
        "{id} is not a UUID"
    );
}
