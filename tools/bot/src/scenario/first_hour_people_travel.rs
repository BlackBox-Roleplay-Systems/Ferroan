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
//!   The announce is not the answer and this file does not read it as one: 73
//!   carries no agent id and says only that a teleport began, a `TeleportFailed`
//!   can follow it (688 on the same-region path, 1102, 1211 and 1270 on the
//!   cross-region one), and the packet that says the avatar moved is 64, which
//!   carries `Info.AgentID` and `Info.Position`. The row's answer is therefore a
//!   64 naming the walker and landing where the step asked, and every refusal on
//!   that path -- `SendTeleportFailed` (2285-2295) -- is read as a wrong answer.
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
//!   read as a wrong one beside it, so a region that could not delete still records
//!   the row it answered. It does not record *why*: [`super::resolve`] returns the
//!   answer's name and nothing else once there is an answer, so the alert's text is
//!   kept out of the row, and the pinned `DeleteFriendship` returns true on every
//!   path (1150-1155) so the reference cannot reach the case today.
//!
//! The other eight steps of the item are not knocked on here, and
//! [`super::no_builder`] says why for each of them in one sentence cited to the pin.
//! They are not one kind of step. Three -- `create-group`, `join-group` and
//! `leave-group` -- are a door the region's configuration switches off: the group
//! module is off in the pin's region defaults and this row seeds no parcels, so all
//! three handlers return before they send anything. The other five the reference
//! answers, and each is left because the walk has not built the door: a landmark
//! needs no upload, the estate-owner account may set home, an offer is `StartLure`
//! and the pin's `LureModule` is on by default, a people search is
//! `AvatarPickerRequest` which the pin always replies to, and the inventory read a
//! relogin needs is `fetch_folder` in this crate already. A step the pin refuses and
//! a step the walk has not built are both still not rows -- a MISSING on the
//! reference side is the one verdict no gaps line excuses, and a wrong answer is a
//! failure on either side -- but the five are Q970's work and the three are Q971's,
//! and only the three are a refusal by the pin. The correction is recorded with its
//! citations in `docs/found/Q936.md`.
//!
//! **Q970 has since knocked on the five**, in [`super::teleports`], which is a
//! sibling child of [`super`] and not three more doors here: the landmark, the
//! home, the offer, the people search and the relogin are five doors of five
//! different shapes where this file's three are one shape between them, so
//! [`HANDLED`] stays a list of three here and a list of five there, and a test in
//! each module holds the two apart from the third list beside them, [`super::q937`]'s
//! four. What Q970 takes from this file is the machinery and not the ladder --
//! [`AWAY`], [`RETURN_WAIT`], [`SETTLE`],
//! [`UNDECODABLE`], [`NO_ALERT_TEXT`], [`settle`], [`wait`] and [`teleport_read`],
//! with the reproduction scaffolding at the bottom of the file -- because the
//! brief's own rule for the three travel doors is that they reuse the map step's
//! round trip, its bounded drain and its landing check, and a landing check that
//! refuses a teleport which landed elsewhere is the one thing a second copy would
//! get subtly different.
//!
//! Nothing here bounds a size of its own. Every packet is decoded by
//! `ferroan-protocol`, whose reader bounds every block against the body it was
//! handed, and the two strings this file puts into a note -- a `TeleportFailed`'s
//! reason and an `AlertMessage`'s text -- are cut by [`crate::first_hour::cut_note`]
//! when the row is rendered.

use std::time::{Duration, Instant};

