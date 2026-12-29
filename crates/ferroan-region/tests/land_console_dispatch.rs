// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The land console's two commands through the real console dispatch (Q703): the
//! registration `startup.rs` performs, a live `ferroan_log::Guard`, the session
//! and the two commands over HTTP, and what each one serves.
//!
//! The dispatch under test is production's: the word-prefix match
//! `CommandConsole.ResolveCommand` makes of the typed words, the
//! `spawn_blocking` thread `run_command` puts a handler on — which is where
//! `land clear`'s `Pending::blocking_wait` and `ConsoleHandle::ask` are both
//! safe — and the asking registration `Guard::register_console_prompt_command`
//! gives, because the pin's handler runs `MainConsole.Instance.Prompt`
//! (`LandManagementModule.cs` 2723-2724) and not a plain answer.
//! `crates/ferroan-region/tests/estate_console_dispatch.rs` is the same shape for
//! the same two reasons: `ferroan_log::install` initialises the process-wide
//! subscriber once, so this is its own binary, and the scrollback is shared per
//! process while `/ReadResponses` drains it with a per-session cursor, so two
//! tests here would read each other's lines. The phases below therefore run in
//! order and each one drains what the last left.
//!
//! The frame holds no parcel map, and that is this file's own witness and not a
//! limit on what an integration test can reach: `ferroan_scene`'s map builders are
//! `#[doc(hidden)] pub` for region tests, and
//! `crates/ferroan-region/tests/land_console_parcels.rs` is the same wiring over a
//! frame that holds one, where `land show`'s two report legs are answered. What
//! that costs and what it leaves: the reset itself, its two queues, the viewer
//! sends and the restart are witnessed in
//! `crates/ferroan-scene/src/frame/tests/land_console.rs`, behind the frame's own
//! door. What is witnessed here is the wiring and nothing else — that both
//! commands are registered and served once each, that `land clear` asks the
//! pin's question over the name the registration captured, that an `n` takes
//! 2733's leg and a `y` reaches the frame, that a frame holding no parcels
//! refuses instead of claiming a clear, and that `land show`'s legs serve the
//! summary's header and table header with no parcels under them, the raw-text
//! complaint, 2757-2760's not-found and the extra words 2750 leaves unread.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use ferroan_region::land_console::{LandConsole, register_land_commands};
use ferroan_scene::TerrainFrame;

const USER: &str = "land-console-test-user";
const PASS: &str = "land-console-test-pass";
/// The region's name, which the registration captures and both of `land clear`'s
/// lines carry (`m_scene.Name`, 2723, 2729, 2733). The frame is started without a
/// region info model, so nothing here but the captured text names the region and
/// a handler that read the frame's own sim name instead would answer an empty
/// one.
const REGION: &str = "LandDispatch";
/// 2723's question over 2724's default, as `ConsoleBase.Prompt` (142-151) puts
/// them: `String.Format("{0} [{1}]: ", p, def)`.
const QUESTION: &str =
    "Are you sure that you want to clear all land parcels from LandDispatch (y or n) [n]: ";
/// The console's four built-in commands (`help_tree`, `console.rs` 941-947) and
/// this module's two, and nothing between them.
const COMMANDS: usize = 6;
/// How long a wait for the question line runs before the phase fails. The wait is
/// on the scrollback, never on a duration that changes what is compared.
const QUESTION_BUDGET: Duration = Duration::from_secs(30);

