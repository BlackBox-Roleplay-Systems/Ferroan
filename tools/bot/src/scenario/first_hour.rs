// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q922: walk one server through the first hour and record what each step got.
//!
//! Two viewers log in and do the steps of [`crate::first_hour::STEPS`] one at a
//! time. Each step knocks on one door, waits [`crate::first_hour::STEP_WAIT`]
//! for the region's answer on either circuit, and records PASS, FAIL, MISSING or
//! UNTRIED in this run's own recording. A step that fails does not stop the walk:
//! the brief asks for one table at the end, and a run that dies at step three
//! says nothing about the other thirty-six.
//!
//! What counts as an answer is bounded per step by [`answers`], and only for a
//! step whose reply this crate can name from the region's own dispatch. A step
//! with no bounded answer is not knocked and not tried: it records UNTRIED with a
//! note saying why, on both servers alike, and [`crate::first_hour::UNTRIED_PATH`]
//! names the item that teaches it to the walk. MISSING belongs to a step the walk
//! did and the server did not answer, which is a different fact and a different
//! list. Nothing here decides whether either is allowed. That is
//! [`crate::first_hour::judge`]'s job, on the xtask side, where the two servers'
//! recordings meet.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use ferroan_protocol::msgs::{
    AvatarPropertiesReply, AvatarPropertiesRequest, ChatFromSimulator,
    ImprovedInstantMessage as InstantMessagePacket, ImprovedTerseObjectUpdate, ObjectDuplicate,
    ObjectLink, ObjectUpdate, avatar_properties_request, improved_instant_message,
    object_duplicate, object_link,
};
use ferroan_protocol::{IncomingPacket, Msg, MsgId, message_info};
use glam::{Quat, Vec3};
use uuid::Uuid;

use super::{Harness, Session, edit_transform::near, world};
use crate::first_hour::{self, Observed, Step, Verdict};
use crate::session::Agent;

/// One drive slice inside a step's wait. Short enough that a step whose answer
/// arrives at once is recorded at once, long enough that the walk does not spin.
const SLICE: Duration = Duration::from_millis(50);

/// Where the two viewers stand. The same spot the `build` scenario uses, so the
/// ground under it is the one the harness already knows about.
const HERE: Vec3 = Vec3::new(128.0, 128.0, 24.0);

/// How far apart the two viewers stand, and how far the walking one goes.
const APART: f32 = 4.0;
const WALKED: f32 = 6.0;

/// How close a reported position has to be for an update to count as the answer
/// to the step that rezzed the prim. `rez_prim` proves 0.05 for a box rezzed at a
/// known place; this is wider to survive the region settling it, and still far
/// under the two metres that separate this walk's two boxes.
const PLACE_TOLERANCE: f32 = 0.5;

/// The text the chat step says. A name and a number, so a reader of the
/// recording can tell this run's chat from any other without a fixture.
const CHAT_TEXT: &str = "first hour 922";

/// The text the instant message carries, and the dialog byte that makes it a
/// message between two avatars rather than an object or a group notice.
const IM_TEXT: &str = "first hour 922 im";
const IM_FROM_AVATAR: u8 = 0;

/// The messages that answer one step, by number. The name the recording prints
/// comes from the template, not from here, so a step's answer list cannot drift
/// from the message it names.
///
/// Every entry is a message the pin sends *to the client*, which is what makes
/// an answer an answer and not the viewer's own packet coming back: a viewer
/// moves by sending `AgentUpdate`, which `LLClientView` only ever handles
/// (8826 at Pin10 `7dbaf74dd6`) and never sends, so it answers nothing; the
/// region's answer to a move is an object update carrying an avatar, which is
/// what the pin's own `walk` scenario reads the walker's position off
/// (`tools/bot/src/scenario/observer.rs`) and what every other scenario in this
/// crate waits for.
/// Chat is answered by `SendChatMessage`, which builds the id-139
/// `ChatFromSimulator` header (1108-1122) and not by `ChatFromViewer`, whose
/// handler posts an event and replies with nothing (9066-9084); an instant
/// message by `SendInstantMessage` (1167); a profile by `SendAvatarProperties`
/// (3379).
static CHAT_ANSWERS: [MsgId; 1] = [ChatFromSimulator::ID];
static OBJECT_ANSWERS: [MsgId; 2] = [ObjectUpdate::ID, ImprovedTerseObjectUpdate::ID];
static PROFILE_ANSWERS: [MsgId; 1] = [AvatarPropertiesReply::ID];
static MESSAGE_ANSWERS: [MsgId; 1] = [InstantMessagePacket::ID];

