// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The course and the proof of who owns the pose (Q830).
//!
//! Two circuits. The walker rezzes a step, an inclined ramp, a wall and a raised
//! landing by normal viewer messages, walks a fixed input script along the line
//! they stand on and deletes them again; the watcher samples the walker's pose
//! the whole time and the run writes those samples to one file. Every message is
//! one a viewer sends, so the same code runs against a Ferroan home and against
//! a C# one and nothing here branches on which it is - the only branch is the
//! file's name.
//!
//! The pieces stand on the walk line and each one is a different box at a
//! different tilt, because `ObjectAdd` carries a scale and a rotation and nothing
//! else about a shape: those two fields are the whole claim a piece can make, and
//! four identical cubes at four places would let one wait stand for all four.
//! What the avatar does when it meets them - whether it climbs the ramp, is held
//! by the wall, or passes through both - is the two-server comparison Q834 owns,
//! and this row does not assert it.
//!
//! The cleanup follows [`super::finish_observed_walk`], not
//! [`super::build_scenario`]. That function propagates every step with `?` and
//! deletes only after the last assertion, so a failure part-way leaves the
//! course standing in the region. Here the samples are written and every prim
//! the run confirmed deleted *before* the walk's verdict reaches
//! `finish_observed_walk`, which logs both circuits out whatever that verdict
//! says.
//!
//! A piece whose confirm timed out, or whose circuit errored on the drive, is
//! still a piece the region made, and the one circuit that saw it carries the
//! local id, which is the only handle on a prim: `ObjectAdd` carries no identity
//! the sender chose. Such a wait hands that id back beside its failure, so the
//! cleanup deletes the piece instead of leaving it standing, while the
//! two-circuit confirmation still fails and still says so. A wait that matched
//! more than one distinct prim keeps nothing, because then no single id is the
//! one the caller meant and deleting either would be a guess.
//!
//! The two sides' files are evidence and not a comparison. Whether a walking
//! avatar's collision plane is the one D38's analytic walker computes or the
//! one Jolt's `CharacterVirtual` computes is Q834's question. This item only
//! guarantees that both files exist, carry the bytes the region actually sent,
//! and that every prim it confirmed is accounted for: deleted with both circuits
//! seeing it gone, or named among the failures.

use std::time::{Duration, Instant};

use glam::{Quat, Vec3};
use uuid::Uuid;

use super::observer::{POSE_SAMPLE_LIMIT, PoseSample};
use super::{Harness, ObserverSession, near_vec};
use crate::session::Session;
use crate::world::{self, SeenObject};

/// How long each wait for a region's reply is allowed to take, the same span
/// the prim scenarios use.
const WAIT: Duration = Duration::from_secs(15);
/// Metres a region raises a rezzed prim above the point the packet named.
///
/// Not half of the piece's own height: `AddNewPrim` hands `GetNewRezLocation` a
/// hard-coded 0.5 m scale (`Scene.cs` 2695) and the raise is that scale's Z over
/// two (`Scene.cs` 2671), so every piece gets the same 0.25 whatever its box is.
/// Ferroan follows the same two numbers (`crates/ferroan-scene/src/rez.rs` 107,
/// 248, `OBJECT_ADD_SCALE`).
///
/// The packet therefore names the centre *minus* this rise: sending the centre
/// itself stands every piece a quarter of a metre above the terrain the course
/// put it on, which is what the review measured on the first step - a bottom of
/// 25.25 m and a top of 25.65 m over a 25.00 m terrain, against an intended top
/// of 25.40 m. [`ray_endpoint`] does the subtraction, and the tests undo the rule
/// to read a landing back without a region.
const REZ_RAISE: f32 = 0.25;
/// Metres from the terrain surface up to the arrival centre a region reports.
///
/// Pin10 `JoltScene.cs` `ArrivalCentreZ` (1214-1221) builds it as the terrain
/// height 25.0 plus the stand's half-height 1.05 plus the feet offset 0.0 plus a
/// 0.01 lift, and the committed capture
/// `fixtures/arrival-centre/exchanges.json` records an arrival position of
/// 26.059999465942383 over that same 25.0 terrain. The course stands on the
/// ground and not on the avatar's chest, so every piece is placed from this and
/// not from the arrival centre itself.
const ARRIVAL_ABOVE_GROUND: f32 = 1.06;
/// The fixed input script: this many forward updates, then one with no control
/// flags. The same updates on both sides, so the two files differ in what the
/// region did with them and not in what the bot asked for.
const SCRIPT_STEPS: usize = 60;
/// How much forward travel the watcher has to see before the walk counts.
const FORWARD: f32 = 1.0;
/// The ramp's tilt in degrees about its own across axis. Negative raises the end
/// further down the walk, which is the end the landing sits behind.
const RAMP_PITCH: f32 = -15.0;
/// The scale tolerance a wait allows, in metres. Smaller than half the gap this
/// course keeps between two pieces' boxes, so one piece's predicate cannot be
/// satisfied by another; the tests hold that in place.
const SCALE_TOL: f32 = 0.05;
/// The horizontal tolerance a wait allows on the centre it reads back, in metres.
///
/// Both regions echo the ray end's X and Y verbatim - the raise is on Z alone -
/// and the pieces stand at least two metres apart down the walk line, so this is
/// room for the packet's own rounding and no more.
const XY_TOL: f32 = 0.5;
/// The vertical tolerance a wait allows on the centre it reads back, in metres.
///
/// Smaller than [`REZ_RAISE`], the rise the region adds to the endpoint, so a
/// packet that forgot to subtract it comes back a quarter of a metre high and
/// reddens the wait instead of being absorbed by the tolerance. The review's
/// error was 0.25 m and anything at or above it would have passed.
const Z_TOL: f32 = 0.05;

