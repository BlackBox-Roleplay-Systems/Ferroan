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

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use ferroan_protocol::msgs::{
    AvatarPropertiesReply, AvatarPropertiesRequest, ChatFromSimulator, ForceObjectSelect,
    ImprovedInstantMessage as InstantMessagePacket, ImprovedTerseObjectUpdate, ObjectDuplicate,
    ObjectLink, ObjectUpdate, avatar_properties_request, improved_instant_message,
    object_duplicate, object_link,
};
use ferroan_protocol::{IncomingPacket, Msg, MsgId, field_str, message_info};
use glam::{Quat, Vec3};
use uuid::Uuid;

use super::{
    Harness, Session, edit_transform::near, first_hour_inventory, first_hour_objects, world,
};
use crate::first_hour::{self, Observed, Step, Verdict};
use crate::session::Agent;

/// Q937's four steps, which this walk knocks on before [`answers`] is consulted:
/// two uploads answered through a CAPS exchange rather than a circuit packet, and
/// two whose reader is the step's own. A child module, so it reaches [`SLICE`],
/// [`note_known`] and [`name_of`] without any of them becoming public, and it
/// reaches `scenario.rs`'s POST helpers and [`textures_folder`] the same way.
#[path = "first_hour_q937.rs"]
mod q937;

/// Q936: the people-and-travel steps of this walk whose doors the pin's own
/// dispatch answers. A child of this module so that it reaches the machinery
/// below without any of it becoming public, and [`knock`] delegates to it before
/// the [`answers`] gate below and carries nothing else.
#[path = "first_hour_people_travel.rs"]
mod people_travel;

/// Q970: the five first-hour steps whose doors [`people_travel`] left for a module
/// of their own -- the landmark, the home, the offer, the people search and the
/// relogin.
///
/// A child and not three more arms in [`people_travel`], for the reason the first is
/// a child at all: it reaches the machinery below without any of it becoming public,
/// and [`knock`] delegates to the three of them before the [`answers`] gate. Three of
/// Q970's five doors spend [`people_travel`]'s travel machinery -- the bounded drain,
/// the landing check and the slice -- and a third copy of a landing check is the one
/// piece of it that would come out subtly different, so [`people_travel`]'s shared
/// items are `pub(super)` and both children read them. [`knock`] asks
/// [`q937::handled`], then [`people_travel::handled`] and then [`teleports::handled`],
/// and the three lists are disjoint, which a test in each file holds.
///
/// Kept out of the files above by the manager's note of 1 January, because Q937 edits
/// the same three and `fixtures/first-hour/` at the same time and a step list with two
/// owners is a conflict waiting for a merge. The note was paid for and the merge is
/// the bill: Q937 landed between this branch's last commit and its checks, and the
/// six conflicts are the price -- two lists under `fixtures/first-hour/`, three blocks
/// in `tools/bot/src/first_hour.rs`, and this file's delegation, its `no_builder`
/// arms and its guard's test. What the rule bought is that no step of either item
/// sits in the other's module and no arm of either was rewritten: this file's share
/// is the five list entries, the `teleports::handled` clause and the guard's test,
/// and nothing Q937 wrote had to move.
#[path = "first_hour_teleports.rs"]
mod teleports;

/// One drive slice inside a step's wait. Short enough that a step whose answer
/// arrives at once is recorded at once, long enough that the walk does not spin.
const SLICE: Duration = Duration::from_millis(50);

/// How often a fetch-witness step posts its `FetchInventoryDescendents2`.
///
/// Ten times a slice, because the two waits are not the same wait. A circuit is
/// driven every [`SLICE`] so the packets that arrive while the walk waits for an
/// inventory service do not pile up in a receive buffer and are noted into
/// [`Built`] like every other read of a circuit; an inventory folder changes
/// more slowly than that, and posting a capability request every 50 ms would put
/// three hundred of them on the wire in one [`first_hour::STEP_WAIT`] to learn
/// nothing new. [`super::attach`] polls the same folder at the same 500 ms for
/// the same reason.
const FETCH_POLL: Duration = Duration::from_millis(500);

/// Where the two viewers stand. The same spot the `build` scenario uses, so the
/// ground under it is the one the harness already knows about.
const HERE: Vec3 = Vec3::new(128.0, 128.0, 24.0);

/// The parcel `select-land` selects on: the sim-wide default, local id 1.
///
/// A number and not a lookup, because the walk has no CAPS land read to make and
/// the region it walks is the one both harnesses seed. The default parcel goes to
/// the estate owner (`LandManagementModule.cs` 321 at Pin10 `7dbaf74dd6`), both
/// grid regions are seeded with `ESTATE_OWNER` (`xtask/src/grid.rs`), and
/// [docs/LIVE.md](../../../../docs/LIVE.md) records the stored land tables of this
/// row's own live run holding that uuid as **parcel 1's** `OwnerUUID` and not group
/// owned -- so the walking account owns the parcel, the place [`HERE`] is in is on
/// it, and [`LandChannel.LAND_SELECT_OBJECTS_OWNER`] is the request type that
/// admits the prims it owns (`LandChannel.cs` 49, read at `LandObject.cs` 1756).
///
/// An unknown local id is not an error the walk can see: the pin's dispatch indexes
/// `m_landList[local_id]` with no lookup (1707) and throws before any selection is
/// sent, so a wrong number here records [`Verdict::Missing`] and not a refusal.
const PARCEL: i32 = 1;

/// `LandChannel.LAND_SELECT_OBJECTS_OWNER` (`LandChannel.cs` 49 at Pin10
/// `7dbaf74dd6`).
///
/// The request type that filters on the parcel's own owner rather than on a group
/// or on somebody else's prims, and the one the walking account is admitted by:
/// `obj.OwnerID.Equals(LandData.OwnerID)` at `LandObject.cs` 1756 is true for every
/// prim this walk rezzes, because the account that rezzes them owns the parcel they
/// land on. Two and not the group's four or a stranger's eight, both of which the
/// walk has no group and no stranger to ask about.
const SELECT_OWNER: u32 = 2;

/// How far apart the two viewers stand, and how far the walking one goes.
const APART: f32 = 4.0;
const WALKED: f32 = 6.0;

/// How close a reported position has to be for an update to count as the answer
/// to the step that rezzed the prim. `rez_prim` proves 0.05 for a box rezzed at a
/// known place; this is wider to survive the region settling it, and still far
/// under the two metres that separate this walk's two boxes.
const PLACE_TOLERANCE: f32 = 0.5;

/// How far along the walk's axis the walker's reported position has to move for
/// the region's report to witness the walk.
///
/// The number is measured off this row's own two captures, not reasoned about.
/// Both runs send the same three-control burst, and `LLClientView`
/// `CheckAgentMovementUpdateSignificance` (8782-8798 at Pin10 `7dbaf74dd6`) lets
/// only one of a burst through -- it needs more than 20 ms since the last
/// movement update -- so what the region did with that one control is the whole
/// of the available movement. The reference side reported the walker at 128.0 on
/// arrival (record 17) and at 128.62671 (record 128), 365 ms after the controls;
/// Ferroan's reported 128.0 (record 10) and 128.89355 (record 916), 311 ms after
/// them. What the same two runs report for a viewer that did **not** move is the
/// other bound: the standing observer's x went from 128.0 to 127.99671, three
/// millimetres of settling.
///
/// A quarter of a metre sits 2.5 times under the smaller of the two real walks
/// and 75 times over the jitter, so it separates "the region moved the walker"
/// from "the region reported the walker where it already stood" with room on
/// either side. The harness's own walk scenario asks a whole metre of a reported
/// position (`tools/bot/src/scenario.rs` 969-1013, `advanced`), and it can: it
/// repeats the control for eight seconds until the metre arrives. This walk sends
/// one burst and then waits, so it asks for what one burst is measured to give.
const MOVED: f32 = 0.25;

/// How long both circuits are driven before the walker's first control, to let
/// the region report where it stands.
///
/// A viewer's own claim is not a position the walk can measure against.
/// `ScenePresence.HandleAgentUpdate` (2757-2960 at Pin10 `7dbaf74dd6`) moves an
/// avatar only by the control flags it is given, and
/// `AgentUpdateArgs.ClientAgentPosition` -- the one field that would carry a
/// claimed position -- is declared at 75-76 of `AgentUpdateArgs.cs` and assigned
/// nowhere in the tree, so `UseClientAgentPosition` is never true and the claim
/// is read for its camera axes only.
const LEAD: Duration = Duration::from_millis(500);

/// How long both circuits are driven between `select-land`'s two packets.
///
/// A turn, and not a wait for an answer. The two packets go out on one circuit in
/// order and the region handles them in that order, so the recount is not the
/// reason for this: `EventManager.TriggerParcelPrimCountUpdate` (1447-1461 at Pin10
/// `7dbaf74dd6`) invokes its handlers directly and `EventManagerOnParcelPrimCountUpdate`
/// (1195-1211) resets `primsOverMe` and re-adds every entity of the region
/// synchronously, all inside the one packet's handling. What the turn is for is
/// letting the region *read* the first packet before the second arrives, and the
/// 250 ms is a few of the region's frames -- `FrameTime` is 0.0909 s at the shipped
/// 180 -- which is ample for one datagram and short enough that the step's own
/// [`first_hour::STEP_WAIT`] is still mostly its wait.
///
/// It drives and notes rather than reads: the `ParcelObjectOwners` answer the
/// recount ends with is not in [`answers`] for this step, and a packet this file
/// does not name for a step is traffic, so reading it here could only misfile it.
const LAND_TURN: Duration = Duration::from_millis(250);

/// The option that gives the walk a fixed seed, for a replay and for a test.
///
/// An environment variable and not a field or a command-line flag.
/// [`super::Harness`] is built as one whole struct literal on the xtask side,
/// which this item does not reach, so a new field would not compile there; and
/// this crate's own binary implements `login` and no scenario, so there is no
/// command line to take a flag on. The environment is the channel a run already
/// has -- `FERROAN_REF` is read the same way -- and a replay is a seed pasted back
/// into it: the walk then draws the same places in the same order and the two
/// recordings can be compared step for step.
const SEED_OPTION: &str = "FERROAN_BOT_FIRST_HOUR_SEED";

/// The small free area a place is drawn in.
///
/// Centred on the ground the two viewers stand on and on the place the build step
/// used to ask for, so a drawn place stays inside the ground the harness has
/// already prepared, and eight metres half-width so that the three draws of a run
/// never crowd each other in a region this walk cannot have filled.
///
/// Written as components rather than as `HERE + Vec3::Y * 2.0` because glam's
/// operators are not `const` and this one has to be.
const DRAW_CENTRE: Vec3 = Vec3::new(HERE.x, HERE.y + 2.0, HERE.z);
const DRAW_HALF: f32 = 8.0;

/// How many candidate places one draw tries before it says it could not draw one.
///
/// A loop is bounded because every loop here is, and it is generous because a
/// candidate is refused only for sitting within [`CLEAR`] of a place the walk
/// already knows about: the refusals are discs of one and a half metres in a
/// two-hundred-and-fifty-six square metre area, so sixty-four tries ends in a
/// failure only in a region crowded far past what this walk can have reported.
const DRAW_ATTEMPTS: u32 = 64;

/// How far a drawn place stands from every prim place the region has reported and
/// from every place drawn before it in this run: three [`PLACE_TOLERANCE`]s, held
/// squared so the comparison needs no square root.
///
/// Three tolerances and not one, because the answer is looked for within
/// [`PLACE_TOLERANCE`] and the region settles a rezzed prim by up to that much
/// too: at one tolerance an older prim could sit inside the very window the answer
/// is searched for in, which is the match the review replayed.
const CLEAR: f32 = 3.0 * PLACE_TOLERANCE;
const CLEAR_SQUARED: f32 = CLEAR * CLEAR;

/// How many bits of the stream one axis of a candidate takes.
///
/// Twenty-four, because that is exactly what an `f32`'s mantissa holds, so the
/// division in [`span`] is exact and each axis is uniform across the area's width.
const SPREAD_BITS: u32 = 24;

/// The three constants of the splitmix64 stream in [`next`].
const SPLITMIX_STEP: u64 = 0x9E37_79B9_7F4A_7C15;
const SPLITMIX_MIX1: u64 = 0xBF58_476D_1CE4_E5B9;
const SPLITMIX_MIX2: u64 = 0x94D0_49BB_1331_11EB;

/// Where the five object steps get the place to ask for, and the seed those
/// places come from.
///
/// Four of the five draw one at the moment its request is sent, and the drawn
/// place is the whole of what its answer has to match: a step asks for a prim at
/// `at` and nothing else answers it. That is what replaces the fixed places and
/// the accounts in front of them. A fixed place recognises an answer by its
/// coordinate, so an older packet about a prim that happens to sit at that
/// coordinate still passes -- the same hole three reviews found behind three
/// accounts, and the reason this step's answer is a drawn place and nothing else.
///
/// The seed is a value handed to the walk and not read inside it, for the two
/// reasons the item gives: a run takes a fresh one and writes it into its report,
/// and an option gives a fixed one for a replay and for a test, which then knows
/// where the answer has to come back.
struct Draws {
    /// The splitmix64 state, advanced by every candidate tried.
    state: u64,
    /// The seed this run started from, printed in its report so that a replay can
    /// be fed back through [`SEED_OPTION`].
    seed: u64,
    /// Every place drawn so far in this run, so that no two of them land within
    /// [`CLEAR`] of each other.
    drawn: Vec<Vec3>,
}

impl Draws {
    /// A walk's own draws: the seed [`SEED_OPTION`] gives, or a fresh one from the
    /// operating system when no option is set.
    ///
    /// Read before either viewer logs in, so a bad option is the run's error and
    /// not a walk that has to log two viewers out again.
    fn fresh() -> Result<Self, String> {
        match std::env::var(SEED_OPTION) {
            Err(std::env::VarError::NotPresent) => Ok(Self::new(fresh_seed())),
            Err(std::env::VarError::NotUnicode(_)) => Err(format!(
                "{SEED_OPTION} is not valid Unicode, so it is not a seed"
            )),
            Ok(text) => Self::from_option(&text),
        }
    }

    /// The seed the option gives, parsed with the structured error this crate owes
    /// anything that comes from outside.
    fn from_option(text: &str) -> Result<Self, String> {
        let seed = text
            .trim()
            .parse::<u64>()
            .map_err(|error| format!("{SEED_OPTION}={text:?} is not a seed: {error}"))?;
        Ok(Self::new(seed))
    }

    /// Draws from `seed`, which is also the state the first candidate comes from.
    fn new(seed: u64) -> Self {
        Self {
            state: seed,
            seed,
            drawn: Vec::new(),
        }
    }

    /// The seed this run draws from, for the report.
    fn seed(&self) -> u64 {
        self.seed
    }

    /// One place for an object step to ask for.
    ///
    /// `reported` is every prim place the region has reported so far, keyed by the
    /// prim that carries it, and a candidate is refused for sitting within
    /// [`CLEAR`] of one or of any place drawn before. `None` is [`DRAW_ATTEMPTS`]
    /// refusals, which is the walk's own fault and not the region's: the step then
    /// records a [`Knock::Unready`] FAIL and sends nothing, because a request with
    /// no place to ask for is a request whose answer could not be told from any
    /// other prim's.
    ///
    /// The keys are read for their values and not for themselves: what refuses a
    /// candidate is where a prim is, and which prim it is says nothing about the
    /// place. The map is what [`Built::places`] holds, and it is keyed so that a
    /// prim the region reports twice carries the place of its later report and not
    /// of its first -- see [`fill_known`].
    fn draw(&mut self, reported: &BTreeMap<Uuid, Vec3>) -> Option<Vec3> {
        for _ in 0..DRAW_ATTEMPTS {
            let at = self.candidate();
            let clear = reported
                .values()
                .chain(self.drawn.iter())
                .all(|place| (place - at).length_squared() > CLEAR_SQUARED);
            if clear {
                self.drawn.push(at);
                return Some(at);
            }
        }
        None
    }

    /// One candidate: the two axes of the ground each spread across the area, at
    /// the height the viewers already stand on.
    fn candidate(&mut self) -> Vec3 {
        Vec3::new(
            DRAW_CENTRE.x + span(&mut self.state),
            DRAW_CENTRE.y + span(&mut self.state),
            DRAW_CENTRE.z,
        )
    }
}

/// One axis of a candidate: a value in `-DRAW_HALF..DRAW_HALF`, from the stream's
/// next value.
fn span(state: &mut u64) -> f32 {
    // Both of these are at most [`SPREAD_BITS`] bits wide, so each cast is exact
    // and hides no rounding: the division that follows is the only one in the
    // stream and it is by a number an `f32` holds without loss.
    let bits = (next(state) >> (u64::BITS - SPREAD_BITS)) as f32;
    let width = ((1u64 << SPREAD_BITS) - 1) as f32;
    (bits / width * 2.0 - 1.0) * DRAW_HALF
}

/// The next value of a splitmix64 stream.
///
/// Written out rather than pulled in: this crate has no random-number dependency,
/// three draws a run is not worth adding one for, and a stream this short can be
/// read in one place. It spreads and it does not hide -- the seed is printed in
/// the run's own report -- and its whole job is to put the three draws of a run
/// somewhere different every time.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(SPLITMIX_STEP);
    let mut mixed = *state;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(SPLITMIX_MIX1);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(SPLITMIX_MIX2);
    mixed ^ (mixed >> 31)
}

/// A fresh seed, from the operating system's own randomness.
///
/// Eight bytes of a v4 UUID -- the one source of randomness this crate already
/// depends on -- read in a fixed order rather than truncated, so no half of it is
/// dropped by a cast a reader would have to check.
fn fresh_seed() -> u64 {
    let id = Uuid::new_v4();
    let mut half = [0u8; 8];
    half.copy_from_slice(&id.as_bytes()[..8]);
    u64::from_be_bytes(half)
}

/// The text the chat step says. A name and a number, so a reader of the
/// recording can tell this run's chat from any other without a fixture.
const CHAT_TEXT: &str = "first hour 922";

/// The text the instant message carries, and the dialog byte that makes it a
/// message between two avatars rather than an object or a group notice.
const IM_TEXT: &str = "first hour 922 im";
const IM_FROM_AVATAR: u8 = 0;

/// Who a refusal of an instant message comes from.
///
/// `InstantMessageModule.OnInstantMessage` (181-186 at Pin10 `7dbaf74dd6`) builds
/// the failed delivery's `BusyAutoResponse` with the literal `"System"` as its
/// `fromAgentName`, and `LLClientView.SendInstantMessage` (1167-1200) writes it into
/// the packet. The sentence it carries is not compared, and [`refusal_read`] says
/// why.
const REFUSAL_FROM: &str = "System";

/// What the four inventory steps name the things they make, in the same
/// "first hour \<Qid\> \<what\>" shape [`CHAT_TEXT`] and [`IM_TEXT`] use.
///
/// Names and not ids, for the four fetch-witness steps whose subject is a folder
/// or a name: `create-folder`'s witness is a folder *called* this under the root,
/// and `rename-item`'s is an item *called* this in it. The two item steps that
/// are answered on the circuit are named for the record they leave, and
/// `copy-item`'s is named because the move and the delete steps act on the copy
/// and a reader of a recording has to be able to tell which item that was.
const FOLDER_NAME: &str = "first hour 967 folder";
const NOTE_NAME: &str = "first hour 967 notecard";
const SCRIPT_NAME: &str = "first hour 967 script";
const RENAMED_NAME: &str = "first hour 967 renamed";
const COPY_NAME: &str = "first hour 967 copy";

/// The `CallbackID` each of the three circuit-answered creates names.
///
/// Three numbers, all non-zero and all different from each other, and that is the
/// whole of the requirement. Non-zero because a take's answer to the same message
/// carries zero -- `CopyBundleToInventory` calls
/// `SendInventoryItemCreateUpdate(item, 0)` at `InventoryAccessModule.cs` 635 --
/// and a create step that named zero would read a late take as its own answer.
/// Different
/// from each other because the walk asks all three in one run and
/// [`first_hour_inventory::create_read`] tells one create's answer from another's
/// by this number alone: a block carrying a different one is traffic, and the
/// step whose wait it belongs to has already ended.
const NOTE_CALLBACK: u32 = 901;
const SCRIPT_CALLBACK: u32 = 902;
const COPY_CALLBACK: u32 = 903;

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
/// What answers `select-land`, and the only thing that does.
///
/// `LandObject.SendForceObjectSelect` (1743-1782 at Pin10 `7dbaf74dd6`) ends with
/// `remote_client.SendForceClientSelectObjects(resultLocalIDs)`, and
/// `LLClientView.SendForceClientSelectObjects` (6920-6962) writes a
/// `ForceObjectSelect` -- Low 205, unencoded, a header and up to 251 local ids a
/// packet -- to the client that asked. Nothing else sends the message, so the
/// circuit that asked is the whole answer.
///
/// **An empty selection sends nothing at all**, which is the fact this step's
/// shape rests on: the pin's `while (ObjectIDs.Count > 0)` (6928) never runs for an
/// empty list, so a region whose `primsOverMe` is stale is indistinguishable on the
/// wire from one that refused, and both record [`Verdict::Missing`] rather than a
/// wrong answer. [`first_hour_inventory`]'s two create lists and this one are the
/// three the walk reads off a circuit; the four fetch steps name nothing because
/// the pin sends them nothing to name.
static SELECT_ANSWERS: [MsgId; 1] = [ForceObjectSelect::ID];

/// The circuit an answer may arrive on.
///
/// [`Where::Either`] is a message the region broadcasts to every agent in the
/// region, so either viewer's circuit carries it and both are worth polling. The
/// single-circuit variants are a message only one of the two viewers can be the
/// answer to, and polling both circuits for one is how a sender-only chat echo, a
/// bounced instant message or another avatar's profile came to satisfy a row: the
/// region addresses those to one client, and the two circuits are the only thing
/// that says which client got it. `ChatFromSimulator` carries no recipient field at
/// all -- `LLClientView.SendChatMessage` (1108-1122 at Pin10 `7dbaf74dd6`) writes
/// a source, an owner, a type and the text, and nothing else. [`Where::Delivery`]
/// is the exception that proves the rule: one exchange, two circuits, and each
/// circuit's packet read by a different predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Where {
    /// Either circuit.
    Either,
    /// The walking viewer's own circuit, the one that asked.
    Owner,
    /// The standing observer's circuit, the one that did not ask.
    Chat,
    /// Both circuits, each carrying a different fact about one exchange.
    ///
    /// An instant message is the one step whose answer is not on a single circuit.
    /// `InstantMessageModule.OnInstantMessage` (141-190 at Pin10 `7dbaf74dd6`)
    /// relays a delivery to the recipient and, when the relay fails and the
    /// recipient's client is not null, calls `client.SendInstantMessage` on the
    /// *sender's* client with a `BusyAutoResponse` (181-186). Allowing only the
    /// recipient -- which is what [`Where::Chat`] did -- therefore could not see a
    /// refusal at all, and a region that answered a delivery with a refusal recorded
    /// MISSING, the one verdict `gaps.txt` excuses. Both circuits are polled and
    /// each is read by its own predicate: [`message_read`] on the recipient's and
    /// [`refusal_read`] on the sender's, and only the first can return
    /// [`Read::Answer`], so a successful delivery is still required.
    Delivery,
}

impl Where {
    /// Whether this step's rule allows a packet that arrived on `circuit`.
    ///
    /// `circuit` is always one of the two the walk actually drives, so
    /// [`Where::Delivery`] is a rule and never an arrival.
    fn permits(self, circuit: Where) -> bool {
        match self {
            Where::Either | Where::Delivery => true,
            Where::Owner | Where::Chat => self == circuit,
        }
    }
}

/// The circuit each knocked step's answer may arrive on. A step outside
/// [`answers`] is never asked, and the walk's own [`Where`] for it is unused.
fn circuit_of(id: &str) -> Where {
    // The inventory family's circuit-answered half, which is the list
    // [`first_hour_inventory::knocked`] holds and no arm below.
    //
    // `InventoryAccessModule.CreateNewInventoryItem` writes a create's answer to
    // the client that asked -- `SendInventoryItemCreateUpdate` at
    // `Scene.Inventory.cs` 1775-1777, the same call a copy reaches through 1625 --
    // and `SceneObjectPartInventory.SendTaskInventory` reaches
    // `LLClientView.SendTaskInventory` (2971-2989) on the part's own client.
    // Neither message is broadcast, so polling the observer's circuit for one is how
    // another agent's create came to satisfy a row.
    //
    // Read from the predicate and not spelled out here so that the family's two
    // halves are one list in one place: [`first_hour_inventory::fetched`] names the
    // four whose witness is a fetch, this names the four whose answer is a packet,
    // and a step moved from one half to the other cannot be left answering on the
    // wrong circuit.
    if first_hour_inventory::knocked(id) {
        return Where::Owner;
    }
    match id {
        // The region relays a chat to a viewer other than the one that sent it,
        // and only that viewer's circuit is the answer.
        "chat" => Where::Chat,
        // A delivery reaches the recipient and a refusal of it reaches the sender,
        // so both circuits are polled and each carries a different fact. See
        // [`Where::Delivery`].
        "instant-message" => Where::Delivery,
        // `LLClientView.SendAvatarProperties` (3380-3397 at Pin10) writes the
        // reply on the circuit that asked for it.
        "look-at-profile" => Where::Owner,
        // `InventoryAccessModule.CopyBundleToInventory` (633-636 at Pin10
        // `7dbaf74dd6`) writes a take's answer to the taker's own client, and
        // nothing else sends the message. The step's own wait drives this circuit
        // alone rather than reaching [`wait_for_answer`], so the arm is a record
        // of where the answer is and not an instruction to [`slice`]; it is here so
        // that a step converted to [`Knock::Sent`] later reads the right circuit.
        "take-object" => Where::Owner,
        // The four steps of [`first_hour_inventory::knocked`] have no arm: they are
        // answered above, on the circuit that asked, and an arm here would be a
        // second list to keep in step with the first.
        // `LandObject.SendForceObjectSelect` (1743-1782) ends with
        // `remote_client.SendForceClientSelectObjects`, and `remote_client` is the
        // one that asked. Nothing else sends the message.
        "select-land" => Where::Owner,
        _ => Where::Either,
    }
}