/// What one step did to the circuits.
enum Knock {
    /// The viewer's packet went out; [`wait_for_answer`] looks for what answers
    /// it.
    Sent,
    /// The viewer's packet went out and the region answered it already, inside a
    /// wait the step needed anyway. The object steps learn a prim's local id off
    /// the update that carries it, and for `build-object` that update *is* the
    /// step's answer, so a wait after this would be waiting a second time for an
    /// answer in hand and would record MISSING for a step that passed.
    Witnessed(String),
    /// This walk does not do the step: it has no builder for the door, or the
    /// door's answer is not bounded yet. Nothing went out, on either server.
    Untried(&'static str),
    /// This walk does do the step, but an earlier one left it nothing to work
    /// with, so the packet never went out.
    ///
    /// This is a [`Verdict::Fail`] and not a [`Verdict::Missing`], and the
    /// difference is the one the two verdicts exist to keep apart: MISSING is the
    /// walk did the step and the server did not answer it, which needs a packet to
    /// have gone out. Here none did, so there is no answer to be missing and the
    /// fault is the walk's own -- an earlier step left no local id to link, copy
    /// or take. Recording it as MISSING would put it in the gaps list's language,
    /// append "no gaps line names it" to the note, and make the compare say the
    /// step is at fault *with the reference region*, blaming the pin for a build id
    /// this bot never got. `Fail` prints its own note, so the reader is told which
    /// earlier step failed instead.
    Unready(&'static str),
    /// The circuit would not carry the packet.
    Refused(String),
}

/// What [`built_local`] found: the local id the region gave the prim this step
/// rezzed, and the message that carried it when that message is one of the
/// messages [`answers`] lists for the step being walked.
struct Rez {
    /// The local id the region allocated.
    local: u32,
    /// The name of the message that carried the prim, for a step whose answer
    /// *is* that message.
    ///
    /// `None` for a step that rezzes a prim on the way to something else:
    /// `link-objects` learns the second box's id off its own rez and then still
    /// waits for the link's answer, because that rez went out before `ObjectLink`
    /// did and cannot answer it.
    answer: Option<String>,
}

/// The state the object steps share: the local id the build step left behind,
/// and every full id the circuits have carried since the walk began.
///
/// The set is what makes a build's answer identifiable. The region allocates the
/// local id and the full id alike, and the inbox still holds whatever arrived
/// after the previous step's wait returned, so an update for an object that was
/// already in the region is the one thing that must not be read as a new one.
/// [`built_local`] refuses anything in it.
#[derive(Default)]
struct Built {
    first: Option<u32>,
    known: BTreeSet<Uuid>,
}

/// Walk every step on one pair of circuits, write the recording, and say how
/// the walk went.
pub async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut owner, _) = super::enter(http, harness, &harness.owner, "last").await?;
    let (mut chat, _) = match super::enter(http, harness, &harness.chat, "last").await {
        Ok(pair) => pair,
        Err(error) => {
            let _ = super::leave(harness, &mut owner, &harness.owner).await;
            return Err(error);
        }
    };

    let walked = walk(harness, &mut owner, &mut chat).await;
    let owner_logout =
        super::leave_while_driving(harness, &mut owner, &harness.owner, &mut chat).await;
    let chat_logout = super::leave(harness, &mut chat, &harness.chat).await;
    walked.and(owner_logout).and(chat_logout)?;

    // Read the recording back rather than counting as we go, so the report line
    // and the file cannot disagree.
    let observed = read_recording(harness);
    let count = |verdict: Verdict| observed.iter().filter(|row| row.verdict == verdict).count();
    Ok(format!(
        "first-hour: {} steps recorded, {} answered, {} refused, {} missing, {} untried\n\
         live: run passed",
        observed.len(),
        count(Verdict::Pass),
        count(Verdict::Fail),
        count(Verdict::Missing),
        count(Verdict::Untried),
    ))
}

/// The walk itself. It writes the recording before it returns, so a run that
/// failed halfway still leaves a file the xtask half can judge.
async fn walk(harness: &Harness, owner: &mut Session, chat: &mut Session) -> Result<(), String> {
    let gaps = read_gaps();
    let untried = read_untried();
    let mut built = Built::default();
    seed_known(owner, &mut built);
    seed_known(chat, &mut built);
    let mut observed = Vec::with_capacity(first_hour::STEPS.len());
    for step in first_hour::STEPS {
        let row = step_once(harness, owner, chat, step, &gaps, &untried, &mut built).await;
        observed.push(row);
    }

    let side = if harness.home_ferroan {
        "ferroan"
    } else {
        "csharp"
    };
    let path = harness.region_log.with_extension(first_hour::RECORD_NAME);
    std::fs::write(&path, first_hour::recording_text(side, &observed))
        .map_err(|error| format!("could not write {}: {error}", path.display()))
}

/// This run's recording, read back and parsed. An unreadable file is an empty
/// list: every step then prints MISSING and the xtask half says why. The read is
/// the capped one, so a file replaced between the write and this read cannot put
/// more than [`first_hour::RECORD_BYTES`] into memory.
fn read_recording(harness: &Harness) -> Vec<Observed> {
    let path = harness.region_log.with_extension(first_hour::RECORD_NAME);
    first_hour::read_recording_file(&path).unwrap_or_default()
}

/// The expected-gap list, read from the repository. An unreadable list is not a
/// run failure: the walk records every step and the xtask half refuses the run
/// there, where both servers' recordings are in one place. The list only feeds
/// the note a row carries; the verdicts are the circuits' own.
fn read_gaps() -> Vec<first_hour::Gap> {
    read_fixture_list(first_hour::GAPS_PATH, first_hour::read_gaps_file)
}

/// The untried list, read from the repository, for the reason [`read_gaps`]
/// gives.
fn read_untried() -> Vec<first_hour::Untried> {
    read_fixture_list(first_hour::UNTRIED_PATH, first_hour::read_untried_file)
}

/// One list fixture, read from the repository beside the crate.
fn read_fixture_list<T>(
    route: &str,
    read: fn(&std::path::Path) -> Result<Vec<T>, String>,
) -> Vec<T> {
    // `CARGO_MANIFEST_DIR` is this crate's own folder, `tools/bot`, and the
    // fixtures folder is the repository's, so the climb is two levels and not one.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(route);
    read(&path).unwrap_or_default()
}

/// One step: knock, wait, and say what came back. Every step gets a row, the
/// steps the walk does not do included, so the two recordings carry the same
/// thirty-nine steps and a hole in one of them is visible.
async fn step_once(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    step: &'static Step,
    gaps: &[first_hour::Gap],
    untried: &[first_hour::Untried],
    built: &mut Built,
) -> Observed {
    let knock = knock(harness, owner, chat, step, built).await;
    // The one arm that has to talk to a region: a step whose packet went out and
    // whose answer is not already in hand. Every other arm was decided before a
    // byte left the bot, so no wait is run for it and [`row_of`] below can be
    // tested without a session.
    let waited = match &knock {
        Knock::Sent => wait_for_answer(owner, chat, step.id).await,
        _ => None,
    };
    row_of(step, knock, waited, gaps, untried)
}