/// That the tolerance stays under the rise is a fact about two constants and not
/// about any one run, so the compiler holds it here rather than a test holding it
/// on one arrival: raising [`Z_TOL`] to or past [`REZ_RAISE`] fails the build
/// instead of quietly handing the wait back the tolerance that would have let the
/// review's 0.25 m error through.
const _: () = {
    assert!(Z_TOL < REZ_RAISE);
};

/// One piece of the course: what it is called, how far down the walk line it
/// stands, how high its centre sits above the terrain, the box that makes it,
/// and its tilt in degrees.
///
/// `ObjectAdd` carries a scale and a rotation and nothing else about a shape, so
/// those two fields are the whole claim a piece can make. Four pieces that differ
/// only in position and name - which is what this row used to send, one 0.5 m
/// cube at four places - are indistinguishable on the wire: one wait is satisfied
/// by any of them, and a run can report four confirmed pieces while the region
/// holds four copies of the same box.
struct Piece {
    name: &'static str,
    /// Metres down the walk line from the arrival.
    along: f32,
    /// Metres the centre of the box sits above the terrain surface.
    above: f32,
    /// The box in metres, in the piece's own frame: X along the walk, Y across
    /// it, Z up. A step is wide and low, a ramp is thin and long, a wall is narrow
    /// and tall, and a landing is wide, low and raised.
    size: Vec3,
    /// Tilt in degrees about the piece's own across axis; see [`RAMP_PITCH`].
    pitch: f32,
}

impl Piece {
    /// The world rotation this piece is rezzed with: a yaw that turns the box's
    /// own X axis onto the walk direction, then the tilt about the box's own
    /// across axis. The yaw comes first because a prim's scale is measured in its
    /// own frame, so without it "wide across the walk" would name a different
    /// world axis for every arrival facing.
    fn rotation(&self, facing: Quat) -> Quat {
        let forward = world::horizontal_forward(facing);
        let yaw = Quat::from_axis_angle(Vec3::Z, forward.y.atan2(forward.x));
        yaw * Quat::from_axis_angle(Vec3::Y, self.pitch.to_radians())
    }
}

/// The four pieces, in the order the bot rezzes them and the order it deletes
/// them. All four stand on the walk line rather than beside it, so the fixed
/// input script is routed along the line the pieces occupy. Contact is not part
/// of what the run claims: the watcher passes at [`FORWARD`] metre of travel and
/// the nearest piece's near face is 2.5 m down that line, so a passing run may
/// never meet the geometry.
const COURSE: [Piece; 4] = [
    Piece {
        name: "step",
        along: 3.0,
        above: 0.2,
        size: Vec3::new(1.0, 2.0, 0.4),
        pitch: 0.0,
    },
    Piece {
        name: "ramp",
        along: 5.0,
        above: 0.66,
        size: Vec3::new(2.0, 2.0, 0.2),
        pitch: RAMP_PITCH,
    },
    Piece {
        name: "wall",
        along: 7.5,
        above: 1.0,
        size: Vec3::new(0.3, 3.0, 2.0),
        pitch: 0.0,
    },
    Piece {
        name: "landing",
        along: 10.0,
        above: 1.2,
        size: Vec3::new(3.0, 3.0, 0.4),
        pitch: 0.0,
    },
];

pub async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut walker, mut watcher) =
        super::enter_observed_pair(http, harness, &harness.owner, &harness.chat).await?;
    // Armed before anything moves, so the arrival blocks are in the file too:
    // the first samples are the full update the region sends on arrival and the
    // rest are terse, and the difference between them is part of the evidence.
    watcher.sample_poses();

    let mut rezzed: Vec<(&'static str, SeenObject)> = Vec::new();
    let placement = match wait_arrival(&mut walker, &mut watcher).await {
        Ok((origin, facing)) => {
            let (placed, rezzed_result) =
                rez_course(&mut walker.session, &mut watcher.session, origin, facing).await;
            rezzed = placed;
            let placement = match rezzed_result {
                Ok(()) if rezzed.len() == COURSE.len() => Ok(()),
                Ok(()) => Err(format!(
                    "only {} of the {} course pieces were seen on both circuits",
                    rezzed.len(),
                    COURSE.len()
                )),
                Err(error) => Err(error),
            };
            (placement, facing)
        }
        Err(error) => (Err(error), Quat::IDENTITY),
    };
    let check = match placement {
        (Ok(()), facing) => walk_course(&mut walker, &mut watcher, facing).await,
        (Err(error), _) => Err(error),
    };

    // The file and the cleanup happen whatever the verdict said. `build_scenario`
    // deletes only after its last assertion, so a failure part-way leaves the
    // course standing; `finish_observed_walk` below logs both circuits out
    // whatever it is handed, and that is the discipline this follows.
    let (samples, dropped) = watcher.seen.take_pose_samples().unwrap_or_default();
    let count = rezzed.len();
    let written = write_samples(harness, &samples, dropped);
    let (confirmed, cleared) =
        clear_course(&mut walker.session, &mut watcher.session, &mut rezzed).await;
    // Said whatever the walk decided, and carried into the failure below as
    // well: "the prims are gone" has to be witnessed by a run that failed, not
    // only by one that passed.
    let cleanup = format!("{confirmed} of {count} deletes confirmed on both circuits");
    let mut problems: Vec<String> = Vec::new();
    problems.extend(check.err());
    problems.extend(written.err());
    problems.extend(cleared.err());
    let verdict = verdict(problems, &cleanup);

    let (_seen, leaving_kills) = super::finish_observed_walk(
        harness,
        watcher,
        &harness.chat,
        walker,
        &harness.owner,
        verdict,
        false,
    )
    .await?;
    Ok(format!(
        "physics-course: pass ({cleanup}, {} pose samples, \
         {dropped} dropped, {leaving_kills} leaving kills)\nlive: run passed",
        samples.len()
    ))
}

