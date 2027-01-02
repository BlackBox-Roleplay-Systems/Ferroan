// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q893, row P4.G14.1c1: the driver for the two `script-teleport-*` rows.
//!
//! The recording type, its bounded reader and the verdict on a pair live in
//! [`crate::local_teleport`], because both sides of the comparison read that
//! module and a rule written twice is a rule that drifts. What is here is the
//! half that needs a region: log in as the chat account, read where the region
//! put the avatar, ask the object's script twice and write down what came back.
//!
//! Two rows share this driver and the parcel seed each installs is the
//! difference between them. `script-teleport-narrow` runs on
//! `fixtures/regionstore/ban-neighbour.sql`, whose west parcel bans the chat
//! account beside an east neighbour that refuses nobody; `script-teleport-refuse`
//! runs on `fixtures/regionstore/ban-all.sql`, whose one parcel covers all 4096
//! cells and bans the same account, so no cell of the region is left to narrow
//! into. Both install `fixtures/scripted-objects/local-teleport`, whose script
//! calls `osLocalTeleportAgent` on the avatar that spoke to it.
//!
//! The second row runs on the Ferroan region alone, and not because the harness
//! could not run it there. The pinned region puts its own land rule over the
//! spawn position before the avatar is in the region at all, so a seed that bans
//! the account on every parcel refuses the login and the script door never fires;
//! the constant that message is held in, beside the one the `limits` row uses,
//! carries the pin's structure. The run uncovered a divergence of its own -- the
//! pinned region refuses that login and Ferroan admits it -- and the divergence is
//! at the login and not at the door, which Ferroan answers the way the pin's
//! `LocalTeleport` answers it.
//!
//! # This is the real path and not a probe
//!
//! The item's first ask was a way to run the script door on a live region of both
//! servers, and said that if a bot can rez an object whose script calls
//! `osLocalTeleportAgent` then that is the real path and a probe leg is only for
//! when that is impossible. Q895 (row P4.20d3c) built the general way to place
//! scripted objects in a region of either server, and the manager's note of
//! 28 December 2026 named it for this item and said not to build a second way.
//! So no probe leg is added here and none is owed, and the premise that made one
//! necessary -- that the bot carries no LSL -- is recorded as false in
//! `docs/testing/entries/honest-status/076-the-land-rule-and-the-script-door-q511c.md`.
//!
//! # What one leg records
//!
//! Seven things, of which the first three and the last are the four the item asks
//! for, the fourth and fifth are the two a refusal cannot do without, and the
//! sixth is the one the review's fourth finding added:
//!
//! * the position **before**, which is either the arrival the region posted in
//!   `AgentMovementComplete` or the position the previous leg's own packet
//!   carried,
//! * the position **after**, which is `TeleportLocal`'s own `info.position` and
//!   nothing else. `ScenePresence.LocalTeleport` (`ScenePresence.cs` 1909-2000
//!   at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) writes
//!   `AbsolutePosition = newpos` and then sends that same `newpos` at 1988, so
//!   the packet is the region's statement of where the avatar went and not the
//!   bot's expectation of it,
//! * **whether a local-teleport packet was sent**, which is the same fact read
//!   as an absence: a refusal returns at 1940, before the send gate at 1955, so
//!   nothing arrives inside the leg's bound and the field says `none`,
//! * the **observed position**, which is the region's own `ObjectUpdate` or
//!   `ImprovedTerseObjectUpdate` block for this avatar inside the leg's bound,
//!   the first of them, read without asking for any packet. The two absence
//!   fields are different statements and only together they are a fact:
//!   `LocalTeleport` returns at 1940 before the send gate, so a refusal sends
//!   nothing, but so does a leg whose avatar never moved and whose region simply
//!   had no update block to send -- and it is the second that a review's private
//!   build produced, where the avatar was moved a metre east by hand with no
//!   packet and the region recorded the new figure at 129.00021 against the old
//!   128.00021 while the live scenario still passed. `after` cannot carry that,
//!   because it is `TeleportLocal`'s payload and not the region's measure of the
//!   avatar.
//! * the **observed position at or after the answer**, the same blocks read a
//!   second time from the object's answer line onwards, and the one of the two
//!   observed figures that cannot predate the call. The first can, and the
//!   difference between them was measured on the refuse case of 1 January 2027,
//!   which gave the script 750 ms between hearing the ask and calling the door:
//!   the ask at 0 ms, a terse block at 314 ms reading `128.00021 128.00021
//!   26.049849`, the object's answer at 752 ms, and a block 17 ms after that
//!   answer reading `255.5 128.00021 26.040142`, with the blocks every 91 ms
//!   after it carrying the avatar down to the floor. That figure is the region's
//!   own enforcement and not the door's: the refusal wrote the pose a metre east
//!   with no packet, which put the avatar on banned land, and under `ban-all.sql`
//!   `get_nearest_allowed_position` finds no allowed parcel under it and falls
//!   through to `Scene.GetNearestRegionEdgePosition` (`Scene.cs` 6259-6287), the
//!   nearer edge pair at 0.5 m inside it -- `size_x - 0.5`, 255.5 m for a 256 m
//!   region, with the avatar's own Y kept. A recorder that keeps the first block
//!   of the window keeps the first figure, discards the second and every block
//!   after it, and writes a row the control writes to the byte: the mutated warm
//!   row and the unmodified control's warm row of that day are identical, all 225
//!   bytes of them, answer and absent teleport packet and observed figure alike.
//! * the **farthest observed position**, which is the greatest distance from the
//!   position **before** that **any** block the region read inside the bound put
//!   the avatar, kept as the position that reached it and not as the distance. The
//!   two above are each the **first** block of a window, and the post-answer window
//!   stays open for [`SETTLE_AFTER_ANSWER`] after the object's line, so the review's
//!   fourth finding is a settling block 17 ms after the answer followed by a moved
//!   block 108 ms after it with Y and Z unchanged: the first fills the field above
//!   with `128.00021`, the second is discarded, and the row a refusal writes carries
//!   eleven millimetres of settling over a metre of travel. A maximum over the whole
//!   window is never below either first, so
//!   [`refuse_a_refusal_that_witnessed_a_move`] reads this one and not the pair,
//!   and the guard cannot be hidden behind a settle.
//! * the **script's answer**, the fixed line the object says after the call
//!   returned.
//!
//! The last of those witnesses that the call ran and is not a report of its
//! outcome, and the reason is in the pin: `LocalTeleport` discards the sentence
//! `TestLandRestrictions` hands it (`out string _` at 1940), so a refusal and a
//! narrowing are silent alike and the script has nothing to say about either.
//!
//! A leg with no packet therefore records `-` for the position after and not a
//! repetition of the position before. Repeating it would be the bot claiming the
//! region confirmed a position it never sent. The witness that the avatar stood
//! still is the absence of the packet inside the bound beside an observed
//! position that did not move, and the answer line that says the call returned.
//! The observed figures are not compared where a packet was sent, because there
//! the avatar is in flight: the warm leg's door says `150 128 30` and the
//! region's first block for the avatar reads `150 128 29.455175`, half a metre
//! below, because the avatar is falling. [`crate::local_teleport::compare`]
//! judges them only where neither side's door moved the avatar, and it turns the
//! three of them on together under that one condition: where a packet was sent
//! the avatar is in flight on both sides of the answer, so a figure on either side
//! is where it fell to and not what the door decided.
//!
//! The witness named there is a rule and not only an absence, and the rule is the
//! driver's: a leg whose door sent no packet is a leg whose avatar was still for
//! the whole of its window, so the farthest block the region read inside it has to
//! sit within [`STILL_MILLIMETRES`] of the figure the leg started from, and
//! [`refuse_a_refusal_that_witnessed_a_move`] refuses a silent leg whose own
//! farthest figure travelled further than that. It refuses on the side that
//! recorded it and not on a pair [`crate::local_teleport::compare`] would have to
//! build, because `compare` turns the observed fields off wherever either door sent
//! a packet and the refused case -- the only one that records `none` twice -- is
//! the one pair the harness refuses before it reaches the comparator. A review's
//! private build is the shape it catches: a metre east under a refusing door, the
//! window's first block taken before the call and the block that carried the move
//! taken after it, and a recorder that kept only the first wrote the control's own
//! row. A second review found the same metre hidden the other way round, a settling
//! block 17 ms after the answer and the moved block 91 ms after that one inside the
//! same open window, which is the shape the farthest field is for.
//!
//! # Why the object stands where it stands
//!
//! Chat is bounded by distance: `WorldCommModule.cs` 103 at Pin10 carries
//! `m_saydistance = 20`, applied strictly at 737, and `ChatModule.cs` 47 carries
//! the same default. The ask travels from the avatar to the object and the answer
//! from the object to the avatar, so both legs need the avatar inside
//! [`crate::scripted_objects::SAY_RANGE`] of it, and the region puts the chat
//! account at `(128, 128, 30)`: `ARRIVE_AT` in `scenario.rs`, the figure the
//! harness itself arrives at and the one the tests below measure from, and the
//! position `script_teleport.rs`'s `HOME_SEED` seeds the same account to. The set
//! stands the object at `[140, 128, 26.5]`, 12 m from the arrival, 10 m from the
//! warm target and 11.51 m from the narrowing the test target produces, so no leg
//! of either row needs the avatar moved by anything other than the door under
//! test. The tests read the object's position, the two targets, the four lines
//! and the flags out of the committed set and the source it names rather than
//! restating them, so a fixture that moved the object or a target reddens in this
//! module and not on the grid.
//!
//! [`run`] measures the arrival rather than assuming it and refuses with both
//! figures named when the object stands outside the range the witness keeps in
//! hand. A silent object 40 m away would otherwise read as a door that did not
//! fire, which is the one wrong answer this row cannot afford: it would look
//! exactly like the region's refusal.
//!
//! # The viewer's own teleport is not the witness
//!
//! Nothing here moves the avatar with a `TeleportLocationRequest`. The witness
//! does, in [`crate::scripted_objects::walk`], and for its own reason: it is
//! repositioning an avatar so a chat line can be heard, and the packet under test
//! is not the packet it sends. Under `ban-all.sql` every cell of the region is
//! banned, so a viewer-side teleport is itself subject to the land rule under
//! test, and using one to set up that test would let the region's refusal of the
//! setup read as the region's answer to the door.

use std::path::Path;
use std::time::{Duration, Instant};

use ferroan_protocol::IncomingPacket;
use glam::Vec3;

use crate::local_teleport::{Leg, Recording, point};
use crate::session::Session;
use crate::world;

use super::{Harness, STEP, enter, leave};

/// The warm ask: a target inside the free east parcel of `ban-neighbour.sql`. It
/// is the control that says the door moves an avatar at all, and the same call is
/// refused under `ban-all.sql`, which is what makes that row's refusal a fact
/// about the land rule and not about a script that never fired.
pub const ASK_WARM: &str = "ferroan local-teleport warm";

/// The tested ask: a target deep inside the banned west parcel, or -- under
/// `ban-all.sql` -- inside the one parcel that refuses every cell of the region.
pub const ASK_TEST: &str = "ferroan local-teleport test";

/// The two fixed lines the object says after each call returned. The set's script
/// carries the same strings
/// (`fixtures/scripted-objects/local-teleport/teleport.lsl`), and the tie between
/// the two is read and not recalled: the tests below parse the committed source
/// and require all four of the scenario's lines to be the source's own, and
/// `xtask/src/scripted_objects.rs` holds the set's `witness` line against it
/// separately, refusing a set whose source does not carry it.
pub const ANSWER_WARM: &str = "ferroan local-teleport asked warm 150 128 30 2";
pub const ANSWER_TEST: &str = "ferroan local-teleport asked test 40 128 30 2";

/// How long a leg runs, in milliseconds, beside the `Duration` below so that
/// [`LEG_BUDGET`] can be the sum of the two in a `const`.
const LEG_MILLIS: u64 = 15_000;

/// How long a leg runs. The witness's `LAND` is the same 15 s for a wait it also
/// has to walk to; this object needs no walking, so the figure is kept and the
/// reason it is not smaller is that a bound too small reports a region that is
/// slow as a region that is wrong.
const LEG: Duration = Duration::from_millis(LEG_MILLIS);

/// How long the arrival is given. `script_teleport.rs`'s `SETTLE` is the same
/// 15 s for the same wait on the same packet; the witness's `ARRIVAL` is 10 s.
const ARRIVAL: Duration = Duration::from_secs(15);

/// How much of [`crate::scripted_objects::SAY_RANGE`] this scenario keeps in
/// hand. The witness's `SLACK` is 2.0 m and its own gate is `SAY_RANGE - SLACK`;
/// the same figure is used here so that an object at the edge of range is refused
/// by both halves on the same number rather than by one of them a metre early.
const SLACK: f32 = 2.0;

/// How far a leg whose door sent no packet may have its own observed figure move
/// and still be a leg whose avatar stood still, in millimetres, beside the
/// `u64` form `ferroan_diag` reports under [`ferroan_diag::BOT_LOCAL_TELEPORT_STILL`],
/// the way `scenario.rs` keeps `HOP_STILL_LIMIT` and its millisecond form beside
/// each other for the same reason.
///
/// The band is measured at both ends and neither end is a tolerance. Below it, the
/// largest drift any of the four kept recordings of 1 January 2027 shows between a
/// leg's `before` and the first block inside its window is 10.1 mm, in Z, and it
/// is the avatar settling and not the door, so the bound is fifty times the
/// largest healthy figure and the guard's own test drives the measured figure.
///
/// That lower end is measured over **first** blocks and the figure the guard reads
/// is the maximum over every block of the window, so 10.1 mm is a lower bound on
/// what the guard sees and not the figure itself. The margin is what carries the
/// difference, and the recording is what would show it: `observed_furthest` is a
/// field of the row, `live compare` prints it on both sides, and a leg whose
/// region reported the avatar drifting further inside its own window than its first
/// block showed is now a leg whose drift is written down.
/// Above it, a review's private build moved the avatar **one metre** east under a
/// door that refused, and a metre is the smallest move this row has to catch: half
/// a metre catches it where a metre would not, because the comparison is strict.
/// The region's own enforcement works in the same 0.5 m --
/// `Scene.GetNearestRegionEdgePosition` (`Scene.cs` 6259-6287) puts a refused
/// avatar on the nearer edge pair at 0.5 m inside it -- and the move it made
/// measured 127.5 m.
///
/// The one healthy figure above the bound belongs to a leg that **sent** a packet
/// and is why those legs are skipped: the narrowing's warm leg lands at
/// `150 128 30` and the region's first block for the avatar reads
/// `150 128 29.455175`. That block is 0.545 m below the landing, and 45 mm past
/// this bound only on that measure; the guard measures from the leg's own `before`
/// at `128.0001 128.0001 26.059996`, where the same block is 22.3 m out and is
/// what the skip is for, the avatar being in flight. A leg asked from the air is
/// the only other route into the guard's domain and neither committed seed asks one.
const STILL_MILLIMETRES: u64 = 500;

