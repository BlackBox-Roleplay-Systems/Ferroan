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
//!
//! # Reaching an object
//!
//! The set format accepts a position anywhere in the home region, and the pin
//! bounds chat by distance, so an object that stands far from where the region
//! puts the avatar would never hear the ask and the run would report a set-up
//! failure that is not one. `[Chat] say_distance` is 20 m (`WorldCommModule.cs`
//! 103, read at 115, squared at 125, selected for `Say` at 419 and applied to
//! the ask at 737; `ChatModule.cs` 47 carries the same default and 445-453
//! applies it to delivery of the reply), and both bounds are three-dimensional —
//! `Vector3.DistanceSquared`, at `WorldCommModule.cs` 737 and `ChatModule.cs`
//! 451. The witness therefore walks: a teleport for each object whose line has not
//! arrived and is out of `SAY_RANGE - SLACK` of the avatar, one inside that range
//! asked again where it stands, and the avatar walked back to the arrival position, because
//! `ActivityDetector.OnConnectionClose` 100-124 at Pin10 stores the position an
//! agent had when its connection closed and the scenario that follows asks for
//! `last`.
//!
//! Four corners 200 m apart are out of chat range of one another, so no single
//! ask reaches all of them and the witness has to make one visit per corner. Each
//! visit is therefore bounded on its own and every outstanding object gets one,
//! which puts the total at [`ARRIVAL`] + [`FIRST`] + N × ([`LAND`] + [`VISIT`]) +
//! [`LAND`] for N distinct objects — 58 s for the one-object `trivial` set, 127 s
//! for the four-corner set, and 771 s at the 32 objects `live.scripted-objects`
//! allows. The bound is a bound and not an expectation: a set whose objects
//! answer the first ask is witnessed without the loop running at all, which is
//! what `trivial` and `collision-plate` do, and those two finish in the region of
//! [`ARRIVAL`] + [`FIRST`]. The walk back is the last [`LAND`], and the visits are
//! counted rather than timed because a clock cannot tell a set that is slow from
//! a set whose objects cannot hear each other.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use ferroan_protocol::IncomingPacket;
use glam::Vec3;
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

/// How long the first ask is given before the witness starts walking. A set
/// whose objects stand near the login point answers here and the witness never
/// moves, which is what `trivial` and `collision-plate` do; `corners` does
/// not, and this bounds how long such a set is left alone before the witness
/// goes to it.
const FIRST: Duration = Duration::from_secs(10);

/// How long one object gets to answer its own ask before the witness walks to
/// the next, so a script that never started does not spend the whole budget on
/// the first object of a set that has several. The wait ends early when that
/// object's own lines have arrived and not when the set's have, which is what
/// lets one visit hand the next object its whole [`VISIT`] rather than whatever
/// was left of a shared budget.
///
/// There is deliberately **no** shared wall-clock deadline over the whole wait.
/// The review of 29 December 2026 found one: a 30 s `WAIT` bounded the total and
/// the loop tested it at its top, so a set whose objects stand out of chat range
/// of each other starved whichever object the manifest named last — four corners
/// 200 m apart heard three of four, and reversing the manifest made a different
/// one the missing one. A total bound is only honest when it counts every term
/// that can run, and here the term it could not count was the visits it had not
/// reached. Every outstanding object now gets [`VISIT`] of its own, and the
/// number of visits is bounded by the object count rather than by a clock.
const VISIT: Duration = Duration::from_secs(8);

/// How long the login's own `AgentMovementComplete` is given, which is where the
/// witness reads both the position it walks back to and the region handle a
/// local teleport needs. The same wait and the same two fields
/// `scenario::teleport_scenario` reads them from.
const ARRIVAL: Duration = Duration::from_secs(10);

/// How long one local teleport is given to land. The same wait `scenario` gives
/// a teleport, for the same reason: a fall is physics and not a round trip.
const LAND: Duration = Duration::from_secs(15);

/// One drive step, the same as every scenario's.
const STEP: Duration = Duration::from_millis(100);

/// The pin's `[Chat] say_distance`, in metres: `WorldCommModule.cs` 103 at
/// Pin10 for the ask and `ChatModule.cs` 47 for delivery of the reply.
///
/// Public because Q893's `script-teleport-narrow` and `script-teleport-refuse`
/// gate their own object placement on the same figure rather than carrying a
/// second copy of it: their script's trigger and answer both travel as chat, so
/// an object standing further than this from the avatar is an object neither
/// side of the door can hear.
pub const SAY_RANGE: f32 = 20.0;

/// A const rather than a test, for the reason the [`LAND_TOLERANCE`] assertion
/// below gives: the gate is a gate on the pin's range only while this figure is
/// the pin's, and a drift should fail the build rather than leave the walk
/// test - whose literals pin the gate and not the const's name - holding a
/// range the pin no longer has. The first-pass review of 29 December 2026 found
/// that test deriving its offsets from this const and its neighbours, which
/// made every one of them an algebraic identity that stayed green through any
/// drift of either.
const _: () = assert!(
    SAY_RANGE == 20.0,
    "SAY_RANGE must stay the pin's [Chat] say_distance: WorldCommModule.cs 103 \
     at Pin10 7dbaf74dd6 (m_saydistance = 20, read at 115, squared at 125, \
     applied strictly at 737); ChatModule.cs 47 carries the same default"
);

