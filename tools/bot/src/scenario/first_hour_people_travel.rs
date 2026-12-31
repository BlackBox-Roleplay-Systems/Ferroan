// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q936: the people-and-travel steps of the first hour whose doors the pin's own
//! dispatch answers, and which the walk can knock on without leaving the region.
//!
//! This file is a child of [`super`] so that it reaches the walk's machinery --
//! [`super::SLICE`], [`super::note_known`], [`super::name_of`], [`super::Built`],
//! [`super::Heard`], [`super::Read`] and [`super::Where`] -- without any of it
//! becoming public, and the shared file carries the delegation and nothing else. It
//! cannot add a variant to [`super::Seek`], so it does not use
//! [`super::wait_for_answer`]: each door here writes its own bounded wait over the
//! same slice, the same notes and the same [`super::Read`], and returns
//! [`super::Knock::Heard`] so that no second wait runs behind it.
//!
//! Three of the item's eleven steps are knocked on here, and each of the three has
//! one thing in common: the pinned region answers it on a circuit this walk drives,
//! with a packet this crate can name, and the answer is the behaviour the row names
//! rather than a refusal of it.
//!
//! * **`teleport-map`.** `LLClientView.HandleTeleportLocationRequest` (10776-10800
//!   at Pin10 `7dbaf74dd6`) hands the request to `EntityTransferModule.Teleport`,
//!   whose `CompareRegionHandles` branch (652-655) is the same-region one and ends
//!   at `TeleportAgentWithinRegion`, which sends `SendTeleportStart` (752) and then
//!   `SendLocalTeleport` (759) -- so `TeleportStart` 73 then `TeleportLocal` 64.
//!   Every refusal on that path is a `SendTeleportFailed` (2285-2295), which this
//!   file reads as a wrong answer and not as the row's answer.
//! * **`make-friendship`.** `FriendsModule.OnApproveFriendRequest` (734-738) calls
//!   `AddFriendship` (740-773), which stores the pair and then, because the observer
//!   is in the same region, takes the `LocalFriendshipApproved` branch at 757 and
//!   sends `SendAgentOnline` -- `OnlineNotification` 322 -- on the circuit that
//!   accepted. The module is enabled under the configuration this walk runs:
//!   `config-include/Grid.ini` has a `[Modules]` section and no `FriendsModule` key,
//!   so `Initialise` (152-165) reads the default and the default is the module's own
//!   `Name` (228-231).
//! * **`end-friendship`.** `FriendsModule.RemoveFriendship` (804-832) sends
//!   `SendTerminateFriend` at 812 **unconditionally**, so the region echoes
//!   `TerminateFriendship` 300 to the circuit that asked whatever the delete did,
//!   and sends `AlertMessage` 134 -- "Unable to terminate friendship on this sim."
//!   -- beside it when the delete failed. The echo is the answer and the alert is
//!   read as a wrong one, so a region that could not delete still records the row it
//!   answered and says why.
//!
//! The other eight steps of the item are not knocked on here, and
//! [`super::no_builder`] says why for each of them in one sentence cited to the pin.
//! The short of it is that a step whose reference-side answer is a refusal, a
//! silence or a door the region's configuration switches off cannot be a row: a
//! MISSING on the reference side is the one verdict no gaps line excuses, and a wrong
//! answer is a failure on either side.
//!
//! Nothing here bounds a size of its own. Every packet is decoded by
//! `ferroan-protocol`, whose reader bounds every block against the body it was
//! handed, and the two strings this file puts into a note -- a `TeleportFailed`'s
//! reason and an `AlertMessage`'s text -- are cut by [`crate::first_hour::cut_note`]
//! when the row is rendered.

use std::time::{Duration, Instant};

use ferroan_protocol::msgs::{
    AcceptFriendship, AlertMessage, OnlineNotification, TeleportFailed, TeleportStart,
    TerminateFriendship, accept_friendship, terminate_friendship,
};
use ferroan_protocol::{IncomingPacket, Msg, field_str};
use glam::Vec3;
use uuid::Uuid;

use super::{Built, Harness, Heard, Knock, Read, SLICE, Session, Where, name_of, note_known};
use crate::first_hour::{self, Step};
use crate::scenario::region_handle;
use crate::world;

/// How far along each axis the map step teleports the walker, and back.
///
/// Both ends are inside the region and neither is the one place the pin substitutes
/// for itself: `TeleportAgentWithinRegion` (709-718) replaces a position outside
/// `PositionIsInCurrentRegion` with `(128, 128, 128)` and one of exactly
/// `(128, 128, 22.5)` with the region's default landing point, so a destination that
/// was either of those would teleport somewhere the step never asked for and the row
/// would witness a substitution. [`super::HERE`] is the walk's own standing spot and
/// is not either.
const AWAY: Vec3 = Vec3::new(140.0, 140.0, 24.0);

