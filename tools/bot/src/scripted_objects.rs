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
//!
//! # What is waited for
//!
//! A line **and the object that says it**, as a pair ([`Expected`]). The text
//! alone is not evidence about a set. `ChatFromSimulator.chat_data.source_id`
//! carries the sender and `ChatModule.cs` 246 at Pin10 fills it with the sending
//! object's UUID, so a waiter that matched text only would call a line heard from
//! any sender a start: in a copy of the plate set where the plate says both
//! objects' lines and the falling script has a syntax error, the pin logs the
//! compilation failure for the falling object's item and the run still printed
//! `all 2 witness lines heard` and exited 0. Matching the pair is what leaves
//! the second object's line missing when its script does not run.
//!
//! # Who does the waiting
//!
//! The **chat** account, alone. `run_bot` calls this once per leg and ahead of
//! the leg's scenario, and one registered scenario — `login` — compares logins:
//! it reads the estate owner's `setposition` records and counts the owner's
//! circuits. A witness that logged the owner in would post a login the scenario
//! never made and be read as one of its own, so the estate owner is never used
//! here; the reason is spelled out at the call in [`witness`].

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use ferroan_protocol::IncomingPacket;
use uuid::Uuid;

use crate::scenario::{self, Harness};
use crate::session::Session;
use crate::world::{self, CHAT_SAY};

/// The line a bot says on channel 0 and every script of a set listens for.
///
/// It is deliberately not a witness line: no script says it, and the loader
/// that reads a set refuses a witness line that is this string
/// (`xtask/src/scripted_objects.rs`). Since the waiter matches the sender as
/// well as the text, an echo of the ask cannot stand in for a script's own line
/// — the ask comes from the witness's avatar and not from an object of the set —
/// and the refusal is kept as a check on the data rather than as the guard.
pub const ASK: &str = "ferroan scripted ask";

/// How long the whole set gets to answer before the missing lines are named.
/// The region has already started the scripts by the time the bot logs in, so
/// this is a wait for a listener to be reached and not for a compile.
const WAIT: Duration = Duration::from_secs(30);

/// One drive step, the same as every scenario's.
const STEP: Duration = Duration::from_millis(100);

/// One line the witness waits for: the object that must say it, and the line.
#[derive(Clone, Debug)]
pub struct Expected {
    /// The object's `prims.UUID`. That column is the part UUID
    /// (`SQLiteSimulationData.cs` 1740 at Pin10) and it is what
    /// `ChatModule.cs` 246 puts in an object chat's sender, so a heard chat
    /// whose sender is not one of the set's objects is not evidence about them.
    pub object: Uuid,
    /// The fixed line the object's script says. Two scripts of one object may
    /// share it and two objects may not (`xtask/src/scripted_objects.rs`
    /// refuses a repeat), so the pair names one script.
    pub line: String,
}