/// How much of [`SAY_RANGE`] the witness keeps in hand. Both bounds compare
/// squared distances; the ask bound triggers a listen only strictly inside
/// (`WorldCommModule.cs` 737), while the reply bound delivers an equality and
/// refuses only beyond it (`ChatModule.cs` 451). The region also samples a
/// position the walk does not reproduce exactly, so an object within
/// [`SAY_RANGE`] - [`SLACK`] of the avatar is asked from where the avatar
/// stands and only a walk that is really needed is made.
const SLACK: f32 = 2.0;

/// How far the avatar must be from where the region put it before the witness
/// walks it back. Below this the walk is not worth a teleport, and the position
/// the region samples on logout is the one it would have sampled anyway.
const RETURN_SLACK: f32 = 0.5;

/// How far horizontally a local teleport may land from its target before the
/// witness calls the walk a failure rather than asking from there. The same
/// tolerance `scenario::teleport_scenario` holds a teleport to, and horizontal
/// for the same reason: a region may clamp the height it answers with, and a
/// walk that lands across the region is a harness failure and not a script that
/// did not start.
const LAND_TOLERANCE: f32 = 5.0;

/// The gap a walk accepts has to stay inside the range the ask then needs. The
/// tolerance measures the landing against the object the witness teleported
/// **to** - `walk` subtracts `target`, which `next_step` yields as the object's
/// own position - and not against where the avatar stood, so the separation an
/// accepted walk leaves is the tolerance and not the gate's `SAY_RANGE - SLACK`
/// plus it. A const rather than a test, for the reason
/// `crates/ferroan-region/tests/xmlrpc_fixtures.rs` gives for its own cap: a
/// tolerance raised past the range the gate leaves should fail the build rather
/// than the run, because the run's failure would then name a script that never
/// started for an ask that was simply out of range - which is the
/// misattribution [`SLACK`] is held back to prevent.
const _: () = assert!(
    LAND_TOLERANCE <= SAY_RANGE - SLACK,
    "LAND_TOLERANCE must stay inside SAY_RANGE - SLACK: a landing that far from \
     the object walked to puts the next ask out of range, and its missing line \
     would be reported as a script that never started"
);

/// One line the witness waits for: the object that must say it, the line, and
/// where the object stands.
#[derive(Clone, Debug)]
pub struct Expected {
    /// The object's `prims.UUID`. That column is the part UUID
    /// (`SQLiteSimulationData.cs` 1740 at Pin10) and it is what
    /// `ChatModule.cs` 246 puts in an object chat's sender, so a heard chat
    /// whose sender is not one of the set's objects is not evidence about them.
    pub object: Uuid,
    /// The fixed line the object's script says. A repeat is refused anywhere in
    /// the set and not only between objects — `load_dir` keeps one
    /// `witnesses` set for the whole set (`xtask/src/scripted_objects.rs` 426)
    /// and the refusal at 492-498 names two scripts, not two objects — so the
    /// line already names one script and the object half of the pair is about
    /// the sender: it is what keeps a line heard from an object the set does not
    /// name from standing in for one it does.
    pub line: String,
    /// The object's position in the region, in metres, and the place the
    /// witness walks to when its line has not arrived from where the region put
    /// the avatar. `set.json`'s `objects[].position`, which the installer stores
    /// in the `GroupPosition*` columns and is therefore the region-local
    /// coordinate both chat bounds measure in.
    pub position: [f32; 3],
}

/// Log the chat account in, ask every script to say its line, and wait until
/// every pair [`Harness::scripted_witnesses`] names has been heard from the
/// object that owes it, walking to the ones that stay silent. Each visit ends
/// when the object it walked to has answered and not when the whole set has, so
/// one silent object does not spend the budget the next one owes it. The account
/// is logged out on every path out of the circuit, the error paths included.
///
/// The chat type is checked and both halves of the pair are matched exactly, so
/// a witness line can only be heard from the script of the installed set that
/// says it.
pub async fn witness(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    if harness.scripted_witnesses.is_empty() {
        return Err("the harness was asked to witness a set and names no lines".to_string());
    }
    let expected = pairs_of(&harness.scripted_witnesses);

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
    // presence in range and excludes no sender — the only exclusions are a
    // non-zero destination at 297, the DebugChannel owner-only case at 300, the
    // child-agent parcel hide at 303-312 and the banned-or-restricted check at
    // 322 — so the avatar that asked hears what the object replies.
    let (mut session, _) = scenario::enter(http, harness, &harness.chat, "last").await?;

    // The logout runs on every path out of the circuit below, error paths
    // included: a `?` in `visit` returns here and not out of `witness`, so a
    // set-up failure, a teleport that times out or a landing off target does
    // not leave the chat account logged in and present in the region. A run
    // that fails here runs no scenario after it — `xtask/src/grid.rs` 3051
    // propagates the error out of `run_bot`, and the first leg's result is
    // bound rather than propagated (2164-2166) so the second leg's guard at
    // 2090 never sees a success — which is why this is about the region a
    // failed run leaves behind and not about a verdict. The missing-lines path
    // has always logged out before it reported; an error path that did not was
    // an accident of `?` and not a decision. A logout that fails itself travels
    // with the error that caused it rather than replacing it.
    let outcome = visit(&mut session, harness, &expected).await;
    let out = scenario::leave(harness, &mut session, &harness.chat).await;
    match outcome {
        Ok(line) => {
            out?;
            Ok(line)
        }
        Err(error) => Err(match out {
            Ok(()) => error,
            Err(logout) => format!("{error}; the logout after it also failed: {logout}"),
        }),
    }
}