/// The region is 256 metres on each side, so a place inside it is inside on both
/// axes and above the ground. Held here and not in a test because both halves of
/// it are constants: the assertion is a compile-time fact about a literal, and a
/// test that reads as a check of the region would be a check of nothing. The test
/// below holds what is *not* a constant -- that [`AWAY`] is not
/// [`super::HERE`], and that the pin's two substitutions are neither of them.
const _: () = assert!(
    AWAY.x > 0.0 && AWAY.x < 256.0 && AWAY.y > 0.0 && AWAY.y < 256.0 && AWAY.z > 0.0,
    "the map step's away place is off the region"
);

/// How long the walk waits for the region to bring the walker back.
///
/// A same-region teleport answers in one datagram -- the pin's own path sends
/// `TeleportStart` and `TeleportLocal` back to back (752-759) -- so this is an order
/// of magnitude past what the round trip needs and far inside
/// [`first_hour::STEP_WAIT`], which the outbound wait may already have spent.
const RETURN_WAIT: Duration = Duration::from_secs(5);

/// How long a step drives both circuits before it sends its own packet.
///
/// The inbox is not empty when a step begins: the previous step's wait returned as
/// soon as it had its answer and whatever else was in flight stayed. That matters
/// here and nowhere else in this file, because `TeleportStart` carries no agent id
/// -- `Info` is one `U32` of flags (message template 1489-1493) -- so a packet left
/// over from an earlier teleport would answer a map step that had not sent one yet,
/// and the row would be a PASS for a teleport nobody asked for.
const SETTLE: Duration = Duration::from_millis(500);

/// Why a step this module was handed is not one of its doors.
///
/// Reached by nothing: [`handled`] and [`door_of`] are the same ladder, and the test
/// at the bottom of this file holds [`HANDLED`] to it. A step that arrives here has
/// been added to [`crate::first_hour::KNOCKED`] without an arm, which is the
/// inconsistency the walk's own test exists to refuse, so it records UNTRIED and the
/// compare says so rather than knocking on a door this file has no predicate for.
const NO_DOOR_HERE: &str = "Q936's module was handed a step it has no door for";

/// A packet carrying one of the doors' message numbers that would not decode.
///
/// The message number is the region's answer to this step and the body is not this
/// crate's reading of it, so the row records a wrong answer and not silence: a
/// MISSING is the one verdict a gaps line excuses, and a body this crate cannot
/// decode is not a door the server left closed.
const UNDECODABLE: &str = "the region answered and this crate could not decode the body";

/// A refusal that carried no reason.
///
/// `SendTeleportFailed` writes `Info.Reason` from a string the caller supplies
/// (2285-2295 at Pin10), so every refusal the pin raises carries one; an empty field
/// is a region that refused and said nothing, which is still not the row's answer.
const NO_REASON_GIVEN: &str = "the region refused and gave no reason";

/// An alert that carried no text.
const NO_ALERT_TEXT: &str = "the region sent an alert with no text in it";

/// Why the map step had no region handle to teleport to.
///
/// A grid-mode harness always carries the neighbour and with it the home region's
/// tiles, so this is the standalone shape and not a run the brief asks for. It is a
/// [`Knock::Unready`] and not a [`Knock::Untried`] because the walk does do the
/// step: nothing left the circuit, so there is no answer to be missing and the fault
/// is this bot's, which is the difference the two verdicts exist to keep apart.
const NO_HOME_REGION: &str = "the harness named no home region, so the walk had no region \
                              handle to teleport to";

/// The steps this module knocks on, in the walk's own order.
///
/// Read by [`handled`], which is the one question the shared walk asks of this
/// module, and held to [`door_of`] -- the ladder that decides which door a step
/// knocks on and which predicate bounds its answer -- by the test at the bottom of
/// this file. Two readers of one list, and the test is what says they are the same
/// list: a step added to [`crate::first_hour::KNOCKED`] and not to a `match` arm
/// here is delegated to this module and finds no door, records
/// [`Knock::Untried`] with [`NO_DOOR_HERE`], and the compare says no untried line
/// names it rather than letting a step pass for a door that was never knocked on.
pub(super) const HANDLED: &[&str] = &["teleport-map", "make-friendship", "end-friendship"];

/// Which door `id` knocks on, or `None` when it knocks on no door of this module.
fn door_of(id: &str) -> Option<Door> {
    match id {
        "teleport-map" => Some(Door::Map),
        "make-friendship" => Some(Door::Friendship),
        "end-friendship" => Some(Door::Sever),
        _ => None,
    }
}

