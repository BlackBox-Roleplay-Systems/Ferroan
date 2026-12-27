// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The course and the proof of who owns the pose (Q830).
//!
//! Two circuits. The walker rezzes a step, a ramp, a wall and a raised landing
//! by normal viewer messages, walks past them on a fixed input script and
//! deletes them again; the watcher samples the walker's pose the whole time and
//! the run writes those samples to one file. Every message is one a viewer
//! sends, so the same code runs against a Ferroan home and against a C# one and
//! nothing here branches on which it is - the only branch is the file's name.
//!
//! The cleanup follows [`super::finish_observed_walk`], not
//! [`super::build_scenario`]. That function propagates every step with `?` and
//! deletes only after the last assertion, so a failure part-way leaves the
//! course standing in the region. Here the samples are written and every prim
//! the run confirmed deleted *before* the walk's verdict reaches
//! `finish_observed_walk`, which logs both circuits out whatever that verdict
//! says.
//!
//! A piece whose confirm timed out is the one prim that can stand, and it is not
//! one this bot can reach: `ObjectAdd` carries no identity the sender chose, so
//! the region's own local id is the only handle on a prim, and `wait_object`
//! hands one over only once both circuits agree on it - which a timeout has, by
//! definition, not reached. Such a piece is named in the
//! run's failure, and the region the run started is stopped with its databases
//! deleted before the next run starts, so nothing stands past the run that
//! failed.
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
/// One prim. `box_at` sends a 0.5 m box and `AddNewPrim` raises the ray end by
/// half of that, so the position a region reports is `place + REZ_RAISE` in Z.
const SCALE: Vec3 = Vec3::splat(0.5);
const REZ_RAISE: f32 = 0.25;
/// The fixed input script: this many forward updates, then one with no control
/// flags. The same updates on both sides, so the two files differ in what the
/// region did with them and not in what the bot asked for.
const SCRIPT_STEPS: usize = 60;
/// How much forward travel the watcher has to see before the walk counts.
const FORWARD: f32 = 1.0;
/// Metres to the right of the walk line. Wide enough that the avatar's capsule
/// passes clear of every piece on either side, so nothing here asserts an
/// outcome the two regions could disagree about.
const ASIDE: f32 = 2.0;

/// One piece of the course, placed relative to the arrival the region gave the
/// walker: `along` metres down the walk line and `below` metres under the
/// arrival centre. The arrival centre sits above the ground by the stand
/// half-height and the feet offset, so a piece at `-1.5` is near the ground and
/// one at `0.0` is at the avatar's chest, and the four rise together.
struct Piece {
    name: &'static str,
    along: f32,
    below: f32,
}

/// The four pieces, in the order the bot rezzes them and the order it deletes
/// them. All four stand in one row beside the walk line.
const COURSE: [Piece; 4] = [
    Piece {
        name: "step",
        along: 3.0,
        below: 1.5,
    },
    Piece {
        name: "ramp",
        along: 4.5,
        below: 1.0,
    },
    Piece {
        name: "wall",
        along: 6.0,
        below: 0.5,
    },
    Piece {
        name: "landing",
        along: 7.5,
        below: 0.0,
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

/// Where one piece stands, in world coordinates.
fn place_at(origin: Vec3, facing: Quat, piece: &Piece) -> Vec3 {
    let forward = world::horizontal_forward(facing);
    // `Vec3::Z.cross(forward)` is the walk's left, which is how `agent_update`
    // packs `camera_left_axis`; the course stands to the right of it.
    let left = Vec3::Z.cross(forward);
    Vec3::new(
        origin.x + forward.x * piece.along - left.x * ASIDE,
        origin.y + forward.y * piece.along - left.y * ASIDE,
        origin.z - piece.below,
    )
}

/// Rez the four pieces and wait for each one on both circuits.
///
/// Returns the pieces confirmed, in course order, and the first failure. A
/// caller handed two of four still has two ids to delete, which is the point of
/// returning them separately rather than propagating.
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
        let place = place_at(origin, facing, piece);
        let expected = [place.x, place.y, place.z + REZ_RAISE];
        let prim = world::box_at(agent, place, SCALE);
        if let Err(error) = walker.send(&prim, true).await {
            return (rezzed, Err(format!("rezzing {}: {error}", piece.name)));
        }
        let seen = match super::wait_object(walker, watcher, |object| {
            object.pcode == world::PCODE_PRIM
                && !known.contains(&object.full_id)
                && near_vec(object.position, expected, 0.5)
                && near_vec(object.scale, SCALE.to_array(), 0.15)
        })
        .await
        {
            Ok(seen) => seen,
            Err(error) => {
                return (
                    rezzed,
                    Err(format!("{} at {expected:?}: {error}", piece.name)),
                );
            }
        };
        rezzed.push((piece.name, seen));
    }
    (rezzed, Ok(()))
}

/// The fixed input script: [`SCRIPT_STEPS`] forward updates at the arrival's
/// own facing, then one with no control flags, and then the watcher has to see
/// the walker move. What the region does with the script is the evidence; that
/// it moved at all is the only claim, and the walk line is clear of every piece
/// so both regions can make it.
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

    /// Walking north, the pieces stand east of the line and rise together. The
    /// sign of `left` is the whole claim here: a course placed on the walk line
    /// would block the avatar on one region and not the other, and this is the
    /// only place that could go wrong silently.
    #[test]
    fn the_course_stands_beside_the_walk_line_and_rises_away_from_it() {
        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let origin = Vec3::new(128.0, 128.0, 26.0);
        let forward = Vec3::Y;
        for piece in &COURSE {
            let place = place_at(origin, facing, piece);
            let down = place - origin;
            assert!(
                down.dot(forward) >= piece.along - 1.0e-4,
                "{} is not {along} m down the walk line: {place:?}",
                piece.name,
                along = piece.along
            );
            let left = Vec3::Z.cross(forward);
            assert!(
                down.dot(left) <= -ASIDE + 1.0e-4,
                "{} stands on the walk line rather than {ASIDE} m to its right: {place:?}",
                piece.name
            );
            assert!(
                (down.z + piece.below).abs() <= 1.0e-4,
                "{} is not {below} m under the arrival: {place:?}",
                piece.name,
                below = piece.below
            );
        }
        // Four pieces, four distinct places, so no two waits match each other.
        let places: Vec<[f32; 3]> = COURSE
            .iter()
            .map(|piece| place_at(origin, facing, piece).to_array())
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