/// How long a leg runs on after the answer line, in milliseconds, beside the
/// `Duration` below so that [`LEG_BUDGET`] can be the sum of the two in a `const`.
const SETTLE_AFTER_ANSWER_MILLIS: u64 = 1_500;

/// How long a leg runs on after the answer line, for a packet the region sends
/// behind it. One `TeleportLocal` is one packet on one circuit and 1.5 s is
/// fifteen drive steps, which is the region's frame loop its turn at least once.
const SETTLE_AFTER_ANSWER: Duration = Duration::from_millis(SETTLE_AFTER_ANSWER_MILLIS);

/// The longest one leg may run: its own [`LEG`] and the one extension the first
/// answer line buys. [`Window`] cannot be pushed past it by any inbound packet,
/// which is the property this constant names and the one a region that keeps
/// relaying the answer line would otherwise break.
const LEG_BUDGET: Duration = Duration::from_millis(LEG_MILLIS + SETTLE_AFTER_ANSWER_MILLIS);

/// One leg's wait window, and the reason its end is an instant and not a promise
/// renewed by whatever arrives.
///
/// The ask gets [`LEG`]. The first answer line buys [`SETTLE_AFTER_ANSWER`] more,
/// for the packet the region may send behind it, and that is the only extension
/// this window has: a second, a third or a hundredth matching line is heard and
/// recorded and renews nothing, and the one renewal is clamped to [`LEG_BUDGET`]
/// besides, so the leg has an absolute end whatever arrives.
///
/// Re-arming on every match instead would leave the leg with no absolute end. The
/// ask is a channel-0 chat the object listens for and the region relays, so a
/// region that keeps saying that line -- relaying it back, or a script that loops
/// on it -- would hold the drive loop alive past [`LEG`] and past
/// [`SETTLE_AFTER_ANSWER`] for as long as it kept saying it. Every other wait in
/// this harness ends on an instant and so does this one: the witness's
/// `ARRIVAL + FIRST + N x (LAND + VISIT) + LAND`, [`arrival`]'s [`ARRIVAL`], and
/// `script_teleport.rs`'s own `SETTLE`, which never re-arms.
struct Window {
    /// The instant the ask went out, and the one the budget is measured from.
    opened: Instant,
    /// The instant the drive loop stops at, once renewed by the first answer.
    settle: Instant,
    /// Whether the one renewal has been spent.
    spent: bool,
}

impl Window {
    /// A window opened by an ask sent at `now`.
    fn new(now: Instant) -> Self {
        Self {
            opened: now,
            settle: now + LEG,
            spent: false,
        }
    }

    /// The object's answer line arrived at `now`. The first one renews the window
    /// once; every later one renews nothing.
    fn answer(&mut self, now: Instant) {
        if self.spent {
            return;
        }
        self.spent = true;
        // Clamped to the budget as well as spent once, so that the absolute end is
        // a property of the window and not of the order the two rules happen to be
        // written in: no renewal, whoever adds one later, can reach past it.
        self.settle = std::cmp::min(now + SETTLE_AFTER_ANSWER, self.opened + LEG_BUDGET);
    }

    /// Whether the window has run out.
    fn expired(&self, now: Instant) -> bool {
        now >= self.settle
    }
}

/// Which avatar blocks in a packet are this session's, and the local id the region
/// has most recently numbered it under.
///
/// A terse block carries no full id at all, so the local id has to be learned from
/// a full `ObjectUpdate` block that does, and the id is learned here rather than
/// inside [`leg`] for two measured reasons.
///
/// The region renumbers the avatar between the block that arrives with the login
/// and the one that follows its `AgentMovementComplete`: 347586010 then 347586012
/// on one run, 686144098 then 686144100 on the next. The newest wins and the
/// older is dropped rather than kept, because a stale id is not necessarily free
/// and a terse block matching one that another avatar had taken would be read as
/// this avatar's move.
///
/// And no full block arrives inside either leg's window: the block that follows
/// the movement complete arrives about a second and a half before the first ask,
/// so an id learned inside a window would be learned only on a run whose region
/// renumbered again. The wait is created before [`arrival`] and fed by it and by
/// both legs, which is the whole span the region's blocks arrive in.
struct Observer {
    /// The agent the session logged in as, which is the full id of the blocks that
    /// are its.
    agent: uuid::Uuid,
    /// The local id the region has most recently numbered it under, and `None`
    /// until a full block has been seen.
    id: Option<u32>,
}

impl Observer {
    /// An observer for the agent `agent`, with no id learned yet.
    fn new(agent: uuid::Uuid) -> Self {
        Self { agent, id: None }
    }

    /// The position of the first block in `packet` that is this session's avatar,
    /// learning the id from any full block the packet carries.
    ///
    /// `None` is not the absence of a move: it is the absence of a block this
    /// observer could attribute, which happens before the first full block and on
    /// a region that sends none. The position of a *later* block is not taken when
    /// an earlier one has already been recorded, because a leg's figure is where
    /// the region first put the avatar and not where it had reached by the bound's
    /// end -- the warm leg of the narrowing falls 8.3 m inside its own window and
    /// the last block would record the floor.
    ///
    /// Each kind of block is attributed by its own rule and not by the other's. A
    /// full block carries the agent's full id, so its fullness says nothing about
    /// whose it is: [`world::avatar_planes`] hands back every avatar block in the
    /// packet, and one from a region holding a second avatar carries two full
    /// blocks, the first of which would otherwise be read as this avatar's -- and
    /// it is the field [`crate::local_teleport::compare`] judges on a refused leg.
    /// A terse block carries no id at all, so the local id learned from a full one
    /// is the only rule it has.
    ///
    /// The two rules are branched on and not OR-ed, because the terse rule is the
    /// weaker of the two and the region renumbers. A full block for a *different*
    /// avatar that carries the local id this agent was most recently numbered under
    /// would be read as this avatar's position under an OR, and that is the
    /// collision the struct's own doc names when it says a stale id is not
    /// necessarily free. A full block is asked for its full id and for nothing
    /// else, so the branch cannot lose this agent's own block, which carries the
    /// full id the same loop learns the local id from.
    fn note(&mut self, packet: &IncomingPacket) -> Option<Vec3> {
        let mut found = None;
        for plane in world::avatar_planes(packet) {
            if plane.full_id == self.agent {
                self.id = Some(plane.local_id);
            }
            let mine = if plane.full {
                plane.full_id == self.agent
            } else {
                Some(plane.local_id) == self.id
            };
            if found.is_none() && mine {
                found = Some(plane.position);
            }
        }
        found
    }
}

/// What one leg's drive loop keeps while it runs, and the one boundary that
/// divides two of its three observed figures.
///
/// The leg is a send and a loop; everything the loop *decides* is here, and it is
/// here as a type so that the decision can be read over encoded packets without a
/// session, a region or a clock. [`leg`] keeps the send, the drive and the
/// assembly of the [`Leg`], and this keeps the reading.
///
/// The type exists for the three region figures. `observed` is the first block of
/// the window and `observed_after_answer` the first at or after the object's
/// answer line, and the two differ by nothing but the instant the object spoke: on
/// a refusal the region writes the pose and returns **before** the send gate at
/// `ScenePresence.cs` 1955, so a block from before the call cannot establish what
/// the call did and a block from after it can. Both are read out of the one window
/// and the answer is the boundary between them. `observed_furthest` is the third
/// and it is a maximum over the whole window rather than a first of either half:
/// the window stays open for [`SETTLE_AFTER_ANSWER`] after the answer, so a region
/// that reports a settling position and then a moved one fills
/// `observed_after_answer` with the settling and discards the move, and only a
/// figure taken over every block sees both.
struct Drain {
    /// The object whose line divides the window in two.
    object: uuid::Uuid,
    /// That line, compared exactly against every `ChatFromSimulator` the window
    /// holds.
    answer: String,
    /// Where the avatar stood when the ask went out, and the figure
    /// `observed_furthest` measures every block against. Held here and not passed
    /// to [`note`] because the leg's `before` is the same figure and a drain that
    /// had to be told it again per packet could be told a second one.
    before: Vec3,
    /// The `TeleportLocal` the door sent, and the last of them should the window
    /// hold more than one: one ask is one call and one call is one packet, so the
    /// last is where the avatar came to and not where it started.
    landed: Option<Vec3>,
    /// The `TeleportFailed` the window ends on, a later one displacing an earlier,
    /// which this door does not send.
    failed: Option<String>,
    /// The first avatar block in the window, on either side of the answer.
    observed: Option<Vec3>,
    /// The first avatar block at or after the answer, and `None` when the object
    /// said nothing inside the window -- which is not the absence of a move but
    /// the absence of a boundary to measure one against.
    observed_after_answer: Option<Vec3>,
    /// The avatar block of the window that sits farthest from [`Drain::before`],
    /// and `None` when the window holds no block this observer could attribute.
    ///
    /// One position and not a distance, and not a collection: the farthest is kept
    /// while a strictly farther block replaces it, so the figure is bounded by the
    /// leg's own bound whatever the region sends inside it, and the block itself is
    /// kept so that the row a refusal writes names a position the region sent.
    observed_furthest: Option<Vec3>,
    /// The object's answer line, heard once and renewed by no later one.
    heard: Option<String>,
    /// The window's own end, which the first answer renews once: see [`Window`].
    window: Window,
}

impl Drain {
    /// A drain for the leg whose ask went out at `now` from `before` and whose
    /// object answers with `answer`.
    fn new(now: Instant, before: Vec3, object: uuid::Uuid, answer: &str) -> Self {
        Self {
            object,
            answer: answer.to_string(),
            before,
            landed: None,
            failed: None,
            observed: None,
            observed_after_answer: None,
            observed_furthest: None,
            heard: None,
            window: Window::new(now),
        }
    }

    /// One inbound packet of the window, at `now`.
    ///
    /// The answer is read first and the blocks after it, so that a packet carrying
    /// both would be counted on the answer's side, which is the side the script's
    /// own order puts it on: `osLocalTeleportAgent` returns before the `llSay` that
    /// follows it, so a block the region sent behind the call arrives with or after
    /// the line. No packet this door reads carries both -- `ChatFromSimulator`
    /// carries a line and `ObjectUpdate` carries blocks -- so the order is the
    /// script's and not one a packet could put to the test.
    ///
    /// The observer is passed in and not held, because [`arrival`] feeds the same
    /// one before the legs run and the local id it learns there is the id both
    /// halves of the record are matched by.
    fn note(&mut self, packet: &IncomingPacket, observer: &mut Observer, now: Instant) {
        if let Some((_, source, chat_type, message)) = world::chat_heard(packet)
            && chat_type == world::CHAT_SAY
            && source == self.object
            && message == self.answer
        {
            self.heard = Some(message);
            self.window.answer(now);
        }
        if let Some(position) = world::teleport_landed(packet) {
            self.landed = Some(position);
        }
        // The two door figures keep the **last** of their kind in the window and the
        //    two region figures the **first**, and that split is [`leg`]'s own from
        //    before the drain was lifted out of it and not one this round makes: the
        //    region's blocks repeat every 91 ms and the first of them is the figure
        //    the row is about, while the door sends one packet of each kind per call.
        if let Some(reason) = world::teleport_failure(packet) {
            self.failed = Some(reason);
        }
        // One call feeds all three figures, so none of them can come from a block
        // the other two did not see, and it is not guarded on `observed`: a packet
        // that carries no block of its own still carries the id, and the id is what
        // the next packet's blocks are matched by.
        let seen = observer.note(packet);
        self.observed = self.observed.or(seen);
        if self.heard.is_some() {
            self.observed_after_answer = self.observed_after_answer.or(seen);
        }
        // The third figure is a maximum over every block of the window and not a
        // first of either half of it, which is the fact the review measured: the
        // window stays open a second and a half past the answer, so a settling
        // block at 17 ms and a moved block at 108 ms fill `observed_after_answer`
        // with the settling and discard the move, and the guard that reads it sees
        // an avatar that never left its starting position. Strictly greater and not
        // greater or equal, so a tie keeps the earlier block and the figure is a
        // function of what the region sent and not of the order two equal figures
        // were read in.
        if let Some(position) = seen {
            let reached = (position - self.before).length();
            let farther = self
                .observed_furthest
                .is_none_or(|kept| reached > (kept - self.before).length());
            if farther {
                self.observed_furthest = Some(position);
            }
        }
    }

    /// Whether the window has run out.
    fn expired(&self, now: Instant) -> bool {
        self.window.expired(now)
    }
}

/// One leg of [`run`]: send the ask from wherever the avatar stands, then drive
/// the session until the answer has arrived or the bound passes, keeping every
/// `TeleportLocal` the window holds, the first avatar block it carries on either
/// side of the answer, and the farthest block of the whole window measured from
/// where the ask went out.
///
/// The packet is collected for the whole window and the window runs on for
/// [`SETTLE_AFTER_ANSWER`] past the answer line, because the call is synchronous
/// inside the script event: the region has usually sent the packet before the
/// object's `llSay` reaches the bot, but a region that sends it behind the line
/// would still be inside the window, and a wait that stopped at the answer would
/// collect nothing and record a door that fired as a door that did not. That
/// extension is spent once, at the first answer line, and [`LEG_BUDGET`] is the
/// longest the leg can run: see [`Window`].
///
/// The blocks are collected apart from the packet, and for a fact the packet
/// cannot carry: `LocalTeleport` returns at 1940 before the send gate, so a
/// refusal sends nothing, but so does a leg whose region simply had no block to
/// send, and the second is what a review's private build produced when the avatar
/// was moved a metre east by hand with no packet. See [`Observer`]. What the first
/// block cannot carry on its own is *which side of the call* it arrived on, and
/// that is what [`Drain`] reads the answer for. What neither first can carry is a
/// move the region reported **second**: the review measured a settling block 17 ms
/// after the answer and a moved block 108 ms after it, and a recorder that keeps
/// the first of each half writes the control's own row over a metre of travel.
/// Hence [`Leg::observed_furthest`], which is the maximum over every block of the
/// window and not a first of either half of it.
async fn leg(
    session: &mut Session,
    name: &'static str,
    ask: &str,
    answer: &str,
    object: uuid::Uuid,
    before: Vec3,
    observer: &mut Observer,
) -> Result<Leg, String> {
    let mut request = world::say(session.agent(), ask);
    request.chat_data.channel = 0;
    session
        .send(&request, true)
        .await
        .map_err(|error| error.to_string())?;
    let mut drain = Drain::new(Instant::now(), before, object, answer);
    while !drain.expired(Instant::now()) {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            drain.note(&packet, observer, Instant::now());
        }
    }
    if let Some(reason) = drain.failed {
        return Err(format!(
            "the {name} leg came back with a TeleportFailed, {reason:?}, which this door does not \
             send: ScenePresence.LocalTeleport (ScenePresence.cs 1909-2000 at Pin10) returns at \
             1940 on a refusal without one"
        ));
    }
    Ok(Leg {
        name,
        before: [before.x, before.y, before.z],
        after: drain.landed.map(|landed| [landed.x, landed.y, landed.z]),
        observed: drain
            .observed
            .map(|observed| [observed.x, observed.y, observed.z]),
        observed_after_answer: drain
            .observed_after_answer
            .map(|observed| [observed.x, observed.y, observed.z]),
        observed_furthest: drain
            .observed_furthest
            .map(|observed| [observed.x, observed.y, observed.z]),
        packet: drain.landed.is_some(),
        answer: drain.heard,
    })
}