/// Whether `id` is a step this module knocks on.
pub(super) fn handled(id: &str) -> bool {
    HANDLED.contains(&id)
}

/// The three doors. One enum rather than three arms of a `match` on a `&str`, so
/// that [`knock`]'s dispatch is exhaustive over the doors and has no unreachable arm
/// for a step to fall into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Door {
    /// `TeleportLocationRequest` to a place inside the region the walker stands in.
    Map,
    /// `AcceptFriendship` naming the standing observer.
    Friendship,
    /// `TerminateFriendship` naming the standing observer.
    Sever,
}

/// Knock on `step`'s door and say what the wait heard.
///
/// `draws` is not taken: none of the three doors asks for a place to draw, and the
/// map step's two places are [`AWAY`] and [`super::HERE`], both fixed, so that a
/// replay of the run teleports to the same two spots and gives the same table.
pub(super) async fn knock(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    step: &'static Step,
    built: &mut Built,
) -> Knock {
    let Some(door) = door_of(step.id) else {
        return Knock::Untried(NO_DOOR_HERE);
    };
    let observer = harness.chat.principal_id;
    settle(owner, chat, built).await;
    match door {
        Door::Map => map(harness, owner, chat, built).await,
        Door::Friendship => friendship(owner, chat, built, observer).await,
        Door::Sever => sever(owner, chat, built, observer).await,
    }
}

/// The map step: teleport away inside the region, then back.
///
/// The region's own handle is the one the harness knows for the region the walker
/// stands in -- `Neighbour::home_x` and `home_y` are the home region's map tiles,
/// which is what [`super::teleport_neighbour`] proves by hopping there and holding
/// the region uuid it lands in -- and not one invented here, because the pin
/// validates the handle against its own world location (10786-10797 at Pin10) and a
/// handle outside the region is not rewritten but forwarded, which is a cross-region
/// teleport and a `TeleportFailed` rather than this row.
///
/// The verdict is the round trip's and not the outbound one's: the step's answer is
/// not recorded until the region has brought the walker back too, because a row
/// named "teleport on the map" that passed on a teleport away and left the avatar
/// there would not be the row's behaviour, and because the brief asks that the walk
/// come back afterwards. A refusal of the return is therefore a wrong answer and not
/// housekeeping, and a return that says nothing inside [`RETURN_WAIT`] is reported as
/// the walk's own silence rather than as the region's.
async fn map(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
) -> Knock {
    let Some(neighbour) = harness.neighbour.as_ref() else {
        return Knock::Unready(NO_HOME_REGION);
    };
    let handle = region_handle(neighbour.home_x, neighbour.home_y);
    let agent = owner.agent();
    if let Err(error) = owner
        .send(&world::teleport_to(agent, handle, AWAY), true)
        .await
    {
        return Knock::Refused(error.to_string());
    }
    let mut heard = wait(owner, chat, built, first_hour::STEP_WAIT, teleport_read).await;
    if heard.answer.is_none() {
        // The walker never left, so there is nothing to bring back and a second
        // request would be a second teleport of an avatar that is where it stood.
        return Knock::Heard(heard);
    }
    // The outbound answer is in hand and the row is not. Clearing it here is what
    // makes the return part of the verdict rather than an appendix to it.
    heard.answer = None;
    if let Err(error) = owner
        .send(&world::teleport_to(agent, handle, super::HERE), true)
        .await
    {
        heard
            .wrong
            .get_or_insert_with(|| format!("the region refused the walk's way back: {error}"));
        return Knock::Heard(heard);
    }
    let back = wait(owner, chat, built, RETURN_WAIT, teleport_read).await;
    heard.error = heard.error.or(back.error);
    match back.answer {
        Some(name) => heard.answer = Some(name),
        None => {
            // A refusal of the way back is the more specific fact and is kept;
            // silence is reported as the walk's own, because a region that said
            // nothing on the way back did not answer a question it was never asked.
            heard.wrong = heard.wrong.or(back.wrong);
            heard.wrong.get_or_insert_with(|| {
                format!(
                    "the region teleported the walker away and gave no answer to the way back \
                     within {} s",
                    RETURN_WAIT.as_secs()
                )
            });
        }
    }
    Knock::Heard(heard)
}

