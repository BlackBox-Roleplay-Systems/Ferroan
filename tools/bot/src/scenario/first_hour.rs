// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q922: walk one server through the first hour and record what each step got.
//!
//! Two viewers log in and do the steps of [`crate::first_hour::STEPS`] one at a
//! time. Each step knocks on one door, waits [`crate::first_hour::STEP_WAIT`]
//! for the region's answer on either circuit, and records PASS, FAIL or MISSING
//! in this run's own recording. A step that fails does not stop the walk: the
//! brief asks for one table at the end, and a run that dies at step three says
//! nothing about the other thirty-six.
//!
//! What counts as an answer is bounded per step by [`answers`], and only for a
//! step whose reply this crate can name from the region's own dispatch. A step
//! with no bounded answer is not knocked: it records MISSING with a note saying
//! why, and [`crate::first_hour::GAPS_PATH`] names the item that closes it.
//! Nothing here decides whether a step is allowed to be missing. That is
//! [`crate::first_hour::judge`]'s job, on the xtask side, where the two
//! servers' recordings meet.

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

use super::{Harness, Session, world};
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
    /// The viewer's packet went out; these are the messages that answer it.
    Sent,
    /// This crate has no builder for the door, or the door's answer is not
    /// bounded yet, so nothing went out.
    Unbuilt(&'static str),
    /// The circuit would not carry the packet.
    Refused(String),
}

/// The state two object steps share: the local ids the build step left behind.
#[derive(Default)]
struct Built {
    first: Option<u32>,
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
        "first-hour: {} steps walked, {} answered, {} refused, {} missing\nlive: run passed",
        observed.len(),
        count(Verdict::Pass),
        count(Verdict::Fail),
        count(Verdict::Missing),
    ))
}

/// The walk itself. It writes the recording before it returns, so a run that
/// failed halfway still leaves a file the xtask half can judge.
async fn walk(harness: &Harness, owner: &mut Session, chat: &mut Session) -> Result<(), String> {
    let gaps = read_gaps();
    let mut built = Built::default();
    let mut observed = Vec::with_capacity(first_hour::STEPS.len());
    for step in first_hour::STEPS {
        let row = step_once(harness, owner, chat, step, &gaps, &mut built).await;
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
/// list: every step then prints MISSING and the xtask half says why.
fn read_recording(harness: &Harness) -> Vec<Observed> {
    let path = harness.region_log.with_extension(first_hour::RECORD_NAME);
    std::fs::read(&path)
        .ok()
        .and_then(|bytes| first_hour::parse_recording(&bytes).ok())
        .unwrap_or_default()
}

/// The expected-gap list, read from the repository. An unreadable list is not a
/// run failure: the walk records every step and the xtask half refuses the run
/// there, where both servers' recordings are in one place.
fn read_gaps() -> Vec<first_hour::Gap> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(first_hour::GAPS_PATH);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| first_hour::parse_gaps(&text).ok())
        .unwrap_or_default()
}