/// The two rows and the scenario this driver serves.
pub async fn run(name: &str, http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let witnesses = &harness.scripted_witnesses;
    if witnesses.len() != 1 {
        return Err(format!(
            "{name} needs the one object of fixtures/scripted-objects/local-teleport and the \
             harness carries {} witness entries: run it with --scripted local-teleport",
            witnesses.len()
        ));
    }
    let expected = &witnesses[0];
    let object_position = Vec3::from(expected.position);
    let (mut session, _login) = enter(http, harness, &harness.chat, "last").await?;
    // Created before the arrival wait and not inside a leg, because the region
    // renumbers the avatar between the block that arrives with the login and the
    // one that follows its `AgentMovementComplete`, both of which arrive inside
    // this wait's polls, and no full block arrives inside either leg's window.
    // See [`Observer`].
    let mut observer = Observer::new(session.agent().agent_id);
    let arrived = match arrival(&mut session, &mut observer).await {
        Ok(position) => position,
        Err(error) => {
            let _ = leave(harness, &mut session, &harness.chat).await;
            return Err(error);
        }
    };
    let gate = crate::scripted_objects::SAY_RANGE - SLACK;
    let distance = (arrived - object_position).truncate().length();
    if distance > gate {
        let _ = leave(harness, &mut session, &harness.chat).await;
        return Err(format!(
            "{name}: the region put the avatar {distance:.1} m from the object at {}, which is \
             outside the pin's [Chat] say_distance of {} m less the {} m this scenario keeps in \
             hand, so neither the ask nor the answer could reach it and a silent object would \
             read as a door that refused; the arrival was {:.3},{:.3},{:.3}",
            point(object_position.into()),
            crate::scripted_objects::SAY_RANGE,
            SLACK,
            arrived.x,
            arrived.y,
            arrived.z
        ));
    }
    let mut before = arrived;
    let mut legs = Vec::new();
    for (leg_name, ask, answer) in [
        ("warm", ASK_WARM, ANSWER_WARM),
        ("test", ASK_TEST, ANSWER_TEST),
    ] {
        // Logged out on the way past, as the arrival and the gate above are. A leg
        // that fails on a send, a drive or a `TeleportFailed` inside its window
        // would otherwise return with the agent still connected, and the region
        // stores where an agent stood when its connection closed and begins a
        // following `enter(…, "last")` -- the form this scenario uses -- there, so a
        // stranded session is a figure the next run inherits and a logout that
        // would have failed is never reported.
        let asked = match leg(
            &mut session,
            leg_name,
            ask,
            answer,
            expected.object,
            before,
            &mut observer,
        )
        .await
        {
            Ok(asked) => asked,
            Err(error) => {
                let _ = leave(harness, &mut session, &harness.chat).await;
                return Err(error);
            }
        };
        if let Some(landed) = asked.after {
            before = Vec3::from(landed);
        }
        legs.push(asked);
    }
    let logged_out = leave(harness, &mut session, &harness.chat).await;
    // Counted before the recording takes the legs, so the run's own line and the
    // file it wrote are read off one measurement and not off two.
    let heard = legs.iter().filter(|leg| leg.answer.is_some()).count();
    let sent = legs.iter().filter(|leg| leg.packet).count();
    let legs_asked = legs.len();
    let path = crate::local_teleport::recording_path(&harness.region_log);
    // Held until after the write below, so the evidence outlives the refusal, and
    // until after `logged_out?`, so a leave that failed is reported as the first
    // thing wrong with the run. All three are raised after the recording is on the
    // disk, because a recording that shows two legs in one place is the evidence
    // for the refusal that says so.
    let silence = refuse_silence(name, &legs, legs_asked, &path);
    let landed = refuse_a_landing_that_moved_nothing(name, &legs);
    let moved = refuse_a_refusal_that_witnessed_a_move(name, &legs);
    let recording = Recording {
        case: name.to_string(),
        side: if harness.home_ferroan {
            "ferroan"
        } else {
            "csharp"
        }
        .to_string(),
        region: harness.region_id.to_string(),
        object: expected.object.to_string(),
        position: expected.position,
        legs,
    };
    std::fs::write(&path, recording.render())
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    logged_out?;
    // The move before the silence, because it is the cause of the silence it can
    // produce: the avatar a refusal left at the region edge is some 115 m from the
    // object and outside the pin's 20 m `[Chat] say_distance`, so the next ask goes
    // unanswered and the run would otherwise report a leg whose script never spoke
    // while the recording beside it says what silenced it.
    moved?;
    silence?;
    landed?;
    Ok(format!(
        "{name}: pass ({legs_asked} legs asked, {heard} answer lines heard, {sent} \
         local-teleport packets sent, the recording is at {})",
        path.display()
    ))
}

/// The legs whose script said nothing, and the refusal they raise.
///
/// A leg that heard no answer witnessed nothing, and the comparison is a function
/// of the pair, so two sides that both missed the same answer would agree about an
/// object that never spoke. A silent leg is therefore an error and not a note
/// appended to a pass, and the error names every leg that was silent, so a reader
/// can tell an object that never spoke from an object that spoke once.
///
/// Pure over the legs and not inline in [`run`], which needs a live harness and a
/// session: a guard only reachable from a grid is a guard no test can delete
/// without going red, and this one is the whole difference between a run that
/// witnessed the door and a run that witnessed silence on both sides.
fn refuse_silence(name: &str, legs: &[Leg], asked: usize, path: &Path) -> Result<(), String> {
    let silent: Vec<&str> = legs
        .iter()
        .filter(|leg| leg.answer.is_none())
        .map(|leg| leg.name)
        .collect();
    if silent.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{name}: {} of {} legs asked and heard no answer ({}), so the object's script never \
         replied and nothing was witnessed about the door; the region recorded what it saw \
         at {}",
        silent.len(),
        asked,
        silent.join(", "),
        path.display()
    ))
}

/// The landings that witness no move, and the refusal they raise.
///
/// Q893's second finding reached the grid as a green. The committed source's
/// tested branch was changed to ask for the warm target, so both legs landed at
/// `150 128 30`, both servers recorded the same two landings, and the comparison
/// agreed -- because it compares the two sides with each other and every static
/// check read a *declaration*, which the mutation left alone.
///
/// [`branch_call`] in the tests below catches the mutation in the fixture. This
/// catches its shape in a recording, and the shape is the same whatever the
/// mutation was: a leg whose door sent a packet and put the avatar back where it
/// already stood, and two legs that landed in one place while asking for two
/// different targets.
///
/// Both hold on the row with no free parcel, whose legs send nothing and are so
/// skipped: a refusal records `-` for the position after, and an absence is not a
/// landing. Pure over the legs and not inline in [`run`], for the reason
/// [`refuse_silence`] gives.
fn refuse_a_landing_that_moved_nothing(name: &str, legs: &[Leg]) -> Result<(), String> {
    for leg in legs {
        let Some(after) = leg.after else { continue };
        if leg.packet && after == leg.before {
            return Err(format!(
                "{name}: the {} leg's door sent a TeleportLocal and put the avatar back where it \
                 already stood, {}, so the packet witnesses a call that moved nothing and the \
                 leg witnesses a door that refused and said so",
                leg.name,
                point(after)
            ));
        }
    }
    let landed: Vec<(&str, [f32; 3])> = legs
        .iter()
        .filter_map(|leg| leg.after.map(|after| (leg.name, after)))
        .collect();
    for (index, (first, first_at)) in landed.iter().enumerate() {
        for (second, second_at) in &landed[index + 1..] {
            if first_at == second_at {
                return Err(format!(
                    "{name}: the {first} and {second} legs both landed at {}, and the two \
                     branches ask for two different targets, so one of the two calls moved the \
                     avatar nowhere",
                    point(*first_at)
                ));
            }
        }
    }
    Ok(())
}

/// The silent legs whose own observed figures moved, and the refusal they raise.
///
/// Q893's third finding is the shape the observed fields exist to catch, and it
/// reaches the comparison as an agreement. A review's private build was given
/// 750 ms between hearing the ask and calling the door on a warm refusal, and the
/// region logged X changing from `128.00021` to `129.00021` under a door that then
/// refused: the capture held X=128.00021 at 342 ms, the script's answer at 751 ms
/// and X=255.5 at 797 ms, and the recorder discarded that later update and every
/// update after it. The mutated run's warm row was then byte-identical to the
/// control's under the same delay and an unmodified region, all 225 bytes of it,
/// and the run failed only on the *next* ask going unanswered -- because the avatar
/// the move left at 255.5 is some 115 m from the object and outside the pin's
/// `[Chat] say_distance` of 20 m.
///
/// Nothing else in the row can see it. [`crate::local_teleport::compare`] turns the
/// observed fields on only where neither side's door sent a packet, and
/// `script-teleport-refuse` is the one case that records `none` twice -- the one
/// whose pair the harness refuses before it reaches `compare`, having no C# side.
/// [`refuse_a_landing_that_moved_nothing`] reads `after`, which a refusal leaves
/// `- - -`. [`refuse_silence`] reads the answer line, which the object says either
/// way. So the guard is on the side that recorded it: a leg whose door sent nothing
/// is a leg whose avatar was still for the whole of its window, and the block the
/// region read inside it therefore has to sit within [`STILL_MILLIMETRES`] of the
/// figure the leg started from.
///
/// The two figures this guard used to read and the one it reads now, and the
/// reason is Q893's fourth finding: the third reached the grid as a green in the
/// same way. Both of them are the **first** block of a window, and the post-answer
/// window stays open for [`SETTLE_AFTER_ANSWER`] after the object's line, so a
/// region that reports a settling position and then a moved one fills
/// `observed_after_answer` with the settling and discards the move. The review
/// measured it on the live refused leg -- an encoded answer, X `128.00021` 17 ms
/// after it and X `129.00021` 108 ms after it, Y and Z unchanged on both, no
/// local-teleport packet at all -- and the row the recorder wrote carried X
/// `128.00021` twice over a metre of travel, which is the same eleven millimetres
/// of settling the healthy recordings show and then the same metre the third
/// finding's private build produced.
///
/// [`Leg::observed_furthest`] is the maximum over every block of the window
/// instead, and a maximum is never below either first taken from the same window,
/// so reading it is strictly stronger than reading the pair and not a third
/// condition beside them: every leg the pair let through is a leg this lets
/// through, and the legs it refuses are the legs one of the two firsts could not
/// see. The first is still read and still recorded, because the finding it catches
/// -- a block taken before the call, `ScenePresence.LocalTeleport` having returned
/// at `ScenePresence.cs` 1940 before the pose was written -- is a fact about a
/// block's timing and not only about its position, and the recording is the
/// evidence the refusal names.
///
/// Pure over the legs and not inline in [`run`], for the reason [`refuse_silence`]
/// gives, and reported under [`ferroan_diag::BOT_LOCAL_TELEPORT_STILL`] because a
/// leg's block is outside input. The report is the one thing in the guard that is
/// not a function of its arguments, and a bound whose hit leaves no readout is a
/// bound a deletion takes away without a trace.
fn refuse_a_refusal_that_witnessed_a_move(name: &str, legs: &[Leg]) -> Result<(), String> {
    for leg in legs {
        // A leg whose door sent a packet is in flight for its whole window and its
        // first block reads below the figure the door wrote: 0.545 m at the landing
        // itself and 8.3 m by the end of the narrowing's warm window. Neither is
        // the figure the bound reads. The bound measures from the leg's own `before`
        // and not from the door, and on that measure this first block is 22.3 m out;
        // the 45 mm past [`STILL_MILLIMETRES`] is that 0.545 m read as the figure,
        // which it is not. A maximum over the window is further still, so the skip is
        // not a relaxation of the bound but the condition it is measured under.
        if leg.packet {
            continue;
        }
        let Some(figure) = leg.observed_furthest else {
            continue;
        };
        let travelled_mm = ((Vec3::from_array(figure) - Vec3::from_array(leg.before)).length()
            * 1000.0)
            .ceil() as u64;
        if travelled_mm <= STILL_MILLIMETRES {
            continue;
        }
        ferroan_diag::refuse(
            ferroan_diag::BOT_LOCAL_TELEPORT_STILL,
            ferroan_diag::Kind::Hard,
            STILL_MILLIMETRES,
            travelled_mm,
            "local-teleport.still",
        );
        return Err(format!(
            "{name}: the {} leg's door sent no TeleportLocal and the farthest of the region's own \
             avatar blocks inside its window put the avatar {:.1} m from where the leg started, {} \
             to {}, past the {} mm a silent leg allows. The figure is `observed_furthest`, the \
             maximum over every block of the window and not the first of either half of it, so a \
             settling report cannot hide the move behind it. ScenePresence.LocalTeleport returns \
             at 1940 on a refusal, before it writes the pose and before the send gate at 1955, so \
             the blocks are the one witness that does not come from the packet under test. The \
             recording beside it holds the block",
            leg.name,
            travelled_mm as f64 / 1000.0,
            point(leg.before),
            point(figure),
            STILL_MILLIMETRES,
        ));
    }
    Ok(())
}