#[tokio::test]
async fn the_land_console_commands_answer_through_the_console_router() {
    let frame = std::sync::Arc::new(TerrainFrame::start_without_map().unwrap());
    let settings = ferroan_log::Settings::remote_console("ferroan-region", USER, PASS);
    let guard = ferroan_log::install(&settings).expect("the console log guard");
    register_land_commands(&guard, LandConsole::new(frame, REGION));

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

    /// Poll the scrollback until the question line arrives.
    async fn wait_for_question(client: &reqwest::Client, base: &str, id: &str) -> String {
        let deadline = tokio::time::Instant::now() + QUESTION_BUDGET;
        loop {
            let served = drain(client, base, id).await;
            if served.contains(QUESTION) {
                return served;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the question never arrived: {served}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The `land clear` post, which does not return until the question is
    /// answered: `SessionCommand` awaits the dispatch, the dispatch awaits the
    /// handler, and the handler is waiting for the post that answers it.
    fn spawn_clear(
        client: &reqwest::Client,
        base: &str,
        id: &str,
    ) -> tokio::task::JoinHandle<String> {
        let client = client.clone();
        let base = base.to_owned();
        let id = id.to_owned();
        tokio::spawn(async move { say(&client, &base, &id, "land%20clear").await })
    }

    // ---- the session, and the tree both registrations put in it ----
    let start = client
        .post(format!("{base}/StartSession/"))
        .body(format!("USER={USER}&PASS={PASS}"))
        .send()
        .await
        .unwrap();
    assert_eq!(start.status(), reqwest::StatusCode::OK);
    let start = start.text().await.unwrap();
    // Each registration contributes its own tree, so each help text is served
    // exactly once and the module both carry appears twice. `command_help`
    // concatenates every registration's fragment onto the console's built-in
    // tree (`console.rs` 169-180), so a module that handed the console the whole
    // tree at each of its two registrations would serve it twice over and a
    // `contains` would still say yes. The counts are the assertion.
    for help in [
        "<HelpText>land clear</HelpText>",
        "<HelpText>land show [&lt;local-land-id&gt;]</HelpText>",
    ] {
        assert_eq!(
            start.matches(help).count(),
            1,
            "{help} is not served exactly once: {start}"
        );
    }
    assert_eq!(
        start.matches("<Module>Land</Module>").count(),
        2,
        "the two registrations do not each carry their own: {start}"
    );
    assert_eq!(start.matches("<Command>").count(), COMMANDS, "{start}");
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

    // ---- phase 1: `land clear` asks 2723's question and an `n` takes 2733 ---
    let asking = spawn_clear(&client, &base, &id);
    let question = wait_for_question(&client, &base, &id).await;
    assert!(
        question.contains(&format!(
            "Prompt=\"true\" Command=\"false\" Input=\"false\">{QUESTION}</Line>"
        )),
        "{question}"
    );
    let answer = say(&client, &base, &id, "n").await;
    assert!(answer.contains("<Result>OK</Result>"), "{answer}");
    let reply = asking.await.expect("the dispatch finished");
    assert!(reply.contains("<Result>OK</Result>"), "{reply}");
    let served = drain(&client, &base, &id).await;
    // The answer echoed as input (`RemoteConsole.cs` 309) and the handler's own
    // line after it, and nothing between.
    assert_eq!(served.matches("<Line ").count(), 2, "{served}");
    assert!(served.contains("Input=\"true\">n</Line>"), "{served}");
    assert!(
        served.contains(&format!(
            "Level=\"Info\" Prompt=\"false\" Command=\"false\" Input=\"false\">Aborting clear of all parcels from {REGION}</Line>"
        )),
        "2733's leg, over the name the registration captured: {served}"
    );

    // ---- phase 2: a `y` reaches the frame, and a frame holding no parcels
    // refuses instead of claiming a clear ----
    let asking = spawn_clear(&client, &base, &id);
    let question = wait_for_question(&client, &base, &id).await;
    assert!(question.contains(QUESTION), "{question}");
    let answer = say(&client, &base, &id, "y").await;
    assert!(answer.contains("<Result>OK</Result>"), "{answer}");
    let reply = asking.await.expect("the dispatch finished");
    assert!(reply.contains("<Result>OK</Result>"), "{reply}");
    let served = drain(&client, &base, &id).await;
    // Three lines and not the two phase 1 served: the refusal warns, and the
    // console mirrors every event at `Settings::default_level`, which is INFO
    // (`ferroan-log`'s layer, `lib.rs` 573-574), so a warning the region logs is
    // a line the operator can read. `land show`'s two report legs are the other
    // side of that: a report is the handler's own answer and not an event, and
    // the no-map leg logs nothing at any level. `Scene::land_snapshot` answers
    // `None` straight off `self.parcels.as_ref()?` with no log at all
    // (`frame/scene_land_console.rs` 234-235, which holds no `tracing` call), and
    // `read_snapshot` warns only where the frame cannot be reached or does not
    // answer (`land_console.rs` 957 and 964) — a region holding no parcel map is
    // neither, so the count stays at phase 1's two lines plus this one.
    assert_eq!(served.matches("<Line ").count(), 3, "{served}");
    assert!(served.contains("Input=\"true\">y</Line>"), "{served}");
    assert!(
        served.contains("Level=\"WARN\""),
        "the refusal logged why: {served}"
    );
    let answer = served
        .find("land console: the region holds no parcels</Line>")
        .expect("the refusal");
    let echo = served.find("Input=\"true\">y</Line>").expect("the echo");
    assert!(
        echo < answer,
        "the answer is echoed before the line it answers: {served}"
    );
    assert!(
        !served.contains(&format!("Cleared all parcels from {REGION}")),
        "a region holding no parcel map is not a region that was cleared: {served}"
    );

    // ---- phase 3: the summary leg serves the header and table header (the pin's
    // `AppendParcelsSummaryReport` always writes them, even with no parcels) ----
    let summary = say(&client, &base, &id, "land%20show").await;
    assert!(summary.contains("<Result>OK</Result>"), "{summary}");
    let served = drain(&client, &base, &id).await;
    assert_eq!(served.matches("<Line ").count(), 1, "{served}");
    assert!(
        served.contains("Land information for"),
        "the summary leg did not write the header: {served}"
    );

    // ---- phase 4: a word that will not parse is the complaint, carrying the raw
    // text 2750-2751 gives. Phase 3's silence and this line are the pair: the
    // same drain sees a line when one is written ----
    let bad = say(&client, &base, &id, "land%20show%20abc").await;
    assert!(bad.contains("<Result>OK</Result>"), "{bad}");
    let served = drain(&client, &base, &id).await;
    assert_eq!(served.matches("<Line ").count(), 1, "{served}");
    assert!(
        served.contains("ERROR: abc is not a valid integer</Line>"),
        "{served}"
    );

    // ---- phase 5: an id the region does not hold answers 2755-2761 ---
    let missing = say(&client, &base, &id, "land%20show%207").await;
    assert!(missing.contains("<Result>OK</Result>"), "{missing}");
    let served = drain(&client, &base, &id).await;
    assert_eq!(served.matches("<Line ").count(), 1, "{served}");
    assert!(
        served.contains("No parcel found with local ID 7</Line>"),
        "{served}"
    );

    // ---- phase 6: the words after the id are ignored, as `args[2]` is the only
    // one 2750 reads ----
    let extra = say(&client, &base, &id, "land%20show%207%20more%20words").await;
    assert!(extra.contains("<Result>OK</Result>"), "{extra}");
    let served = drain(&client, &base, &id).await;
    assert_eq!(served.matches("<Line ").count(), 1, "{served}");
    assert!(
        served.contains("No parcel found with local ID 7</Line>"),
        "the extra words reached the id: {served}"
    );

    // ---- phase 7: the command is two words, so `land` alone is not one ----
    let alone = say(&client, &base, &id, "land").await;
    assert!(alone.contains("<Result>OK</Result>"), "{alone}");
    let served = drain(&client, &base, &id).await;
    assert!(
        served.contains("Invalid command</Line>"),
        "the prefix match took `land` for `land clear` or `land show`: {served}"
    );
}
