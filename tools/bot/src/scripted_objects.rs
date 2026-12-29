// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The witness a scripted-object set leaves behind (Q895, row P4.20d3c).
//!
//! `xtask/src/scripted_objects.rs` installs a set into the region's store and
//! its scripts' source into the asset store the run serves assets from. This is
//! the other half: the one function that proves the scripts actually started.
//!
//! Every script of a set says one fixed line from its `state_entry`. That line
//! alone is not enough. A region starts its stored scripts at region start,
//! before any agent is in the region — `Scene.Inventory.cs` 64-84 at Pin10 runs
//! `CreateScriptInstances` and `ResumeScripts` over every loaded group — so a
//! line said only there is spoken to nobody and is lost to a bot that logs in
//! afterwards. Each script therefore also listens on channel 0 and says the same
//! line again when it hears [`ASK`].
//!
//! An object that is visible but whose script did not start is a failure of the
//! set-up, and this function reports it as one: the `Err` names every line that
//! never arrived rather than saying the run failed.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use crate::scenario::{self, Harness};
use crate::session::Session;
use crate::world::{self, CHAT_SAY};

/// The line a bot says on channel 0 and every script of a set listens for.
///
/// It is deliberately not a witness line: no script says it, and the loader
/// that reads a set refuses a witness line that is this string
/// (`xtask/src/scripted_objects.rs`), so the ask and the answer cannot feed
/// each other round. [`witness`] counts every heard chat whose text is one of
/// the set's lines and cannot tell the two apart, which is why the refusal sits
/// on the side that reads the data.
pub const ASK: &str = "ferroan scripted ask";

/// How long the whole set gets to answer before the missing lines are named.
/// The region has already started the scripts by the time the bot logs in, so
/// this is a wait for a listener to be reached and not for a compile.
const WAIT: Duration = Duration::from_secs(30);

/// One drive step, the same as every scenario's.
const STEP: Duration = Duration::from_millis(100);

/// Log both harness accounts in, ask every script to say its line, and wait
/// until every line [`Harness::scripted_witnesses`] names has been heard.
///
/// The chat type is checked and the text is matched exactly, so a witness line
/// can only be heard from a script of the installed set: the lines are fixed
/// per script and the loader refuses two scripts of one set saying the same
/// line. The source is not compared, because a script's `llSay` carries the
/// object rather than the bot that asked.
pub async fn witness(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let expected: BTreeSet<String> = harness.scripted_witnesses.iter().cloned().collect();
    if expected.is_empty() {
        return Err("the harness was asked to witness a set and names no lines".to_string());
    }
    let (mut speaker, _) = scenario::enter(http, harness, &harness.owner, "last").await?;
    let (mut listener, _) = scenario::enter(http, harness, &harness.chat, "last").await?;

    // Both accounts hear channel 0, so either may be the one the region's echo
    // lands on; the ask is sent once and both inboxes are drained.
    let mut ask = world::say(speaker.agent(), ASK);
    ask.chat_data.channel = 0;
    speaker
        .send(&ask, true)
        .await
        .map_err(|error| error.to_string())?;

    let mut heard: BTreeSet<String> = BTreeSet::new();
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline && heard.len() < expected.len() {
        speaker
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        listener
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        drain(&mut speaker, &expected, &mut heard);
        drain(&mut listener, &expected, &mut heard);
    }

    let missing: Vec<&str> = expected.difference(&heard).map(String::as_str).collect();
    let speaker_out = scenario::leave(harness, &mut speaker, &harness.owner).await;
    let listener_out = scenario::leave(harness, &mut listener, &harness.chat).await;
    speaker_out?;
    listener_out?;

    if !missing.is_empty() {
        return Err(format!(
            "{} of the {} scripted witness lines never arrived, so those scripts did not \
             start: {}",
            missing.len(),
            expected.len(),
            missing.join(", ")
        ));
    }
    Ok(format!(
        "scripted objects: all {} witness lines heard",
        heard.len()
    ))
}

/// Take every witness line this session has heard out of its inbox.
fn drain(session: &mut Session, expected: &BTreeSet<String>, heard: &mut BTreeSet<String>) {
    while let Some(packet) = session.poll_inbox() {
        if let Some((_, _, chat_type, message)) = world::chat_heard(&packet)
            && chat_type == CHAT_SAY
            && expected.contains(&message)
        {
            heard.insert(message);
        }
    }
}