/// One step: knock, wait, and say what came back.
async fn step_once(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    step: &'static Step,
    gaps: &[first_hour::Gap],
    built: &mut Built,
) -> Observed {
    let (verdict, note) = match knock(harness, owner, chat, step, built).await {
        Knock::Sent => match wait_for_answer(owner, chat, answers(step.id), witness(step.id)).await
        {
            Some(name) => (Verdict::Pass, format!("the region answered {name}")),
            None => (
                Verdict::Missing,
                format!("no answer within {} s", first_hour::STEP_WAIT.as_secs()),
            ),
        },
        Knock::Unbuilt(how) => (Verdict::Missing, format!("not knocked: {how}")),
        Knock::Refused(error) => (Verdict::Fail, format!("the circuit refused: {error}")),
    };

    // A missing step says which line of the list closes it, so a reader of the
    // recording alone can tell an expected gap from one that arrived unnoticed.
    let note = if verdict == Verdict::Missing {
        match gaps.iter().find(|gap| gap.step == step.id) {
            Some(gap) => format!("{note}; {} closes it", gap.closes),
            None => format!("{note}; no gaps line names it"),
        }
    } else {
        note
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
    // bounded is not knocked, whatever the match below says. A step added to
    // [`answers`] without an arm here therefore records MISSING with the note
    // `no reason recorded for this step`, which the judge refuses as an
    // unlisted gap rather than letting it pass quietly.
    if answers(step.id).is_empty() {
        return Knock::Unbuilt(no_builder(step));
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
        "build-object" => match owner
            .send(
                &world::box_at(agent, HERE + Vec3::Y * 2.0, Vec3::splat(1.0)),
                true,
            )
            .await
        {
            Ok(()) => {
                built.first = first_local(owner);
                Knock::Sent
            }
            Err(error) => Knock::Refused(error.to_string()),
        },
        "link-objects" => {
            if built.first.is_none() {
                return Knock::Unbuilt("the build step left no object to link");
            }
            let second = world::box_at(agent, HERE + Vec3::Y * 4.0, Vec3::splat(1.0));
            if let Err(error) = owner.send(&second, true).await {
                return Knock::Refused(error.to_string());
            }
            let Some(second) = first_local(owner) else {
                return Knock::Unbuilt("the second box came back with no local id");
            };
            let link = ObjectLink {
                agent_data: object_link::AgentData {
                    agent_id: agent.agent_id,
                    session_id: agent.session_id,
                },
                object_data: vec![object_link::ObjectData {
                    object_local_id: second,
                }],
                omitted_trailing_blocks: 0,
            };
            match owner.send(&link, true).await {
                Ok(()) => Knock::Sent,
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "copy-object" => {
            let Some(local) = built.first else {
                return Knock::Unbuilt("the build step left no object to copy");
            };
            let duplicate = ObjectDuplicate {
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
            };
            match owner.send(&duplicate, true).await {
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
        _ => Knock::Unbuilt(NO_REASON),
    }
}

/// The reason a step hits when no arm names it. A step that reaches it is a
/// step [`answers`] knocks on and [`knock`] has no arm for, which the test at
/// the bottom of this file refuses.
const NO_REASON: &str = "no reason recorded for this step";

/// Why a step was not knocked. One sentence per reason, so the recording says
/// which of them it is without a reader having to open this file.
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
/// The walk is the one step that needs it. Both of its answers are object
/// updates, and an object update is also what the region sends for anything
/// else that moves or changes, so a walk recorded PASS on a prim update would
/// witness nothing about walking. The avatar-carrying update is the witness the
/// pin's own `walk` scenario takes.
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
        _ => None,
    }
}

/// Drive both circuits until an answer arrives, and name the first one.
async fn wait_for_answer(
    owner: &mut Session,
    chat: &mut Session,
    answers: &[MsgId],
    witness: Option<fn(&IncomingPacket) -> bool>,
) -> Option<String> {
    let deadline = Instant::now() + first_hour::STEP_WAIT;
    while Instant::now() < deadline {
        for session in [&mut *owner, &mut *chat] {
            if session.drive(SLICE).await.is_err() {
                continue;
            }
            while let Some(packet) = session.poll_inbox() {
                if answers.contains(&packet.id) && witness.is_none_or(|holds| holds(&packet)) {
                    return Some(
                        message_info(packet.id)
                            .map(|info| info.name.to_string())
                            .unwrap_or_else(|| "an unnamed message".to_string()),
                    );
                }
            }
        }
    }
    None
}

/// The first object local id on a circuit, from the updates the region just
/// sent. The build step keeps it so the link and copy steps have something to
/// act on.
fn first_local(session: &mut Session) -> Option<u32> {
    while let Some(packet) = session.poll_inbox() {
        if packet.id == ObjectUpdate::ID
            && let Some(seen) = world::objects_in(&packet).first()
        {
            return Some(seen.local_id);
        }
    }
    None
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
    use super::{NO_REASON, answers, no_builder, witness};
    use ferroan_protocol::msgs::{ObjectUpdate, object_update};
    use ferroan_protocol::{IncomingPacket, Msg, Writer};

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
}