/// What one step's wait has to find in a packet that carries one of the message
/// numbers [`answers`] lists for it.
///
/// The message number alone was the whole question before, and that let three
/// kinds of traffic through. Any avatar update qualified for the walk, including
/// the standing observer's and including one that reports the walker where it
/// already stood; any prim update qualified for the build, the link and the copy,
/// including the box the link step rezzes and the box the build rezzed; and a
/// chat, an instant message or a profile reply qualified with an empty body or
/// about another avatar. Each variant below is the question the pin's own dispatch
/// says an answer has to answer, and [`read_of`] is the only thing that asks it.
#[derive(Clone, Copy)]
enum Seek {
    /// An object update carrying an avatar block for `who` whose reported
    /// position has moved at least [`MOVED`] along the walk's axis from
    /// `before`, or a terse update for the local id that block carried.
    Walked { who: Uuid, before: Vec3 },
    /// A prim block at `at` the walk has not seen before. The build's answer, and
    /// the copy's answer at the place [`Draws::draw`] drew when the request went
    /// out: `SceneGraph.cs` 2199-2200 at Pin10 `7dbaf74dd6` creates the new group at
    /// `source + offset`, and [`duplicate_of`] sends that offset as the one leading
    /// from the prim the build rezzed to `at`. Nothing else answers a step whose
    /// [`Seek`] carries a place, which is what the fixed coordinates this replaced
    /// could not say.
    NewPrim { at: Vec3 },
    /// A block for `child` whose `ParentID` is `root`, and not zero.
    ///
    /// The reply `Scene.LinkObjects` itself sends is an entity property update
    /// under `ObjectPropertyUpdateHeader` or `ObjectFamilyUpdateHeader`, which
    /// this crate does not decode; the object update that carries the new parent
    /// is the group broadcast that follows it, and `ParentID` is the only field on
    /// the wire that says a child has been given one. Both of this row's own
    /// captures carry it: the reference side reports the child with parent
    /// 439519862 from record 362 and Ferroan's with parent 140849664 from record
    /// 1292, where the same child's block at records 350 and 1288 carries zero.
    Linked { root: u32, child: u32 },
    /// A chat from `who` saying `text`, as a say.
    Chat { who: Uuid, text: &'static str },
    /// An instant message from `who` to `to`, dialog [`IM_FROM_AVATAR`], saying
    /// `text`. `LLClientView.SendInstantMessage` (1167-1200 at Pin10) writes the
    /// sender into `AgentData.AgentID` and the recipient and dialog into the
    /// message block, so all three are on the wire to check.
    Message {
        who: Uuid,
        to: Uuid,
        text: &'static str,
    },
    /// A profile reply for `avatar`, asked by `who`. `SendAvatarProperties`
    /// (3380-3397 at Pin10) writes the requester into `AgentData.AgentID` and the
    /// asked-about avatar into `AgentData.AvatarID`.
    Profile { who: Uuid, avatar: Uuid },
    /// A `ForceObjectSelect` naming `local`, the prim the select step asked for.
    ///
    /// The one seek in this enum that asks for a *member* of a list rather than a
    /// property of one packet, and the reason is the pin's: a selection is sent as
    /// up to 251 local ids per packet with `ResetList` on the first
    /// (`SendForceClientSelectObjects` 6920-6962), so a region may answer one
    /// select with several packets and the walk has to find its own prim among
    /// them rather than accept the first. A packet that names another prim is
    /// [`Read::Other`] and the wait carries on, which is the safe half of that:
    /// the parcel holds every prim the walker owns and not only the one this step
    /// rezzed, so "some other prim was forced" is not "this step was answered
    /// wrongly", and reading it as a wrong answer would put a FAIL on a region
    /// that did select. What is left is the silence: a selection that never names
    /// `local` runs the wait out and records [`Verdict::Missing`], the verdict a
    /// gaps line excuses, because an empty `primsOverMe` sends nothing at all and
    /// that silence is the whole of what a stale selection list looks like.
    Selected { local: u32 },
    /// A `ReplyTaskInventory` for `task`, the prim `open-object-contents` asked
    /// about by its **full** id.
    ///
    /// The one asymmetry in this family and the reason the request and the reply
    /// cannot be matched on one field: `RequestTaskInventory` (289) names a prim by
    /// its local id and `HandleRequestTaskInventory` (`LLClientView.cs`
    /// 10592-10596) raises that local id alone, while `SendTaskInventory` is called
    /// with `m_part.UUID` at every one of the four roads through
    /// `SceneObjectPartInventory.RequestInventoryFile` (1532, 1539, 1575, 1674) and
    /// writes it into the reply's `TaskID`. [`Rezzed`] holds both ids for this
    /// reason.
    ///
    /// The predicate is [`first_hour_inventory::task_read`] and not one of this
    /// file's own readers, because it reads a fact -- a task id -- that has to be
    /// compared against the prim this step asked about and no [`Read`] carries a
    /// payload. A reply for another task is a [`Read::Wrong`] here and for the
    /// opposite reason a create's callback is a [`Read::Other`] there: the walk runs
    /// one task request at a time, so a reply naming another prim is this question
    /// answered with somebody else's contents.
    TaskInventory { task: Uuid },
}

/// What an arriving packet is to one step's wait.
enum Read {
    /// The packet is the step's answer.
    Answer,
    /// The packet carries one of the step's message numbers and is about the
    /// step, and its fields are not the ones the step asked for. A row this sees
    /// is a [`Verdict::Fail`] and not a [`Verdict::Missing`]: the region answered,
    /// and answering wrongly is a defect and not a door nobody opened.
    Wrong(String),
    /// The packet is traffic that happened to be in flight. Kept out of the
    /// verdict, which is the whole point of [`Seek`], and the wait carries on.
    Other,
}

/// What one step's wait heard. Every field is `None` until the wait finds its
/// reason to stop, and [`resolve`] reads them in this order.
#[derive(Default)]
struct Heard {
    /// The name of the message that answered the step.
    answer: Option<String>,
    /// The first reply that carried one of the step's message numbers and was not
    /// its answer. A later answer wins over it, so a region that sends a stray
    /// packet before the real one still records PASS.
    wrong: Option<String>,
    /// The circuit's own failure. A receive failure is not server silence, and
    /// recording it as silence let a broken circuit earn a MISSING that a gaps
    /// line could excuse.
    error: Option<String>,
}

/// What one step did to the circuits.
enum Knock {
    /// The viewer's packet went out; [`wait_for_answer`] looks for what answers
    /// it, and [`Seek`] says what an answer has to look like.
    Sent(Seek),
    /// The viewer's packet went out and the step's own wait already ran: the
    /// `Heard` says what came back, and no second wait runs behind it.
    ///
    /// This is what the object steps use. A build's answer *is* the update that
    /// names the prim, so a wait after it would be waiting a second time for an
    /// answer in hand; and when the first wait runs out there is no local id to
    /// look for, so a second, generic wait would be waiting for a packet that is
    /// not this step's answer at all -- which is how a build could record PASS
    /// with no local id for the steps behind it.
    Heard(Heard),
    /// This walk does not do the step: it has no builder for the door, or the
    /// door's answer is not bounded yet. Nothing went out, on either server.
    Untried(&'static str),
    /// The viewer's packet went out and the step's witness is an inventory fetch
    /// rather than a packet on a circuit, so [`fetch_witness`] ran the wait
    /// inside [`knock`] and the `Heard` says what the fetch showed.
    ///
    /// A fourth variant and not a [`Knock::Heard`], for one reason and only one:
    /// [`resolve`] opens with "the region answered {name}", and the name it would
    /// be given here is a folder listing and not a message. The four steps this
    /// carries are the four the pin sends nothing on the circuit for -- the
    /// citations are in [`first_hour_inventory`]'s module documentation -- so for
    /// them the fetch *is* the answer, and a note that said "the region answered"
    /// beside a packet name would be describing an exchange that never happened.
    /// [`resolve_fetch`] keeps the other three-quarters of [`resolve`] and changes
    /// the one sentence.
    Fetched(Heard),
    /// This walk does do the step, but it had nothing to work with when it came to
    /// it -- an earlier step left no local id to link, copy or take, [`Draws`]
    /// found no free place to ask for, the copy was already in the root the move's
    /// own witness reads, or [`standing_box`] found no box for a door to ask about
    /// -- so the packet never went out.
    ///
    /// This is a [`Verdict::Fail`] and not a [`Verdict::Missing`], and the
    /// difference is the one the two verdicts exist to keep apart: MISSING is the
    /// walk did the step and the server did not answer it, which needs a packet to
    /// have gone out. Here none did, so there is no answer to be missing and the
    /// fault is the walk's own. Recording it as MISSING would put it in the gaps
    /// list's language, append "no gaps line names it" to the note, and make the
    /// compare say the step is at fault *with the reference region*, blaming the
    /// pin for a build id this bot never got, a place it never drew or a box it
    /// never rezzed. `Fail` prints its own note, so the reader is told which step
    /// or which draw failed instead.
    Unready(&'static str),
    /// The circuit would not carry the packet.
    Refused(String),
}

/// What [`built_local`] found: the prim the region gave the one this step rezzed,
/// and what the wait that looked for it heard.
struct Rez {
    /// The prim the region answered with, `None` when no prim came back.
    rezzed: Option<Rezzed>,
    /// What the wait heard besides the prim.
    heard: Heard,
}

/// The state the object steps share: the prim the build step rezzed, every prim
/// full id and place the circuits have carried since the walk began, and what the
/// region has reported about the walker.
///
/// The set is what makes a build's answer identifiable. The region allocates the
/// local id and the full id alike, and the inbox still holds whatever arrived
/// after the previous step's wait returned, so an update for an object that was
/// already in the region is the one thing that must not be read as a new one.
/// [`built_in`] and [`new_prim_read`] refuse anything in it.
///
/// It serves that one message -- "a new prim at another place" -- and nothing else.
/// The places beside it are what keeps the four drawing steps' answers apart from
/// each other and from the ground: [`Draws::draw`] refuses a candidate within
/// [`CLEAR`] of one, so a step asks for somewhere no prim the walk has noted sits.
///
/// It holds **prim** ids only, because that is all either reader consults it for
/// and an avatar block is matched on [`Walker::who`] instead. Keeping it to one
/// pcode is also what makes its bound honest: [`super::edit_transform::KNOWN_PRIMS`] is
/// charged against distinct prims, and a set that also held every avatar the
/// region reported would spend that bound on objects no object step can answer
/// with. Nothing in this file adds to it except through [`fill_known`], which is
/// [`super::edit_transform::note_objects`] and no other code, so the bound and the
/// refusal are the same code the `edit-transform` scenarios use and a bare
/// `BTreeSet::insert` here cannot put the set a step past it.
#[derive(Default)]
struct Built {
    /// The prim the build step rezzed, which the link and copy steps act on.
    first: Option<Rezzed>,
    /// The inventory item the take step numbered, which the rez step asks for by.
    ///
    /// The item's id is on no packet but the region's own answer to the take, so
    /// this is the only way the two steps are joined: [`first_hour_objects::take_read`]
    /// reads it off the `UpdateCreateInventoryItem` and [`taken_item`] hands it
    /// here. It stays `None` for the rest of a run whose take went unanswered, and
    /// [`knock`] then records the rez as [`Knock::Unready`] and not as a
    /// [`Verdict::Missing`]: no packet went out for it, and MISSING is the region's
    /// silence and not the walk's own empty hand.
    taken: Option<Uuid>,
    /// The folder the folder step made, which the four item steps write into.
    ///
    /// The walk chose this id and not the region, so it is known the moment the
    /// packet goes out and the four fields below are not. `CreateInventoryFolder`
    /// (273) sends nothing back on the circuit -- `HandleCreateInventoryFolder`
    /// (`Scene.PacketHandlers.cs` 639-650) stores the folder the packet named and
    /// raises no event -- so a region that drew its own id would leave the chain
    /// with no way to learn it, and this is the one link in it that does not have
    /// to wait for an answer.
    folder: Option<Uuid>,
    /// The notecard the notecard step made, which the rename step renames.
    notecard: Option<Uuid>,
    /// The script the script step made, which the copy step copies.
    script: Option<Uuid>,
    /// The copy the copy step made, which the move step moves and the delete step
    /// deletes.
    ///
    /// The one item of the inventory chain two steps act on, and the reason the chain
    /// ends here rather than at the notecard: a move and a delete each need an item
    /// whose removal or relocation the fetch witness can see, and the copy is the item
    /// no later step of that chain reads again. [`Built::landmark`] is a second item
    /// two steps act on and not a third one in the chain: the landmark step makes it
    /// and the relogin step fetches it, and neither is an item step.
    copy: Option<Uuid>,
    /// The move step's fetch witness showed the copy in the root.
    ///
    /// Set by `move-item` when its wait produced an answer, and read by
    /// `delete-item`, which is the one step in the family whose witness is a
    /// negative: it looks for the copy **not** in the root, and a copy that never
    /// got there is not in it whether or not the region deleted anything. A walk
    /// that kept only [`Built::copy`] therefore had two rows that were not a
    /// before and an after on one list but two unrelated emptinesses, and the
    /// second of them passed on a region that moved nothing and deleted nothing --
    /// which is what the first-pass review of this item found, and it was run
    /// against the code before the fix before the guard went in.
    moved: bool,
    /// Q970: the landmark the landmark step made, which the relogin step fetches.
    ///
    /// Held whole and not as an item id alone because the two halves of it are asked
    /// of two different steps: `teleport-landmark` sends the **asset** id as a
    /// `TeleportLandmarkRequest` (65), since `Info.LandmarkID` is an asset id and not
    /// an inventory one (`LLClientView.cs` 10709-10755 at Pin10), and `log-out-in`
    /// fetches the **item** id, since that is what a folder holds. Both come back off
    /// the one `UpdateCreateInventoryItem` and one of the two is lost if only it is
    /// kept.
    ///
    /// Set by the landmark step alone, and only when the create came back numbered: a
    /// region that answered the create with a nil asset is recorded as a wrong answer
    /// and leaves this `None`, because a nil landmark id is the **home** request at
    /// 10750 and asking with one would answer a different step's row. [`Knock::Unready`]
    /// then covers the relogin step on such a run, and the walk's empty hand and not
    /// the region's silence is what the recording names.
    landmark: Option<first_hour_inventory::Created>,
    /// Q970: the visual parameters the region stored as the walker's worn look, and
    /// which [`Built::walker`]'s last report and [`super::teleports::relogin`] read.
    ///
    /// Set by Q937's `change-clothes` alone, and only when the region's rebroadcast
    /// of the stored look came back: `q937::appearance_read` answers on a posted
    /// conversion carrying these parameters and nothing else, so the parameters it
    /// answered on are the ones the region kept. That step is at 5 and the relogin at
    /// 39, and the clothes step is the only one of the thirty-nine that posts an
    /// appearance -- `edit-shirt-save` at 38 uploads an asset and relabels an item,
    /// and the 267 it waits for names the item and not an appearance -- so nothing
    /// walked between the two replaces what it proved.
    /// [`super::teleports::relogin`] compares the look the **new** session is sent on
    /// arrival against this one, and a region that restored the default outfit sends
    /// different parameters.
    ///
    /// Held as the bytes and not as a boolean, because the row's claim is that the
    /// look came back and not only that a look came back, and because
    /// [`super::q937::VISUAL_PARAMS`] is a fixture's and the region's own stored look
    /// is what has to be compared against. `None` is the walk's own empty hand and
    /// not the region's: a clothes step whose rebroadcast never answered left nothing
    /// stored, and [`super::teleports::relogin`] says so in the row instead of
    /// claiming a look it never saw.
    look: Option<Vec<u8>>,
    /// Q970: the wearable slot and the item the region proved it holds in that slot,
    /// which [`Built::look`] covers no part of and
    /// [`super::teleports::relogin`] compares the new session's reply against.
    ///
    /// **The pair the look does not carry**, and the reason this is a third field and
    /// not a second reading of [`Built::look`]: Pin10 stores the wearable list
    /// **apart** from the visual parameters -- `AvatarFactoryModule.cs` 1344 assigns
    /// `sp.Appearance.Wearables` out of the merge and `LLClientView.SendWearables`
    /// (4552-4586) writes that array out one block per layer with
    /// `WearableType = (byte)i` -- so a region can keep every byte of the posted look
    /// and lose the shirt, and a comparison of the look alone would not see it. The
    /// review's FIX asked for the observed worn slot and item to be compared across
    /// the two sessions, and this is the half the walk holds before the (252).
    ///
    /// Set by Q937's `change-clothes` alone and only once its **first** probe
    /// answered: `q937::worn_read` answers on the listing carrying `WORN_SLOT` with
    /// the item, so what is recorded here is the pair the region proved it holds and
    /// not merely the pair the step asked it to store. That step is at 5 and the
    /// relogin at 39, and it is the only one of the thirty-nine that puts an item in
    /// a wearable slot.
    ///
    /// [`super::teleports::relogin`] requires it: a row with no pair to compare gets no
    /// PASS, for the reason [`super::teleports::relogin_row`] gives, and `None` here is
    /// the walk's own empty hand and not the region's -- a clothes step whose probe
    /// never answered proved nothing about what the region holds.
    worn: Option<(u8, Uuid)>,
    /// A prim the walking account owns and the region still holds, set by the first
    /// of the two steps that need one and read by the second.
    ///
    /// Both doors are on a prim, and neither of the two the walk already holds is:
    /// [`Built::first`] was taken and deleted by `take-object`, [`Built::taken`] is
    /// an inventory item and not a prim, and the prim `rez-object` made is on no
    /// packet the walk reads -- that step's answer is the object update and its arm
    /// hands the prim to no field at all. So the two steps that need a standing prim
    /// -- `open-object-contents` at position 33 and `select-land` at 34 -- each ask
    /// for one through [`standing_box`], and the first of them to ask pays for the
    /// rez and the second reads what it recorded.
    ///
    /// Held as a whole [`Rezzed`] and not as a local id, because `open-object-contents`
    /// needs the **full** id to match the reply on and `select-land` needs the local
    /// id to match the selection on, and the two are the one place both are in hand.
    standing: Option<Rezzed>,
    known: BTreeSet<Uuid>,
    /// Every prim place the region has reported and the walk has noted, keyed by
    /// the prim's id and holding the place of its **latest** report.
    ///
    /// This is what [`Draws::draw`] refuses a candidate against, and it is bounded
    /// by the same bound and through the same call: [`fill_known`] is the one way
    /// either list grows, and every key it holds is a key [`Built::known`] holds
    /// too, because a call that refuses takes back the places of the prims the
    /// bound turned away. So `places` never holds more entries than `known` does
    /// and never goes past [`super::edit_transform::KNOWN_PRIMS`], and the draw
    /// needs no limit of its own.
    ///
    /// Latest and not every sighting, because the question a draw asks is *where
    /// is a prim now* and not *where has a prim ever been*. A prim the region
    /// reports twice carries the second place, and holding both would refuse
    /// places that are in fact free -- and would need a bound of its own, since
    /// nothing caps how many times a region may report a prim it has already
    /// reported. The review's replay sent two full updates per prim, the first
    /// outside the placement area and the second at each point of a covering grid;
    /// a first-sighting-only list held the outside place, drew onto the grid, and
    /// reported the drawn place as a free one.
    places: BTreeMap<Uuid, Vec3>,
    /// The bound was reached and a prim was refused for it.
    ///
    /// Once this is set the walk cannot tell a *new* prim from an old one by id
    /// alone, and [`fill_known`] stops filling the set -- which also keeps the
    /// refusal reported through `ferroan-diag` to once: a region that keeps sending
    /// prims after the bound would otherwise report a bound hit per packet.
    ///
    /// It stops nothing. The bounded set serves the message "a new prim at another
    /// place" and nothing else, so an object step at the bound still draws its
    /// place, still sends its request, and still records a PASS on a prim at the
    /// place it drew: a prim the bound refused is not in [`Built::known`], so
    /// [`new_prim_read`] reads it as new, and a step that refused to send would
    /// turn a region's own refusal into a walk's failure.
    exhausted: bool,
    /// What the region has reported about the walking viewer.
    walker: Walker,
}

/// The prim the build step rezzed: the local id the region allocated it, the full
/// id it allocated alongside it, and the place the region reported it at.
///
/// The first and the last are what the copy step needs -- the first to name what
/// to copy and the last to say where it is. The offset it sends is the drawn
/// place minus this one, and `SceneGraph.cs` 2199-2200 at Pin10 `7dbaf74dd6`
/// creates the copy at `copy.AbsolutePosition += offset` with no clamp and no
/// occupancy check, so an offset built from the place the walk *asked* for would
/// land the copy up to [`PLACE_TOLERANCE`] short of the place the walk then asks
/// its answer for.
///
/// Copy, because the build step hands one to the copy step through
/// [`Built::first`] and the arm that reads it also holds `built` mutably.
#[derive(Clone, Copy)]
struct Rezzed {
    local: u32,
    /// The prim's **full** id, the one the region allocated and the one a reply
    /// about it carries.
    ///
    /// Held beside the local id because the two are not interchangeable and no
    /// packet carries both. `RequestTaskInventory` (289) names a prim by its
    /// local id and `ReplyTaskInventory` (290) answers by its full id --
    /// `SendTaskInventory` is called with `m_part.UUID` at every road through
    /// `SceneObjectPartInventory.RequestInventoryFile` (1532, 1539, 1575, 1674)
    /// -- so `open-object-contents` has to send one and match on the other, and
    /// the pair is the only place both are in hand at once. `first_hour_objects`
    /// did not need it: a take's answer carries an item id and a rez names a
    /// place, and neither names a prim by its full id.
    full: Uuid,
    at: Vec3,
}

/// Why an object step sent nothing: the walk could not draw a free place.
///
/// A request with no place to ask for is a request whose answer cannot be told
/// from any other prim's, so the step records a FAIL and the walk goes on -- the
/// same shape and the same reason as every other [`Knock::Unready`]: nothing left
/// the circuit, so there is no answer to be missing.
const NO_PLACE_DRAWN: &str = "the walk could not draw a place at least three placement tolerances from every prim the region has reported and from every place it had already drawn in this run";

/// Why the move step sent nothing: the copy it would move is already in the root,
/// which is the folder the move's own witness reads.
///
/// The copy sits in [`Built::folder`] from the moment its create answers, so a copy
/// recorded there **is** the root makes the witness vacuous rather than wrong: the
/// item is in the root before `MoveInventoryItem` went out, [`Built::moved`] is
/// raised by a region that moved nothing at all, and the delete behind it proves
/// nothing either. This is the review's own words for it -- "establish that the copy
/// started outside the root before its presence there can prove a move" -- and
/// [`first_hour_inventory::create_read`] is the other half of the same fact, refusing
/// a reply that named the root at the copy step and leaving [`Built::copy`] empty.
/// The two cover different failures: that one reads the region's answer, this reads
/// the walk's own record of where the copy is.
const COPY_IN_ROOT: &str = "the copy is already in the root, so the root showing it proves no move";

/// Why a door reached with no standing box blames the walk and not an unsent prim
/// request.
///
/// [`standing_box`] rezzes the box, waits for the update that names it, and only
/// then does the door send, so a region that reported nothing left the door with no
/// prim to ask about and no packet on the circuit. [`resolve`] reads an empty heard
/// as MISSING -- the one verdict that means a request was sent and came back
/// nothing, and the one a gaps line can excuse -- which blamed a door for a request
/// it never received. A heard that carries an error is kept, because then
/// [`resolve`] already reads it as a circuit failure and both rows say the same
/// thing, the more specific of them.
const NO_STANDING_BOX: &str = "the walk rezzed no standing box to ask about, so no door request went out and a region that reported nothing failed the walk and not a door";

/// Note every prim `packet` carries into [`Built::known`] and [`Built::places`],
/// bounded, and mark the state exhausted if the bound refuses one.
///
/// Every read of a circuit calls this -- the lead, both circuits' reply loops and
/// the object steps' own waits -- because a prim first seen by any of them is still
/// a prim the region reported, and its place is still a place a draw has to keep
/// out of.
///
/// This runs **after** a read and never before it. Filled first, the set would hold
/// the arriving packet's own prim and [`built_in`] and [`new_prim_read`] would
/// refuse the one object the step is waiting for, so no build, link or copy could
/// ever answer.
fn note_known(built: &mut Built, packet: &IncomingPacket) {
    fill_known(built, &world::objects_in(packet));
}

/// The one way this file adds to [`Built::known`] and [`Built::places`], and so the
/// one way the bound is enforced here.
///
/// [`built_in`] accepts a prim and records it, and that insert goes through here
/// too rather than being a bare `BTreeSet::insert`: a direct insert would let the
/// one prim a build accepts put the set a step past [`super::edit_transform::KNOWN_PRIMS`]
/// and the claim that the set cannot grow past it would be false, in a file whose
/// own limit row says the set is checked before each insert.
///
/// The two lists are read from the same `objects` slice under the same pcode
/// test, and **not** under the same admission test, and the difference is the
/// point of two of this item's three findings:
///
/// * [`Built::known`] takes a prim the set does not already hold, and takes it
///   once. [`Built::places`] takes **every** prim in the packet and overwrites the
///   place it holds for that id, so a prim the region reports again at another
///   place leaves its first place behind and its second one stands. A draw held
///   against first sightings only would build onto a prim that has since moved,
///   because the place it now occupies was never written down.
/// * A coordinate the decode left non-finite is not a place and is not held. It is
///   not refused either, and refusing it is the worse of the two: `NaN` compares
///   false against every candidate, so one unusable number in one packet would
///   refuse all [`DRAW_ATTEMPTS`] candidates of every draw after it and turn the
///   whole region into an occupied one -- all four drawing steps recording
///   [`Knock::Unready`] over a region that reported one bad coordinate. The prim's
///   id still goes into [`Built::known`], because that bound counts prims and not
///   coordinates, and a finite place held for it earlier stands.
///
/// The `retain` is what keeps the two lists from coming apart when the bound bites
/// halfway through a packet. [`super::edit_transform::note_objects`] admits prims
/// in order and stops at the first refusal, so every id this call offered is in
/// the set or after the refusal, and each place whose id the set does not hold
/// goes back with the identity that was refused for it. The prim **before** the
/// refusal keeps both halves -- its id in the set and its place here -- because it
/// is a prim the region reported and where it is sits, and taking its place back
/// with the refused ones is how the next draw came to be allowed to land on it.
/// [`Built::exhausted`] says the set is full.
///
/// The `exhausted` guard is what keeps the refusal reported once. Without it a
/// region that keeps sending prims past the bound would report a bound hit per
/// packet, and [`note_known`] and [`built_in`] would both keep calling into a set
/// that can no longer take anything.
fn fill_known(built: &mut Built, objects: &[world::SeenObject]) {
    if built.exhausted {
        return;
    }
    for object in objects {
        if object.pcode != world::PCODE_PRIM {
            continue;
        }
        let at = Vec3::from(object.position);
        if at.is_finite() {
            built.places.insert(object.full_id, at);
        }
    }
    if super::edit_transform::note_objects(&mut built.known, objects).is_err() {
        built.exhausted = true;
        built.places.retain(|id, _| built.known.contains(id));
    }
}

/// What the region has reported about the walking viewer, and the message that
/// carried the latest report.
///
/// The walk needs a position of the region's own to measure against, because a
/// viewer's claim is not one: `AgentUpdateArgs.ClientAgentPosition` is never
/// assigned in the pin, so an `AgentUpdate`'s camera centre tells the region where
/// the camera is and not where the avatar is. Every read of a circuit since the
/// walk began notes what it saw, so the report the wait measures against is the
/// latest one the region actually sent and not one this bot asked for.
#[derive(Default)]
struct Walker {
    /// The walking viewer's full id, the one an avatar block is matched on. The
    /// observer's block is a different avatar and never matches.
    who: Option<Uuid>,
    /// The latest region-reported position for `who`.
    at: Option<Vec3>,
    /// The walker's local id, from the block that carried its full id. A terse
    /// update carries no full id, so this is the only identity one has.
    local: Option<u32>,
    /// The name of the message that carried the latest report.
    name: Option<String>,
}

impl Walker {
    /// Note what `packet` reports about `who`, the walking viewer.
    ///
    /// Called from every read of a circuit, so the latest report is the one a wait
    /// measures against whether it arrived during the lead, during a step's wait or
    /// during the object steps' own.
    fn note(&mut self, packet: &IncomingPacket, who: Option<Uuid>) {
        let Some(who) = who else { return };
        for object in world::objects_in(packet) {
            if object.pcode != world::PCODE_AVATAR || object.full_id != who {
                continue;
            }
            self.at = Some(Vec3::from(object.position));
            self.local = Some(object.local_id);
            self.name = Some(name_of(packet));
        }
        // A terse block carries a local id and no full id, so it can only be the
        // walker's once a full block has said which local id that is.
        if packet.id == ImprovedTerseObjectUpdate::ID
            && let Some(local) = self.local
        {
            for (id, avatar, at) in world::terse_in(packet) {
                if avatar && id == local {
                    self.at = Some(at);
                    self.name = Some(name_of(packet));
                }
            }
        }
    }
}

/// Walk every step on one pair of circuits, write the recording, and say how
/// the walk went.
pub async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    // Before either viewer logs in, so a seed the option cannot be read as is the
    // run's error and not a walk that has to log two viewers back out again.
    let mut draws = Draws::fresh()?;
    // The walking account's login reply is kept for its inventory root and not
    // thrown away as the observer's is: the four fetch-witness steps ask for a
    // folder under that root, and no circuit packet carries it.
    let (mut owner, owner_login) = super::enter(http, harness, &harness.owner, "last").await?;
    let (mut chat, _) = match super::enter(http, harness, &harness.chat, "last").await {
        Ok(pair) => pair,
        Err(error) => {
            let _ = super::leave(harness, &mut owner, &harness.owner).await;
            return Err(error);
        }
    };
    // The three things Q937's steps need: which folder an upload goes into and
    // which URL serves it, both of which only the owner's own login can say, and
    // the two ids of the second shirt the grid seeded before the walk began
    // (Q937 FIX 3). The observer's is not consulted, because a step's viewer is
    // the one that does it.
    let q937 = q937::Context::new(
        http.clone(),
        &owner_login,
        owner.caps(),
        harness.shirt.as_ref(),
    );

    let context = read_context(http.clone(), owner_login.inventory_root);
    let walked = walk(harness, &mut owner, &mut chat, &mut draws, &context, &q937).await;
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
         first-hour seed: {}\n\
         live: run passed",
        observed.len(),
        count(Verdict::Pass),
        count(Verdict::Fail),
        count(Verdict::Missing),
        count(Verdict::Untried),
        draws.seed(),
    ))
}