/// The run's verdict, built from every part and not from the first failure
/// alone. A run that failed part-way still has to say whether its prims are
/// gone, and the cleanup sentence is the only place that is witnessed, so it
/// is appended to the failure rather than dropped by it.
fn verdict(problems: Vec<String>, cleanup: &str) -> Result<(), String> {
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!("{} (after {cleanup})", problems.join("; ")))
}

/// Both circuits have to know the walker before the course is placed: the
/// pieces are laid out from the arrival the region gave it, and the watcher's
/// full update is what makes its later terse samples match a local id.
async fn wait_arrival(
    walker: &mut ObserverSession,
    watcher: &mut ObserverSession,
) -> Result<(Vec3, Quat), String> {
    let deadline = Instant::now() + WAIT;
    loop {
        walker.step().await?;
        watcher.step().await?;
        if let (Some((position, look)), Some(_)) = (walker.seen.arrival, watcher.seen.position) {
            return Ok((position, world::facing_look(look)));
        }
        if Instant::now() >= deadline {
            return Err("no walker arrival, or no full avatar update for it".into());
        }
    }
}

/// Where one piece stands, in world coordinates: `along` metres down the walk
/// line from the arrival and `above` metres over the terrain under it.
///
/// The course stands *on* the walk line and not beside it. A row two metres to
/// the walker's right is a row the fixed input script never touches, and one
/// metre of unobstructed forward movement then satisfies the walk without the
/// course being in it at all.
fn place_at(origin: Vec3, facing: Quat, piece: &Piece) -> Vec3 {
    let forward = world::horizontal_forward(facing);
    let ground = origin.z - ARRIVAL_ABOVE_GROUND;
    Vec3::new(
        origin.x + forward.x * piece.along,
        origin.y + forward.y * piece.along,
        ground + piece.above,
    )
}

/// The ray endpoint the packet carries for a piece whose centre has to come back
/// at `place`: the centre minus the rise the region adds to whatever the packet
/// named.
///
/// The X and Y are the centre's own, because the raise is on Z alone. The rise is
/// the whole of the placement and not one branch of it: the packet names one point
/// for the ray start and the ray end, so `dir` is zero and neither the filtered
/// physics ray nor the target trace runs (`Scene.cs` 2535-2538), and the water
/// test cannot fire on a ray that never crosses the surface. Ferroan takes the
/// same two numbers (`crates/ferroan-scene/src/rez.rs` 214, 247-249).
fn ray_endpoint(place: Vec3) -> Vec3 {
    Vec3::new(place.x, place.y, place.z - REZ_RAISE)
}

/// The two numbers [`rez_course`] holds one piece to: the ray endpoint the
/// `ObjectAdd` carries, and the centre the wait reads back and compares against.
///
/// One function and not three calls at the site, because the fault worth guarding
/// is in the *pair* and not in either half. Sending the centre and expecting the
/// centre plus the rise - what the review measured - keeps each half defensible on
/// its own and stands every piece a quarter of a metre high, so a test that
/// recomposes [`place_at`], [`ray_endpoint`] and the rule inverted again witnesses
/// two helpers cancelling and not the packet. The tests drive this instead, and
/// the pair is what they read every geometry claim from.
fn placement(origin: Vec3, facing: Quat, piece: &Piece) -> (Vec3, [f32; 3]) {
    let place = place_at(origin, facing, piece);
    let endpoint = ray_endpoint(place);
    let expected = [place.x, place.y, place.z];
    (endpoint, expected)
}