/// One witness's whole circuit: the arrival, the first ask, one visit per silent
/// object in the set's order, the walk back, and the count of what was heard.
/// Every `?` in here returns to [`witness`], which logs the account out on the
/// way, so nothing in it has to clean up after itself.
async fn visit(
    session: &mut Session,
    harness: &Harness,
    expected: &BTreeSet<(Uuid, String)>,
) -> Result<String, String> {
    let mut heard: BTreeSet<(Uuid, String)> = BTreeSet::new();
    let (start, handle) = arrival(session, expected, &mut heard).await?;
    let mut here = start;

    // The first ask goes out from where the region put the avatar. A set whose
    // objects stand near the login point is witnessed without the witness moving
    // at all, and the account's position is left as the region set it. This is
    // the one wait over the whole set, and the only one: no object has been
    // singled out yet, so a set that answers from where it stands is done here.
    ask(session).await?;
    wait(session, expected, &mut heard, None, Instant::now() + FIRST).await?;

    // Then one visit per object whose line has not arrived, and the ask again on
    // landing. An object already inside the range is asked again without a walk,
    // which is the one thing a late listener can still be waiting for. Each visit
    // ends when the object it walked to has answered and not when the whole set
    // has, so a set whose members cannot hear one another — four corners 200 m
    // apart — still gives every one of them a VISIT of its own, and the loop ends
    // when every outstanding object has had one rather than when a clock says so.
    let visits = visits_of(&harness.scripted_witnesses);
    let mut visited: BTreeSet<Uuid> = BTreeSet::new();
    // The loop ends when `next_unvisited` returns `None`, which is either nothing
    // outstanding or every outstanding line belonging to an object already
    // visited, so walking again would only spend the budget on a script that
    // has already had its ask. The insert is inside that call and not here, so
    // no iteration can leave its object unrecorded however its work ends.
    while let Some((object, target)) = next_unvisited(&visits, expected, &heard, &mut visited) {
        if needs_walk(here, target) {
            here = walk(session, handle, target, expected, &mut heard).await?;
        }
        ask(session).await?;
        wait(
            session,
            expected,
            &mut heard,
            Some(object),
            Instant::now() + VISIT,
        )
        .await?;
    }

    // The account goes back where the region put it before it logs out, so the
    // scenario that follows this witness starts where an unwitnessed run would
    // have started it and not at an object: the pin stores the position an agent
    // had when its connection closed (`ActivityDetector.cs` 100-124 at Pin10)
    // and a following `enter(…, "last")` begins there.
    if needs_return(here, start) {
        walk(session, handle, start, expected, &mut heard).await?;
    }

    let missing: Vec<String> = expected
        .difference(&heard)
        .map(|(object, line)| format!("{object} ({line})"))
        .collect();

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

/// The pairs a set owes, in the order the set names them and deduplicated, which
/// is what both the waiter and the tests below wait for. The loader refuses a
/// repeat anywhere in a set (`xtask/src/scripted_objects.rs`), so the deduplication
/// is a guard on the order rather than on the data.
fn pairs_of(witnesses: &[Expected]) -> BTreeSet<(Uuid, String)> {
    witnesses
        .iter()
        .map(|witness| (witness.object, witness.line.clone()))
        .collect()
}

/// One visit per object, in the order the set names them, so an object carrying
/// two scripts is walked to once and the walks run in a fixed order whatever the
/// inbox does.
fn visits_of(witnesses: &[Expected]) -> Vec<(Uuid, Vec3)> {
    let mut out: Vec<(Uuid, Vec3)> = Vec::new();
    for witness in witnesses {
        let target = Vec3::new(
            witness.position[0],
            witness.position[1],
            witness.position[2],
        );
        if !out.iter().any(|(seen, _)| *seen == witness.object) {
            out.push((witness.object, target));
        }
    }
    out
}

/// Whether `object` still owes a line the set names. The pair is matched whole
/// and not by object alone, so an object carrying two scripts owes both and is
/// not done when the first of them arrives.
fn owes(
    object: Uuid,
    expected: &BTreeSet<(Uuid, String)>,
    heard: &BTreeSet<(Uuid, String)>,
) -> bool {
    expected
        .iter()
        .any(|pair| pair.0 == object && !heard.contains(pair))
}

/// The next object to walk to: the first one the set names that still owes a
/// line and that has not been visited. `None` when nothing is outstanding or
/// when every outstanding line belongs to an object already visited, which is
/// what ends the walk loop rather than sending the avatar round the region a
/// second time.
///
/// The visit count and not a clock is what bounds the loop. `visited` grows by
/// one on every iteration and nothing is ever returned twice, so the loop runs
/// at most `visits.len()` times, and that is bounded by the object count the
/// loader refuses a set above (`live.scripted-objects`, 32, at
/// `xtask/src/scripted_objects.rs`).
fn next_step(
    visits: &[(Uuid, Vec3)],
    expected: &BTreeSet<(Uuid, String)>,
    heard: &BTreeSet<(Uuid, String)>,
    visited: &BTreeSet<Uuid>,
) -> Option<(Uuid, Vec3)> {
    visits.iter().find_map(|(object, target)| {
        (!visited.contains(object) && owes(*object, expected, heard)).then_some((*object, *target))
    })
}

/// The same pick, with the object recorded as visited **before** the caller does
/// any work on it. The insert lives here and not in either caller's loop because
/// it is the one thing that makes the loop terminate: [`next_step`] returns an
/// object only while `visited` does not hold it, so a loop that recorded nothing
/// would spend a visit on the same object forever, and the bound
/// `ARRIVAL + FIRST + N × (LAND + VISIT) + LAND` that `docs/LIVE.md` publishes
/// would count waits for a circuit that never reached its end.
///
/// Both callers go through this one — [`visit`] for real, and the module's loop
/// test for its selection alone — so the order is witnessed over the production
/// code and not over a copy of it. A helper that re-implemented the loop would
/// carry its own insert and stay green while the production loop lost its own,
/// which is the shape the self-review of `fd53d9389d` found, and the mutation
/// that shape allows: deleting the insert from [`visit`]'s loop left all 148 of
/// the crate's lib tests passing.
fn next_unvisited(
    visits: &[(Uuid, Vec3)],
    expected: &BTreeSet<(Uuid, String)>,
    heard: &BTreeSet<(Uuid, String)>,
    visited: &mut BTreeSet<Uuid>,
) -> Option<(Uuid, Vec3)> {
    let step = next_step(visits, expected, heard, visited)?;
    visited.insert(step.0);
    Some(step)
}

/// Whether the avatar has to move at all. Both chat bounds measure from the
/// avatar's position, so an object inside [`SAY_RANGE`] - [`SLACK`] of it is
/// asked from where it stands.
fn needs_walk(here: Vec3, target: Vec3) -> bool {
    (here - target).length() > SAY_RANGE - SLACK
}

/// Whether the avatar is far enough from where the region put it to be worth
/// walking back before it logs out.
fn needs_return(here: Vec3, start: Vec3) -> bool {
    (here - start).length() > RETURN_SLACK
}

/// Where the region put the avatar, and the region handle a local teleport
/// needs. Both come from the login's own `AgentMovementComplete`, and a line
/// heard on the way is kept rather than spent on the wait.
async fn arrival(
    session: &mut Session,
    expected: &BTreeSet<(Uuid, String)>,
    heard: &mut BTreeSet<(Uuid, String)>,
) -> Result<(Vec3, u64), String> {
    let mut start = None;
    let mut handle = None;
    let deadline = Instant::now() + ARRIVAL;
    while Instant::now() < deadline && (start.is_none() || handle.is_none()) {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            start = world::movement_position(&packet).or(start);
            if handle.is_none()
                && let Some((_, seen)) = world::movement_look(&packet)
            {
                handle = Some(seen);
            }
            one(&packet, expected, heard);
        }
    }
    let (Some(start), Some(handle)) = (start, handle) else {
        return Err(
            "the witness logged in and the region sent no AgentMovementComplete".to_string(),
        );
    };
    Ok((start, handle))
}