/// Turn what the knock returned, and what the wait behind it heard, into the row
/// the recording carries. Split out of [`step_once`] so the verdicts that mean
/// *no packet went out* can be tested without a region to talk to:
/// [`Knock::Untried`] and [`Knock::Unready`] are decided before a byte leaves the
/// bot, and neither had a test, because the decision was inlined behind a live
/// session.
///
/// `waited` is the answer [`wait_for_answer`] heard, and it is only ever `Some`
/// for [`Knock::Sent`], the one arm that reaches the region: every other arm
/// carries its own answer in the `Knock` or none at all, so the `_` in those arms
/// discards a `None` and not an answer.
fn row_of(
    step: &'static Step,
    knock: Knock,
    waited: Option<String>,
    gaps: &[first_hour::Gap],
    untried: &[first_hour::Untried],
) -> Observed {
    let (verdict, note) = match (knock, waited) {
        (Knock::Witnessed(name), _) => (Verdict::Pass, format!("the region answered {name}")),
        (Knock::Sent, Some(name)) => (Verdict::Pass, format!("the region answered {name}")),
        (Knock::Sent, None) => (
            Verdict::Missing,
            format!("no answer within {} s", first_hour::STEP_WAIT.as_secs()),
        ),
        (Knock::Untried(how), _) => (
            Verdict::Untried,
            format!("the walk does not do this step yet: {how}"),
        ),
        (Knock::Unready(how), _) => (Verdict::Fail, format!("not knocked: {how}")),
        (Knock::Refused(error), _) => (Verdict::Fail, format!("the circuit refused: {error}")),
    };

    // A step says which line of the list holds it, so a reader of the recording
    // alone can tell an expected gap from one that arrived unnoticed. The two
    // verdicts read two different lists, because a step the walk did not do has
    // no server door to close.
    let note = match verdict {
        Verdict::Untried => match untried.iter().find(|line| line.step == step.id) {
            Some(line) => format!("{note}; {} teaches it", line.teaches),
            None => format!("{note}; no untried line names it"),
        },
        Verdict::Missing => match gaps.iter().find(|gap| gap.step == step.id) {
            Some(gap) => format!("{note}; {} closes it", gap.closes),
            None => format!("{note}; no gaps line names it"),
        },
        _ => note,
    };

    Observed {
        step: step.id.to_string(),
        verdict,
        note: first_hour::cut_note(&note),
    }
}