use ferroan_protocol::msgs::{
    AcceptFriendship, AlertMessage, OnlineNotification, TeleportFailed, TeleportLocal,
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
/// is not either. Choosing them is half of not witnessing a substitution; the other
/// half is [`LANDING_TOLERANCE`], which reads the place the region says it landed
/// at and refuses one that is not the place asked for.
///
/// Q970's two other travel doors spend the same place and not one of their own.
/// [`super::teleports`]'s landmark step walks the walker here before it asks for
/// the landmark, so that the landmark -- whose text the pin builds from the
/// avatar's own presence -- sits off [`super::HERE`]'s column and the landing the
/// row witnesses is measured there rather than on the column both substitutions
/// land on; its offer step does the same for the offerer, because the offer's
/// destination is built from the offerer's presence and a destination the step
/// never chose is not a witness of it. Both legs are [`teleport_read`] over
/// [`wait`], which is the reuse the row asks for and not a second copy of the
/// landing check.
pub(super) const AWAY: Vec3 = Vec3::new(140.0, 140.0, 24.0);

/// How near the place a leg asked for, the region's `TeleportLocal` has to land the
/// walker, measured along the ground in metres.
///
/// Five is the bound [`super::super::teleport_scenario`] already puts on the same
/// question, and along the ground it separates the two substitutions from
/// [`AWAY`], the place the outbound leg asks for: [`AWAY`] and [`super::HERE`] are
/// seventeen metres apart along the ground, and both of the places the pin
/// substitutes for sit on [`super::HERE`]'s own column -- `(128, 128, 128)` from
/// 709-713 and `RegionInfo.DefaultLandingPoint`'s field initial `(128, 128, 30)`
/// (`RegionInfo.cs` 117, the value the shipped `RegionServerDefaults.ini` lands on
/// because it carries no `DefaultLanding` key) -- so neither is within five of
/// [`AWAY`].
///
/// `Z` is left out of the measure on purpose. The pin clamps the height it sends to
/// the ground under the place plus half the avatar and a tenth
/// (`EntityTransferModule.cs` 726-733), then to the simulation's own minimum and
/// maximum (`EntityTransferModule.cs` 735-737), so the height that comes back
/// is the region's and not the request's; comparing it would refuse a landing the
/// pin itself made.
///
/// What that costs on the way back is stated here because it is a hole and not a
/// virtue. The return leg asks for [`super::HERE`], and both substitutions sit on
/// that column, so a region that landed the walker at either of them **on the way
/// back** is within five metres of the place that leg asked for and reads as the
/// answer. The pin does not make either substitution on the way back: it substitutes
/// for a position outside the region or for one of exactly `(128, 128, 22.5)`
/// (709-718), and [`super::HERE`] is neither, so opening this hole takes a region
/// that is not the pin. Closing it needs either a bound on `Z`, which the paragraph
/// above forbids, or a way back that stands off the substitutions' column, which
/// would move the walk's own spot. Neither is a question this bound can answer, so
/// what is witnessed on both legs is the horizontal refusal and the vertical one is
/// named here.
///
/// [`super::teleports`]'s offer step spends the same bound on a place that is not a
/// landing. `LureModule.OnStartLure` (158-162 and 181 at Pin10) builds the offer's
/// destination from the **offerer's** `presence.AbsolutePosition` and then writes that
/// same position into the (254) at `SendInstantMessage` 1192, so a step that wants to
/// witness where the offer was made from reads that field, and the height in it is the
/// one the region clamped the landing to -- the axis this measure leaves out for the
/// same reason. It is one bound over one question -- how near a place off the wire has
/// to be to the place the step chose -- and a second copy of it would be a second
/// answer to that question.
///
/// [`super::teleports`]'s relogin door spends it on `Z` and not on `X` and `Y` alone, and
/// the reason it can is that its arrival is not a teleport. A last login carries
/// `TeleportFlags.ViaLogin` and nothing else (`LLLoginService.cs` 706, and the
/// `pinfo.LastPosition` branch at 783-789 adds no flag), so `checkPhysics`'s disjunction
/// (`ScenePresence.cs` 1552-1558) is false and neither the physics raycast nor
/// `CheckAndAdjustLandingPoint_OS`'s landing-point substitution (7023-7041) moves the
/// walker; the two clamps that are left, `LLLoginService.cs` 786-787 and
/// `ScenePresence.cs` 1518-1533, are over `X` and `Y` only; and the single adjustment to
/// `Z` is the ground correction at 1549-1550, which **raises** the place to the terrain
/// under it plus the avatar's own half height and a hundredth (1536, 1544-1548)
/// -- about a
/// metre on a human avatar, inside five. So `super::teleports::judged` measures the height
/// against this bound and refuses an unexplained change of the review's 500 m, and the
/// five travel doors above still leave `Z` out, because a teleport does run the
/// substitutions this paragraph says a login does not.
pub(super) const LANDING_TOLERANCE: f32 = 5.0;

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
///
/// Q970's three doors spend it on the same leg the map step spends it on: the one
/// that puts the walker back where the walk stands. Each of the three has such a
/// leg, and none of them spends it on the leg the row is about -- the landmark
/// step's return, the home step's way back and the offer step's way back all get
/// this bound, and the leg that answers the row gets [`first_hour::STEP_WAIT`].
pub(super) const RETURN_WAIT: Duration = Duration::from_secs(5);

/// How long a step drives both circuits before it sends its own packet.
///
/// The inbox is not empty when a step begins: the previous step's wait returned as
/// soon as it had its answer and whatever else was in flight stayed. That matters
/// here and nowhere else in this file, because a packet left over from an earlier
/// teleport would answer a map step that had not sent one yet, and the row would be
/// a PASS for a teleport nobody asked for. The answer this file reads now carries the
/// walker's own agent id, so the leftover has to name the walker to do it -- which is
/// the case the drain exists for, and not a reason to drop it: a region that had
/// teleported the walker earlier in the same run leaves exactly that packet behind.
///
/// Every door of both travel modules is drained with it, [`super::teleports`]'s
/// five included, and the reason is the same for all eight: a step whose wait
/// begins on a circuit that still carries the previous step's answer records that
/// answer as its own.
pub(super) const SETTLE: Duration = Duration::from_millis(500);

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
///
/// [`super::teleports`]'s six predicates that read a body stand for the same
/// reason, and four of them carry this note: the relogin step's arrival read of a
/// (250), a (158) and a (382), the home step's (135), the offer step's (254) and
/// the people search's (28). Two do not. The create answer its landmark step waits
/// for (267) reaches the decode through `first_hour_inventory::create_read`, which
/// carries the same reasoning in its own words -- "an inventory create that would
/// not decode" -- and not through this constant, and `misrouted` answers a body it
/// cannot decode with `Read::Other` on purpose, its own doc grouping such a packet
/// with another viewer's instant message and a termination: a body this crate cannot
/// read is no proof the region routed an invitation to the wrong circuit.
pub(super) const UNDECODABLE: &str = "the region answered and this crate could not decode the body";

/// A refusal that carried no reason.
///
/// `SendTeleportFailed` writes `Info.Reason` from a string the caller supplies
/// (2285-2295 at Pin10), so every refusal the pin raises carries one; an empty field
/// is a region that refused and said nothing, which is still not the row's answer.
const NO_REASON_GIVEN: &str = "the region refused and gave no reason";

/// An alert that carried no text.
///
/// [`sever_read`] reads this off a (134) and [`super::teleports`]'s home step off
/// a (135), which is a different packet and the same fault: `SendAgentAlertMessage`
/// writes `AlertData.Message` through `Util.StringToBytes256`, which hands empty
/// content an empty field rather than a lone terminator (`Util.cs` 2851-2868), so
/// an alert with no text is one the region sent and this crate could not read an
/// answer out of.
pub(super) const NO_ALERT_TEXT: &str = "the region sent an alert with no text in it";

/// A landing that is not a place.
///
/// The position comes off the wire, and a non-finite one makes [`LANDING_TOLERANCE`]'s
/// comparison false however far the walker is -- `f32::NAN > 5.0` is false -- so a read
/// that went straight to the comparison would answer a teleport the region never made,
/// which is the same fault as the one this round's first finding was: a row recording
/// PASS for something it did not look at. The walk refuses a non-finite place wherever
/// it measures one, `tools/bot/src/scenario.rs` 1772 before the hop's landing height
/// and `fill_known` at `tools/bot/src/scenario/first_hour.rs` 699 before a reported
/// prim's place enters the set; this is the third, and the only one of the three that
/// decides a verdict rather than dropping a sample.
const NO_LANDING: &str = "the region landed the walker at a place that is not a finite point";

/// Why a travel door had no region handle to teleport within.
///
/// A grid-mode harness always carries the neighbour and with it the home region's
/// tiles -- `xtask/src/grid.rs` 3093-3100 fills it from `HOME_X` and `HOME_Y` -- so
/// this is the standalone shape and not a run the brief asks for. It is a
/// [`Knock::Unready`] and not a [`Knock::Untried`] because the walk does do the
/// step: nothing left the circuit, so there is no answer to be missing and the fault
/// is this bot's, which is the difference the two verdicts exist to keep apart.
///
/// Held here and read by [`super::teleports`] rather than restated there, for the
/// reason [`UNDECODABLE`] and [`NO_ALERT_TEXT`] are given: it is one fact about one
/// harness field, both modules record it for the same three doors of the same shape,
/// and two sentences for it would be two sentences to keep in step. The three of
/// [`super::teleports`]'s five doors that move the walker are held to it; the people
/// search and the relogin move nobody and never report it.
pub(super) const NO_HOME_REGION: &str = "the harness named no home region, so the walk had no \
                                        region handle to teleport to";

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
///
/// There are two more such lists, [`super::q937::HANDLED`] and
/// [`super::teleports::HANDLED`], and the three are disjoint. The walk asks them in
/// that order -- Q937's four first, this module's three second and Q970's five
/// third -- so a step named in two would be delegated to the earlier and never reach
/// the later, and a step named in none falls to the `answers`/`fetched` guard and
/// records [`Knock::Untried`] with [`super::no_builder`]'s own sentence. The test at
/// the bottom of each file holds the three apart, each of them naming the ids of the
/// other two.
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
///
/// Each leg's answer is a `TeleportLocal` for the walker at that leg's own place, and
/// a refusal on either leg is the row's wrong answer: [`teleport_read`] reads the
/// place, so a leg the region announced and then failed, or landed somewhere else,
/// is not the row.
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
    let mut heard = wait(
        owner,
        chat,
        built,
        first_hour::STEP_WAIT,
        |packet, arrived| teleport_read(packet, arrived, Where::Owner, agent.agent_id, AWAY),
    )
    .await;
    if heard.answer.is_none() {
        // The walker never left, so there is nothing to bring back and a second
        // request would be a second teleport of an avatar that is where it stood.
        return Knock::Heard(heard);
    }
    // The outbound answer is in hand and the row is not. Clearing it here is what
    // makes the return part of the verdict rather than an appendix to it, and the
    // outbound leg's wrong answers go with it for the same reason: the row's verdict
    // is the return's, and a note left behind would explain the return's silence by
    // something the region said on the way out.
    heard.answer = None;
    heard.wrong = None;
    if let Err(error) = owner
        .send(&world::teleport_to(agent, handle, super::HERE), true)
        .await
    {
        heard
            .wrong
            .get_or_insert_with(|| format!("the region refused the walk's way back: {error}"));
        return Knock::Heard(heard);
    }
    let back = wait(owner, chat, built, RETURN_WAIT, |packet, arrived| {
        teleport_read(packet, arrived, Where::Owner, agent.agent_id, super::HERE)
    })
    .await;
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
///
/// [`super::teleports`]'s [`knock`](super::teleports::knock) calls it before every
/// one of its five doors, for the reason [`SETTLE`] gives.
pub(super) async fn settle(owner: &mut Session, chat: &mut Session, built: &mut Built) {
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
///
/// [`super::teleports`]'s five doors wait through it as well, and for the reason
/// its own paragraph gives: none of their answers is a [`super::Seek`] variant
/// either, and a second copy of the alternating drive, the notes and the
/// [`Read`] folding is the copy that drifts.
pub(super) async fn wait<F>(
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

/// The map step's predicate: the region having landed the walker where this leg
/// asked, on the circuit that asked.
///
/// The announce is not the answer. [`TeleportStart`] (73) carries no agent id at all
/// -- `Info` is one `U32` of flags (message template 1489-1493) -- and it says only
/// that a teleport began: `TeleportAgentWithinRegion` sends it at 752 and the packet
/// that says the avatar moved is `SendLocalTeleport` at 759, `TeleportLocal` (64),
/// which carries `Info.AgentID` and `Info.Position` (`LLClientView.cs` 2242-2256 at
/// Pin10). A `TeleportFailed` can follow the announce -- the pin's same-region path
/// answers an exception after 752 with "Internal error" (688), and the cross-region
/// path sends 73 at 1015 and can then fail at 1102, 1211 and 1270 -- so a row that
/// took the announce as its answer recorded PASS for a teleport that failed: the
/// first wait ended at the 73, the outbound refusal was read in the second wait as a
/// wrong answer, and the way back's 73 was put over it.
///
/// The answer is therefore a `TeleportLocal` naming the walker, and its place is read
/// and not merely counted. [`AWAY`] and [`super::HERE`] are chosen to be neither of
/// the two places the pin substitutes for itself, but nothing before this read would
/// have *noticed* a substitution, and a row named "teleport on the map" satisfied by
/// `(128, 128, 128)` is not that behaviour. [`LANDING_TOLERANCE`] is how near the
/// place asked for has to be.
///
/// A `TeleportStart` on the asking circuit is traffic and not a wrong answer, and the
/// difference is not a formality: [`super::slice`] keeps the **first** wrong answer,
/// so a note taken from the announce would stand in front of the `TeleportFailed`
/// that follows it and the row would carry the announce's text instead of the
/// region's reason. The wait runs on and reports the refusal.
///
/// A `TeleportFailed` is the region answering and not answering this row, so it is a
/// wrong one carrying the reason the pin's own `SendTeleportFailed` was handed
/// (2285-2295 at Pin10) -- "You are frozen", "Previous teleport process incomplete.
/// Please retry shortly.", "Internal error" -- and not the row's answer, because a row
/// named "teleport on the map" satisfied by a refusal is not that behaviour.
///
/// `on` is the circuit this leg's answer arrives on and `arrived` is the one
/// [`slice`] read it from. The two are the same at every door of this module,
/// because the walker is the avatar being moved and its circuit is the one that
/// carries the landing; they differ at [`super::teleports`]'s offer step, whose
/// second landing is the **observer's**. The offerer sends `StartLure`, the pin's
/// `LureModule.OnStartLure` (144-190 at Pin10) posts a `GridInstantMessage` to the
/// target, and the target answers it with `TeleportLureRequest`, so the
/// `TeleportLocal` that says the teleport happened comes back on the circuit of
/// the avatar the offer was made **to**. A read with [`Where::Owner`] hardcoded
/// would have that leg's wait return nothing at all and the row record silence
/// for a landing the region made.
pub(super) fn teleport_read(
    packet: &IncomingPacket,
    arrived: Where,
    on: Where,
    who: Uuid,
    at: Vec3,
) -> Read {
    if arrived != on {
        return Read::Other;
    }
    if packet.id == TeleportLocal::ID {
        return match packet.decode::<TeleportLocal>() {
            // The pin writes `Info.AgentID` from the client it is sending to
            // (`LLClientView.cs` 2246), so a landing named for anybody else on this
            // circuit is the region reporting a teleport this step did not ask for.
            Ok(local) if local.info.agent_id != who => {
                Read::Wrong("the region landed an avatar this step did not ask for".to_string())
            }
            Ok(local) => {
                // The place is measured and not merely read, and a place that is not
                // finite cannot be measured: every comparison against it is false, so
                // the guard goes in front of the tolerance and not inside it.
                let landed = local.info.position;
                if !landed.is_finite() {
                    return Read::Wrong(NO_LANDING.to_string());
                }
                let off = horizontal_gap(landed, at);
                if off > LANDING_TOLERANCE {
                    Read::Wrong(format!(
                        "the region landed the walker {off:.1} m from the place this step asked for"
                    ))
                } else {
                    Read::Answer
                }
            }
            Err(_) => Read::Wrong(UNDECODABLE.to_string()),
        };
    }
    if packet.id == TeleportFailed::ID {
        return match packet.decode::<TeleportFailed>() {
            Ok(failed) => Read::Wrong(reason_of(&failed)),
            Err(_) => Read::Wrong(UNDECODABLE.to_string()),
        };
    }
    Read::Other
}

/// How far apart two places are along the ground, in metres.
///
/// `Z` is left out on purpose: the pin raises the height it sends to the ground
/// under the place plus half the avatar and a tenth, then clamps it to the
/// simulation's own limits (`EntityTransferModule.cs` 726-737 at Pin10), so the
/// height that comes back is the region's and not the request's.
///
/// [`super::teleports`]'s offer step measures with it too, over the (254) position
/// against the place the offerer stands in. Two calls and one measure rather than a
/// second formula: the reason `Z` is out is a fact about what the region writes and
/// not about which packet it wrote it in, and a step that computed the gap itself
/// would be one that could put `Z` back in.
pub(super) fn horizontal_gap(landed: Vec3, asked: Vec3) -> f32 {
    (landed.x - asked.x).hypot(landed.y - asked.y)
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
pub(in crate::scenario) mod tests {
    use super::*;
    use crate::scenario::{Account, Neighbour};
    use crate::session::Agent;
    use ferroan_protocol::msgs::{
        PacketAck, TeleportLocal, TeleportLocationRequest, TeleportStart, alert_message,
        online_notification, teleport_failed, teleport_local, teleport_start,
    };
    use ferroan_protocol::{MsgId, Writer};

    /// One packet, encoded the way the region encodes one.
    pub(in crate::scenario) fn packet_of<M: Msg>(id: MsgId, message: &M) -> IncomingPacket {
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
    pub(in crate::scenario) fn short_body(id: MsgId, len: usize) -> IncomingPacket {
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

    /// An avatar that is neither viewer of the harness: the id a landing, a
    /// notification or a refusal carries when the region named somebody else.
    pub(in crate::scenario) fn stranger() -> Uuid {
        Uuid::from_u128(0x9999_8888_7777_6666_5555_4444_3333_2222)
    }

    /// The reason a read gave, or a panic naming the read it did not give.
    pub(in crate::scenario) fn wrong_of(read: Read) -> String {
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
        failed_from(stranger(), reason)
    }

    /// A (76) naming `agent` and carrying `reason` as its text.
    pub(in crate::scenario) fn failed_from(agent: Uuid, reason: &[u8]) -> TeleportFailed {
        TeleportFailed {
            info: teleport_failed::Info {
                agent_id: agent,
                reason: reason.to_vec(),
            },
            alert_info: Vec::new(),
            omitted_trailing_blocks: 0,
        }
    }

    /// A (300): `from` is the agent id the sender names and `other` the friend being
    /// dropped, which is the `ExBlock.OtherID` and the only field [`sever_read`] reads.
    /// `SendTerminateFriend` writes both (4167-4174 at Pin10), the sender being the
    /// agent id of the client it sends to and the other the ex-friend the request
    /// named, so the region's own echo is [`terminating`] with the walker as `from`.
    fn terminating(from: Uuid, other: Uuid) -> TerminateFriendship {
        TerminateFriendship {
            agent_data: terminate_friendship::AgentData {
                agent_id: from,
                session_id: Uuid::nil(),
            },
            ex_block: terminate_friendship::ExBlock { other_id: other },
        }
    }

    /// The (297) [`super::friendship`] sends: `AcceptFriendship` with the friend in
    /// `TransactionBlock.TransactionID`, which `HandlerAcceptFriendship` reads as the
    /// `friendID` it hands `OnApproveFriendRequest` (9151-9167 at Pin10).
    fn accepting(friend: Uuid) -> AcceptFriendship {
        AcceptFriendship {
            agent_data: accept_friendship::AgentData {
                agent_id: walker(),
                session_id: Uuid::from_u128(2),
            },
            transaction_block: accept_friendship::TransactionBlock {
                transaction_id: friend,
            },
            folder_data: Vec::new(),
            omitted_trailing_blocks: 0,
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
        // Q970's five, which are steps of the walk and are handled by its own
        // module and not by this ladder. They are named here and not only over in
        // [`super::super::teleports`], because the direction that matters is this one:
        // a second ladder claiming a door this one already answers would leave both
        // lists true and the walk delegating to whichever module `knock` asks first.
        for id in [
            "",
            "walk",
            "teleport-landmark",
            "teleport-home",
            "teleport-offer",
            "find-person",
            "log-out-in",
        ] {
            assert!(!handled(id), "{id} is not a step of this module");
            assert!(
                door_of(id).is_none(),
                "{id} has a door and no place in the list"
            );
        }
        // Q937's four, which landed on main between this branch's commits and its
        // merge, and which `knock` asks **before** this module. The direction that
        // matters is the same one as above and this module is the second of the
        // three: a ladder claiming a door this one already answers would leave both
        // lists true and the walk delegating to whichever module it asks first. The
        // ids are read off that module's own list and not written out here, so a
        // fourth Q937 step is held apart without this test being told about it.
        for id in super::super::q937::HANDLED {
            assert!(!handled(id), "{id} is in two of the three lists");
        }
        for id in HANDLED {
            assert!(
                !super::super::q937::handled(id),
                "{id} is in two of the three lists, and this one is asked second"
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
        // The three that are left of the ones the ladder used to leave: the group
        // doors, which Q971 takes and neither of the two modules knocks on yet. The
        // other five of Q936's eight went to Q970's module, and the list that says so
        // is in [`the_handled_list_and_the_door_ladder_agree`] above.
        for id in ["create-group", "join-group", "leave-group"] {
            assert!(
                !handled(id),
                "{id} is handled and this module does not knock on it"
            );
        }
        assert!(!handled(""));
        assert!(!handled("walk"));
    }

    #[test]
    fn a_teleport_start_answers_nothing_on_any_circuit() {
        // 73 only announces. `TeleportAgentWithinRegion` sends it at 752 and the
        // packet that says the avatar moved is `SendLocalTeleport` at 759, and a
        // `TeleportFailed` can follow the announce (688 on the same-region path), so
        // an answer taken from it is a PASS for a teleport that failed. It is traffic
        // here and not a wrong answer either, because [`super::slice`] keeps the first
        // wrong answer and a note taken from the announce would stand in front of the
        // refusal that follows it.
        let packet = packet_of(TeleportStart::ID, &start());
        assert!(matches!(
            teleport_read(&packet, Where::Owner, Where::Owner, walker(), AWAY),
            Read::Other
        ));
        assert!(matches!(
            teleport_read(&packet, Where::Chat, Where::Owner, walker(), AWAY),
            Read::Other
        ));
    }

    #[test]
    fn a_landing_for_the_walker_at_the_place_asked_for_answers_the_map_step() {
        let packet = packet_of(TeleportLocal::ID, &landing(walker(), AWAY));
        assert!(matches!(
            teleport_read(&packet, Where::Owner, Where::Owner, walker(), AWAY),
            Read::Answer
        ));
        // The pin raises Z to the ground under the place and clamps it to the
        // simulation's limits (726-737), so a landing at another height at the same
        // place is still the place asked for.
        let raised = packet_of(TeleportLocal::ID, &landing(walker(), AWAY + Vec3::Z * 9.0));
        assert!(matches!(
            teleport_read(&raised, Where::Owner, Where::Owner, walker(), AWAY),
            Read::Answer
        ));
    }

    #[test]
    fn a_landing_for_another_avatar_is_a_wrong_answer() {
        // `LLClientView.SendLocalTeleport` writes `Info.AgentID` from the client it is
        // sending to (2246 at Pin10), so a landing named for anybody else on the
        // walker's circuit is the region reporting a teleport this step did not ask
        // for and not a row this step earned.
        let packet = packet_of(TeleportLocal::ID, &landing(stranger(), AWAY));
        assert!(matches!(
            teleport_read(&packet, Where::Owner, Where::Owner, walker(), AWAY),
            Read::Wrong(_)
        ));
        // And on the other circuit it is traffic, as every packet there is.
        assert!(matches!(
            teleport_read(&packet, Where::Chat, Where::Owner, walker(), AWAY),
            Read::Other
        ));
    }

    #[test]
    fn a_landing_at_a_place_the_step_never_asked_for_is_a_wrong_answer() {
        // Both of the pin's substitutions are refused by this read: `(128, 128, 128)`
        // for a position outside the region and `DefaultLandingPoint`'s `(128, 128,
        // 30)` for the `(128, 128, 22.5)` sentinel (709-718 at Pin10). Nothing else
        // in the step would have noticed either one, which is what the review found.
        for substituted in [
            Vec3::new(128.0, 128.0, 128.0),
            Vec3::new(128.0, 128.0, 30.0),
        ] {
            let packet = packet_of(TeleportLocal::ID, &landing(walker(), substituted));
            let read = teleport_read(&packet, Where::Owner, Where::Owner, walker(), AWAY);
            assert!(
                matches!(read, Read::Wrong(_)),
                "the pin's substitution {substituted:?} answered the map step"
            );
            // `Read` carries no `Clone`, so the note is taken once and read twice.
            let note = wrong_of(read);
            assert!(
                note.contains("m from the place"),
                "the pin's substitution {substituted:?} was not refused for the place: {note}"
            );
        }
        // The tolerance is not zero: a place inside it is the place asked for.
        let near = packet_of(
            TeleportLocal::ID,
            &landing(walker(), AWAY + Vec3::new(1.0, 1.0, 0.0)),
        );
        assert!(matches!(
            teleport_read(&near, Where::Owner, Where::Owner, walker(), AWAY),
            Read::Answer
        ));
    }

    #[test]
    fn a_landing_that_is_not_a_place_is_a_wrong_answer() {
        // A non-finite position makes every comparison against it false, including
        // `off > LANDING_TOLERANCE`, so a read that went straight to the comparison
        // would answer a teleport the region never made. Each shape is refused with
        // the same note, and the circuit still reads as it does everywhere else: on
        // the other circuit a packet is traffic whatever it carries.
        for landed in [
            Vec3::new(f32::NAN, 140.0, 24.0),
            Vec3::new(140.0, f32::INFINITY, 24.0),
            Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, 24.0),
        ] {
            let packet = packet_of(TeleportLocal::ID, &landing(walker(), landed));
            let read = teleport_read(&packet, Where::Owner, Where::Owner, walker(), AWAY);
            assert!(
                matches!(read, Read::Wrong(_)),
                "the landing {landed:?} answered the map step"
            );
            // `Read` carries no `Clone`, so the note is taken once and read once.
            assert_eq!(
                wrong_of(read),
                NO_LANDING,
                "the note does not say what was wrong with the landing"
            );
            assert!(matches!(
                teleport_read(&packet, Where::Chat, Where::Owner, walker(), AWAY),
                Read::Other
            ));
        }
        // The height alone is refused too, and the height is the one axis the measure
        // leaves out: a guard inside `horizontal_gap` would not see it, which is why
        // the check is on the place and not on the gap.
        let raised = landing(walker(), AWAY + Vec3::new(0.0, 0.0, f32::NAN));
        let packet = packet_of(TeleportLocal::ID, &raised);
        assert_eq!(
            wrong_of(teleport_read(
                &packet,
                Where::Owner,
                Where::Owner,
                walker(),
                AWAY
            )),
            NO_LANDING
        );
    }

    #[test]
    fn a_teleport_failure_is_a_wrong_answer_carrying_the_reason() {
        let packet = packet_of(TeleportFailed::ID, &failed_with(b"You are frozen\0"));
        assert_eq!(
            wrong_of(teleport_read(
                &packet,
                Where::Owner,
                Where::Owner,
                walker(),
                AWAY
            )),
            "You are frozen"
        );
        assert!(matches!(
            teleport_read(&packet, Where::Chat, Where::Owner, walker(), AWAY),
            Read::Other
        ));
    }

    #[test]
    fn a_refusal_with_no_reason_is_wrong_and_says_so() {
        let packet = packet_of(TeleportFailed::ID, &failed_with(Vec::new().as_slice()));
        assert_eq!(
            wrong_of(teleport_read(
                &packet,
                Where::Owner,
                Where::Owner,
                walker(),
                AWAY
            )),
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
        // Each of these starts with a fixed-width block -- `TeleportFailed` and
        // `TeleportLocal` with a 16-byte agent id, `TerminateFriendship` with two --
        // so a body shorter than that is a short read and will not decode. A MISSING
        // is the one verdict a gaps line excuses and the one this row cannot buy, so
        // a packet that arrived and did not decode is a wrong answer carrying a note,
        // and not silence. The landing read is in this list because the row's answer
        // is one: a truncated 64 must fail the step and not pass it.
        let refused = short_body(TeleportFailed::ID, 3);
        assert_eq!(
            wrong_of(teleport_read(
                &refused,
                Where::Owner,
                Where::Owner,
                walker(),
                AWAY
            )),
            UNDECODABLE
        );
        let landed = short_body(TeleportLocal::ID, 3);
        assert_eq!(
            wrong_of(teleport_read(
                &landed,
                Where::Owner,
                Where::Owner,
                walker(),
                AWAY
            )),
            UNDECODABLE
        );
        let echoed = short_body(TerminateFriendship::ID, 3);
        assert_eq!(
            wrong_of(sever_read(&echoed, Where::Owner, observer())),
            UNDECODABLE
        );
        // The same bodies on the other circuit are traffic and not this row's.
        assert!(matches!(
            teleport_read(&refused, Where::Chat, Where::Owner, walker(), AWAY),
            Read::Other
        ));
        assert!(matches!(
            teleport_read(&landed, Where::Chat, Where::Owner, walker(), AWAY),
            Read::Other
        ));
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
            wrong_of(teleport_read(
                &blank,
                Where::Owner,
                Where::Owner,
                walker(),
                AWAY
            )),
            NO_REASON_GIVEN
        );
        // An empty 64 decodes to a landing at the origin for the nil avatar, so the
        // row's first question -- whose -- refuses it before the second is asked, and
        // the note says the id rather than the place. A landing that carries the
        // walker's own id and no body at all would be refused by the place instead;
        // `a_landing_at_a_place_the_step_never_asked_for_is_a_wrong_answer` holds
        // that half.
        let empty_landing = short_body(TeleportLocal::ID, 0);
        assert_eq!(
            wrong_of(teleport_read(
                &empty_landing,
                Where::Owner,
                Where::Owner,
                walker(),
                AWAY
            )),
            "the region landed an avatar this step did not ask for"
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
        let asked = packet_of(TerminateFriendship::ID, &terminating(observer(), walker()));
        assert!(matches!(
            sever_read(&asked, Where::Chat, observer()),
            Read::Other
        ));
        let echoed = packet_of(TerminateFriendship::ID, &terminating(walker(), observer()));
        assert!(matches!(
            sever_read(&echoed, Where::Owner, observer()),
            Read::Answer
        ));
        // An echo naming a third party is the region reporting a friendship neither
        // of these two viewers made.
        let third = packet_of(TerminateFriendship::ID, &terminating(walker(), Uuid::nil()));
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

    // ---------------------------------------------------------------------
    // Reproduction scaffolding: a loopback region and the smallest harness.
    // ---------------------------------------------------------------------
    //
    // **Q970's module reads this scaffolding too**, which is why the helpers below
    // are `pub(in crate::scenario)` and the module itself is too. [`super::super::
    // teleports`] is a sibling child of [`super`], and its tests knock on the same
    // five doors against the same loopback region rather than against a second copy
    // of it: a region that answers one module and answers the other differently is a
    // region one of the two has not been tested against, and the copy is the one
    // that drifts. What is widened is the harness, the packet builders and the
    // read-out. [`Region`] and [`answer_region`] are not, because the offer routes
    // its 254 to the *target's* peer and [`teleports`]'s loop has to hold two
    // sessions on one socket, so it writes its own.

    /// The agent id [`harness_with_neighbour`] gives its owner account, and the
    /// avatar every landing in this file is read for.
    pub(in crate::scenario) fn walker() -> Uuid {
        Uuid::from_u128(0xA1)
    }

    /// A viewer connected to a loopback region socket, and nothing else: the
    /// circuit is bound, `UseCircuitCode` has gone out, and no handshake has run.
    /// [`map`] sends one packet and reads the answer to it, so the rest of a
    /// login is not what these tests are about.
    pub(in crate::scenario) async fn loopback_session() -> (Session, tokio::net::UdpSocket) {
        let region = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        loopback_session_on(
            region,
            Agent {
                agent_id: walker(),
                session_id: Uuid::from_u128(2),
                circuit_code: 42,
            },
        )
        .await
    }

    /// [`loopback_session`] with the socket chosen by the caller and the agent named
    /// by it, which is the shape [`teleports`]'s offer test needs: the lure's
    /// instant message is sent to the *target's* peer, so two viewers share one
    /// region socket and each is a different agent. `Session::connect` binds a
    /// circuit of its own per call, so two calls on one address are two peers and
    /// not two handles on one.
    pub(in crate::scenario) async fn loopback_session_on(
        region: tokio::net::UdpSocket,
        agent: Agent,
    ) -> (Session, tokio::net::UdpSocket) {
        let session = Session::connect(region.local_addr().unwrap(), agent)
            .await
            .unwrap();
        (session, region)
    }

    /// The smallest [`Harness`] [`map`] can be called with. It reads
    /// `harness.neighbour` and nothing else -- no login, no seed, no ledger -- so
    /// the rest is filled in because [`Harness`] has no `Default`.
    pub(in crate::scenario) fn harness_with_neighbour() -> Harness {
        let account = |first_name: &str, principal: u128| Account {
            first_name: first_name.to_string(),
            last_name: "Resident".to_string(),
            password: "fixture-password".to_string(),
            principal_id: Uuid::from_u128(principal),
        };
        Harness {
            login_uri: String::new(),
            region_id: Uuid::from_u128(0x936),
            owner: account("First", 0xA1),
            chat: account("Chat", 0xB5),
            texture: Vec::new(),
            library_texture: Uuid::from_u128(2),
            http_trace: crate::trace::HttpTrace::new(),
            region_log: std::path::PathBuf::from("region.log"),
            require_logout_reply: false,
            neighbour: Some(Neighbour {
                region_id: Uuid::from_u128(0x937),
                x: 1000,
                y: 1000,
                home_x: 1000,
                home_y: 1000,
                hop_landing_z: 24.0,
            }),
            service_probe: String::new(),
            before_login: std::sync::Arc::new(|_principal| {
                Box::pin(async { Ok::<(), String>(()) })
            }),
            after_login: None,
            metrics: None,
            stored_visual_params: None,
            home_ferroan: false,
            home_console: None,
            login_sessions: std::sync::Arc::new(crate::session_ledger::SessionLedger::new()),
            scripted_witnesses: Vec::new(),
            shirt: None,
        }
    }

    /// What the loopback region answers a `TeleportLocationRequest` with. Every
    /// variant sends the announce first, because that is what 752 does on every one
    /// of them: the review's finding is that the step read the announce as the
    /// answer, so a region that never sends it would not reproduce the bug.
    #[derive(Clone, Copy)]
    enum RegionAnswer {
        /// `TeleportStart` and then `TeleportFailed("Internal error")`, the shape
        /// the pin's same-region path takes when an exception follows
        /// `SendTeleportStart` (`EntityTransferModule.cs` 688 at Pin10).
        FailAfterAnnounce,
        /// Acks every reliable packet, sends the announce, and lands the walker
        /// nowhere: the leg is left without the one packet that can answer it. The
        /// shape the leftover test needs -- the only landing the outbound leg can be
        /// answered by is the one already sitting in the inbox, so a step that reads
        /// one is reading a packet the region never sent for that request.
        Silence,
        /// `TeleportStart` and then `TeleportLocal` at one fixed place, whatever the
        /// request asked for: the pin's own substitution `(128, 128, 128)` (709-713),
        /// which is a landing the step never asked for.
        LandAtFixedPlace(Vec3),
        /// `TeleportStart` and then `TeleportLocal` at the place the request itself
        /// asked for, which is what 752 and 759 send back to back when the teleport
        /// succeeds. Each leg's request carries that leg's own place, so the region
        /// answers the round trip without being told about the two legs.
        LandWhereAsked,
        /// [`RegionAnswer::LandWhereAsked`] for the first request and a landing at
        /// `at` for every request after it.
        ///
        /// The shape the way back needs, and the reason it is a shape of its own:
        /// [`super::map`] sends the return only when the outbound leg was answered,
        /// so a region that answers both legs wrong never reaches the return and one
        /// that answers the first leg right and the second wrong is the only shape
        /// that puts a refusal there. Without it every region test in this file
        /// exercises the outbound leg alone, and a read that took every landing on
        /// the way back for the answer would leave them all green.
        ///
        /// Which leg a request is can only be learned by counting, because the region
        /// reads the door and the place out of the packet and holds nothing of the
        /// step's own.
        LandFirstWhereAskedThenAt(Vec3),
    }

    /// How long a test drives the walker's circuit before the step runs, to put a
    /// leftover landing on it. Bounded, and the bound is the assertion: a run in
    /// which the leftover never arrived would otherwise pass by missing it.
    const PRELOAD: Duration = Duration::from_secs(5);

    /// The slack [`region_budget`] leaves over the step's own waits: room for the
    /// region to see the requests the step sent before the step's last wait ran
    /// out, and not a budget of its own.
    const REGION_SLACK: Duration = Duration::from_secs(1);

    /// How long a loopback region keeps answering: the step's own waits, the
    /// preload that puts a leftover on the circuit, and [`REGION_SLACK`].
    ///
    /// A wall clock of its own is what this replaces. A fixed 120 s had no relation
    /// to any step's budget -- the most a step can spend is the drain's half
    /// second, the outbound wait's fifteen and the return's five -- so the region
    /// outlived the step it was answering by minutes and went on reading and acking
    /// a socket no test drove any more. [`Region`] aborts the task when the test's
    /// assertions are done; this bound is the backstop for a region whose handle was
    /// lost, and the reason a step's own waits are named here is that a region
    /// inside its budget is a region the step can still be answered by.
    ///
    /// A function and not a `const`, because adding two `Duration`s is not const.
    fn region_budget() -> Duration {
        SETTLE + first_hour::STEP_WAIT + RETURN_WAIT + PRELOAD + REGION_SLACK
    }

    /// What the loopback region saw: one entry per request it answered that was not
    /// traffic, carrying the packet's message number and the id that packet named,
    /// [`Uuid::nil`] for one that names none.
    ///
    /// The id is the half a count cannot witness, and it is the half the two
    /// friendship doors turn on. A step that named the walker instead of the standing
    /// observer, that sent the other friendship door's packet, or that sent nothing at
    /// all, all leave every test in this file green but a recorder that reads
    /// differently: the count of the first is one and of the last is none, and neither
    /// says *whose* friend was asked for. One region task writes these and one test
    /// reads them, and neither holds the lock across an `await`.
    ///
    /// Q970's module reads the same recorder, so the field stays private and the
    /// three methods below are the whole of it: a second module writing entries of
    /// its own shape through a private field would be a second recorder wearing one
    /// name, and the "id the packet names" is the landmark asset, the picker query and
    /// the offer's destination in that module and a friend id here.
    #[derive(Default)]
    pub(in crate::scenario) struct Saw {
        answered: std::sync::Mutex<Vec<(MsgId, Uuid)>>,
    }

    impl Saw {
        /// Record one packet the region put on the wire: its message number and the id
        /// it named, [`Uuid::nil`] for one that names none. Every request the loopback
        /// region answers is recorded here, and so is the one packet it **sends** that
        /// a test asks about -- the offer's (254) -- because a claim of the form "the
        /// region sent it" cannot be made from an empty recorder: the entries absent
        /// from it look the same whether the region sent one or never had an arm to.
        pub(in crate::scenario) fn record(&self, id: MsgId, named: Uuid) {
            self.answered
                .lock()
                .expect("the recorder is held by one region task and never across a wait")
                .push((id, named));
        }

        /// Everything recorded so far, oldest first.
        pub(in crate::scenario) fn entries(&self) -> Vec<(MsgId, Uuid)> {
            self.answered
                .lock()
                .expect("the recorder is held by one region task and never across a wait")
                .clone()
        }

        /// How many packets the region put on the wire, which for a region that only
        /// answers requests is the requests it answered that were not traffic.
        pub(in crate::scenario) fn count(&self) -> usize {
            self.entries().len()
        }

        /// The ids the requests of message number `want` named, in order.
        pub(in crate::scenario) fn named_of(&self, want: MsgId) -> Vec<Uuid> {
            self.entries()
                .into_iter()
                .filter(|(id, _)| *id == want)
                .map(|(_, named)| named)
                .collect()
        }
    }

    /// What the loopback region answers the two friendship doors with.
    #[derive(Clone, Copy)]
    enum FriendAnswer {
        /// The packet the row is owed, naming the friend the request itself named: the
        /// (322) `AddFriendship` sends on the circuit that approved (757 at Pin10,
        /// `LLClientView.SendAgentOnline` 3446-3462) and the (300)
        /// `SendTerminateFriend` echoes to the circuit that asked (812 at Pin10,
        /// `LLClientView.cs` 4167-4174). Reading the id out of the request and not
        /// taking it from a constant is what makes the region answer the pin: it
        /// answers with the friend it was handed, so a request that named another
        /// avatar is answered about that avatar and the row fails.
        AsThePinSendsIt,
        /// The same two packets naming a stranger instead, so a row cannot be bought
        /// by a region that answers anything of the right shape. A (322) about
        /// somebody else is a wrong answer and a (300) about somebody else is not an
        /// answer at all, which is the difference [`super::friendship_read`] and
        /// [`super::sever_read`] draw and the one these two tests witness.
        NamingAStranger,
    }

    /// Which door the loopback region answers, and what it answers it with.
    #[derive(Clone, Copy)]
    enum DoorAnswer {
        /// The map door, whose four shapes are [`RegionAnswer`].
        Teleport(RegionAnswer),
        /// The two friendship doors, answering for whoever their request names.
        Friendship(FriendAnswer),
    }

    /// A landing the region puts on the walker's circuit before the step runs, and
    /// the flag that says it went out.
    struct Leftover {
        /// The packet itself: a `TeleportLocal` naming the walker at the place the
        /// map step's outbound leg asks for, which is an answer to that leg and not
        /// traffic.
        packet: TeleportLocal,
        /// Set once the region has sent it, so a test can require that the leftover
        /// really was on the circuit and not merely expected to be.
        sent: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    /// A loopback region this test owns: the task answering it, and the socket it
    /// answers from, held by both.
    ///
    /// The handle is kept and not dropped at the `spawn`. A detached region runs to
    /// the end of its own budget whatever the test does, and a test that has
    /// finished its assertions has stopped driving the circuit that region is
    /// reading. The socket is shared and not moved, so aborting the task leaves the
    /// port bound: a request sent afterwards is then one a region still running
    /// would read and a stopped one cannot, and the difference measured is a region
    /// that stopped reading and not a port that went away.
    struct Region {
        task: tokio::task::JoinHandle<()>,
        socket: std::sync::Arc<tokio::net::UdpSocket>,
    }

    impl Region {
        /// Start a region for the map door's `answer`, keeping its handle and the
        /// socket it reads.
        async fn start(
            socket: tokio::net::UdpSocket,
            answer: RegionAnswer,
            saw: std::sync::Arc<Saw>,
            leftover: Option<Leftover>,
        ) -> Self {
            let socket = std::sync::Arc::new(socket);
            let task = tokio::spawn(answer_region(
                std::sync::Arc::clone(&socket),
                DoorAnswer::Teleport(answer),
                saw,
                region_budget(),
                leftover,
            ));
            Self { task, socket }
        }

        /// Start a region for the two friendship doors, answering `answer` and
        /// recording what every request it answered named.
        async fn start_friendships(
            socket: tokio::net::UdpSocket,
            answer: FriendAnswer,
            saw: std::sync::Arc<Saw>,
        ) -> Self {
            let socket = std::sync::Arc::new(socket);
            let task = tokio::spawn(answer_region(
                std::sync::Arc::clone(&socket),
                DoorAnswer::Friendship(answer),
                saw,
                region_budget(),
                None,
            ));
            Self { task, socket }
        }

        /// Stop the region and require that it answers nothing afterwards.
        ///
        /// This is the witness for the kept handle: a region left detached and
        /// inside its own budget keeps reading the circuit the test stopped driving,
        /// and `request` is one it would count. The request is the door under test's
        /// own and not another's, because a region that answers only one door leaves a
        /// request of another door uncounted however long it runs, and the witness
        /// would then be about a packet shape this region never answers.
        async fn stopped<M: Msg>(&self, owner: &mut Session, saw: &Saw, request: &M) {
            self.task.abort();
            assert!(
                self.socket.local_addr().is_ok(),
                "the region's port went away, so the request below proves nothing"
            );
            let before = saw.count();
            let _ = owner.send(request, true).await;
            let _ = owner.drive(Duration::from_millis(400)).await;
            assert_eq!(
                saw.count(),
                before,
                "the region answered a request sent after the step was over"
            );
        }
    }

    impl Drop for Region {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    /// The region handle the map step teleports to: the harness's own home tiles,
    /// read the way [`super::map`] reads them and not as a second constant.
    fn home_handle() -> u64 {
        let harness = harness_with_neighbour();
        let neighbour = harness
            .neighbour
            .as_ref()
            .expect("the test harness names a home region");
        region_handle(neighbour.home_x, neighbour.home_y)
    }

    /// Drive `owner` until the leftover landing is on its circuit.
    ///
    /// The step reads the inbox before it sends anything, so the leftover has to be
    /// there when the step starts: a drain that runs after the packet arrives is the
    /// drain under test, and one that runs before it proves nothing. The region puts
    /// the leftover out with the first packet it reads and the ack for that packet
    /// after it, so once the circuit has seen a datagram one more slice is enough
    /// for the leftover to be in the inbox -- loopback does not reorder -- and
    /// [`PRELOAD`] bounds the wait and the assertion together.
    async fn preload(owner: &mut Session, sent: &std::sync::atomic::AtomicBool) {
        let deadline = Instant::now() + PRELOAD;
        while Instant::now() < deadline && owner.received() == 0 {
            drive_or_panic(owner).await;
        }
        drive_or_panic(owner).await;
        assert!(
            sent.load(std::sync::atomic::Ordering::SeqCst),
            "the region never put the leftover landing on the walker's circuit"
        );
    }

    /// One drive slice, and a circuit that broke is the test's own fault.
    pub(in crate::scenario) async fn drive_or_panic(owner: &mut Session) {
        if let Err(error) = owner.drive(SLICE).await {
            panic!("the walker's circuit broke while the leftover was put on it: {error}");
        }
    }

    /// One packet out of the region to one peer, numbered by `seq` and reliable or
    /// not as the caller says.
    ///
    /// A loopback region writes packets itself rather than going through a session,
    /// so this is the region's own encoder call and not a second way of building one:
    /// `build_packet` is the same function the region crate calls, and the `unwrap` is
    /// on the encoder of a message this crate built and not on anything read from
    /// outside.
    pub(in crate::scenario) async fn send_packet<M: Msg>(
        region: &tokio::net::UdpSocket,
        peer: std::net::SocketAddr,
        seq: &mut u32,
        message: &M,
        reliable: bool,
    ) {
        let mut bytes = Vec::new();
        ferroan_protocol::build_packet(message, *seq, reliable, false, &[], &mut bytes).unwrap();
        *seq = seq.wrapping_add(1);
        region.send_to(&bytes, peer).await.unwrap();
    }

    /// Answer every request of the door `answer` names until [`region_budget`] runs
    /// out, recording each one in `saw`, and put `leftover` on the circuit with the
    /// first packet it reads.
    ///
    /// The region acks what it receives reliably, because a circuit that is never
    /// acked resends and the walk would then read the same answer twice. A packet of
    /// no door of this region is traffic: it is acked when it asks to be and recorded
    /// nowhere, because a count of everything read would say nothing about what the
    /// walk asked for.
    async fn answer_region(
        region: std::sync::Arc<tokio::net::UdpSocket>,
        answer: DoorAnswer,
        saw: std::sync::Arc<Saw>,
        budget: Duration,
        leftover: Option<Leftover>,
    ) {
        let mut buf = [0u8; 4096];
        let mut seq = 1u32;
        // How many teleport requests this region has answered, and the only thing
        // that tells the two legs of a round trip apart: the region reads the door
        // and the place out of the packet and holds nothing of the step's own.
        let mut teleports = 0usize;
        let deadline = Instant::now() + budget;
        while Instant::now() < deadline {
            let Ok(Ok((len, from))) =
                tokio::time::timeout(Duration::from_millis(200), region.recv_from(&mut buf)).await
            else {
                continue;
            };
            let Ok(packet) = ferroan_protocol::parse_packet(&buf[..len]) else {
                continue;
            };
            // Before the ack for the packet that woke the region, so a circuit that
            // has seen an ack has seen the leftover too and [`preload`] needs no
            // order of its own to reason about. Unreliable, because a leftover is
            // traffic the region did not answer for and a circuit resends what it
            // considers owed.
            if let Some(leftover) = &leftover
                && !leftover.sent.load(std::sync::atomic::Ordering::SeqCst)
            {
                leftover
                    .sent
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                send_packet(&region, from, &mut seq, &leftover.packet, false).await;
            }
            if packet.reliable() {
                let mut ack = PacketAck::default();
                ack.packets
                    .push(ferroan_protocol::msgs::packet_ack::Packets {
                        id: packet.sequence,
                    });
                send_packet(&region, from, &mut seq, &ack, false).await;
            }
            match answer {
                DoorAnswer::Teleport(shape) => {
                    if packet.id != TeleportLocationRequest::ID {
                        continue;
                    }
                    // A teleport request names a place and a region handle and no
                    // friend, so what is recorded of it is its message number.
                    saw.record(packet.id, Uuid::nil());
                    teleports += 1;
                    send_packet(&region, from, &mut seq, &start(), true).await;
                    match shape {
                        RegionAnswer::FailAfterAnnounce => {
                            send_packet(
                                &region,
                                from,
                                &mut seq,
                                &failed_from(walker(), b"Internal error\0"),
                                true,
                            )
                            .await;
                        }
                        RegionAnswer::LandAtFixedPlace(at) => {
                            send_packet(&region, from, &mut seq, &landing(walker(), at), true)
                                .await;
                        }
                        // The announce above is all this region sends: 73 carries no agent
                        // id and says only that a teleport began, so the leg is left without
                        // the one packet that could answer it.
                        RegionAnswer::Silence => {}
                        RegionAnswer::LandWhereAsked => {
                            // The place is read out of the request and not taken from a
                            // constant, so the region answers each leg with that leg's own
                            // place the way 759 does. A request this crate cannot read is one
                            // it does not answer, which is the region's own behaviour and not
                            // a shortcut through the step under test.
                            let Ok(request) = packet.decode::<TeleportLocationRequest>() else {
                                continue;
                            };
                            send_packet(
                                &region,
                                from,
                                &mut seq,
                                &landing(walker(), request.info.position),
                                true,
                            )
                            .await;
                        }
                        RegionAnswer::LandFirstWhereAskedThenAt(at) => {
                            // The first request where it asked and every request after it
                            // at `at`, so a step's second leg is answered at a place the
                            // second leg never asked for. The place is still read out of
                            // the request for the first leg, for the reason above: a
                            // constant here would answer the round trip whether or not the
                            // step asked for one.
                            let Ok(request) = packet.decode::<TeleportLocationRequest>() else {
                                continue;
                            };
                            let place = if teleports == 1 {
                                request.info.position
                            } else {
                                at
                            };
                            send_packet(&region, from, &mut seq, &landing(walker(), place), true)
                                .await;
                        }
                    }
                }
                DoorAnswer::Friendship(shape) => {
                    // Each of the two requests names the friend it is about, and the name
                    // is read out of the request and not taken from a constant: it is what
                    // the region answers about and what the test requires, so a step that
                    // named another avatar is answered about that one and recorded as
                    // having named it. A request this crate cannot decode is one it does
                    // not answer, which is the region's own behaviour and not a shortcut
                    // through the step under test.
                    if packet.id == AcceptFriendship::ID {
                        let Ok(request) = packet.decode::<AcceptFriendship>() else {
                            continue;
                        };
                        let named = request.transaction_block.transaction_id;
                        saw.record(packet.id, named);
                        // 757 sends `SendAgentOnline` with the friend it stored, to the
                        // client that approved and to no other.
                        let friend = match shape {
                            FriendAnswer::AsThePinSendsIt => named,
                            FriendAnswer::NamingAStranger => stranger(),
                        };
                        send_packet(&region, from, &mut seq, &notifying(&[friend]), true).await;
                    } else if packet.id == TerminateFriendship::ID {
                        let Ok(request) = packet.decode::<TerminateFriendship>() else {
                            continue;
                        };
                        let named = request.ex_block.other_id;
                        saw.record(packet.id, named);
                        // 812 echoes `SendTerminateFriend` to the circuit that asked,
                        // whatever the delete did, with the region's own agent id as the
                        // sender (4167-4174 at Pin10).
                        let friend = match shape {
                            FriendAnswer::AsThePinSendsIt => named,
                            FriendAnswer::NamingAStranger => stranger(),
                        };
                        send_packet(
                            &region,
                            from,
                            &mut seq,
                            &terminating(walker(), friend),
                            true,
                        )
                        .await;
                    }
                }
            }
        }
    }

    /// A (759) putting `agent` at `at`. The location id and the flags are the ones a
    /// region of this shape sends and nothing in the walk reads them, so they are a
    /// constant here and not a field of every call.
    pub(in crate::scenario) fn landing(agent: Uuid, at: Vec3) -> TeleportLocal {
        TeleportLocal {
            info: teleport_local::Info {
                agent_id: agent,
                location_id: 2,
                position: at,
                look_at: Vec3::X,
                teleport_flags: 16,
            },
        }
    }

    #[tokio::test]
    async fn a_region_that_starts_and_then_fails_does_not_answer_the_map_step() {
        let (mut owner, owner_region) = loopback_session().await;
        let (mut chat, _chat_region) = loopback_session().await;
        let saw = std::sync::Arc::new(Saw::default());
        let region = Region::start(
            owner_region,
            RegionAnswer::FailAfterAnnounce,
            saw.clone(),
            None,
        )
        .await;
        let mut built = Built::default();
        let heard = match map(&harness_with_neighbour(), &mut owner, &mut chat, &mut built).await {
            Knock::Heard(heard) => heard,
            // `Knock` carries no `Debug`. The arms that are not `Heard` are the two
            // this test must not take: `Unready` is the step that never sent and
            // `Refused` is the circuit that would not.
            _ => panic!("the map step ran no wait"),
        };
        let (verdict, note) = super::super::resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the map step recorded {verdict:?} ({note}) against a region that answered \
             its request with a teleport failure"
        );
        assert!(
            note.contains("Internal error"),
            "the note does not carry the region's own reason: {note}"
        );
        // The walker never left, so the way back is not asked for: a second
        // request would teleport an avatar that is where it stood.
        assert_eq!(
            saw.count(),
            1,
            "the walk asked for a round trip the region had already refused"
        );
        let request = world::teleport_to(owner.agent(), home_handle(), AWAY);
        region.stopped(&mut owner, &saw, &request).await;
    }

    #[tokio::test]
    async fn a_region_that_lands_the_walker_where_each_leg_asked_answers_the_map_step() {
        // The same round trip with the region doing what 752 and 759 say it does, so
        // the test above is not satisfied by a step that fails every teleport. Each
        // leg is answered at its own place because the region reads the place out of
        // the request, and the walk asks for two.
        let (mut owner, owner_region) = loopback_session().await;
        let (mut chat, _chat_region) = loopback_session().await;
        let saw = std::sync::Arc::new(Saw::default());
        let region = Region::start(
            owner_region,
            RegionAnswer::LandWhereAsked,
            saw.clone(),
            None,
        )
        .await;
        let mut built = Built::default();
        let heard = match map(&harness_with_neighbour(), &mut owner, &mut chat, &mut built).await {
            Knock::Heard(heard) => heard,
            _ => panic!("the map step ran no wait"),
        };
        let (verdict, note) = super::super::resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Pass),
            "the map step recorded {verdict:?} ({note}) against a region that landed the \
             walker where each leg asked"
        );
        assert_eq!(saw.count(), 2, "the round trip was not two requests");
        let request = world::teleport_to(owner.agent(), home_handle(), AWAY);
        region.stopped(&mut owner, &saw, &request).await;
    }

    #[tokio::test]
    async fn a_region_that_lands_the_walker_at_a_substituted_place_does_not_answer_the_map_step() {
        // The review's second half of FIX 1: the step never looked at where the
        // avatar landed, and the pin substitutes `(128, 128, 128)` for a position
        // outside the region (709-713). A landing there is a teleport the step never
        // asked for, so it fails the row rather than passing it.
        let (mut owner, owner_region) = loopback_session().await;
        let (mut chat, _chat_region) = loopback_session().await;
        let saw = std::sync::Arc::new(Saw::default());
        let region = Region::start(
            owner_region,
            RegionAnswer::LandAtFixedPlace(Vec3::new(128.0, 128.0, 128.0)),
            saw.clone(),
            None,
        )
        .await;
        let mut built = Built::default();
        let heard = match map(&harness_with_neighbour(), &mut owner, &mut chat, &mut built).await {
            Knock::Heard(heard) => heard,
            _ => panic!("the map step ran no wait"),
        };
        let (verdict, note) = super::super::resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the map step recorded {verdict:?} ({note}) against a region that landed the \
             walker at a place this step never asked for"
        );
        assert!(
            note.contains("m from the place"),
            "the note does not say the landing was elsewhere: {note}"
        );
        let request = world::teleport_to(owner.agent(), home_handle(), AWAY);
        region.stopped(&mut owner, &saw, &request).await;
    }

    #[tokio::test]
    async fn a_region_that_lands_the_way_back_where_it_was_not_asked_does_not_answer_the_map_step()
    {
        // The return leg's refusal, which no other region shape here reaches.
        // [`super::map`] sends the way back only when the outbound leg was answered,
        // and every other shape is either answered or refused on the outbound leg, so
        // a read that took every landing on the way back for the answer left this
        // file green. This one answers the first leg where it asked and the second at
        // [`AWAY`] -- the place the walk had just left, seventeen metres from the
        // place the way back asked for -- which is the landing [`LANDING_TOLERANCE`]
        // exists to refuse.
        //
        // The count is asserted as well as the verdict, because what separates this
        // test from the two above is that the round trip *happened*: those never asked
        // for a way back at all, so a step that stopped after its outbound leg would
        // satisfy a count of one and a count of two is the witness that the second
        // landing is the one being refused.
        let (mut owner, owner_region) = loopback_session().await;
        let (mut chat, _chat_region) = loopback_session().await;
        let saw = std::sync::Arc::new(Saw::default());
        let region = Region::start(
            owner_region,
            RegionAnswer::LandFirstWhereAskedThenAt(AWAY),
            saw.clone(),
            None,
        )
        .await;
        let mut built = Built::default();
        let heard = match map(&harness_with_neighbour(), &mut owner, &mut chat, &mut built).await {
            Knock::Heard(heard) => heard,
            _ => panic!("the map step ran no wait"),
        };
        let (verdict, note) = super::super::resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the map step recorded {verdict:?} ({note}) against a region that landed the \
             way back at a place the way back never asked for"
        );
        assert!(
            note.contains("m from the place"),
            "the note does not say the landing was elsewhere: {note}"
        );
        assert_eq!(
            saw.count(),
            2,
            "the walk did not make the round trip whose second landing was wrong"
        );
        let request = world::teleport_to(owner.agent(), home_handle(), AWAY);
        region.stopped(&mut owner, &saw, &request).await;
    }

    #[tokio::test]
    async fn a_leftover_landing_does_not_answer_a_map_step_the_region_never_answered() {
        // `SETTLE`'s whole reason, witnessed. Every other region test here starts
        // with an empty inbox, so deleting the drain left them all green; this one
        // holds a 64 naming the walker at [`AWAY`] -- the place the outbound leg asks
        // for, so it is an answer to that leg and not traffic -- on the circuit before
        // the step runs, against a region that announces and lands nowhere.
        //
        // Without the drain the leftover answers the outbound leg, the walk then asks
        // for a way back from a teleport the region never made, and the row is a FAIL
        // blaming the region for silence on a request it never got: two requests
        // counted where the step sent one. The step is entered through [`knock`] and
        // not through [`map`], because the drain is the former's and the latter has
        // none.
        let (mut owner, owner_region) = loopback_session().await;
        let (mut chat, _chat_region) = loopback_session().await;
        let saw = std::sync::Arc::new(Saw::default());
        let sent = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let region = Region::start(
            owner_region,
            RegionAnswer::Silence,
            saw.clone(),
            Some(Leftover {
                packet: landing(walker(), AWAY),
                sent: sent.clone(),
            }),
        )
        .await;
        preload(&mut owner, &sent).await;
        let step = crate::first_hour::Step::find("teleport-map")
            .expect("the walk names a teleport-map step");
        let mut built = Built::default();
        let heard = match knock(
            &harness_with_neighbour(),
            &mut owner,
            &mut chat,
            step,
            &mut built,
        )
        .await
        {
            Knock::Heard(heard) => heard,
            _ => panic!("the map step ran no wait"),
        };
        let (verdict, note) = super::super::resolve(&heard);
        assert!(
            !matches!(verdict, first_hour::Verdict::Pass),
            "the map step recorded a PASS off a landing the region never sent: {note}"
        );
        assert_eq!(
            saw.count(),
            1,
            "the walk asked for a way back from a teleport the region never made"
        );
        let request = world::teleport_to(owner.agent(), home_handle(), AWAY);
        region.stopped(&mut owner, &saw, &request).await;
    }

    // ---------------------------------------------------------------------
    // The two friendship doors, driven through `knock` over the same region.
    // ---------------------------------------------------------------------

    #[tokio::test]
    async fn a_region_that_answers_the_accept_as_the_pin_does_answers_the_friendship_step() {
        // The accept door driven through [`knock`] and not through its predicate
        // alone. [`super::friendship_read`] is held by a test that hands it a packet,
        // and nothing else in this file held the *request*: a step that named the
        // walker instead of the standing observer, that sent the severance door's
        // packet in its place, or that sent nothing at all, left every other test
        // here green while the row claimed a PASS for a request nobody sent. The
        // region answers the (322) 757 writes with the friend the request named, so
        // the verdict and the recorder say together whose friend was asked for.
        let harness = harness_with_neighbour();
        // The standing observer, read out of the harness [`knock`] reads it from and
        // not invented here: a test with an id of its own would agree with the step
        // about nothing and pass whatever the step named.
        let observer = harness.chat.principal_id;
        let (mut owner, owner_region) = loopback_session().await;
        let (mut chat, _chat_region) = loopback_session().await;
        let saw = std::sync::Arc::new(Saw::default());
        let region =
            Region::start_friendships(owner_region, FriendAnswer::AsThePinSendsIt, saw.clone())
                .await;
        let step = crate::first_hour::Step::find("make-friendship")
            .expect("the walk names a make-friendship step");
        let mut built = Built::default();
        let heard = match knock(&harness, &mut owner, &mut chat, step, &mut built).await {
            Knock::Heard(heard) => heard,
            // `Knock` carries no `Debug`. `Unready` is the step that never sent and
            // `Refused` is the circuit that would not, and neither is this test's.
            _ => panic!("the friendship step ran no wait"),
        };
        let (verdict, note) = super::super::resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Pass),
            "the friendship step recorded {verdict:?} ({note}) against a region that \
             answered the accept the way 757 does"
        );
        assert_eq!(
            saw.named_of(AcceptFriendship::ID),
            vec![observer],
            "the walk did not ask the region to accept the standing observer, which is \
             the friend the row's request has to name"
        );
        let request = accepting(observer);
        region.stopped(&mut owner, &saw, &request).await;
    }

    #[tokio::test]
    async fn a_region_that_reports_a_stranger_online_does_not_answer_the_friendship_step() {
        // The other half of the same door, and what makes the test above falsifiable:
        // the region answers a (322) of the right shape and the wrong friend, so a row
        // that took the packet number, or a read that took any notification, would
        // record a PASS here. The step and its request are the first test's, and the
        // region is the one that answers about somebody else.
        let harness = harness_with_neighbour();
        // The standing observer, read out of the harness [`knock`] reads it from and
        // not invented here: a test with an id of its own would agree with the step
        // about nothing and pass whatever the step named.
        let observer = harness.chat.principal_id;
        let (mut owner, owner_region) = loopback_session().await;
        let (mut chat, _chat_region) = loopback_session().await;
        let saw = std::sync::Arc::new(Saw::default());
        let region =
            Region::start_friendships(owner_region, FriendAnswer::NamingAStranger, saw.clone())
                .await;
        let step = crate::first_hour::Step::find("make-friendship")
            .expect("the walk names a make-friendship step");
        let mut built = Built::default();
        let heard = match knock(&harness, &mut owner, &mut chat, step, &mut built).await {
            Knock::Heard(heard) => heard,
            _ => panic!("the friendship step ran no wait"),
        };
        let (verdict, note) = super::super::resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the friendship step recorded {verdict:?} ({note}) against a region that \
             reported an avatar online this step did not accept"
        );
        assert_eq!(
            saw.named_of(AcceptFriendship::ID),
            vec![observer],
            "the walk did not ask the region to accept the standing observer"
        );
        let request = accepting(observer);
        region.stopped(&mut owner, &saw, &request).await;
    }

    #[tokio::test]
    async fn a_region_that_echoes_the_termination_the_step_asked_for_answers_the_severance_step() {
        // The severance door, for the reason the accept door is: its request is the
        // one thing no test in this file held before, and 812's echo is the row's
        // answer. The region echoes whatever the delete did, so what witnesses the
        // round trip is the id the echo names and the id the request named.
        let harness = harness_with_neighbour();
        // The standing observer, read out of the harness [`knock`] reads it from and
        // not invented here: a test with an id of its own would agree with the step
        // about nothing and pass whatever the step named.
        let observer = harness.chat.principal_id;
        let (mut owner, owner_region) = loopback_session().await;
        let (mut chat, _chat_region) = loopback_session().await;
        let saw = std::sync::Arc::new(Saw::default());
        let region =
            Region::start_friendships(owner_region, FriendAnswer::AsThePinSendsIt, saw.clone())
                .await;
        let step = crate::first_hour::Step::find("end-friendship")
            .expect("the walk names an end-friendship step");
        let mut built = Built::default();
        let heard = match knock(&harness, &mut owner, &mut chat, step, &mut built).await {
            Knock::Heard(heard) => heard,
            _ => panic!("the severance step ran no wait"),
        };
        let (verdict, note) = super::super::resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Pass),
            "the severance step recorded {verdict:?} ({note}) against a region that \
             echoed the termination the way 812 does"
        );
        assert_eq!(
            saw.named_of(TerminateFriendship::ID),
            vec![observer],
            "the walk did not ask the region to end the friendship with the standing \
             observer, which is the friend the row's request has to name"
        );
        let request = terminating(walker(), observer);
        region.stopped(&mut owner, &saw, &request).await;
    }

    #[tokio::test]
    async fn a_region_that_echoes_a_strangers_termination_does_not_answer_the_severance_step() {
        // The severance door's falsifiable half. The region answers a (300) of the
        // right shape and the wrong friend, and [`super::sever_read`] refuses it as
        // traffic rather than as a wrong answer -- the echo names a friendship neither
        // of these two viewers made -- so the row is a MISSING and not a PASS. That
        // the verdict is the one a gaps line would excuse is the point of asserting it
        // here: an echo about a third party buys this row nothing, and a read that
        // took the packet number instead of the id would record a PASS.
        let harness = harness_with_neighbour();
        // The standing observer, read out of the harness [`knock`] reads it from and
        // not invented here: a test with an id of its own would agree with the step
        // about nothing and pass whatever the step named.
        let observer = harness.chat.principal_id;
        let (mut owner, owner_region) = loopback_session().await;
        let (mut chat, _chat_region) = loopback_session().await;
        let saw = std::sync::Arc::new(Saw::default());
        let region =
            Region::start_friendships(owner_region, FriendAnswer::NamingAStranger, saw.clone())
                .await;
        let step = crate::first_hour::Step::find("end-friendship")
            .expect("the walk names an end-friendship step");
        let mut built = Built::default();
        let heard = match knock(&harness, &mut owner, &mut chat, step, &mut built).await {
            Knock::Heard(heard) => heard,
            _ => panic!("the severance step ran no wait"),
        };
        let (verdict, note) = super::super::resolve(&heard);
        assert!(
            !matches!(verdict, first_hour::Verdict::Pass),
            "the severance step recorded a PASS off an echo naming a stranger: \
             {verdict:?} ({note})"
        );
        assert_eq!(
            saw.named_of(TerminateFriendship::ID),
            vec![observer],
            "the walk did not ask the region to end the friendship with the standing \
             observer"
        );
        let request = terminating(walker(), observer);
        region.stopped(&mut owner, &saw, &request).await;
    }
}