/// The friendship step: accept the standing observer as a friend.
///
/// `AcceptFriendship`'s `TransactionBlock.TransactionID` is the friend's agent id and
/// not a transaction number: the pin's handler reads it as the `friendID` it hands
/// `OnApproveFriendRequest`, whose second parameter `FriendsModule` names `friendID`
/// (734-738) and passes to `AddFriendship`. `FolderData` is the folder the calling
/// card goes into, the handler's own body never reads it, and an empty block writes a
/// zero count, which is what the pin's `FolderData.Length` loop wants when there is
/// no calling-card module to write into.
///
/// `end-friendship`, the next step of the walk, severs the pair this makes, so the
/// walk does not leave a friendship behind for the run after it to find. That the
/// pin's delete succeeded is not this step's question, and cannot be made one by its
/// answer: `RemoveFriendship` echoes the termination whatever the delete did (812 at
/// Pin10). What witnesses the round trip is the run -- two runs of the whole walk
/// gave the same table.
async fn friendship(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    observer: Uuid,
) -> Knock {
    let agent = owner.agent();
    let request = AcceptFriendship {
        agent_data: accept_friendship::AgentData {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
        },
        transaction_block: accept_friendship::TransactionBlock {
            transaction_id: observer,
        },
        folder_data: Vec::new(),
        omitted_trailing_blocks: 0,
    };
    if let Err(error) = owner.send(&request, true).await {
        return Knock::Refused(error.to_string());
    }
    let heard = wait(
        owner,
        chat,
        built,
        first_hour::STEP_WAIT,
        |packet, arrived| friendship_read(packet, arrived, observer),
    )
    .await;
    Knock::Heard(heard)
}

/// The severance step: end the friendship the step before it made.
///
/// `ExBlock.OtherID` is the friend being dropped, which is the standing observer. The
/// answer is the region's own echo of `TerminateFriendship`, read on the circuit that
/// asked: `RemoveFriendship` also tells the *friend* the friendship ended (1012-1040
/// at Pin10), and that copy names the walker and not the observer, so [`sever_read`]
/// keeps it out of the verdict instead of letting one viewer's circuit answer for a
/// packet addressed to the other.
async fn sever(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    observer: Uuid,
) -> Knock {
    let agent = owner.agent();
    let request = TerminateFriendship {
        agent_data: terminate_friendship::AgentData {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
        },
        ex_block: terminate_friendship::ExBlock { other_id: observer },
    };
    if let Err(error) = owner.send(&request, true).await {
        return Knock::Refused(error.to_string());
    }
    let heard = wait(
        owner,
        chat,
        built,
        first_hour::STEP_WAIT,
        |packet, arrived| sever_read(packet, arrived, observer),
    )
    .await;
    Knock::Heard(heard)
}

/// Drive both circuits until neither carries a packet, bounded by [`SETTLE`].
///
/// Every report on the way is noted into [`Built`] exactly as [`super::slice`] notes
/// it, so a drain costs the walk nothing: a prim the region reports here is still a
/// prim the region reported and still a place a draw keeps out of, and an avatar
/// report is still the walker's position.
async fn settle(owner: &mut Session, chat: &mut Session, built: &mut Built) {
    let deadline = Instant::now() + SETTLE;
    while Instant::now() < deadline {
        let owner_busy = match drain(owner, built).await {
            Ok(busy) => busy,
            // A circuit that will not drive is the step's own failure and not a
            // reason to stop looking: the wait behind this drain reads the same
            // circuit and records the failure there, where the row can carry it.
            Err(()) => return,
        };
        let chat_busy = match drain(chat, built).await {
            Ok(busy) => busy,
            Err(()) => return,
        };
        if !owner_busy && !chat_busy {
            return;
        }
    }
}

/// Drive one circuit for one slice and note everything that arrived. `Ok(false)` says
/// the circuit carried nothing.
async fn drain(session: &mut Session, built: &mut Built) -> Result<bool, ()> {
    if session.drive(SLICE).await.is_err() {
        return Err(());
    }
    let mut busy = false;
    while let Some(packet) = session.poll_inbox() {
        busy = true;
        built.walker.note(&packet, built.walker.who);
        note_known(built, &packet);
    }
    Ok(busy)
}

/// Drive both circuits until one of them answers, or `budget` runs out.
///
/// The same shape as [`super::wait_for_answer`] and the same rules -- a wrong answer
/// does not end the wait, so a region that sends a stray packet before the real one
/// still records the real one; a receive failure ends it and is recorded as a failure
/// and not as silence -- over a predicate this file owns, because the three doors'
/// answers are not the walk's [`super::Seek`] variants and this module cannot add
/// one.
async fn wait<F>(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    budget: Duration,
    read: F,
) -> Heard
where
    F: Fn(&IncomingPacket, Where) -> Read,
{
    let deadline = Instant::now() + budget;
    let mut heard = Heard::default();
    while Instant::now() < deadline {
        if slice(owner, built, &mut heard, Where::Owner, &read).await {
            return heard;
        }
        if slice(chat, built, &mut heard, Where::Chat, &read).await {
            return heard;
        }
    }
    heard
}