/// Send one step's viewer packet.
///
/// Every packet here is one the region's own dispatch already carries, read off
/// `crates/ferroan-client/src/circuit.rs`; a step whose answer is not bounded is
/// not knocked, and [`no_builder`] says why in the recording.
async fn knock(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    step: &'static Step,
    built: &mut Built,
) -> Knock {
    // One authority for "is this step knocked on": a step whose answer is not
    // bounded is not tried, whatever the match below says. A step added to
    // [`answers`] without an arm here therefore records UNTRIED with the note
    // `no reason recorded for this step`, which the judge refuses as an unlisted
    // step rather than letting it pass quietly.
    if answers(step.id).is_empty() {
        return Knock::Untried(no_builder(step));
    }
    let agent = owner.agent();
    match step.id {
        "walk" => {
            // A viewer sends its movement unreliable, and the pin's own walk
            // scenario repeats the packet for that reason; sending it reliable
            // here would knock on a door no viewer knocks on.
            let stand = world::agent_update(chat.agent(), HERE, Quat::IDENTITY, 0);
            if let Err(error) = chat.send(&stand, false).await {
                return Knock::Refused(error.to_string());
            }
            let from = HERE - Vec3::X * APART;
            for reached in [0.0, WALKED * 0.5, WALKED] {
                let message = world::agent_update(
                    agent,
                    from + Vec3::X * reached,
                    Quat::IDENTITY,
                    world::CONTROL_AT_POS,
                );
                if let Err(error) = owner.send(&message, false).await {
                    return Knock::Refused(error.to_string());
                }
            }
            Knock::Sent
        }
        "chat" => match owner.send(&world::say(agent, CHAT_TEXT), true).await {
            Ok(()) => Knock::Sent,
            Err(error) => Knock::Refused(error.to_string()),
        },
        "build-object" => {
            let placed = HERE + Vec3::Y * 2.0;
            match owner
                .send(&world::box_at(agent, placed, Vec3::splat(1.0)), true)
                .await
            {
                Ok(()) => match built_local(owner, built, placed, step.id).await {
                    // The update that named the prim is also the update that
                    // answers the build, so it is the step's answer and the wait
                    // behind [`Knock::Sent`] would look for it a second time.
                    Some(Rez {
                        local,
                        answer: Some(name),
                    }) => {
                        built.first = Some(local);
                        Knock::Witnessed(name)
                    }
                    Some(Rez {
                        local,
                        answer: None,
                    }) => {
                        built.first = Some(local);
                        Knock::Sent
                    }
                    None => Knock::Sent,
                },
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "link-objects" => {
            let Some(root) = built.first else {
                return Knock::Unready("the build step left no object to link");
            };
            let placed = HERE + Vec3::Y * 4.0;
            let second = world::box_at(agent, placed, Vec3::splat(1.0));
            if let Err(error) = owner.send(&second, true).await {
                return Knock::Refused(error.to_string());
            }
            // The wait behind [`Knock::Sent`] is for the link and not for this
            // rez: the rez went out before `ObjectLink` did, so the update that
            // carries it cannot answer the link however well it names the child.
            let Some(Rez { local: child, .. }) = built_local(owner, built, placed, step.id).await
            else {
                return Knock::Unready("the second box came back with no local id");
            };
            match owner.send(&link_of(agent, root, child), true).await {
                Ok(()) => Knock::Sent,
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "copy-object" => {
            let Some(local) = built.first else {
                return Knock::Unready("the build step left no object to copy");
            };
            match owner.send(&duplicate_of(agent, local), true).await {
                Ok(()) => Knock::Sent,
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "look-at-profile" => {
            let request = AvatarPropertiesRequest {
                agent_data: avatar_properties_request::AgentData {
                    agent_id: agent.agent_id,
                    session_id: agent.session_id,
                    avatar_id: harness.chat.principal_id,
                },
            };
            match owner.send(&request, true).await {
                Ok(()) => Knock::Sent,
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "instant-message" => {
            let message = instant_message(agent, harness.chat.principal_id);
            match owner.send(&message, true).await {
                Ok(()) => Knock::Sent,
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        _ => Knock::Untried(NO_REASON),
    }
}

/// The reason a step hits when no arm names it. A step that reaches it is a
/// step [`answers`] knocks on and [`knock`] has no arm for, which the test at
/// the bottom of this file refuses.
const NO_REASON: &str = "no reason recorded for this step";

/// Why the walk does not do a step. One sentence per reason, so the recording
/// says which of them it is without a reader having to open this file.
fn no_builder(step: &Step) -> &'static str {
    match step.id {
        "fly" => "the viewer's fly control bit is not bounded from the pin yet",
        "sit" => "sitting needs a seeded sit target, which the seeded-sit row owns",
        "change-clothes" => {
            "the appearance blob belongs to the set-appearance row, which owns its fixture"
        }
        "wear-attachment" | "take-off-attachment" => {
            "the attachment answer is not bounded from the pin yet"
        }
        "create-folder" | "create-notecard" | "create-script" | "rename-item" | "copy-item"
        | "move-item" | "delete-item" => {
            "an inventory write answers by a later inventory fetch, which this crate does not do"
        }
        "teleport-map" | "teleport-landmark" | "teleport-home" | "teleport-offer" => {
            "a teleport leaves the region the rest of the walk needs"
        }
        "make-friendship" | "end-friendship" | "find-person" | "create-group" | "join-group"
        | "leave-group" => "the door's answer is not bounded from the pin yet",
        "take-object"
        | "rez-object"
        | "script-into-object"
        | "script-out-of-object"
        | "open-object-contents"
        | "select-land" => "the door's answer is not bounded yet",
        "upload-texture" | "upload-mesh" => {
            "an upload is a CAPS exchange, not a circuit packet, and this walk records circuits"
        }
        "log-out-in" => "logging out ends the walk; the run's own teardown does it",
        "edit-shirt-save" => "Q931 owns editing a shirt, and this walk does not edit one",
        // Reached by nothing today: the test below holds this to [`answers`].
        _ => NO_REASON,
    }
}

/// The messages that answer one step. An empty list is unreachable: [`knock`]
/// returns [`Knock::Sent`] only for a step named here.
fn answers(id: &str) -> &'static [MsgId] {
    match id {
        "walk" => &OBJECT_ANSWERS,
        "chat" => &CHAT_ANSWERS,
        "build-object" | "link-objects" | "copy-object" => &OBJECT_ANSWERS,
        "look-at-profile" => &PROFILE_ANSWERS,
        "instant-message" => &MESSAGE_ANSWERS,
        _ => &[],
    }
}

/// What makes an arriving packet this step's answer rather than traffic that
/// happened to be in flight, or `None` when the message alone is enough.
///
/// Every one of the six object-shaped steps needs it, and for two opposite
/// reasons. The walk answers with an object update carrying an *avatar*, and an
/// object update is also what the region sends for anything else that moves or
/// changes, so a walk recorded PASS on a prim update would witness nothing about
/// walking; the avatar-carrying update is the witness the pin's own `walk`
/// scenario takes. The three object steps answer with an object update carrying
/// a *prim*, and the region sends one for every presence in the region moving,
/// so without the witness the build, the link and the copy would each record
/// PASS on the other agent's avatar update arriving inside the wait -- which is
/// not a hypothetical: `is_answer` asked that question directly and an avatar
/// update is an `ObjectUpdate`, so the message alone accepted it.
///
/// What the witness does *not* say is which prim answered. It rules out the
/// avatar and nothing else, and a step whose answer is a different message
/// altogether -- `Scene.LinkObjects` hands the reply to
/// `SceneObjectPart.SendPropertiesToClient` (2094-2097), which enqueues an
/// entity update at `LLClientView.SendObjectPropertiesReply` (6202-6205) and
/// writes it from `ProcessEntityPropertyRequests` (6221) and not from an object
/// update -- keeps recording MISSING until its answer list is bounded from that
/// path. That is the direction this predicate errs in, and it is the direction a
/// gate has to err in.
fn witness(id: &str) -> Option<fn(&IncomingPacket) -> bool> {
    match id {
        "walk" => Some(|packet| {
            if packet.id == ObjectUpdate::ID {
                world::objects_in(packet)
                    .iter()
                    .any(|object| object.pcode == world::PCODE_AVATAR)
            } else if packet.id == ImprovedTerseObjectUpdate::ID {
                world::terse_in(packet).iter().any(|(_, avatar, _)| *avatar)
            } else {
                false
            }
        }),
        "build-object" | "link-objects" | "copy-object" => Some(|packet| {
            if packet.id == ObjectUpdate::ID {
                world::objects_in(packet)
                    .iter()
                    .any(|object| object.pcode == world::PCODE_PRIM)
            } else if packet.id == ImprovedTerseObjectUpdate::ID {
                world::terse_in(packet)
                    .iter()
                    .any(|(_, avatar, _)| !*avatar)
            } else {
                false
            }
        }),
        _ => None,
    }
}

/// Whether an arriving packet is the answer one step waits for: one of the
/// messages [`answers`] lists for it, and one its [`witness`] accepts.
///
/// [`wait_for_answer`] and [`built_local`] both ask this and nothing else does,
/// so the two cannot come apart: a packet the walk takes as a build's answer is
/// the same packet the wait for that answer would have taken, and a region that
/// answers a build with one object update no longer records MISSING for a step
/// that passed.
fn is_answer(packet: &IncomingPacket, id: &str) -> bool {
    answers(id).contains(&packet.id) && witness(id).is_none_or(|holds| holds(packet))
}

/// The name the recording prints for an arriving packet, taken from the message
/// template and not from a list that could drift from it.
fn name_of(packet: &IncomingPacket) -> String {
    message_info(packet.id)
        .map(|info| info.name.to_string())
        .unwrap_or_else(|| "an unnamed message".to_string())
}

/// Drive both circuits until an answer arrives, and name the first one.
async fn wait_for_answer(owner: &mut Session, chat: &mut Session, id: &str) -> Option<String> {
    let deadline = Instant::now() + first_hour::STEP_WAIT;
    while Instant::now() < deadline {
        for session in [&mut *owner, &mut *chat] {
            if session.drive(SLICE).await.is_err() {
                continue;
            }
            while let Some(packet) = session.poll_inbox() {
                if is_answer(&packet, id) {
                    return Some(name_of(&packet));
                }
            }
        }
    }
    None
}

/// Every full id a circuit carries before the walk begins, so that a build's
/// answer cannot be an object the region was already serving. Only an
/// `ObjectUpdate` block carries a full id, and that is enough: the two boxes this
/// walk rezzes are told apart by position as well.
fn seed_known(session: &mut Session, built: &mut Built) {
    while let Some(packet) = session.poll_inbox() {
        for object in world::objects_in(&packet) {
            built.known.insert(object.full_id);
        }
    }
}

/// The prim this step rezzed, if the packet carries one, and the local id it was
/// given. A prim the region has not told us about before, at the place the box
/// was sent to, and not an avatar.
///
/// Three markers, because the inbox is not empty when a step begins and the
/// region allocates the local id and the full id alike: an update for an object
/// already in `built.known` is not this step's answer, neither is one for an
/// avatar, and neither is one for a prim anywhere but `at`. The tolerance is the
/// one `rez_prim` proves for a box rezzed at a known place, widened to survive
/// the region settling it, and still far under the two metres that separate this
/// walk's two boxes. A prim this function accepts is added to `known`, so the
/// same object arriving twice in one wait is reported once.
fn built_in(built: &mut Built, packet: &IncomingPacket, at: Vec3) -> Option<u32> {
    for object in world::objects_in(packet) {
        if object.pcode == world::PCODE_PRIM
            && !built.known.contains(&object.full_id)
            && near(object.position, at.to_array(), PLACE_TOLERANCE)
        {
            built.known.insert(object.full_id);
            return Some(object.local_id);
        }
    }
    None
}

/// Drive one circuit until the region answers with the prim this step rezzed,
/// and return its local id and the message that carried it, or `None` inside
/// [`first_hour::STEP_WAIT`].
///
/// The circuit is driven and not merely drained: the previous step's wait
/// returns on the first answer it finds and the box this step rezzes has not been
/// sent yet when the wait begins, so a loop that only read the inbox would find
/// nothing and report no object -- which is what made the link and copy steps
/// say "the build step left no object" while the build had in fact answered.
///
/// Only this circuit is driven, while [`wait_for_answer`] drives both, so the
/// packet this returns is not always a packet the wait for the same step would
/// have found. [`Rez::answer`] says which of the two it is for.
async fn built_local(session: &mut Session, built: &mut Built, at: Vec3, id: &str) -> Option<Rez> {
    let deadline = Instant::now() + first_hour::STEP_WAIT;
    while Instant::now() < deadline {
        if session.drive(SLICE).await.is_err() {
            continue;
        }
        while let Some(packet) = session.poll_inbox() {
            if let Some(local) = built_in(built, &packet, at) {
                let answer = is_answer(&packet, id).then(|| name_of(&packet));
                return Some(Rez { local, answer });
            }
        }
    }
    None
}

/// The `ObjectLink` the link step sends: the root the build step reported, then
/// the child, in the order the pin reads them.
///
/// The order is the whole of it. `LLClientView.HandleObjectLink` (9623-9639 at
/// Pin10 `7dbaf74dd6`) reads `ObjectData[0]` as the parent and the rest as the
/// children **only when the block holds more than one entry**; with one entry the
/// parent stays zero and the child list stays empty, `Scene.LinkObjects` then
/// looks for a root prim 0, finds none, logs `[LINK]: Can't find linkset root prim
/// 0` (`Scene.Inventory.cs` 3696-3700) and returns sending nothing at all. A
/// one-entry block therefore links nothing.
///
/// **A two-entry block links, and its reply is a message this crate does not
/// decode.** `Scene.LinkObjects` hands it to `SceneObjectPart.SendPropertiesToClient`
/// (2094-2097), which enqueues an entity update at `LLClientView.SendObjectPropertiesReply`
/// (6202-6205) and writes it from `ProcessEntityPropertyRequests` (6221) under
/// `ObjectPropertyUpdateHeader` or `ObjectFamilyUpdateHeader` (6207-6219), and
/// `SceneGraph.LinkObjects` says that is the only thing a link sends, "since no
/// other actions occur on link to invoke this elsewhere" (1995-1996). Neither
/// header is in [`answers`], so the wait behind this step cannot see the link's
/// reply and a PASS it records is some other prim update in the same window.
/// What witnesses the link is the region's own log: not one `[LINK]` line, where
/// the one-entry block left one.
fn link_of(agent: Agent, root: u32, child: u32) -> ObjectLink {
    ObjectLink {
        agent_data: object_link::AgentData {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
        },
        object_data: vec![
            object_link::ObjectData {
                object_local_id: root,
            },
            object_link::ObjectData {
                object_local_id: child,
            },
        ],
        omitted_trailing_blocks: 0,
    }
}

/// The `ObjectDuplicate` the copy step sends: the local id the build step
/// reported, offset two metres along x so the copy does not land inside it.
fn duplicate_of(agent: Agent, local: u32) -> ObjectDuplicate {
    ObjectDuplicate {
        agent_data: object_duplicate::AgentData {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
            group_id: Uuid::nil(),
        },
        shared_data: object_duplicate::SharedData {
            offset: Vec3::new(2.0, 0.0, 0.0),
            duplicate_flags: 0,
        },
        object_data: vec![object_duplicate::ObjectData {
            object_local_id: local,
        }],
        omitted_trailing_blocks: 0,
    }
}

fn instant_message(agent: Agent, to: Uuid) -> InstantMessagePacket {
    InstantMessagePacket {
        agent_data: improved_instant_message::AgentData {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
        },
        message_block: improved_instant_message::MessageBlock {
            from_group: false,
            to_agent_id: to,
            parent_estate_id: 0,
            region_id: Uuid::nil(),
            position: HERE,
            offline: 0,
            dialog: IM_FROM_AVATAR,
            id: Uuid::new_v4(),
            timestamp: 0,
            from_agent_name: CHAT_TEXT.as_bytes().to_vec(),
            message: IM_TEXT.as_bytes().to_vec(),
            binary_bucket: Vec::new(),
        },
        estate_block: improved_instant_message::EstateBlock { estate_id: 0 },
        omitted_trailing_blocks: 0,
    }
}
#[cfg(test)]
mod tests {
    use super::{
        Built, HERE, Knock, NO_REASON, Verdict, answers, built_in, duplicate_of, is_answer,
        link_of, no_builder, read_gaps, read_untried, row_of, witness,
    };
    use crate::session::Agent;
    use crate::world;
    use ferroan_protocol::msgs::{ObjectUpdate, object_update};
    use ferroan_protocol::{IncomingPacket, Msg, Writer};
    use glam::Vec3;
    use uuid::Uuid;

    /// Both lists are read from the runtime path and not from `include_str!`.
    /// The two xtask halves read the same two files with `include_str!` from the
    /// repository root, and a climb one level short here yields an empty list
    /// that turns every missing step into "no gaps line names it" while the
    /// compare beside it still sees the real list -- so the walk and the judge
    /// would disagree about the same file.
    #[test]
    fn read_untried_reaches_the_shipped_list() {
        let untried = read_untried();
        assert!(
            !untried.is_empty(),
            "the untried list did not parse from the runtime path"
        );
        let named: Vec<&str> = untried.iter().map(|line| line.step.as_str()).collect();
        let unknocked: Vec<&str> = crate::first_hour::STEPS
            .iter()
            .map(|step| step.id)
            .filter(|id| !crate::first_hour::KNOCKED.contains(id))
            .collect();
        assert_eq!(
            named.len(),
            unknocked.len(),
            "the list names every step this walk does not do, and no other"
        );
        for step in &unknocked {
            assert!(
                named.contains(step),
                "{step} is walked nowhere and named in no list"
            );
        }
        for line in &untried {
            assert!(
                crate::first_hour::Step::find(&line.step).is_some(),
                "{} is not a step of the first hour",
                line.step
            );
            assert!(
                !line.teaches.is_empty(),
                "{} names nothing that teaches it",
                line.step
            );
            assert!(
                !crate::first_hour::KNOCKED.contains(&line.step.as_str()),
                "{} is knocked on, so it cannot also be untried",
                line.step
            );
        }
    }

    /// The gaps list is the other half of the same split, and it holds MISSING
    /// steps only: a step the walk does not do is UNTRIED and belongs to
    /// [`read_untried_reaches_the_shipped_list`]'s list, never to this one. The
    /// list may be empty -- an empty one is a walk where every knocked step was
    /// answered -- so what is witnessed here is its shape and not its size, and
    /// the shape is held against the **compiled** copy of the same file rather
    /// than against a non-empty list.
    ///
    /// A non-empty assertion would be both a tripwire and no witness. It is a
    /// tripwire because the list is a ratchet and can legitimately reach empty,
    /// and it is no witness because [`read_gaps`] turns a failed read into an
    /// empty one: a path one level short and a list that has emptied are the same
    /// empty `Vec`, every assertion in a `for` loop over it passes on either, and
    /// the walk would then print "no gaps line names it" for a step the compare
    /// beside it has a line for. The compiled read is resolved by the compiler
    /// against this source file and cannot miss a path, so the two agreeing is
    /// what says the runtime path reached the file.
    #[test]
    fn read_gaps_reaches_the_shipped_list() {
        let gaps = read_gaps();
        let compiled =
            crate::first_hour::parse_gaps(include_str!("../../../../fixtures/first-hour/gaps.txt"))
                .expect("the shipped gaps list parses");
        assert_eq!(
            gaps.len(),
            compiled.len(),
            "the runtime read holds {} gaps and the compiled read of the same file holds {}",
            gaps.len(),
            compiled.len()
        );
        for (runtime, compiled_row) in gaps.iter().zip(&compiled) {
            assert_eq!(
                runtime, compiled_row,
                "the runtime read and the compiled read of the same file disagree"
            );
        }
        let untried = read_untried();
        for gap in &gaps {
            assert!(
                crate::first_hour::Step::find(&gap.step).is_some(),
                "{} is not a step of the first hour",
                gap.step
            );
            assert!(
                !gap.closes.is_empty(),
                "{} names nothing that closes it",
                gap.step
            );
            assert!(
                crate::first_hour::KNOCKED.contains(&gap.step.as_str()),
                "{} is a step the walk does not do, so it is untried and not a gap",
                gap.step
            );
            assert!(
                untried.iter().all(|line| line.step != gap.step),
                "{} is named as both a gap and an untried step",
                gap.step
            );
        }
    }

    /// One `ObjectUpdate` carrying a single block, built the way the region
    /// sends it. The block's pcode is the only thing the walk's witness reads,
    /// and the two pcodes are the two the region sends: a prim and an avatar.
    fn object_update_with(pcode: u8) -> IncomingPacket {
        let mut update = ObjectUpdate::default();
        update.object_data.push(object_update::ObjectData {
            p_code: pcode,
            // Sixteen bytes, the shortest form `position_in_object_data` reads:
            // the witness never looks at the position, only at the pcode.
            object_data: vec![1; 16],
            ..Default::default()
        });
        let mut writer = Writer::new();
        update.encode_body(&mut writer);
        IncomingPacket {
            flags: 0,
            sequence: 1,
            id: ObjectUpdate::ID,
            body: writer.buf,
            acks: Vec::new(),
            extra: Vec::new(),
            expanded_len: 0,
        }
    }

    /// The walk's answer is an object update carrying an avatar, and a prim
    /// update in flight is not it. Without the witness a walk recorded PASS on
    /// any object update at all, which witnesses nothing about walking.
    #[test]
    fn the_walk_witness_reads_the_avatar_and_not_the_prim() {
        let holds = witness("walk").expect("the walk has a witness");
        assert!(
            holds(&object_update_with(crate::world::PCODE_AVATAR)),
            "an avatar update is the walk's answer"
        );
        assert!(
            !holds(&object_update_with(crate::world::PCODE_PRIM)),
            "a prim update is not the walk's answer"
        );
        // A step whose answer is not an object update takes the message alone.
        assert!(witness("chat").is_none());
        assert!(witness("look-at-profile").is_none());
        assert!(witness("nothing-like-this").is_none());
    }

    /// One `ObjectUpdate` carrying a single block the way the region sends it:
    /// seventy-six bytes and the position three little-endian floats at offset
    /// sixteen, which is the form `position_in_object_data` reads.
    fn prim_update(local: u32, full: Uuid, pcode: u8, at: Vec3) -> IncomingPacket {
        let mut data = vec![0u8; 76];
        for (index, value) in at.to_array().into_iter().enumerate() {
            let start = 16 + index * 4;
            data[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
        let mut update = ObjectUpdate::default();
        update.object_data.push(object_update::ObjectData {
            id: local,
            full_id: full,
            p_code: pcode,
            object_data: data,
            ..Default::default()
        });
        let mut writer = Writer::new();
        update.encode_body(&mut writer);
        IncomingPacket {
            flags: 0,
            sequence: 1,
            id: ObjectUpdate::ID,
            body: writer.buf,
            acks: Vec::new(),
            extra: Vec::new(),
            expanded_len: 0,
        }
    }

    /// The three object steps share one state and the build's answer is the only
    /// thing the other two act on, so the chain is witnessed here without a
    /// region: the build's packet goes to the same matcher the walk feeds it, and
    /// the two packets the link and copy steps send are built from what the
    /// matcher reported. What this does **not** witness is the circuit -- driving
    /// it needs a region, and the row's own live legs do that on both servers --
    /// but the defect it was written for was that the matcher never ran, so the
    /// build left no id and the link and copy steps said "the build step left no
    /// object" while the build had in fact answered.
    #[test]
    fn the_object_steps_share_the_id_the_build_reports() {
        let agent = Agent {
            agent_id: Uuid::from_u128(0xA1),
            session_id: Uuid::from_u128(0x51),
            circuit_code: 7,
        };
        let mut built = Built::default();
        let first_place = HERE + Vec3::Y * 2.0;
        let second_place = HERE + Vec3::Y * 4.0;
        let first = Uuid::from_u128(0x11);
        let second = Uuid::from_u128(0x22);

        let local = built_in(
            &mut built,
            &prim_update(4, first, world::PCODE_PRIM, first_place),
            first_place,
        )
        .expect("the build reports the box it placed");
        assert_eq!(local, 4);
        built.first = Some(local);
        let other = built_in(
            &mut built,
            &prim_update(5, second, world::PCODE_PRIM, second_place),
            second_place,
        )
        .expect("the second box is reported too");
        assert_eq!(other, 5);

        // The three things a build's answer must not be.
        assert_eq!(
            built_in(
                &mut built,
                &prim_update(4, first, world::PCODE_PRIM, first_place),
                first_place
            ),
            None,
            "an object already known to the region is not this step's answer"
        );
        assert_eq!(
            built_in(
                &mut built,
                &prim_update(6, Uuid::from_u128(3), world::PCODE_AVATAR, first_place),
                first_place
            ),
            None,
            "an avatar is not a built prim"
        );
        assert_eq!(
            built_in(
                &mut built,
                &prim_update(
                    6,
                    Uuid::from_u128(4),
                    world::PCODE_PRIM,
                    first_place + Vec3::X * 40.0
                ),
                first_place
            ),
            None,
            "a prim elsewhere in the region is not this step's answer"
        );

        // The copy step duplicates the id the build reported and the link step
        // links the id the second box was given, so neither can act on a stranger.
        assert_eq!(
            duplicate_of(agent, built.first.expect("the build reported one")).object_data[0]
                .object_local_id,
            local
        );
        // The link block names the root and then the child, in that order and
        // both of them: `LLClientView.HandleObjectLink` reads `ObjectData[0]` as
        // the parent only when the block holds more than one entry, so a block of
        // one leaves the parent at zero and `Scene.LinkObjects` logs
        // `[LINK]: Can't find linkset root prim 0` and sends nothing. The first
        // live leg of this row recorded `link-objects PASS` on that empty block,
        // and the pin's own log says what it did instead.
        let link = link_of(agent, local, other);
        assert_eq!(link.object_data.len(), 2);
        assert_eq!(link.object_data[0].object_local_id, local);
        assert_eq!(link.object_data[1].object_local_id, other);
    }

    /// The packet [`built_in`] matched is asked of the same predicate the step's
    /// wait uses, so "did the region answer this build" and "is this the build's
    /// answer" cannot come apart. Before they were one predicate they were two:
    /// the walk consumed the update that named the prim and then waited a second
    /// time for another one, which a region answering a build with a single
    /// object update would never send, so the step recorded MISSING after it had
    /// passed.
    #[test]
    fn the_build_answer_is_the_packet_the_build_matched() {
        let prim = prim_update(4, Uuid::from_u128(0x11), world::PCODE_PRIM, HERE);
        let avatar = object_update_with(crate::world::PCODE_AVATAR);
        assert!(
            is_answer(&prim, "build-object"),
            "the update that named the prim is the build's answer"
        );
        assert!(
            is_answer(&prim, "link-objects") && is_answer(&prim, "copy-object"),
            "all three object steps answer with an update carrying a prim"
        );
        assert!(
            !is_answer(&prim, "walk"),
            "a prim update in flight is not the walk's answer, witness or no witness"
        );
        assert!(
            is_answer(&avatar, "walk"),
            "an avatar update is the walk's answer"
        );
        assert!(
            !is_answer(&avatar, "build-object"),
            "an avatar update is not a built prim, though the message is on the list"
        );
        assert!(
            !is_answer(&avatar, "link-objects") && !is_answer(&avatar, "copy-object"),
            "the other agent moving is not the link's answer and not the copy's"
        );
        assert!(
            !is_answer(&prim, "nothing-like-this"),
            "a step with no answer list takes no answer"
        );
        assert!(
            !is_answer(&avatar, "nothing-like-this"),
            "and none for a step that is not walked at all"
        );
    }

    /// The set of steps [`answers`] knocks on is the set [`crate::first_hour`]
    /// declares, and every step outside it has a reason that is not the
    /// catch-all. A step in one list and not the other is a step the walk would
    /// record without saying why.
    #[test]
    fn the_knocked_steps_and_the_reasons_agree() {
        let knocked: Vec<&str> = crate::first_hour::STEPS
            .iter()
            .map(|step| step.id)
            .filter(|id| !answers(id).is_empty())
            .collect();
        assert_eq!(knocked, crate::first_hour::KNOCKED);
        for step in crate::first_hour::STEPS {
            if answers(step.id).is_empty() {
                assert_ne!(
                    no_builder(step),
                    NO_REASON,
                    "{} has no reason recorded",
                    step.id
                );
            }
        }
    }

    /// A step the walk never sent is a `Fail` and not a `Missing`, and its note is
    /// the walk's own and not either list's.
    ///
    /// [`Knock::Unready`] is the one path where the bot decided not to send, and
    /// it used to record [`Verdict::Missing`], which this crate and `docs/LIVE.md`
    /// both define as the walk did the step and the server did not answer inside a
    /// bounded wait. Three things followed, and none of them showed in a run
    /// because no run has reached the path yet: `judge` printed "got no answer from
    /// the reference region, which no gaps line excuses: the step is at fault",
    /// blaming the pin for a build id this bot never got; the note gained "no gaps
    /// line names it", which is language about a list of *server* doors and read as
    /// if the region had been asked; and a Ferroan-side `Unready` on a step `gaps.txt`
    /// names would have been excused, letting the walk's own defect hide behind the
    /// server's. `Verdict::Fail` prints the row's own note, so the reader is told
    /// which earlier step left it nothing to work with.
    ///
    /// The two lists below are stand-ins and not the shipped files: `row_of` reads
    /// whichever lists it is given, and the point is that an `Unready` note never
    /// reads either one, which a shipped list could not show because it does not
    /// name `link-objects`.
    #[test]
    fn a_step_the_walk_never_sent_is_a_fail_and_not_a_missing() {
        let step = crate::first_hour::Step::find("link-objects").expect("link-objects is a step");
        let gaps = vec![crate::first_hour::Gap {
            step: "link-objects".to_owned(),
            closes: "P6.52".to_owned(),
            why: "the region does not link".to_owned(),
        }];
        let taught = vec![crate::first_hour::Untried {
            step: "link-objects".to_owned(),
            teaches: "Q935".to_owned(),
            why: "the walk does not link".to_owned(),
        }];

        let unready = row_of(
            step,
            Knock::Unready("the build step left no object to link"),
            None,
            &gaps,
            &taught,
        );
        assert_eq!(unready.verdict, Verdict::Fail, "{}", unready.note);
        assert!(
            unready
                .note
                .contains("the build step left no object to link"),
            "the note does not say which earlier step left it nothing: {}",
            unready.note
        );
        for absent in [
            "no gaps line names it",
            "no untried line names it",
            "closes it",
        ] {
            assert!(
                !unready.note.contains(absent),
                "a step that was never knocked reads {absent:?}, which is list language: {}",
                unready.note
            );
        }

        // The same step, sent and unanswered, is a MISSING and does read the gaps
        // list -- so the assertion above is about the verdict and not about the
        // note's shape. Sent and answered is a PASS: that is the shape
        // `link-objects` records on both servers, and the one the 027 entry's
        // caveat says witnesses the window and not the link.
        let sent = row_of(step, Knock::Sent, None, &gaps, &taught);
        assert_eq!(sent.verdict, Verdict::Missing, "{}", sent.note);
        assert!(sent.note.contains("P6.52 closes it"), "{}", sent.note);
        let answered = row_of(
            step,
            Knock::Sent,
            Some("ImprovedTerseObjectUpdate".to_owned()),
            &gaps,
            &taught,
        );
        assert_eq!(answered.verdict, Verdict::Pass, "{}", answered.note);
        assert!(
            answered.note.contains("ImprovedTerseObjectUpdate"),
            "the note does not name what answered: {}",
            answered.note
        );

        // And a step the walk does not do reads the untried list and not the gaps
        // one, which is the other half of the two-lists rule.
        let untried = row_of(
            step,
            Knock::Untried("the walk has no seeded target"),
            None,
            &gaps,
            &taught,
        );
        assert_eq!(untried.verdict, Verdict::Untried, "{}", untried.note);
        assert!(untried.note.contains("Q935 teaches it"), "{}", untried.note);
        assert!(!untried.note.contains("closes it"), "{}", untried.note);
    }
}