/// Send the ask once, on channel 0, from wherever the avatar stands.
async fn ask(session: &mut Session) -> Result<(), String> {
    let mut request = world::say(session.agent(), ASK);
    request.chat_data.channel = 0;
    session
        .send(&request, true)
        .await
        .map_err(|error| error.to_string())
}

/// Drive the session until the lines this visit is waiting for have been heard
/// or `until` passes. `object` is the one just asked: `None` for the first ask,
/// from where the region put the avatar, which waits for the whole set because no
/// single object has been singled out yet, and `Some` for a visit, which ends as
/// soon as that object's own lines have arrived.
///
/// Waiting for the whole set during a visit is what starved the last object of a
/// set whose members cannot hear one another. The visit kept driving past its own
/// answer because the distant ones were still missing, the shared 30 s deadline
/// ran down meanwhile, and the loop's deadline test then ended it before the
/// fourth corner was ever walked to.
async fn wait(
    session: &mut Session,
    expected: &BTreeSet<(Uuid, String)>,
    heard: &mut BTreeSet<(Uuid, String)>,
    object: Option<Uuid>,
    until: Instant,
) -> Result<(), String> {
    while Instant::now() < until && outstanding(object, expected, heard) {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        drain(session, expected, heard);
    }
    Ok(())
}