/// Drive one circuit for one slice and fold what arrived into `heard`.
///
/// `true` ends the wait: an answer arrived, or the circuit failed. Mirrors
/// [`super::slice`] down to the order of the two calls, which is the order that
/// matters -- the note comes **after** the read, because a prim filled into
/// [`Built::known`] before the read would be refused by the read that looks for a new
/// one.
async fn slice<F>(
    session: &mut Session,
    built: &mut Built,
    heard: &mut Heard,
    arrived: Where,
    read: &F,
) -> bool
where
    F: Fn(&IncomingPacket, Where) -> Read,
{
    if let Err(error) = session.drive(SLICE).await {
        heard.error.get_or_insert_with(|| error.to_string());
        return true;
    }
    while let Some(packet) = session.poll_inbox() {
        built.walker.note(&packet, built.walker.who);
        let outcome = read(&packet, arrived);
        note_known(built, &packet);
        match outcome {
            Read::Answer => {
                heard.answer = Some(name_of(&packet));
                return true;
            }
            Read::Wrong(reason) => {
                heard.wrong.get_or_insert(reason);
            }
            Read::Other => {}
        }
    }
    false
}

/// The map step's predicate: the region beginning a teleport, on the circuit that
/// asked.
///
/// [`TeleportStart`] carries no agent id, so the circuit is the only thing that says
/// whose teleport it is, and the standing observer never teleports in this walk. A
/// `TeleportFailed` is the region answering and not answering this row, so it is a
/// wrong one carrying the reason the pin's own `SendTeleportFailed` was handed
/// (2285-2295 at Pin10) -- "You are frozen", "Previous teleport process incomplete.
/// Please retry shortly.", "Internal error" -- and not the row's answer, because a row
/// named "teleport on the map" satisfied by a refusal is not that behaviour.
fn teleport_read(packet: &IncomingPacket, arrived: Where) -> Read {
    if arrived != Where::Owner {
        return Read::Other;
    }
    if packet.id == TeleportStart::ID {
        return Read::Answer;
    }
    if packet.id == TeleportFailed::ID {
        return match packet.decode::<TeleportFailed>() {
            Ok(failed) => Read::Wrong(reason_of(&failed)),
            Err(_) => Read::Wrong(UNDECODABLE.to_string()),
        };
    }
    Read::Other
}

/// The reason a `TeleportFailed` carries.
fn reason_of(failed: &TeleportFailed) -> String {
    let reason = field_str(&failed.info.reason);
    if reason.is_empty() {
        NO_REASON_GIVEN.to_string()
    } else {
        reason
    }
}

/// The friendship step's predicate: the region reporting the observer online to the
/// viewer who accepted them, on the circuit that accepted.
///
/// Two things tell this notification apart from traffic, and the pin gives both. The
/// circuit is one: `AddFriendship` calls `SendAgentOnline` on `client`, the client that
/// approved, on **both** of its branches -- the local one at 757 and the remote one at
/// 770 -- and never on the friend's, so a 322 on the observer's circuit is a packet
/// about this step arriving at the wrong viewer and a packet on the walker's is the
/// answer. The agent block is the other, and it is read and not merely counted: the
/// same call sends the friend it stored, so a notification naming anybody else is the
/// region reporting an avatar this step did not accept, and a row that took it would be
/// a PASS for a friendship between two other people.
fn friendship_read(packet: &IncomingPacket, arrived: Where, observer: Uuid) -> Read {
    if arrived != Where::Owner {
        return Read::Other;
    }
    if packet.id != OnlineNotification::ID {
        return Read::Other;
    }
    match packet.decode::<OnlineNotification>() {
        Ok(note)
            if note
                .agent_block
                .iter()
                .any(|block| block.agent_id == observer) =>
        {
            Read::Answer
        }
        Ok(_) => Read::Wrong(
            "the region reported an avatar online that this step did not accept".to_string(),
        ),
        Err(_) => Read::Wrong(UNDECODABLE.to_string()),
    }
}