/// The position the region put the avatar at, from the `AgentMovementComplete`
/// every login posts. `script_teleport.rs`'s settle loop waits on the same packet
/// for the same reason and the witness's `arrival` reads it the same way.
///
/// Every packet in the wait is also fed to the [`Observer`], and not only the one
/// that ends it: the full block that renumbers the avatar follows this one by a
/// millisecond on both measured runs, and the wait's drain reads both, but a wait
/// that stopped reading at the packet it came for would leave the legs with no id
/// on a region that sent the two a step apart.
async fn arrival(session: &mut Session, observer: &mut Observer) -> Result<Vec3, String> {
    let deadline = Instant::now() + ARRIVAL;
    let mut position = None;
    while position.is_none() && Instant::now() < deadline {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            position = world::movement_position(&packet).or(position);
            observer.note(&packet);
        }
    }
    position.ok_or_else(|| {
        "the scenario logged in and the region sent no AgentMovementComplete, so there is no \
         position before the first ask"
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_protocol::msgs::{
        ChatFromSimulator, ImprovedTerseObjectUpdate, ObjectUpdate, TeleportFailed, TeleportLocal,
        improved_terse_object_update, object_update,
    };
    use ferroan_protocol::{Msg, MsgId, Writer};

    /// A cell of the region's land grid, in metres: `Constants.LandUnit`
    /// (`Constants.cs` 56 at Pin10 `7dbaf74dd6`). `LandObject.cs` puts a
    /// parcel's edge at `x * LandUnit` (1238-1239) and its centre at
    /// `x * LandUnit + LandUnit / 2` (1276-1278), so every figure below that
    /// counts cells counts 4 m cells.
    const CELL: f32 = 4.0;

    /// The boundary `ban-neighbour.sql` splits the region on: cell 32, which
    /// `LandObject.ConvertBytesToLandBitmap` (`LandObject.cs` 1651-1710) puts
    /// at 128 metres. Every cell west of it is the banned parcel, every cell
    /// east of it the free one the narrowing lands in. Nothing in the tree
    /// decodes the seed's own bitmaps, so the figure is the pin's and is named
    /// here once for the tests that stand on it.
    const PARCEL_EDGE: f32 = 128.0;

    /// The committed set the two rows install, read off the tree and not
    /// recalled: `set.json` carries the object's position and the name of the
    /// source beside it, and that source carries the two targets, the four
    /// lines and the flags.
    ///
    /// Every figure the geometry tests take from the set comes from these two
    /// files, so a fixture that moved the object or a target reddens here and
    /// not on the grid, where [`run`]'s range gate would meet it and refuse a
    /// run that reads like a door which did not fire.
    ///
    /// The whole source is carried and not only the eight figures read out of
    /// it, because [`branch_call`] reads a ninth thing out of it -- which
    /// constant each branch of the handler calls the door with -- and that is
    /// read at the call site and not at the declaration beside it.
    struct Committed {
        position: Vec3,
        warm_at: Vec3,
        test_at: Vec3,
        flags: i64,
        warm: String,
        test: String,
        answer_warm: String,
        answer_test: String,
        text: String,
    }

    /// The set's folder, named from this crate's own folder the way the bot's
    /// other fixture readers name theirs (`login_tests.rs`, `caps_tests.rs`).
    fn set_folder() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/scripted-objects/local-teleport")
    }

    /// The committed set, both of its files read.
    fn committed_set() -> Committed {
        let folder = set_folder();
        let json_path = folder.join("set.json");
        let json = std::fs::read_to_string(&json_path)
            .unwrap_or_else(|error| panic!("read {}: {error}", json_path.display()));
        let root: serde_json::Value = serde_json::from_str(&json)
            .unwrap_or_else(|error| panic!("parse {}: {error}", json_path.display()));
        let objects = root
            .get("objects")
            .and_then(serde_json::Value::as_array)
            .unwrap_or_else(|| panic!("{} carries no objects array", json_path.display()));
        assert_eq!(
            objects.len(),
            1,
            "{} carries {} objects and `run` needs the one of `local-teleport`",
            json_path.display(),
            objects.len()
        );
        let object = &objects[0];
        let position = vector(
            object
                .get("position")
                .unwrap_or_else(|| panic!("{} names no position", json_path.display())),
            "set.json objects[0].position",
        );
        let scripts = object
            .get("scripts")
            .and_then(serde_json::Value::as_array)
            .unwrap_or_else(|| panic!("{} names no scripts array", json_path.display()));
        assert_eq!(
            scripts.len(),
            1,
            "{} carries {} scripts and the object has one",
            json_path.display(),
            scripts.len()
        );
        let source = scripts[0]
            .get("source")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| {
                panic!("{} names no source for its one script", json_path.display())
            });
        // The loader's own rule for this field -- `xtask/src/scripted_objects.rs`
        // refuses a source that is a path, on either separator -- kept here so a
        // name cannot carry this reader out of the set's folder.
        assert!(
            source.ends_with(".lsl") && !source.contains('/') && !source.contains('\\'),
            "{source:?} is not a bare .lsl file name beside set.json"
        );
        let source_path = folder.join(source);
        let text = std::fs::read_to_string(&source_path)
            .unwrap_or_else(|error| panic!("read {}: {error}", source_path.display()));
        Committed {
            position,
            warm_at: declared_vector(&text, "WARM_AT"),
            test_at: declared_vector(&text, "TEST_AT"),
            flags: declared_integer(&text, "FLAGS"),
            warm: declared_string(&text, "WARM"),
            test: declared_string(&text, "TEST"),
            answer_warm: declared_string(&text, "ANSWER_WARM"),
            answer_test: declared_string(&text, "ANSWER_TEST"),
            text,
        }
    }

    /// A `[x, y, z]` of three numbers, as `set.json` carries a position.
    fn vector(value: &serde_json::Value, where_: &str) -> Vec3 {
        let parts = value
            .as_array()
            .unwrap_or_else(|| panic!("{where_} is not an array"));
        let numbers: Vec<f32> = parts
            .iter()
            .map(|part| {
                part.as_f64()
                    .unwrap_or_else(|| panic!("{where_} carries a component that is not a number"))
                    as f32
            })
            .collect();
        let [x, y, z]: [f32; 3] = numbers.try_into().unwrap_or_else(|numbers: Vec<f32>| {
            panic!(
                "{where_} carries {} components and not three",
                numbers.len()
            )
        });
        Vec3::new(x, y, z)
    }

    /// The right-hand side of one `kind name = …;` declaration of the committed
    /// source. Comment lines are skipped, and the declaration is required to
    /// appear exactly once, so a source that dropped or duplicated one fails
    /// here with its own name in the message rather than reading a line out of
    /// the comment above it.
    fn declared(source: &str, kind: &str, name: &str) -> String {
        let head = format!("{kind} {name} = ");
        let hits: Vec<String> = source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter_map(|line| line.trim_start().strip_prefix(head.as_str()))
            .map(|rest| rest.trim().trim_end_matches(';').trim().to_string())
            .collect();
        match hits.as_slice() {
            [one] => one.clone(),
            other => panic!(
                "{} declarations of `{head}…` in the committed source and one is expected: \
                 {other:?}",
                other.len()
            ),
        }
    }

    /// A `vector NAME = <x, y, z>;` declaration.
    fn declared_vector(source: &str, name: &str) -> Vec3 {
        let text = declared(source, "vector", name);
        let inner = text
            .strip_prefix('<')
            .and_then(|rest| rest.strip_suffix('>'))
            .unwrap_or_else(|| {
                panic!("{name} is declared {text:?}, which is not a <x, y, z> vector")
            });
        let numbers: Vec<f32> = inner
            .split(',')
            .map(|part| {
                part.trim().parse::<f32>().unwrap_or_else(|error| {
                    panic!("{name} carries {part:?}, which is not a number: {error}")
                })
            })
            .collect();
        let [x, y, z]: [f32; 3] = numbers.try_into().unwrap_or_else(|numbers: Vec<f32>| {
            panic!("{name} carries {} components and not three", numbers.len())
        });
        Vec3::new(x, y, z)
    }

    /// A `string NAME = "…";` declaration.
    fn declared_string(source: &str, name: &str) -> String {
        let text = declared(source, "string", name);
        text.strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .map(str::to_string)
            .unwrap_or_else(|| panic!("{name} is declared {text:?}, which is not a quoted string"))
    }

    /// An `integer NAME = n;` declaration.
    fn declared_integer(source: &str, name: &str) -> i64 {
        let text = declared(source, "integer", name);
        text.parse::<i64>().unwrap_or_else(|error| {
            panic!("{name} is declared {text:?}, which is not an integer: {error}")
        })
    }

    /// One branch of the committed source's `listen` handler, read at its call
    /// site and not at the declarations above it.
    struct Call {
        /// The arguments of the branch's `osLocalTeleportAgent` call, in order:
        /// the agent, the target, the velocity, the look-at and the flags.
        arguments: Vec<String>,
        /// The arguments of the branch's `llSay` call, in order: the channel and
        /// the constant carrying the answer line.
        say: Vec<String>,
    }

    /// One line of the committed source with its trailing comment stripped and
    /// its leading whitespace removed. The source carries no `//` inside a string
    /// -- every string it declares is a fixed line with no slash in it -- so
    /// splitting on the marker is enough here and is not a general LSL reader.
    fn code_of(line: &str) -> &str {
        line.split_once("//")
            .map_or(line, |(head, _)| head)
            .trim_start()
    }

    /// The arguments of one call on a line of code: the text between the call's
    /// own `(` and the `)` that closes it, split on the comma. No argument may
    /// carry a comma of its own; the five the committed set passes do not, and
    /// neither do the two the `llSay` takes.
    fn args_of(code: &str, name: &str) -> Vec<String> {
        let head = format!("{name}(");
        let open = code
            .find(head.as_str())
            .map(|at| at + head.len())
            .unwrap_or_else(|| panic!("{code:?} carries no {name} call"));
        let close = code[open..]
            .find(')')
            .map(|at| open + at)
            .unwrap_or_else(|| panic!("{code:?} opens a {name} call and never closes one"));
        code[open..close]
            .split(',')
            .map(|argument| argument.trim().to_string())
            .collect()
    }

    /// The branch of `source` that tests for the ask constant `ask`, and the two
    /// calls inside it.
    ///
    /// Read at the call site because the declaration beside it is what a mutation
    /// leaves alone: `fixtures/scripted-objects/local-teleport/teleport.lsl` 110,
    /// the tested branch's own call, changed from `TEST_AT` to `WARM_AT` and
    /// every check that read a declaration still passed -- `TEST_AT` still said
    /// `40 128 30`, the answer line still named it, and the comparison compared
    /// two landings both servers made and found them equal. Only the handler
    /// knows which constant the door is called with.
    ///
    /// A line whose code contains `message == ASK)` opens a branch, and the
    /// branch runs to the next line whose code starts with `}`: in an if/else-if
    /// chain that line is the next branch's head or the handler's own close, and
    /// no statement inside a branch starts with one. The two ask constants the
    /// legs match on are `WARM` and `TEST` and both make a call; the third
    /// branch, the witness's, says the witness line and makes none, so it is not
    /// asked for here.
    fn branch_call(source: &str, ask: &str) -> Call {
        let lines: Vec<&str> = source.lines().collect();
        let head = format!("message == {ask})");
        let start = lines
            .iter()
            .position(|line| code_of(line).contains(head.as_str()))
            .unwrap_or_else(|| panic!("the committed source has no branch testing for `{head}`"));
        let body: Vec<&&str> = lines[start + 1..]
            .iter()
            .take_while(|line| !code_of(line).starts_with('}'))
            .collect();
        let arguments = body
            .iter()
            .find(|line| code_of(line).contains("osLocalTeleportAgent("))
            .map(|line| args_of(code_of(line), "osLocalTeleportAgent"))
            .unwrap_or_else(|| {
                panic!("the {ask} branch of the committed source makes no door call")
            });
        let say = body
            .iter()
            .find(|line| code_of(line).contains("llSay("))
            .map(|line| args_of(code_of(line), "llSay"))
            .unwrap_or_else(|| {
                panic!("the {ask} branch of the committed source says no answer line")
            });
        Call { arguments, say }
    }

    /// A component the way the source's own answer line spells it: `150.0` is
    /// `150`, and a component carrying a fraction keeps the fraction.
    fn figure(value: f32) -> String {
        if value.fract() == 0.0 {
            format!("{}", value as i64)
        } else {
            format!("{value}")
        }
    }

    /// Where the narrowing lands: half a metre off the parcel edge on both
    /// axes, at the height the region put the avatar at. The half metre is the
    /// pin's and not measured here, and the test below says where it comes from.
    fn narrowed_landing() -> Vec3 {
        Vec3::new(
            PARCEL_EDGE + 0.5,
            PARCEL_EDGE + 0.5,
            crate::scenario::ARRIVE_AT.z,
        )
    }

    /// The four strings the leg matches on are four different strings, and none
    /// of them is the harness's own witness ask. `scripted_objects::ASK` is
    /// "ferroan scripted ask", so the witness's line cannot answer a leg and a
    /// leg cannot stand in for a witness.
    #[test]
    fn the_strings_are_distinct_and_neither_ask_is_the_witness_ask() {
        let all = [
            ASK_WARM,
            ASK_TEST,
            ANSWER_WARM,
            ANSWER_TEST,
            crate::scripted_objects::ASK,
        ];
        for (index, first) in all.iter().enumerate() {
            for second in &all[index + 1..] {
                assert_ne!(first, second, "two of the five lines are the same");
            }
        }
        // What each answer line ends with -- the target the source asks for and
        // the flags it carries -- is held by
        // `the_four_lines_and_the_two_targets_are_the_committed_sets_own` below,
        // read off the fixture and not restated here.
    }

    /// The four lines the leg matches on and the two targets it asks for are the
    /// committed set's own, read out of `set.json` and the source it names and
    /// not recalled.
    ///
    /// A leg matches on the ask and on the answer, both as exact strings, so a
    /// fixture that renamed either line or moved a target would leave the
    /// scenario asking a question the object no longer answers: nothing comes
    /// back, [`refuse_silence`] reports the leg, and what a reader is told is a
    /// door that did not fire -- the one wrong answer this row cannot afford,
    /// because it is indistinguishable from the region's refusal. Each answer
    /// line's tail is held against the target and the flags the same source
    /// declares, so the fixture's two claims about itself are compared as well,
    /// and the flags are the pin's `OS_LTPAG_USELOOKAT` 0x2
    /// (`LSL_Constants.cs` 1008), so a run whose region turned the look rather
    /// than moved the position is still a run that ran the call.
    #[test]
    fn the_four_lines_and_the_two_targets_are_the_committed_sets_own() {
        let set = committed_set();
        assert_eq!(ASK_WARM, set.warm);
        assert_eq!(ASK_TEST, set.test);
        assert_eq!(ANSWER_WARM, set.answer_warm);
        assert_eq!(ANSWER_TEST, set.answer_test);
        assert_eq!(
            set.flags, 2,
            "the source's flags are not OS_LTPAG_USELOOKAT alone (LSL_Constants.cs 1008)"
        );
        let tail = |target: Vec3| {
            format!(
                "{} {} {} {}",
                figure(target.x),
                figure(target.y),
                figure(target.z),
                set.flags
            )
        };
        assert!(
            ANSWER_WARM.ends_with(&tail(set.warm_at)),
            "{ANSWER_WARM} does not end with the {} its own source declares \
             WARM_AT as",
            tail(set.warm_at)
        );
        assert!(
            ANSWER_TEST.ends_with(&tail(set.test_at)),
            "{ANSWER_TEST} does not end with the {} its own source declares \
             TEST_AT as",
            tail(set.test_at)
        );
    }

    /// The two asks stand where this row's geometry says they do, read from the
    /// committed source and not restated: the warm one inside the free east
    /// parcel of `ban-neighbour.sql`, whose cells run `x >= 32` and so
    /// `x >= 128` metres, and the test one deep inside the banned west parcel,
    /// whose cells run `x < 32`. A target that moved across the boundary would
    /// turn the narrowing into a straight move and the row would pass while
    /// measuring nothing, and because both are read from the fixture such a
    /// move reddens here.
    #[test]
    fn the_two_targets_stand_on_the_far_either_side_of_the_boundary() {
        let set = committed_set();
        let warm = set.warm_at;
        let test = set.test_at;
        assert!(
            warm.x >= PARCEL_EDGE,
            "the warm target is in the banned half"
        );
        assert!(test.x < PARCEL_EDGE, "the test target is in the free half");
        // Deep enough that the narrowing and not the clamp at `Scene.cs`
        // 4595-4603 decides where the avatar lands: the clamp is half a metre,
        // and a cell is `Constants.LandUnit` 4 m (`Constants.cs` 56), so the
        // target the source declares at x = 40 stands ten cells from the
        // region's west edge and twenty-two cells -- 88 m -- inside the
        // boundary at cell 32, whose parcel edge `LandObject.cs` 1238-1239 puts
        // at 128 m and whose centre 1276-1278 puts at 130.
        let inside = (PARCEL_EDGE - test.x) / CELL;
        assert_eq!(
            inside, 22.0,
            "the test target is not twenty-two cells inside the boundary"
        );
        assert!(
            inside * CELL > 40.0,
            "the half-metre clamp at Scene.cs 4595-4603 could decide where the avatar lands"
        );
    }

    /// Q893's second finding: the narrowing check passed without asking for a
    /// banned destination. The review changed one line of the committed source --
    /// `teleport.lsl` 110, the tested branch's own call, from `TEST_AT` to
    /// `WARM_AT` -- and all nineteen focused scenario and recording tests passed,
    /// because every one of them read a *declaration*: `TEST_AT` still said
    /// `40 128 30`, the answer line still named it, the geometry tests still
    /// measured the declaration, and the comparison compared two landings both
    /// servers made and found them equal. On fresh grids both returned
    /// `150 128 30` twice.
    ///
    /// So the branch is read at its call site and not at the declaration beside
    /// it. Each branch asks the door for the target constant its own name says,
    /// says the answer line the same source declares beside it, and carries the
    /// five arguments in the order the pin's `osLocalTeleportAgent` takes them.
    /// The boundary is then read *through* the constant the call names and not
    /// through the one beside it, which is what establishes that the recorded
    /// control and the recorded narrowing are two asks standing on either side of
    /// the parcel edge rather than two asks for one place. The link from each
    /// constant name to the ask string the scenario matches on is
    /// `the_four_lines_and_the_two_targets_are_the_committed_sets_own` above.
    #[test]
    fn each_branch_asks_for_the_target_its_own_name_declares() {
        let set = committed_set();
        for (ask, target, answer, east) in [
            ("WARM", "WARM_AT", "ANSWER_WARM", true),
            ("TEST", "TEST_AT", "ANSWER_TEST", false),
        ] {
            let call = branch_call(&set.text, ask);
            assert_eq!(
                call.arguments,
                ["id", target, "NO_VELOCITY", "LOOK_AT", "FLAGS"],
                "the {ask} branch does not call the door with the five arguments the pin's \
                 osLocalTeleportAgent takes and the one its own name declares"
            );
            assert_eq!(
                call.say,
                ["0", answer],
                "the {ask} branch does not say the answer line the same source declares"
            );
            let standing = declared_vector(&set.text, target);
            if east {
                assert!(
                    standing.x >= PARCEL_EDGE,
                    "the control's target is in the banned half, at {}",
                    standing.x
                );
            } else {
                assert!(
                    standing.x < PARCEL_EDGE,
                    "the tested target is in the free half, at {}",
                    standing.x
                );
            }
        }
    }

    /// The reader's own sensitivity, driven on the committed source: the one line
    /// the review changed, and what the reader answers to it. Without this the
    /// test above could pass while reading nothing -- a handler renamed, or a
    /// branch the reader silently skipped -- and the mutation would then be caught
    /// by no test at all, which is how it reached a grid the first time.
    #[test]
    fn the_reader_reddens_on_the_one_line_the_review_changed() {
        let set = committed_set();
        let before = branch_call(&set.text, "TEST").arguments[1].clone();
        assert_eq!(before, "TEST_AT");
        let changed = set.text.replace(
            "osLocalTeleportAgent(id, TEST_AT,",
            "osLocalTeleportAgent(id, WARM_AT,",
        );
        assert_ne!(
            changed, set.text,
            "the line the review changed is not the one in the committed source"
        );
        let after = branch_call(&changed, "TEST").arguments[1].clone();
        assert_eq!(
            after, "WARM_AT",
            "the tested branch still names the target it declares, so the mutation is caught \
             nowhere"
        );
        // The warm branch is untouched by it, which is why the mutation reads as a
        // narrowing that narrowed nothing rather than as a missing call, and why
        // both legs landing in one place is the shape it leaves behind.
        assert_eq!(branch_call(&changed, "WARM").arguments[1], "WARM_AT");
    }

    /// The three distances this row's geometry depends on stay inside the gate
    /// the driver applies. The object is the committed set's own position and
    /// the warm target the source's own `WARM_AT`; the arrival is the harness's
    /// `ARRIVE_AT` in `scenario.rs` and the narrowing the half metre off the
    /// parcel edge the pin produces. 12 m is the object from the arrival, 10 m
    /// the warm target from the object, 11.51 m the narrowing from it; the gate
    /// is `SAY_RANGE - SLACK`, 18 m. A fixture that moved the object further out
    /// reddens here and not on the grid, where the same gate would refuse the
    /// run.
    #[test]
    fn the_geometry_stays_inside_the_range_gate() {
        let gate = crate::scripted_objects::SAY_RANGE - SLACK;
        let set = committed_set();
        for (name, here, target) in [
            (
                "arrival to object",
                crate::scenario::ARRIVE_AT,
                set.position,
            ),
            ("warm to object", set.warm_at, set.position),
            ("narrowed to object", narrowed_landing(), set.position),
        ] {
            let distance = (here - target).truncate().length();
            assert!(
                distance <= gate,
                "{name} is {distance:.2} m, outside the {gate} m gate"
            );
        }
    }

    /// The narrowing this row expects, derived from the pin's own figure rather
    /// than measured here: `ban-neighbour.sql`'s free east parcel's first cell is
    /// cell 32, which `LandObject.ConvertBytesToLandBitmap` (`LandObject.cs`
    /// 1651-1710) puts at 128 metres and whose centre is 130, and the recording
    /// format's own precedent -- `fixtures/land-restriction/land-restriction.txt`
    /// row 68, a `50 128` start landing on `100.5 128.5` -- is a half-metre off
    /// the parcel edge the march first holds. So the test leg lands at
    /// `128.5 128.5`, and a region that lands it anywhere else in the free parcel
    /// has a different narrowing rule and the comparison says so. The distance is
    /// measured to the object the committed set names, read out of `set.json` by
    /// the same reader the tests above use.
    #[test]
    fn the_expected_narrowing_is_a_half_metre_off_the_parcel_edge() {
        let edge = PARCEL_EDGE;
        let landing = edge + 0.5;
        assert_eq!(landing, 128.5);
        // Inside the free parcel and inside the range the object is heard from.
        assert!(landing >= edge);
        assert!(landing < 256.0);
        let set = committed_set();
        let gate = crate::scripted_objects::SAY_RANGE - SLACK;
        let distance = (narrowed_landing() - set.position).truncate().length();
        assert!(
            distance <= gate,
            "the narrowing is {distance:.2} m from the object, outside the {gate} m gate"
        );
    }

    /// A leg that heard no answer is an error and not a note appended to a pass,
    /// and the error names every leg that was silent and no leg that answered: the
    /// comparison is a function of the pair, so two sides that both missed the same
    /// answer would agree about an object that never spoke, and a note on a pass is
    /// how that agreement would reach a reader as a green. The pair whose legs both
    /// answered is not an error, which is the half that keeps the guard from
    /// reddening a run that witnessed the door.
    #[test]
    fn a_silent_leg_is_an_error_naming_it_and_an_answered_pair_is_not() {
        let leg = |name: &'static str, answer: Option<&str>| Leg {
            name,
            before: [128.0, 128.0, 26.0],
            after: None,
            // A shape and not a measurement: [`refuse_silence`] reads the answer
            // and nothing else, so every position after `before` is absent on both
            // legs and the guard cannot be talking about a leg that moved.
            observed: None,
            observed_after_answer: None,
            observed_furthest: None,
            packet: false,
            answer: answer.map(str::to_string),
        };
        let path = Path::new("/somewhere/region.local-teleport");
        let legs = crate::local_teleport::LEGS;
        let answered = [
            leg(legs[0], Some(ANSWER_WARM)),
            leg(legs[1], Some(ANSWER_TEST)),
        ];
        assert!(refuse_silence("script-teleport-narrow", &answered, 2, path).is_ok());

        for silent in [0usize, 1] {
            let mut pair = answered.clone();
            pair[silent].answer = None;
            let error = refuse_silence("script-teleport-narrow", &pair, 2, path)
                .expect_err("a silent leg is an error and not a note on a pass");
            assert!(error.contains("1 of 2 legs asked"), "{error}");
            assert!(error.contains(&format!("({})", legs[silent])), "{error}");
            // The leg that did answer is not named as silent, and the recording's
            // path is in the error, so the evidence outlives the refusal.
            assert!(
                !error.contains(&format!("({})", legs[1 - silent])),
                "{error}"
            );
            assert!(error.contains("region.local-teleport"), "{error}");
        }

        let both = [leg(legs[0], None), leg(legs[1], None)];
        let error = refuse_silence("script-teleport-refuse", &both, 2, path)
            .expect_err("two silent legs are one error and not two");
        assert!(error.contains("2 of 2 legs asked"), "{error}");
        assert!(
            error.contains(&format!("({}, {})", legs[0], legs[1])),
            "{error}"
        );
    }

    /// A leg whose door sent a packet and put the avatar back where it already
    /// stood, and two legs that landed in one place: the shape Q893's second
    /// finding reached the grid as. Both legs answered, both servers made the same
    /// two landings and the comparison agreed, so no other check in the row
    /// reddened -- the static reader above catches the mutation in the fixture and
    /// this catches its shape in a recording.
    #[test]
    fn a_landing_that_witnesses_no_move_is_an_error() {
        let legs = crate::local_teleport::LEGS;
        let moved = |name: &'static str, before: [f32; 3], after: [f32; 3]| Leg {
            name,
            before,
            after: Some(after),
            observed: None,
            observed_after_answer: None,
            observed_furthest: None,
            packet: true,
            answer: Some(ANSWER_WARM.to_string()),
        };
        let arrived = [128.0, 128.0, 26.0];
        let stood = [150.0, 128.0, 30.0];
        let narrowed = [128.5, 128.5, 30.0];

        // The mutation's own shape. The warm leg moves to the warm target, the
        // tested leg's `before` is carried forward from that landing, and its door
        // then asks for the same place, so the packet says a call ran and the two
        // figures say it moved nothing.
        let mutated = [moved(legs[0], arrived, stood), moved(legs[1], stood, stood)];
        let error = refuse_a_landing_that_moved_nothing("script-teleport-narrow", &mutated)
            .expect_err("a leg that landed where it stood is an error");
        assert!(
            error.contains(&format!("the {} leg's door", legs[1])),
            "{error}"
        );
        assert!(error.contains("150 128 30"), "{error}");

        // The same pair read as two legs in one place, with the carried-forward
        // `before` taken off the second leg so the first check does not fire
        // first: the pair still lands twice in one place, and this is the check
        // that names both legs.
        let same_place = [
            moved(legs[0], arrived, stood),
            Leg {
                before: arrived,
                ..moved(legs[1], arrived, stood)
            },
        ];
        let error = refuse_a_landing_that_moved_nothing("script-teleport-narrow", &same_place)
            .expect_err("two legs in one place are an error");
        assert!(
            error.contains(&format!("the {} and {} legs", legs[0], legs[1])),
            "{error}"
        );
        assert!(error.contains("both landed at 150 128 30"), "{error}");

        // A pair that moved, which is the narrowing this row expects, and a pair
        // that sent nothing at all, which is the row with no free parcel: an
        // absence is not a landing and neither pair is an error.
        let narrowing = [
            moved(legs[0], arrived, stood),
            moved(legs[1], stood, narrowed),
        ];
        assert!(refuse_a_landing_that_moved_nothing("script-teleport-narrow", &narrowing).is_ok());
        let refused = [
            Leg {
                name: legs[0],
                before: arrived,
                after: None,
                observed: None,
                observed_after_answer: None,
                observed_furthest: None,
                packet: false,
                answer: Some(ANSWER_WARM.to_string()),
            },
            Leg {
                name: legs[1],
                before: arrived,
                after: None,
                observed: None,
                observed_after_answer: None,
                observed_furthest: None,
                packet: false,
                answer: Some(ANSWER_TEST.to_string()),
            },
        ];
        assert!(refuse_a_landing_that_moved_nothing("script-teleport-refuse", &refused).is_ok());
    }

    /// **The two controls of 1 January 2027 pass the guard and the two of the
    /// review's private build fail it**, each on the leg that moved and on the figure
    /// that carries the move. The four leg sets are the kept recordings of that day,
    /// read off their UDP captures beside the files: the control of the unfixed
    /// recorder, the mutated run of the unfixed recorder, the mutated run of the
    /// fixed one and the control of the fixed one.
    ///
    /// The pair that decides it is the mutated run's warm leg. Its first block is the
    /// settling one, 10.1 mm from where the leg started, and its second -- 17 ms after
    /// the object's answer -- is the enforcement move at the east edge, so the guard
    /// reads the second figure and not the first. That is Q893's third finding in one
    /// line: the first block **can** predate the call, because the pin writes the pose
    /// and returns at `ScenePresence.cs` 1940 before the send gate at 1955.
    ///
    /// The guard reads one field of the three and not the pair, and the rule the four
    /// leg sets follow is that each leg's `observed_furthest` is the furthest of the
    /// blocks that leg set holds for it. Two mutations die on that rule and between
    /// them: a guard that read `observed` alone would pass the fixed run's warm leg at
    /// its settling figure and name the **test** leg, which the `warm` assertion below
    /// kills; a guard that read `observed_after_answer` alone would find nothing at all
    /// in the unfixed run's two legs, neither of which recorded a block at or after an
    /// answer, and return `Ok` over a metre of travel, which the `unfixed` leg set's
    /// `expect_err` kills.
    #[test]
    fn a_refusal_that_witnessed_a_move_is_an_error_on_the_side_that_recorded_it() {
        let legs = crate::local_teleport::LEGS;
        // The arrival figure all four legs sets start from, and the one figure the
        // three observed fields of a run are measured against.
        let arrived = [128.0001, 128.0001, 26.059996];
        let leg = |name: &'static str, answer: Option<&str>| Leg {
            name,
            before: arrived,
            after: None,
            observed: None,
            observed_after_answer: None,
            observed_furthest: None,
            packet: false,
            answer: answer.map(str::to_owned),
        };
        // The block 314 ms after the ask and before the script called the door: the
        // avatar settling, and the same figure on all four runs.
        let settling = [128.00021, 128.00021, 26.049849];
        // The block 17 ms after the object's answer on the run whose refusal moved
        // the avatar: the region's own enforcement, at the east edge.
        let edge = [255.5, 128.00021, 26.040142];
        // The two further blocks of that day, each of them the same X and Y with the
        // avatar a further way down.
        let falling = [255.5, 128.00021, 14.511852];
        let lower = [255.5, 128.00021, 13.1364975];

        // The two controls. Both legs silent, both answered, one settling block on the
        // warm leg and none on the test leg's: the shape the row expects and the shape
        // the guard has to leave alone.
        let control = [
            Leg {
                observed: Some(settling),
                observed_furthest: Some(settling),
                ..leg(legs[0], Some(ANSWER_WARM))
            },
            leg(legs[1], Some(ANSWER_TEST)),
        ];
        assert!(
            refuse_a_refusal_that_witnessed_a_move("script-teleport-refuse", &control).is_ok(),
            "a refusal that moved nothing was refused"
        );

        // The mutated run of the fixed recorder, whose second figure caught the move.
        // The guard reads the farthest and not the first, and it is the warm leg that
        // carries it, so a guard that read only `observed` would find the test leg's
        // move and name the wrong leg.
        let moved = [
            Leg {
                observed: Some(settling),
                observed_after_answer: Some(edge),
                observed_furthest: Some(edge),
                ..leg(legs[0], Some(ANSWER_WARM))
            },
            Leg {
                observed: Some(falling),
                observed_furthest: Some(falling),
                ..leg(legs[1], None)
            },
        ];
        let error = refuse_a_refusal_that_witnessed_a_move("script-teleport-refuse", &moved)
            .expect_err("a refusal that moved the avatar is an error");
        assert!(error.contains(&format!("the {} leg", legs[0])), "{error}");
        assert!(error.contains("observed_furthest"), "{error}");
        assert!(error.contains("255.5 128.00021 26.040142"), "{error}");
        assert!(error.contains("127.5 m"), "{error}");

        // The mutated run of the unfixed recorder, whose test leg heard no answer at
        // all because the avatar its warm leg's refusal had moved was still falling
        // when the ask went out. The same move in the first figure, on a leg
        // `refuse_silence` would refuse for its silence too: [`run`] raises this one
        // first, because the move is the cause.
        //
        // Neither of this run's legs recorded a block at or after an answer, so the
        // warm leg's farthest is the settling figure it did record and sits inside the
        // bound, and the guard names the test leg. A leg set the recorder this round
        // fixed wrote carries the fall block on the warm leg too and names that one
        // instead -- the same move one leg earlier, which is what a maximum over the
        // window buys over a first of either half of it.
        let unfixed = [
            Leg {
                observed: Some(settling),
                observed_furthest: Some(settling),
                ..leg(legs[0], Some(ANSWER_WARM))
            },
            Leg {
                observed: Some(lower),
                observed_furthest: Some(lower),
                ..leg(legs[1], None)
            },
        ];
        let error = refuse_a_refusal_that_witnessed_a_move("script-teleport-refuse", &unfixed)
            .expect_err("a refusal that moved the avatar is an error");
        assert!(error.contains(&format!("the {} leg", legs[1])), "{error}");
        assert!(error.contains("255.5 128.00021 13.1364975"), "{error}");
        assert!(error.contains("128.2 m"), "{error}");

        // The refusal reports and does not only refuse. Nothing else in this crate
        // reports this id, so the line below is the witness that the report survived a
        // deletion, and the `Err` text alone would not be: it names the bound and the
        // figure but leaves the id, the route and the kind to be made up.
        let readout = ferroan_diag::render();
        let line = readout
            .lines()
            .find(|line| line.starts_with("limit bot.local-teleport-still "))
            .unwrap_or_else(|| panic!("the readout holds no line for the still bound:\n{readout}"));
        assert!(
            line.contains(&format!(
                "hard refuse configured={STILL_MILLIMETRES} observed="
            )),
            "{line}"
        );
        assert!(
            line.contains(" route=local-teleport.still server="),
            "{line}"
        );
    }

    /// [`STILL_MILLIMETRES`] is a measured band and not a tolerance, and each figure
    /// below is one end of it: the settle every kept recording shows and sits inside
    /// it, a figure exactly at the bound and does not fire because the comparison is
    /// strict, the review's own one-metre move and sits outside it, and the
    /// narrowing's warm leg -- 22.3 m from its own `before`, and 0.545 m past the
    /// bound measured from the landing its door wrote -- is skipped because its door
    /// sent a packet. The last two are one leg read twice and the packet is the only
    /// difference, which is the whole of what the skip buys.
    #[test]
    fn the_still_bound_is_the_measured_band_and_not_a_tolerance() {
        let legs = crate::local_teleport::LEGS;
        let leg = Leg {
            name: legs[0],
            before: [128.0, 128.0, 26.0],
            after: None,
            observed: None,
            observed_after_answer: None,
            observed_furthest: None,
            packet: false,
            answer: Some(ANSWER_WARM.to_string()),
        };

        // Exactly the bound. The comparison is strict, so a leg that travelled the
        // bound has not travelled past it, and a `>=` here reddens this line and no
        // other.
        let at_the_bound = Leg {
            observed_furthest: Some([128.5, 128.0, 26.0]),
            ..leg.clone()
        };
        assert!(
            refuse_a_refusal_that_witnessed_a_move("script-teleport-refuse", &[at_the_bound])
                .is_ok(),
            "a leg that travelled the bound itself was refused"
        );

        // The review's private build: one metre east under a door that refused.
        let moved = Leg {
            observed_furthest: Some([129.0, 128.0, 26.0]),
            ..leg.clone()
        };
        let error = refuse_a_refusal_that_witnessed_a_move("script-teleport-refuse", &[moved])
            .expect_err("a metre under a refusing door is an error");
        assert!(error.contains("1.0 m"), "{error}");

        // The largest drift any of the four kept recordings shows, measured from the
        // arrival figure and not from a round one: 10.1 mm, in Z, the avatar settling.
        let settling = Leg {
            before: [128.0001, 128.0001, 26.059996],
            observed_furthest: Some([128.00021, 128.00021, 26.049849]),
            ..leg.clone()
        };
        assert!(
            refuse_a_refusal_that_witnessed_a_move("script-teleport-refuse", &[settling]).is_ok(),
            "the avatar settling was refused"
        );

        // A leg whose door sent a packet is skipped however far its block is, and the
        // same leg with the packet taken away fires: the skip is the whole difference
        // between the narrowing and a refusal that moved the avatar. The leg below is
        // the narrowing's own warm leg, whose block reads 0.545 m under the landing
        // its door wrote -- 45 mm past the bound on that measure and 22.3 m on the
        // one the guard takes, from the leg's own `before`, which is the figure the
        // assertion below reads -- and the avatar is in flight for the whole of the
        // window, so a guard without the skip refuses the row this item is about.
        let flight = Leg {
            before: [128.0001, 128.0001, 26.059996],
            after: Some([150.0, 128.0, 30.0]),
            observed_furthest: Some([150.0, 128.0, 29.455175]),
            packet: true,
            ..leg.clone()
        };
        let error = refuse_a_refusal_that_witnessed_a_move(
            "script-teleport-narrow",
            &[Leg {
                after: None,
                packet: false,
                ..flight.clone()
            }],
        )
        .expect_err("the same leg with no packet is a refusal that moved the avatar");
        assert!(error.contains("22.3 m"), "{error}");
        assert!(
            refuse_a_refusal_that_witnessed_a_move("script-teleport-narrow", &[flight]).is_ok(),
            "a leg in flight was refused for a block below its own landing"
        );
    }

    /// The leg's wait ends on an instant, and a region that keeps saying the answer
    /// line cannot hold the drive loop past [`LEG_BUDGET`].
    ///
    /// The first answer renews the window once, because the packet the region may
    /// send behind the line is the whole reason the window exists. Every later
    /// answer renews nothing, so traffic cannot push the deadline out: re-arming on
    /// every match would leave a leg with no absolute end at all, and the ask is a
    /// channel-0 chat the object listens for and the region relays. Every other
    /// wait in this harness ends on an instant and so does this one.
    #[test]
    fn a_storm_of_answer_lines_cannot_push_a_leg_past_its_budget() {
        let started = Instant::now();

        // With no answer at all the leg runs its own bound and not one step further.
        let quiet = Window::new(started);
        assert!(!quiet.expired(started + LEG - Duration::from_millis(1)));
        assert!(quiet.expired(started + LEG));

        // One answer late in the leg buys the packet behind it and no more.
        let mut late = Window::new(started);
        late.answer(started + LEG);
        assert!(
            !late.expired(started + LEG + SETTLE_AFTER_ANSWER - Duration::from_millis(1)),
            "the first answer did not buy the packet's window"
        );
        assert!(
            late.expired(started + LEG + SETTLE_AFTER_ANSWER),
            "the packet's window ran past the answer that bought it"
        );

        // A second answer renews nothing, and the deadline is the first one's.
        let mut twice = Window::new(started);
        twice.answer(started + Duration::from_secs(1));
        let renewed = twice.settle;
        assert_eq!(
            renewed,
            started + Duration::from_secs(1) + SETTLE_AFTER_ANSWER,
            "the first answer did not set the window to the answer plus the settle"
        );
        twice.answer(started + Duration::from_secs(10));
        assert_eq!(
            twice.settle, renewed,
            "a second answer renews the window, which is the unbounded wait"
        );

        // The storm: a matching line every drive step until the loop ends, which
        // under a window that re-armed on every match it never would. The loop is
        // the driver's own shape over a synthetic stream, and the guard below is
        // what turns "it never ended" into a failure rather than a hang.
        let mut storm = Window::new(started);
        let mut now = started;
        let mut driven = 0u32;
        while !storm.expired(now) {
            storm.answer(now);
            now += STEP;
            driven += 1;
            assert!(
                storm.settle <= started + LEG_BUDGET,
                "the window ran to {:?} into the leg, past the {:?} budget no storm of \
                 answers can exceed",
                storm.settle.duration_since(started),
                LEG_BUDGET
            );
            assert!(driven < 1000, "the drive loop never ended on its own");
        }
        assert!(
            driven > 0,
            "the loop ended without driving the session once"
        );
    }

    /// One `ObjectUpdate` carrying the blocks it is given, encoded the way the
    /// region encodes one.
    fn update_of(blocks: Vec<object_update::ObjectData>) -> IncomingPacket {
        let update = ObjectUpdate {
            object_data: blocks,
            ..Default::default()
        };
        packet_of(ObjectUpdate::ID, &update)
    }

    /// One `ImprovedTerseObjectUpdate` carrying the blocks it is given.
    fn terse_update_of(blocks: Vec<improved_terse_object_update::ObjectData>) -> IncomingPacket {
        let update = ImprovedTerseObjectUpdate {
            object_data: blocks,
            ..Default::default()
        };
        packet_of(ImprovedTerseObjectUpdate::ID, &update)
    }

    /// One packet, encoded the way the region encodes one -- the same helper the
    /// `first_hour` module's tests carry, restated here because that one is
    /// private to its own module.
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

    /// One full avatar block: 76 bytes, the collision plane at 0..16 and the
    /// position at 16..28. That is the shape [`world::plane_in_object_data`] and
    /// [`world::position_in_object_data`] read out of it, and the size the pcode
    /// asks for.
    fn avatar_block(local: u32, full: uuid::Uuid, at: [f32; 3]) -> object_update::ObjectData {
        let mut data = vec![0u8; 76];
        for (index, value) in at.into_iter().enumerate() {
            let start = 16 + index * 4;
            data[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
        object_update::ObjectData {
            id: local,
            full_id: full,
            p_code: world::PCODE_AVATAR,
            object_data: data,
            ..Default::default()
        }
    }

    /// One terse avatar block: the local id at 0..4, the avatar flag at 5, the 16
    /// collision-plane bytes at 6..22 and the position at 22..34, which is the
    /// shape [`world::terse_position`] and [`world::terse_plane`] read. It carries
    /// no full id, which is the whole reason the learned local id exists.
    fn terse_avatar_block(local: u32, at: [f32; 3]) -> improved_terse_object_update::ObjectData {
        let mut data = vec![0u8; 34];
        data[0..4].copy_from_slice(&local.to_le_bytes());
        data[5] = 1;
        for (index, value) in at.into_iter().enumerate() {
            let start = 22 + index * 4;
            data[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
        improved_terse_object_update::ObjectData {
            data,
            ..Default::default()
        }
    }

    /// A full block is this avatar's by its full id and not by its fullness.
    ///
    /// [`world::avatar_planes`] hands back every avatar block in a packet, so a
    /// packet from a region holding two agents carries two full blocks, and the
    /// guard that read `plane.full` alone took the first of them as this session's
    /// position -- before it had learned any id, and after. The figure it lands in
    /// is the one [`crate::local_teleport::compare`] judges on a refused leg, so a
    /// second avatar's position would have read as a move the door never made.
    /// Both halves of the rule are witnessed here: the full block by its id, the
    /// terse one by the local id learned from a full one -- and the collision the
    /// two rules are branched apart for, a full block for the other avatar carrying
    /// this agent's learned local id, which an OR would take for this avatar's and
    /// a branch does not.
    #[test]
    fn a_full_block_for_another_avatar_is_not_this_avatars_position() {
        let me = uuid::Uuid::from_u128(0x893);
        let other = uuid::Uuid::from_u128(0x974);
        let here = [128.0, 128.0, 26.0];
        let there = [150.0, 128.0, 30.0];

        // Before any full block for this agent has been seen: the packet carries
        // the other avatar's block first, and it is not taken for this one.
        let mut observer = Observer::new(me);
        assert_eq!(
            observer.note(&update_of(vec![
                avatar_block(9, other, there),
                avatar_block(7, me, here),
            ])),
            Some(Vec3::from_array(here)),
            "another avatar's full block went first and was read as this one's"
        );
        assert_eq!(observer.id, Some(7), "the agent's own id was not learned");

        // After it has been learned: a packet carrying only the other avatar's
        // full block attributes nothing, and this agent's terse block still reads.
        let mut learned = Observer::new(me);
        assert_eq!(
            learned.note(&update_of(vec![avatar_block(7, me, here)])),
            Some(Vec3::from_array(here))
        );
        assert_eq!(
            learned.note(&update_of(vec![avatar_block(9, other, there)])),
            None,
            "another avatar's full block was read as this one's move"
        );
        // The collision half of the rule. The region renumbered the other avatar
        // into the local id this agent was most recently under, so the block below
        // carries the learned id and a full id that is not this agent's. An OR of
        // the two rules takes it on the learned id alone and reports `there`, which
        // on a refused leg is the figure `compare` judges; the branch asks a full
        // block for its full id and answers `None`.
        assert_eq!(
            learned.note(&update_of(vec![avatar_block(7, other, there)])),
            None,
            "another avatar's full block under this agent's learned local id was read as this one's move"
        );
        assert_eq!(
            learned.note(&terse_update_of(vec![terse_avatar_block(7, there)])),
            Some(Vec3::from_array(there)),
            "a terse block under the learned local id is this avatar's"
        );
        assert_eq!(
            learned.note(&terse_update_of(vec![terse_avatar_block(8, there)])),
            None,
            "a terse block under another local id is not"
        );
    }

    /// One `ChatFromSimulator` carrying the line `message` from `source`, the shape
    /// [`world::chat_heard`] reads and the only shape a leg's answer arrives in.
    fn chat_of(source: uuid::Uuid, message: &str) -> IncomingPacket {
        let mut chat = ChatFromSimulator::default();
        chat.chat_data.source_id = source;
        chat.chat_data.chat_type = world::CHAT_SAY;
        chat.chat_data.message = message.as_bytes().to_vec();
        packet_of(ChatFromSimulator::ID, &chat)
    }

    /// **A block before the answer and a block after it travel apart**, which is
    /// the whole of the sixth field and the thing a recorder that kept only the
    /// first block of the window got wrong: the answer is the boundary, and a block
    /// from before the call cannot say what the call did, because the pin writes the
    /// pose and returns at `ScenePresence.cs` 1940 before the send gate at 1955.
    ///
    /// The two figures are the measured pair of one live `script-teleport-refuse`
    /// run of 1 January 2027, read off its UDP capture beside the recording: the
    /// ask at 0 ms, a terse block at 314 ms, the object's answer at 752 ms -- the
    /// fixture's 750 ms and the script's own latency -- and a block 17 ms after that
    /// answer carrying the avatar to the region's east edge. The third block, 91 ms
    /// after the second, is the same X and Y with Z a further way down, and neither
    /// figure moves again.
    #[test]
    fn a_block_before_the_answer_and_one_after_it_travel_apart() {
        let me = uuid::Uuid::from_u128(0x893);
        let object = uuid::Uuid::from_u128(0x89300001);
        // The arrival the leg was asked from, and the figure the farthest block is
        // measured against.
        let started = [128.0001, 128.0001, 26.059996];
        let here = [128.00021, 128.00021, 26.049849];
        let there = [255.5, 128.00021, 26.040142];
        let later = [255.5, 128.00021, 26.018347];
        let now = Instant::now();

        // A full block first, because a terse block is matched by the local id
        // learned from one and the region's blocks inside a refused window are
        // terse.
        let mut observer = Observer::new(me);
        observer.note(&update_of(vec![avatar_block(7, me, here)]));

        let mut drain = Drain::new(now, Vec3::from_array(started), object, ANSWER_WARM);
        drain.note(
            &terse_update_of(vec![terse_avatar_block(7, here)]),
            &mut observer,
            now,
        );
        assert_eq!(drain.observed, Some(Vec3::from_array(here)));
        assert_eq!(
            drain.observed_after_answer, None,
            "the object had not answered yet, and a block from before the call is \
             not evidence about the call"
        );
        assert_eq!(
            drain.observed_furthest,
            Some(Vec3::from_array(here)),
            "the one block of the window was not kept as the farthest"
        );

        // The answer line, with no block in the same packet -- which is the only
        // shape a packet can have here, `ChatFromSimulator` carrying a line and
        // `ObjectUpdate` carrying blocks.
        drain.note(&chat_of(object, ANSWER_WARM), &mut observer, now);
        assert_eq!(drain.heard.as_deref(), Some(ANSWER_WARM));
        assert_eq!(
            drain.observed_after_answer, None,
            "the answer line itself was read as a block"
        );

        // The block 17 ms after it: the move the first figure hid.
        drain.note(
            &terse_update_of(vec![terse_avatar_block(7, there)]),
            &mut observer,
            now,
        );
        assert_eq!(
            drain.observed_after_answer,
            Some(Vec3::from_array(there)),
            "the block after the answer was not recorded"
        );
        assert_eq!(
            drain.observed,
            Some(Vec3::from_array(here)),
            "the first figure was replaced by the second, so a row cannot tell the \
             block from before the call from the one after it"
        );
        // The farthest moves to it, which is the field that survives the two firsts
        // being taken from the same window: 10.1 mm of settling against 127.5 m at
        // the east edge.
        assert_eq!(
            drain.observed_furthest,
            Some(Vec3::from_array(there)),
            "the farthest block of the window was left at the settling figure"
        );

        // And a later block renews neither first, which is the rule `observed`
        // already had and the one that keeps a fall from recording the floor. The
        // farthest is a maximum and not a first, so this block moves it: the same X
        // and Y with Z 21.795 mm further down, and the figure is this block's.
        //
        // The 21.795 mm is the drop in Z and not the distance the drop adds, and the
        // difference between the two is the whole of the margin the maximum turns on,
        // so it is measured and not argued. Both blocks sit 127.5 m from the leg's
        // start, where the true distance grows by 5.2567 micrometres and `f32`
        // resolves it no finer than one ulp of 127.5, 7.629394531e-06 m: the two
        // lengths come out 1124007922 and 1124007923, one ulp apart, and
        // `reached > kept` is true by that single ulp and not by the geometry. The
        // assertion under this comment states the margin in those terms, so a figure
        // change that put the two on one value reddens on the ulp and not on the
        // field the note is about.
        let from_start = |at: [f32; 3]| (Vec3::from_array(at) - Vec3::from_array(started)).length();
        assert!(
            from_start(later) > from_start(there),
            "the two blocks are one `f32` ulp apart from the leg's start and the \
             maximum did not turn: `later` is not the farther of the two, so a \
             figure change has put them on one value and the assertion below the \
             note is reading rounding rather than a fall"
        );
        drain.note(
            &terse_update_of(vec![terse_avatar_block(7, later)]),
            &mut observer,
            now,
        );
        assert_eq!(drain.observed, Some(Vec3::from_array(here)));
        assert_eq!(drain.observed_after_answer, Some(Vec3::from_array(there)));
        assert_eq!(
            drain.observed_furthest,
            Some(Vec3::from_array(later)),
            "the farthest block of the window did not move to a block farther from \
             the leg's start, so a fall is recorded at its first block and the guard \
             reads a figure the window had already passed"
        );
    }

    /// **A leg whose object said nothing records no figure after the answer**, and
    /// that absence is a third statement and not the second figure's: the window has
    /// no boundary to measure against, so nothing on either side of it can be read.
    /// The run of 1 January 2027 had exactly this shape on its test leg, which never
    /// heard an answer because the avatar the warm leg's refusal had put on the
    /// region edge was still falling when the ask went out.
    #[test]
    fn a_leg_with_no_answer_records_no_block_after_it() {
        let me = uuid::Uuid::from_u128(0x893);
        let object = uuid::Uuid::from_u128(0x89300001);
        let started = [128.0001, 128.0001, 26.059996];
        let there = [255.5, 128.00021, 26.040142];
        let now = Instant::now();

        let mut observer = Observer::new(me);
        observer.note(&update_of(vec![avatar_block(7, me, there)]));
        let mut drain = Drain::new(now, Vec3::from_array(started), object, ANSWER_TEST);
        drain.note(
            &terse_update_of(vec![terse_avatar_block(7, there)]),
            &mut observer,
            now,
        );

        // A line that is the object's but not this leg's, and a line that is this
        // leg's but not the object's. Neither is a boundary.
        drain.note(&chat_of(object, ANSWER_WARM), &mut observer, now);
        drain.note(
            &chat_of(uuid::Uuid::from_u128(0x974), ANSWER_TEST),
            &mut observer,
            now,
        );
        drain.note(
            &terse_update_of(vec![terse_avatar_block(7, [128.5, 128.5, 30.0])]),
            &mut observer,
            now,
        );

        assert_eq!(drain.heard, None, "a line that is not this leg's was heard");
        assert_eq!(
            drain.observed,
            Some(Vec3::from_array(there)),
            "the first block of the window was not kept"
        );
        assert_eq!(
            drain.observed_after_answer, None,
            "a block was recorded after an answer that never came"
        );
        // The farthest does not depend on the answer, because it has no boundary to
        // measure against: 127.5 m east of the leg's start is the figure the guard
        // reads even though the two firsts leave the answer empty. That is the
        // 1 January 2027 run's test leg -- no answer, a refused avatar on the edge --
        // and the shape a leg of the same figure but one metre from the start would
        // not survive.
        assert_eq!(
            drain.observed_furthest,
            Some(Vec3::from_array(there)),
            "a leg with no answer lost the farthest block of its window, which is \
             the only one of the three the region's blocks can fill when the object \
             stays silent"
        );
    }

    /// **The drain renews the window at the answer and only at the answer**, which
    /// is the one thing [`Window`] has and the one a [`Drain`] has to call for it:
    /// the packet the region may send behind the line is the whole reason the window
    /// runs on, and a line that is not the object's, or not this leg's, renews
    /// nothing at all.
    #[test]
    fn the_drain_renews_the_window_at_the_answer_and_only_at_it() {
        let me = uuid::Uuid::from_u128(0x893);
        let object = uuid::Uuid::from_u128(0x89300001);
        let mut observer = Observer::new(me);
        let started = Instant::now();
        // No avatar block reaches either drain in this test, so the figure the third
        // observed field holds is `None` on both and the value of `before` is not
        // what is being measured. It is a real position and not the origin because a
        // drain built from an origin would pass every assertion here and still report
        // a move from the map's corner on a window that holds a block.
        let before = Vec3::new(128.0, 128.0, 26.0);

        let mut foreign = Drain::new(started, before, object, ANSWER_WARM);
        foreign.note(
            &chat_of(uuid::Uuid::from_u128(0x974), ANSWER_WARM),
            &mut observer,
            started + Duration::from_secs(1),
        );
        foreign.note(
            &chat_of(object, ANSWER_TEST),
            &mut observer,
            started + Duration::from_secs(1),
        );
        assert_eq!(
            foreign.window.settle,
            started + LEG,
            "a line that is not this leg's answer renewed the window"
        );
        assert_eq!(
            foreign.observed_furthest, None,
            "a chat line was read as an avatar block, and a window holding no block \
             recorded one"
        );

        let mut drain = Drain::new(started, before, object, ANSWER_WARM);
        drain.note(
            &chat_of(object, ANSWER_WARM),
            &mut observer,
            started + Duration::from_secs(1),
        );
        assert_eq!(drain.heard.as_deref(), Some(ANSWER_WARM));
        let renewed = drain.window.settle;
        assert_eq!(
            renewed,
            started + Duration::from_secs(1) + SETTLE_AFTER_ANSWER,
            "the first answer did not set the window to the answer plus the settle"
        );
        drain.note(
            &chat_of(object, ANSWER_WARM),
            &mut observer,
            started + Duration::from_secs(10),
        );
        assert_eq!(
            drain.window.settle, renewed,
            "a second answer renews the window, which is the unbounded wait"
        );
    }

    /// **The door's two figures keep the last of their kind in the window, and of
    /// the region's three figures two keep the first and one keeps the farthest.**
    /// The split is [`leg`]'s own from before the drain was lifted out of it, and it
    /// is witnessed here rather than argued because no live run can reach either
    /// branch: the door sends one `TeleportLocal` at 1987-1988 and returns at
    /// 1940-1941 on a refusal without one (`ScenePresence.cs` 1909-2000 at Pin10),
    /// so a window holding two of either is a window no grid produces, and a guard no
    /// grid can reach is killed by a test over encoded packets or by nothing.
    ///
    /// The region keeps the first for the reason the row is about: its blocks repeat
    /// every 91 ms, and the first at or after the answer is where the avatar came to
    /// rest while the ones after it are the fall.
    ///
    /// The farthest is the rule Q893's fourth finding added, and it is measured
    /// against the same two blocks as the two firsts and not against a third pair:
    /// one of the two is a metre from the leg's start and the other is not, so a
    /// window that kept only the first wrote a metre of travel as zero.
    #[test]
    fn the_window_keeps_the_last_door_packet_the_first_avatar_block_and_the_farthest() {
        let me = uuid::Uuid::from_u128(0x893);
        let object = uuid::Uuid::from_u128(0x89300001);
        let now = Instant::now();
        let mut observer = Observer::new(me);
        // A full block first, because a terse block is matched by the local id
        // learned from one.
        observer.note(&update_of(vec![avatar_block(7, me, [128.0, 128.0, 26.0])]));

        let landed_at = |x: f32| {
            let mut packet = TeleportLocal::default();
            packet.info.agent_id = me;
            packet.info.position = Vec3::new(x, 128.0, 30.0);
            packet_of(TeleportLocal::ID, &packet)
        };
        let failed = |reason: &str| {
            let mut packet = TeleportFailed::default();
            packet.info.agent_id = me;
            packet.info.reason = reason.as_bytes().to_vec();
            packet_of(TeleportFailed::ID, &packet)
        };

        // The leg's start, and the first region block's own position: the second is
        //   a metre east of it, which is the figure the farthest is measured against
        //   and the first is not.
        let started = Vec3::new(128.0, 128.0, 26.0);
        let mut drain = Drain::new(now, started, object, ANSWER_WARM);
        drain.note(&landed_at(150.0), &mut observer, now);
        drain.note(&landed_at(128.5), &mut observer, now);
        assert_eq!(
            drain.landed,
            Some(Vec3::new(128.5, 128.0, 30.0)),
            "the window kept the first `TeleportLocal`, so `after` would read a \
             position the door had already moved past"
        );
        drain.note(&failed("the first reason"), &mut observer, now);
        drain.note(&failed("the second"), &mut observer, now);
        assert_eq!(
            drain.failed.as_deref(),
            Some("the second"),
            "the window kept the first `TeleportFailed`, and the leg would have \
             reported a reason the region had already replaced"
        );

        // And the region's three figures read the same two blocks over the same
        //   window, so that the halves of the split are one witness and not three
        //   that could each be made to pass alone.
        drain.note(
            &terse_update_of(vec![terse_avatar_block(7, [128.0, 128.0, 26.0])]),
            &mut observer,
            now,
        );
        drain.note(
            &terse_update_of(vec![terse_avatar_block(7, [129.0, 128.0, 26.0])]),
            &mut observer,
            now,
        );
        assert_eq!(
            drain.observed,
            Some(Vec3::new(128.0, 128.0, 26.0)),
            "the window kept the region's second block, so a fall would be recorded \
             as where the avatar came to rest"
        );
        assert_eq!(
            drain.observed_furthest,
            Some(Vec3::new(129.0, 128.0, 26.0)),
            "the window kept the region's first block as the farthest, which is a \
             metre of travel the first figure reports as zero"
        );
    }

    /// One top-level function's own text, from the line its signature is on to the
    /// line that closes it. Every function this module holds outside its test
    /// module is at the top level, so a line that is a single `}` is that function's
    /// end, and the indentation of the test module's own functions keeps them out of
    /// it. A signature matching no line yields an empty body rather than a panic,
    /// which is what [`the_observer_reaches_every_leg_and_the_arrival`] measures
    /// against to show its own asserts cannot pass on a reader that found nothing.
    fn fn_body(source: &str, signature: &str) -> String {
        let mut body = String::new();
        let mut inside = false;
        for line in source.lines() {
            if inside {
                if line == "}" {
                    break;
                }
            } else if line.starts_with(signature) {
                inside = true;
            } else {
                continue;
            }
            body.push_str(line);
            body.push('\n');
        }
        body
    }

    /// The three observed fields' capture path is wired at six places, and no test
    /// of [`Observer`] can see any of them: [`Observer::note`] is a pure function
    /// over a packet and its own test feeds it packets by hand, so deleting the
    /// call in [`leg`], deleting the one in [`Drain::note`], building the drain from
    /// anything but the position the ask went out from, detaching the observer from
    /// [`arrival`], building the observer before the session is in the region, or
    /// leaving a leg unfed, leaves every test in the crate green while the
    /// recordings come back with the fields empty and a refusal indistinguishable
    /// from a leg whose avatar never moved -- the two statements the fields exist
    /// to tell apart. The wiring is read here at its call sites and not at the
    /// declarations beside it, the way the ask targets are read out of the LSL
    /// above.
    ///
    /// What this does **not** witness is the grid. The kept recordings carry
    /// populated observed figures, and only this wiring produces them: the refused
    /// warm leg holds `128.00021 128.00021 26.049849` under a `packet` of `none`,
    /// and on the side whose refusal moved the avatar `255.5 128.00021 26.040142`
    /// after the answer, and a run that lost either call would hold `- - -` there
    /// and compare green against a pair that missed it the same way. The farthest is
    /// the figure the third guard reads and the one no kept recording holds yet, and
    /// its absence is a `continue` and not a refusal: a leg whose drain never asked
    /// for the maximum reads as a leg the region said nothing about, so the wiring
    /// lost here is a refusal that passes rather than a row that is short.
    #[test]
    fn the_observer_reaches_every_leg_and_the_arrival() {
        let source = include_str!("script_local_teleport.rs");

        // The reader finds a body, and a signature it does not have finds none, so
        // the asserts below are not vacuous.
        assert!(
            fn_body(source, "async fn nowhere(").is_empty(),
            "the reader returned a body for a function this module does not hold"
        );
        assert!(
            fn_body(source, "impl Nowhere {").is_empty(),
            "the reader returned a body for an impl block this module does not hold"
        );

        let leg = fn_body(source, "async fn leg(");
        assert!(
            leg.contains("observer: &mut Observer"),
            "leg takes no observer, so the field it records can only be empty"
        );
        assert!(
            leg.contains("drain.note(&packet, observer, Instant::now())"),
            "leg drains its window and never asks the drain about the packets in it"
        );
        assert!(
            leg.contains("Drain::new(Instant::now(), before, object, answer)"),
            "leg builds its drain from anything but the position the ask went out \
             from, so the third figure is a distance from the map's origin and not \
             from the leg's own start"
        );
        assert!(
            leg.contains("observed_furthest: drain"),
            "leg holds the third figure and never reads it out of the drain that \
             kept it, so every recording carries `- - -` there"
        );

        let drain = fn_body(source, "impl Drain {");
        assert!(
            drain.contains("fn note(&mut self, packet: &IncomingPacket, observer: &mut Observer"),
            "the drain's reader takes no observer, so all three observed fields can \
             only be empty"
        );
        assert!(
            drain.contains("let seen = observer.note(packet);"),
            "the drain never asks the observer about the packet it was handed"
        );
        assert!(
            drain.contains("self.observed = self.observed.or(seen);"),
            "the drain reads a block and keeps neither figure"
        );
        assert!(
            drain.contains("if self.heard.is_some() {"),
            "the drain does not hold the second figure to the answer line, so it is \
             the first figure read twice"
        );
        assert!(
            drain.contains("self.observed_after_answer = self.observed_after_answer.or(seen);"),
            "the drain never assigns the second figure"
        );
        assert!(
            drain.contains("self.observed_furthest = Some(position);"),
            "the drain keeps the block farthest from the leg's start and never \
             assigns the figure, which is the third rule Q893's fourth finding asked \
             for"
        );
        assert!(
            drain.contains(".is_none_or(|kept| reached > (kept - self.before).length());"),
            "the drain's comparison against the block it holds is not strictly \
             greater, so a tie replaces the earlier block and the figure a window \
             reports depends on the order two equal blocks were read in"
        );
        assert!(
            drain.contains("self.window.answer(now);"),
            "the drain heard the answer and never renewed the window, so a region \
             that sends the packet behind the line is recorded as a door that sent \
             nothing"
        );

        let arrival = fn_body(source, "async fn arrival(");
        assert!(
            arrival.contains("observer: &mut Observer"),
            "the arrival takes no observer"
        );
        assert!(
            arrival.contains("observer.note(&packet)"),
            "the arrival does not feed the observer, so the id is learned a step late"
        );

        // The order in `run`: the session is in the region before the observer is
        // built, because the agent id it is built from is the one `enter` reports,
        // and both the arrival and the legs are fed it afterwards. Two feeds, one
        // for the arrival's own call and one for the leg's, which the two `contains`
        // below cannot both account for.
        let run = fn_body(source, "pub async fn run(");
        let entered = run
            .find("enter(http, harness")
            .expect("run no longer enters the region");
        let built = run
            .find("Observer::new(session.agent().agent_id)")
            .expect("run no longer builds the observer from the agent it logged in as");
        assert!(
            built > entered,
            "the observer is built before the session is in the region, so it is built \
             from an agent id the login has not reported yet"
        );
        assert!(
            run.contains("arrival(&mut session, &mut observer)"),
            "the arrival is not fed the observer"
        );
        assert_eq!(
            run.matches("&mut observer").count(),
            2,
            "the arrival and a leg are the two feeds, and one of them is gone"
        );
    }

    /// The guard is called, held until the recording is on the disk and raised before
    /// the silence it can cause: the three things no test of
    /// [`refuse_a_refusal_that_witnessed_a_move`] can see, because that function is
    /// pure over the legs and [`run`] is the only caller. The order is the measured
    /// one, and each of the three messages names the state that fires it and not the
    /// property it holds, so a reader who moves a call site into the failure sees the
    /// move they made and not its mirror. The avatar a refusal left at 255.5 is some
    /// 115 m from the object and outside the pin's 20 m `[Chat] say_distance`, so the
    /// next ask goes unanswered, and the run of 1 January 2027 failed on a leg whose
    /// script never spoke while the move that silenced it sat in the recording
    /// unwitnessed. Raised after the silence instead, the same run would have reported
    /// the silence and left the cause to a reader who had the capture beside it.
    #[test]
    fn the_move_refusal_is_raised_before_the_silence_the_move_causes() {
        let source = include_str!("script_local_teleport.rs");

        // The reader finds a body, and a signature it does not have finds none.
        assert!(
            fn_body(source, "async fn nowhere(").is_empty(),
            "the reader returned a body for a function this module does not hold"
        );

        let run = fn_body(source, "pub async fn run(");
        let call = "refuse_a_refusal_that_witnessed_a_move(name, &legs)";
        let called = run
            .find(call)
            .expect("run no longer asks the guard about the legs' own blocks");
        let written = run
            .find("std::fs::write(&path")
            .expect("run no longer writes the recording");
        assert!(
            called < written,
            "the guard is called after the recording is on the disk, so the verdict \
             is read off legs the recording has taken and is raised at the tail \
             instead of being held across the write"
        );
        let moved = run
            .find("moved?;")
            .expect("run no longer raises the move refusal");
        let silenced = run
            .find("silence?;")
            .expect("run no longer raises the silence refusal");
        assert!(
            moved < silenced,
            "the move is raised after the silence it causes, and the run reports a \
             script that never spoke instead of an avatar that moved"
        );
        assert!(
            moved > written,
            "the move refusal is raised before the recording is on the disk, and the \
             recording the refusal names as the evidence beside it is not there to \
             read"
        );
    }

    /// **A settling block followed by a moved one inside the same post-answer window
    /// is the move the two firsts hide**, which is Q893's fourth finding and the
    /// shape the review reproduced on the final leg: an encoded answer, then two
    /// avatar updates for the same local id, the first 17 ms after the answer at
    /// 11 mm from the leg's start and the second 108 ms after it a metre east with Y
    /// and Z unchanged, and no `TeleportLocal` at all. Pin10 returns from a land
    /// refusal at `ScenePresence.cs` 1940-1941 before it writes the pose and before
    /// the send gate at 1955, so the blocks are the only witness a refusal leaves,
    /// and a recorder that keeps the first of each half of the window writes the
    /// settling figure twice and a guard reading those two figures returns success on
    /// a leg whose own window holds a metre of travel.
    ///
    /// The two figures straddle the bound on their own arithmetic and not by a
    /// choice of tolerance: 11 mm against 500 against 1001. The first two asserts are
    /// the finding and the third is the fix, and all three read one pair of blocks so
    /// that a drain which kept the farthest and lost a first would not pass here.
    #[test]
    fn a_settling_block_followed_by_a_moved_one_in_the_same_window_is_refused() {
        let me = uuid::Uuid::from_u128(0x893);
        let object = uuid::Uuid::from_u128(0x89300001);
        let arrived = [128.0001, 128.0001, 26.059996];
        let settling = [128.00021, 128.00021, 26.049849];
        let moved = [129.00021, 128.00021, 26.049849];
        let now = Instant::now();

        let mut observer = Observer::new(me);
        observer.note(&update_of(vec![avatar_block(7, me, arrived)]));
        let mut drain = Drain::new(now, Vec3::from_array(arrived), object, ANSWER_WARM);
        drain.note(&chat_of(object, ANSWER_WARM), &mut observer, now);
        drain.note(
            &terse_update_of(vec![terse_avatar_block(7, settling)]),
            &mut observer,
            now + Duration::from_millis(17),
        );
        drain.note(
            &terse_update_of(vec![terse_avatar_block(7, moved)]),
            &mut observer,
            now + Duration::from_millis(108),
        );

        // The finding, on the two figures the guard read before this round: both hold
        // the settling block, so the metre the region reported 91 ms later is in
        // neither of them and the distance from the leg's start is 11 mm against a
        // bound of 500.
        assert_eq!(
            drain.observed,
            Some(Vec3::from_array(settling)),
            "the window kept no block before the answer"
        );
        assert_eq!(
            drain.observed_after_answer,
            Some(Vec3::from_array(settling)),
            "the block 17 ms after the answer was not the first at or after it"
        );
        // The fix: the same pair of blocks, and the farthest is the second one.
        assert_eq!(
            drain.observed_furthest,
            Some(Vec3::from_array(moved)),
            "the window kept the settling block as the farthest, so a metre of \
             travel reported 91 ms after the answer is a metre the guard cannot see"
        );

        let leg = Leg {
            name: crate::local_teleport::LEGS[0],
            before: arrived,
            after: None,
            observed: drain.observed.map(|v| [v.x, v.y, v.z]),
            observed_after_answer: drain.observed_after_answer.map(|v| [v.x, v.y, v.z]),
            observed_furthest: drain.observed_furthest.map(|v| [v.x, v.y, v.z]),
            packet: drain.landed.is_some(),
            answer: drain.heard,
        };
        assert!(
            !leg.packet,
            "the door sent a packet, and the guard skips it"
        );
        let error = refuse_a_refusal_that_witnessed_a_move(
            "script-teleport-refuse",
            std::slice::from_ref(&leg),
        )
        .expect_err("a refusal whose window holds a metre is an error");
        assert!(
            error.contains("the warm leg's door sent no TeleportLocal"),
            "the refusal names neither the leg nor the door: {error}"
        );
        assert!(
            error.contains("1.0 m from where the leg started"),
            "the refusal does not name the distance the farthest block reached: {error}"
        );
        assert!(
            error.contains(&format!("{} to {}", point(arrived), point(moved))),
            "the refusal does not name both positions, so the block the figure came \
             from cannot be found in the recording beside it: {error}"
        );
        assert!(
            error.contains(&format!(
                "past the {STILL_MILLIMETRES} mm a silent leg allows"
            )),
            "the refusal does not name the bound it read: {error}"
        );
        assert!(
            error.contains("`observed_furthest`"),
            "the refusal does not name the field it read, so a reader cannot tell \
             which of the three figures produced the metre: {error}"
        );
    }
}