/// Rez the four pieces and wait for each one on both circuits.
///
/// Returns the pieces confirmed, in course order, and the first failure. A
/// caller handed two of four still has two ids to delete, which is the point of
/// returning them separately rather than propagating. A piece whose wait timed
/// out, or whose circuit errored on the drive, is appended too when exactly one
/// prim matched, so the failure the caller gets is still a failure and the list
/// it is handed is still one it can delete.
async fn rez_course(
    walker: &mut Session,
    watcher: &mut Session,
    origin: Vec3,
    facing: Quat,
) -> (Vec<(&'static str, SeenObject)>, Result<(), String>) {
    // The standard region store is not empty, so a piece is the prim that
    // appears after `ObjectAdd` and not merely a prim at the right place.
    let known = match super::edit_transform::collect_known(walker, watcher).await {
        Ok(known) => known,
        Err(error) => return (Vec::new(), Err(error)),
    };
    let agent = walker.agent();
    let mut rezzed = Vec::with_capacity(COURSE.len());
    for piece in &COURSE {
        // The centre this piece claims, and the endpoint the packet carries to
        // get it: the region adds `REZ_RAISE` to whatever the packet named, so
        // the endpoint is the centre minus the rise and the wait reads the
        // centre back. Both circuits are held to it, because `wait_object` puts
        // this predicate on every object each of them saw.
        let (endpoint, expected) = placement(origin, facing, piece);
        // The orientation this piece has to come back with. Only the three
        // floats are on the wire: the object-data block carries X, Y and Z and
        // the decoder rebuilds W, so W is not compared and cannot drift.
        let turned = piece.rotation(facing);
        let [turn_x, turn_y, turn_z, _] = turned.to_array();
        let prim = world::prim_at(agent, endpoint, piece.size, turned);
        if let Err(error) = walker.send(&prim, true).await {
            return (rezzed, Err(format!("rezzing {}: {error}", piece.name)));
        }
        let seen = match super::wait_object(walker, watcher, |object| {
            object.pcode == world::PCODE_PRIM
                && !known.contains(&object.full_id)
                && (object.position[0] - expected[0]).abs() <= XY_TOL
                && (object.position[1] - expected[1]).abs() <= XY_TOL
                && (object.position[2] - expected[2]).abs() <= Z_TOL
                && near_vec(object.scale, piece.size.to_array(), SCALE_TOL)
                && near_vec(
                    [object.rotation[0], object.rotation[1], object.rotation[2]],
                    [turn_x, turn_y, turn_z],
                    1.0e-4,
                )
        })
        .await
        {
            Ok(seen) => seen,
            Err(failure) => {
                if let Some(partial) = failure.partial {
                    rezzed.push((piece.name, partial));
                }
                return (
                    rezzed,
                    Err(format!(
                        "{} at {expected:?}: {}",
                        piece.name, failure.message
                    )),
                );
            }
        };
        rezzed.push((piece.name, seen));
    }
    (rezzed, Ok(()))
}

/// The fixed input script: [`SCRIPT_STEPS`] forward updates at the arrival's
/// own facing, then one with no control flags, and then the watcher has to see
/// the walker move. What the region does with the script is the evidence; the
/// claim this row makes is that the watcher saw [`FORWARD`] metre of travel, and
/// nothing about contact. The course stands on this line rather than beside it,
/// so the script is routed along the line the pieces occupy and the samples carry
/// however far the avatar got, but the nearest piece's near face is 2.5 m down
/// that line and the threshold is [`FORWARD`] metre, so a passing run may never
/// meet the geometry. Whether it meets it, and what each engine does when it does,
/// is recorded in the samples and judged by Q834.
async fn walk_course(
    walker: &mut ObserverSession,
    watcher: &mut ObserverSession,
    facing: Quat,
) -> Result<(), String> {
    let forward = world::horizontal_forward(facing);
    let start = watcher
        .seen
        .position
        .ok_or("the watcher saw no walker to sample")?;
    // A terse position from before the script would satisfy `advanced` on its
    // own, so the watcher starts the script knowing nothing about it.
    watcher.seen.peer_terse = None;
    let mut latest = walker.seen.own_position.unwrap_or(start);
    for index in 0..SCRIPT_STEPS {
        let update = world::agent_update(
            walker.session.agent(),
            latest,
            facing,
            world::CONTROL_AT_POS,
        );
        walker
            .session
            .send(&update, false)
            .await
            .map_err(|error| format!("step {index}: {error}"))?;
        walker.step().await?;
        watcher.step().await?;
        latest = walker.seen.own_position.unwrap_or(latest);
    }
    let stop = world::agent_update(walker.session.agent(), latest, facing, 0);
    walker
        .session
        .send(&stop, false)
        .await
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        watcher.step().await?;
        if watcher
            .seen
            .peer_terse
            .is_some_and(|seen| advanced(seen, start, forward))
        {
            return Ok(());
        }
    }
    Err(format!(
        "the walker did not travel {FORWARD} m forward: {start:?} to {:?}",
        watcher.seen.peer_terse
    ))
}

fn advanced(position: Vec3, start: Vec3, forward: Vec3) -> bool {
    Vec3::new(position.x - start.x, position.y - start.y, 0.0).dot(forward) >= FORWARD
}