/// The severance step's predicate: the region echoing the termination back to the
/// circuit that asked, or telling it the delete failed.
fn sever_read(packet: &IncomingPacket, arrived: Where, observer: Uuid) -> Read {
    if arrived != Where::Owner {
        return Read::Other;
    }
    if packet.id == TerminateFriendship::ID {
        return match packet.decode::<TerminateFriendship>() {
            // The observer's own copy of the termination names the walker, and it is
            // addressed to the other viewer: traffic in flight and not this row.
            Ok(done) if done.ex_block.other_id == observer => Read::Answer,
            Ok(_) => Read::Other,
            Err(_) => Read::Wrong(UNDECODABLE.to_string()),
        };
    }
    if packet.id == AlertMessage::ID {
        // `RemoveFriendship` sends this when `DeleteFriendship` refused (806-807 at
        // Pin10), and it still echoes the termination afterwards, so the two arrive
        // together and the echo wins: [`super::resolve`] puts an answer over a wrong
        // one and the row says the region answered.
        return match world::alert_text(packet) {
            Some(text) if !text.is_empty() => Read::Wrong(text),
            Some(_) => Read::Wrong(NO_ALERT_TEXT.to_string()),
            None => Read::Wrong(UNDECODABLE.to_string()),
        };
    }
    Read::Other
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_protocol::msgs::{
        alert_message, online_notification, teleport_failed, teleport_start,
    };
    use ferroan_protocol::{MsgId, Writer};

    /// One packet, encoded the way the region encodes one.
    fn packet_of<M: Msg>(id: MsgId, message: &M) -> IncomingPacket {
        let mut writer = Writer::new();
        message.encode_body(&mut writer);
        IncomingPacket {
            flags: 0,
            sequence: 1,
            id,
            body: writer.buf,
            acks: Vec::new(),
            extra: Vec::new(),
            expanded_len: 0,
        }
    }

    /// A packet carrying one of the doors' message numbers and a body too short for
    /// it. `len` bytes of zero, which is short and not empty: `Reader::take` fills a
    /// field that starts exactly at the end of a body with zeroes, so an empty body
    /// decodes and a three-byte body cannot.
    fn short_body(id: MsgId, len: usize) -> IncomingPacket {
        IncomingPacket {
            flags: 0,
            sequence: 1,
            id,
            body: vec![0u8; len],
            acks: Vec::new(),
            extra: Vec::new(),
            expanded_len: 0,
        }
    }

    fn observer() -> Uuid {
        Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888)
    }

    fn stranger() -> Uuid {
        Uuid::from_u128(0x9999_8888_7777_6666_5555_4444_3333_2222)
    }

    /// The reason a read gave, or a panic naming the read it did not give.
    fn wrong_of(read: Read) -> String {
        let Read::Wrong(reason) = read else {
            panic!("a read that is not a wrong answer");
        };
        reason
    }

    fn start() -> TeleportStart {
        TeleportStart {
            info: teleport_start::Info { teleport_flags: 16 },
        }
    }

    fn failed_with(reason: &[u8]) -> TeleportFailed {
        TeleportFailed {
            info: teleport_failed::Info {
                agent_id: stranger(),
                reason: reason.to_vec(),
            },
            alert_info: Vec::new(),
            omitted_trailing_blocks: 0,
        }
    }

    fn terminating(other: Uuid) -> TerminateFriendship {
        TerminateFriendship {
            agent_data: terminate_friendship::AgentData {
                agent_id: stranger(),
                session_id: Uuid::nil(),
            },
            ex_block: terminate_friendship::ExBlock { other_id: other },
        }
    }

    fn notifying(ids: &[Uuid]) -> OnlineNotification {
        OnlineNotification {
            agent_block: ids
                .iter()
                .map(|id| online_notification::AgentBlock { agent_id: *id })
                .collect(),
            omitted_trailing_blocks: 0,
        }
    }

    fn alerting(text: &[u8]) -> AlertMessage {
        AlertMessage {
            alert_data: alert_message::AlertData {
                message: text.to_vec(),
            },
            alert_info: Vec::new(),
            omitted_trailing_blocks: 0,
        }
    }

    #[test]
    fn the_handled_list_and_the_door_ladder_agree() {
        let knocked: Vec<&str> = crate::first_hour::STEPS
            .iter()
            .map(|step| step.id)
            .filter(|id| door_of(id).is_some())
            .collect();
        assert_eq!(knocked, HANDLED);
        // `handled` is what the shared walk asks, and it reads the list rather
        // than the ladder, so the two agreeing is the only thing that says a step
        // the walk delegates here has a door to delegate to.
        for id in HANDLED {
            assert!(handled(id), "{id} is in the list and not in the ladder");
            assert!(door_of(id).is_some(), "{id} has no door");
        }
        for step in crate::first_hour::STEPS {
            assert_eq!(
                handled(step.id),
                door_of(step.id).is_some(),
                "{} is asked one question and answered by another",
                step.id
            );
        }
        for id in ["", "walk", "teleport-home", "find-person"] {
            assert!(!handled(id), "{id} is not a step of this module");
            assert!(
                door_of(id).is_none(),
                "{id} has a door and no place in the list"
            );
        }
    }

    #[test]
    fn every_handled_step_is_a_step_of_the_walk_and_is_knocked() {
        for id in HANDLED {
            assert!(
                crate::first_hour::STEPS.iter().any(|step| step.id == *id),
                "{id} is handled and is not a step of the first hour"
            );
            assert!(
                crate::first_hour::KNOCKED.contains(id),
                "{id} is handled and the step table does not knock on it"
            );
        }
    }

    #[test]
    fn a_step_the_ladder_does_not_name_is_not_handled() {
        for step in crate::first_hour::STEPS {
            if HANDLED.contains(&step.id) {
                continue;
            }
            assert!(!handled(step.id), "{} is handled by no door", step.id);
        }
        // The eight the item names and this module does not knock on.
        for id in [
            "teleport-landmark",
            "teleport-home",
            "teleport-offer",
            "find-person",
            "create-group",
            "join-group",
            "leave-group",
            "log-out-in",
        ] {
            assert!(
                !handled(id),
                "{id} is handled and this module does not knock on it"
            );
        }
        assert!(!handled(""));
        assert!(!handled("walk"));
    }

    #[test]
    fn a_teleport_start_on_the_asking_circuit_answers_the_map_step() {
        let packet = packet_of(TeleportStart::ID, &start());
        assert!(matches!(teleport_read(&packet, Where::Owner), Read::Answer));
    }

    #[test]
    fn a_teleport_start_on_the_other_circuit_is_not_the_map_step_s_answer() {
        let packet = packet_of(TeleportStart::ID, &start());
        // `TeleportStart` carries no agent id, so the circuit is the only thing that
        // says whose teleport it is. A predicate that polled either circuit -- which
        // is what a `Where::Either` step is allowed to do -- passes on the observer's
        // as well as the walker's, and this row would then be answered by a teleport
        // the walker never asked for.
        assert!(matches!(teleport_read(&packet, Where::Chat), Read::Other));
    }

    #[test]
    fn a_teleport_failure_is_a_wrong_answer_carrying_the_reason() {
        let packet = packet_of(TeleportFailed::ID, &failed_with(b"You are frozen\0"));
        assert_eq!(
            wrong_of(teleport_read(&packet, Where::Owner)),
            "You are frozen"
        );
        assert!(matches!(teleport_read(&packet, Where::Chat), Read::Other));
    }

    #[test]
    fn a_refusal_with_no_reason_is_wrong_and_says_so() {
        let packet = packet_of(TeleportFailed::ID, &failed_with(Vec::new().as_slice()));
        assert_eq!(
            wrong_of(teleport_read(&packet, Where::Owner)),
            NO_REASON_GIVEN
        );
    }

    #[test]
    fn a_packet_of_no_door_is_traffic_and_not_an_answer() {
        let packet = packet_of(TeleportStart::ID, &start());
        assert!(matches!(
            friendship_read(&packet, Where::Owner, observer()),
            Read::Other
        ));
        assert!(matches!(
            sever_read(&packet, Where::Owner, observer()),
            Read::Other
        ));
        // An `AlertMessage` is the severance door's wrong answer and nothing else's.
        let alert = packet_of(AlertMessage::ID, &alerting(b"hello\0"));
        assert!(matches!(
            sever_read(&alert, Where::Owner, observer()),
            Read::Wrong(_)
        ));
        assert!(matches!(
            friendship_read(&alert, Where::Owner, observer()),
            Read::Other
        ));
    }

    #[test]
    fn a_body_this_crate_cannot_decode_is_a_wrong_answer_and_not_silence() {
        // Both of these start with a fixed-width block -- `TeleportFailed` with a
        // 16-byte agent id, `TerminateFriendship` with two -- so a body shorter than
        // that is a short read and will not decode. A MISSING is the one verdict a
        // gaps line excuses and the one this row cannot buy, so a packet that
        // arrived and did not decode is a wrong answer carrying a note, and not
        // silence.
        let refused = short_body(TeleportFailed::ID, 3);
        assert_eq!(wrong_of(teleport_read(&refused, Where::Owner)), UNDECODABLE);
        let echoed = short_body(TerminateFriendship::ID, 3);
        assert_eq!(
            wrong_of(sever_read(&echoed, Where::Owner, observer())),
            UNDECODABLE
        );
        // The same two bodies on the other circuit are traffic and not this row's.
        assert!(matches!(teleport_read(&refused, Where::Chat), Read::Other));
        assert!(matches!(
            sever_read(&echoed, Where::Chat, observer()),
            Read::Other
        ));
        // An *empty* body is not this case, and saying so here is what keeps the
        // test above honest about what it witnesses: the reader fills a fixed field
        // that starts at the end of a body with zeroes, so this one decodes and
        // carries no reason. It is still a wrong answer and not silence, which is
        // the property the row needs either way.
        let blank = short_body(TeleportFailed::ID, 0);
        assert_eq!(
            wrong_of(teleport_read(&blank, Where::Owner)),
            NO_REASON_GIVEN
        );
    }

    #[test]
    fn a_notification_naming_the_observer_answers_and_naming_a_stranger_does_not() {
        let named = packet_of(OnlineNotification::ID, &notifying(&[observer()]));
        assert!(matches!(
            friendship_read(&named, Where::Owner, observer()),
            Read::Answer
        ));
        // One block of two, the second the observer: a count would have passed on
        // either, and only the id says whose friend was made.
        let both = packet_of(
            OnlineNotification::ID,
            &notifying(&[stranger(), observer()]),
        );
        assert!(matches!(
            friendship_read(&both, Where::Owner, observer()),
            Read::Answer
        ));
        let alone = packet_of(OnlineNotification::ID, &notifying(&[stranger()]));
        assert!(matches!(
            friendship_read(&alone, Where::Owner, observer()),
            Read::Wrong(_)
        ));
        let none = packet_of(OnlineNotification::ID, &notifying(&[]));
        assert!(matches!(
            friendship_read(&none, Where::Owner, observer()),
            Read::Wrong(_)
        ));
    }

    #[test]
    fn a_notification_on_the_other_circuit_is_not_the_accepting_viewer_s_answer() {
        // `AddFriendship` sends `SendAgentOnline` to the client that approved, on both
        // of its branches (757 and 770 at Pin10) and never to the friend, so the
        // observer's own circuit carries no answer this step is owed. A predicate that
        // took either circuit would let the second viewer's traffic answer for a packet
        // the walker was never told, and the module says the circuit is one of the two
        // things that tell this notification apart from traffic.
        let named = packet_of(OnlineNotification::ID, &notifying(&[observer()]));
        assert!(matches!(
            friendship_read(&named, Where::Chat, observer()),
            Read::Other
        ));
        let none = packet_of(OnlineNotification::ID, &notifying(&[]));
        assert!(matches!(
            friendship_read(&none, Where::Chat, observer()),
            Read::Other
        ));
    }

    #[test]
    fn the_observers_own_copy_of_a_termination_is_not_the_answer() {
        // `RemoveFriendship` tells the friend too (1012-1040 at Pin10), and that copy
        // names the walker. A predicate that took any echo would let one viewer's
        // circuit answer for a packet addressed to the other.
        let asked = packet_of(TerminateFriendship::ID, &terminating(stranger()));
        assert!(matches!(
            sever_read(&asked, Where::Chat, observer()),
            Read::Other
        ));
        let echoed = packet_of(TerminateFriendship::ID, &terminating(observer()));
        assert!(matches!(
            sever_read(&echoed, Where::Owner, observer()),
            Read::Answer
        ));
        // An echo naming a third party is the region reporting a friendship neither
        // of these two viewers made.
        let third = packet_of(TerminateFriendship::ID, &terminating(Uuid::nil()));
        assert!(matches!(
            sever_read(&third, Where::Owner, observer()),
            Read::Other
        ));
    }

    #[test]
    fn a_failed_delete_is_read_with_its_text_and_not_as_silence() {
        let alert = packet_of(
            AlertMessage::ID,
            &alerting(b"Unable to terminate friendship on this sim.\0"),
        );
        assert_eq!(
            wrong_of(sever_read(&alert, Where::Owner, observer())),
            "Unable to terminate friendship on this sim."
        );
        // The same alert on the observer's own circuit is not this row's.
        assert!(matches!(
            sever_read(&alert, Where::Chat, observer()),
            Read::Other
        ));
    }

    #[test]
    fn the_away_place_is_not_the_pins_substitution_and_is_not_where_the_walk_stands() {
        // `TeleportAgentWithinRegion` (709-718 at Pin10) substitutes
        // `(128, 128, 128)` for a position outside the region and the region's
        // default landing point for one of exactly `(128, 128, 22.5)`. A destination
        // that was either would teleport somewhere the step never asked for, and the
        // row would witness a substitution rather than a teleport. That the place is
        // inside the region at all is the const assertion beside [`AWAY`], which is
        // where a constant bound belongs.
        assert_ne!(AWAY, super::super::HERE);
        assert!(AWAY.distance(super::super::HERE) > 1.0);
        assert_ne!(AWAY, Vec3::new(128.0, 128.0, 128.0));
        assert_ne!(AWAY, Vec3::new(128.0, 128.0, 22.5));
        // And the walk's own spot is not the second of the two either.
        assert_ne!(
            super::super::HERE,
            Vec3::new(128.0, 128.0, 22.5),
            "the walk stands on the place the pin substitutes for"
        );
    }
}