/// Log the chat account in, ask every script to say its line, and wait until
/// every pair [`Harness::scripted_witnesses`] names has been heard from the
/// object that owes it.
///
/// The chat type is checked and both halves of the pair are matched exactly, so
/// a witness line can only be heard from the script of the installed set that
/// says it.
pub async fn witness(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let expected: BTreeSet<(Uuid, String)> = harness
        .scripted_witnesses
        .iter()
        .map(|expected| (expected.object, expected.line.clone()))
        .collect();
    if expected.is_empty() {
        return Err("the harness was asked to witness a set and names no lines".to_string());
    }

    // One account, and not the estate owner's. A live run's comparisons count
    // logins, and the estate owner is the account they count:
    // `login_capture::verify_login_set_position` keeps the `POST /griduser`
    // `setposition` records whose `UserID` is `live::ESTATE_OWNER` and refuses two
    // of them for one principal and region as ambiguous (`grid_capture.rs`
    // 246-276), and `avatars_capture::prove_owner_appearance` refuses a run whose
    // owner circuit count is not the one `xtask/src/grid.rs` 2910-2914 predicts
    // (`avatars_capture.rs` 397-402). A witness that logged the owner in would be
    // read as one of the scenario's own logins and the scenario would fail on the
    // witness's behalf. The chat account is the one no comparison counts.
    //
    // One account is enough to hear the answer even though the ask is spoken on
    // channel 0 and the reply is `llSay`: `ChatModule.cs` 294-329 at Pin10
    // broadcasts an object's chat through `scene.ForEachScenePresence` to every
    // presence in range and excludes no sender, so the avatar that asked hears
    // what the object replies.
    let (mut session, _) = scenario::enter(http, harness, &harness.chat, "last").await?;

    let mut ask = world::say(session.agent(), ASK);
    ask.chat_data.channel = 0;
    session
        .send(&ask, true)
        .await
        .map_err(|error| error.to_string())?;

    let mut heard: BTreeSet<(Uuid, String)> = BTreeSet::new();
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline && heard.len() < expected.len() {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        drain(&mut session, &expected, &mut heard);
    }

    let missing: Vec<String> = expected
        .difference(&heard)
        .map(|(object, line)| format!("{object} ({line})"))
        .collect();
    let out = scenario::leave(harness, &mut session, &harness.chat).await;
    out?;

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
fn drain(
    session: &mut Session,
    expected: &BTreeSet<(Uuid, String)>,
    heard: &mut BTreeSet<(Uuid, String)>,
) {
    while let Some(packet) = session.poll_inbox() {
        one(&packet, expected, heard);
    }
}

/// Record one packet's witness line, when it carries one.
///
/// Both halves are matched: the chat type, the sender, and the text. The sender
/// is the object's own UUID (`ChatModule.cs` 246 at Pin10), so a line said by an
/// object the set does not name, or by the witness's own avatar echoing the ask,
/// is not a start.
fn one(
    packet: &IncomingPacket,
    expected: &BTreeSet<(Uuid, String)>,
    heard: &mut BTreeSet<(Uuid, String)>,
) {
    if let Some((_, source, chat_type, message)) = world::chat_heard(packet)
        && chat_type == CHAT_SAY
        && expected
            .iter()
            .any(|(object, line)| *object == source && *line == message)
    {
        heard.insert((source, message));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_protocol::msgs::ChatFromSimulator;
    use ferroan_protocol::{Msg, Writer, str_field};

    /// One `ChatFromSimulator`, built the way the region sends it: the sender is
    /// the object's own UUID (`ChatModule.cs` 246 at Pin10), which is what makes
    /// the pair matchable at all.
    fn chat(source: Uuid, chat_type: u8, message: &str) -> IncomingPacket {
        let mut data = ChatFromSimulator::default();
        data.chat_data.source_id = source;
        data.chat_data.chat_type = chat_type;
        data.chat_data.message = str_field(message);
        let mut writer = Writer::new();
        data.encode_body(&mut writer);
        IncomingPacket {
            flags: 0,
            sequence: 1,
            id: ChatFromSimulator::ID,
            body: writer.buf,
            acks: Vec::new(),
            extra: Vec::new(),
            expanded_len: 0,
        }
    }

    const LINE_1: &str = "ferroan collision SCRIPT_START 1";
    const LINE_2: &str = "ferroan collision SCRIPT_START 2";

    fn plate() -> Uuid {
        Uuid::parse_str("89500002-0000-4000-8000-000000000001").unwrap()
    }

    fn falling() -> Uuid {
        Uuid::parse_str("89500002-0000-4000-8000-000000000002").unwrap()
    }

    /// The waiter's set for one pair, which is what `collision-plate` carries
    /// for the plate.
    fn wanted() -> BTreeSet<(Uuid, String)> {
        BTreeSet::from([(plate(), LINE_1.to_owned())])
    }

    /// A line is evidence only from the object the set says owes it. This is the
    /// case the review of 28 December 2026 reproduced: a copy of the plate set in
    /// which the plate says both lines and the falling script has a syntax
    /// error, which a waiter matching text alone reported as a pass.
    #[test]
    fn a_line_is_heard_only_from_the_object_that_owes_it() {
        let mut heard = BTreeSet::new();
        one(&chat(plate(), CHAT_SAY, LINE_1), &wanted(), &mut heard);
        assert_eq!(
            heard,
            BTreeSet::from([(plate(), LINE_1.to_owned())]),
            "the set's own pair, from the object that owes it"
        );

        let mut heard = BTreeSet::new();
        one(&chat(plate(), CHAT_SAY, LINE_1), &wanted(), &mut heard);
        one(&chat(plate(), CHAT_SAY, LINE_2), &wanted(), &mut heard);
        assert_eq!(
            heard.len(),
            1,
            "the plate cannot stand in for the script that failed"
        );
        assert!(
            !heard.contains(&(falling(), LINE_2.to_owned())),
            "the line the falling object owes is still missing"
        );

        let mut heard = BTreeSet::new();
        one(&chat(falling(), CHAT_SAY, LINE_1), &wanted(), &mut heard);
        assert!(
            heard.is_empty(),
            "a line from an object the set does not name is not a start"
        );

        let mut heard = BTreeSet::new();
        one(&chat(Uuid::nil(), CHAT_SAY, ASK), &wanted(), &mut heard);
        assert!(heard.is_empty(), "the ask echoed back is not an answer");

        let mut heard = BTreeSet::new();
        one(&chat(plate(), 0, LINE_1), &wanted(), &mut heard);
        assert!(heard.is_empty(), "the chat type is matched too");
    }
}