/// Delete every piece the caller confirmed on both circuits and wait for its
/// kill on both circuits.
///
/// Returns how many deletes both circuits confirmed, and every failure found.
/// Every piece is attempted even after one fails, and every failure is reported,
/// because a run that leaves three of four standing is worse than one that
/// reports three problems. Drains `rezzed` as it goes, so the caller's own
/// count of what it created is taken before this runs.
async fn clear_course(
    walker: &mut Session,
    watcher: &mut Session,
    rezzed: &mut Vec<(&'static str, SeenObject)>,
) -> (usize, Result<(), String>) {
    let agent = walker.agent();
    let mut confirmed = 0;
    let mut failures = Vec::new();
    while let Some((name, prim)) = rezzed.first().copied() {
        let outcome = async {
            let delete = world::delete_object(agent, prim.local_id);
            walker
                .send(&delete, true)
                .await
                .map_err(|error| error.to_string())?;
            super::wait_kill(walker, watcher, prim.local_id).await
        }
        .await;
        match outcome {
            Ok(_) => confirmed += 1,
            Err(error) => failures.push(format!("{name}: {error}")),
        }
        rezzed.remove(0);
    }
    if failures.is_empty() {
        (confirmed, Ok(()))
    } else {
        (confirmed, Err(failures.join("; ")))
    }
}

/// One file per side, beside the region's own log. [`Harness::home_ferroan`] is
/// the only branch on which region ran, and it names the file so the two
/// evidence files tell each other apart once they are collected.
fn write_samples(harness: &Harness, samples: &[PoseSample], dropped: u64) -> Result<(), String> {
    let side = if harness.home_ferroan {
        "ferroan"
    } else {
        "csharp"
    };
    let path = harness
        .region_log
        .with_extension(format!("pose-samples.{side}.txt"));
    let text = samples_text(side, harness.region_id, samples, dropped);
    std::fs::write(&path, text)
        .map_err(|error| format!("could not write {}: {error}", path.display()))
}

/// The file's whole text. Split out from [`write_samples`] so a test can read
/// the bytes back without a region, a harness or a run directory.
fn samples_text(side: &str, region: Uuid, samples: &[PoseSample], dropped: u64) -> String {
    let mut text = format!(
        "# Q830 physics-course pose samples\n\
         # side: {side}\n\
         # region: {region}\n\
         # samples: {}\n\
         # dropped: {dropped} against a bound of {POSE_SAMPLE_LIMIT}\n\
         # columns: at_ms x y z plane - the plane is the 16 bytes the avatar \
         block carried, in hex, unnormalised\n",
        samples.len()
    );
    for sample in samples {
        let plane: String = sample
            .plane
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        text.push_str(&format!(
            "{} {:.4} {:.4} {:.4} {plane}\n",
            sample.at_ms, sample.position.x, sample.position.y, sample.position.z
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The floor this course keeps between two pieces' boxes, measured on the
    /// axis where they differ most: a wait matches on every axis at once, so two
    /// pieces are confusable only when all of their axes are close.
    const MIN_SCALE_GAP: f32 = 0.5;

    /// The terrain the committed arrival fixture stands on, in metres.
    const TERRAIN: f32 = 25.0;

    /// Where a region puts the centre of a prim whose packet named `endpoint`:
    /// `RayEnd` with the placement scale's Z over two added to it.
    ///
    /// Pin10 `Scene.AddNewPrim` (2691-2706) hands `GetNewRezLocation` a hard-coded
    /// `0.5f, 0.5f, 0.5f` scale and that function ends at `pos = RayEnd; pos.Z +=
    /// scale.Z / 2f` (2667-2675). This is the rule [`placement`] is held to, written
    /// out here so a test can check the pair the packet and the wait are held to
    /// against the pin's own arithmetic and not against itself.
    fn placed_centre(endpoint: Vec3) -> Vec3 {
        Vec3::new(endpoint.x, endpoint.y, endpoint.z + REZ_RAISE)
    }

    /// Where a piece's centre comes back: the centre [`placement`] says the wait
    /// reads back, which is the pair [`rez_course`] sends and compares and not this
    /// module's own inversion of it. Every geometry claim in these tests is read
    /// from this and not from the endpoint, so a pair that stops subtracting the
    /// rise reddens them instead of being witnessed as the geometry it aims at.
    fn landed(piece: &Piece, origin: Vec3, facing: Quat) -> Vec3 {
        let (_, expected) = placement(origin, facing, piece);
        Vec3::from(expected)
    }

    /// Walking north, the pieces stand on the line and rise away from the
    /// arrival. The lateral offset is the whole claim here: a row two metres to
    /// the walker's right is a row the fixed input script never touches, and one
    /// metre of unobstructed forward movement then satisfies the walk without the
    /// course being in it at all.
    #[test]
    fn the_course_stands_on_the_walk_line_and_rises_away_from_it() {
        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let origin = Vec3::new(128.0, 128.0, 26.06);
        let forward = Vec3::Y;
        let left = Vec3::Z.cross(forward);
        let ground = origin.z - ARRIVAL_ABOVE_GROUND;
        assert!(
            (ground - TERRAIN).abs() <= 1.0e-4,
            "this test's arrival is the fixture's 26.06 over a 25.0 terrain, and its \
             ground is {ground}"
        );
        for piece in &COURSE {
            let centre = landed(piece, origin, facing);
            let down = centre - origin;
            assert!(
                (down.dot(forward) - piece.along).abs() <= 1.0e-4,
                "{} is not {along} m down the walk line: {centre:?}",
                piece.name,
                along = piece.along
            );
            assert!(
                down.dot(left).abs() <= 1.0e-4,
                "{} stands {offset} m off the walk line: {centre:?}",
                piece.name,
                offset = down.dot(left)
            );
            assert!(
                (centre.z - ground - piece.above).abs() <= 1.0e-4,
                "{} is not {above} m over the terrain where it lands: {centre:?}",
                piece.name,
                above = piece.above
            );
        }
        // Four pieces, four distinct places, so no two waits match each other.
        let places: Vec<[f32; 3]> = COURSE
            .iter()
            .map(|piece| landed(piece, origin, facing).to_array())
            .collect();
        for (index, place) in places.iter().enumerate() {
            for other in places.iter().skip(index + 1) {
                assert!(
                    Vec3::from_array(*place).distance(Vec3::from_array(*other)) > 1.0,
                    "two course pieces stand within a metre of each other: {place:?} and {other:?}"
                );
            }
        }
        assert_eq!(COURSE.len(), 4, "a step, a ramp, a wall and a landing");
        let names: Vec<&str> = COURSE.iter().map(|piece| piece.name).collect();
        assert_eq!(names, ["step", "ramp", "wall", "landing"]);
    }

    /// The packet subtracts the rise and the piece lands where the course aims
    /// it, on the pair [`rez_course`] sends and compares.
    ///
    /// This is the review's own measurement. On the recorded 25.00 m terrain the
    /// first step came back with a bottom of 25.25 m and a top of 25.65 m, because
    /// the course sent its intended centre as the ray endpoint and Pin10 adds
    /// `scale.Z / 2` of a hard-coded 0.5 m scale to that endpoint; the intended
    /// top is 25.40 m and the step stands on the terrain.
    ///
    /// Every claim here is read from what [`placement`] returns and not from the
    /// helpers it is built of, because the fault is in the pair and not in either
    /// half. A pair that sends the centre and expects the centre plus the rise -
    /// the review's own - keeps the endpoint exactly one rise below the
    /// expectation, so it satisfies the first assertion and misses the second by
    /// the whole rise; a test that inverted [`ray_endpoint`] a second time would
    /// cancel the two helpers and stay green through it. The vertical tolerance the
    /// wait uses is smaller than the error it would have to absorb; that much is
    /// held by the compiler at the two constants and not here, so this test measures
    /// the geometry and does not restate the constant.
    #[test]
    fn the_packet_aims_below_the_landing_and_the_step_stands_on_the_terrain() {
        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let origin = Vec3::new(128.0, 128.0, 26.06);
        let ground = origin.z - ARRIVAL_ABOVE_GROUND;
        assert!(
            (ground - TERRAIN).abs() <= 1.0e-4,
            "this test's arrival is over a {TERRAIN} m terrain and its ground is {ground}"
        );
        for piece in &COURSE {
            let place = place_at(origin, facing, piece);
            let (endpoint, expected) = placement(origin, facing, piece);
            let centre = Vec3::from(expected);
            // The packet aims one rise below the centre the piece has to come back
            // at, and not at that centre.
            assert!(
                (expected[2] - endpoint.z - REZ_RAISE).abs() <= 1.0e-6,
                "{}'s endpoint is not its centre minus the {REZ_RAISE} m rise: \
                 {expected:?} against {endpoint:?}",
                piece.name
            );
            // The wait reads the centre back against the centre the course names,
            // and not against the endpoint the packet carried. This is the
            // assertion the review's fault fails.
            assert!(
                (expected[2] - place.z).abs() <= 1.0e-6,
                "{}'s wait expects {expected:?} and not the centre the course names \
                 at z {}",
                piece.name,
                place.z
            );
            // The pair and the pin's own arithmetic agree on where the piece
            // lands, read off the endpoint the packet carries.
            let by_rule = placed_centre(endpoint);
            assert!(
                (by_rule.z - centre.z).abs() <= 1.0e-6,
                "{}'s wait expects {centre:?}, where the pin's placement rule puts \
                 the centre at {by_rule:?} for that endpoint",
                piece.name
            );
            // Nothing stands under the terrain, whatever the rise did.
            let bottom = lowest(piece, centre, facing);
            assert!(
                bottom >= ground - Z_TOL,
                "{} lands with a bottom of {bottom} m, under the terrain at {ground}",
                piece.name
            );
        }
        // The review's numbers for the first piece, on the step's own axis.
        let step = &COURSE[0];
        let centre = landed(step, origin, facing);
        let bottom = lowest(step, centre, facing);
        let top = highest(step, centre, facing);
        assert!(
            (bottom - TERRAIN).abs() <= Z_TOL,
            "the step's bottom is {bottom} m, not the {TERRAIN} m terrain it stands on"
        );
        assert!(
            (top - (TERRAIN + 0.4)).abs() <= Z_TOL,
            "the step's top is {top} m, not the intended {} m",
            TERRAIN + 0.4
        );
    }

    /// No two pieces can stand in for each other on the wire. `ObjectAdd` carries
    /// a scale and a rotation and nothing else about a shape, so the box and the
    /// tilt are the only two things a piece can be told by, and a wait tolerance
    /// of half the smallest gap would let one piece's predicate match another.
    #[test]
    fn no_two_pieces_have_boxes_a_wait_could_confuse() {
        for (index, piece) in COURSE.iter().enumerate() {
            for other in COURSE.iter().skip(index + 1) {
                let gap = (piece.size - other.size)
                    .abs()
                    .to_array()
                    .into_iter()
                    .fold(0.0, f32::max);
                assert!(
                    gap >= MIN_SCALE_GAP,
                    "{} and {} differ by only {gap} m, under the {MIN_SCALE_GAP} m this \
                     course keeps between two pieces",
                    piece.name,
                    other.name
                );
                assert!(
                    SCALE_TOL * 2.0 < gap,
                    "the {SCALE_TOL} m scale tolerance lets {} and {} stand in for each other",
                    piece.name,
                    other.name
                );
            }
        }
        let tilted: Vec<&str> = COURSE
            .iter()
            .filter(|piece| piece.pitch != 0.0)
            .map(|piece| piece.name)
            .collect();
        assert_eq!(
            tilted,
            ["ramp"],
            "the ramp is the only inclined piece, and it has to be: the other \
             three are the step, the wall and the landing"
        );
    }

    /// Every piece is turned onto the walk by a yaw alone, so "wide across the
    /// walk" names the same world axis for whatever facing a region reports, and
    /// the ramp's tilt raises the end further down the walk rather than lowering
    /// it. The orientation is half of what a piece claims, and the region sends
    /// it back verbatim, so this is the claim both circuits have to agree on.
    #[test]
    fn every_piece_is_turned_onto_the_walk_and_the_ramp_tilts_uphill() {
        let facings = [
            Quat::IDENTITY,
            Quat::from_rotation_arc(Vec3::X, Vec3::Y),
            Quat::from_rotation_arc(Vec3::X, Vec3::new(-1.0, 0.3, 0.0).normalize()),
        ];
        for facing in facings {
            let forward = world::horizontal_forward(facing);
            let left = Vec3::Z.cross(forward);
            for piece in &COURSE {
                let turned = piece.rotation(facing);
                assert!(
                    (turned.length() - 1.0).abs() <= 1.0e-5,
                    "{} is rezzed with a rotation of length {}",
                    piece.name,
                    turned.length()
                );
                let own_x = turned * Vec3::X;
                let own_y = turned * Vec3::Y;
                assert!(
                    (own_y - left).length() <= 1.0e-4,
                    "{}'s across axis is {own_y:?}, not the walk's left {left:?}: a roll \
                     would turn the wall's width into its height",
                    piece.name
                );
                let flat = Vec3::new(own_x.x, own_x.y, 0.0);
                assert!(
                    flat.cross(forward).length() <= 1.0e-4 && flat.dot(forward) > 0.0,
                    "{}'s along axis is not down the walk: {own_x:?} against {forward:?}",
                    piece.name
                );
                if piece.pitch == 0.0 {
                    assert!(
                        (own_x - forward).length() <= 1.0e-4,
                        "{} is not level along the walk: {own_x:?} against {forward:?}",
                        piece.name
                    );
                } else {
                    assert!(
                        own_x.z > 0.0,
                        "{} tilts down the walk instead of up it: {own_x:?}",
                        piece.name
                    );
                    assert!(
                        (piece.pitch - RAMP_PITCH).abs() <= 1.0e-6,
                        "{} is the ramp and its tilt is {} degrees",
                        piece.name,
                        piece.pitch
                    );
                }
            }
        }
    }

    /// The ramp is a ramp and the wall is a wall. Four flat slabs at four heights
    /// would satisfy every wait above and still not be the course `TASKS.md:403`
    /// asks for, so the geometry is checked from the same numbers the packet is
    /// built from rather than from the constants - and from the centre the piece
    /// lands at, not from the endpoint it was sent as.
    #[test]
    fn the_ramp_climbs_and_the_wall_stands_across_the_walk() {
        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let origin = Vec3::new(128.0, 128.0, 26.06);
        let forward = Vec3::Y;
        let left = Vec3::Z.cross(forward);
        let place = |piece: &Piece| landed(piece, origin, facing);
        let step_top = highest(&COURSE[0], place(&COURSE[0]), facing);
        let ramp_low = lowest(&COURSE[1], place(&COURSE[1]), facing);
        let ramp_high = highest(&COURSE[1], place(&COURSE[1]), facing);
        let landing_top = highest(&COURSE[3], place(&COURSE[3]), facing);
        assert!(
            ramp_low <= step_top + 1.0e-3,
            "the ramp's low end at {ramp_low} does not meet the step's top at {step_top}"
        );
        assert!(
            ramp_high > step_top,
            "the ramp does not climb: its high end is {ramp_high} against the step's \
             {step_top}"
        );
        assert!(
            ramp_high < landing_top,
            "the ramp's high end at {ramp_high} is above the landing's top at {landing_top}"
        );
        let wall = &COURSE[2];
        let wall_corners = corners(wall, place(wall), facing);
        let thick = spread(&wall_corners, forward);
        let wide = spread(&wall_corners, left);
        let tall = spread(&wall_corners, Vec3::Z);
        assert!(
            thick <= 0.35,
            "the wall is {thick} m thick along the walk, which is not a wall across it"
        );
        assert!(
            wide >= 2.9,
            "the wall is only {wide} m across the walk, so the avatar walks beside it"
        );
        assert!(
            tall >= 1.9,
            "the wall is only {tall} m tall, so the avatar steps over it"
        );
        for piece in &COURSE {
            let extent = spread(&corners(piece, place(piece), facing), Vec3::Z);
            assert!(
                extent <= tall + 1.0e-4,
                "{} is taller than the wall: {extent} against {tall}",
                piece.name
            );
        }
    }

    /// The eight world-space corners of a piece's box, from the same scale and
    /// rotation the packet carries.
    fn corners(piece: &Piece, centre: Vec3, facing: Quat) -> [Vec3; 8] {
        let turned = piece.rotation(facing);
        let half = piece.size * 0.5;
        let mut out = [Vec3::ZERO; 8];
        for (index, corner) in out.iter_mut().enumerate() {
            let local = Vec3::new(
                if index & 1 == 0 { -half.x } else { half.x },
                if index & 2 == 0 { -half.y } else { half.y },
                if index & 4 == 0 { -half.z } else { half.z },
            );
            *corner = centre + turned * local;
        }
        out
    }

    fn highest(piece: &Piece, centre: Vec3, facing: Quat) -> f32 {
        corners(piece, centre, facing)
            .iter()
            .map(|corner| corner.z)
            .fold(f32::MIN, f32::max)
    }

    fn lowest(piece: &Piece, centre: Vec3, facing: Quat) -> f32 {
        corners(piece, centre, facing)
            .iter()
            .map(|corner| corner.z)
            .fold(f32::MAX, f32::min)
    }

    /// How far a set of corners reaches along `axis`: the most and the least of
    /// their projections, so it is a thickness for a thin piece and a height for
    /// a tall one.
    fn spread(corners: &[Vec3; 8], axis: Vec3) -> f32 {
        let low = corners
            .iter()
            .map(|corner| corner.dot(axis))
            .fold(f32::MAX, f32::min);
        let high = corners
            .iter()
            .map(|corner| corner.dot(axis))
            .fold(f32::MIN, f32::max);
        high - low
    }

    /// The file carries the bytes it was given. A plane rounded, reordered or
    /// normalised on the way out would still look like plausible evidence and
    /// would answer the comparator's question wrongly, so the test reads the
    /// text back rather than trusting the format string.
    #[test]
    fn the_sample_file_carries_the_plane_bytes_exactly() {
        let plane = [
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
            0x80, 0x3f,
        ];
        let region = Uuid::from_u128(1);
        let text = samples_text(
            "ferroan",
            region,
            &[PoseSample {
                at_ms: 1234,
                position: Vec3::new(1.5, -2.25, 26.0625),
                plane,
            }],
            0,
        );
        let region_line = format!("# region: {region}");
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("# Q830 physics-course pose samples"));
        assert_eq!(lines.next(), Some("# side: ferroan"));
        assert_eq!(lines.next(), Some(region_line.as_str()));
        assert_eq!(lines.next(), Some("# samples: 1"));
        assert_eq!(lines.next(), Some("# dropped: 0 against a bound of 4096"));
        let columns_header = lines.next().expect("the column header");
        assert!(
            columns_header.starts_with("# columns: at_ms x y z plane"),
            "the file says what its columns are: {columns_header}"
        );
        let row = lines.next().expect("one sample, one row");
        assert!(lines.next().is_none(), "the file ends after the last row");
        let columns: Vec<&str> = row.split(' ').collect();
        assert_eq!(columns.len(), 5, "row: {row}");
        assert_eq!(columns[0], "1234");
        assert_eq!(columns[1], "1.5000");
        assert_eq!(columns[2], "-2.2500");
        assert_eq!(columns[3], "26.0625");
        assert_eq!(columns[4], "000102030405060708090a0b0c0d803f");
    }

    /// A sample the bound refused is counted in the trailer and nowhere else,
    /// and an empty run still writes a file that says so.
    #[test]
    fn the_sample_file_reports_what_it_dropped() {
        let text = samples_text("csharp", Uuid::nil(), &[], 7);
        assert!(
            text.contains("# samples: 0\n"),
            "an empty file still says it is empty:\n{text}"
        );
        assert!(
            text.contains("# dropped: 7 against a bound of 4096\n"),
            "the refused samples are reported, not hidden:\n{text}"
        );
        assert_eq!(text.lines().count(), 6, "the header and no rows:\n{text}");
    }

    /// A failure in the middle still reports the cleanup. This is the sentence
    /// the "prims are gone after a forced failure" evidence is read from, so a
    /// verdict that dropped it on the way out would leave that evidence
    /// unwitnessed while every passing run still looked right.
    #[test]
    fn a_failure_still_reports_that_the_course_is_gone() {
        let cleanup = "4 of 4 deletes confirmed on both circuits";
        assert_eq!(verdict(Vec::new(), cleanup), Ok(()));
        let one = verdict(
            vec!["the walker did not travel 1 m forward".to_string()],
            cleanup,
        )
        .expect_err("one problem is a failure");
        assert!(
            one.contains(cleanup),
            "the failure carries the cleanup: {one}"
        );
        assert!(one.contains("did not travel"), "{one}");
        let both = verdict(
            vec![
                "step at [1, 2, 3]: timed out".to_string(),
                "wall at [4, 5, 6]: timed out".to_string(),
            ],
            cleanup,
        )
        .expect_err("two problems are a failure");
        assert!(
            both.contains("step at") && both.contains("wall at"),
            "{both}"
        );
        assert!(
            both.contains(cleanup),
            "both failures still carry it: {both}"
        );
        assert!(
            both.contains("; "),
            "every failure is reported and not only the first: {both}"
        );
    }
}