/// Whether anything is still outstanding for this visit to wait for: every pair
/// the set has not heard yet for the first ask, and only the pairs `object` owes
/// for a visit.
fn outstanding(
    object: Option<Uuid>,
    expected: &BTreeSet<(Uuid, String)>,
    heard: &BTreeSet<(Uuid, String)>,
) -> bool {
    match object {
        None => heard.len() < expected.len(),
        Some(object) => owes(object, expected, heard),
    }
}

/// Local-teleport the avatar to `target` and return where it landed. The
/// region's own reply and not the request is what says where it went:
/// `TeleportLocal.info.position`. A line heard on the way is kept.
async fn walk(
    session: &mut Session,
    handle: u64,
    target: Vec3,
    expected: &BTreeSet<(Uuid, String)>,
    heard: &mut BTreeSet<(Uuid, String)>,
) -> Result<Vec3, String> {
    session
        .send(&world::teleport_to(session.agent(), handle, target), true)
        .await
        .map_err(|error| error.to_string())?;
    let mut landed = None;
    let mut failed = None;
    let deadline = Instant::now() + LAND;
    while landed.is_none() && failed.is_none() && Instant::now() < deadline {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            if let Some(position) = world::teleport_landed(&packet) {
                landed = Some(position);
            } else if let Some(reason) = world::teleport_failure(&packet) {
                failed = Some(reason);
            } else {
                one(&packet, expected, heard);
            }
        }
    }
    if let Some(reason) = failed {
        return Err(format!("the witness could not walk to {target}: {reason}"));
    }
    let landed = landed.ok_or_else(|| {
        format!(
            "the witness walked to {target} and the region sent no TeleportLocal \
             (region handle {handle})"
        )
    })?;
    let horizontal = (landed.x - target.x).hypot(landed.y - target.y);
    if horizontal > LAND_TOLERANCE {
        return Err(format!(
            "the witness walked to {target} and landed at {landed}, {:.1} m off \
             horizontally; an ask from there is out of range and the missing line \
             would not be a verdict on the script",
            horizontal
        ));
    }
    Ok(landed)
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

    fn expected(object: Uuid, line: &str, position: [f32; 3]) -> Expected {
        Expected {
            object,
            line: line.to_owned(),
            position,
        }
    }

    /// The walks are the part of the witness a committed set does not reach, so
    /// the choices they make are held here: one visit per object in the order
    /// the set names them, the next silent object taken in that order, and the
    /// loop ending rather than walking round the region twice when every
    /// remaining line belongs to an object already visited.
    #[test]
    fn the_witness_walks_to_each_silent_object_once_and_in_set_order() {
        let witnesses = vec![
            expected(plate(), LINE_1, [128.0, 132.0, 26.5]),
            expected(falling(), LINE_2, [24.0, 24.0, 26.5]),
            expected(plate(), LINE_1, [128.0, 132.0, 26.5]),
        ];
        let visits = visits_of(&witnesses);
        assert_eq!(
            visits.iter().map(|(object, _)| *object).collect::<Vec<_>>(),
            vec![plate(), falling()],
            "an object carrying two scripts is visited once, in the set's order"
        );

        let pairs = pairs_of(&witnesses);
        let silent: BTreeSet<(Uuid, String)> = BTreeSet::new();
        let unvisited: BTreeSet<Uuid> = BTreeSet::new();
        assert_eq!(
            next_step(&visits, &pairs, &silent, &unvisited).map(|(object, _)| object),
            Some(plate()),
            "the first silent object the set names"
        );

        let visited = BTreeSet::from([plate()]);
        assert_eq!(
            next_step(&visits, &pairs, &silent, &visited).map(|(object, _)| object),
            Some(falling()),
            "an object already visited is not walked to again"
        );

        // Every remaining line belongs to an object already walked to, which is
        // the case that ends the loop rather than spending the budget a second
        // time on an object whose script has already had its ask.
        let all_visited = BTreeSet::from([plate(), falling()]);
        let heard = BTreeSet::from([(falling(), LINE_2.to_owned())]);
        assert_eq!(
            next_step(&visits, &pairs, &heard, &all_visited).map(|(object, _)| object),
            None,
            "the walk loop ends rather than visiting an object twice"
        );

        assert_eq!(
            next_step(&visits, &pairs, &silent, &unvisited),
            Some((plate(), Vec3::new(128.0, 132.0, 26.5))),
            "the visit carries the position the set wrote"
        );
    }

    // The four corners the review of 29 December 2026 planted, which `CORNERS`
    // holds and the helpers below read: four copies of the `trivial` script at
    // the x and y coordinates 24 and 224, all at z = 26.5 as the review has
    // them, each with its own id and its own line, under the ids
    // `fixtures/scripted-objects/corners/set.json` carries.
    //
    // The const is public and sits below this module because
    // `the_committed_sets_load_and_their_scripts_agree_with_them` in
    // `xtask/src/scripted_objects.rs` holds it against the fixture it parses,
    // and a const inside `#[cfg(test)]` is invisible to that test. What the
    // move buys is the tie these helpers lacked: the ids and the lines were
    // built from the index the set names them in, so an edit to either half of
    // the fixture left every test here green over a set the tree no longer
    // commits, and the positions were tied to nothing but a sentence naming a
    // test. All three fields are the fixture's own now.

    /// The uuid one corner carries, read from the const and not built from it.
    fn corner_id(corner: &Corner) -> Uuid {
        Uuid::parse_str(corner.id).unwrap()
    }

    /// The corner the set names `n`, by the uuid it carries.
    fn corner(n: u8) -> Uuid {
        corner_id(&CORNERS[(n - 1) as usize])
    }

    /// The line the corner the set names `n` says.
    fn corner_line(n: u8) -> String {
        CORNERS[(n - 1) as usize].line.to_owned()
    }

    /// The four corners as the witness's own pairs, in the order the set names
    /// them, which is the order `visit` walks them in.
    fn corner_witnesses() -> Vec<Expected> {
        CORNERS
            .iter()
            .map(|corner| expected(corner_id(corner), corner.line, corner.position))
            .collect()
    }

    /// The same four corners with only the manifest order reversed, which is the
    /// experiment the review ran: it changed no position, no id and no line, and
    /// the missing script moved from the one named last to the one named first.
    fn reversed_corner_witnesses() -> Vec<Expected> {
        let mut witnesses = corner_witnesses();
        witnesses.reverse();
        witnesses
    }

    /// Run the loop's selection to its end over a set where nothing answers, and
    /// return the objects it walked to. The selection is [`visit`]'s own
    /// `next_unvisited` and not a copy of it, so the insert-before-the-work
    /// order that makes the loop terminate is the production one — a helper
    /// that re-implemented the loop would carry its own insert and leave the
    /// production loop free to lose its own unseen.
    fn walked(witnesses: &[Expected], heard: &BTreeSet<(Uuid, String)>) -> Vec<Uuid> {
        let visits = visits_of(witnesses);
        let pairs = pairs_of(witnesses);
        let mut visited: BTreeSet<Uuid> = BTreeSet::new();
        let mut out: Vec<Uuid> = Vec::new();
        while let Some((object, _)) = next_unvisited(&visits, &pairs, heard, &mut visited) {
            out.push(object);
        }
        out
    }

    /// Every outstanding object gets a visit of its own, in either manifest
    /// order. The review's finding was that the witness heard three of the four
    /// corners and reported the fourth's script as never started, and that
    /// reversing the manifest made a *different* corner the missing one — so the
    /// defect was in the order the set happened to name its objects and not in
    /// the set, and holding only one order would not have held it.
    #[test]
    fn every_outstanding_corner_gets_its_own_visit_in_either_manifest_order() {
        for witnesses in [corner_witnesses(), reversed_corner_witnesses()] {
            let silent: BTreeSet<(Uuid, String)> = BTreeSet::new();
            let visited = walked(&witnesses, &silent);
            assert_eq!(
                visited,
                visits_of(&witnesses)
                    .iter()
                    .map(|(object, _)| *object)
                    .collect::<Vec<_>>(),
                "every silent object is walked to exactly once, in the set's own order"
            );
            assert_eq!(visited.len(), 4, "all four corners get a visit");
        }

        // A corner that has already answered is skipped and the others are
        // unaffected, which is the case the review's first run reached: objects
        // 1, 2 and 3 answered and object 4 was the one never walked to.
        let mut heard = BTreeSet::from([(corner(1), corner_line(1))]);
        assert_eq!(
            walked(&corner_witnesses(), &heard),
            vec![corner(2), corner(3), corner(4)],
            "a corner that answered is not walked to again"
        );
        heard = BTreeSet::from([(corner(4), corner_line(4))]);
        assert_eq!(
            walked(&corner_witnesses(), &heard),
            vec![corner(1), corner(2), corner(3)],
            "the last corner named is still reached when an earlier one answered"
        );

        // And when all four answer there is nothing to walk to at all, so the
        // loop ends without spending a visit.
        let all: BTreeSet<(Uuid, String)> =
            (1..=4u8).map(|n| (corner(n), corner_line(n))).collect();
        assert!(
            walked(&corner_witnesses(), &all).is_empty(),
            "a set that answered everything is witnessed without a walk"
        );
    }

    /// A visit ends when the object it walked to has answered and not when the
    /// whole set has. These two conditions are what the review's finding turns
    /// on, and they differ exactly when one object has answered while another is
    /// still silent — which for a set whose members cannot hear one another is
    /// every visit but the last.
    #[test]
    fn a_visit_ends_on_its_own_object_and_not_on_the_whole_set() {
        let witnesses = corner_witnesses();
        let pairs = pairs_of(&witnesses);

        let heard = BTreeSet::from([(corner(1), corner_line(1))]);
        assert!(
            outstanding(None, &pairs, &heard),
            "the first ask waits for the whole set, so three missing lines keep it going"
        );
        assert!(
            outstanding(Some(corner(2)), &pairs, &heard),
            "corner 2 has not answered, so its visit is still waiting"
        );
        assert!(
            !outstanding(Some(corner(1)), &pairs, &heard),
            "corner 1 has answered, so the visit that walked to it ends however many \
             corners are still silent"
        );

        // An object carrying two scripts owes both, so hearing one of them does
        // not end its visit. This is the pair case `a_line_is_heard_only_from_the
        // _object_that_owes_it` holds for the sender, applied to the wait.
        let two = vec![
            expected(plate(), LINE_1, [128.0, 132.0, 26.5]),
            expected(plate(), LINE_2, [128.0, 132.0, 26.5]),
        ];
        let pairs = pairs_of(&two);
        let mut heard = BTreeSet::from([(plate(), LINE_1.to_owned())]);
        assert!(
            owes(plate(), &pairs, &heard),
            "the plate owes a second line, so its visit is not over"
        );
        assert!(
            outstanding(Some(plate()), &pairs, &heard),
            "and the wait for it is still going"
        );
        heard.insert((plate(), LINE_2.to_owned()));
        assert!(
            !owes(plate(), &pairs, &heard),
            "both lines heard, the plate owes nothing"
        );

        // An object the set does not name owes nothing, so it is never waited
        // for and never walked to.
        assert!(
            !owes(falling(), &pairs, &heard),
            "an object outside the set is not somebody's debt"
        );
    }

    /// All four corners stand out of say range of where the region puts the
    /// avatar, and out of range of one another, so no single ask reaches more
    /// than one of them. That is the fact the review's reproduction rests on and
    /// it is held here rather than assumed: were a corner inside the range, the
    /// committed set would not witness the walk path at all and the test above
    /// would be holding a loop no run reaches.
    #[test]
    fn all_four_corners_stand_out_of_say_range_of_the_login_position() {
        // Where the region puts the avatar, as `fixtures/login/flow/success.json`
        // 27 records a C# login landing at, the same vector
        // `a_walk_is_only_made_for_an_object_out_of_say_range` takes it from.
        let here = Vec3::new(128.5, 130.25, 30.0);
        let corners: Vec<Vec3> = CORNERS
            .iter()
            .map(|corner| Vec3::new(corner.position[0], corner.position[1], corner.position[2]))
            .collect();
        for (index, target) in corners.iter().enumerate() {
            assert!(
                needs_walk(here, *target),
                "corner {} stands {:.1} m from the login position and is walked to",
                index + 1,
                (here - *target).length()
            );
        }
        for (a, from) in corners.iter().enumerate() {
            for (b, to) in corners.iter().enumerate().skip(a + 1) {
                assert!(
                    needs_walk(*from, *to),
                    "corners {} and {} stand {:.1} m apart, so one ask cannot serve both",
                    a + 1,
                    b + 1,
                    (*from - *to).length()
                );
            }
        }
    }

    /// The range the witness keeps in hand is inside the pin's, and the pin's
    /// ask bound refuses an equality - 737 triggers a listen only strictly
    /// inside - so the slack is not cosmetic: an object at the pin's 20 m
    /// itself is walked to and one inside the 18 m gate is asked from where
    /// the avatar stands.
    ///
    /// Every distance asserted here is a literal and not an offset off
    /// [`SAY_RANGE`], [`SLACK`] or [`RETURN_SLACK`]: an offset built from the
    /// constants under test is an algebraic identity - `x - 0.01 > x` is false
    /// for every `x` - and stays green while the constants drift away from the
    /// pin, which is what the first-pass review of 29 December 2026 found. The literals
    /// pin the gate to [18.0, 18.01) and the return slack to [0.5, 0.6), and
    /// the const assertion above the module fails the build if [`SAY_RANGE`]
    /// moves off the pin's 20.
    #[test]
    fn a_walk_is_only_made_for_an_object_out_of_say_range() {
        // Where the region puts the avatar, as this tree's own login capture
        // records it: `fixtures/login/flow/success.json` 27 reads
        // `last_position` "128.5, 130.25, 30" out of a C# login. The review of
        // 28 December 2026 brackets the same point from the other side — the
        // committed `trivial` object at [128,132,26.5] was heard from it and the
        // same object moved to [24,24,26.5] was not — which is what makes the
        // two assertions below the pair rather than two numbers.
        let here = Vec3::new(128.5, 130.25, 30.0);
        let near = Vec3::new(128.0, 132.0, 26.5);
        assert!(
            !needs_walk(here, near),
            "the committed trivial object stands {:.1} m away and is asked from here",
            (here - near).length()
        );
        // The same object at the position the review of 28 December 2026 moved
        // it to, which is out of range and was reported as a script that never
        // started.
        let moved = Vec3::new(24.0, 24.0, 26.5);
        assert!(
            needs_walk(here, moved),
            "the review's moved object stands {:.1} m away and is walked to",
            (here - moved).length()
        );
        // The gate is `SAY_RANGE - SLACK`, 18.0 m, and both sides of that
        // literal boundary are asserted: inside it an object is asked from where
        // the avatar stands, outside it is walked to, and at exactly it no walk
        // is made, because the gate refuses an equality the way the pin's ask
        // bound does (`WorldCommModule.cs` 737 triggers a listen only strictly
        // inside); the reply bound (`ChatModule.cs` 451) instead delivers an
        // equality and refuses only beyond.
        assert!(
            !needs_walk(here, here + Vec3::X * 17.99),
            "17.99 m is inside the 18.0 m gate and is asked from here"
        );
        assert!(
            !needs_walk(here, here + Vec3::X * 18.0),
            "the gate refuses an equality, so an object at exactly 18.0 m is asked from here"
        );
        assert!(
            needs_walk(here, here + Vec3::X * 18.01),
            "18.01 m is outside the gate and is walked to"
        );
        // An object at the pin's own 20 m is walked to: the gate is strictly
        // inside the pin's range, and at exactly 20 m the pin's ask bound
        // refuses the listen (737 compares strictly), so the walk is the only
        // way that line can be heard. The Y axis also witnesses that the bound
        // is three-dimensional and not per-axis.
        assert!(
            needs_walk(here, here + Vec3::Y * 20.0),
            "an object at the pin's 20 m say_distance itself is out and is walked to"
        );
        // The return slack is 0.5 m, pinned by literals for the same reason: a
        // drift of exactly 0.5 m is left where it is - the gate refuses an
        // equality - and 0.6 m is walked back before the logout.
        assert!(
            !needs_return(here, here + Vec3::X * 0.5),
            "a drift of exactly the 0.5 m return slack is left where it is"
        );
        assert!(
            needs_return(here, here + Vec3::X * 0.6),
            "beyond the return slack the avatar is walked back before it logs out"
        );
    }
}