/// The walk itself. It writes the recording before it returns, so a run that
/// failed halfway still leaves a file the xtask half can judge.
///
/// `draws` is the run's own random source, handed in rather than made here so that
/// [`run`] can print the seed the places came from beside the recording they
/// produced.
async fn walk(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    draws: &mut Draws,
    context: &Context,
    q937: &q937::Context,
) -> Result<(), String> {
    let mut built = Built::default();
    // The walk's own witness is matched on this id, and it is the id the region
    // writes into an avatar block's `FullID`: `ObserverSession` matches the other
    // viewer's presence the same way (`tools/bot/src/scenario/observer.rs` 318).
    built.walker.who = Some(harness.owner.principal_id);
    let mut observed = Vec::with_capacity(first_hour::STEPS.len());
    for step in first_hour::STEPS {
        let row = step_once(harness, owner, chat, step, context, &mut built, draws, q937).await;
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

/// Everything a step reads that is not a circuit: the two lists a row's note is
/// read from, the HTTP client the inventory capabilities are posted on, and the
/// walking account's inventory root.
///
/// The two lists travel together because they are read together and used
/// together: [`read_gaps`] excuses a MISSING and [`read_untried`] names what
/// teaches an UNTRIED, and no verdict depends on either. The HTTP client and the
/// root travel with them for a narrower reason and serve four steps only -- the
/// four whose witness is a fetch and not a packet, which are the only steps of
/// the walk that post a capability at all.
///
/// All four are bundled here so that [`step_once`] and [`knock`] carry the walk's
/// state as one value rather than as one argument per fact: the random source
/// [`step_once`] was handed at draw time made it eight, and clippy's default
/// allows seven. Adding a second bundled argument for the capability would have
/// made it nine, which is why the root and the client joined the lists rather
/// than standing beside them.
struct Context {
    gaps: Vec<first_hour::Gap>,
    untried: Vec<first_hour::Untried>,
    /// The client the seed's capabilities are posted on, the one `super::enter`
    /// logged in with and [`super::fetch_folder`] posts through.
    ///
    /// Owned and not borrowed. `reqwest::Client` is a cheap clone -- it shares one
    /// connection pool and one TLS session cache -- so bundling it by value costs a
    /// refcount per step and buys a `Context` with no lifetime parameter, which is
    /// what lets a [`knock`] test build one without a borrow that outlives the
    /// test's own locals.
    http: reqwest::Client,
    /// The walking account's inventory root, the folder `CreateInventoryFolder`
    /// (273) takes as its parent and the folder `move-item` and `delete-item`
    /// fetch under. `LoginResponse.inventory_root` (`crate::login`), read off the
    /// login reply and not drawn.
    root: Uuid,
}

fn read_context(http: reqwest::Client, root: Uuid) -> Context {
    Context {
        gaps: read_gaps(),
        untried: read_untried(),
        http,
        root,
    }
}

/// One step: knock, wait, and say what came back. Every step gets a row, the
/// steps the walk does not do included, so the two recordings carry the same
/// thirty-nine steps and a hole in one of them is visible.
// Q937's bundle is the eighth argument and clippy's threshold is seven; the
// alternative is to bundle it with [`Context`], which is the two fixture lists,
// the client and the root and nothing else, and to hide a CAPS exchange inside a
// struct that says "context".
#[allow(clippy::too_many_arguments)]
async fn step_once(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    step: &'static Step,
    context: &Context,
    built: &mut Built,
    draws: &mut Draws,
    q937: &q937::Context,
) -> Observed {
    let knock = knock(harness, owner, chat, step, context, built, draws, q937).await;
    // The one arm that has to talk to a region: a step whose packet went out and
    // whose answer the knock did not already have in hand. Every other arm was
    // decided before a byte left the bot, so no wait is run for it and [`row_of`]
    // below can be tested without a session. A [`Knock::Fetched`] arm is the
    // second kind: its wait ran inside [`knock`], because the witness it waits for
    // is not a packet on a circuit and [`wait_for_answer`] cannot look for one.
    let waited = match &knock {
        Knock::Sent(seek) => wait_for_answer(owner, chat, step.id, seek, built).await,
        _ => Heard::default(),
    };
    row_of(step, knock, waited, &context.gaps, &context.untried)
}

/// Turn what the knock returned, and what the wait behind it heard, into the row
/// the recording carries. Split out of [`step_once`] so the verdicts that mean
/// *no packet went out* can be tested without a region to talk to:
/// [`Knock::Untried`] and [`Knock::Unready`] are decided before a byte leaves the
/// bot, and neither had a test, because the decision was inlined behind a live
/// session.
///
/// `waited` is what [`wait_for_answer`] heard, and it is only ever read for
/// [`Knock::Sent`], the one arm that reaches the region from here: every other arm
/// carries its own heard result inside the `Knock` or none at all, so the `_` in
/// those arms discards a default and not an answer.
fn row_of(
    step: &'static Step,
    knock: Knock,
    waited: Heard,
    gaps: &[first_hour::Gap],
    untried: &[first_hour::Untried],
) -> Observed {
    let (verdict, note) = match (knock, waited) {
        (Knock::Heard(heard), _) | (Knock::Sent(_), heard) => resolve(&heard),
        (Knock::Fetched(heard), _) => resolve_fetch(&heard),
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

/// Read what a wait heard as the row's verdict.
///
/// An answer wins over everything, so a region that sends a stray packet before
/// the real one still records PASS. A wrong reply, a circuit failure and silence
/// are three different facts about the server: the first says the region answered
/// and not with what was asked for, the second says the circuit itself broke, and
/// the third -- the only one that earns MISSING -- says the wait ran its whole
/// [`first_hour::STEP_WAIT`] with no failure and no reply. A MISSING is the one
/// verdict a gaps line can excuse, so folding a broken circuit into it let a
/// failure of this bot stand in for a door the server never opened.
///
/// The first two are not either/or. [`slice`] keeps a wrong reply *and* returns
/// `true` when its next receive fails, so one wait can hold both, and this used to
/// return the wrong-reply note and never reach the failure -- which is how a FAIL
/// row came to omit the connection-refused cause that was in hand. Both are now
/// reported, each half bounded by [`both_of`] so that [`row_of`]'s tail cut cannot
/// take the cause.
fn resolve(heard: &Heard) -> (Verdict, String) {
    if let Some(name) = &heard.answer {
        return (Verdict::Pass, format!("the region answered {name}"));
    }
    match (&heard.wrong, &heard.error) {
        (Some(wrong), Some(error)) => (Verdict::Fail, both_of(wrong, error)),
        (Some(wrong), None) => (
            Verdict::Fail,
            format!("the region answered, and it is not this: {wrong}"),
        ),
        (None, Some(error)) => (Verdict::Fail, format!("the circuit failed: {error}")),
        (None, None) => (
            Verdict::Missing,
            format!("no answer within {} s", first_hour::STEP_WAIT.as_secs()),
        ),
    }
}

/// The words that put one wrong reply and one circuit failure in a single note.
///
/// [`first_hour::cut_note`] cuts a note's tail, so a note made of two facts has to
/// bound the first one or the cut takes the second -- and the second is the
/// receive failure's cause, the half this pair exists to keep. The wrong reply
/// therefore never takes more than [`WRONG_SHARE`] and the cause takes whatever
/// the wrong reply did not use, which is every byte of the note left after both
/// halves' words and both ellipses are reserved. Every reason this crate writes
/// fits inside [`WRONG_SHARE`], so today the split costs the cause nothing; when
/// one does not, each half that did not fit says so with its own ellipsis rather
/// than vanishing.
fn both_of(wrong: &str, error: &str) -> String {
    /// The words a lone wrong reply carries, kept identical so the composed note
    /// reads as the same sentence with the cause appended.
    const WRONG_HEAD: &str = "the region answered, and it is not this: ";
    const WRONG_TAIL: &str = "; the circuit failed: ";
    const ELLIPSIS: usize = "…".len();
    /// The most of the note a wrong reply may take.
    const WRONG_SHARE: usize = first_hour::NOTE_BYTES / 2;

    let wrong = first_hour::cut_to(wrong, WRONG_SHARE);
    let room = first_hour::NOTE_BYTES
        .saturating_sub(WRONG_HEAD.len() + wrong.len() + WRONG_TAIL.len() + 2 * ELLIPSIS);
    format!(
        "{WRONG_HEAD}{wrong}{WRONG_TAIL}{}",
        first_hour::cut_to(error, room)
    )
}

/// Read what a fetch witness heard as the row's verdict: [`resolve`] with the one
/// sentence that is not true of a folder listing changed.
///
/// [`resolve`] opens with "the region answered {name}", and the name a fetch
/// produces is a description of what the folder shows and not a message the region
/// sent. The other three-quarters are [`resolve`]'s own and are kept for the
/// reasons its documentation gives: a failure of the fetch is a failure of the
/// service and not server silence, and only the absence of both an answer and a
/// failure earns the one verdict a gaps line excuses.
///
/// **There is no wrong-answer arm here, and that is not an omission.**
/// [`fetch_witness`] sets `heard.answer` when the folder shows the witness and
/// `heard.error` when the circuit or the capability fails, and nothing else: a
/// fetch that comes back and does *not* show the witness keeps polling, because
/// the write may not have landed yet and a region that lands it late has answered.
/// What is left at the deadline is silence, and silence is [`Verdict::Missing`].
/// A witness that could produce a wrong answer -- one that read a folder and found
/// the item under the wrong parent, say -- would have to say so through `error` or
/// stop being a fetch step, and [`Knock::Fetched`] would have to grow the arm.
fn resolve_fetch(heard: &Heard) -> (Verdict, String) {
    if let Some(witness) = &heard.answer {
        return (
            Verdict::Pass,
            format!("the inventory fetch shows {witness}"),
        );
    }
    match &heard.error {
        Some(error) => (
            Verdict::Fail,
            format!("the inventory fetch failed: {error}"),
        ),
        None => (
            Verdict::Missing,
            format!(
                "no change in the folder within {} s",
                first_hour::STEP_WAIT.as_secs()
            ),
        ),
    }
}

/// Send one step's viewer packet.
///
/// Every packet here is one the region's own dispatch already carries, read off
/// `crates/ferroan-client/src/circuit.rs`; a step whose answer is not bounded is
/// not knocked, and [`no_builder`] says why in the recording.
///
/// Q937's four steps are the exception, and they leave before the gate below
/// rather than being folded into it: two are answered by a CAPS exchange and not
/// by a circuit packet, so [`answers`] has nothing to say about them, and the
/// other two read a reply this walk bounds itself. [`q937::handled`] is the one
/// authority for whether a step leaves here, and the test at the bottom of this
/// file holds [`q937::HANDLED`] to it in both directions. Q936's three leave
/// the same way and for the same reason, bounded by [`people_travel`], and Q970's
/// five by [`teleports`]: three lists and three modules asked in that order, and
/// the test at the bottom of this file holds all three to the guard's halves in
/// both directions.
#[allow(clippy::too_many_arguments)]
async fn knock(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    step: &'static Step,
    context: &Context,
    built: &mut Built,
    draws: &mut Draws,
    q937: &q937::Context,
) -> Knock {
    if q937::handled(step.id) {
        return q937::knock(harness, owner, chat, step, built, q937).await;
    }
    // Q936's three doors are bounded by their own module and not by [`answers`]
    // below, which lists message numbers and cannot say which of them answers on
    // which circuit. They go before the gate too, so a step this module names
    // never reaches it and the gate's note never reaches the recording for them.
    if people_travel::handled(step.id) {
        return people_travel::knock(harness, owner, chat, step, built).await;
    }
    // Q970's five are bounded by a third module and not by [`answers`] either, for
    // the same reason and in the same order. [`people_travel::handled`] is asked
    // before this one because three of the five spend that module's travel machinery,
    // and the three lists are disjoint: a step named in two would be delegated to the
    // earlier and never reach the later, which the tests at the bottom of each file
    // hold. `draws` is not passed to either child and neither takes one.
    if teleports::handled(step.id) {
        return teleports::knock(harness, owner, chat, step, context, built).await;
    }
    // One authority for "is this step knocked on", and it asks two lists rather
    // than one. The three modules above are asked before this guard and not by it,
    // which is why a step they name needs no entry in either list below. A step
    // whose answer is not bounded **and** whose witness is not a
    // fetch is not tried, whatever the match below says: a step added to [`answers`]
    // without an arm here records UNTRIED with the note `no reason recorded for this
    // step`, which the judge refuses as an unlisted step rather than letting it pass
    // quietly. The second half is the four steps of [`first_hour_inventory`]'s fetch
    // family, which the pin sends nothing on the circuit for and so name no message
    // in [`answers`]; without it the guard would read their emptiness as "not
    // knocked" and no arm of this function would ever run for them.
    if answers(step.id).is_empty() && !first_hour_inventory::fetched(step.id) {
        return Knock::Untried(no_builder(step));
    }
    let agent = owner.agent();
    let walker = harness.owner.principal_id;
    match step.id {
        "walk" => {
            // A viewer sends its movement unreliable, and the pin's own walk
            // scenario repeats the packet for that reason; sending it reliable
            // here would knock on a door no viewer knocks on.
            let stand = world::agent_update(chat.agent(), HERE, Quat::IDENTITY, 0);
            if let Err(error) = chat.send(&stand, false).await {
                return Knock::Refused(error.to_string());
            }
            // Where the region says the walker stands, before it is told to move.
            // A walk with no report to measure against cannot witness movement, so
            // it does not claim to: the step is the walk's own failure and not a
            // MISSING the gaps list could excuse.
            let before = match lead(owner, chat, built).await {
                Ok(Some(at)) => at,
                Ok(None) => {
                    return Knock::Unready(
                        "the region had not reported the walker's position before it moved",
                    );
                }
                Err(error) => {
                    return Knock::Heard(Heard {
                        error: Some(error),
                        ..Default::default()
                    });
                }
            };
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
            // Nothing is driven between the burst and the wait, and that is the
            // shape rather than an omission. The region reports the walker some
            // three hundred milliseconds after the burst -- record 128 on the
            // reference side, record 916 on Ferroan's -- so a drive here would read
            // that report, note it into [`Built::walker`] and hand the wait an empty
            // inbox, and the walk would record MISSING after it had in fact
            // happened. The wait drives and reads from its first slice, and
            // [`walked_read`] is the only thing that decides what the report means.
            //
            // Nor is a zero-control stop sent here. The harness's own walk scenario
            // ends with one (`tools/bot/src/scenario.rs` 1011-1013) and can afford
            // to, because it has driven until the walker moved before it stops.
            // This arm has read nothing yet, so a stop would be the next packet out
            // after the three controls and would land before the region had applied
            // any of them. The forward flag is not held across runs either: a
            // region stops an avatar that stops sending updates, and both of this
            // row's captures report the walker once more and then not again.
            Knock::Sent(Seek::Walked {
                who: walker,
                before,
            })
        }
        "chat" => match owner.send(&world::say(agent, CHAT_TEXT), true).await {
            Ok(()) => Knock::Sent(Seek::Chat {
                who: walker,
                text: CHAT_TEXT,
            }),
            Err(error) => Knock::Refused(error.to_string()),
        },
        "build-object" => {
            // Drawn at the moment the request is sent, against every prim place the
            // region has reported so far, so the box is rezzed somewhere no prim the
            // walk has noted already sits.
            let Some(placed) = draws.draw(&built.places) else {
                return Knock::Unready(NO_PLACE_DRAWN);
            };
            match owner
                .send(&world::box_at(agent, placed, Vec3::splat(1.0)), true)
                .await
            {
                Ok(()) => {
                    // The update that names the prim is also the update that
                    // answers the build, so this wait *is* the step's wait and none
                    // runs behind it. When it runs out there is no local id to look
                    // for, and a second wait would be waiting for a packet that is
                    // not this step's answer.
                    let rez = built_local(owner, built, placed).await;
                    if let Some(rezzed) = rez.rezzed {
                        built.first = Some(rezzed);
                    }
                    Knock::Heard(rez.heard)
                }
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "link-objects" => {
            let Some(Rezzed { local: root, .. }) = built.first else {
                return Knock::Unready("the build step left no object to link");
            };
            let Some(placed) = draws.draw(&built.places) else {
                return Knock::Unready(NO_PLACE_DRAWN);
            };
            let second = world::box_at(agent, placed, Vec3::splat(1.0));
            if let Err(error) = owner.send(&second, true).await {
                return Knock::Refused(error.to_string());
            }
            // This wait is for the second box and not for the link: the rez went
            // out before `ObjectLink` did, so the update that carries it cannot
            // answer the link however well it names the child.
            let rez = built_local(owner, built, placed).await;
            let Some(child) = rez.rezzed.map(|rezzed| rezzed.local) else {
                return Knock::Heard(rez.heard);
            };
            match owner.send(&link_of(agent, root, child), true).await {
                Ok(()) => Knock::Sent(Seek::Linked { root, child }),
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "copy-object" => {
            let Some(rezzed) = built.first else {
                return Knock::Unready("the build step left no object to copy");
            };
            // Drawn at the moment the request is sent, and the offset is the one
            // that leads from the prim the build rezzed -- where the region *put*
            // it, not where the walk asked for it -- to the place just drawn. The
            // region creates the copy at `source + offset` and clamps nothing, so
            // the copy lands where this step's answer is looked for.
            let Some(at) = draws.draw(&built.places) else {
                return Knock::Unready(NO_PLACE_DRAWN);
            };
            match owner.send(&duplicate_of(agent, rezzed, at), true).await {
                Ok(()) => Knock::Sent(Seek::NewPrim { at }),
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "take-object" => {
            // The take acts on the prim the build rezzed, which the link and the
            // copy steps have already used. With `DeRezAction.Take` the region
            // deletes it after storing it -- `Scene.DeRezObjects` hands the group to
            // the deleter with `permissionToDelete` true (`Scene.Inventory.cs`
            // 3015-3019 at Pin10 `7dbaf74dd6`) -- so `built.first` is stale from here
            // on and no later step of this walk reads it.
            let Some(rezzed) = built.first else {
                return Knock::Unready("the build step left no object to take");
            };
            match owner
                .send(&first_hour_objects::take(agent, rezzed.local), true)
                .await
            {
                Ok(()) => {
                    // The item's id is on no packet but the region's own answer, so
                    // this wait *is* the step's wait and it is also where the rez
                    // step learns what to ask for. Nothing runs behind it.
                    let taker = taken_item(owner, built, walker).await;
                    built.taken = taker.item;
                    Knock::Heard(taker.heard)
                }
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "rez-object" => {
            // Nothing went out without an item to ask for, and that is the walk's
            // own empty hand rather than the region's silence: a `RezObject` naming
            // no item would be refused at `InventoryAccessModule.RezObject` (902-931
            // at Pin10) with nothing sent, and recording that as a MISSING would put
            // it in the gaps list's language and blame the reference region for it.
            let Some(item) = built.taken else {
                return Knock::Unready("the take step left no item to rez");
            };
            // Drawn at the moment the request is sent, against every prim place the
            // region has reported so far, and sent as `RayEnd` with
            // `RayEndIsIntersection` set: the region creates the prim there and
            // reports it, which is the place the wait looks for.
            let Some(at) = draws.draw(&built.places) else {
                return Knock::Unready(NO_PLACE_DRAWN);
            };
            match owner
                .send(&first_hour_objects::rez_object(agent, item, at), true)
                .await
            {
                Ok(()) => Knock::Sent(Seek::NewPrim { at }),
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
                Ok(()) => Knock::Sent(Seek::Profile {
                    who: agent.agent_id,
                    avatar: harness.chat.principal_id,
                }),
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "instant-message" => {
            let message = instant_message(
                agent,
                &format!("{} {}", harness.owner.first_name, harness.owner.last_name),
                harness.chat.principal_id,
            );
            match owner.send(&message, true).await {
                Ok(()) => Knock::Sent(Seek::Message {
                    who: agent.agent_id,
                    to: harness.chat.principal_id,
                    text: IM_TEXT,
                }),
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        // --- the inventory family, Q967 ------------------------------------------------
        //
        // Seven steps in the order the brief lists them, and the chain runs through
        // [`Built`]: the folder the first makes is the parent the next three write
        // into, the notecard the second makes is the item the fourth renames, the
        // script the third makes is the item the fifth copies, and the copy the
        // fifth makes is the item the sixth moves and the seventh deletes. What the
        // sixth's witness proved about that copy is part of the chain too, in
        // [`Built::moved`]: the seventh reads the same list one step later and its
        // witness is a negative, so it stands on the sixth's answer and not on the
        // copy's id alone. Every arm that acts on something an earlier arm made
        // returns [`Knock::Unready`] when it is gone, which is a FAIL and not a
        // MISSING for the reason [`Knock::Unready`] gives: nothing left the
        // circuit, so there is no answer to be missing and blaming the region for
        // this bot's empty hand is what the verdict exists to prevent.
        //
        // Three of the seven are answered on the circuit and four are not, and the
        // split is the pin's and not this file's: `CreateNewInventoryItem` ends with
        // `SendInventoryItemCreateUpdate` (1775-1777 at Pin10 `7dbaf74dd6`) for a
        // create and a copy of the walker's own item reaches it at 1625, while
        // `HandleCreateInventoryFolder` (`Scene.PacketHandlers.cs` 639-650),
        // `Scene.UpdateInventoryItem` without `sendUpdate`, `Scene.MoveInventoryItem`
        // (1685-1700, whose answer is `SendBulkUpdateInventory` and not a packet) and
        // `Scene.RemoveInventoryItem` (1855-1863) send nothing on the circuit at all.
        // The citations per step are in [`first_hour_inventory`]'s module
        // documentation and in each step's own line of
        // [`crate::first_hour::UNTRIED_PATH`]'s successor list.
        "create-folder" => {
            // The walk chooses the id and not the region, which is the one link in
            // the chain that does not have to wait for an answer to learn what it
            // made: `HandleCreateInventoryFolder` (`LLClientView.cs` 10372-10379)
            // raises `FolderData.FolderID` unchanged and `Scene.PacketHandlers.cs`
            // 639-650 builds the folder from it, so the id sent here is the id the
            // six steps below name as their parent. A region that drew its own would
            // leave the chain nothing to name.
            let folder = Uuid::new_v4();
            let request =
                first_hour_inventory::create_folder(agent, context.root, folder, FOLDER_NAME);
            match owner.send(&request, true).await {
                Ok(()) => {
                    built.folder = Some(folder);
                    // The witness is the root, not the new folder: the folder is a
                    // child of the root and [`first_hour_inventory::read_fetch`] reads
                    // the entry it was asked for *and* the folders directly under it,
                    // so one fetch of the root shows whether the child arrived and
                    // under what parent.
                    //
                    // The id the walk chose is part of the witness and not only of
                    // the request, because a name and a parent are not enough to say
                    // which folder arrived: `GetFolderContent` answers a fetch for a
                    // folder the store does not hold (`XInventoryService.cs` 475 at
                    // Pin10 `7dbaf74dd6`), so a region that drew its own id and left
                    // the reply carrying a child of that name under this root would
                    // otherwise read as the walk's own folder having arrived.
                    let want = first_hour_inventory::Shown::Folder {
                        name: FOLDER_NAME,
                        parent: context.root,
                        id: folder,
                    };
                    Knock::Fetched(
                        fetch_witness(context, owner, chat, built, context.root, &want).await,
                    )
                }
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "create-notecard" => {
            let Some(folder) = built.folder else {
                return Knock::Unready("the folder step left no folder to make the notecard in");
            };
            let request = first_hour_inventory::create_item(
                agent,
                folder,
                NOTE_CALLBACK,
                NOTE_NAME,
                first_hour_inventory::ASSET_NOTECARD,
                first_hour_inventory::INV_NOTECARD,
            );
            match owner.send(&request, true).await {
                Ok(()) => {
                    // The item's id is on no packet but the region's own answer, so
                    // this wait *is* the step's wait and nothing runs behind it.
                    let want = first_hour_inventory::Create {
                        callback: NOTE_CALLBACK,
                        folder,
                        source: None,
                    };
                    let created = created_item(owner, built, agent.agent_id, &want).await;
                    built.notecard = created.item;
                    Knock::Heard(created.heard)
                }
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "create-script" => {
            let Some(folder) = built.folder else {
                return Knock::Unready("the folder step left no folder to make the script in");
            };
            let request = first_hour_inventory::create_item(
                agent,
                folder,
                SCRIPT_CALLBACK,
                SCRIPT_NAME,
                first_hour_inventory::ASSET_SCRIPT,
                first_hour_inventory::INV_SCRIPT,
            );
            match owner.send(&request, true).await {
                Ok(()) => {
                    let want = first_hour_inventory::Create {
                        callback: SCRIPT_CALLBACK,
                        folder,
                        source: None,
                    };
                    let created = created_item(owner, built, agent.agent_id, &want).await;
                    built.script = created.item;
                    Knock::Heard(created.heard)
                }
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "rename-item" => {
            let Some((item, folder)) = built.notecard.zip(built.folder) else {
                return Knock::Unready("the notecard step left no item to rename");
            };
            // The item's own asset and inventory type go back with it, because a
            // rename block that left both at zero would ask the region to rewrite
            // the item as something it is not and the fetch would then be witnessing
            // a second write this step never made.
            let request = first_hour_inventory::rename_item(
                agent,
                item,
                folder,
                RENAMED_NAME,
                first_hour_inventory::ASSET_NOTECARD,
                first_hour_inventory::INV_NOTECARD,
            );
            match owner.send(&request, true).await {
                Ok(()) => {
                    // The request above names this item, so the witness reads this
                    // item's row and not any row carrying the new name: a sibling
                    // renamed under `RENAMED_NAME` would otherwise answer for it.
                    let want = first_hour_inventory::Shown::Named {
                        item,
                        name: RENAMED_NAME,
                    };
                    Knock::Fetched(fetch_witness(context, owner, chat, built, folder, &want).await)
                }
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "copy-item" => {
            let Some((old, folder)) = built.script.zip(built.folder) else {
                return Knock::Unready("the script step left no item to copy");
            };
            // Copied within the folder it is in, and the witness is the circuit and
            // not a fetch: a copy is a create by another road, and the pin reaches
            // the same `SendInventoryItemCreateUpdate` (1625-1629) with the request's
            // own callback.
            let request =
                first_hour_inventory::copy_item(agent, COPY_CALLBACK, old, folder, COPY_NAME);
            match owner.send(&request, true).await {
                Ok(()) => {
                    // The source is the one field of the three no reply carries, and
                    // it is the one the move and the delete steps behind this arm act
                    // on: a region answering with the id it was handed would otherwise
                    // have them move and delete the original script.
                    let want = first_hour_inventory::Create {
                        callback: COPY_CALLBACK,
                        folder,
                        source: Some(old),
                    };
                    let created = created_item(owner, built, agent.agent_id, &want).await;
                    built.copy = created.item;
                    Knock::Heard(created.heard)
                }
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "move-item" => {
            let Some((item, folder)) = built.copy.zip(built.folder) else {
                return Knock::Unready("the copy step left no item to move");
            };
            if folder == context.root {
                return Knock::Unready(COPY_IN_ROOT);
            }
            // Moved out of the folder and into the root, and the witness reads the
            // root. The copy sits in `folder` from the moment it is made, so a
            // witness that looked for it there would pass on a region that never
            // moved anything at all, and the reason the destination is the root and
            // not a second folder. What this witness proved is handed to the step
            // behind it in [`Built::moved`], because `delete-item` reads this same
            // list one step later and an item that never arrived is absent from it
            // whether or not the region deleted anything.
            let request = first_hour_inventory::move_item(agent, item, context.root, COPY_NAME);
            match owner.send(&request, true).await {
                Ok(()) => {
                    let want = first_hour_inventory::Shown::Present(item);
                    let heard =
                        fetch_witness(context, owner, chat, built, context.root, &want).await;
                    // An answer is the witness having been shown, and nothing else:
                    // [`fetch_witness`] fills `Heard::answer` at the one place it
                    // returns with a witness met, and the deadline leaves it empty.
                    built.moved = heard.answer.is_some();
                    Knock::Fetched(heard)
                }
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "delete-item" => {
            let Some(item) = built.copy else {
                return Knock::Unready("the copy step left no item to delete");
            };
            if !built.moved {
                // The move proved nothing, so this step's witness -- which is a
                // negative, and a root that never held the item satisfies it
                // whether or not the region deleted anything -- would prove nothing
                // either. Not knocking is the honest row: a FAIL that says the walk
                // refused, and not a PASS earned by an emptiness.
                return Knock::Unready(
                    "the move step proved nothing, so the item's absence from the root \
                     proves nothing either",
                );
            }
            // The same list the move step's witness read, one step later: that step
            // proved the item is in the root and this one proves it is out of it
            // again, which is a before and an after on one list and not two
            // unrelated emptinesses. The guard above is what makes the pair one, and
            // without it the second row was an emptiness on a list the item had
            // never been on.
            let request = first_hour_inventory::remove_item(agent, item);
            match owner.send(&request, true).await {
                Ok(()) => {
                    let want = first_hour_inventory::Shown::Absent(item);
                    Knock::Fetched(
                        fetch_witness(context, owner, chat, built, context.root, &want).await,
                    )
                }
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "open-object-contents" => {
            // A prim of the walk's own, rezzed for this step if the walk has none:
            // [`Built::first`] was taken and deleted at position 29 and the prim
            // `rez-object` made at 30 is on no field, so neither is a standing prim
            // and this arm pays for one through [`standing_box`].
            let rezzed = match standing_box(owner, built, draws, agent).await {
                Standing::Prim(rezzed) => rezzed,
                Standing::NoPlace => return Knock::Unready(NO_PLACE_DRAWN),
                // No box and no door request, so a heard with no failure in it is
                // the walk's own and not a region's silence.
                Standing::Unanswered(heard) if heard.error.is_none() => {
                    return Knock::Unready(NO_STANDING_BOX);
                }
                Standing::Unanswered(heard) => return Knock::Heard(heard),
            };
            let request = first_hour_inventory::task_inventory(agent, rezzed.local);
            match owner.send(&request, true).await {
                // An empty object is answered too, and that is the whole reason this
                // step is knocked: `RequestInventoryFile` sends
                // `SendTaskInventory(m_part.UUID, 0, empty)` at 1532 and 1539 for a
                // prim with no inventory at all, so a region that answers a box with
                // silence has not handled the door and a region that answers it with
                // nothing has.
                Ok(()) => Knock::Sent(Seek::TaskInventory { task: rezzed.full }),
                Err(error) => Knock::Refused(error.to_string()),
            }
        }
        "select-land" => {
            // The same prim `open-object-contents` asked about, and the reason
            // [`Built::standing`] is a field and not a local inside one arm: the two
            // steps are adjacent in the list and the second would otherwise pay for a
            // second rez of a box the region is still holding.
            let rezzed = match standing_box(owner, built, draws, agent).await {
                Standing::Prim(rezzed) => rezzed,
                Standing::NoPlace => return Knock::Unready(NO_PLACE_DRAWN),
                // No box and no door request, so a heard with no failure in it is
                // the walk's own and not a region's silence.
                Standing::Unanswered(heard) if heard.error.is_none() => {
                    return Knock::Unready(NO_STANDING_BOX);
                }
                Standing::Unanswered(heard) => return Knock::Heard(heard),
            };
            // The recount first, because an empty `primsOverMe` sends nothing at
            // all (`LLClientView.cs` 6928) and a select on its own can therefore
            // be answered by silence from a region that is working correctly.
            // `ClientOnParcelObjectOwnerRequest` (`LandManagementModule.cs`
            // 1711-1727) recounts at 1725 and answers with the parcel's owners at
            // 1726, which is the tally this step does not read; `world.rs`'s note
            // on the builder carries the pin's lines and the seven triggers.
            let recount = world::parcel_owners(agent, PARCEL);
            if let Err(error) = owner.send(&recount, true).await {
                return Knock::Refused(error.to_string());
            }
            if let Err(error) = drive_both(owner, chat, built, LAND_TURN).await {
                return Knock::Heard(Heard {
                    error: Some(error),
                    ..Default::default()
                });
            }
            let request = world::parcel_select(agent, PARCEL, SELECT_OWNER);
            match owner.send(&request, true).await {
                Ok(()) => Knock::Sent(Seek::Selected {
                    local: rezzed.local,
                }),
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
///
/// **Q967 took nine steps out of this list** and they are not here any more: the
/// seven of the inventory family -- `create-folder`, `create-notecard`,
/// `create-script`, `rename-item`, `copy-item`, `move-item`, `delete-item` -- plus
/// `open-object-contents` and `select-land`. Three of the nine carried a reason
/// that was false when it was written, and item 7 of the brief asks for that to be
/// said rather than the line quietly deleted:
///
/// * `move-item`'s said the pin "answers a move with a bulk update the walk does
///   not read yet", and the transport was wrong. `Scene.MoveInventoryItem`
///   (`Scene.Inventory.cs` 1685-1700 at Pin10 `7dbaf74dd6`) ends with
///   `remoteClient.SendBulkUpdateInventory(n)`, which is the **HTTP event-queue
///   channel** -- `IEventQueue.Enqueue` through
///   `EventQueueGetHandlers.SendBulkUpdateInventoryItem` (466-516) -- and not a UDP
///   circuit packet, so there was no packet for the walk to fail to read. The
///   witness is a fetch, and [`first_hour_inventory::fetched`] names the step.
/// * `rename-item`'s said the pin answers a rename "only where it sets
///   `sendUpdate`, which an ordinary one does not". True of the pin and no reason
///   at all: a step whose door sends nothing on the circuit is witnessed by a
///   fetch, and the walk has had `fetch_folder` since `attach.rs` first used it.
/// * `open-object-contents`' and `select-land`'s both said the door was handled and
///   the walk still did not knock. `open-object-contents` needed a standing prim,
///   which is what [`Built::standing`] and [`standing_box`] are for, and
///   `select-land` needed the recount and the owner request type, which are
///   [`PARCEL`], [`SELECT_OWNER`] and [`world::parcel_owners`].
///
/// **Q970 took five more out** and they are not here any more either:
/// `teleport-landmark`, `teleport-home`, `teleport-offer`, `find-person` and
/// `log-out-in`, the five of Q936's eight that need no group. None of the five
/// carried a reason that was false when it was written, and that is the difference
/// from Q967's nine: each said the walk had not built the door and the reference
/// would answer it, which was true of the walk that wrote it and is what Q970 went
/// and built. Two of them were themselves corrections of an earlier reason --
/// `find-person`'s had said `FindAgent`, which tracks a friend on the map and is not
/// the people search, and `log-out-in`'s had said the inventory read was a door this
/// crate does not have -- and both corrections stand as the account of why the step
/// was untried rather than as a claim about the pin.
///
/// What is left below is a step the walk genuinely does not do, and each reason is
/// one sentence because the recording carries it and a reader should not have to
/// open this file to read it.
fn no_builder(step: &Step) -> &'static str {
    match step.id {
        "fly" => "the viewer's fly control bit is not bounded from the pin yet",
        "sit" => "sitting needs a seeded sit target, which the seeded-sit row owns",
        // Q967's item 4, named in its hand-in and not taught: the doors are bounded
        // already, in `scenario/attach.rs`, and what the walk would have to carry
        // over is the ordering rather than the packets. A wear is answered by an
        // `ObjectUpdate` carrying a prim whose full id is new, which
        // [`Seek::NewPrim`]'s place gate would read as a wrong answer since an
        // attachment does not report a place; and `Built::taken` is `None` at
        // position 5, so the arm would have to rez and take an object of its own
        // first. `tools/bot/src/scenario/attach.rs` holds the builders and they are
        // private to it.
        "wear-attachment" | "take-off-attachment" => {
            "the attachment doors are bounded already, in `scenario/attach.rs`, and this walk has not carried them over"
        }
        // Q936's eight teleport and people steps, and all eight are gone from this
        // list, by two items and not one: `teleport-map`, `make-friendship` and
        // `end-friendship` left with Q936, which knocks on all three in
        // [`people_travel`], and the five Q970 took left with it -- the four named
        // here plus `log-out-in`, whose own comment is below, all five knocked on by
        // [`teleports`]. The three groups are not among the eight and are Q971's,
        // which is the item that owns the group module and the arm below.
        "create-group" | "join-group" | "leave-group" => {
            "the group module is switched off in the pin's region defaults and this row seeds \
             no parcels, so the reference region's three group handlers return before they \
             send anything"
        }
        // Q967's item 6, named in its hand-in and not taught: putting a script into
        // an object and taking it out again need an asset upload and a task
        // inventory file exchange, and the walk records circuits.
        "script-into-object" | "script-out-of-object" => "the door's answer is not bounded yet",
        // Five arms left this list with the two items that taught the steps they
        // named: Q937's four -- `change-clothes`, `upload-texture`, `upload-mesh`
        // and `edit-shirt-save` -- and this item's `log-out-in`, whose reason read
        // "a door this crate does not have" when the walk had no `fetch_folder`,
        // and [`teleports`] built the rest of it with `Session::logout` and `enter`.
        //
        // Reached by nothing today: the test below holds this to the same five halves
        // [`knock`]'s guard asks, [`answers`], [`first_hour_inventory::fetched`],
        // [`q937::handled`], [`people_travel::handled`] and [`teleports::handled`], so
        // a step the walk knocks on never gets here.
        _ => NO_REASON,
    }
}

/// The messages that answer one step **on a circuit**, and an empty list is two
/// different facts rather than one.
///
/// It means the walk does not do the step, and [`knock`] then returns
/// [`Knock::Untried`] with [`no_builder`]'s reason. It also means the step is
/// knocked and its witness is not a packet at all: the four fetch steps
/// ([`first_hour_inventory::fetched`]) are answered by nothing on the circuit, so
/// they name no message here and [`knock`]'s guard asks both halves --
/// `answers(step.id).is_empty() && !first_hour_inventory::fetched(step.id)` --
/// and the match below carries them down an arm of their own. An empty list is
/// therefore *not*
/// unreachable for a knocked step, which is what it used to be, and the test at
/// the bottom of this file holds the two halves together.
///
/// [`Knock::Sent`] is still returned only for a step named here, because a step
/// whose witness is a fetch returns [`Knock::Fetched`] and never reaches a wait.
fn answers(id: &str) -> &'static [MsgId] {
    match id {
        "walk" => &OBJECT_ANSWERS,
        "chat" => &CHAT_ANSWERS,
        "build-object" | "link-objects" | "copy-object" => &OBJECT_ANSWERS,
        // `rez-object` is answered by the same broadcast the build and the copy are
        // answered with and asked by the same [`Seek::NewPrim`], because the region
        // creates the prim at `RayEnd` and reports it: `Scene.GetNewRezLocation`
        // (`Scene.cs` 2667 at Pin10 `7dbaf74dd6`) skips the raycast and takes
        // `RayEnd` as the position when `RayEndIsIntersection` is set, which is what
        // [`first_hour_objects::rez_object`] sends.
        "rez-object" => &OBJECT_ANSWERS,
        // Held beside the predicate that reads it, in the module the two steps of
        // the object family live in. See [`first_hour_objects::TAKE_ANSWERS`].
        "take-object" => &first_hour_objects::TAKE_ANSWERS,
        // The three creates the pin answers on the circuit, all three through the
        // one call: `CreateNewInventoryItem` ends with `SendInventoryItemCreateUpdate`
        // carrying the request's own callback (`Scene.Inventory.cs` 1775-1777 at
        // Pin10 `7dbaf74dd6`), and a copy of the walker's own item reaches that same
        // call at 1625-1629. Held beside the predicate that reads it, for the reason
        // `first_hour_objects::TAKE_ANSWERS` gives.
        "create-notecard" | "create-script" | "copy-item" => &first_hour_inventory::CREATE_ANSWERS,
        // `open-object-contents` is answered by `ReplyTaskInventory` (290) on every
        // road through `RequestInventoryFile`, an empty object included, so this is
        // the one door in the family where silence means the region did not handle
        // the request and not that the object held nothing.
        "open-object-contents" => &first_hour_inventory::TASK_ANSWERS,
        "look-at-profile" => &PROFILE_ANSWERS,
        "instant-message" => &MESSAGE_ANSWERS,
        "select-land" => &SELECT_ANSWERS,
        _ => &[],
    }
}

/// Whether `packet` carries one of the message numbers [`answers`] lists for the
/// step `id`.
fn is_answer_to(packet: &IncomingPacket, id: &str) -> bool {
    answers(id).contains(&packet.id)
}

/// What an arriving packet is to the step it is being read for.
///
/// The message number is the first question and not the last one. [`answers`]
/// lists the messages the region sends *to the client* for a step, which rules
/// out the viewer's own packet coming back, and [`Seek`] then rules out the
/// traffic that happens to be in flight: the other viewer's avatar, the box the
/// link step rezzed, a profile for another avatar.
///
/// A packet that is neither is [`Read::Other`] and the wait carries on, because
/// keeping unrelated traffic out of the verdict is the point: a region that
/// answers a build with an object update and a region that sends an unrelated prim
/// update in the same window are not the same fact, and only one of them is a
/// PASS. So is traffic that names an identity this step is not about -- another
/// avatar talking, another avatar's instant message -- which used to be a
/// [`Read::Wrong`] and turned a region's silence into a FAIL that blamed it for
/// something it was doing correctly.
///
/// This is the recipient's side of the question. [`read_on`] is the one
/// [`slice`] asks, because an instant message has a second predicate on the
/// sender's circuit and only [`slice`] knows which circuit a packet came on.
fn read_of(packet: &IncomingPacket, id: &str, seek: &Seek, built: &Built) -> Read {
    if !is_answer_to(packet, id) {
        return Read::Other;
    }
    match seek {
        Seek::Walked { who, before } => walked_read(packet, *who, *before, built),
        Seek::NewPrim { at } => new_prim_read(packet, *at, built),
        Seek::Linked { root, child } => linked_read(packet, *root, *child),
        Seek::Chat { who, text } => chat_read(packet, *who, text),
        Seek::Message { who, to, text } => message_read(packet, *who, *to, text),
        Seek::Profile { who, avatar } => profile_read(packet, *who, *avatar),
        Seek::Selected { local } => selected_read(packet, *local),
        Seek::TaskInventory { task } => task_read(packet, *task),
    }
}

/// [`Seek::TaskInventory`]'s read: [`first_hour_inventory::task_read`] in the three
/// words this file's waits use.
///
/// A translation and not a second predicate. The question -- is this reply's task
/// the prim this step asked about -- is asked in the module that holds the request
/// builder, the answer list and the reason an empty object is still an answer, and
/// restating it here would give the family two readers that could drift apart
/// without either failing to compile.
fn task_read(packet: &IncomingPacket, task: Uuid) -> Read {
    match first_hour_inventory::task_read(packet, task) {
        first_hour_inventory::TaskRead::Answer => Read::Answer,
        first_hour_inventory::TaskRead::Wrong(reason) => Read::Wrong(reason),
        first_hour_inventory::TaskRead::Other => Read::Other,
    }
}

/// [`read_of`] for a packet that arrived on `arrived`, which for an instant
/// message decides which of the step's two predicates asks the question.
///
/// A delivery and a refusal of one delivery carry the same message number on two
/// different circuits -- `InstantMessageModule.OnInstantMessage` (141-190 at Pin10
/// `7dbaf74dd6`) relays a successful delivery to the recipient and sends the
/// *sender* a `BusyAutoResponse` when the relay fails (181-186) -- and the circuit
/// is the only thing that says which arrived. Which circuit a packet came on is a
/// property of the read rather than of the seek, so this is where the two are
/// told apart and [`read_of`] keeps one question per seek. Every other step ignores
/// `arrived`: [`Where::Either`] polls both circuits for one broadcast, and the
/// single-circuit steps only ever poll one.
fn read_on(packet: &IncomingPacket, id: &str, seek: &Seek, built: &Built, arrived: Where) -> Read {
    if !is_answer_to(packet, id) {
        return Read::Other;
    }
    if let (Where::Owner, Seek::Message { who, to, .. }) = (arrived, seek) {
        return refusal_read(packet, *who, *to);
    }
    read_of(packet, id, seek, built)
}

/// Whether a reported position is [`MOVED`] further along the walk's axis than
/// `before`.
///
/// The walk is along +x: [`APART`] puts the walker behind the observer there and
/// the three controls advance along it, so a position that has not gained x has
/// not moved along the walk whatever else it did.
fn advanced(at: Vec3, before: Vec3) -> bool {
    (at - before).dot(Vec3::X) >= MOVED
}

/// The walk's answer: an avatar block for the walker, reported further along than
/// it stood before the controls.
///
/// Any avatar update qualified before, from either circuit, and the walk's own
/// capture shows what that bought. The reference side's only two qualifying full
/// updates between the forward controls and the chat request report the *standing
/// observer* at the same position twice, and Ferroan's reports the observer once
/// before the walker's first control has even arrived; the walker's own next
/// report is at record 128 on one side and 916 on the other, long after the wait
/// had run out. A run that left the walker where it stood earned PASS.
fn walked_read(packet: &IncomingPacket, who: Uuid, before: Vec3, built: &Built) -> Read {
    for object in world::objects_in(packet) {
        if object.pcode != world::PCODE_AVATAR || object.full_id != who {
            continue;
        }
        if advanced(Vec3::from(object.position), before) {
            return Read::Answer;
        }
    }
    // A terse block carries a local id and no full id, so the id the full block
    // carried is the only identity one has.
    if packet.id == ImprovedTerseObjectUpdate::ID
        && built.walker.local.is_some_and(|local| {
            world::terse_in(packet)
                .iter()
                .any(|(id, avatar, at)| *avatar && *id == local && advanced(*at, before))
        })
    {
        return Read::Answer;
    }
    if world::objects_in(packet)
        .iter()
        .any(|object| object.pcode == world::PCODE_AVATAR && object.full_id == who)
    {
        return Read::Wrong("the region reported the walker where it already stood".to_owned());
    }
    Read::Other
}

/// A prim the walk has not seen before, at the place the step asked for.
///
/// The build's and the copy's answer alike. The reviewer replayed the reference
/// capture's record 350 -- the box update the *link* step sent before its link
/// request -- and the old predicate accepted that same packet for all three
/// object steps, because it asked only for "a prim" and nothing about which one
/// or where. A prim already in [`Built::known`] is one the region has reported
/// before, and a prim anywhere but `at` is one this step did not ask for.
fn new_prim_read(packet: &IncomingPacket, at: Vec3, built: &Built) -> Read {
    let mut elsewhere = false;
    for object in world::objects_in(packet) {
        if object.pcode != world::PCODE_PRIM || built.known.contains(&object.full_id) {
            continue;
        }
        if near(object.position, at.to_array(), PLACE_TOLERANCE) {
            return Read::Answer;
        }
        elsewhere = true;
    }
    if elsewhere {
        Read::Wrong("a new prim at another place in the region".to_owned())
    } else {
        Read::Other
    }
}

/// The link's answer: the named child, reported with a parent.
///
/// Zero is no parent at all, and a block for the child that carries one is traffic
/// from before the request -- both of this row's captures carry the child with
/// parent zero in the rez that preceded the link. Any other parent is a reply
/// about a different child and a [`Read::Wrong`], not an answer.
fn linked_read(packet: &IncomingPacket, root: u32, child: u32) -> Read {
    match world::parent_of(packet, child) {
        Some(parent) if parent == root => Read::Answer,
        Some(parent) if parent != 0 => Read::Wrong(format!(
            "the child was reported with prim {parent} as its parent, not {root}"
        )),
        _ => Read::Other,
    }
}

/// The chat's answer: the walker's own words, verbatim.
///
/// `LLClientView.SendChatMessage` (1108-1122 at Pin10 `7dbaf74dd6`) writes a
/// source, an owner, a type, a position and the text, and no recipient, so the
/// circuit is what says the intended viewer got it and the source is what says the
/// words are the walker's. A packet with each expected message number and zero
/// body bytes qualified before.
///
/// A say from another avatar is neither a wrong answer nor an answer at all. The
/// pin writes no recipient, so the region relays every say in the region to every
/// client and the observer's circuit carries other avatars' words as a matter of
/// course; calling one a wrong answer turned a region that never relayed the
/// walker's words into a FAIL blaming it for traffic it had every right to send,
/// which is FIX 4's second half. A say with no source at all is a different fact
/// and still a wrong answer: `nil` is not a third avatar, it is this step's
/// message number carrying nothing, and that is the packet the review replayed.
fn chat_read(packet: &IncomingPacket, who: Uuid, text: &str) -> Read {
    let Ok(chat) = packet.decode::<ChatFromSimulator>() else {
        return Read::Wrong("a chat the bot could not decode".to_owned());
    };
    if chat.chat_data.source_id != who {
        if chat.chat_data.source_id.is_nil() {
            return Read::Wrong("a chat with no source at all".to_owned());
        }
        return Read::Other;
    }
    if chat.chat_data.chat_type != world::CHAT_SAY {
        return Read::Wrong("a chat that is not a say".to_owned());
    }
    if field_str(&chat.chat_data.message) != text {
        return Read::Wrong("a chat that does not carry the text the step said".to_owned());
    }
    Read::Answer
}

/// The instant message's answer: the walker's message, addressed to the observer,
/// in the dialog the step sent it in.
///
/// `LLClientView.SendInstantMessage` (1167-1200 at Pin10 `7dbaf74dd6`) writes the
/// sender into `AgentData.AgentID` and the recipient, the dialog and the text into
/// the message block, so a bounce -- which swaps the two ids or answers in another
/// dialog -- is on the wire to refuse. A message somebody else sent is not: it is
/// traffic on the recipient's circuit and not a reply to this step, for the reason
/// [`chat_read`] gives, and an instant message with no sender at all is the packet
/// the review replayed rather than a stranger's.
///
/// This is the recipient's predicate. A refusal of the delivery is read on the
/// sender's circuit by [`refusal_read`], and only this one can answer.
fn message_read(packet: &IncomingPacket, who: Uuid, to: Uuid, text: &str) -> Read {
    let Ok(message) = packet.decode::<InstantMessagePacket>() else {
        return Read::Wrong("an instant message the bot could not decode".to_owned());
    };
    if message.agent_data.agent_id != who {
        if message.agent_data.agent_id.is_nil() {
            return Read::Wrong("an instant message with no sender at all".to_owned());
        }
        return Read::Other;
    }
    if message.message_block.to_agent_id != to {
        return Read::Wrong("an instant message addressed to another avatar".to_owned());
    }
    if message.message_block.dialog != IM_FROM_AVATAR {
        return Read::Wrong("an instant message in another dialog".to_owned());
    }
    if field_str(&message.message_block.message) != text {
        return Read::Wrong(
            "an instant message that does not carry the text the step sent".to_owned(),
        );
    }
    Read::Answer
}

/// A refusal of the delivery, read on the circuit of the viewer that sent it.
///
/// `InstantMessageModule.OnInstantMessage` (141-190 at Pin10 `7dbaf74dd6`) hands an
/// incoming message to the transfer module with a callback, and when the relay fails
/// and the recipient's client is not null it calls `client.SendInstantMessage` on
/// the *sender's* client (181-186) with a `GridInstantMessage` whose `fromAgentName`
/// is the literal `"System"`, under the `BusyAutoResponse` dialog, saying
/// `Unable to send instant message. User is not logged in.`
/// `LLClientView.SendInstantMessage` (1167-1200) writes the original message's
/// `fromAgentID` into `AgentData.AgentID` and its `toAgentID` into `ToAgentID`, so a
/// refusal on the sender's circuit names this step's sender and this step's
/// recipient, and the region sends no other instant message on that circuit: a
/// successful delivery is relayed to the recipient alone, which is what
/// [`Where::Delivery`] is for.
///
/// A refusal is a [`Read::Wrong`] and not an answer -- the step asks whether the
/// delivery arrived and a refusal says it did not -- and it does not end the wait
/// either, so a region that refuses and then delivers still records PASS:
/// [`Heard::wrong`] keeps the first and [`resolve`] puts an answer over it. What it
/// cannot be is silence, which is the defect: with the recipient saying nothing, a
/// refusal nobody polled left the row MISSING and `fixtures/first-hour/gaps.txt`
/// excused it.
///
/// Neither the dialog byte nor the sentence is compared, and each for a reason
/// this file can witness rather than assume. `BusyAutoResponse` is an
/// `InstantMessageDialog` value; that enum lives in OpenMetaverse, the pin's tree
/// does not carry it, and no libopenmetaverse checkout is present in `FERROAN_REF`
/// here, so the byte is not measurable at the pin. The one OpenMetaverse package
/// this repository does carry is `UtopiaSkye.OpenMetaverse` under
/// `tools/instant-message-oracle`, whose three dialog bytes
/// `fixtures/instant-message/digest.json` records are 0, 19 and 25 and which are
/// measured against .NET 10.0.14 and not against the pin -- a different package
/// than the one the pin compiles against, so quoting its byte here would put an
/// expectation from no reference into a predicate. [`IM_FROM_AVATAR`] is what this
/// step *sent*, not what a refusal comes back in. Comparing the sentence too would
/// turn a refusal worded differently from this revision's back into silence, which
/// is the same defect by another route, so the three fields the pin writes are the
/// whole question. The note names the refusal without carrying the region's own
/// bytes: a recording is one line per row (`first_hour::recording_text`) and a note
/// with a newline in it would break `first_hour::parse_recording`, which splits on
/// lines.
fn refusal_read(packet: &IncomingPacket, who: Uuid, to: Uuid) -> Read {
    let Ok(message) = packet.decode::<InstantMessagePacket>() else {
        return Read::Wrong(
            "an instant message on the sending circuit the bot could not decode".to_owned(),
        );
    };
    if message.agent_data.agent_id != who || message.message_block.to_agent_id != to {
        return Read::Other;
    }
    if field_str(&message.message_block.from_agent_name) != REFUSAL_FROM {
        return Read::Other;
    }
    Read::Wrong("the region refused the delivery instead of making it".to_owned())
}

/// The profile's answer: the asked-about avatar's profile, to the viewer that
/// asked for it.
///
/// `LLClientView.SendAvatarProperties` (3380-3397 at Pin10 `7dbaf74dd6`) writes
/// the requester into `AgentData.AgentID` and the asked-about avatar into
/// `AgentData.AvatarID`, so a reply for another avatar -- and a packet with the
/// right message number and no body at all -- are both refused.
fn profile_read(packet: &IncomingPacket, who: Uuid, avatar: Uuid) -> Read {
    let Ok(reply) = packet.decode::<AvatarPropertiesReply>() else {
        return Read::Wrong("a profile reply the bot could not decode".to_owned());
    };
    if reply.agent_data.agent_id != who {
        return Read::Wrong("a profile reply for another requester".to_owned());
    }
    if reply.agent_data.avatar_id != avatar {
        return Read::Wrong("a profile reply for another avatar".to_owned());
    }
    Read::Answer
}

/// The select's answer: a forced selection naming the prim this step rezzed.
///
/// One question, and it is the list rather than the packet. [`Seek::Selected`]
/// gives the reason a selection that names another prim is [`Read::Other`] and not
/// a wrong answer: the parcel holds every prim the walker owns, so a region that
/// forced the walker's own box and also a seeded one has answered correctly, and
/// only the absence of *this* prim from every packet the wait reads is the
/// silence [`Knock::Fetched`]'s four steps and this one both record as
/// [`Verdict::Missing`].
///
/// A packet that would not decode is a wrong answer and not traffic. The message
/// number has already been checked by [`is_answer_to`], so this is a `ForceObjectSelect`
/// whose body is short or whose blocks are malformed -- a region that answered on
/// the door and said something the bot cannot read, which is the same fact
/// [`chat_read`] and [`profile_read`] call a wrong answer for their own messages.
fn selected_read(packet: &IncomingPacket, local: u32) -> Read {
    let Ok(select) = packet.decode::<ForceObjectSelect>() else {
        return Read::Wrong("a forced selection the bot could not decode".to_owned());
    };
    if select.data.iter().any(|block| block.local_id == local) {
        return Read::Answer;
    }
    Read::Other
}

/// The name the recording prints for an arriving packet, taken from the message
/// template and not from a list that could drift from it.
fn name_of(packet: &IncomingPacket) -> String {
    name_of_id(packet.id)
}

/// The same name, taken from a message **number**, and the half of [`name_of`] a
/// step with no packet to hand can use.
///
/// [`super::teleports`]'s relogin step needs it, and the reason is that its witness
/// is not a packet on the inbox: `Session::dispatch` (`tools/bot/src/session.rs`
/// 599-729) decodes a `LogoutReply`, sets `logged_out` and returns without pushing
/// it, so the wait that saw it has nothing to hand a [`name_of`]. The number is
/// known without a packet and `IncomingPacket` has no `Default` to build one with,
/// which is why this is the second half and not an argument reordering.
fn name_of_id(id: MsgId) -> String {
    message_info(id)
        .map(|info| info.name.to_string())
        .unwrap_or_else(|| "an unnamed message".to_string())
}

/// Drive the circuits until an answer arrives, and say what the wait heard.
///
/// The circuits are only the ones [`circuit_of`] allows for the step, and a
/// packet is only the step's answer if [`read_on`] says so. Both were looser
/// before: either circuit was polled for every step, and the message number was
/// the whole question, so a sender-only chat echo, a bounced instant message and
/// another avatar's profile could each satisfy the row.
///
/// Each session is passed to [`slice`] as the circuit it is, which is what lets one
/// step read a delivery on the recipient's circuit and a refusal of that delivery
/// on the sender's.
async fn wait_for_answer(
    owner: &mut Session,
    chat: &mut Session,
    id: &str,
    seek: &Seek,
    built: &mut Built,
) -> Heard {
    let circuit = circuit_of(id);
    let deadline = Instant::now() + first_hour::STEP_WAIT;
    let mut heard = Heard::default();
    while Instant::now() < deadline {
        if circuit.permits(Where::Owner)
            && slice(owner, id, seek, built, Where::Owner, &mut heard).await
        {
            return heard;
        }
        if circuit.permits(Where::Chat)
            && slice(chat, id, seek, built, Where::Chat, &mut heard).await
        {
            return heard;
        }
    }
    heard
}

/// Drive one circuit for one slice and read what arrived, folding an answer, a
/// wrong reply or the circuit's own failure into `heard`.
///
/// `true` ends the wait: an answer arrived, or the circuit failed. A wrong reply
/// does not end it, so a region that sends a stray packet before the real one
/// still records the real one -- [`Heard::wrong`] keeps the first and
/// [`resolve`] puts an answer over it.
///
/// A receive failure ends the wait and is recorded as one. Both loops here used
/// to discard it with `continue`, which made a broken circuit indistinguishable
/// from a region that said nothing, and MISSING is the one verdict a gaps line
/// can excuse.
///
/// `arrived` is the circuit this session is, and [`read_on`] reads it: an instant
/// message's delivery and its refusal carry the same message number on the two
/// circuits, and this is the only place that knows which one a packet came on.
async fn slice(
    session: &mut Session,
    id: &str,
    seek: &Seek,
    built: &mut Built,
    arrived: Where,
    heard: &mut Heard,
) -> bool {
    if let Err(error) = session.drive(SLICE).await {
        heard.error.get_or_insert_with(|| error.to_string());
        return true;
    }
    while let Some(packet) = session.poll_inbox() {
        built.walker.note(&packet, built.walker.who);
        let read = read_on(&packet, id, seek, built, arrived);
        // After the read and never before it. The set is what tells a new prim from
        // an old one, so filling it with this packet first would refuse the one
        // object the step is waiting for and no object step could ever answer.
        note_known(built, &packet);
        match read {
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

/// Drive both circuits for `budget`, noting every report about the walker and
/// every prim on the way, and refuse with the circuit's own failure rather than
/// carrying on as if the region had said nothing.
///
/// The prim half is what this lead used to be missing. It runs before the walk and
/// before some steps' own waits, so a region that reports a prim here -- and a
/// region reports every prim it serves -- left that prim unrecorded and the build
/// and copy steps read its next update as a new one.
async fn drive_both(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    budget: Duration,
) -> Result<(), String> {
    if let Err(error) = owner.drive(budget).await {
        return Err(error.to_string());
    }
    while let Some(packet) = owner.poll_inbox() {
        note_known(built, &packet);
        built.walker.note(&packet, built.walker.who);
    }
    if let Err(error) = chat.drive(budget).await {
        return Err(error.to_string());
    }
    while let Some(packet) = chat.poll_inbox() {
        note_known(built, &packet);
        built.walker.note(&packet, built.walker.who);
    }
    Ok(())
}

/// Drive both circuits and the inventory capabilities until a folder fetch shows
/// what `want` asks for, and say what the fetch showed.
///
/// The one wait in this file that is not a wait for a packet, and the reason it
/// runs inside [`knock`] rather than behind [`wait_for_answer`] is that the four
/// steps it serves send nothing on the circuit: there is no message for
/// [`wait_for_answer`] to look for, and a [`Knock::Sent`] arm would be a wait for
/// an answer that cannot come. Their witness is a `FetchInventoryDescendents2`
/// posted to the inventory capability after the write, read the way `attach.rs` and
/// `perm_deny.rs` already read one -- and read by
/// [`first_hour_inventory::read_fetch`], which refuses a reply with no entry for
/// the folder asked for rather than reading it as an empty folder. That refusal is
/// what keeps [`first_hour_inventory::Shown::Absent`] from passing a delete the
/// region never performed.
///
/// Both circuits are driven between fetches and not only the walker's, for the
/// reason [`drive_both`] gives: a region reports every prim it serves, and a prim
/// first seen here and not noted would be read as new by the object steps behind
/// it.
///
/// The circuits are driven every [`SLICE`] and the fetch is posted every
/// [`FETCH_POLL`], because the two waits are not the same wait. A folder changes
/// more slowly than a circuit does, and three hundred capability requests in one
/// [`first_hour::STEP_WAIT`] to learn nothing new is a cost the walk would pay for
/// a packet it is not waiting for.
///
/// A failure of either half ends the wait and is recorded as one, for the reason
/// [`slice`] gives: recording it as silence would earn a [`Verdict::Missing`] a
/// gaps line could excuse, and a broken capability is not a door the server never
/// opened. A fetch that comes back and does *not* show the witness is neither --
/// the write may not have landed yet, and a region that lands it late has answered
/// -- so the wait carries on and [`resolve_fetch`] reads the deadline as silence.
///
/// **The deadline bounds the request and not only the loop.** This wait sets its
/// own budget because [`step_once`] runs no wait of its own for a [`Knock::Fetched`]
/// arm -- the witness is not a packet on a circuit, so [`wait_for_answer`] cannot
/// look for one -- and a post is an HTTP request on the shared client, which allows
/// 90 seconds at `tools/bot/src/login.rs` 121. The `while` check and the acceptance
/// of a reply are 15 seconds apart only if nothing is awaited between them, so the
/// post carries what is left of the budget and not a fresh one. The bound covers
/// the body, because [`super::fetch_folder`] reads the reply inside the future, and
/// a post that outlives the deadline ends the wait without an error: the same
/// silence the loop reaches at the deadline by itself.
async fn fetch_witness(
    context: &Context,
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    folder: Uuid,
    want: &first_hour_inventory::Shown,
) -> Heard {
    let who = owner.agent().agent_id;
    let deadline = Instant::now() + first_hour::STEP_WAIT;
    let mut heard = Heard::default();
    let mut next = Instant::now();
    while Instant::now() < deadline {
        if let Err(error) = drive_both(owner, chat, built, SLICE).await {
            heard.error.get_or_insert_with(|| error.to_string());
            return heard;
        }
        if Instant::now() < next {
            continue;
        }
        next = Instant::now() + FETCH_POLL;
        // The request runs on the shared client, which allows 90 seconds
        // (`tools/bot/src/login.rs` 121), so the wait's own deadline is the only
        // thing that bounds it: the check above passes, the post goes out, and a
        // region that answers 16 seconds later is accepted by a step that allows
        // 15. For a negative witness that costs a PASS rather than a FAIL, which is
        // the shape the review found. The bound is the *remaining* budget and not a
        // fresh one, and it covers the body: `fetch_folder` reads the reply inside
        // the future, so dropping it at the deadline drops the read with it.
        let left = deadline.saturating_duration_since(Instant::now());
        let posted = match tokio::time::timeout(
            left,
            super::fetch_folder(&context.http, owner, folder, who),
        )
        .await
        {
            // No error and no answer: the wait ends on its own deadline, which
            // [`resolve_fetch`] reads as the silence it already reads at the end of
            // a wait that never saw the witness.
            Err(_elapsed) => break,
            Ok(posted) => posted,
        };
        match posted {
            Err(error) => {
                heard.error.get_or_insert_with(|| error.to_string());
                return heard;
            }
            Ok(reply) => {
                // A reply carrying no entry for the folder asked for is not a miss
                // and not a hit: [`first_hour_inventory::read_fetch`] refuses to
                // read a listing out of it, so an
                // [`first_hour_inventory::Shown::Absent`] witness cannot pass on a
                // fetch the region never answered for this folder. The wait carries
                // on and the deadline decides, which is the same reading a listing
                // that simply does not show the witness yet gets.
                let listing = match first_hour_inventory::read_fetch(&reply, folder) {
                    first_hour_inventory::Fetch::Got(listing) => listing,
                    first_hour_inventory::Fetch::Unasked => continue,
                };
                if first_hour_inventory::shows(&listing, want) {
                    heard.answer = Some(first_hour_inventory::describe(want));
                    return heard;
                }
            }
        }
    }
    heard
}

/// The position the region reported for the walker before it was told to move,
/// or `None` when it reported none inside [`LEAD`].
///
/// The account that used to run in front of the walk noted what it carried, and
/// with it gone this is where the walk first learns where it stands: a region that
/// reports an avatar on arrival has usually reported it again by the time the first
/// step runs, and the lead is what catches the one that has not.
async fn lead(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
) -> Result<Option<Vec3>, String> {
    let deadline = Instant::now() + LEAD;
    while Instant::now() < deadline {
        drive_both(owner, chat, built, SLICE).await?;
        if let Some(at) = built.walker.at {
            return Ok(Some(at));
        }
    }
    Ok(built.walker.at)
}

/// The prim this step rezzed, if the packet carries one, and the local id and the
/// place the region gave it. A prim the region has not told us about before, at
/// the place the box was sent to, and not an avatar.
///
/// Three markers, because the inbox is not empty when a step begins and the
/// region allocates the local id and the full id alike: an update for an object
/// already in `built.known` is not this step's answer, neither is one for an
/// avatar, and neither is one for a prim anywhere but `at`. The tolerance is the
/// one `rez_prim` proves for a box rezzed at a known place, widened to survive the
/// region settling it, and a third of [`CLEAR`], the distance a drawn place keeps
/// from every other: two places this walk drew stand [`CLEAR`] apart and each is
/// answered within [`PLACE_TOLERANCE`], so no two of them can share one window. A
/// prim this function accepts is added to `known` through [`fill_known`] and not by
/// a bare insert, so the same object arriving twice in one wait is reported once
/// and neither the set nor [`Built::places`] can go past the bound because of it.
///
/// An accepted prim is returned whatever the bound says. It is the region's answer
/// to this step's request and refusing to write it down does not unanswer the
/// step; what the bound costs is the walk's ability to tell the *next* new prim
/// from an old one, and nothing else.
fn built_in(built: &mut Built, packet: &IncomingPacket, at: Vec3) -> Option<Rezzed> {
    for object in world::objects_in(packet) {
        if object.pcode == world::PCODE_PRIM
            && !built.known.contains(&object.full_id)
            && near(object.position, at.to_array(), PLACE_TOLERANCE)
        {
            fill_known(built, std::slice::from_ref(&object));
            return Some(Rezzed {
                local: object.local_id,
                full: object.full_id,
                // Where the region *put* the prim and not the place `at` asked for:
                // the two differ by up to [`PLACE_TOLERANCE`], and the copy step
                // measures its offset from this one so that the copy lands where
                // its own answer is looked for.
                at: Vec3::from(object.position),
            });
        }
    }
    None
}

/// Drive one circuit until the region answers with the prim this step rezzed,
/// and say what that wait heard.
///
/// The circuit is driven and not merely drained: the previous step's wait
/// returns on the first answer it finds and the box this step rezzes has not been
/// sent yet when the wait begins, so a loop that only read the inbox would find
/// nothing and report no object -- which is what made the link and copy steps
/// say "the build step left no object" while the build had in fact answered.
///
/// Only this circuit is driven, while [`wait_for_answer`] drives both, so the
/// packet this returns is not always a packet the wait for the same step would
/// have found. [`Knock::Heard`] is what carries it on, and no second wait runs
/// behind it.
///
/// `heard.answer` names the message that carried the prim. For `build-object`
/// that message *is* the step's answer, so the caller hands the `Heard` straight
/// to [`Knock::Heard`]; for `link-objects` it is not, because that rez went out
/// before `ObjectLink` did, and the caller discards it.
///
/// A prim is matched by [`built_in`] and not by [`read_of`], and the two cannot
/// come apart: `built_in` matches an `ObjectUpdate` block that is a prim, at
/// `at` and not already known, and every step that calls this lists
/// `ObjectUpdate` in [`answers`].
async fn built_local(session: &mut Session, built: &mut Built, at: Vec3) -> Rez {
    let deadline = Instant::now() + first_hour::STEP_WAIT;
    let mut heard = Heard::default();
    while Instant::now() < deadline {
        if let Err(error) = session.drive(SLICE).await {
            // A receive failure is the wait's own end and not a reason to drive
            // on: the row records it as a failure and the walk goes on to the
            // next step.
            heard.error.get_or_insert_with(|| error.to_string());
            return Rez {
                rezzed: None,
                heard,
            };
        }
        while let Some(packet) = session.poll_inbox() {
            built.walker.note(&packet, built.walker.who);
            let found = built_in(built, &packet, at);
            // After the read, for the reason [`slice`] gives. `built_in` has already
            // inserted the prim it accepted, so this records the packet's other
            // blocks and the ones `built_in` refused -- a prim at another place, or
            // an avatar -- and keeps them out of the next step's answer.
            note_known(built, &packet);
            if let Some(rezzed) = found {
                heard.answer = Some(name_of(&packet));
                return Rez {
                    rezzed: Some(rezzed),
                    heard,
                };
            }
        }
    }
    Rez {
        rezzed: None,
        heard,
    }
}

/// What a wait for an inventory number found: the item the region numbered, and
/// what that wait heard.
///
/// One struct for the four steps whose answer is a number rather than a packet,
/// and for the same reason they share a shape: in each, the item's id is on no
/// packet but the region's own, so the wait that looks for it *is* the step's wait
/// and nothing runs behind it. [`taken_item`] reads a take and [`created_item`]
/// reads a create, and both hand the number to [`Built`] and the heard to
/// [`Knock::Heard`].
struct Numbered {
    /// The inventory item's id, `None` when no create named one.
    item: Option<Uuid>,
    /// What the wait heard.
    heard: Heard,
}

/// Drive the walker's circuit until the region answers the take with an inventory
/// item, and say what that wait heard.
///
/// This is [`built_local`] for the take, and for the same two reasons. The item's
/// id is on no packet but the region's own answer -- `DeRezAck`, 292 in the
/// message template, has zero occurrences in the pinned C# tree, and the
/// `KillObject` the deletion broadcasts names a
/// local id the walk already holds -- so a step that waited behind this one would
/// be waiting a second time for an answer in hand, and a step that found no id
/// would have nothing to send and would record a MISSING for a packet that never
/// went out.
///
/// Only this circuit is driven, which is the circuit [`circuit_of`] names for the
/// step and the one `InventoryAccessModule.CopyBundleToInventory` (633-636 at
/// Pin10 `7dbaf74dd6`) writes to: `SendInventoryItemCreateUpdate` is called on the
/// taker's own client. The predicate is [`first_hour_objects::take_read`] and not
/// [`read_of`], because the fact it reads -- an item id -- has nowhere to go
/// through a [`Seek`]: [`read_of`] takes `built` immutably and returns a [`Read`]
/// that carries no payload.
///
/// `heard.answer` names the message that carried the item, and for this step that
/// message *is* the step's answer, so the caller hands the `Heard` straight to
/// [`Knock::Heard`].
async fn taken_item(session: &mut Session, built: &mut Built, who: Uuid) -> Numbered {
    let deadline = Instant::now() + first_hour::STEP_WAIT;
    let mut heard = Heard::default();
    while Instant::now() < deadline {
        if let Err(error) = session.drive(SLICE).await {
            // A receive failure is the wait's own end and not a reason to drive on,
            // for the reason [`slice`] gives: recording it as silence would earn a
            // MISSING that a gaps line could excuse.
            heard.error.get_or_insert_with(|| error.to_string());
            return Numbered { item: None, heard };
        }
        while let Some(packet) = session.poll_inbox() {
            built.walker.note(&packet, built.walker.who);
            // After the read and never before it, for the reason [`slice`] gives.
            note_known(built, &packet);
            match first_hour_objects::take_read(&packet, who, first_hour_objects::TAKE_CALLBACK) {
                first_hour_objects::TakeRead::Answer(taken) => {
                    heard.answer = Some(name_of(&packet));
                    return Numbered {
                        item: Some(taken.item),
                        heard,
                    };
                }
                first_hour_objects::TakeRead::Wrong(reason) => {
                    heard.wrong.get_or_insert(reason);
                }
                first_hour_objects::TakeRead::Other => {}
            }
        }
    }
    Numbered { item: None, heard }
}

/// Drive the walker's circuit until the region answers a create with the item it
/// numbered, and say what that wait heard.
///
/// [`taken_item`] for a create, and for the same two reasons: the item's id is on
/// no packet but the region's own answer, so a wait behind this one would be
/// waiting a second time for an answer in hand; and the chain this walk runs needs
/// the number, because the notecard, the script and the copy are each named by a
/// later step and no fetch shows which id a create stored.
///
/// Only this circuit is driven, which is the circuit [`circuit_of`] names for the
/// three steps and the one `InventoryAccessModule.CreateNewInventoryItem` writes
/// to: `SendInventoryItemCreateUpdate` at `Scene.Inventory.cs` 1775-1777 at Pin10
/// `7dbaf74dd6` is called on the requester's own client, and a copy of the
/// walker's own item reaches the same call at 1625-1629.
///
/// The predicate is [`first_hour_inventory::create_read`] and it carries
/// [`first_hour_inventory::Create`] as well as `who`, because the walk asks three
/// creates in one run and each names its own number. A block carrying another
/// number is traffic and not this step's wrong answer -- it is this walk's own
/// earlier create arriving late, or the take at position 29 whose call passes
/// zero -- and reading it as a wrong answer would put a FAIL on a region that
/// answered correctly. What the callback does buy is the absence: a region that
/// answers a create with no block carrying *this* number has not answered it, the
/// wait runs out, and the row records a [`Verdict::Missing`] a gaps line excuses.
///
/// The other two fields of `want` are the request's own and not the answer's: the
/// folder the step asked to write into and, for `copy-item` alone, the item it
/// asked to copy. Both are read off [`Built`] by the caller before the wait begins
/// and neither is written back into it afterwards, so a reply that named another
/// folder or handed the source back is a FAIL and not a correction.
async fn created_item(
    session: &mut Session,
    built: &mut Built,
    who: Uuid,
    want: &first_hour_inventory::Create,
) -> Numbered {
    let deadline = Instant::now() + first_hour::STEP_WAIT;
    let mut heard = Heard::default();
    while Instant::now() < deadline {
        if let Err(error) = session.drive(SLICE).await {
            // A receive failure is the wait's own end and not a reason to drive on,
            // for the reason [`slice`] gives.
            heard.error.get_or_insert_with(|| error.to_string());
            return Numbered { item: None, heard };
        }
        while let Some(packet) = session.poll_inbox() {
            built.walker.note(&packet, built.walker.who);
            // After the read and never before it, for the reason [`slice`] gives.
            note_known(built, &packet);
            match first_hour_inventory::create_read(&packet, who, want) {
                first_hour_inventory::CreateRead::Answer(created) => {
                    heard.answer = Some(name_of(&packet));
                    return Numbered {
                        item: Some(created.item),
                        heard,
                    };
                }
                first_hour_inventory::CreateRead::Wrong(reason) => {
                    heard.wrong.get_or_insert(reason);
                }
                first_hour_inventory::CreateRead::Other => {}
            }
        }
    }
    Numbered { item: None, heard }
}

/// What [`standing_box`] found: a prim the walking account owns and the region
/// still holds.
enum Standing {
    /// The prim, whether this call rezzed it or an earlier one recorded it.
    Prim(Rezzed),
    /// [`Draws`] found no free place, so no box went out.
    NoPlace,
    /// The box went out and the region did not report it, with what the wait heard.
    Unanswered(Heard),
}

/// The prim the two doors that need one ask about, rezzing one when the walk has
/// none.
///
/// Both are `open-object-contents` at position 33 and `select-land` at 34, and
/// neither of the two the walk already holds is a standing prim: [`Built::first`]
/// was taken and deleted by `take-object` at 29 -- `Scene.DeRezObjects` hands the
/// group to the deleter with `permissionToDelete` true (`Scene.Inventory.cs`
/// 3015-3019 at Pin10 `7dbaf74dd6`), so the box is gone and not merely unlisted --
/// [`Built::taken`] is an inventory item and not a prim, and the prim `rez-object`
/// made at 30 is on no field, that step's arm handing its answer to the object
/// update alone. So the first of the two pays for a rez of its own and the second
/// reads what [`Built::standing`] recorded.
///
/// A box and not the rez step's prim, because the walk cannot reach that one and a
/// door on a prim does not care which prim: `RequestTaskInventory` asks what an
/// object holds and `SendForceObjectSelect` lists the prims over the parcel its
/// owner holds, and a box rezzed by the walking account on the parcel the walking
/// account owns satisfies both.
///
/// The three outcomes are three different verdicts and the caller turns each into
/// its own, and two of the three are FAILs for the same reason: no packet went out
/// for the step's own request to be answered. [`Standing::NoPlace`] is
/// [`Knock::Unready`] with [`NO_PLACE_DRAWN`]; [`Standing::Unanswered`] is
/// [`Knock::Unready`] with [`NO_STANDING_BOX`], unless the heard carries a failure,
/// in which case it is [`Knock::Heard`] and [`resolve`] reports the circuit rather
/// than the box; and [`Standing::Prim`] is the step's own packet going out behind
/// it.
async fn standing_box(
    owner: &mut Session,
    built: &mut Built,
    draws: &mut Draws,
    agent: Agent,
) -> Standing {
    if let Some(rezzed) = built.standing {
        return Standing::Prim(rezzed);
    }
    let Some(at) = draws.draw(&built.places) else {
        return Standing::NoPlace;
    };
    let box_at = world::box_at(agent, at, Vec3::splat(1.0));
    if let Err(error) = owner.send(&box_at, true).await {
        return Standing::Unanswered(Heard {
            error: Some(error.to_string()),
            ..Default::default()
        });
    }
    // The wait for the box *is* this call's wait, and [`built_local`] is the one
    // that reads it: the update that names the prim is also the update that
    // answers the rez, so a second wait behind this one would be waiting for an
    // answer in hand.
    let rez = built_local(owner, built, at).await;
    let Some(rezzed) = rez.rezzed else {
        return Standing::Unanswered(rez.heard);
    };
    built.standing = Some(rezzed);
    Standing::Prim(rezzed)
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
/// own reply, and the row is knocked on the object update the region sends next.
/// That is [`linked_read`], and it asks for the named child reported with
/// `ParentID` set to the root -- the only field on the wire that says a child has
/// been given one, and zero in the same child's block before the link, which both
/// of this row's captures carry. A PASS is therefore a witness of the link and
/// not of a window some other prim update happened to land in.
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

/// The `ObjectDuplicate` the copy step sends: the prim the build step rezzed, and
/// the offset that leads from where the region put it to the place this step drew.
///
/// The offset is computed here and not in the arm, so that the packet and the
/// [`Seek::NewPrim`] behind it cannot ask for two different places: both come from
/// the same `at`, and the region creates the copy at `source + offset`
/// (`SceneGraph.cs` 2199-2200 at Pin10 `7dbaf74dd6`, `copy.AbsolutePosition +=
/// offset`, reached with the packet's own offset unchanged at `LLClientView.cs`
/// 9737 and `Scene.cs` 3879, with no clamp and no occupancy check) and not at the
/// offset itself.
fn duplicate_of(agent: Agent, source: Rezzed, at: Vec3) -> ObjectDuplicate {
    ObjectDuplicate {
        agent_data: object_duplicate::AgentData {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
            group_id: Uuid::nil(),
        },
        shared_data: object_duplicate::SharedData {
            offset: at - source.at,
            duplicate_flags: 0,
        },
        object_data: vec![object_duplicate::ObjectData {
            object_local_id: source.local,
        }],
        omitted_trailing_blocks: 0,
    }
}

/// The `ImprovedInstantMessage` the instant-message step sends, from `from` to
/// `to`.
///
/// `from_agent_name` is the sender's name and not the text of the message: the
/// field is the one a viewer prints as who spoke, and the reference region relays
/// it back unchanged, so putting the chat text there made the relayed message
/// name its own body as its author. The reference capture of this walk carries
/// the result -- `from="first hour 92"`, the text cut to the field's width --
/// beside a walker account whose name is neither.
fn instant_message(agent: Agent, from: &str, to: Uuid) -> InstantMessagePacket {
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
            from_agent_name: from.as_bytes().to_vec(),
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
        APART, Built, CHAT_TEXT, CLEAR_SQUARED, COPY_CALLBACK, COPY_NAME, Context, DRAW_ATTEMPTS,
        DRAW_CENTRE, DRAW_HALF, Draws, HERE, Harness, Heard, IM_FROM_AVATAR, IM_TEXT, Knock, MOVED,
        NO_PLACE_DRAWN, NO_REASON, NOTE_CALLBACK, NOTE_NAME, PLACE_TOLERANCE, RENAMED_NAME, Read,
        Rezzed, SCRIPT_CALLBACK, SCRIPT_NAME, SEED_OPTION, SELECT_ANSWERS, SLICE, Seek, Session,
        Verdict, Where, advanced, answers, built_in, circuit_of, drive_both, duplicate_of,
        first_hour_inventory, knock, link_of, no_builder, note_known, people_travel, q937,
        read_gaps, read_of, read_on, read_untried, resolve, resolve_fetch, row_of, selected_read,
        slice, step_once, teleports,
    };
    use crate::scenario::Account;
    use crate::session::Agent;
    use crate::world;
    use ferroan_llsd::{Llsd, to_xml};
    use ferroan_protocol::msgs::{
        AvatarPropertiesReply, ChatFromSimulator, CopyInventoryItem, CreateInventoryItem,
        DeRezObject, ForceObjectSelect, ImprovedInstantMessage as InstantMessagePacket,
        ObjectUpdate, RemoveInventoryItem, RezObject, UpdateCreateInventoryItem,
        UpdateInventoryItem, force_object_select, object_update, update_create_inventory_item,
    };
    use ferroan_protocol::{IncomingPacket, Msg, MsgId, Writer, parse_packet};
    use glam::Vec3;
    use std::collections::{BTreeMap, HashMap};
    use std::time::{Duration, Instant};
    use tokio::io::AsyncWriteExt;
    use uuid::Uuid;

    /// The one place [`Draws::draw`] is measured against, keyed by an id the draw
    /// never reads: what refuses a candidate is where a prim is, and which prim it
    /// is says nothing about the place.
    fn reported(at: Vec3) -> BTreeMap<Uuid, Vec3> {
        keyed(&[at])
    }

    /// Places keyed by distinct prim ids, which is the shape [`Built::places`] holds
    /// and what a set of reported prims looks like to a draw.
    fn keyed(places: &[Vec3]) -> BTreeMap<Uuid, Vec3> {
        places
            .iter()
            .enumerate()
            .map(|(index, at)| {
                (
                    Uuid::from_u128(u128::try_from(index).expect("a grid index fits a u128") + 1),
                    *at,
                )
            })
            .collect()
    }

    /// The place the copy step used to ask for on every run of every walk: the box
    /// the build step rezzed, offset by the fixed offset it used to send. Written
    /// out here and not restored, because the walk no longer has one and the tests
    /// below need a coordinate to put an older packet at.
    const OLD_COPY_PLACE: Vec3 = Vec3::new(HERE.x + 2.0, HERE.y + 2.0, HERE.z);

    /// How far apart [`dense_grid`]'s places stand. A sixth of [`DRAW_HALF`], so
    /// the farthest any point of the area is from a grid place is under a metre --
    /// well inside [`CLEAR`], which is what makes a refusal of every candidate a
    /// fact about the geometry and not about the number of attempts.
    const DRAW_SPACING: f32 = 1.0;

    /// A seed whose first draw is nowhere near `old`.
    ///
    /// The draw area is centred on the build's own old place, so a fixed seed can
    /// draw near a coordinate a test puts a packet at -- and a test that does so is
    /// passing or failing on where the draw happened to land rather than on the fact
    /// it names. The first draw of a fresh [`Draws`] is the one the arm under test
    /// makes from that seed while [`Built::places`] is still empty, so the scan and
    /// the test agree by construction and cannot drift from each other.
    fn seed_clear_of(old: Vec3) -> u64 {
        (0u64..)
            .find(|seed| {
                let at = Draws::new(*seed)
                    .draw(&BTreeMap::new())
                    .expect("an empty list of reported places leaves the area free");
                (at - old).length_squared() > CLEAR_SQUARED
            })
            .expect("most seeds draw clear of one place")
    }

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

    /// A packet carrying one of the step's message numbers and no body at all.
    ///
    /// This is the packet the review replayed against the old predicate: every
    /// three of chat, the instant message and the profile qualified on it, because
    /// the message number was the whole question and a zero-length body decodes to
    /// zero-valued fields rather than failing.
    fn empty_body(id: MsgId) -> IncomingPacket {
        IncomingPacket {
            flags: 0,
            sequence: 1,
            id,
            body: Vec::new(),
            acks: Vec::new(),
            extra: Vec::new(),
            expanded_len: 0,
        }
    }

    /// One `ObjectUpdate` carrying one block, built the way the region sends it:
    /// an avatar's `ObjectData` is seventy-six bytes with the position at offset
    /// sixteen and a prim's is sixty with the position first, which is the split
    /// `position_in_object_data` reads and both of this row's captures carry.
    fn block(
        pcode: u8,
        local: u32,
        full: Uuid,
        parent: u32,
        at: Vec3,
    ) -> object_update::ObjectData {
        let (len, offset) = if pcode == world::PCODE_AVATAR {
            (76, 16)
        } else {
            (60, 0)
        };
        let mut data = vec![0u8; len];
        for (index, value) in at.to_array().into_iter().enumerate() {
            let start = offset + index * 4;
            data[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
        object_update::ObjectData {
            id: local,
            full_id: full,
            p_code: pcode,
            parent_id: parent,
            object_data: data,
            ..Default::default()
        }
    }

    /// One `ObjectUpdate` carrying one block.
    fn update_with(one: object_update::ObjectData) -> IncomingPacket {
        let mut update = ObjectUpdate::default();
        update.object_data.push(one);
        packet_of(ObjectUpdate::ID, &update)
    }

    /// One `ObjectUpdate` carrying two blocks, the shape both captures show after
    /// a link and after a duplicate: the group's root and then its child.
    fn update_with_two(
        root: object_update::ObjectData,
        child: object_update::ObjectData,
    ) -> IncomingPacket {
        let mut update = ObjectUpdate::default();
        update.object_data.push(root);
        update.object_data.push(child);
        packet_of(ObjectUpdate::ID, &update)
    }

    /// The walk's answer is an object update carrying the *walking* viewer's
    /// avatar, reported further along than it stood. Any avatar update qualified
    /// before, from either circuit, and the walk's own capture shows what that
    /// bought: the reference side's only two qualifying full updates between the
    /// forward controls and the chat request report the standing observer at the
    /// same position twice.
    #[test]
    fn the_walk_witness_reads_the_walker_and_not_the_observer() {
        let walker = Uuid::from_u128(0xA1);
        let observer = Uuid::from_u128(0xB5);
        let stood = HERE - Vec3::X * 4.0;
        let seek = Seek::Walked {
            who: walker,
            before: stood,
        };
        let mut built = Built::default();
        built.walker.who = Some(walker);

        let read = |packet: &IncomingPacket| read_of(packet, "walk", &seek, &built);
        assert!(
            matches!(
                read(&update_with(block(
                    world::PCODE_AVATAR,
                    1,
                    walker,
                    0,
                    stood + Vec3::X * MOVED
                ))),
                Read::Answer
            ),
            "the walker reported a metre further along is the walk's answer"
        );
        assert!(
            matches!(
                read(&update_with(block(
                    world::PCODE_AVATAR,
                    1,
                    walker,
                    0,
                    stood
                ))),
                Read::Wrong(_)
            ),
            "the walker reported where it already stood is a wrong reply and not an answer"
        );
        assert!(
            matches!(
                read(&update_with(block(
                    world::PCODE_AVATAR,
                    2,
                    observer,
                    0,
                    stood + Vec3::X * 40.0
                ))),
                Read::Other
            ),
            "the standing observer moving is traffic, whatever distance it covers"
        );
        assert!(
            matches!(
                read(&update_with(block(
                    world::PCODE_PRIM,
                    3,
                    Uuid::from_u128(3),
                    0,
                    stood + Vec3::X * 40.0
                ))),
                Read::Other
            ),
            "a prim update is not the walk's answer"
        );
        // A step that is not walked at all takes nothing, whatever it carries.
        assert!(matches!(
            read_of(
                &empty_body(ObjectUpdate::ID),
                "nothing-like-this",
                &seek,
                &built
            ),
            Read::Other
        ));
    }

    /// The walk's answer can also arrive terse, and a captured region packet is
    /// what witnesses that.
    ///
    /// A terse block carries a local id and no full id, so the full block that
    /// named the walker is the only thing that says which local id is its: without
    /// it the same packet is traffic, and with it the walker's own report is the
    /// answer. `fixtures/avatars/avatars.cap` is the captured pair, read the way
    /// `observer.rs` reads it -- `UdpOut` is the region sending to the bot.
    #[test]
    fn the_walk_answer_arrives_terse_too() {
        const WALKER: Uuid = Uuid::from_u128(0x8c4e1a70_2b59_4d6f_9e13_5a7c0d8b2f44);
        const WALKER_LOCAL: u32 = 1008931090;
        let packets: Vec<IncomingPacket> = ferroan_capture::read_capture(include_bytes!(
            "../../../../fixtures/avatars/avatars.cap"
        ))
        .expect("the captured pair reads")
        .into_iter()
        .filter(|record| record.kind == ferroan_capture::Kind::UdpOut)
        .map(|record| {
            ferroan_protocol::parse_packet(&record.bytes).expect("the record is a packet")
        })
        .collect();
        let terse = packets
            .iter()
            .find(|packet| {
                world::terse_in(packet)
                    .iter()
                    .any(|(id, avatar, _)| *avatar && *id == WALKER_LOCAL)
            })
            .expect("the capture carries a terse avatar block for the walker");
        let stood = world::terse_in(terse)
            .into_iter()
            .find(|(id, avatar, _)| *avatar && *id == WALKER_LOCAL)
            .expect("the terse block read")
            .2;

        let mut built = Built::default();
        built.walker.who = Some(WALKER);
        let seek = Seek::Walked {
            who: WALKER,
            before: stood - Vec3::X * (MOVED + 0.5),
        };
        assert!(
            matches!(read_of(terse, "walk", &seek, &built), Read::Other),
            "a terse block is traffic until a full block has said which local id is the walker's"
        );
        built.walker.local = Some(WALKER_LOCAL);
        assert!(
            matches!(read_of(terse, "walk", &seek, &built), Read::Answer),
            "the walker's own terse block, a metre further along than the walk measured from, is the answer"
        );

        // The same block measured from where it actually is has not moved, and a
        // block for another local id is somebody else.
        let still = Seek::Walked {
            who: WALKER,
            before: stood,
        };
        assert!(matches!(
            read_of(terse, "walk", &still, &built),
            Read::Other
        ));
        let stranger = packets.iter().find(|packet| {
            world::terse_in(packet)
                .iter()
                .any(|(id, avatar, _)| *avatar && *id != WALKER_LOCAL)
        });
        if let Some(stranger) = stranger {
            assert!(
                matches!(read_of(stranger, "walk", &seek, &built), Read::Other),
                "another avatar's terse block is traffic whatever it reports"
            );
        }
    }

    /// One `ObjectUpdate` carrying a single block, in the shape the region sends
    /// for that pcode and with no parent.
    fn prim_update(local: u32, full: Uuid, pcode: u8, at: Vec3) -> IncomingPacket {
        update_with(block(pcode, local, full, 0, at))
    }

    /// The build, the link and the copy steps share one state and the build's
    /// answer is the only thing the other two act on, so the chain is witnessed
    /// here without a region: the build's packet goes to the same matcher the
    /// walk feeds it, and the two packets the link and copy steps send are built
    /// from what the matcher reported. What this does **not** witness is the
    /// circuit -- driving it needs a region, and the row's own live legs do that
    /// on both servers -- but the defect it was written for was that the matcher
    /// never ran, so the build left no id and the link and copy steps said "the
    /// build step left no object" while the build had in fact answered.
    #[test]
    fn the_object_steps_share_the_id_the_build_reports() {
        let agent = Agent {
            agent_id: Uuid::from_u128(0xA1),
            session_id: Uuid::from_u128(0x51),
            circuit_code: 7,
        };
        let mut built = Built::default();
        // The places the three steps ask for, drawn the way the walk draws them and
        // not named as coordinates: two draws of one run stand [`CLEAR`] apart, and
        // that is what lets one step's answer be told from another's without either
        // of them agreeing with the walk about a constant.
        let mut draws = Draws::new(0x922);
        let first_place = draws
            .draw(&built.places)
            .expect("an empty list of reported places leaves the whole area free");
        let second_place = draws
            .draw(&built.places)
            .expect("the first draw is in the list to refuse a candidate against");
        let first = Uuid::from_u128(0x11);
        let second = Uuid::from_u128(0x22);

        // The region puts the box where it likes inside the tolerance and not exactly
        // where the step asked, and the copy measures its offset from the first and
        // not the second. An update built at the place the step asked for would leave
        // `rezzed.at` true of any implementation, one that handed back the place it
        // was given instead of the position in the packet included, so the update is
        // built a little off and the assertion is on the little off.
        let reported = first_place + Vec3::X * 0.1;
        assert!(
            (reported - first_place).length() < PLACE_TOLERANCE,
            "the reported position is outside the tolerance the step asked within, so the match below would be against a prim elsewhere and not against this one"
        );
        let rezzed = built_in(
            &mut built,
            &prim_update(4, first, world::PCODE_PRIM, reported),
            first_place,
        )
        .expect("the build reports the box it placed");
        assert_eq!(rezzed.local, 4);
        assert_eq!(
            rezzed.at, reported,
            "the place the copy step measures its offset from is where the region reported the prim, and not the place the step asked for"
        );
        built.first = Some(rezzed);
        let other = built_in(
            &mut built,
            &prim_update(5, second, world::PCODE_PRIM, second_place),
            second_place,
        )
        .expect("the second box is reported too");
        assert_eq!(other.local, 5);

        // The three things a build's answer must not be.
        assert!(
            built_in(
                &mut built,
                &prim_update(4, first, world::PCODE_PRIM, first_place),
                first_place
            )
            .is_none(),
            "an object already known to the region is not this step's answer"
        );
        assert!(
            built_in(
                &mut built,
                &prim_update(6, Uuid::from_u128(3), world::PCODE_AVATAR, first_place),
                first_place
            )
            .is_none(),
            "an avatar is not a built prim"
        );
        assert!(
            built_in(
                &mut built,
                &prim_update(
                    6,
                    Uuid::from_u128(4),
                    world::PCODE_PRIM,
                    first_place + Vec3::X * 40.0
                ),
                first_place
            )
            .is_none(),
            "a prim elsewhere in the region is not this step's answer"
        );

        // The copy step duplicates the id the build reported, by the offset that
        // leads from where the region put it to the place this step drew, and the
        // link step links the id the second box was given, so neither can act on a
        // stranger and neither asks for a place the other one drew.
        let copied_to = draws
            .draw(&built.places)
            .expect("a third draw of the same run is free too");
        let duplicate = duplicate_of(
            agent,
            built.first.expect("the build reported one"),
            copied_to,
        );
        assert_eq!(duplicate.object_data[0].object_local_id, rezzed.local);
        assert_eq!(
            duplicate.shared_data.offset,
            copied_to - rezzed.at,
            "the copy sends the offset from its source to the place it drew, not an offset of its own"
        );
        // The link block names the root and then the child, in that order and
        // both of them: `LLClientView.HandleObjectLink` reads `ObjectData[0]` as
        // the parent only when the block holds more than one entry, so a block of
        // one leaves the parent at zero and `Scene.LinkObjects` logs
        // `[LINK]: Can't find linkset root prim 0` and sends nothing. The first
        // live leg of this row recorded `link-objects PASS` on that empty block,
        // and the pin's own log says what it did instead.
        let link = link_of(agent, rezzed.local, other.local);
        assert_eq!(link.object_data.len(), 2);
        assert_eq!(link.object_data[0].object_local_id, rezzed.local);
        assert_eq!(link.object_data[1].object_local_id, other.local);
    }

    /// The build, the link and the copy steps ask their own question, and no one
    /// of them accepts the packet the review replayed.
    ///
    /// The review replayed the reference capture's record 350 -- the `ObjectUpdate`
    /// the region sent for the *second* box, before the link request -- and the old
    /// predicate accepted that same packet for the build, the link and the copy,
    /// because it asked only for "a prim" and nothing about which one or where. The
    /// two blocks it carries are the build's root, already known to the walk, and
    /// the second box at the place the link step asked for; neither is a link's
    /// answer and neither is a copy's.
    #[test]
    fn an_old_box_update_answers_none_of_the_three_object_actions() {
        // The three places the three steps ask for, drawn from one stream so that
        // each stands [`CLEAR`] from the others exactly as the walk's own do.
        let mut draws = Draws::new(0x922);
        let first = draws
            .draw(&BTreeMap::new())
            .expect("an empty list of reported places leaves the whole area free");
        let second = draws
            .draw(&BTreeMap::new())
            .expect("the first draw is in the list to refuse a candidate against");
        let copied = draws
            .draw(&BTreeMap::new())
            .expect("the second draw is in the list to refuse a candidate against");
        let root = Uuid::from_u128(0x21);
        let child = Uuid::from_u128(0x22);
        // What the build step left behind: the prim it reported, at the place the
        // region put it, and its root's full id known to the walk.
        let mut built = Built {
            first: Some(Rezzed {
                full: Uuid::nil(),
                local: 4,
                at: first,
            }),
            ..Default::default()
        };
        built.known.insert(root);

        // Record 350's shape: the known root and the second box at the place the
        // link step rezzes, both with no parent.
        let before_the_link = update_with_two(
            block(world::PCODE_PRIM, 4, root, 0, first),
            block(world::PCODE_PRIM, 5, child, 0, second),
        );
        assert!(
            built_in(&mut built, &before_the_link, first).is_none(),
            "the build's own root is known to the walk and the new box is not where the build asked"
        );
        // By the time the copy step waits, the link step's own rez wait has matched
        // the second box and added it, so record 350's shape is entirely known and
        // is traffic for all three of them. This is the state the copy's wait runs
        // in, and it is what the review's replay was missing.
        built.known.insert(child);
        assert!(
            matches!(
                read_of(
                    &before_the_link,
                    "link-objects",
                    &Seek::Linked { root: 4, child: 5 },
                    &built
                ),
                Read::Other
            ),
            "a child with no parent is traffic from before the link, not the link's answer"
        );
        assert!(
            matches!(
                read_of(
                    &before_the_link,
                    "copy-object",
                    &Seek::NewPrim { at: copied },
                    &built
                ),
                Read::Other
            ),
            "neither block is at the place the duplicate asked for"
        );

        // What the link actually answers with: the child reported with the root as
        // its parent. Record 362 on the reference side and record 1292 on
        // Ferroan's, and the same child's block at records 350 and 1288 carries
        // zero where the two carry 439519862 and 140849664.
        let linked = update_with_two(
            block(world::PCODE_PRIM, 4, root, 0, first),
            block(world::PCODE_PRIM, 5, child, 4, Vec3::new(0.0, 2.0, 0.0)),
        );
        assert!(matches!(
            read_of(
                &linked,
                "link-objects",
                &Seek::Linked { root: 4, child: 5 },
                &built
            ),
            Read::Answer
        ));
        // A child reported with a *different* parent is a reply about another
        // child, and that is a refusal and not silence.
        let elsewhere = update_with(block(world::PCODE_PRIM, 5, child, 99, second));
        assert!(
            matches!(
                read_of(
                    &elsewhere,
                    "link-objects",
                    &Seek::Linked { root: 4, child: 5 },
                    &built
                ),
                Read::Wrong(_)
            ),
            "the child under another root is a wrong reply and not an answer"
        );
        // And a block for some other local id at all is not this child's reply.
        let stranger = update_with(block(world::PCODE_PRIM, 6, root, 4, first));
        assert!(
            matches!(
                read_of(
                    &stranger,
                    "link-objects",
                    &Seek::Linked { root: 4, child: 5 },
                    &built
                ),
                Read::Other
            ),
            "a block for another prim says nothing about the named child"
        );

        // What the copy answers with: a new group at the requested offset, its
        // child parented to the new root. Record 367 on the reference side and
        // record 1298 on Ferroan's, `Scene.cs` 3879 creating the group there.
        let made = update_with_two(
            block(world::PCODE_PRIM, 6, Uuid::from_u128(0x31), 0, copied),
            block(
                world::PCODE_PRIM,
                7,
                Uuid::from_u128(0x32),
                6,
                Vec3::new(0.0, 2.0, 0.0),
            ),
        );
        assert!(matches!(
            read_of(&made, "copy-object", &Seek::NewPrim { at: copied }, &built),
            Read::Answer
        ));
        // A new prim the copy did not ask for is a wrong reply and not an answer.
        let stray = update_with(block(
            world::PCODE_PRIM,
            8,
            Uuid::from_u128(0x41),
            0,
            HERE + Vec3::Y * 40.0,
        ));
        assert!(
            matches!(
                read_of(&stray, "copy-object", &Seek::NewPrim { at: copied }, &built),
                Read::Wrong(_)
            ),
            "a new prim forty metres from the offset is not the copy"
        );
        // A step with no answer list takes no answer, whatever it carries.
        assert!(matches!(
            read_of(
                &before_the_link,
                "nothing-like-this",
                &Seek::NewPrim { at: first },
                &built
            ),
            Read::Other
        ));
    }

    /// The packet [`built_in`] matched is read by the same rule the copy's wait
    /// uses, so "did the region answer this build" and "is this the build's
    /// answer" cannot come apart.
    ///
    /// They were two rules before. The walk consumed the update that named the prim
    /// and then waited a second time for another one, which a region answering a
    /// build with a single object update would never send, so the step recorded
    /// MISSING after it had passed; and when the first wait ran out the build fell
    /// through to a second, generic wait, which is how a build could record PASS
    /// with no local id for the steps behind it. [`Knock::Heard`] is what closes
    /// that door now: the build's own wait is its answer wait and nothing runs
    /// behind it.
    #[test]
    fn the_build_answer_is_the_packet_the_build_matched() {
        let placed = HERE + Vec3::Y * 2.0;
        let prim = prim_update(4, Uuid::from_u128(0x11), world::PCODE_PRIM, placed);
        let mut built = Built::default();
        let seek = Seek::NewPrim { at: placed };

        let read = read_of(&prim, "copy-object", &seek, &built);
        assert!(
            matches!(read, Read::Answer),
            "an unseen prim at the place asked for is the step's answer"
        );

        // The same prim reported again is one the walk has now seen.
        built.known.insert(Uuid::from_u128(0x11));
        assert!(matches!(
            read_of(&prim, "copy-object", &seek, &built),
            Read::Other
        ));

        // A prim at another place is one this step did not ask for.
        let far = prim_update(
            5,
            Uuid::from_u128(0x12),
            world::PCODE_PRIM,
            HERE + Vec3::Y * 40.0,
        );
        assert!(matches!(
            read_of(&far, "copy-object", &seek, &built),
            Read::Wrong(_)
        ));

        // An avatar update carries one of the step's message numbers and is not a
        // built prim, and a step with no answer list takes no answer at all.
        let avatar = update_with(block(
            world::PCODE_AVATAR,
            6,
            Uuid::from_u128(0x13),
            0,
            placed,
        ));
        assert!(matches!(
            read_of(&avatar, "copy-object", &seek, &built),
            Read::Other
        ));
        assert!(matches!(
            read_of(&prim, "nothing-like-this", &seek, &built),
            Read::Other
        ));
    }

    /// Progress along the walk's own axis is what counts as moved, and the bound
    /// is the one [`MOVED`] states: under what both captures report for a walker
    /// that walked, over what both report for one that did not.
    #[test]
    fn the_walk_witness_needs_progress_along_its_own_axis() {
        let stood = HERE - Vec3::X * APART;
        assert!(
            advanced(stood + Vec3::X * MOVED, stood),
            "the bound itself is reached along +x, the way the walk goes"
        );
        assert!(!advanced(stood, stood), "standing still is not moving");
        assert!(
            !advanced(stood - Vec3::X * MOVED, stood),
            "the same distance the other way is not the walk"
        );
        assert!(
            !advanced(stood + Vec3::Y * MOVED, stood),
            "the same distance up is not the walk"
        );
        // The three millimetres of settling the standing observer reported on the
        // reference side (128.0 to 127.99671) are a hundredth of the bound, and
        // the two real walks are two and a half times over it.
        assert!(
            !advanced(stood + Vec3::X * 0.0033, stood),
            "a region settling an avatar is not the walk having moved"
        );
        assert!(
            advanced(stood + Vec3::X * 0.62671, stood),
            "the reference side's measured walk clears the bound"
        );
        assert!(
            advanced(stood + Vec3::X * 0.89355, stood),
            "Ferroan's measured walk clears the bound"
        );
    }

    /// The circuits the knocked steps may answer on, and only those.
    ///
    /// `LLClientView.SendChatMessage` writes no recipient field, so the circuit is
    /// what says the intended viewer got the words; the profile request goes out on
    /// the owner's circuit and its reply comes back on it; an instant message's
    /// delivery reaches the recipient and a refusal of it reaches the sender, so
    /// that step polls both and [`read_on`] reads each with its own predicate.
    /// Every other step's answer is a scene broadcast, which both circuits carry.
    #[test]
    fn the_circuits_are_the_ones_that_can_carry_the_answer() {
        assert_eq!(circuit_of("chat"), Where::Chat);
        assert_eq!(circuit_of("instant-message"), Where::Delivery);
        assert_eq!(circuit_of("look-at-profile"), Where::Owner);
        assert_eq!(circuit_of("walk"), Where::Either);
        assert_eq!(circuit_of("build-object"), Where::Either);
        assert!(
            !Where::Chat.permits(Where::Owner),
            "the observer's circuit is not where the walker's chat can answer"
        );
        assert!(!Where::Owner.permits(Where::Chat));
        assert!(Where::Chat.permits(Where::Chat));
        assert!(Where::Either.permits(Where::Owner) && Where::Either.permits(Where::Chat));
        // A delivery is a rule about two arrivals and never one of them: `slice` is
        // only ever called with the circuit a session actually is.
        assert!(Where::Delivery.permits(Where::Owner) && Where::Delivery.permits(Where::Chat));
    }

    /// An ordinary say from a third identity is traffic and not a wrong answer.
    ///
    /// FIX 4's second half. `LLClientView.SendChatMessage` (1108-1122 at Pin10
    /// `7dbaf74dd6`) writes no recipient field, so the region relays every say in
    /// the region to every client and the observer's circuit carries other avatars'
    /// words as a matter of course. `chat_read` called a say from another identity a
    /// wrong answer, which turned the silence of a region that never relayed the
    /// walker's words into a FAIL blaming the region for traffic it had every right
    /// to send -- the review supplied exactly that packet and got a wrong answer.
    ///
    /// A say that *is* the walker's stays a wrong answer when its channel or its
    /// text is not what the step asked for, and so does a chat with no source at
    /// all: `nil` is not a third avatar, it is a packet that carried no body, and
    /// the region sending this step's message number with nothing in it is a
    /// different fact from a stranger talking.
    #[test]
    fn a_chat_from_a_third_avatar_is_traffic_and_not_a_wrong_answer() {
        let walker = Uuid::from_u128(0xA1);
        let stranger = Uuid::from_u128(0xC7);
        let built = Built::default();
        let seek = Seek::Chat {
            who: walker,
            text: CHAT_TEXT,
        };

        let mut said = ChatFromSimulator::default();
        said.chat_data.source_id = stranger;
        said.chat_data.chat_type = world::CHAT_SAY;
        said.chat_data.message = b"somebody else's business".to_vec();
        assert!(
            matches!(
                read_of(
                    &packet_of(ChatFromSimulator::ID, &said),
                    "chat",
                    &seek,
                    &built
                ),
                Read::Other
            ),
            "a stranger's say is unrelated traffic and must not answer the row"
        );

        // The walker's own words on another channel are still about this step.
        said.chat_data.source_id = walker;
        said.chat_data.chat_type = 0;
        assert!(matches!(
            read_of(
                &packet_of(ChatFromSimulator::ID, &said),
                "chat",
                &seek,
                &built
            ),
            Read::Wrong(_)
        ));

        // And a chat with no source at all is the packet the review replayed.
        assert!(matches!(
            read_of(&empty_body(ChatFromSimulator::ID), "chat", &seek, &built),
            Read::Wrong(_)
        ));
    }

    /// The sender's circuit is polled for an instant message, because a refusal of
    /// the delivery arrives there and nowhere else.
    ///
    /// FIX 4's first half. `InstantMessageModule.OnInstantMessage` (141-190 at
    /// Pin10 `7dbaf74dd6`) relays a failed delivery to the recipient and, when the
    /// relay fails and the recipient's client is not null, calls
    /// `client.SendInstantMessage` on the *sender's* client (181-186) with a
    /// `BusyAutoResponse` from `"System"`. The gate allowed only the recipient, so
    /// the loop in `wait_for_answer` never drove the sender's circuit, a refusal was
    /// never read, and with the recipient silent the row recorded MISSING -- which
    /// the gaps line for that step excused then and does not excuse now, the step
    /// passing since the merge of `origin/main` at `379e9663a3` and its line gone
    /// with it. A refusal that can only be seen by nobody cannot be a door the
    /// server never opened.
    #[test]
    fn the_sending_circuit_is_polled_for_a_refusal_of_the_delivery() {
        assert!(
            circuit_of("instant-message").permits(Where::Owner),
            "the sender's circuit is not polled, so a refusal of the delivery cannot be seen"
        );
        // The recipient still carries the delivery itself, and a chat -- which the
        // pin addresses to one viewer and never refuses -- is still that viewer's
        // alone.
        assert!(circuit_of("instant-message").permits(Where::Chat));
        assert_eq!(circuit_of("chat"), Where::Chat);
        assert!(!Where::Chat.permits(Where::Owner));
    }

    /// A chat, an instant message and a profile reply are decoded and checked, and
    /// a packet with the right message number and no body at all is refused.
    ///
    /// All three qualified before on the packet the review replayed, because the
    /// message number was the whole question and a zero-length body decodes to
    /// zero-valued fields rather than failing. A sender-only chat echo, a bounced
    /// instant message and a profile for another avatar could each satisfy the row.
    ///
    /// The zero-valued fields are also what tells a stranger from a nonentity: a
    /// chat or an instant message naming another avatar is traffic on the recipient's
    /// circuit and [`Read::Other`], while one naming nobody is this step's message
    /// number carrying nothing and stays a [`Read::Wrong`]. [`chat_read`] and
    /// [`message_read`] are the recipient's predicates; the sender's is
    /// [`refusal_read`], tested below.
    #[test]
    fn a_chat_an_instant_message_and_a_profile_are_read_and_not_counted() {
        let walker = Uuid::from_u128(0xA1);
        let observer = Uuid::from_u128(0xB5);
        let built = Built::default();

        // Chat: the walker's own words, as a say. The pin writes no recipient, so
        // the circuit is what proves the intended viewer got it.
        let seek = Seek::Chat {
            who: walker,
            text: CHAT_TEXT,
        };
        let mut said = ChatFromSimulator::default();
        said.chat_data.source_id = walker;
        said.chat_data.chat_type = world::CHAT_SAY;
        said.chat_data.message = CHAT_TEXT.as_bytes().to_vec();
        assert!(matches!(
            read_of(
                &packet_of(ChatFromSimulator::ID, &said),
                "chat",
                &seek,
                &built
            ),
            Read::Answer
        ));
        // The same words from another avatar, which is traffic the region relays to
        // every client and not a reply to this step.
        said.chat_data.source_id = observer;
        assert!(matches!(
            read_of(
                &packet_of(ChatFromSimulator::ID, &said),
                "chat",
                &seek,
                &built
            ),
            Read::Other
        ));
        // Somebody else talking, in the walker's own words.
        said.chat_data.source_id = walker;
        said.chat_data.message = b"somebody else talking".to_vec();
        assert!(matches!(
            read_of(
                &packet_of(ChatFromSimulator::ID, &said),
                "chat",
                &seek,
                &built
            ),
            Read::Wrong(_)
        ));
        // A chat that is not a say.
        said.chat_data.message = CHAT_TEXT.as_bytes().to_vec();
        said.chat_data.chat_type = 0;
        assert!(matches!(
            read_of(
                &packet_of(ChatFromSimulator::ID, &said),
                "chat",
                &seek,
                &built
            ),
            Read::Wrong(_)
        ));
        // And the packet the review replayed.
        assert!(matches!(
            read_of(&empty_body(ChatFromSimulator::ID), "chat", &seek, &built),
            Read::Wrong(_)
        ));

        // The instant message: from the walker, to the observer, in the dialog the
        // step sent it in, saying the text the step sent.
        let seek = Seek::Message {
            who: walker,
            to: observer,
            text: IM_TEXT,
        };
        let mut sent = InstantMessagePacket::default();
        sent.agent_data.agent_id = walker;
        sent.message_block.to_agent_id = observer;
        sent.message_block.dialog = IM_FROM_AVATAR;
        sent.message_block.message = IM_TEXT.as_bytes().to_vec();
        assert!(matches!(
            read_of(
                &packet_of(InstantMessagePacket::ID, &sent),
                "instant-message",
                &seek,
                &built
            ),
            Read::Answer
        ));
        // A bounce: the two ids swapped, which is what a region that cannot deliver
        // one does.
        sent.message_block.to_agent_id = walker;
        assert!(matches!(
            read_of(
                &packet_of(InstantMessagePacket::ID, &sent),
                "instant-message",
                &seek,
                &built
            ),
            Read::Wrong(_)
        ));
        sent.message_block.to_agent_id = observer;
        // A message somebody else sent, which reaches this circuit as traffic and
        // not as a reply to the step.
        sent.agent_data.agent_id = observer;
        assert!(matches!(
            read_of(
                &packet_of(InstantMessagePacket::ID, &sent),
                "instant-message",
                &seek,
                &built
            ),
            Read::Other
        ));
        // Another dialog, which is how a blue box and a system message arrive.
        sent.agent_data.agent_id = walker;
        sent.message_block.dialog = 1;
        assert!(matches!(
            read_of(
                &packet_of(InstantMessagePacket::ID, &sent),
                "instant-message",
                &seek,
                &built
            ),
            Read::Wrong(_)
        ));
        // The walker's own message with somebody else's text, and the packet the
        // review replayed.
        sent.message_block.dialog = IM_FROM_AVATAR;
        sent.message_block.message = b"another message".to_vec();
        assert!(matches!(
            read_of(
                &packet_of(InstantMessagePacket::ID, &sent),
                "instant-message",
                &seek,
                &built
            ),
            Read::Wrong(_)
        ));
        assert!(matches!(
            read_of(
                &empty_body(InstantMessagePacket::ID),
                "instant-message",
                &seek,
                &built
            ),
            Read::Wrong(_)
        ));

        // The profile: the asked-about avatar, to the viewer that asked for it.
        let seek = Seek::Profile {
            who: walker,
            avatar: observer,
        };
        let mut asked = AvatarPropertiesReply::default();
        asked.agent_data.agent_id = walker;
        asked.agent_data.avatar_id = observer;
        assert!(matches!(
            read_of(
                &packet_of(AvatarPropertiesReply::ID, &asked),
                "look-at-profile",
                &seek,
                &built
            ),
            Read::Answer
        ));
        // A profile for another avatar.
        asked.agent_data.avatar_id = walker;
        assert!(matches!(
            read_of(
                &packet_of(AvatarPropertiesReply::ID, &asked),
                "look-at-profile",
                &seek,
                &built
            ),
            Read::Wrong(_)
        ));
        // A profile for the avatar that asked, which is not a reply to anybody.
        asked.agent_data.agent_id = observer;
        assert!(matches!(
            read_of(
                &packet_of(AvatarPropertiesReply::ID, &asked),
                "look-at-profile",
                &seek,
                &built
            ),
            Read::Wrong(_)
        ));
        assert!(matches!(
            read_of(
                &empty_body(AvatarPropertiesReply::ID),
                "look-at-profile",
                &seek,
                &built
            ),
            Read::Wrong(_)
        ));
    }

    /// A refusal of the delivery is a wrong answer on the sender's circuit, and
    /// nothing on that circuit is an answer.
    ///
    /// FIX 4's first half at the predicate. The packet is the shape the pin builds:
    /// `InstantMessageModule.OnInstantMessage` (181-186 at Pin10 `7dbaf74dd6`) calls
    /// `client.SendInstantMessage` on the *sender's* client with the original
    /// message's two ids and the literal `"System"` as its `fromAgentName`, and
    /// `LLClientView.SendInstantMessage` (1167-1200) writes them into
    /// `AgentData.AgentID`, `ToAgentID` and `FromAgentName`.
    ///
    /// The dialog byte is left at a value this crate cannot measure -- `BusyAutoResponse`
    /// is an `InstantMessageDialog` value and the pin's tree does not carry that enum,
    /// so its byte is only ever measured by reflecting the deployed `OpenMetaverse.dll`
    /// -- and the last case below is the one that matters for it: a refusal must not be
    /// able to earn PASS, so the sender's predicate never returns [`Read::Answer`] and
    /// the recipient's is unchanged.
    #[test]
    fn a_refusal_of_the_delivery_is_a_wrong_answer_on_the_sending_circuit() {
        /// The packet the pin's failed-delivery callback builds.
        fn refusal(walker: Uuid, observer: Uuid, from: &str) -> InstantMessagePacket {
            let mut message = InstantMessagePacket::default();
            message.agent_data.agent_id = walker;
            message.message_block.to_agent_id = observer;
            // Not `IM_FROM_AVATAR`: a refusal comes back in another dialog, and
            // which one is not measurable from the pin.
            message.message_block.dialog = 1;
            message.message_block.from_agent_name = from.as_bytes().to_vec();
            message.message_block.message =
                b"Unable to send instant message. User is not logged in.".to_vec();
            message
        }

        let walker = Uuid::from_u128(0xA1);
        let observer = Uuid::from_u128(0xB5);
        let built = Built::default();
        let seek = Seek::Message {
            who: walker,
            to: observer,
            text: IM_TEXT,
        };
        let read = |packet: &IncomingPacket, arrived: Where| {
            read_on(packet, "instant-message", &seek, &built, arrived)
        };

        // The pin's refusal, on the circuit it arrives on.
        let refused = refusal(walker, observer, "System");
        assert!(matches!(
            read(&packet_of(InstantMessagePacket::ID, &refused), Where::Owner),
            Read::Wrong(_)
        ));
        // Not from "System", which is another avatar's message and not a refusal.
        let named = refusal(walker, observer, "Resident Someone");
        assert!(matches!(
            read(&packet_of(InstantMessagePacket::ID, &named), Where::Owner),
            Read::Other
        ));
        // Addressed to somebody else, which is not what this circuit is carrying.
        let elsewhere = refusal(walker, Uuid::from_u128(0xC7), "System");
        assert!(matches!(
            read(
                &packet_of(InstantMessagePacket::ID, &elsewhere),
                Where::Owner
            ),
            Read::Other
        ));

        // No refusal can answer, on either circuit: the recipient's predicate still
        // answers the delivery, and the sender's never answers at all.
        let mut delivered = InstantMessagePacket::default();
        delivered.agent_data.agent_id = walker;
        delivered.message_block.to_agent_id = observer;
        delivered.message_block.dialog = IM_FROM_AVATAR;
        delivered.message_block.message = IM_TEXT.as_bytes().to_vec();
        let delivery = packet_of(InstantMessagePacket::ID, &delivered);
        assert!(matches!(read(&delivery, Where::Chat), Read::Answer));
        assert!(!matches!(read(&delivery, Where::Owner), Read::Answer));
        assert!(!matches!(
            read(&packet_of(InstantMessagePacket::ID, &refused), Where::Chat),
            Read::Answer
        ));
    }

    /// A circuit failure is a refusal of the row and not server silence.
    ///
    /// Both receive loops discarded every circuit error before, so a broken circuit
    /// recorded MISSING after the deadline, and MISSING is the one verdict `judge`
    /// excuses for a step `gaps.txt` names. The failure is this bot's own and not a
    /// door the server never opened, and the note says so.
    #[test]
    fn a_circuit_failure_is_not_recorded_as_silence() {
        let step =
            crate::first_hour::Step::find("instant-message").expect("instant-message is a step");
        let gaps = vec![];
        let untried = vec![];
        let seek = Seek::Message {
            who: Uuid::nil(),
            to: Uuid::nil(),
            text: IM_TEXT,
        };

        let failed = row_of(
            step,
            Knock::Sent(seek),
            Heard {
                error: Some("the circuit broke".to_owned()),
                ..Default::default()
            },
            &gaps,
            &untried,
        );
        assert_eq!(failed.verdict, Verdict::Fail, "{}", failed.note);
        assert!(
            failed.note.contains("the circuit broke"),
            "the note does not say what failed: {}",
            failed.note
        );
        assert!(
            !failed.note.contains("closes it") && !failed.note.contains("no gaps line names it"),
            "a failed circuit reads as if it were a server door: {}",
            failed.note
        );

        // MISSING is reserved for a wait that ran its whole budget with no failure
        // and no reply, and it is the one verdict a gaps line can excuse.
        let silent = row_of(step, Knock::Sent(seek), Heard::default(), &gaps, &untried);
        assert_eq!(silent.verdict, Verdict::Missing, "{}", silent.note);
        assert!(
            silent.note.contains("no gaps line names it"),
            "a silence still reads the gaps list: {}",
            silent.note
        );

        // An answer beats a wrong reply, and both beat a failure, so a region that
        // sends a stray packet or a broken circuit before the real one still records
        // PASS.
        let answered = row_of(
            step,
            Knock::Sent(seek),
            Heard {
                answer: Some("ImprovedInstantMessage".to_owned()),
                wrong: Some("a chat from another avatar".to_owned()),
                error: Some("the circuit broke".to_owned()),
            },
            &gaps,
            &untried,
        );
        assert_eq!(answered.verdict, Verdict::Pass, "{}", answered.note);
        assert!(
            answered.note.contains("ImprovedInstantMessage"),
            "the note does not name what answered: {}",
            answered.note
        );
        // A wrong reply and a failure at once report both, the verdict a FAIL
        // either way.
        let refused = row_of(
            step,
            Knock::Sent(seek),
            Heard {
                wrong: Some("an instant message addressed to another avatar".to_owned()),
                error: Some("the circuit broke".to_owned()),
                ..Default::default()
            },
            &gaps,
            &untried,
        );
        assert_eq!(refused.verdict, Verdict::Fail, "{}", refused.note);
        assert!(
            refused.note.contains("another avatar"),
            "the note does not say what came back: {}",
            refused.note
        );
    }

    /// A wrong reply and a receive failure at once keep both facts.
    ///
    /// [`resolve`] returned the wrong-reply note and never reached the failure, so
    /// a wait that saw a stray packet and then lost its circuit recorded a row that
    /// did not say the circuit had been lost; the review reproduced a FAIL row with
    /// its connection-refused cause missing from it. Two facts and one bounded
    /// field is also a bound problem in its own right: [`row_of`] cuts the note's
    /// tail, so a note composed of two facts has to bound the first half here or
    /// the cut takes the second, and the second is the one this exists to keep.
    #[test]
    fn a_wrong_reply_and_a_circuit_failure_both_reach_the_row() {
        let step =
            crate::first_hour::Step::find("instant-message").expect("instant-message is a step");
        let gaps = vec![];
        let untried = vec![];
        let seek = Seek::Message {
            who: Uuid::nil(),
            to: Uuid::nil(),
            text: IM_TEXT,
        };

        let both = row_of(
            step,
            Knock::Sent(seek),
            Heard {
                wrong: Some("an instant message addressed to another avatar".to_owned()),
                error: Some("connection refused (os error 111)".to_owned()),
                ..Default::default()
            },
            &gaps,
            &untried,
        );
        assert_eq!(both.verdict, Verdict::Fail, "{}", both.note);
        assert!(
            both.note
                .contains("an instant message addressed to another avatar"),
            "the row lost the wrong reply: {}",
            both.note
        );
        assert!(
            both.note.contains("connection refused (os error 111)"),
            "the row lost the receive failure's cause: {}",
            both.note
        );

        // A wrong reply long enough to fill the note must not take the cause with
        // it, and the composed note must still fit the bound `row_of` cuts to.
        let long = row_of(
            step,
            Knock::Sent(seek),
            Heard {
                wrong: Some("w".repeat(crate::first_hour::NOTE_BYTES * 2)),
                error: Some("connection refused (os error 111)".to_owned()),
                ..Default::default()
            },
            &gaps,
            &untried,
        );
        assert!(
            long.note.len() <= crate::first_hour::NOTE_BYTES,
            "the composed note is not bounded: {} bytes",
            long.note.len()
        );
        assert!(
            long.note.contains("connection refused"),
            "the bound took the cause: {}",
            long.note
        );
    }

    /// The set of steps [`answers`], [`first_hour_inventory::fetched`], [`q937`],
    /// [`people_travel`] and [`teleports`] knock on is the set
    /// [`crate::first_hour::KNOCKED`] declares, and every step outside the five has
    /// a reason that is not the catch-all. A step in one list and not the others is
    /// a step the walk would record without saying why.
    ///
    /// **The filter asks five halves, and the first draft of this test asked only
    /// one and so was wrong in the direction that hides things.** A step whose
    /// witness is a fetch names no message in [`answers`], so filtering on
    /// `!answers(id).is_empty()` alone left the four fetch steps out and compared a
    /// fourteen-step list against a twenty-one-step [`crate::first_hour::KNOCKED`].
    /// That failure is the loud one. The quiet one is what happens when `KNOCKED` is
    /// left alone too: the test then passes while [`knock`] has already sent those
    /// four to their own arms, [`q937`]'s four, [`people_travel`]'s three and
    /// [`teleports`]'s five to their modules before the guard is reached, and the
    /// list under test no longer describes the walk. The predicate here asks the
    /// same five lists the walk asks, so the test and the code cannot drift apart.
    ///
    /// Fourteen, four, four, three and five make thirty: nine steps were knocked
    /// before Q967, five more are answered on the circuit and were added with the
    /// family (three creates and a copy, the task inventory, the land select), the
    /// four fetch steps are the ones only the second half of the guard names, the
    /// four of Q937's are the ones [`q937`] knocks on, the three of Q936's are the
    /// ones [`people_travel`] knocks on, and the five of Q970's are the ones
    /// [`teleports`] knocks on. [`crate::first_hour::KNOCKED`] holds them in
    /// [`crate::first_hour::STEPS`] order, so the list under test says the walk's
    /// own order too and not only its membership -- which is what leaves
    /// `log-out-in` last of the thirty, behind Q931's `edit-shirt-save` at 38, and
    /// [`super::teleports`] holds that from the other side.
    #[test]
    fn the_knocked_steps_and_the_reasons_agree() {
        /// Whether [`knock`] sends this step at all: an entry in [`answers`], a
        /// step [`first_hour_inventory::fetched`] names, or a step Q937's, Q936's
        /// or Q970's own module knocks on before the gate.
        fn leaves_the_gate(id: &str) -> bool {
            !answers(id).is_empty()
                || first_hour_inventory::fetched(id)
                || q937::handled(id)
                || people_travel::handled(id)
                || teleports::handled(id)
        }
        let knocked: Vec<&str> = crate::first_hour::STEPS
            .iter()
            .map(|step| step.id)
            .filter(|id| leaves_the_gate(id))
            .collect();
        assert_eq!(knocked, crate::first_hour::KNOCKED);
        for step in crate::first_hour::STEPS {
            if !leaves_the_gate(step.id) {
                assert_ne!(
                    no_builder(step),
                    NO_REASON,
                    "{} has no reason recorded",
                    step.id
                );
            }
        }
        // And the other direction, which is the one that notices a step left in
        // [`q937::HANDLED`], [`people_travel::HANDLED`] or [`teleports::HANDLED`]
        // after its arm was taken away: a step any of the three modules knocks on,
        // with no arm of its own here, would record UNTRIED with the reason this
        // file gives for a step nobody built.
        for step in crate::first_hour::STEPS {
            if q937::handled(step.id)
                || people_travel::handled(step.id)
                || teleports::handled(step.id)
            {
                assert_eq!(
                    no_builder(step),
                    NO_REASON,
                    "{} is knocked on out of [`answers`] and still has a reason recorded here",
                    step.id
                );
            }
        }
    }

    /// The two halves of [`knock`]'s guard agree with the two lists of
    /// [`first_hour_inventory`], and neither list holds a step the walk has no arm
    /// for.
    ///
    /// [`first_hour_inventory::knocked`] and [`first_hour_inventory::fetched`] are
    /// the module's own account of the nine steps Q967 teaches, kept beside each
    /// other so the two lists are read together. This holds each of them against
    /// [`answers`]: a step in `fetched` must name **no** message, because the pin
    /// sends it nothing and a message named here would be a message the walk waits
    /// for and never sees; a step in `knocked` must name one, because a step whose
    /// answer list is empty is not knocked and would fall to the guard's first
    /// half. A step in neither must have a reason in [`no_builder`].
    #[test]
    fn the_inventory_family_is_split_the_way_the_pin_answers_it() {
        for step in crate::first_hour::STEPS {
            let id = step.id;
            if first_hour_inventory::fetched(id) {
                assert!(
                    answers(id).is_empty(),
                    "{id} is a fetch step and names {} on the circuit",
                    answers(id).len()
                );
            }
            if first_hour_inventory::knocked(id) {
                assert!(
                    !answers(id).is_empty(),
                    "{id} is a circuit step and names no answer"
                );
                assert!(
                    !first_hour_inventory::fetched(id),
                    "{id} is in both halves of the family"
                );
            }
        }
        // The eight of the family, by name and in the order the walk does them, so a
        // step renamed or moved out of the family fails here rather than quietly
        // becoming an untried step with a reason that is true and stale.
        let family: Vec<&str> = crate::first_hour::STEPS
            .iter()
            .map(|step| step.id)
            .filter(|id| first_hour_inventory::fetched(id) || first_hour_inventory::knocked(id))
            .collect();
        assert_eq!(
            family,
            [
                "create-folder",
                "create-notecard",
                "create-script",
                "rename-item",
                "copy-item",
                "move-item",
                "delete-item",
                "open-object-contents",
            ]
        );
        // `select-land` is the ninth step Q967 teaches and the one in neither half
        // of the family: its witness is a `ForceObjectSelect` and not an inventory
        // write, so [`first_hour_inventory::knocked`] does not claim it and
        // [`answers`] carries its message. Held here so that a change to either
        // list cannot leave the step knocked with no arm, which is the shape
        // [`knock`]'s `_` turns into the untried note the judge refuses.
        assert!(
            !answers("select-land").is_empty(),
            "select-land names no answer of its own"
        );
        assert_eq!(
            answers("select-land"),
            SELECT_ANSWERS,
            "select-land is answered by a message other than the one its arm reads"
        );
        assert!(
            !first_hour_inventory::fetched("select-land")
                && !first_hour_inventory::knocked("select-land"),
            "select-land is in the inventory family and should not be"
        );
        assert!(
            crate::first_hour::Step::find("select-land").is_some(),
            "select-land is not a step of the walk"
        );
    }

    /// The nine steps Q967 teaches each name the door the pin answers them with, and
    /// each is answered on the circuit that asked.
    ///
    /// [`answers`] and [`circuit_of`] are two lists read by two different halves of
    /// the wait, and a step that is in one and not the other is a step that sends and
    /// never listens: the wait looks for a message number the arm does not read, or
    /// reads a circuit the answer never arrives on. The four fetch steps are held to
    /// the other half of that -- they name **no** message, because the pin sends
    /// them none on the circuit -- and [`select-land`] is held beside them because it
    /// is the ninth step and the one with no fetch behind it.
    #[test]
    fn the_nine_steps_name_the_door_the_pin_answers_them_with() {
        let circuit = [
            ("create-notecard", first_hour_inventory::CREATE_ANSWERS),
            ("create-script", first_hour_inventory::CREATE_ANSWERS),
            ("copy-item", first_hour_inventory::CREATE_ANSWERS),
            ("open-object-contents", first_hour_inventory::TASK_ANSWERS),
            ("select-land", SELECT_ANSWERS),
        ];
        for (id, expected) in circuit {
            assert_eq!(answers(id), expected, "{id} names the wrong door");
            assert_eq!(circuit_of(id), Where::Owner, "{id} is answered elsewhere");
        }
        for id in ["create-folder", "rename-item", "move-item", "delete-item"] {
            assert!(
                answers(id).is_empty(),
                "{id} names {} on a circuit the pin sends it nothing over",
                answers(id).len()
            );
            assert_eq!(
                circuit_of(id),
                Where::Either,
                "{id} is a fetch step and has no circuit to be answered on"
            );
        }
        // [`crate::first_hour::Step::door`] is a free-text column and nothing else
        // in the crate cross-checks it against what an arm sends, so the door Q922
        // wrote for this step -- `RequestMultipleObjects`, which is
        // `script-out-of-object`'s -- would have stayed wrong with every test green.
        // The column is what a reader of the table is told the viewer sent, so a
        // wrong one publishes a wrong claim about a packet that never left. Pinned
        // here, where the nine's doors are already the subject, rather than in a
        // test of its own.
        assert_eq!(
            crate::first_hour::Step::find("open-object-contents")
                .expect("the step is in the list")
                .door,
            "RequestTaskInventory",
            "open-object-contents is recorded as knocking a door the pin does not \
             answer 289 on"
        );
    }

    /// A fetch witness has three outcomes, and a wrong answer is not one of them.
    ///
    /// [`fetch_witness`] fills `Heard::answer` when the folder shows the witness and
    /// `Heard::error` when the fetch or the circuit failed, and never `wrong`: a
    /// folder listing is not a reply to a numbered request, so there is no "answered
    /// but wrongly" for it to carry. An arm for `wrong` in [`resolve_fetch`] would be
    /// dead code that reads as coverage, which is why the function has none and this
    /// says so.
    ///
    /// The ordering is the part worth a test. A step whose folder showed the witness
    /// and whose *next* poll then failed is a step the region answered, and reading
    /// the failure first would turn a PASS into a FAIL on a region that did the work.
    #[test]
    fn a_fetch_witness_resolves_to_three_outcomes_and_no_more() {
        // The wording is written out rather than taken from
        // [`first_hour_inventory::describe`], because the spelling is not what this
        // test is about and a change to it should not silently change what this
        // test asserts: what is under test is that an answer, however it reads,
        // resolves to a PASS, and the ordering under it.
        let answered = resolve_fetch(&Heard {
            answer: Some(
                "the folder 00000000-0000-0000-0000-000000000006 called first hour 967 folder \
                 under its parent"
                    .to_owned(),
            ),
            ..Default::default()
        });
        assert_eq!(answered.0, Verdict::Pass, "{}", answered.1);
        assert!(
            answered.1.contains("first hour 967 folder"),
            "the row does not name what the fetch showed: {}",
            answered.1
        );

        let both = resolve_fetch(&Heard {
            answer: Some("the item in the folder".to_owned()),
            error: Some("the seed has no FetchInventoryDescendents2".to_owned()),
            ..Default::default()
        });
        assert_eq!(
            both.0,
            Verdict::Pass,
            "a late failure overwrote the answer: {}",
            both.1
        );

        let failed = resolve_fetch(&Heard {
            error: Some("the seed has no FetchInventoryDescendents2".to_owned()),
            ..Default::default()
        });
        assert_eq!(failed.0, Verdict::Fail, "{}", failed.1);
        assert!(
            failed.1.contains("FetchInventoryDescendents2"),
            "the row lost the cause: {}",
            failed.1
        );

        // Silence inside the wait is MISSING and not FAIL. MISSING is the one verdict
        // a `gaps.txt` line excuses, and a write the region never landed is exactly
        // what that list is for; a FAIL would blame the walk for the server's door.
        let silent = resolve_fetch(&Heard::default());
        assert_eq!(silent.0, Verdict::Missing, "{}", silent.1);
        assert!(
            silent.1.contains("no change in the folder"),
            "the row does not say what was waited for: {}",
            silent.1
        );
    }

    /// A forced selection answers only for the prim the step asked about.
    ///
    /// `ForceObjectSelect` (205) carries a list, and `LandObject`
    /// `SendForceObjectSelect` (1750-1772 at Pin10 `7dbaf74dd6`) fills it with the
    /// parcel's prims of the requested type. A read that accepted any block would let
    /// a select about another agent's prim satisfy the row, which is the same shape as
    /// the create step's stale-callback problem and just as quiet.
    #[test]
    fn a_forced_select_answers_only_for_the_prim_it_names() {
        let select = |blocks: &[u32]| {
            let mut message = ForceObjectSelect::default();
            message.header.reset_list = true;
            message.data.extend(
                blocks
                    .iter()
                    .map(|local| force_object_select::Data { local_id: *local }),
            );
            packet_of(ForceObjectSelect::ID, &message)
        };
        assert!(
            matches!(selected_read(&select(&[7, 41]), 41), Read::Answer),
            "the prim the step asked about is in the list and the row would not read it"
        );
        assert!(
            matches!(selected_read(&select(&[7, 41]), 42), Read::Other),
            "a select about another prim answered this step"
        );
        assert!(
            matches!(selected_read(&select(&[]), 41), Read::Other),
            "an empty list is what the pin sends when it sends nothing, and it is not \
             an answer about this prim"
        );
        // A selection with no blocks in its body is not an answer about this prim,
        // whichever way the decoder reads it. The first draft of this assertion asked
        // for `Read::Wrong` and the run said otherwise: a body with no bytes decodes
        // as an empty list rather than failing, so the packet lands in `Other` and the
        // wait carries on to the deadline. Both readings are not-an-answer, and which
        // one a truncated body takes belongs to the decoder and not to this predicate,
        // so the assertion is the one that cannot go stale when it changes.
        let empty = selected_read(&empty_body(ForceObjectSelect::ID), 41);
        assert!(
            !matches!(empty, Read::Answer),
            "a selection carrying no blocks answered the step"
        );
        assert!(
            matches!(empty, Read::Other),
            "a selection with an empty body is read as an answer or a wrong answer, \
             not as in-flight traffic"
        );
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
            teaches: "Q967".to_owned(),
            why: "the walk does not link".to_owned(),
        }];

        let unready = row_of(
            step,
            Knock::Unready("the build step left no object to link"),
            Heard::default(),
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
        // `link-objects` records on both servers, and the question that row
        // asks -- the child's `ParentID` set to the root -- is what makes the
        // PASS a witness of the link and not of the window it landed in.
        let sent = row_of(
            step,
            Knock::Sent(Seek::Linked { root: 4, child: 5 }),
            Heard::default(),
            &gaps,
            &taught,
        );
        assert_eq!(sent.verdict, Verdict::Missing, "{}", sent.note);
        assert!(sent.note.contains("P6.52 closes it"), "{}", sent.note);
        let answered = row_of(
            step,
            Knock::Sent(Seek::Linked { root: 4, child: 5 }),
            Heard {
                answer: Some("ImprovedTerseObjectUpdate".to_owned()),
                ..Default::default()
            },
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
            Heard::default(),
            &gaps,
            &taught,
        );
        assert_eq!(untried.verdict, Verdict::Untried, "{}", untried.note);
        assert!(untried.note.contains("Q967 teaches it"), "{}", untried.note);
        assert!(!untried.note.contains("closes it"), "{}", untried.note);
    }

    /// A session of this test's own standing in for a viewer, and the region
    /// socket it is connected to.
    ///
    /// Mirrors `tools/bot/src/scenario.rs`'s `loopback_session`: `Session::connect`
    /// binds a circuit and sends `UseCircuitCode` at the address it is handed, and
    /// nothing has to answer for that circuit to exist and to receive.
    async fn loopback() -> (Session, tokio::net::UdpSocket) {
        let region = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let session = Session::connect(
            region.local_addr().unwrap(),
            Agent {
                agent_id: Uuid::from_u128(1),
                session_id: Uuid::from_u128(2),
                circuit_code: 42,
            },
        )
        .await
        .unwrap();
        (session, region)
    }

    /// One full update for a prim that is **already in the region**, sent from the
    /// region's socket to a viewer's.
    async fn send_prim(
        region: &tokio::net::UdpSocket,
        peer: std::net::SocketAddr,
        local: u32,
        at: Vec3,
        sequence: u32,
    ) {
        let mut update = ObjectUpdate::default();
        update.object_data.push(block(
            world::PCODE_PRIM,
            local,
            Uuid::from_u128(u128::from(local)),
            0,
            at,
        ));
        let mut bytes = Vec::new();
        ferroan_protocol::build_packet(&update, sequence, true, false, &[], &mut bytes).unwrap();
        region.send_to(&bytes, peer).await.unwrap();
    }

    /// Drive `session` until a packet is waiting and hand it over.
    ///
    /// A loopback datagram is on the wire and not necessarily in the kernel's
    /// receive queue when `send_to` returns, so one slice can miss it. The loop is
    /// bounded and returns `None` rather than hanging, so a test that waits for a
    /// packet that never comes fails on its own assertion.
    async fn receive(session: &mut Session) -> Option<IncomingPacket> {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            session.drive(SLICE).await.unwrap();
            if let Some(packet) = session.poll_inbox() {
                return Some(packet);
            }
        }
        None
    }

    /// The request an arm put on the wire, read back off the region's own socket.
    ///
    /// The socket is not empty when an arm sends: [`loopback`] connects a session,
    /// and connecting sends `UseCircuitCode`, so the first datagram is that one and
    /// not the step's. Whatever else arrives first is read and dropped, and the whole
    /// wait is bounded -- an arm that sent nothing fails on the deadline rather than
    /// hanging the suite, which is the difference between a test that is red and one
    /// that never finishes.
    async fn request_of(region: &tokio::net::UdpSocket, want: MsgId) -> IncomingPacket {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let mut buf = [0u8; 8192];
            let left = deadline.saturating_duration_since(Instant::now());
            let (len, _) = tokio::time::timeout(left, region.recv_from(&mut buf))
                .await
                .unwrap_or_else(|_| panic!("no datagram of {want:?} on the region socket"))
                .unwrap_or_else(|error| panic!("the region socket failed: {error}"));
            let packet = parse_packet(&buf[..len]).expect("a datagram the bot sent parses");
            if packet.id == want {
                return packet;
            }
        }
    }

    /// Drive both circuits until the walk has recorded `count` prims.
    ///
    /// Every test below turns on a prim being recorded on a circuit *before* the
    /// request goes out, and a loopback datagram is not necessarily received when
    /// `send_to` returns. Waiting for the record is what keeps those tests from
    /// passing -- or failing -- for a reason of their own timing rather than for the
    /// defect they name.
    async fn until_recorded(
        owner: &mut Session,
        chat: &mut Session,
        built: &mut Built,
        count: usize,
    ) {
        for _ in 0..40 {
            if built.known.len() >= count {
                return;
            }
            drive_both(owner, chat, built, Duration::from_millis(50))
                .await
                .expect("neither circuit fails on a loopback");
        }
        panic!(
            "the region's update was never recorded: {} of {count} prims known",
            built.known.len()
        );
    }

    /// Poll both circuits for one step's answer, bounded, and say what the wait
    /// heard.
    ///
    /// [`wait_for_answer`] is the walk's own wait and it runs for
    /// [`crate::first_hour::STEP_WAIT`] of fifteen seconds when nothing answers,
    /// which is right for a walk and wrong for a test whose region stays silent:
    /// thirty-nine of them would hang the suite for ten minutes to reach the same
    /// assertion. The bound is generous enough for a loopback delivery and short
    /// enough that a test with nothing to wait for fails on its own assertion.
    ///
    /// Both circuits, and only the ones [`circuit_of`] allows, exactly as
    /// [`wait_for_answer`] does -- a test that polled one circuit would not be
    /// witnessing the door the walk uses.
    async fn waited(
        owner: &mut Session,
        chat: &mut Session,
        id: &str,
        seek: &Seek,
        built: &mut Built,
        slices: u32,
    ) -> Heard {
        let circuit = circuit_of(id);
        let mut heard = Heard::default();
        for _ in 0..slices {
            if circuit.permits(Where::Owner)
                && slice(owner, id, seek, built, Where::Owner, &mut heard).await
            {
                return heard;
            }
            if circuit.permits(Where::Chat)
                && slice(chat, id, seek, built, Where::Chat, &mut heard).await
            {
                return heard;
            }
        }
        heard
    }

    /// The smallest [`Harness`] [`knock`] can be called with.
    ///
    /// [`knock`] reads `harness.owner.principal_id` on every arm it reaches, and
    /// the copy arm goes no further than the circuit it is handed, so nothing here
    /// logs in: the login URI, the seed, the region's log and the ledger are never
    /// read. They are filled in because [`Harness`] has no `Default`.
    fn harness() -> Harness {
        let account = |first_name: &str, principal: u128| Account {
            first_name: first_name.to_string(),
            last_name: "Resident".to_string(),
            password: "fixture-password".to_string(),
            principal_id: Uuid::from_u128(principal),
        };
        Harness {
            login_uri: String::new(),
            region_id: Uuid::from_u128(0x922),
            owner: account("First", 0xA1),
            chat: account("Chat", 0xB5),
            texture: Vec::new(),
            library_texture: Uuid::from_u128(2),
            http_trace: crate::trace::HttpTrace::new(),
            region_log: std::path::PathBuf::from("region.log"),
            require_logout_reply: false,
            neighbour: None,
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

    /// The [`Context`] a [`knock`] test hands the walk.
    ///
    /// Every step these tests knock on decides its row from the circuit and not from
    /// a capability, so both lists are empty on purpose: reading the shipped
    /// fixtures here would make a test's verdict depend on a file another item
    /// edits, and the two lists are held to each other by
    /// [`read_untried_reaches_the_shipped_list`] instead. The root is the nil id,
    /// which no step under test asks for.
    ///
    /// The client is real and points at nothing. A test that reaches a fetch fails on
    /// the connection rather than passing quietly on an empty list, which is the
    /// difference between a red test and a vacuous one.
    fn knock_context() -> Context {
        Context {
            gaps: Vec::new(),
            untried: Vec::new(),
            http: reqwest::Client::builder()
                .build()
                .expect("a client builds without contacting anything"),
            root: Uuid::nil(),
        }
    }

    /// A prim the region reported before the build went out is not the box the
    /// build rezzed, however exactly it sits at the place the box was sent to.
    ///
    /// The reviewer replayed the reference capture's box update at the build
    /// position through the lead's observation code and got its old local id back
    /// as the newly built box. Neither replay needed a new prim: only the account
    /// in front of the walk recorded object ids, so a prim first seen by the lead or
    /// by an ordinary reply was unrecorded and every object step read it as new.
    #[tokio::test]
    async fn an_existing_prim_at_the_build_place_is_not_the_build() {
        let (mut owner, region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let peer = owner.local_addr().unwrap();
        let placed = HERE + Vec3::Y * 2.0;
        let mut built = Built::default();

        // The region reports a prim that is already there -- the way it reports
        // every prim in the region -- and the lead records it.
        send_prim(&region, peer, 4, placed, 1).await;
        until_recorded(&mut owner, &mut chat, &mut built, 1).await;

        // The build step's wait then sees that same prim reported again, at the
        // place the box was sent to.
        send_prim(&region, peer, 4, placed, 2).await;
        let packet = receive(&mut owner).await.expect("the update arrives");
        assert!(
            built_in(&mut built, &packet, placed).is_none(),
            "the region reported this prim before the build went out, so its local id is not the box the build rezzed"
        );
    }

    /// The same prim replayed at the place the copy asks for is not a copy, and the
    /// row is silence rather than a PASS.
    ///
    /// The place is one the walk would have drawn, so the test does not rest on a
    /// coordinate the walk no longer uses; the prim the region reported there is
    /// still the prim it reported there.
    #[tokio::test]
    async fn an_existing_prim_at_the_copy_place_is_not_the_copy() {
        let (mut owner, region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let peer = owner.local_addr().unwrap();
        let mut draws = Draws::new(0x922);
        let copied = draws.draw(&BTreeMap::new()).expect("the area is free");
        let mut built = Built::default();

        send_prim(&region, peer, 5, copied, 1).await;
        until_recorded(&mut owner, &mut chat, &mut built, 1).await;

        // The copy step's wait, fed the same prim again. `slice` returns on the
        // first answer it finds, so it is called until the wait has either answered
        // or drained what is waiting; the bound is generous and the assertion below
        // is what fails.
        send_prim(&region, peer, 5, copied, 2).await;
        let mut heard = Heard::default();
        for _ in 0..40 {
            if slice(
                &mut owner,
                "copy-object",
                &Seek::NewPrim { at: copied },
                &mut built,
                Where::Either,
                &mut heard,
            )
            .await
            {
                break;
            }
        }
        assert!(
            heard.error.is_none(),
            "the wait failed on its own circuit rather than staying silent: {}",
            heard.error.unwrap_or_default()
        );
        let (verdict, note) = resolve(&heard);
        assert!(
            heard.answer.is_none() && verdict == Verdict::Missing,
            "the region reported a prim that was already there and the copy read it as its own: {note}"
        );
    }

    /// A prim an ordinary reply records is recorded, and a later object step does
    /// not read its next update as new.
    ///
    /// A step's wait reads a circuit for its own answer and records every prim on
    /// the way, so the lead is not the only place a prim enters [`Built::known`].
    /// This drives a chat's wait -- a step whose answer has nothing to do with
    /// prims -- and leaves [`drive_both`] out of it entirely.
    #[tokio::test]
    async fn an_ordinary_reply_records_the_prims_it_sees() {
        let (mut owner, region) = loopback().await;
        let peer = owner.local_addr().unwrap();
        let mut built = Built::default();
        let seek = Seek::Chat {
            who: Uuid::from_u128(1),
            text: CHAT_TEXT,
        };

        // A step's wait, fed a prim update the region had not sent before. The wait
        // is not answered by it whatever the message number, and recording it is
        // the point.
        send_prim(&region, peer, 8, HERE, 1).await;
        let mut heard = Heard::default();
        for _ in 0..40 {
            if !built.known.is_empty() {
                break;
            }
            slice(
                &mut owner,
                "chat",
                &seek,
                &mut built,
                Where::Either,
                &mut heard,
            )
            .await;
        }
        assert_eq!(
            built.known.len(),
            1,
            "the wait recorded the prim it saw and not only the walker"
        );
        assert!(
            heard.answer.is_none(),
            "a prim update answered a chat: {}",
            resolve(&heard).1
        );

        // The build step then sees that same prim at the place the box goes.
        let placed = HERE + Vec3::Y * 2.0;
        send_prim(&region, peer, 8, placed, 2).await;
        let packet = receive(&mut owner).await.expect("the update arrives");
        assert!(
            built_in(&mut built, &packet, placed).is_none(),
            "the wait recorded this prim, so its local id is not the box the build rezzed"
        );
    }

    /// A prim the region has **not** reported before still answers, through the
    /// same reads and at the same place.
    ///
    /// The tests above would also pass on a walk that recorded everything it ever
    /// saw and so could never answer an object step. This is the other half:
    /// one unrelated prim is recorded by the lead, and the prim the build rezzes
    /// afterwards is still its answer.
    #[tokio::test]
    async fn a_prim_the_region_has_not_reported_still_answers() {
        let (mut owner, region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let peer = owner.local_addr().unwrap();
        let placed = HERE + Vec3::Y * 2.0;
        let mut built = Built::default();

        send_prim(&region, peer, 6, HERE - Vec3::X * 8.0, 1).await;
        until_recorded(&mut owner, &mut chat, &mut built, 1).await;
        assert_eq!(
            built.known.len(),
            1,
            "the lead recorded the unrelated prim and nothing else"
        );

        send_prim(&region, peer, 7, placed, 2).await;
        let packet = receive(&mut owner).await.expect("the update arrives");
        let rezzed = built_in(&mut built, &packet, placed)
            .expect("a prim the region had not reported before is the box the build rezzed");
        assert_eq!(
            rezzed.local, 7,
            "the prim the build accepted is not the one the region reported"
        );
        assert!(
            built.known.contains(&Uuid::from_u128(7)),
            "the prim the build accepted is recorded, so the same update arriving twice in one wait answers once"
        );
        assert_eq!(
            built.places.len(),
            2,
            "the prim the build accepted is recorded as a place too, so no later draw can land on it"
        );
    }

    /// An older update for a prim at the place the copy step used to ask for waits
    /// in the observer's socket until after the request has gone out, and the region
    /// then stays silent: no PASS.
    ///
    /// This is the review's replay of the copy's FIX, kept and turned round. The
    /// replay sent a standing prim's update to the observer's circuit directly
    /// before the copy request with no pause, drove nothing on that circuit in
    /// between, and had the region send nothing after the request. The copy asked
    /// for the same fixed coordinate on every run, read that packet as its own
    /// answer, and recorded PASS on a region that had said nothing.
    ///
    /// Nothing here accounts for the packet before the request: the account is gone,
    /// and the brief forbids putting another drain or check in its place. The draw
    /// is what closes it. The copy asks for a place [`CLEAR`] from every prim the
    /// region has reported and from every place this run has already drawn, so the
    /// packet at the old fixed place is not an answer to the request that went out;
    /// [`new_prim_read`] reads it as a new prim at another place, which
    /// [`Read::Wrong`] keeps out of the verdict and which the note below witnesses.
    ///
    /// Red with the old design twice over. The copy would have asked for
    /// [`OLD_COPY_PLACE`] and this packet would have answered it, so the assertion
    /// that no answer arrived would have failed; and the assertion that the drawn
    /// place stands [`CLEAR`] from the old one would have read one coordinate
    /// against itself.
    #[tokio::test]
    async fn an_older_update_in_the_observer_socket_is_not_the_copy() {
        let (mut owner, _silent) = loopback().await;
        let (mut chat, region) = loopback().await;
        let peer = chat.local_addr().unwrap();
        let standing = 9u32;
        let mut built = Built {
            first: Some(Rezzed {
                full: Uuid::nil(),
                local: 4,
                at: HERE + Vec3::Y * 2.0,
            }),
            ..Default::default()
        };
        let mut draws = Draws::new(seed_clear_of(OLD_COPY_PLACE));

        // The older update, sent to the observer's circuit and left there: nothing
        // drives that circuit between this send and the request, so the datagram is
        // in the kernel's receive queue and in no inbox.
        send_prim(&region, peer, standing, OLD_COPY_PLACE, 1).await;
        owner
            .drive(SLICE)
            .await
            .expect("a loopback circuit does not fail");
        assert_eq!(
            chat.received(),
            0,
            "the observer's circuit read the packet before the request went out, so the test no longer holds the review's shape"
        );
        assert!(
            built.places.is_empty() && built.known.is_empty(),
            "the standing prim was recorded before the request, so neither the draw nor the read below is the one the review replayed"
        );

        let step = crate::first_hour::Step::find("copy-object").expect("the walk knocks on it");
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let knocked = knock(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await;
        let asked = match &knocked {
            Knock::Sent(Seek::NewPrim { at }) => *at,
            _ => panic!("the copy step did not send its request"),
        };
        // The request is out and the older update is still unread. Nothing drove the
        // observer's circuit between the send above and this point, so the datagram
        // sits in the kernel's receive queue and in no inbox: this is the review's
        // shape, and the assertion above witnesses only the moment before the knock.
        assert_eq!(
            chat.received(),
            0,
            "the observer's circuit read the older update before or during the request, so the test no longer holds the review's shape"
        );
        assert!(
            (asked - OLD_COPY_PLACE).length_squared() > CLEAR_SQUARED,
            "the copy asked for a place within three placement tolerances of the old fixed place, so the older update sitting at it is its answer: {asked:?}"
        );

        // The region sends nothing after the request. Both circuits are polled, as
        // [`wait_for_answer`] polls them for a step whose [`circuit_of`] is
        // [`Where::Either`], and the bound is the one [`waited`] gives so that a test
        // with nothing to wait for fails on its own assertion rather than on
        // `STEP_WAIT`.
        let heard = waited(
            &mut owner,
            &mut chat,
            "copy-object",
            &Seek::NewPrim { at: asked },
            &mut built,
            10,
        )
        .await;
        assert!(
            heard.error.is_none(),
            "the copy's wait failed on its own circuit rather than staying silent: {}",
            heard.error.unwrap_or_default()
        );
        let (_, note) = resolve(&heard);
        assert!(
            heard.answer.is_none(),
            "the silent copy recorded PASS on an update the region sent before the request: {note}"
        );
        assert!(
            note.contains("a new prim at another place"),
            "the wait did not read the older update and refuse it for the reason the draw gives, so the assertion above could hold on a packet that never arrived: {note}"
        );
    }

    /// A full set still sends the copy's request, and a region that stays silent
    /// after it is still not a PASS.
    ///
    /// This is the regression at the review's `:3931` turned round. It used to
    /// require the refusal: the head of [`knock`] asked `object_step_unready` once
    /// and a walk at the bound of distinct prim ids was not knocked on at all, so a
    /// full set made the copy FAIL before the region had a chance to answer. Under
    /// the ruling the bounded set serves the message *"a new prim at another place"*
    /// and nothing else, so the step sends its request whatever the set says and the
    /// verdict is the region's to earn.
    ///
    /// The standing prim's id is past the bound on purpose. One inside it would be
    /// in [`Built::known`], [`new_prim_read`] would skip it as an old prim, and the
    /// row below would be MISSING for a reason that has nothing to do with the
    /// set being full -- which is the shape that made the old regression look
    /// satisfied.
    ///
    /// Red with the old design on the second assertion: a walk at the bound was not
    /// knocked on, so `knock` returned [`Knock::Unready`] and the match panicked.
    #[tokio::test]
    async fn a_full_set_still_sends_its_request_and_silence_is_not_a_pass() {
        let (mut owner, _silent) = loopback().await;
        let (mut chat, region) = loopback().await;
        let peer = chat.local_addr().unwrap();
        let bound = bound_prims();
        let mut built = Built {
            first: Some(Rezzed {
                full: Uuid::nil(),
                local: 4,
                at: HERE + Vec3::Y * 2.0,
            }),
            known: (1..=u128::from(bound)).map(Uuid::from_u128).collect(),
            exhausted: true,
            ..Default::default()
        };
        let mut draws = Draws::new(seed_clear_of(OLD_COPY_PLACE));

        // An older update for a prim at the place the copy used to ask for, sent to
        // the observer's circuit and left in its receive queue.
        send_prim(&region, peer, bound + 9, OLD_COPY_PLACE, 1).await;
        owner
            .drive(SLICE)
            .await
            .expect("a loopback circuit does not fail");
        assert_eq!(
            chat.received(),
            0,
            "the observer's circuit read the packet before the request went out"
        );

        let step = crate::first_hour::Step::find("copy-object").expect("the walk knocks on it");
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let knocked = knock(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await;
        let asked = match &knocked {
            Knock::Sent(Seek::NewPrim { at }) => *at,
            Knock::Unready(how) => panic!(
                "the copy step was not knocked on with the set full: {how}. A full set serves the \"new prim at another place\" message and nothing else; it does not stop the step sending its request"
            ),
            _ => panic!("the copy step did not send its request"),
        };
        // As in the test above: the request is out and the standing prim's update is
        // still unread, so what the wait below reads is a packet that arrived before
        // the request and not one the region sent in answer to it.
        assert_eq!(
            chat.received(),
            0,
            "the observer's circuit read the older update before or during the request, so the full set is not the only reason the row is not a PASS"
        );
        assert!(
            (asked - OLD_COPY_PLACE).length_squared() > CLEAR_SQUARED,
            "the copy asked for a place within three placement tolerances of the old fixed place: {asked:?}"
        );
        assert!(
            built.exhausted,
            "the walk was not marked exhausted, so the set was not full when the step was knocked on"
        );

        // The region sends nothing after the request.
        let heard = waited(
            &mut owner,
            &mut chat,
            "copy-object",
            &Seek::NewPrim { at: asked },
            &mut built,
            10,
        )
        .await;
        assert!(
            heard.error.is_none(),
            "the copy's wait failed on its own circuit rather than staying silent: {}",
            heard.error.unwrap_or_default()
        );
        let (_, note) = resolve(&heard);
        assert!(
            heard.answer.is_none(),
            "the silent copy recorded PASS on an update the region sent before the request: {note}"
        );
        assert!(
            note.contains("a new prim at another place"),
            "the wait did not read the older update and refuse it for the reason the set gives: {note}"
        );
    }

    /// A full set and a genuine answer at the drawn place: PASS.
    ///
    /// The other half of the ruling, and the one that stops the test above from
    /// being satisfied by a walk that can never answer an object step. The set is
    /// full and exhausted, the region answers the request with a prim it has never
    /// reported, at the place the step just drew -- and the row is a PASS. An answer
    /// is the region's to give and the bound is not the thing that withholds it.
    #[tokio::test]
    async fn a_full_set_and_a_genuine_answer_at_the_drawn_place_pass() {
        let (mut owner, _silent) = loopback().await;
        let (mut chat, region) = loopback().await;
        let peer = chat.local_addr().unwrap();
        let bound = bound_prims();
        let mut built = Built {
            first: Some(Rezzed {
                full: Uuid::nil(),
                local: 4,
                at: HERE + Vec3::Y * 2.0,
            }),
            known: (1..=u128::from(bound)).map(Uuid::from_u128).collect(),
            exhausted: true,
            ..Default::default()
        };
        let mut draws = Draws::new(0x922);

        let step = crate::first_hour::Step::find("copy-object").expect("the walk knocks on it");
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let knocked = knock(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await;
        let asked = match &knocked {
            Knock::Sent(Seek::NewPrim { at }) => *at,
            Knock::Unready(how) => {
                panic!("the copy step was not knocked on with the set full: {how}")
            }
            _ => panic!("the copy step did not send its request"),
        };

        // The answer, after the request: a prim the region has never reported, at
        // the place just drawn. Its id is past the bound for the reason the test
        // above gives, and the local id the region allocates is past it too.
        send_prim(&region, peer, bound + 12, asked, 2).await;
        let heard = waited(
            &mut owner,
            &mut chat,
            "copy-object",
            &Seek::NewPrim { at: asked },
            &mut built,
            40,
        )
        .await;
        assert!(
            heard.error.is_none(),
            "the copy's wait failed on its own circuit: {}",
            heard.error.unwrap_or_default()
        );
        let (verdict, note) = resolve(&heard);
        assert_eq!(
            verdict,
            Verdict::Pass,
            "the region answered the copy at the place it drew and the row was not a PASS: {note}"
        );
        assert!(note.contains("ObjectUpdate"), "{}", note);
    }

    /// The take's own wait is the step's wait, and the number it finds is what the
    /// rez step asks for by.
    ///
    /// The create is on the wire before [`knock`] runs because this step's wait is
    /// inside the arm and not behind it -- the reason `built_local` exists -- and
    /// a loopback datagram is not necessarily in the kernel's queue when `send_to`
    /// returns. The packet's own fields are measured in
    /// `first_hour_objects::tests::the_take_asks_for_a_take_of_one_object`, which
    /// hands `take` a local id of its own choosing; what is measured here is the
    /// join, and it is measured on the wire rather than on the [`Knock::Heard`] the
    /// arm returns: the `DeRezObject` that went out names the prim the build rezzed
    /// and asks for a take and not for a take copy. Pre-planting the create is what
    /// lets the arm's own wait be measured at all, and it is also what made this
    /// test blind -- the planted create answers a take that named any local id, or
    /// that never went out, so the request is now read back off the region's socket.
    #[tokio::test]
    async fn the_take_step_answers_with_an_item_and_leaves_it_for_the_rez() {
        let (mut owner, region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let peer = owner.local_addr().unwrap();
        let harness = harness();
        let item = Uuid::from_u128(0x17);
        // The prim the build rezzed, whose local id the take has to name.
        let local = 4u32;
        let mut built = Built {
            first: Some(Rezzed {
                full: Uuid::nil(),
                local,
                at: HERE + Vec3::Y * 2.0,
            }),
            ..Default::default()
        };
        let mut draws = Draws::new(0x935);

        // The region's answer to a take: a create addressed to the walker that
        // numbers an item, which is the whole of what `take_read` reads.
        let mut create = UpdateCreateInventoryItem::default();
        create.agent_data.agent_id = harness.owner.principal_id;
        create
            .inventory_data
            .push(update_create_inventory_item::InventoryData {
                item_id: item,
                ..Default::default()
            });
        let mut bytes = Vec::new();
        ferroan_protocol::build_packet(&create, 1, true, false, &[], &mut bytes).unwrap();
        region.send_to(&bytes, peer).await.unwrap();

        let step = crate::first_hour::Step::find("take-object").expect("the walk knocks on it");
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        match knock(
            &harness, &mut owner, &mut chat, step, &context, &mut built, &mut draws, &q937,
        )
        .await
        {
            Knock::Heard(heard) => {
                let (verdict, note) = resolve(&heard);
                assert_eq!(
                    verdict,
                    Verdict::Pass,
                    "the region numbered an item for the walker and the row was not a PASS: {note}"
                );
                assert!(
                    note.contains("UpdateCreateInventoryItem"),
                    "the note does not name what answered: {note}"
                );
            }
            Knock::Unready(how) => panic!("the take step was not knocked on: {how}"),
            Knock::Sent(_) | Knock::Untried(_) | Knock::Refused(_) | Knock::Fetched(_) => {
                panic!("the take step did not run its own wait")
            }
        }
        assert_eq!(
            built.taken,
            Some(item),
            "the item the region numbered did not reach the state the rez step reads"
        );

        let agent = owner.agent();
        let request = request_of(&region, DeRezObject::ID).await;
        let de_rez: DeRezObject = request
            .decode()
            .expect("the request the arm sent is a DeRezObject");
        assert_eq!(
            de_rez.agent_block.destination, 4,
            "not `DeRezAction.Take` (IScene.cs 47-55 at Pin10 7dbaf74dd6): a take copy \
             leaves the object standing and sends no KillObject"
        );
        assert_eq!(de_rez.agent_block.packet_count, 1);
        assert_eq!(
            de_rez.object_data.len(),
            1,
            "the take named other than the one object the build rezzed"
        );
        assert_eq!(
            de_rez.object_data[0].object_local_id, local,
            "the take did not name the prim the build rezzed"
        );
        assert_eq!(de_rez.agent_data.agent_id, agent.agent_id);
        assert_eq!(de_rez.agent_data.session_id, agent.session_id);
    }

    /// A create addressed to another agent is a wrong answer and not this step's,
    /// and a real one after it still answers.
    ///
    /// The same walk, the same wait and the same packet with one field changed:
    /// `SendInventoryItemCreateUpdate` writes the recipient's own id into
    /// `AgentData.AgentID` (`LLClientView.cs` 2878 at Pin10 `7dbaf74dd6`), so a
    /// create on the walker's circuit that names another agent was written wrong by
    /// the region. The stray must be recorded and must not answer; the create after
    /// it must, and must leave its item behind. That is [`Heard::wrong`]'s whole
    /// job -- "a later answer wins over it, so a region that sends a stray packet
    /// before the real one still records PASS" -- measured on the one step whose
    /// wait is its own.
    ///
    /// The stray alone is measured in
    /// `first_hour_objects::tests::a_create_for_another_agent_is_wrong`, and it is
    /// not repeated here because this step's wait runs for fifteen seconds when
    /// nothing answers, which is right for a walk and wrong for a test whose region
    /// stays silent -- the reason [`waited`] exists.
    #[tokio::test]
    async fn a_take_answered_for_another_agent_is_not_the_takers() {
        let (mut owner, region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let peer = owner.local_addr().unwrap();
        let harness = harness();
        let item = Uuid::from_u128(0x17);
        let mut built = Built {
            first: Some(Rezzed {
                full: Uuid::nil(),
                local: 4,
                at: HERE + Vec3::Y * 2.0,
            }),
            ..Default::default()
        };
        let mut draws = Draws::new(0x935);

        // The stray first and the answer after it, in that order on the wire.
        let mut stray = UpdateCreateInventoryItem::default();
        stray.agent_data.agent_id = harness.chat.principal_id;
        stray
            .inventory_data
            .push(update_create_inventory_item::InventoryData {
                item_id: Uuid::from_u128(0x18),
                ..Default::default()
            });
        let mut bytes = Vec::new();
        ferroan_protocol::build_packet(&stray, 1, true, false, &[], &mut bytes).unwrap();
        region.send_to(&bytes, peer).await.unwrap();
        let mut create = UpdateCreateInventoryItem::default();
        create.agent_data.agent_id = harness.owner.principal_id;
        create
            .inventory_data
            .push(update_create_inventory_item::InventoryData {
                item_id: item,
                ..Default::default()
            });
        let mut bytes = Vec::new();
        ferroan_protocol::build_packet(&create, 2, true, false, &[], &mut bytes).unwrap();
        region.send_to(&bytes, peer).await.unwrap();

        let step = crate::first_hour::Step::find("take-object").expect("the walk knocks on it");
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        match knock(
            &harness, &mut owner, &mut chat, step, &context, &mut built, &mut draws, &q937,
        )
        .await
        {
            Knock::Heard(heard) => {
                assert!(
                    heard.wrong.is_some(),
                    "the region answered wrongly and the row does not say so"
                );
                let (verdict, note) = resolve(&heard);
                assert_eq!(
                    verdict,
                    Verdict::Pass,
                    "a stray before the real answer lost the row: {note}"
                );
            }
            Knock::Unready(how) => panic!("the take step was not knocked on: {how}"),
            Knock::Sent(_) | Knock::Untried(_) | Knock::Refused(_) | Knock::Fetched(_) => {
                panic!("the take step did not run its own wait")
            }
        }
        assert_eq!(
            built.taken,
            Some(item),
            "the item after the stray did not reach the state the rez step reads"
        );
    }

    /// The rez step asks for the item the take numbered, at a place it drew.
    ///
    /// The arm's own fields are measured in
    /// `first_hour_objects::tests::the_rez_asks_for_the_item_at_the_place_drawn`,
    /// which hands `rez_object` an id and a place of its own choosing. What is
    /// measured here is the join, and it is measured on the wire rather than on the
    /// [`Knock::Sent`] the arm returns: the request that went out carries the id the
    /// take numbered and the place this step drew. Watching only for a `Sent` left
    /// the whole crate green with a made-up id in place of the take's, which is the
    /// one fact the two steps exist for -- an arm that asked for an item nothing
    /// numbered would be refused at `InventoryAccessModule.RezObject` and the walk
    /// would record a MISSING for a packet the region never had anything to answer.
    #[tokio::test]
    async fn the_rez_step_asks_for_the_item_the_take_numbered() {
        let (mut owner, region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        // Written here and not read back out of `built` alone, so that an arm which
        // overwrote the state could not answer for itself.
        let numbered = Uuid::from_u128(0x17);
        let mut built = Built {
            taken: Some(numbered),
            ..Default::default()
        };
        let mut draws = Draws::new(0x935);
        let step = crate::first_hour::Step::find("rez-object").expect("the walk knocks on it");
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let at = match knock(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await
        {
            Knock::Sent(Seek::NewPrim { at }) => at,
            Knock::Sent(_) => panic!("the rez step asked for something other than a new prim"),
            Knock::Unready(how) => panic!("the rez step was not knocked on: {how}"),
            Knock::Heard(_) | Knock::Untried(_) | Knock::Refused(_) | Knock::Fetched(_) => {
                panic!("the rez step did not send a request")
            }
        };
        assert_ne!(at, Vec3::ZERO, "the rez step asked for no place at all");
        assert_eq!(
            built.taken,
            Some(numbered),
            "the arm did not leave the take's item where the walk reads it"
        );
        // The place came out of this step's own draw and not out of anything the
        // state already held: one candidate drawn, and the one the wait looks for.
        assert_eq!(
            draws.drawn,
            vec![at],
            "the place on the wire is not the place this step drew"
        );

        let agent = owner.agent();
        let request = request_of(&region, RezObject::ID).await;
        let rez: RezObject = request
            .decode()
            .expect("the request the arm sent is a RezObject");
        assert_eq!(
            rez.inventory_data.item_id, numbered,
            "the rez asked for an item the take never numbered"
        );
        assert_eq!(
            rez.rez_data.ray_end, at,
            "the rez asked for a place other than the one its own Seek carries"
        );
        assert_eq!(
            rez.rez_data.ray_start, at,
            "the ray does not start where the walk drew"
        );
        assert!(
            rez.rez_data.ray_end_is_intersection,
            "the prim would land where the region decided and not where the walk drew"
        );
        assert_eq!(rez.agent_data.agent_id, agent.agent_id);
        assert_eq!(rez.agent_data.session_id, agent.session_id);
    }

    /// An object step with nothing to act on sends nothing, and that is a FAIL of
    /// the walk's own and not a MISSING of the region's.
    ///
    /// Both empty hands are measured here rather than reasoned about: the take with
    /// no prim from the build, and the rez with no item from the take. Neither
    /// sends a packet, so neither has an answer to be missing -- which is the whole
    /// difference [`Knock::Unready`] exists to keep, and `row_of` reads it as a
    /// [`Verdict::Fail`] in `a_step_the_walk_never_sent_is_a_fail_and_not_a_missing`.
    #[tokio::test]
    async fn an_object_step_with_nothing_to_act_on_sends_no_packet() {
        let (mut owner, _region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut built = Built::default();
        let mut draws = Draws::new(0x935);
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        for id in ["take-object", "rez-object"] {
            let step = crate::first_hour::Step::find(id).expect("the walk knocks on it");
            match knock(
                &harness(),
                &mut owner,
                &mut chat,
                step,
                &context,
                &mut built,
                &mut draws,
                &q937,
            )
            .await
            {
                Knock::Unready(how) => assert!(
                    !how.is_empty(),
                    "{id} sent nothing and named no reason for it"
                ),
                Knock::Sent(_)
                | Knock::Heard(_)
                | Knock::Untried(_)
                | Knock::Refused(_)
                | Knock::Fetched(_) => {
                    panic!("{id} sent a packet with nothing to act on")
                }
            }
        }
    }

    /// The inventory family's six guards, each read off an empty hand.
    ///
    /// [`an_object_step_with_nothing_to_act_on_sends_no_packet`] is the same
    /// measurement over the two object steps whose predecessor left nothing, and
    /// this is the six of the inventory family that act on something an earlier
    /// step made. The chain lives in [`Built`], so an empty `Built` is the state
    /// every one of them arrives in when the step in front of it failed.
    ///
    /// **This test did not exist and its absence is the reason it is here.** Every
    /// `knock` test in this module drove an object step, so dropping a guard below
    /// or turning its [`Knock::Unready`] into a [`Knock::Sent`] left the whole
    /// crate green -- and a walk that sent `CreateNewInventoryItem` into a folder
    /// it had never made would have recorded a [`Verdict::Missing`] of the region's
    /// for this bot's own empty hand, which is the one confusion the variant exists
    /// to prevent.
    ///
    /// `create-folder` is not in the list and its absence is the point rather than
    /// an omission: it is the chain head, it chooses its own folder id instead of
    /// waiting for one from the region (`LLClientView.cs` 10372-10379 at Pin10
    /// `7dbaf74dd6` raises `FolderData.FolderID` unchanged and
    /// `Scene.PacketHandlers.cs` 639-650 builds the folder from it), so there is no
    /// guard for it to lose. `open-object-contents` and `select-land` are in
    /// [`an_inventory_door_with_no_free_place_sends_nothing_and_says_why`] and
    /// [`the_contents_door_asks_about_the_prims_own_stand`], because what those two
    /// wait on is a place and a prim and not a predecessor.
    #[tokio::test]
    async fn an_inventory_step_with_nothing_to_act_on_sends_no_packet() {
        let (mut owner, _region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut built = Built::default();
        let mut draws = Draws::new(0x967);
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        for id in [
            "create-notecard",
            "create-script",
            "rename-item",
            "copy-item",
            "move-item",
            "delete-item",
        ] {
            let step = crate::first_hour::Step::find(id).expect("the walk knocks on it");
            match knock(
                &harness(),
                &mut owner,
                &mut chat,
                step,
                &context,
                &mut built,
                &mut draws,
                &q937,
            )
            .await
            {
                Knock::Unready(how) => assert!(
                    !how.is_empty(),
                    "{id} sent nothing and named no reason for it"
                ),
                Knock::Sent(_)
                | Knock::Heard(_)
                | Knock::Untried(_)
                | Knock::Refused(_)
                | Knock::Fetched(_) => {
                    panic!("{id} sent a packet with nothing to act on")
                }
            }
        }
        // Nothing in the hand was consumed on the way to the refusal, so a walk
        // arriving here twice -- as the compare's two legs do on one recording --
        // arrives in the same state both times.
        assert!(built.folder.is_none(), "a refused arm made a folder");
        assert!(built.notecard.is_none(), "a refused arm made a notecard");
        assert!(built.script.is_none(), "a refused arm made a script");
        assert!(built.copy.is_none(), "a refused arm made a copy");
    }

    /// The bound of distinct prim ids, read from the one place it is written.
    ///
    /// Both full-set tests build their set from this rather than from a number of
    /// their own, so neither can drift from `edit-transform`'s charge and neither
    /// can pass by being one prim short of full.
    fn bound_prims() -> u32 {
        u32::try_from(crate::scenario::edit_transform::KNOWN_PRIMS).expect("the bound fits a u32")
    }

    /// The bound is the one `edit-transform` charges, it is reached rather than
    /// carried on past, the build's own accept is charged to it too, and the places
    /// a draw is measured against never grow past the set beside them.
    ///
    /// This does not measure `ferroan-diag`'s refusal counter, for the reason
    /// `edit_transform`'s own bound test gives: the counter is process-global,
    /// libtest runs a crate's tests on several threads, and that test reads deltas
    /// of this same id. The once-only reporting is `note_objects`'s, which that
    /// test measures; what is measured here is that `fill_known` stops calling
    /// it, which is the `exhausted` guard and nothing else.
    ///
    /// What this test no longer asks is whether an object step is knocked on. The
    /// set's whole remaining work is to tell a prim the region has reported from one
    /// it has not, and a walk at the bound still draws, still sends and can still
    /// PASS: the two full-set tests above are that half. The refusal this test used
    /// to require of the three object steps is gone with `object_step_unready`, and
    /// with it the claim that a full set stops the walk working.
    #[test]
    fn a_walk_at_its_prim_bound_stops_recording_and_says_so() {
        // A driver of this id's counter, so it takes the guard and keeps out of
        // `edit_transform`'s delta bracket. What is measured here is not the
        // refusal; the guard is what stops the measurement reaching that test.
        let _bound = crate::scenario::bound_guard();
        let bound = usize::try_from(crate::scenario::edit_transform::KNOWN_PRIMS)
            .expect("the bound fits a usize");

        // Places and the set grow together while the set is not full. A draw keeps
        // clear of `places` and of nothing else, so a place held for a prim the set
        // does not hold would be a place the walk could draw onto and then read its
        // own answer at.
        let mut growing = Built::default();
        let mut update = ObjectUpdate::default();
        update
            .object_data
            .push(block(world::PCODE_PRIM, 9, Uuid::from_u128(9), 0, HERE));
        update.object_data.push(block(
            world::PCODE_PRIM,
            10,
            Uuid::from_u128(10),
            0,
            HERE + Vec3::X * APART,
        ));
        note_known(&mut growing, &packet_of(ObjectUpdate::ID, &update));
        assert_eq!(growing.known.len(), 2, "the two prims were not recorded");
        assert_eq!(
            growing.places.len(),
            2,
            "the two prims the region reported are not the two places a draw keeps clear of"
        );

        // The bound is reached and not carried on past.
        let mut built = Built {
            known: (1..=bound as u128).map(Uuid::from_u128).collect(),
            exhausted: false,
            ..Default::default()
        };
        assert_eq!(built.known.len(), bound);
        assert!(built.places.is_empty());

        let mut update = ObjectUpdate::default();
        update.object_data.push(block(
            world::PCODE_PRIM,
            9,
            Uuid::from_u128(bound as u128 + 1),
            0,
            HERE,
        ));
        let packet = packet_of(ObjectUpdate::ID, &update);
        note_known(&mut built, &packet);
        assert!(
            built.exhausted,
            "the bound was reached and the walk went on recording as if it had not"
        );
        assert_eq!(
            built.known.len(),
            bound,
            "the prim the bound refused was added anyway"
        );
        assert!(
            built.places.is_empty(),
            "a place was held for a prim the bound refused"
        );

        // A second one changes nothing further: the set does not grow and the state
        // does not un-exhaust.
        note_known(&mut built, &packet);
        assert_eq!(built.known.len(), bound);
        assert!(built.exhausted);

        // The build's own accept is charged to the same bound, so the one place this
        // file records a prim outside a note cannot put the set a step past it
        // either. The answer still stands -- the region did answer this step's
        // request, and refusing to write the answer down does not unanswer the step
        // -- and what the bound costs is the state the steps behind it read.
        let mut full = Built {
            known: (1..=bound as u128).map(Uuid::from_u128).collect(),
            exhausted: false,
            ..Default::default()
        };
        let placed = HERE + Vec3::Y * 2.0;
        let mut update = ObjectUpdate::default();
        update.object_data.push(block(
            world::PCODE_PRIM,
            11,
            Uuid::from_u128(bound as u128 + 2),
            0,
            placed,
        ));
        let packet = packet_of(ObjectUpdate::ID, &update);
        let rezzed = built_in(&mut full, &packet, placed)
            .expect("the region answered the build, and that answer is not the bound's to refuse");
        assert_eq!(
            rezzed.local, 11,
            "the prim the build accepted is not the one the region reported"
        );
        assert!(
            full.exhausted,
            "the prim the build accepted was not reported as past the bound"
        );
        assert_eq!(
            full.known.len(),
            bound,
            "the prim the build accepted was added anyway"
        );
        assert!(
            full.places.is_empty(),
            "the prim the build accepted left a place behind for a set that refused it"
        );
    }

    /// A prim the region reports again at another place moves the obstacle with it,
    /// and a grid of prims reported outside and then onto the area refuses every
    /// draw.
    ///
    /// The review's first finding, replayed. It sent two full object updates per
    /// prim -- the first outside the placement area, the second at each point of
    /// [`dense_grid`] -- and seed 42 drew (131.86504, 124.55856, 24), a point the
    /// grid stands on. A list keeping only the first sighting of each id holds 289
    /// places forty metres out, the whole area reads as free, and the draw lands on
    /// a prim the region has reported. One place per prim, the latest, is what makes
    /// the second update count; the figure the review read is cited here and not
    /// copied into an assertion, because a drawn coordinate is the stream's and not
    /// the region's.
    #[test]
    fn a_prim_reported_again_at_another_place_moves_the_obstacle() {
        /// How many blocks one update carries. [`dense_grid`] is 289 places and a
        /// first try of this test put all of them into one update, which came back
        /// carrying 255 of them -- measured, not read off the codec -- so the
        /// packets are sized under that and not at the grid.
        const PER_UPDATE: usize = 200;

        let grid = dense_grid();
        let prims: Vec<(u32, Uuid, Vec3)> = keyed(&grid)
            .into_iter()
            .enumerate()
            .map(|(index, (id, at))| {
                (
                    u32::try_from(index).expect("a grid index fits a u32") + 1,
                    id,
                    at,
                )
            })
            .collect();
        let outside = HERE + Vec3::X * 40.0;
        let mut built = Built::default();

        // Every prim outside the area the draws ask in, so the area reads as free
        // and a draw does succeed before anything moves into it.
        for chunk in prims.chunks(PER_UPDATE) {
            let mut update = ObjectUpdate::default();
            for (local, id, _) in chunk {
                update
                    .object_data
                    .push(block(world::PCODE_PRIM, *local, *id, 0, outside));
            }
            note_known(&mut built, &packet_of(ObjectUpdate::ID, &update));
        }
        assert_eq!(
            built.known.len(),
            grid.len(),
            "the first report of each prim was not recorded"
        );
        assert_eq!(
            built.places.len(),
            grid.len(),
            "the first report of each prim left no place for a draw to keep clear of"
        );
        let mut draws = Draws::new(42);
        assert!(
            draws.draw(&built.places).is_some(),
            "an area with nothing in it refused a draw, so the refusal below proves nothing"
        );

        // Every prim again, one per point of the covering grid.
        for chunk in prims.chunks(PER_UPDATE) {
            let mut update = ObjectUpdate::default();
            for (local, id, at) in chunk {
                update
                    .object_data
                    .push(block(world::PCODE_PRIM, *local, *id, 0, *at));
            }
            note_known(&mut built, &packet_of(ObjectUpdate::ID, &update));
        }

        assert_eq!(
            built.known.len(),
            grid.len(),
            "the second report of a prim the walk already knew added an identity"
        );
        assert_eq!(
            built.places.len(),
            grid.len(),
            "the second report of a prim the walk already knew added a place beside the first"
        );
        for (_, id, at) in &prims {
            assert_eq!(
                built.places.get(id),
                Some(at),
                "the prim the region last reported at {at:?} is not held there"
            );
        }
        assert!(draws.draw(&built.places).is_none(), "{}", NO_PLACE_DRAWN);
    }

    /// Crossing the prim bound with two new prims and one free slot keeps the place
    /// of the prim the set admitted and drops the place of the one it refused.
    ///
    /// The review's second finding. [`super::edit_transform::note_objects`] admits
    /// prims in order and stops at the first refusal, so an update carrying two new
    /// prims with one slot free admits the first and refuses the second; taking
    /// every place that call pushed back with the refusal lost the admitted prim's
    /// place with it, and the next draw was free to land on the prim the walk had
    /// just accepted and was still waiting on.
    #[test]
    fn crossing_the_prim_bound_keeps_the_accepted_prims_place() {
        // The second driver of this id's counter, and the one this round added. It
        // crosses the bound on purpose, so the refusal it records is the thing
        // under test and cannot be avoided; the guard is what keeps it out of
        // `edit_transform`'s delta bracket.
        let _bound = crate::scenario::bound_guard();
        let bound =
            usize::try_from(crate::scenario::edit_transform::KNOWN_PRIMS).expect("it fits a usize");
        let mut built = Built {
            known: (1..bound as u128).map(Uuid::from_u128).collect(),
            ..Default::default()
        };
        assert_eq!(
            built.known.len(),
            bound - 1,
            "the set was not one identity short of the bound"
        );

        // The last free identity takes the first prim and the bound refuses the
        // second, which is the half-way case the finding names.
        let accepted = Uuid::from_u128(bound as u128);
        let refused = Uuid::from_u128(bound as u128 + 1);
        let at_accepted = HERE + Vec3::X * APART;
        let at_refused = HERE - Vec3::X * APART;
        let mut update = ObjectUpdate::default();
        update
            .object_data
            .push(block(world::PCODE_PRIM, 21, accepted, 0, at_accepted));
        update
            .object_data
            .push(block(world::PCODE_PRIM, 22, refused, 0, at_refused));
        note_known(&mut built, &packet_of(ObjectUpdate::ID, &update));

        assert!(
            built.exhausted,
            "the bound bit and the walk went on recording as if it had not"
        );
        assert_eq!(
            built.known.len(),
            bound,
            "the prim the bound refused was added anyway"
        );
        assert!(
            built.known.contains(&accepted),
            "the prim the bound admitted was not added"
        );
        assert!(
            !built.places.contains_key(&refused),
            "a place was held for a prim the bound refused"
        );
        assert_eq!(
            built.places.get(&accepted),
            Some(&at_accepted),
            "the prim the bound admitted lost its place with the one it refused, so the next draw may land on it"
        );

        // And the place it kept is a place a draw keeps clear of, which is the
        // whole of what keeping it is for.
        let mut draws = Draws::new(42);
        let drawn = draws
            .draw(&built.places)
            .expect("one reported place leaves the area free");
        assert!(
            (drawn - at_accepted).length_squared() > CLEAR_SQUARED,
            "the walk drew {drawn:?} onto the prim it had already accepted at {at_accepted:?}"
        );
    }

    /// A coordinate the decode left non-finite is neither a place nor an obstacle,
    /// and the four drawing object steps still draw.
    ///
    /// The review's third finding. One unusable number in one packet was held as a
    /// place, and every comparison a draw makes against it is false, so all
    /// [`DRAW_ATTEMPTS`] candidates of every draw after it were refused and the
    /// build, link-box, copy and rez arms each recorded [`Knock::Unready`] over
    /// a region that had reported one bad coordinate and nothing else. The prim's
    /// identity is still charged to the bound, because that bound counts prims
    /// and not coordinates.
    #[test]
    fn a_non_finite_reported_coordinate_is_neither_a_place_nor_an_obstacle() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let id = Uuid::from_u128(0x9221);
            let mut built = Built::default();
            let mut update = ObjectUpdate::default();
            update.object_data.push(block(
                world::PCODE_PRIM,
                31,
                id,
                0,
                Vec3::new(bad, HERE.y, HERE.z),
            ));
            note_known(&mut built, &packet_of(ObjectUpdate::ID, &update));

            assert!(
                built.places.is_empty(),
                "{bad} was held as a place, which refuses every candidate"
            );
            assert_eq!(
                built.known.len(),
                1,
                "{bad} was a prim the region reported and was not charged to the bound"
            );

            let mut draws = Draws::new(42);
            let drawn = draws
                .draw(&built.places)
                .expect("a region that reported one unusable coordinate is not an occupied region");
            assert!(drawn.is_finite(), "the draw answered {drawn:?}");

            // A finite report for the same prim afterwards is the place it holds,
            // and the unusable one did not stand between the prim and it.
            let mut update = ObjectUpdate::default();
            update
                .object_data
                .push(block(world::PCODE_PRIM, 31, id, 0, HERE));
            note_known(&mut built, &packet_of(ObjectUpdate::ID, &update));
            assert_eq!(
                built.places.get(&id),
                Some(&HERE),
                "{bad} stood between the prim and the place the region then reported"
            );
        }
    }

    /// A grid of places spaced [`DRAW_SPACING`] apart that covers the whole area a
    /// draw asks in, so that no candidate can stand [`CLEAR`] from all of them.
    ///
    /// The spacing is a sixth of [`DRAW_HALF`] and well under [`CLEAR`], which puts
    /// the farthest any point of the area can be from a grid place below a metre
    /// against a [`CLEAR`] of 1.5 m. The refusal below is therefore a fact about the
    /// geometry and not about how many attempts [`Draws::draw`] happens to need
    /// before it gives up.
    fn dense_grid() -> Vec<Vec3> {
        let mut places = Vec::new();
        let mut across = -DRAW_HALF;
        while across <= DRAW_HALF {
            let mut down = -DRAW_HALF;
            while down <= DRAW_HALF {
                places.push(Vec3::new(
                    DRAW_CENTRE.x + across,
                    DRAW_CENTRE.y + down,
                    DRAW_CENTRE.z,
                ));
                down += DRAW_SPACING;
            }
            across += DRAW_SPACING;
        }
        places
    }

    /// The option gives a fixed seed, so a replay draws the same places, and text
    /// that is not a seed is the run's error and names the option.
    ///
    /// The seed is for three things and this is the third. The walk is handed its
    /// source rather than making one, which every test above witnesses by building a
    /// [`Draws`] from a seed it names; a run prints the seed it drew from beside the
    /// places it drew, which the two live legs of 31 December witnessed at two
    /// different seeds. What no test reached was the option between them:
    /// [`SEED_OPTION`], read by [`Draws::fresh`] before either viewer logs in, and
    /// without it the report's seed line is a number nobody can feed back.
    ///
    /// The replay is fed a seed a real run printed rather than one made up here, and
    /// that is the point of the width. `fresh_seed` reads eight bytes of a v4 UUID,
    /// so a printed seed runs to twenty digits and near `u64::MAX`; a round trip
    /// through the option has to survive that, and `"42"` would prove nothing about
    /// it. The refusal beside it is a structured error and not a panic, because the
    /// text comes from outside and the crate owes anything from outside one, and it
    /// names the option so a reader knows which variable was wrong.
    ///
    /// Red without the draw: the old walk had no random source and no option, so
    /// there was nothing to replay and nothing to refuse.
    #[test]
    fn the_seed_option_gives_a_replay_and_refuses_what_is_not_a_seed() {
        /// A seed a live leg printed on 31 December 2026, at the width a real one
        /// reaches.
        const REPLAYED: &str = "12271551661939050436";
        /// Text the option must refuse: empty, a word, a negative, and one past the
        /// widest `u64`.
        const BAD: [&str; 4] = ["", "not a seed", "-1", "18446744073709551616"];
        /// What one walk draws: the build's place, the second box's and the copy's.
        const DRAWS: u32 = 3;
        /// A prim the region reported, inside the area every draw is measured
        /// against, as `two_draws_of_one_run_never_crowd_each_other` uses one.
        const REPORTED: Vec3 = Vec3::new(HERE.x + 3.0, HERE.y, HERE.z);

        let mut replayed = Draws::from_option(REPLAYED).expect("a printed seed is a seed");
        let mut again = Draws::from_option(REPLAYED).expect("a printed seed is a seed");
        assert_eq!(
            replayed.seed(),
            REPLAYED.parse::<u64>().expect("a printed seed parses"),
            "the seed the report prints is not the seed the option gave, so the line cannot be fed back"
        );

        let mut first_run = Vec::new();
        let mut second_run = Vec::new();
        for _ in 0..DRAWS {
            first_run.push(
                replayed
                    .draw(&reported(REPORTED))
                    .expect("a free area holds three places"),
            );
            second_run.push(
                again
                    .draw(&reported(REPORTED))
                    .expect("a free area holds three places"),
            );
        }
        assert_eq!(
            first_run, second_run,
            "the same option text drew two runs to different places, so a replay does not replay"
        );
        assert_eq!(
            first_run.len(),
            usize::try_from(DRAWS).expect("three fits a length"),
            "a replay drew fewer places than a walk draws"
        );

        for bad in BAD {
            let error = Draws::from_option(bad)
                .err()
                .expect("text that is not a number parsed as a seed");
            assert!(
                error.contains(SEED_OPTION),
                "the refusal of {bad:?} does not name {SEED_OPTION}: {error}"
            );
        }
    }

    /// Two draws of one run are never within the placement tolerance of each other,
    /// over many seeds, and neither is within it of a prim the region reported.
    ///
    /// Four of the five object steps draw, and a walk draws all four in one run:
    /// the build's place, the second box's, the copy's and the rez's. Each is
    /// answered within [`PLACE_TOLERANCE`] of where it was asked for, so two draws
    /// inside that distance of each other would let one step's answer stand for
    /// another's -- the same false PASS the fixed place used to earn, arrived at by
    /// crowding instead of by repetition. This measures three draws of one stream
    /// rather than the walk's four, which is the same rule over fewer pairs. The
    /// rule [`Draws::draw`] enforces is three times the tolerance, so this measures
    /// the tolerance with room to spare rather than at the edge of a comparison.
    ///
    /// The reported prim sits inside the area on purpose. A draw is measured against
    /// the prims the region has reported and against the places this run has already
    /// drawn, and a test that exercised only the second half would not notice the
    /// first going missing.
    ///
    /// Red without the draw: the old walk asked for one coordinate on every run, so
    /// every pair this measures is at distance zero.
    #[test]
    fn two_draws_of_one_run_never_crowd_each_other() {
        /// Seeds the loop runs. Enough that a pair inside the tolerance would turn up
        /// in one of them rather than in none.
        const RUNS: u64 = 512;
        /// A prim the region reported, inside the area every draw is measured
        /// against.
        const REPORTED: Vec3 = Vec3::new(HERE.x + 3.0, HERE.y, HERE.z);

        let mut closest = f32::MAX;
        for seed in 0..RUNS {
            let mut draws = Draws::new(seed);
            let drawn = [
                draws
                    .draw(&reported(REPORTED))
                    .expect("a free area holds three places"),
                draws
                    .draw(&reported(REPORTED))
                    .expect("a free area holds three places"),
                draws
                    .draw(&reported(REPORTED))
                    .expect("a free area holds three places"),
            ];
            for (first, second) in [(0, 1), (0, 2), (1, 2)] {
                closest = closest.min((drawn[first] - drawn[second]).length());
            }
            for at in drawn {
                closest = closest.min((at - REPORTED).length());
            }
        }
        assert!(
            closest > PLACE_TOLERANCE,
            "a run of {RUNS} seeds drew two places {closest} m apart, inside the {} m an answer could stand for another",
            PLACE_TOLERANCE
        );
        assert!(
            closest < f32::MAX,
            "the loop measured no pair at all, so the assertion above is vacuous"
        );
    }

    /// A run that cannot draw a place says so, in the draw's own words, and sends
    /// nothing -- on all three object steps it walks and not on one of them.
    ///
    /// [`Draws::draw`] gives up after [`DRAW_ATTEMPTS`] candidates rather than ask
    /// for a place that is not there, and the arm behind it answers
    /// [`Knock::Unready`] with [`NO_PLACE_DRAWN`]. That is the walk's own failure and
    /// not a [`Verdict::Missing`]: no packet went out, so there is no answer to be
    /// missing, and recording it as one would put it in the gaps list's language and
    /// make the compare blame the region for a place this bot never drew.
    ///
    /// The grid is [`dense_grid`]'s, so the refusal is a fact about the geometry and
    /// not about a seed. Red without the draw: a fixed place is always available, so
    /// all three it walks would have sent their request.
    #[tokio::test]
    async fn an_object_step_with_no_free_place_sends_nothing_and_says_why() {
        let grid = dense_grid();
        let attempts = usize::try_from(DRAW_ATTEMPTS).expect("the attempts fit a usize");
        assert!(
            grid.len() > attempts,
            "the grid holds {} places against {attempts} attempts, so it does not cover the area",
            grid.len(),
        );
        let (mut owner, _silent) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut draws = Draws::new(0x922);
        let mut built = Built {
            first: Some(Rezzed {
                full: Uuid::nil(),
                local: 4,
                at: HERE + Vec3::Y * 2.0,
            }),
            // The places `fill_known` would have collected from a region whose prims
            // cover the whole area. The arm reads this list and nothing else, so the
            // state here is the state a walk arrives in.
            places: keyed(&grid),
            ..Default::default()
        };

        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        for id in ["build-object", "link-objects", "copy-object"] {
            let step = crate::first_hour::Step::find(id).expect("the walk knocks on it");
            let knocked = knock(
                &harness(),
                &mut owner,
                &mut chat,
                step,
                &context,
                &mut built,
                &mut draws,
                &q937,
            )
            .await;
            match knocked {
                Knock::Unready(how) => assert_eq!(
                    how, NO_PLACE_DRAWN,
                    "{id} gave a reason other than the draw's own for not sending"
                ),
                Knock::Sent(_)
                | Knock::Heard(_)
                | Knock::Refused(_)
                | Knock::Untried(_)
                | Knock::Fetched(_) => {
                    panic!("{id} went on to act with no free place to send its request to")
                }
            }
        }
        assert_eq!(
            built.places.len(),
            grid.len(),
            "a refused draw wrote a place down anyway"
        );
        assert!(draws.drawn.is_empty(), "a refused candidate was kept");
    }

    /// The two doors that need a standing prim, with no free place to draw.
    ///
    /// [`standing_box`] has three outcomes and
    /// [`an_object_step_with_no_free_place_sends_nothing_and_says_why`] pins one of
    /// them for the object steps, which reach it through no arm of their own;
    /// `open-object-contents` and `select-land` are its **only** callers, so this
    /// is the other side of the same split and the reason the split is measurable
    /// at all. With [`Built::places`] holding every place [`dense_grid`] covers,
    /// [`Draws::draw`] finds nothing at least three placement tolerances clear and
    /// each arm answers [`Knock::Unready`] with [`NO_PLACE_DRAWN`] before a byte
    /// leaves the circuit.
    ///
    /// That is a [`Verdict::Fail`] and not a [`Verdict::Missing`] for the reason the
    /// object test gives, and the difference matters more here than there: a MISSING
    /// would put a place this bot never drew into the gaps list's language, and the
    /// gaps list is the one file the compare reads to decide that a region owes an
    /// answer. A refusal at a draw is this walk's own failure on both servers and
    /// must never become a claim about either of them.
    ///
    /// Of [`standing_box`]'s three outcomes this pins [`Standing::NoPlace`] and
    /// [`the_contents_door_asks_about_the_prims_own_stand`] pins
    /// [`Standing::Prim`]. The third, [`Standing::Unanswered`], is pinned by
    /// [`a_contents_step_with_no_standing_box_blames_no_unsent_request`] and
    /// [`a_land_step_with_no_standing_box_blames_no_unsent_request`], and it was not
    /// pinned here for the reason those two now pay: the box goes out on a loopback
    /// that answers nothing, so reaching it means waiting out a whole
    /// [`first_hour::STEP_WAIT`] inside [`built_local`]. The outcome is no longer the
    /// region's silence and not a decision this file makes either -- both legs of
    /// this item witnessed it on a server or on the other and recorded it as a
    /// MISSING, and a MISSING is the one verdict a gaps line can excuse, so a walk
    /// that had no box to ask about was being recorded as a server that would not
    /// answer one.
    #[tokio::test]
    async fn an_inventory_door_with_no_free_place_sends_nothing_and_says_why() {
        let grid = dense_grid();
        let attempts = usize::try_from(DRAW_ATTEMPTS).expect("the attempts fit a usize");
        assert!(
            grid.len() > attempts,
            "the grid holds {} places against {attempts} attempts, so it does not cover the area",
            grid.len(),
        );
        let (mut owner, _silent) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut draws = Draws::new(0x967);
        let mut built = Built {
            places: keyed(&grid),
            ..Default::default()
        };

        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        for id in ["open-object-contents", "select-land"] {
            let step = crate::first_hour::Step::find(id).expect("the walk knocks on it");
            let knocked = knock(
                &harness(),
                &mut owner,
                &mut chat,
                step,
                &context,
                &mut built,
                &mut draws,
                &q937,
            )
            .await;
            match knocked {
                Knock::Unready(how) => assert_eq!(
                    how, NO_PLACE_DRAWN,
                    "{id} gave a reason other than the draw's own for not sending"
                ),
                Knock::Sent(_)
                | Knock::Heard(_)
                | Knock::Refused(_)
                | Knock::Untried(_)
                | Knock::Fetched(_) => {
                    panic!("{id} went on to act with no free place to send its request to")
                }
            }
        }
        assert_eq!(
            built.places.len(),
            grid.len(),
            "a refused draw wrote a place down anyway"
        );
        assert!(draws.drawn.is_empty(), "a refused candidate was kept");
        assert!(
            built.standing.is_none(),
            "a refused draw left a prim the walk is not standing on"
        );
    }

    /// The contents door with a prim already standing, and the task id its question
    /// carries.
    ///
    /// [`standing_box`] returns [`Standing::Prim`] when [`Built::standing`] is
    /// already held, and that is the state `select-land` arrives in one step behind
    /// `open-object-contents` -- which is the reason `standing` is a field of
    /// [`Built`] and not a local inside one arm, and the reason this test drives one
    /// door and not both: the field is shared, so the arm that reads it is pinned
    /// here and the arm behind it reads the same value.
    ///
    /// What is measured is the join, and it is measured on the [`Knock::Sent`] the
    /// arm returns rather than on the wire: that the door asks about the prim the
    /// walk stands on and that the wait looks for the **full** id. The request names
    /// the **local** one, and the two are not interchangeable -- `RequestTaskInventory`
    /// (289) and `ReplyTaskInventory` (290) at Pin10 `7dbaf74dd6`, with
    /// `SendTaskInventory` called with `m_part.UUID` at every road through
    /// `SceneObjectPartInventory.RequestInventoryFile` (1532, 1539, 1575, 1674) --
    /// so an arm that seeked the local id would wait for an answer no reply can
    /// carry and record a MISSING on a region that answered correctly. The request's
    /// own fields are measured in
    /// `first_hour_inventory::tests::the_task_step_asks_by_the_local_id_and_nothing_else`,
    /// which hands `task_inventory` an id of its own choosing; for the same reason
    /// [`the_rez_step_asks_for_the_item_the_take_numbered`] does not measure the
    /// place, this test would pass with a wrong id inside the packet, and the two
    /// are told apart by saying so here rather than by measuring it twice.
    ///
    /// `select-land` is not driven. Its arm runs [`drive_both`] for [`LAND_TURN`]
    /// between the recount and the select, so a test would spend a quarter of a
    /// second proving that a wait waits, and what it would be for is the pin's order
    /// at `LandManagementModule.cs` 1711-1727 -- which both live legs witnessed and
    /// this file cannot.
    #[tokio::test]
    async fn the_contents_door_asks_about_the_prims_own_stand() {
        let (mut owner, _region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let full = Uuid::from_u128(0x967);
        let mut built = Built {
            standing: Some(Rezzed {
                full,
                local: 41,
                at: HERE + Vec3::Y * 2.0,
            }),
            ..Default::default()
        };
        let mut draws = Draws::new(0x967);
        let step =
            crate::first_hour::Step::find("open-object-contents").expect("the walk knocks on it");
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let knocked = knock(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await;
        match knocked {
            Knock::Sent(Seek::TaskInventory { task }) => assert_eq!(
                task, full,
                "the contents question carries a task id other than the standing prim's"
            ),
            Knock::Sent(_) => {
                panic!("the contents door asked for something other than a task inventory")
            }
            Knock::Unready(how) => panic!("the contents door was not knocked on: {how}"),
            Knock::Heard(_) | Knock::Untried(_) | Knock::Refused(_) | Knock::Fetched(_) => {
                panic!("the contents door did not send a request")
            }
        }
        // The prim the door asked about is still the one the next door reads, and
        // the arm drew no second box over it: `Built::standing` was already held,
        // so one candidate was drawn and no place written down.
        let held = built.standing.expect("the arm dropped the standing prim");
        assert_eq!(
            held.full, full,
            "the arm replaced the standing prim's full id"
        );
        assert_eq!(
            held.local, 41,
            "the arm replaced the standing prim's local id"
        );
        assert!(
            draws.drawn.is_empty(),
            "the door drew a place it did not need"
        );
    }

    /// The copy the family's fifth step makes, which the sixth moves and the
    /// seventh deletes, written out here so that a test reading [`Built::copy`]
    /// back cannot be answered by an arm that overwrote it.
    const THE_COPY: Uuid = Uuid::from_u128(0x967_0000_0000_0000_0000_0000_0000_00c1);
    /// The folder the family's first step makes and the six behind it write into.
    const THE_FOLDER: Uuid = Uuid::from_u128(0x967_0000_0000_0000_0000_0000_0000_00c2);
    /// The item the notecard step's answer numbers, which the rename step renames.
    ///
    /// One id on both sides of that pair and not two, so that the rename test's
    /// seed and the notecard test's answer are the same fact read from two ends:
    /// a chain measured end to end rather than three steps each holding an id no
    /// other test knows.
    const THE_NOTECARD: Uuid = Uuid::from_u128(0x967_0000_0000_0000_0000_0000_0000_00c3);
    /// The item the script step's answer numbers, which the copy step copies.
    const THE_SCRIPT: Uuid = Uuid::from_u128(0x967_0000_0000_0000_0000_0000_0000_00c4);
    /// The item the copy step's own answer numbers, which is **not** [`THE_COPY`].
    ///
    /// The copy the move and the delete act on is made by the copy step and
    /// numbered by its answer, so the two ids are one item seen from two ends and
    /// not two items; they are written apart here because a test that seeded
    /// [`Built::copy`] with the same id its answer returned could not tell an arm
    /// that handed the answer over from one that left the seed standing.
    const THE_COPIED: Uuid = Uuid::from_u128(0x967_0000_0000_0000_0000_0000_0000_00c5);

    /// A delete whose move proved nothing is not knocked, and the row says why.
    ///
    /// `delete-item`'s witness is the one negative in the family: it looks for the
    /// copy **not** in the root, and a root that never held the copy satisfies it
    /// on the first poll. With the copy step's hand-over and nothing else, the step
    /// therefore recorded a PASS on a region that moved nothing and deleted
    /// nothing. That is what the first-pass review of this item found, and it was
    /// run against the code before the guard went in: `knock` on `delete-item` with
    /// only [`Built::copy`] held answered `Knock::Fetched`, packet 270 left the
    /// circuit, and a pin-shaped root reply -- one collection for the root, `items`
    /// empty and `categories` empty, which is what a region that never moved leaves
    /// -- read by [`first_hour_inventory::read_fetch`] and asked the absence
    /// witness was shown and resolved to [`Verdict::Pass`].
    ///
    /// Mutating the guard out of the arm reddens this, and so does turning it into
    /// any other variant, because every one of the others puts a byte on the wire
    /// for a witness that cannot refuse.
    #[tokio::test]
    async fn a_delete_with_no_proved_move_is_not_knocked() {
        let (mut owner, _region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut built = Built {
            copy: Some(THE_COPY),
            ..Default::default()
        };
        let mut draws = Draws::new(0x967);
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let step = crate::first_hour::Step::find("delete-item").expect("the walk knocks on it");
        match knock(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await
        {
            Knock::Unready(how) => assert!(
                how.contains("move"),
                "the row does not name what was missing: {how}"
            ),
            Knock::Fetched(_) => {
                panic!("the delete step went to a witness its move never proved")
            }
            Knock::Sent(_) | Knock::Heard(_) | Knock::Untried(_) | Knock::Refused(_) => {
                panic!("the delete step sent a packet with no proved move")
            }
        }
        // The refusal consumed nothing, so the hand the next walk arrives in is the
        // hand this one arrived in.
        assert_eq!(built.copy, Some(THE_COPY), "the refusal ate the copy");
        assert!(!built.moved, "the refusal recorded a move");
    }

    /// A delete whose move proved the copy is in the root is knocked, and it asks
    /// for that copy by id.
    ///
    /// The other half of the guard above: a step that is never knocked is a step
    /// that proves nothing about a region which did the work, so the proved move
    /// must still reach the wire.
    ///
    /// The row's verdict here is not what this test is about and cannot be: a test
    /// session holds no seed, so the fetch the witness posts has no
    /// `FetchInventoryDescendents2` to post to and [`fetch_witness`] records the
    /// failure instead of an answer. What is measured is that the arm reached that
    /// fetch and that the request it sent names the copy.
    #[tokio::test]
    async fn a_delete_with_a_proved_move_asks_for_the_copy() {
        let (mut owner, region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut built = Built {
            copy: Some(THE_COPY),
            moved: true,
            ..Default::default()
        };
        let mut draws = Draws::new(0x967);
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let step = crate::first_hour::Step::find("delete-item").expect("the walk knocks on it");
        match knock(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await
        {
            Knock::Fetched(heard) => assert!(
                heard.error.is_some(),
                "the arm recorded neither an answer nor a failure: answer {:?}, error {:?}",
                heard.answer,
                heard.error
            ),
            Knock::Unready(how) => panic!("a proved move left the delete step unready: {how}"),
            Knock::Sent(_) | Knock::Heard(_) | Knock::Untried(_) | Knock::Refused(_) => {
                panic!("the delete step did not reach its fetch witness")
            }
        }
        let request = request_of(&region, RemoveInventoryItem::ID).await;
        let removed: RemoveInventoryItem = request
            .decode()
            .expect("the request the arm sent is a RemoveInventoryItem");
        assert_eq!(
            removed.inventory_data.len(),
            1,
            "the delete carried {} blocks",
            removed.inventory_data.len()
        );
        assert_eq!(
            removed.inventory_data[0].item_id, THE_COPY,
            "the delete asked for another item than the copy"
        );
    }

    /// A move that proved nothing records nothing, and the delete behind it is
    /// then not knocked.
    ///
    /// This is the two arms joined through [`Built`] rather than each read alone:
    /// the move's wait ends without its witness being shown, the flag stays down,
    /// and the step behind it refuses. A test that set [`Built::moved`] by hand
    /// could not see this, and neither could one that drove the delete alone --
    /// the recording is what carries the proof from one to the other.
    ///
    /// The flag's **up** half is driven in [`a_move_whose_witness_was_shown_records_the_move`],
    /// which plants the capability this test's seedless session does not have, and
    /// splitting the pair is the point: a mutation of [`Built::moved`] then reddens
    /// one of the two and not the other. One test driving both halves would pass
    /// under the mutation that makes the flag true always, which is the mutation
    /// this one exists to refuse -- recording a failure as though it were an answer,
    /// which on a loopback is every move -- and the live leg is the witness for the
    /// rest.
    #[tokio::test]
    async fn a_move_that_proved_nothing_records_nothing() {
        let (mut owner, _region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut built = Built {
            copy: Some(THE_COPY),
            folder: Some(THE_FOLDER),
            ..Default::default()
        };
        let mut draws = Draws::new(0x967);
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let move_step = crate::first_hour::Step::find("move-item").expect("the walk knocks on it");
        let heard = match knock(
            &harness(),
            &mut owner,
            &mut chat,
            move_step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await
        {
            Knock::Fetched(heard) => heard,
            Knock::Unready(how) => panic!("the move step was not knocked on: {how}"),
            Knock::Sent(_) | Knock::Heard(_) | Knock::Untried(_) | Knock::Refused(_) => {
                panic!("the move step did not reach its fetch witness")
            }
        };
        assert!(
            heard.error.is_some(),
            "the loopback answered a fetch it has no seed for"
        );
        assert!(
            heard.answer.is_none(),
            "a fetch that could not be posted showed its witness"
        );
        assert!(
            !built.moved,
            "a move whose witness was never shown recorded a move"
        );

        let delete_step =
            crate::first_hour::Step::find("delete-item").expect("the walk knocks on it");
        match knock(
            &harness(),
            &mut owner,
            &mut chat,
            delete_step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await
        {
            Knock::Unready(how) => assert!(
                how.contains("move"),
                "the delete's row does not name what was missing: {how}"
            ),
            Knock::Fetched(_) => {
                panic!("the delete step went to a witness its move never proved")
            }
            Knock::Sent(_) | Knock::Heard(_) | Knock::Untried(_) | Knock::Refused(_) => {
                panic!("the delete step sent a packet with no proved move")
            }
        }
    }

    /// A string field as the wire carries it: the text and the NUL it ends on,
    /// which is what [`first_hour_inventory`]'s own `field` appends and what a
    /// decoded block leaves in place.
    fn wire_name(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        bytes
    }

    /// The region's answer to one of the three create steps: a
    /// `SendInventoryItemCreateUpdate` (267) addressed to the walker, numbering
    /// `item` under `callback` and saying it went into `folder`.
    ///
    /// Planted on the region socket **before** [`knock`] runs, for the reason
    /// [`the_take_step_answers_with_an_item_and_leaves_it_for_the_rez`] gives: a
    /// create's wait is inside its arm and runs for
    /// [`crate::first_hour::STEP_WAIT`] of fifteen seconds when nothing answers.
    async fn plant_create(
        region: &tokio::net::UdpSocket,
        peer: std::net::SocketAddr,
        who: Uuid,
        callback: u32,
        reply: CreateReply,
    ) {
        let mut create = UpdateCreateInventoryItem::default();
        create.agent_data.agent_id = who;
        create.agent_data.sim_approved = reply.approved;
        create
            .inventory_data
            .push(update_create_inventory_item::InventoryData {
                callback_id: callback,
                item_id: reply.item,
                folder_id: reply.folder,
                ..Default::default()
            });
        let mut bytes = Vec::new();
        ferroan_protocol::build_packet(&create, 1, true, false, &[], &mut bytes).unwrap();
        region.send_to(&bytes, peer).await.unwrap();
    }

    /// The 267 a create step is answered with: the item it numbers, the folder it
    /// says the item went into, and the approval the pin writes on every create.
    ///
    /// Three fields and not one, because those three are what
    /// [`first_hour_inventory::create_read`] reads beside the message number and
    /// the callback -- `LLClientView.cs` 2877, 2883, 2889 and 2896 at Pin10
    /// `7dbaf74dd6` -- and a helper that planted only the first could not tell an
    /// arm that checked the others from one that checked none. Every create test in
    /// this module planted a reply with `SimApproved` false and a nil folder before
    /// they went in, which is not a reply the pin's sender can write on any road.
    struct CreateReply {
        item: Uuid,
        folder: Uuid,
        approved: bool,
    }

    impl CreateReply {
        /// The answer the pin writes for a create that stored `item` in the folder
        /// the step asked for -- [`THE_FOLDER`] for all three of them.
        fn stored(item: Uuid) -> CreateReply {
            CreateReply {
                item,
                folder: THE_FOLDER,
                approved: true,
            }
        }
    }

    /// Run one of the three create steps over a loopback whose region answers it,
    /// and hand back the walker's id, the row the arm recorded, the state it left
    /// and the request it put on the wire.
    ///
    /// The four together are the shape
    /// [`the_rez_step_asks_for_the_item_the_take_numbered`] gives an object step,
    /// and they exist because the inventory family's own [`knock`] test drove
    /// nothing but the refusals: every create arm was reached by a test with an
    /// empty [`Built`], which returns [`Knock::Unready`] at its guard and puts
    /// nothing on the wire. So dropping the assignment that hands a numbered item
    /// to [`Built`], or handing `create_item` another step's callback, left the
    /// whole crate green -- while Q935's `take-object` and `rez-object` each had an
    /// arm test that drove the packet onto the wire.
    async fn create_step_answered(
        id: &'static str,
        callback: u32,
        reply: CreateReply,
        request: MsgId,
        seed: Built,
    ) -> (Uuid, Heard, Built, IncomingPacket) {
        let (mut owner, region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let peer = owner.local_addr().unwrap();
        let who = owner.agent().agent_id;
        plant_create(&region, peer, who, callback, reply).await;
        let mut built = seed;
        let mut draws = Draws::new(0x967);
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let step = crate::first_hour::Step::find(id).expect("the walk knocks on it");
        let heard = match knock(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await
        {
            Knock::Heard(heard) => heard,
            Knock::Unready(how) => panic!("{id} was not knocked on: {how}"),
            Knock::Sent(_) | Knock::Untried(_) | Knock::Refused(_) | Knock::Fetched(_) => {
                panic!("{id} did not run its own wait")
            }
        };
        (who, heard, built, request_of(&region, request).await)
    }

    /// The notecard step is answered with an item, hands it to the chain, and asks
    /// for a notecard.
    ///
    /// The two halves fail separately and are measured separately. [`Built::notecard`]
    /// is what the rename step behind it acts on, so an arm that read the answer and
    /// dropped it left a chain whose fourth step could never be knocked; and the
    /// request is read back off the region's socket rather than trusted from the
    /// [`Knock::Heard`], because the callback is the question the answer is matched
    /// on and a step that asked another step's number is answered by nothing while
    /// still recording a row. The type bytes are asserted as **literals and not as
    /// the constants**, for the reason
    /// `first_hour_inventory::tests::the_create_steps_ask_for_their_types_and_their_callback`
    /// gives: the constant is the thing under test here.
    #[tokio::test]
    async fn the_notecard_step_hands_its_numbered_item_to_the_chain() {
        let (who, heard, built, request) = create_step_answered(
            "create-notecard",
            NOTE_CALLBACK,
            CreateReply::stored(THE_NOTECARD),
            CreateInventoryItem::ID,
            Built {
                folder: Some(THE_FOLDER),
                ..Default::default()
            },
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert_eq!(
            verdict,
            Verdict::Pass,
            "the region numbered a notecard and the row was not a PASS: {note}"
        );
        assert!(
            note.contains("UpdateCreateInventoryItem"),
            "the note does not name what answered: {note}"
        );
        assert_eq!(
            built.notecard,
            Some(THE_NOTECARD),
            "the item the region numbered did not reach the state the rename step reads"
        );
        assert!(
            built.script.is_none() && built.copy.is_none(),
            "the notecard step wrote into a field another step owns: script {:?}, copy {:?}",
            built.script,
            built.copy
        );

        let created: CreateInventoryItem = request
            .decode()
            .expect("the request the arm sent is a CreateInventoryItem");
        assert_eq!(created.agent_data.agent_id, who);
        assert_eq!(
            created.inventory_block.callback_id, NOTE_CALLBACK,
            "the notecard step asked another step's question, so no answer could match it"
        );
        assert_eq!(
            created.inventory_block.folder_id, THE_FOLDER,
            "the notecard was not asked for in the folder the chain head made"
        );
        assert_eq!(
            created.inventory_block.name,
            wire_name(NOTE_NAME),
            "the notecard was not asked for under the name the table records"
        );
        assert_eq!(
            created.inventory_block.type_, 7,
            "AssetType.Notecard: `InventoryAccessModule.CreateNewInventoryItem`'s \
             switch picks its branch off this byte alone"
        );
        assert_eq!(
            created.inventory_block.inv_type, 7,
            "InventoryType.Notecard, which the item carries and the folder-for-type \
             fallback casts to a `FolderType`"
        );
    }

    /// The script step is answered with an item, hands it to the chain, and asks
    /// for a script and not for a notecard.
    ///
    /// The type is the one field where the two create steps are told apart on the
    /// wire, so it is the one a copy-paste between the two arms would get wrong
    /// while every other byte of the request stayed right.
    #[tokio::test]
    async fn the_script_step_hands_its_numbered_item_to_the_chain() {
        let (who, heard, built, request) = create_step_answered(
            "create-script",
            SCRIPT_CALLBACK,
            CreateReply::stored(THE_SCRIPT),
            CreateInventoryItem::ID,
            Built {
                folder: Some(THE_FOLDER),
                ..Default::default()
            },
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert_eq!(
            verdict,
            Verdict::Pass,
            "the region numbered a script and the row was not a PASS: {note}"
        );
        assert!(
            note.contains("UpdateCreateInventoryItem"),
            "the note does not name what answered: {note}"
        );
        assert_eq!(
            built.script,
            Some(THE_SCRIPT),
            "the item the region numbered did not reach the state the copy step reads"
        );
        assert!(
            built.notecard.is_none() && built.copy.is_none(),
            "the script step wrote into a field another step owns: notecard {:?}, copy {:?}",
            built.notecard,
            built.copy
        );

        let created: CreateInventoryItem = request
            .decode()
            .expect("the request the arm sent is a CreateInventoryItem");
        assert_eq!(created.agent_data.agent_id, who);
        assert_eq!(
            created.inventory_block.callback_id, SCRIPT_CALLBACK,
            "the script step asked another step's question, so no answer could match it"
        );
        assert_eq!(
            created.inventory_block.folder_id, THE_FOLDER,
            "the script was not asked for in the folder the chain head made"
        );
        assert_eq!(
            created.inventory_block.name,
            wire_name(SCRIPT_NAME),
            "the script was not asked for under the name the table records"
        );
        assert_eq!(
            created.inventory_block.type_, 10,
            "AssetType.Script: sent as a notecard it is stored as a notecard, and \
             the row would be teaching a create the brief does not name"
        );
        assert_eq!(created.inventory_block.inv_type, 10, "InventoryType.Script");
        assert!(
            created.inventory_block.transaction_id.is_nil(),
            "a non-zero transaction id hands the create to AgentTransactionsModule \
             (InventoryAccessModule.cs 185-197) and never reaches the switch at 224-287"
        );
    }

    /// The copy step is answered with an item, hands it to the chain, and leaves
    /// the script it copied standing.
    ///
    /// The copy is the one item two later steps act on, so the field it writes is
    /// read by three tests and the seed it reads is written by another. Both ends
    /// are measured here: [`Built::copy`] holds the answer's item and not the
    /// seed's, and [`Built::script`] still holds the seed afterwards, because a
    /// copy that consumed what it copied would leave the chain one item short.
    #[tokio::test]
    async fn the_copy_step_hands_its_numbered_item_to_the_chain() {
        let (who, heard, built, request) = create_step_answered(
            "copy-item",
            COPY_CALLBACK,
            CreateReply::stored(THE_COPIED),
            CopyInventoryItem::ID,
            Built {
                script: Some(THE_SCRIPT),
                folder: Some(THE_FOLDER),
                ..Default::default()
            },
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert_eq!(
            verdict,
            Verdict::Pass,
            "the region numbered a copy and the row was not a PASS: {note}"
        );
        assert!(
            note.contains("UpdateCreateInventoryItem"),
            "the note does not name what answered: {note}"
        );
        assert_eq!(
            built.copy,
            Some(THE_COPIED),
            "the item the region numbered did not reach the state the move and delete steps read"
        );
        assert_eq!(
            built.script,
            Some(THE_SCRIPT),
            "the copy step consumed the script it copies"
        );
        assert!(
            built.notecard.is_none(),
            "the copy step wrote into the notecard's field: {:?}",
            built.notecard
        );

        let copied: CopyInventoryItem = request
            .decode()
            .expect("the request the arm sent is a CopyInventoryItem");
        assert_eq!(copied.agent_data.agent_id, who);
        assert_eq!(
            copied.inventory_data.len(),
            1,
            "the copy carried {} blocks",
            copied.inventory_data.len()
        );
        let block = &copied.inventory_data[0];
        assert_eq!(
            block.callback_id, COPY_CALLBACK,
            "the copy step asked another step's question, so no answer could match it"
        );
        assert_eq!(
            block.old_item_id, THE_SCRIPT,
            "the copy did not name the item the script step made"
        );
        assert_eq!(
            block.old_agent_id, who,
            "the walker's own id is the branch `Scene.CopyInventoryItem` takes at \
             1620, and the call at 1625-1629 is its body"
        );
        assert_eq!(
            block.new_folder_id, THE_FOLDER,
            "the copy was not asked for in the folder it copies into"
        );
        assert_eq!(
            block.new_name,
            wire_name(COPY_NAME),
            "the copy was not asked for under the name the table records"
        );
    }

    /// The rename step is knocked on a hand holding the notecard, puts the rename
    /// on the wire, and reaches the fetch its witness is.
    ///
    /// `rename-item` is the one step of the four whose answer is **not** on the
    /// circuit -- `Scene.UpdateInventoryItem` sends nothing -- so its row is decided
    /// by a fetch of the folder and not by a 267, and a loopback session holds no
    /// seed for that fetch. What a fetch-less session can measure and what
    /// [`a_delete_with_a_proved_move_asks_for_the_copy`] measures is therefore what
    /// is measured here: that the arm reached its witness rather than refusing at a
    /// guard, and that the request it put on the wire names the notecard the chain
    /// gave it. The row's own verdict is not what this test is about and cannot be.
    #[tokio::test]
    async fn the_rename_step_asks_for_the_notecard_and_reaches_its_witness() {
        let (mut owner, region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut built = Built {
            notecard: Some(THE_NOTECARD),
            folder: Some(THE_FOLDER),
            ..Default::default()
        };
        let mut draws = Draws::new(0x967);
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let step = crate::first_hour::Step::find("rename-item").expect("the walk knocks on it");
        let heard = match knock(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await
        {
            Knock::Fetched(heard) => heard,
            Knock::Unready(how) => {
                panic!("a hand holding the notecard left the rename step unready: {how}")
            }
            Knock::Sent(_) | Knock::Heard(_) | Knock::Untried(_) | Knock::Refused(_) => {
                panic!("the rename step did not reach its fetch witness")
            }
        };
        assert!(
            heard.error.is_some(),
            "the arm recorded neither an answer nor a failure: answer {:?}, error {:?}",
            heard.answer,
            heard.error
        );
        assert!(
            heard.answer.is_none(),
            "a fetch this session has no seed for showed its witness"
        );
        // A rename consumes nothing: the notecard stays for the walk's own later
        // steps and the folder stays for the three behind it.
        assert_eq!(
            built.notecard,
            Some(THE_NOTECARD),
            "the rename step ate the notecard"
        );
        assert_eq!(
            built.folder,
            Some(THE_FOLDER),
            "the rename step ate the folder"
        );

        let request = request_of(&region, UpdateInventoryItem::ID).await;
        let renamed: UpdateInventoryItem = request
            .decode()
            .expect("the request the arm sent is an UpdateInventoryItem");
        assert_eq!(
            renamed.inventory_data.len(),
            1,
            "the rename carried {} blocks",
            renamed.inventory_data.len()
        );
        let block = &renamed.inventory_data[0];
        assert_eq!(
            block.item_id, THE_NOTECARD,
            "the rename did not name the notecard the chain gave it"
        );
        assert_eq!(
            block.folder_id, THE_FOLDER,
            "the rename named another folder than the one the item is in"
        );
        assert_eq!(
            block.name,
            wire_name(RENAMED_NAME),
            "the rename did not ask for the name the table records"
        );
        assert_eq!(
            block.type_, 7,
            "the rename must echo the item's own asset type: a block that left it \
             at zero asks the region to rewrite the notecard as something it is not"
        );
        assert_eq!(
            block.inv_type, 7,
            "and the item's own inventory type with it, which 1127 writes from the \
             packet and which the fetch would then be witnessing a second write of"
        );
    }

    /// One local HTTP server answering every post with the same LLSD document, and
    /// the URL to post to.
    ///
    /// The task is aborted by the caller rather than dropped, because a dropped
    /// `JoinHandle` leaves a server running against a port the next test does not
    /// own.
    async fn serve_llsd(reply: Vec<u8>) -> (String, tokio::task::JoinHandle<()>) {
        serve_llsd_after(Duration::ZERO, reply).await
    }

    /// [`serve_llsd`] with every reply held `delay` after the request that asked for
    /// it.
    ///
    /// The sleep sits between the request being read and the reply being written, so
    /// the delay is measured from the moment the walk asked and not from the moment
    /// the server was spawned. A server that answers late is a region whose
    /// inventory service is slow, and the question it asks of a step is whether the
    /// step's own deadline is the only deadline there is.
    async fn serve_llsd_after(
        delay: Duration,
        reply: Vec<u8>,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port is free");
        let url = format!("http://{}/fetch-inventory", listener.local_addr().unwrap());
        let head = format!(
            "HTTP/1.1 200 OK\r\n\
             Content-Type: application/llsd+xml\r\n\
             Content-Length: {}\r\n\
             Connection: close\r\n\
             \r\n",
            reply.len()
        )
        .into_bytes();
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                // The crate's own test stub reader, which bounds a request at a
                // megabyte and two seconds, so a stub that misbehaves fails a test
                // rather than holding one open. What it returns is dropped: this
                // measures the join between the two steps and not the encoding of a
                // fetch request, which is `fetch_folder`'s business and is measured
                // where that is measured.
                let _ = crate::body::read_http_request(&mut sock).await;
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                if sock.write_all(&head).await.is_err() || sock.write_all(&reply).await.is_err() {
                    return;
                }
                let _ = sock.shutdown().await;
            }
        });
        (url, task)
    }

    /// A fetch reply holding one collection for `folder`, in the shape
    /// [`first_hour_inventory::read_fetch`] already reads.
    ///
    /// The pin's seven keys per collection and no eighth
    /// (`FetchInvDescHandler.cs` 188-230 at Pin10 `7dbaf74dd6`), built with the
    /// crate's own encoder and not written out as XML: a hand-written body would
    /// leave a failure here ambiguous between this test's join and the LLSD round
    /// trip, which has tests of its own.
    fn root_reply(folder: Uuid, items: &[(Uuid, &str)]) -> Vec<u8> {
        let mut item_list = Llsd::new_array();
        for (item, name) in items {
            let mut row = Llsd::new_map();
            row.insert("item_id", *item);
            row.insert("name", Llsd::String((*name).to_string()));
            item_list.push(row);
        }
        let mut one = Llsd::new_map();
        one.insert("folder_id", folder);
        one.insert("agent_id", Uuid::nil());
        one.insert("owner_id", Uuid::nil());
        one.insert("descendents", Llsd::Integer(items.len() as i32));
        one.insert("version", Llsd::Integer(0));
        one.insert("items", item_list);
        one.insert("categories", Llsd::new_array());
        let mut folders = Llsd::new_array();
        folders.push(one);
        let mut reply = Llsd::new_map();
        reply.insert("folders", folders);
        to_xml(&reply)
    }

    /// The one capability a fetch witness posts to, pointing at `url`.
    fn fetch_caps(url: String) -> HashMap<String, String> {
        [(String::from("FetchInventoryDescendents2"), url)]
            .into_iter()
            .collect()
    }

    /// A move whose witness was **shown** raises [`Built::moved`], and the delete
    /// behind it is then knocked rather than refused.
    ///
    /// This is the up half of the pair [`a_move_that_proved_nothing_records_nothing`]
    /// holds down, and the half that needs a region which answers a fetch.
    /// [`fetch_witness`] posts `FetchInventoryDescendents2` to the URL the session's
    /// seed named; a loopback session holds no seed, so every other test in this
    /// module sees that post fail at its capability lookup and [`Built::moved`]
    /// stays down. Hard-coding the assignment false therefore left the crate green
    /// while making `delete-item` permanently [`Knock::Unready`], which is the
    /// mutation the second first-pass review named and which was run to confirm it
    /// reddens nothing on its own.
    ///
    /// Two servers and not one queue of bodies: the move's witness is the copy **in**
    /// the root and the delete's is the copy **out** of it, so one body cannot show
    /// both, and a queue would make the move's own poll count a fact this test
    /// depends on. Each is planted before the arm that reads it, and the cap URL is
    /// re-planted between the two so the second arm reads the second server.
    ///
    /// What this does not measure is the LLSD encoding or the shape of a fetch
    /// request: [`root_reply`] builds the reply with the crate's own encoder and
    /// [`serve_llsd`] discards the request it is sent. A region that answers a
    /// differently-shaped request is still the live leg's business.
    #[tokio::test]
    async fn a_move_whose_witness_was_shown_records_the_move() {
        let (mut owner, _region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        context.http = reqwest::Client::builder()
            .build()
            .expect("a client builds without contacting anything");
        let root = context.root;
        let (holds, holds_server) = serve_llsd(root_reply(root, &[(THE_COPY, COPY_NAME)])).await;
        let (gone, gone_server) = serve_llsd(root_reply(root, &[])).await;
        owner.plant_caps(fetch_caps(holds));
        let mut built = Built {
            copy: Some(THE_COPY),
            folder: Some(THE_FOLDER),
            ..Default::default()
        };
        let mut draws = Draws::new(0x967);
        let move_step = crate::first_hour::Step::find("move-item").expect("the walk knocks on it");
        let heard = match knock(
            &harness(),
            &mut owner,
            &mut chat,
            move_step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await
        {
            Knock::Fetched(heard) => heard,
            Knock::Unready(how) => panic!("the move step was not knocked on: {how}"),
            Knock::Sent(_) | Knock::Heard(_) | Knock::Untried(_) | Knock::Refused(_) => {
                panic!("the move step did not reach its fetch witness")
            }
        };
        assert!(
            heard.error.is_none(),
            "the stub answered a fetch this test planted and the wait failed anyway: {:?}",
            heard.error
        );
        assert!(
            heard.answer.is_some(),
            "the root showed the copy and the witness was not met"
        );
        assert!(
            built.moved,
            "the move step's witness was shown and the flag stayed down"
        );

        owner.plant_caps(fetch_caps(gone));
        let delete_step =
            crate::first_hour::Step::find("delete-item").expect("the walk knocks on it");
        match knock(
            &harness(),
            &mut owner,
            &mut chat,
            delete_step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await
        {
            Knock::Fetched(heard) => assert!(
                heard.answer.is_some(),
                "the root no longer showed the copy and the witness was not met: {:?}",
                heard.error
            ),
            Knock::Unready(how) => panic!("a proved move left the delete step unready: {how}"),
            Knock::Sent(_) | Knock::Heard(_) | Knock::Untried(_) | Knock::Refused(_) => {
                panic!("the delete step did not reach its fetch witness")
            }
        }
        holds_server.abort();
        gone_server.abort();
    }

    /// A create carrying **another step's** callback on the take's own circuit is
    /// not the take's answer, and the walk and not only its predicate says so.
    ///
    /// The review's first finding, driven through the arm: in a loopback run the
    /// only reply the take saw was a copy carrying callback 903, so because the
    /// predicate matched on the message number and the agent id alone -- and the
    /// copy's block was addressed to the walker -- the take recorded a PASS and
    /// handed the copy's id to the rez step behind it. The pin passes zero on a
    /// take (`InventoryAccessModule.cs` 635 at Pin10 `7dbaf74dd6`) and 903 on a
    /// copy (`first_hour::COPY_CALLBACK`), so the two are distinguishable on the
    /// wire and the take reads only one of them.
    ///
    /// [`first_hour_objects::tests::a_late_create_reply_is_not_the_take`] holds the
    /// same fact against the predicate alone. This is the one that reads the row and
    /// [`Built::taken`], which is where the copy's id would have gone to the rez.
    ///
    /// The take is knocked with `harness.owner.principal_id` and not with the
    /// session's own agent id, which is the id the three create steps answer with;
    /// [`knock`] passes the former to [`taken_item`] and the arms pass the latter.
    #[tokio::test]
    async fn a_late_copy_reply_is_not_the_takes() {
        let (mut owner, region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let peer = owner.local_addr().unwrap();
        let harness = harness();
        plant_create(
            &region,
            peer,
            harness.owner.principal_id,
            COPY_CALLBACK,
            CreateReply::stored(THE_COPIED),
        )
        .await;
        let mut built = Built {
            first: Some(Rezzed {
                full: Uuid::nil(),
                local: 4,
                at: HERE + Vec3::Y * 2.0,
            }),
            ..Default::default()
        };
        let mut draws = Draws::new(0x967);
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let step = crate::first_hour::Step::find("take-object").expect("the walk knocks on it");
        let observed = step_once(
            &harness, &mut owner, &mut chat, step, &context, &mut built, &mut draws, &q937,
        )
        .await;
        assert!(
            built.taken.is_none(),
            "a create carrying the copy's callback answered the take and the copy's id went to the rez step: {} / {}",
            observed.verdict,
            observed.note
        );
        assert_ne!(
            observed.verdict,
            Verdict::Pass,
            "the only reply on the circuit was a copy's and the take passed on it: {}",
            observed.note
        );
    }

    /// A copy the region answered with **the item it copied** numbers no copy.
    ///
    /// The review's second finding, first half: the walk accepted the returned id
    /// without comparing it to the source, so a reply that echoed the script the
    /// copy step asked about passed the step and stored that script as the copy --
    /// and the move and the delete then operated on the original, at `:1769` and
    /// `:1805`. The pin draws a fresh id for every new item
    /// (`Scene.Inventory.cs` 1756, `UUID.Random()`) before it builds the block the
    /// reply carries at 1775-1777, so a copy naming its own source back did not
    /// happen on a correct region and one that did it was answering something else.
    #[tokio::test]
    async fn a_copy_answered_by_its_own_source_numbers_no_copy() {
        let (_who, heard, built, _request) = create_step_answered(
            "copy-item",
            COPY_CALLBACK,
            CreateReply {
                item: THE_SCRIPT,
                folder: THE_FOLDER,
                approved: true,
            },
            CopyInventoryItem::ID,
            Built {
                script: Some(THE_SCRIPT),
                folder: Some(THE_FOLDER),
                ..Default::default()
            },
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert_eq!(
            verdict,
            Verdict::Fail,
            "the region handed the script back as its own copy and the row was not a FAIL: {note}"
        );
        assert!(
            built.copy.is_none(),
            "the copy step stored the item it copied as the copy, and the move and delete steps then operate on the original: {:?}",
            built.copy
        );
    }

    /// A copy the region stored **in the root** is not a copy of the folder, and
    /// the folder the reply names is read rather than discarded.
    ///
    /// The review's second finding, second half. The reply carries the folder the
    /// item actually went into (`LLClientView.cs` 2889 at Pin10 `7dbaf74dd6`,
    /// `FolderID = Item.Folder`) and the reader dropped it, so a region whose
    /// inventory service did not hold the folder the request named placed the item
    /// in the root instead (`Scene.Inventory.cs` 639, `GetRootFolder`) and the walk
    /// stored it as a copy made in [`THE_FOLDER`]. The move step's witness is the
    /// copy **in the root**, which a copy that started there satisfies before the
    /// move went out -- so the folder is a fact the chain runs on and not a detail
    /// of the reply.
    ///
    /// The root is the nil id here because that is what [`knock_context`] holds,
    /// and [`create_step_answered`] builds its own context.
    #[tokio::test]
    async fn a_copy_answered_in_the_root_is_not_a_copy_of_the_folder() {
        let (_who, heard, built, _request) = create_step_answered(
            "copy-item",
            COPY_CALLBACK,
            CreateReply {
                item: THE_COPIED,
                folder: Uuid::nil(),
                approved: true,
            },
            CopyInventoryItem::ID,
            Built {
                script: Some(THE_SCRIPT),
                folder: Some(THE_FOLDER),
                ..Default::default()
            },
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert_eq!(
            verdict,
            Verdict::Fail,
            "the region stored the copy in the root rather than in the folder it was asked for and the row was not a FAIL: {note}"
        );
        assert!(
            built.copy.is_none(),
            "the copy step stored an item the reply said lives in the root: {:?}",
            built.copy
        );
    }

    /// A copy that started **in the root** is not moved, and the move step says so
    /// rather than fetching a witness the copy already satisfies.
    ///
    /// The same fact as the test above read one step later, and the guard the
    /// review asks for in its own words: "establish that the copy started outside
    /// the root before its presence there can prove a move". [`Built::folder`] is
    /// where the walk keeps it, and the root is the one folder a copy starting
    /// there makes the move's witness vacuous -- the item is in the root before
    /// `MoveInventoryItem` went out, so [`Built::moved`] would be raised by a
    /// region that moved nothing and the delete behind it would prove nothing
    /// either.
    ///
    /// This is the pair to [`a_delete_with_no_proved_move_is_not_knocked`], which
    /// holds the same shape down at the next step: that one refuses a delete whose
    /// move proved nothing, and this one refuses the move whose copy proved
    /// nothing.
    #[tokio::test]
    async fn a_copy_that_started_in_the_root_proves_no_move() {
        let (mut owner, _region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let mut built = Built {
            copy: Some(THE_COPIED),
            folder: Some(context.root),
            ..Default::default()
        };
        let mut draws = Draws::new(0x967);
        let step = crate::first_hour::Step::find("move-item").expect("the walk knocks on it");
        match knock(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await
        {
            Knock::Unready(how) => assert!(
                how.contains("root"),
                "the move step refused for a reason that does not name the root: {how}"
            ),
            Knock::Fetched(heard) => panic!(
                "a copy the region stored in the root was moved anyway and a witness was fetched for it: {:?}",
                heard.answer
            ),
            Knock::Sent(_) | Knock::Heard(_) | Knock::Untried(_) | Knock::Refused(_) => {
                panic!("the move step did not reach its own guard")
            }
        }
    }

    /// A fetch that answers **after** the step's own deadline is not the witness.
    ///
    /// The review's fifth finding: the HTTP request ran to completion after the
    /// deadline check, so a valid reply held for 16 seconds was accepted at
    /// `tools/bot/src/scenario/first_hour.rs` 2642 by a step that allows 15
    /// (`crate::first_hour::STEP_WAIT` at `tools/bot/src/first_hour.rs` 46). The
    /// reviewer delayed a response by 16 seconds and the walk took it.
    ///
    /// The wait's deadline is the only deadline there is: the shared client allows
    /// 90 seconds at `tools/bot/src/login.rs` 121, and the request runs on that one.
    /// A reply that arrives past the wait's own budget is a region that answered
    /// late, which is the silence the deadline already reads and the
    /// [`Verdict::Missing`] a gaps line can excuse -- and the witness below is a
    /// negative, so a late answer to it is the one shape where accepting a late
    /// reply costs a PASS rather than a FAIL.
    ///
    /// The body is the pin's own empty folder: `items` present and empty
    /// (`FetchInvDescHandler.cs` 216 at Pin10), which [`root_reply`] builds and
    /// which [`first_hour_inventory::read_fetch`] reads. So the only thing between
    /// this row and a PASS is the clock.
    #[tokio::test]
    async fn a_fetch_that_answers_after_the_deadline_is_not_the_witness() {
        let (mut owner, _region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let root = context.root;
        let (url, server) = serve_llsd_after(Duration::from_secs(16), root_reply(root, &[])).await;
        owner.plant_caps(fetch_caps(url));
        let mut built = Built {
            copy: Some(THE_COPY),
            folder: Some(THE_FOLDER),
            moved: true,
            ..Default::default()
        };
        let mut draws = Draws::new(0x967);
        let step = crate::first_hour::Step::find("delete-item").expect("the walk knocks on it");
        let observed = step_once(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await;
        server.abort();
        assert_eq!(
            observed.verdict,
            Verdict::Missing,
            "the stub answered a root with no items after the step's own 15 s had gone and the row read: {} / {}",
            observed.verdict,
            observed.note
        );
    }

    /// A door reached with **no standing box** blames the walk and not an unsent
    /// prim request.
    ///
    /// The review's seventh finding. With no reply to the setup rez, the contents
    /// step recorded MISSING although it never sent `RequestTaskInventory`: the
    /// early returns at `tools/bot/src/scenario/first_hour.rs` 1888 and 1915
    /// handed [`Built::standing`] `None`'s heard straight to [`Knock::Heard`], and
    /// [`resolve`] reads an empty heard as silence from a region -- the one verdict
    /// that means a request actually went out and came back nothing
    /// ([`Verdict::Missing`]).
    ///
    /// Nothing went out here either. The box is the step's own setup: [`standing_box`]
    /// rezzes one, waits for the update that names it, and only then does the door
    /// send. A silent region reported no box, so the door had no prim to ask about
    /// and the honest row is a FAIL that says the box was missing and not a MISSING
    /// that blames a door for a request it never received.
    ///
    /// The heard is kept when it carries an error, because then [`resolve`] already
    /// reads it as a circuit failure and the two rows would say the same thing.
    #[tokio::test]
    async fn a_contents_step_with_no_standing_box_blames_no_unsent_request() {
        let (mut owner, _region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut built = Built::default();
        let mut draws = Draws::new(0x967);
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let step =
            crate::first_hour::Step::find("open-object-contents").expect("the walk knocks on it");
        let observed = step_once(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await;
        assert_eq!(
            observed.verdict,
            Verdict::Fail,
            "no box rezzed, so no `RequestTaskInventory` went out, and the row read: {} / {}",
            observed.verdict,
            observed.note
        );
        assert!(
            observed.note.contains("box"),
            "the row does not say the box was missing: {}",
            observed.note
        );
        assert!(
            built.standing.is_none(),
            "the door recorded a box the region never reported: {:?}",
            built.standing.map(|standing| standing.local)
        );
    }

    /// The same door on the land side: a parcel selection with no standing box is
    /// not an unanswered parcel request.
    ///
    /// [`a_contents_step_with_no_standing_box_blames_no_unsent_request`] for the
    /// second of the two, and for a reason of its own beyond symmetry. `select-land`
    /// sends **two** requests before the one it is judged on -- the recount first,
    /// because the select walks `primsOverMe` and an empty list sends nothing at
    /// all (`LLClientView.cs` 6928), and the recount is the request that rebuilds
    /// it from nothing; `world.rs`'s note on the builder carries the pin's lines
    /// for the select and the recount -- and its arm is a separate early return
    /// rather than a shared one. A fix at the contents door alone left this one
    /// recording MISSING for a `ForceObjectSelect` the box's absence had already
    /// made unsent.
    #[tokio::test]
    async fn a_land_step_with_no_standing_box_blames_no_unsent_request() {
        let (mut owner, _region) = loopback().await;
        let (mut chat, _observer) = loopback().await;
        let mut built = Built::default();
        let mut draws = Draws::new(0x967);
        let context = knock_context();
        // Q937's four steps are not the ones these tests knock on, so the context
        // they carry is the one with neither a folder nor a capability.
        let q937 = q937::Context::unready(reqwest::Client::new());
        let step = crate::first_hour::Step::find("select-land").expect("the walk knocks on it");
        let observed = step_once(
            &harness(),
            &mut owner,
            &mut chat,
            step,
            &context,
            &mut built,
            &mut draws,
            &q937,
        )
        .await;
        assert_eq!(
            observed.verdict,
            Verdict::Fail,
            "no box rezzed, so no parcel selection went out, and the row read: {} / {}",
            observed.verdict,
            observed.note
        );
        assert!(
            observed.note.contains("box"),
            "the row does not say the box was missing: {}",
            observed.note
        );
    }
}