// The committed corners, placed after the test module that walks them and where
// `xtask` can read them: a const inside `#[cfg(test)]` is invisible to
// `the_committed_sets_load_and_their_scripts_agree_with_them`, and the tie
// between `fixtures/scripted-objects/corners/set.json` and the data the bot's
// corners tests hold is only a tie if that test can see both halves.

/// One corner of the committed `fixtures/scripted-objects/corners/set.json`:
/// the object the set installs, where it puts it, and the line its script says.
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    /// The object's `prims.UUID`, as the set's `objects[].id` carries it.
    pub id: &'static str,
    /// Where the set puts the object, x, y and z in metres, as
    /// `objects[].position` carries it: the region-local coordinate both chat
    /// bounds measure in, and the place the witness walks to when its line has
    /// not arrived.
    pub position: [f32; 3],
    /// The line the object's script says from its `state_entry` and again on
    /// [`ASK`], as the set's `scripts[].witness` carries it.
    pub line: &'static str,
}

/// The four corners the review of 29 December 2026 planted, in the order
/// `fixtures/scripted-objects/corners/set.json` names them: four copies of the
/// `trivial` script at the x and y coordinates 24 and 224, all at z = 26.5 as
/// the review has them, each with its own id and its own line.
///
/// The three fields are transcribed and not derived, because the corners tests
/// walk this set and a pattern that produced them would say nothing about it.
/// `corner_id`, `corner` and `corner_line` in the test module read these four,
/// so the ids, the positions and the lines those tests use are the fixture's
/// own and not an index the set happens to number its objects with.
///
/// Nothing in `tools/bot` reads the fixture - the crate carries no JSON
/// dependency, and adding one for a test would be the wrong trade - so
/// `the_committed_sets_load_and_their_scripts_agree_with_them` in
/// `xtask/src/scripted_objects.rs` parses it and holds this const against it.
/// That is a comparison and not a cross-reference: an edit to the set or to
/// this const fails that test, so the two halves cannot drift while it is
/// green. The comparison is ordered on both sides, which is what makes the
/// order above a claim something reads rather than a doc comment's own: the
/// fixture's pairs are collected in the order its `objects` array names them
/// and this const in the order it is written, and the two are asserted equal
/// element by element, so reversing either one fails. A run's own witness has never read this const - `run_bot` loads the
/// set `--scripted` names and waits for the pairs it carries - so nothing here
/// changes what a live run hears.
pub const CORNERS: [Corner; 4] = [
    Corner {
        id: "89500003-0000-4000-8000-000000000001",
        position: [24.0, 24.0, 26.5],
        line: "ferroan scripted corner 1 started",
    },
    Corner {
        id: "89500003-0000-4000-8000-000000000002",
        position: [24.0, 224.0, 26.5],
        line: "ferroan scripted corner 2 started",
    },
    Corner {
        id: "89500003-0000-4000-8000-000000000003",
        position: [224.0, 24.0, 26.5],
        line: "ferroan scripted corner 3 started",
    },
    Corner {
        id: "89500003-0000-4000-8000-000000000004",
        position: [224.0, 224.0, 26.5],
        line: "ferroan scripted corner 4 started",
    },
];
