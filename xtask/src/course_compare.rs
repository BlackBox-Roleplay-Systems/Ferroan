// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The two-server motion comparator over Q830's course (Q834).
//!
//! `cargo xtask live run physics-course` writes one pose-samples file per side:
//! the watching circuit's record of every avatar block the region sent while the
//! walker ran the fixed input script past a low step, a ramp, a high step, a wall
//! and a landing, and while the wall's approach walked the walker into that wall.
//! The first review's fourth FIX took the wall out of the straight walk because
//! the refusal holds the walker at 7.5 m and the wall stands at 10.35 m; the
//! re-review's third FIX put it back with a same-region teleport approach of its
//! own, so a run after this row's code writes wall samples and the six saved legs
//! that predate it carry none. [`Face::Wall`] stays for both: Q153d's table names
//! its row, a fabricated sample still reaches it, and now a recorded one does too.
//! Q830 landed those two files as evidence and compared nothing, because the
//! only comparator that existed - [`super::twice`] - wildcards exactly the three
//! fields this row exists to judge: the packed position Z, the sixteen plane
//! bytes and `AgentMovementComplete`'s Z. This module is that comparison.
//!
//! It reads two recordings and judges three measures against the envelope table
//! in `docs/found/Q834.md`, which is Q153d's table brought over unchanged: **position with Z**, **the collision plane** and **the
//! moment of each contact**. Every finding names the side that is off, the sample
//! it is off at, the size of it, and the line of the table it was judged against.
//!
//! # Three verdicts, and which measure earns which
//!
//! The table does not put everything in one basket, and neither does this:
//!
//! - a **failure** is a judged measure outside its envelope. The exit code is 1
//!   when there is at least one.
//! - a **reported difference** is a difference the table declines to judge. The
//!   wall row's contact moment is one ("the solver's manifold choice and the order of
//!   simultaneous contacts are under the hard wait, so a difference there is a
//!   reported difference and not a failure"), and so is a position difference on
//!   a sample that is in contact, because the table's 1 mm per sample belongs to
//!   "the samples that are not in contact" and not to the ones that are.
//! - a **print** is a measure with no envelope at all. The contact moment while
//!   standing and on a ramp is one: Q830 recorded that gap and this dispatch
//!   answered that such a moment "is printed and never judged".
//!
//! The arrival pose is the one measure compared exactly, on all three axes, and a
//! difference in it is a failure. Q153d's table has no arrival row - it recorded
//! that as an open finding - and the dispatch answered it, so the line this cites
//! is the dispatch's and is named as such in every finding that carries it.
//!
//! # What a sample's case is
//!
//! The table names its rows by case - standing, walking, a step, a ramp, a wall,
//! a landing - and a recording carries no case label. The case is therefore read
//! off the plane the block itself carried, which is the only case information the
//! file holds: no plane computed, a flat support, a tilted walkable support, a
//! support the pin's `MaxSlopeAngle` refuses, or the pin's forced landing, whose
//! zero normal names no surface at all and so carries no slope.
//!
//! Q909's first FIX added one reading beside the plane, and it is the one that
//! closes the fault this module's own classifier had. The plane reports a tilt, and a
//! tilt outside both bands used to settle the case on its own - so a support on the
//! flat platform carrying a worse normal than its neighbour's left the class, and the
//! class is what makes the comparison skip a pair, and a failure went green. A case
//! is now read off the plane **and** off where the course's geometry puts the point:
//! the ground the course stands on is one face rezzed at `pitch: 0.0`, its elevation
//! is the one the recording's own arrival reports, and a support at that elevation and
//! a tilt outside both bands is flat ground with a difference on it and not an edge
//! (`GROUND_FACE_METRES`, [`Sample::resolve`]).
//!
//! The re-review's first FIX added the second reading, and it closes the fault the
//! first left on the course's own step. The ground's band is the platform's and
//! reaches 0.25 m up no face, so a wrong normal held at the low step's own top
//! elevation - 25.2500 m at 4 and 8 degrees in the review's reproduction, at the
//! recorded point and at the middle of the step - stayed an edge on both sides and
//! was judged by nothing. A candidate edge is now read against every flat face the
//! course rezzes above the ground as well: a point strictly inside one of those
//! faces' footprints, read in the walk frame the recording's own positions give, and
//! a support at that face's own elevation are flat ground with a difference on it and
//! not a contact with an edge of one (`FACE_TOLERANCE_METRES`, [`COURSE_FACES`],
//! [`Sample::resolve`]).
//!
//! Nothing else is inferred from the position. The position is what the walking and
//! feet rows measure, no verdict on it is read off the case a sample took, and the
//! geometry the case is read against - the ground's elevation, the faces' footprints
//! and the walk frame they are read in - is the course's own layout and the
//! recording's own positions, and not anything either server did.
//!
//! # What the recording cannot witness
//!
//! The course passes on one metre of travel and its nearest piece's near face is
//! 2.0 m down the walk line, so a run may still pass without meeting the geometry.
//! Q909 re-cut the course and moved that limit rather than removing it: the fixed
//! input now carries the avatar fifteen metres down the line, past every piece
//! including the landing's far face at 14.5 m, and a rezzed platform puts flat
//! ground under the whole of it, so it is geometry and not the script that decides
//! where a side stops. A side that halts short of the first piece still leaves a
//! recording that met nothing but flat ground, and that exercises the standing,
//! walking and arrival rows and none of the step, ramp or landing ones. This
//! module says which rows a recording exercised rather than letting an empty
//! section read as a passing one.

use std::io::Read;
use std::path::Path;
use std::process::ExitCode;

use super::avatars_capture::{Plane, recorded_plane};

/// The bound on the bytes one recording holds while this comparator reads it.
///
/// Hard, and reported under [`ferroan_diag::LIVE_COURSE_SAMPLES_BYTES`] before it
/// refuses. The largest course recording this row has seen is twenty-six samples
/// in 1915 bytes and the smallest seven in 697, so a megabyte is over five
/// hundred times the former, and it bounds the sample list with it: every row the
/// parser accepts costs at least the width of four decimal numbers plus a
/// 32-character plane column, so no file inside the bound can build a list of
/// consequence.
const SAMPLES_LIMIT: u64 = 1024 * 1024;

/// `docs/found/Q153d.md`, the collision-plane row: "the normal within 1 degree
/// on an isolated flat face, away from edges". This is the band two sides'
/// normals are compared inside, and not a classifier: the region's own ground
/// contacts carry normals a degree and a quarter off up, so a class that used
/// this number would call flat ground a ramp.
const PLANE_DEGREES: f32 = 1.0;
/// The pitch the course gives its ramp, `tools/bot/src/scenario/physics_course.rs`
/// 210 (`RAMP_PITCH = -15.0`). It is the only tilt any piece of the course
/// carries: both steps, the platform and the landing are all rezzed at
/// `pitch: 0.0`, which is what makes the ramp separable from them at all.
const RAMP_PITCH_DEGREES: f32 = 15.0;
/// The band, in degrees, inside which a walkable support's tilt *is* flat ground.
///
/// Q909's second course fault, and the reason this number exists: there was no
/// ground band, and a support was called the ramp or the ground by which side of
/// the midpoint of the two families the old course made it fell on. `docs/found/Q834.md`
/// 46 measured what flat ground carries under this harness - both legs' sample 1
/// lean 0.802 and 0.789 degrees off up and the angle between the two normals is
/// 1.134 - so three degrees is more than twice the widest spread measured over one
/// flat face, and it leaves eleven degrees of nothing before the ramp's own band
/// opens at [`RAMP_PITCH_DEGREES`] - [`RAMP_FACE_DEGREES`].
///
/// A support outside both bands is a face the course did not rez: a contact with
/// an edge of one, which the table's own row excludes with its "away from edges".
/// Such a sample is [`Face::Edge`], which every measure prints and none passes.
/// It is derived from the course and from nothing either server measured, the same
/// way [`RAMP_FACE_DEGREES`] is, so neither side can move it by performing better.
const GROUND_DEGREES: f32 = 3.0;
/// The band, in degrees, inside which a walkable support's tilt *is* the pitch
/// the course rezzes its ramp at. This is the table's own number applied to the
/// ramp's face and not to up - "the normal within 1 degree of the face the
/// geometry puts there" - and it is a different question from [`GROUND_DEGREES`],
/// which says what flat ground is.
///
/// The band *is* the class. Q834 had to look beside it and report the supports the
/// ramp class held at no pitch the course rezzes, because the old class was "nearer
/// the ramp than to up" and swallowed every tilt above 7.5 degrees; a support at
/// 8.590 degrees was called the ramp and judged against the ramp's row
/// (`docs/found/Q834.md` 55). With the band defining the class, no support can be
/// in it at a pitch the course did not rez, and that readout is gone.
const RAMP_FACE_DEGREES: f32 = 1.0;

/// That the two bands are disjoint is a fact about two constants and not about any
/// one run, so the compiler holds it here and not only in a test. `reported_face`
/// reads them in order and stops at the first that holds, so a band widened into the
/// other would not be ambiguous so much as silent: the support would take the first
/// class and never reach [`Face::Edge`], and the readout that names the edges would
/// print nothing at all over a recording that was made entirely of them.
const _: () = {
    assert!(
        GROUND_DEGREES < RAMP_PITCH_DEGREES - RAMP_FACE_DEGREES,
        "the ground band must stay clear of the ramp's band, or every edge becomes a ramp"
    );
};

/// The same table's standing row: "at most 1 mm of depth against an isolated flat
/// face". The plane row's "height term within 1 mm of the surface it rests on" is
/// the same millimetre, so one number carries both.
const DEPTH_METRES: f32 = 0.001;
/// The walking row: "1 mm of position per sample on the samples that are not in
/// contact".
const PER_SAMPLE_METRES: f32 = 0.001;
/// "the sample at which the transition happens either side by one heartbeat",
/// read as one sample of the recording. `docs/found/Q834.md` records the reading
/// and the measurement behind it: the two C# recordings this row was built on
/// carry the same positions at samples whose clocks differ by 400–403 ms, so a
/// window narrower than the clock drift would judge the clock and not the
/// physics.
///
/// It is one of the two witnesses of a matched transition's timing and nothing
/// else. It does not decide which events may pair the samples around them -
/// every event both sides made cuts the recordings into segments, whatever the
/// gap - and it does not decide the timing alone: [`Timing`] reads it and the
/// clock together, and where the two part company the criterion is reported as
/// unjudged rather than settled on either one.
const MOMENT_SAMPLES: u64 = 1;
/// One frame of the pin's region loop, in milliseconds: `FrameTime = 0.0909` at
/// `Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini` 204 of
/// `7dbaf74dd6`, rounded up because a stamp is a whole millisecond and a window
/// that closed at 90.9 would refuse the frame it was read from.
///
/// This is the clock's own heartbeat and not [`MOMENT_SAMPLES`]'s: the stamp of a
/// block is when the watching circuit recorded it
/// (`tools/bot/src/scenario/observer.rs` 217 reads `armed.elapsed()`), so it
/// witnesses one client's view of arrival and not the two servers' agreement
/// about the transition, and the two watchers' arms are not the same instant. The
/// two witnesses part company on real recordings - the captured fixture's own
/// consecutive stamps gap by 3,043 ms and repeat exactly, and the two C# legs
/// carry identical positions at stamps 400 ms apart - so a transition is judged
/// on both and not on either: both inside, both outside, or, where they part, a
/// reported difference saying the criterion cannot be judged from these
/// recordings. A clock-alone rule would settle it on the witness the measurement
/// above shows to be the least reliable of the two.
const FRAME_MS: u64 = 91;
/// The thickness `tools/bot/src/scenario/physics_course.rs` 348 rezzes the
/// course's climbable step at, in metres, and so its rise above the ground the
/// step stands on.
///
/// Q909 gave the course two steps and not one, and only the lower is one a walker
/// reaches without leaving the ground: its rise of 0.25 m is under the pin's
/// `StepHeight` of 0.45 m (`IPhysicsBackend.cs` 354), while the other's 0.80 m is
/// over it and is the step the course asks a server to refuse. So the climbable
/// step is still the only step a change between two flat supports can be, and this
/// is its rise. It was 0.4 m while the course had one step and cut it at the limit.
const COURSE_STEP_METRES: f32 = 0.25;
/// The rise, in metres, that makes a change between two flat supports a step and
/// not the ground's own drift: half the course's climbable step.
///
/// Derived from the scenario and from nothing either server measured, the same
/// way [`GROUND_DEGREES`] is. It sits far above the drift the ground itself
/// shows. Over the four recordings this row was built on, the largest upward
/// per-sample change in the support elevation is 1.4 mm, at Ferroan leg B's
/// sample 3, and that one is undone at samples 5 to 8 and so is not a step under
/// any threshold; the largest downward change is 35 mm, on flat ground that is
/// not level to the millimetre. A rise of 0.125 m is the course's step and not
/// terrain, and a threshold anywhere between the two would separate them.
const STEP_RISE_METRES: f32 = COURSE_STEP_METRES / 2.0;

/// How far, in metres, a support's elevation can sit from the ground the course
/// stands on and still be read as resting on it.
///
/// Q909's first FIX, and the witness that took the sole evidence of an edge away
/// from the reported tilt. [`PLATFORM`] is rezzed with its top at the terrain
/// surface under the arrival (`tools/bot/src/scenario/physics_course.rs` 528 and
/// 538, which measure `above` from `origin.z - ARRIVAL_ABOVE_GROUND`), so the
/// ground every sample of a run stands on is one face rezzed at `pitch: 0.0` - and
/// a face the course rezzes flat cannot carry a tilt outside [`GROUND_DEGREES`] and
/// [`RAMP_PITCH_DEGREES`] - [`RAMP_FACE_DEGREES`]. A support at that elevation and
/// a tilt outside both bands is therefore not a contact with an edge of a face: it
/// is a difference on a flat one, which is what the table's plane row measures, and
/// the sample is [`Face::Ground`] and judged rather than exempted.
///
/// The elevation the ground stands at is read off the recording's own arrival, whose
/// support the region reports before any piece of the course exists, and the band
/// around it is the vertical error a placement carries and not a rise. Fifty
/// millimetres is [`Z_TOL`] at `physics_course.rs` 227, the tolerance the course's
/// own rezz waits allow, and it is a fifth of [`COURSE_STEP_METRES`], so no support
/// on another face the course rezzes can fall inside it.
///
/// Both bands are measured on the six saved legs of the run the review replayed, in
/// this file's own f32 arithmetic and not in doubles, which lands up to 2e-6 m away
/// and a tenth of the smaller figure below. The platform's top reads back as
/// 25.0000 m in every one of them, and the arrival's own support sits below it by
/// 0.151 mm on the three C# legs, 6.235 mm on Ferroan legs 1 and 2 and 7.019 mm on
/// Ferroan leg 3: that is the placement error the band has to cover, and its largest
/// figure is 7.019 mm. The nearest genuine off-pitch contact in those six legs sits
/// 165.4 mm above its own arrival, at Ferroan leg 3's sample 7, and the next nearest
/// is 194.2 mm - those are the contacts the band must not reach. Fifty sits 7.1
/// times above the placement error and 3.3 times below the nearest of them, and the
/// assertion below keeps it under [`STEP_RISE_METRES`] so it can never reach the
/// climbable step's own top at 125 mm.
const GROUND_FACE_METRES: f32 = 0.05;

/// That the ground's band cannot reach the course's own step is a fact about two
/// constants and not about any one run, so the compiler holds it here: a band wide
/// enough to touch [`STEP_RISE_METRES`] would read a support on the climbable step
/// as a support on the ground and take the step's own edge contacts out of the class
/// that prints them.
const _: () = {
    assert!(
        GROUND_FACE_METRES < STEP_RISE_METRES,
        "the ground's band must stay under half the course's climbable step, or a support on \
the step is read as a support on the ground"
    );
};

/// How far, in metres, a candidate edge's support can sit from one of the course's
/// upper faces' own tops and still be read as resting on that face.
///
/// The re-review's first FIX, and the second reading [`Sample::resolve`] takes. The
/// band above is the platform's: it is [`Z_TOL`], the vertical error a placement
/// carries, and it reaches 0.25 m up no face - which is what the review exploited. It
/// held two copies of the complete new Ferroan leg 1 with only the plane at
/// (130.1919, 127.6233, 26.3000) changed, normals tilted 4 and 8 degrees about the
/// walk line and the support held at the low step's own 25.2500 m, and sample 5 was
/// an edge on both sides and judged by nothing: zero failures at both tilts, and at
/// the middle of the step at (130.5000, 128.1000) the same, while 0 against 2 degrees
/// at that point failed the table's 1 degree. The low step's top is a face the course
/// rezzes flat - `physics_course.rs` 344's piece at `pitch: 0.0`, its top
/// [`COURSE_STEP_METRES`] above the ground - so a wrong normal held at that elevation
/// is a difference on a flat face exactly as the platform's was, and the reading has
/// to reach it.
///
/// It cannot reach it with the platform's fifty millimetres, and this is why the
/// reading is a second one and not a widened first. The upper faces have genuine
/// contacts of their own that the platform has not: a capsule rolling over a face's
/// edge reports the solver's manifold beside the rim, and those contacts' supports
/// sit within tens of millimetres of the face's own elevation. The twelve saved legs
/// of both sets carry three such contacts inside or beside a footprint - 29.170
/// degrees 18.3 mm above the low step's top at 2.0416 m down the walk line, 7.999
/// degrees 32.0 mm above it at 2.5666 m, and 40.561 degrees 20.1 mm below it at
/// 2.3536 m - so a fifty-millimetre band around an upper face would take those back
/// and move the class of real recordings. Twelve and a half millimetres, a quarter of
/// the ground's band, sits between the two: 5.5 mm above the largest placement error
/// the twelve legs carry (7.019 mm) and 5.8 mm below the nearest rim contact inside a
/// footprint (18.3 mm). A support at a face's own elevation is that face read back; a
/// support scattered millimetres around it is the rim, and the table's "away from
/// edges" excludes the rim.
///
/// Both conditions of the reading carry weight on the saved legs alone, and this is
/// the arithmetic of why: the leg 2 candidate at 31.541 degrees sits 12.3 mm below
/// the step's top - 0.16 mm inside a band of 12.5 - at 3.9379 m down the walk line,
/// 0.94 m past the step's far edge, and the leg 1 candidate at 36.024 degrees sits
/// 2.5 mm above the step's top, inside the band, at 1.8661 m, 0.13 m before the
/// step's near edge. The elevation reaches neither, and the footprint reaches both.
const FACE_TOLERANCE_METRES: f32 = GROUND_FACE_METRES / 4.0;

/// One flat face the course rezzes above the ground the whole course stands on,
/// and the footprint its top covers as read in a [`WalkFrame`].
///
/// The re-review's first FIX, and the geometry [`Sample::resolve`] reads a candidate
/// edge against once the ground's band has passed it by. The numbers are the
/// `COURSE` array's own in `tools/bot/src/scenario/physics_course.rs`: each
/// piece's top sits at `above + size.z / 2` above the ground the course is laid out
/// from, its footprint is `along ± size.x / 2` down the walk line and `± size.y / 2`
/// across it, and the walk line is the centreline the fixed input script walks. The
/// numbers are carried as a centre and two halves and not as edges alone so the
/// assertions below can hold the relationships the reading depends on.
#[derive(Clone, Copy)]
struct CourseFace {
    /// The piece's own name, as `physics_course.rs` spells it.
    name: &'static str,
    /// The piece's centre down the walk line, metres from the origin the course was
    /// laid out from.
    along: f32,
    /// Half the piece's extent along the walk line.
    half_along: f32,
    /// Half the piece's extent across the walk line.
    half_across: f32,
    /// The rise of the piece's top above the ground the course stands on:
    /// `above + size.z / 2` of the piece's own entry in the `COURSE` array, which
    /// `course_faces_agree_with_the_course_they_are_copied_from` recomputes and holds.
    rise: f32,
}

/// The faces the re-review's first FIX reads a candidate edge against: the flat tops
/// the course rezzes above the ground, in the order the walk meets them.
///
/// The platform is not here and needs no reading: its top is the ground's own
/// elevation and [`GROUND_FACE_METRES`] already is its band. The ramp is not here
/// either, and its absence is a fact about the course and not an oversight: the
/// ramp's class comes from its pitch alone ([`RAMP_PITCH_DEGREES`] and
/// [`RAMP_FACE_DEGREES`]), its face is rezzed at that pitch and not at zero, and the
/// contacts that sit on its footprint at other tilts are rim contacts - the saved
/// legs carry one at 43.745 degrees and one at 24.797 - which the reading must not
/// take back. The review's attack is on a flat top, and this table is the flat tops:
/// the step at `above: 0.125` with a 0.25 m box, the step-high at `above: 0.4` with
/// a 0.8 m box and the landing at `above: 1.2` with a 0.4 m box, each a 3.0 m wide
/// piece whose top is at 0.25, 0.8 and 1.4 m above the ground, and the two the
/// re-review's FIX 3 added past the landing - the box at `above: 0.15` with a 0.3 m
/// box and the 0.4 m step at `above: 0.2` with a 0.4 m box, both four metres across
/// the walk and standing at 0.30 and 0.40 m above the ground. The wall is the sixth
/// flat piece and is not here: it is the refusal surface, read off a plane's
/// `walkable` flag, and the witness below holds exactly that.
///
/// The order is the order the walk meets them and not the order of their tops, and
/// since FIX 3 the two came apart: the landing stands at 1.40 m and the box past it
/// at 0.30 m, so a face's rise descends once in the table. That is what the block
/// below is written for - it holds the band and footprint facts over every pair
/// rather than over consecutive ones - and it is what a sixth face joining the table
/// anywhere is covered without the block being touched.
const COURSE_FACES: [CourseFace; 5] = [
    CourseFace {
        name: "step",
        along: 2.5,
        half_along: 0.5,
        half_across: 1.5,
        rise: COURSE_STEP_METRES,
    },
    CourseFace {
        name: "step-high",
        along: 8.0,
        half_along: 0.5,
        half_across: 1.5,
        rise: 0.8,
    },
    CourseFace {
        name: "landing",
        along: 13.0,
        half_along: 1.5,
        half_across: 1.5,
        rise: 1.4,
    },
    CourseFace {
        name: "box",
        along: 18.0,
        half_along: 1.0,
        half_across: 2.0,
        rise: 0.3,
    },
    CourseFace {
        name: "step-04",
        along: 22.0,
        half_along: 0.5,
        half_across: 2.0,
        rise: 0.4,
    },
];

/// That the ground's band cannot reach the lowest face's, that no two faces' bands
/// overlap and that no two footprints overlap along the walk line are facts about
/// constants and not about any one run, so the compiler holds them here: a band wide
/// enough to touch a neighbour would read a support on one face as a support on
/// another and settle the class on the table's order and not on the geometry.
///
/// The two pairwise facts are held over every pair and not over each consecutive
/// pair, which is what the table's order changed to: the faces are listed in the
/// order the walk meets them, and FIX 3 put a 0.30 m box and a 0.40 m step past a
/// 1.40 m landing, so a consecutive pair is no longer a pair whose tops sit next to
/// each other and a gap that holds for one says nothing about the next. Every pair
/// of five faces is ten and the loop holds all of them; the tightest is the low step
/// against the box, 0.05 m of rise against the 0.025 m the two bands add up to. The
/// ground's fact is held against the lowest rise the loop finds rather than against
/// the first entry's, for the same reason - the lowest face is the one the ground's
/// band reaches first, and which entry that is is a fact about the table's order and
/// not about the geometry.
///
/// The messages name the fact and not the pair, and that is the toolchain's and not
/// a choice: `format_args!` with arguments is not const on rustc 1.100.0, so an
/// assert carrying the two faces' names is E0015 in every form it can take -
/// `assert!` in a const block, `panic!` in a const block, `assert!` in a const fn
/// and `assert_eq!` in a const block, each of the four measured against the
/// compiler - and only a literal message is admitted. An assert that breaks
/// therefore points at the fact that broke, and the pair is read off the table
/// above, which is five entries long.
const _: () = {
    let mut lowest = f32::INFINITY;
    let mut index = 0;
    while index < COURSE_FACES.len() {
        let face = COURSE_FACES[index];
        if face.rise < lowest {
            lowest = face.rise;
        }
        let mut other_index = index + 1;
        while other_index < COURSE_FACES.len() {
            let other = COURSE_FACES[other_index];
            let gap = if face.rise > other.rise {
                face.rise - other.rise
            } else {
                other.rise - face.rise
            };
            assert!(
                2.0 * FACE_TOLERANCE_METRES < gap,
                "the bands of two of the course's flat faces must stay apart, or a support sits \
inside both and the class it is read against is settled by the table's order and not by the \
geometry"
            );
            assert!(
                face.along + face.half_along < other.along - other.half_along
                    || other.along + other.half_along < face.along - face.half_along,
                "the footprints of two of the course's flat faces must overlap nowhere along the \
walk line, or a point sits inside both and the face its support is exempted against is settled \
by the table's order and not by the geometry"
            );
            other_index += 1;
        }
        index += 1;
    }
    assert!(
        GROUND_FACE_METRES + FACE_TOLERANCE_METRES < lowest,
        "the ground's band and the lowest face's band must stay apart, or a support on the \
ground is read as a support on that face and the face's own edge contacts lose their class"
    );
};

/// The line of the dispatch that answers Q153d's second gap, cited by every
/// arrival finding because the table has no row of its own to cite.
const ARRIVAL_LINE: &str = "the dispatch: the arrival pose is compared exactly, \
all three axes, since Q829 made both servers report the same number; a difference \
is a failure";

/// One avatar block the watching circuit saw: its time, the position the block
/// carried and the plane it carried.
struct Sample {
    at_ms: u64,
    position: [f32; 3],
    plane: Plane,
    /// The surface class this sample is judged under, which is
    /// [`reported_face`] read against where the course's geometry puts the
    /// point and not against the reported tilt alone. Q909's first FIX, and it is
    /// stored and not computed on the spot because the reading needs the recording's
    /// own ground elevation, which a sample does not carry: computing it per call
    /// would hand twelve call sites a second way to get the class wrong.
    ///
    /// Every measure reads this field and none reads [`reported_face`], so
    /// the class a sample is in is one fact in the program and not one per measure.
    face: Face,
    /// Which reading took this sample back from being an edge, or that none did:
    /// [`Refuted::Ground`] when the support sits within [`GROUND_FACE_METRES`] of the
    /// ground the course stands on, and [`Refuted::Face`] when the point sits inside
    /// one of the course's upper faces' footprints and the support sits at that
    /// face's own elevation within [`FACE_TOLERANCE_METRES`]. `None` for every sample
    /// that was never a candidate, and for a candidate the geometry left standing as
    /// an edge.
    refuted: Option<Refuted>,
}

impl Sample {
    /// The class this sample takes once the course's geometry has been read against
    /// what its plane reports, and which reading took a candidate edge back.
    ///
    /// `ground` is the elevation the recording's own arrival reports, which is the
    /// ground the course stands on, or `None` when the arrival carries no support to
    /// read it off, and `frame` is the direction the recording's own positions walk
    /// in, or `None` when they give none. A candidate edge is taken back only when
    /// those are known: with no ground to be measured against, the tilt is the only
    /// evidence there is and the sample stays what its plane says it is, which is the
    /// reading this FIX found too easy to reach and not a wrong one.
    ///
    /// Two readings take one back, in order. The first is Q909's: a support within
    /// [`GROUND_FACE_METRES`] of the ground stands on the platform's flat top, a face
    /// rezzed at `pitch: 0.0`, and a tilt outside both bands there is a difference on
    /// a flat face. The second is the re-review's: the ground's band is the
    /// platform's and reaches no other face, and the course rezzes five more flat
    /// tops above it - the step, the step-high, the landing, the box and the 0.4 m
    /// step, [`COURSE_FACES`] - each of which a wrong normal can hide on the same
    /// way. A point strictly inside one of those footprints in the recording's own
    /// walk frame and a support at that face's own elevation within
    /// [`FACE_TOLERANCE_METRES`] is a difference on that face and not a contact with
    /// its edge, and the sample is [`Face::Ground`]. A candidate no reading takes
    /// back is an edge, printed with its tilt and judged by nothing.
    fn resolve(&self, ground: Option<f32>, frame: Option<&WalkFrame>) -> (Face, Option<Refuted>) {
        let reported = reported_face(&self.plane);
        if reported != Face::Edge {
            return (reported, None);
        }
        let (Some(ground), Some(elevation)) = (ground, self.support_elevation()) else {
            return (Face::Edge, None);
        };
        if (elevation - ground).abs() <= GROUND_FACE_METRES {
            return (Face::Ground, Some(Refuted::Ground));
        }
        if let Some(frame) = frame
            && let Some(face) = face_under(frame, self.position)
        {
            let top = ground + face.rise;
            if (elevation - top).abs() <= FACE_TOLERANCE_METRES {
                return (
                    Face::Ground,
                    Some(Refuted::Face {
                        name: face.name,
                        rise: face.rise,
                    }),
                );
            }
        }
        (Face::Edge, None)
    }

    /// How far this sample's own point sits above the surface its plane reports,
    /// or `None` when the block carried no plane.
    fn depth(&self) -> Option<f32> {
        self.plane.above(self.position)
    }

    /// The Z of the point of this sample's plane directly below it, or `None`
    /// when the block carried no plane, the plane is not a support, or the number
    /// is not finite.
    ///
    /// This is the support elevation. For a flat support it is the plane's height
    /// term, and for a tilted one it is the height of the surface directly under
    /// the avatar and not the perpendicular distance [`Sample::depth`] measures,
    /// which is why a step cannot be read off the depth alone: two samples at
    /// different depths on faces of different tilt can sit on the same level.
    ///
    /// The recording's own header says the plane column is unnormalised, so the
    /// normal's length is not one and the division is guarded twice - by the
    /// support check, which at the pin's `MaxSlopeAngle` puts at least its cosine
    /// of the normal's length in the vertical component, and by the finite check,
    /// which catches a column whose normal and depth are both large enough to make
    /// the quotient infinite or the difference NaN. A rise read out of either
    /// would otherwise compare as larger than every threshold in this file.
    fn support_elevation(&self) -> Option<f32> {
        let (normal, _) = self.plane.measured()?;
        if self.plane.walkable() != Some(true) || normal[2].abs() <= f32::EPSILON {
            return None;
        }
        let elevation = self.position[2] - self.depth()? / normal[2];
        elevation.is_finite().then_some(elevation)
    }
}

/// The direction the walk ran in, read off the recording's own positions and off
/// nothing a server reported.
///
/// The re-review's first FIX, and the frame [`Sample::resolve`] reads a candidate
/// edge's position in when it asks whether the point sits on a face the course
/// rezzes above the ground. The origin is the recording's own arrival - the first
/// row, the same one [`Recording::ground`] reads - and the direction is from it
/// toward the row farthest away, which is where the fixed input script walks to:
/// the course's walk is one direction down the line and the farthest row is the end
/// of it. The frame is per recording because the two sides' walks are laid out from
/// their own arrivals, and it is f32 throughout like the rest of this file's
/// arithmetic.
struct WalkFrame {
    /// The origin's X and Y, the arrival's own.
    origin: [f32; 2],
    /// The unit direction from the origin toward the farthest row.
    forward: [f32; 2],
}

impl WalkFrame {
    /// Where a position falls in this frame: metres down the walk line from the
    /// origin and metres across it, positive to the left of [`WalkFrame::forward`].
    ///
    /// The projection is of the horizontal offset alone: Z is what the support
    /// elevations are read against and not what locates a point down the course.
    fn project(&self, position: [f32; 3]) -> (f32, f32) {
        let dx = position[0] - self.origin[0];
        let dy = position[1] - self.origin[1];
        let along = dx * self.forward[0] + dy * self.forward[1];
        let across = -dx * self.forward[1] + dy * self.forward[0];
        (along, across)
    }
}

/// The frame a recording's positions give, or `None` when they give none.
///
/// The origin is the first row and the direction is from it toward the row farthest
/// away; a recording that holds one row, or rows that all sit at the same point,
/// carries no direction to read, and a direction read off a walk too short to have
/// one would be noise the face reading would then trust. The guard is on the
/// distance and not on a threshold of consequence: the course's nearest face has
/// its near edge 2.0 m down the walk line (`physics_course.rs` 346, the step at
/// `along: 2.5` with a 1.0 m box), so a recording whose every row sits inside that
/// cannot hold a candidate on any face above the ground for this frame to resolve
/// anyway, and a walk of a millimetre or less is placement jitter and not a walk.
fn walk_frame(samples: &[Sample]) -> Option<WalkFrame> {
    let first = samples.first()?.position;
    let origin = [first[0], first[1]];
    let mut farthest: Option<(f32, [f32; 3])> = None;
    for sample in samples.iter().skip(1) {
        let dx = sample.position[0] - origin[0];
        let dy = sample.position[1] - origin[1];
        let squared = dx * dx + dy * dy;
        if farthest.is_none_or(|(best, _)| squared > best) {
            farthest = Some((squared, sample.position));
        }
    }
    let (squared, far) = farthest?;
    let distance = squared.sqrt();
    // Too short to give a direction, or NaN from a malformed recording, and the
    // division below would carry a NaN into every component of the frame.
    if distance.is_nan() || distance <= 1e-6 {
        return None;
    }
    Some(WalkFrame {
        origin,
        forward: [
            (far[0] - origin[0]) / distance,
            (far[1] - origin[1]) / distance,
        ],
    })
}

/// The upper face this position sits strictly inside, read in the recording's own
/// frame, or `None` when it sits in no face's footprint or on one's boundary.
///
/// The re-review's first FIX, and the question it asks before an exemption is
/// granted: "Resolve the point against the rezzed face and its boundary before
/// granting the exemption." A point on a face's boundary line is a contact with the
/// edge of that face and the table excludes it, so the footprints are read strictly
/// inside and not on the line; a point past the last face's far edge is on ground
/// the course does not rezz past it, and no face holds it.
fn face_under(frame: &WalkFrame, position: [f32; 3]) -> Option<CourseFace> {
    let (along, across) = frame.project(position);
    COURSE_FACES
        .iter()
        .find(|face| {
            (along - face.along).abs() < face.half_along && across.abs() < face.half_across
        })
        .copied()
}

/// Which reading took a candidate edge back, and onto what.
///
/// [`Sample::resolve`] returns one of these beside the class and the coverage
/// section prints it beside the sample's own numbers: a class moved in silence is a
/// class a reader cannot audit, which is the reason the first FIX's refutation is
/// printed and not only counted.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Refuted {
    /// The support sits within [`GROUND_FACE_METRES`] of the ground the course
    /// stands on: Q909's first FIX, the platform's own face.
    Ground,
    /// The point sits strictly inside one of the [`COURSE_FACES`] footprints in the
    /// recording's own walk frame and the support sits within
    /// [`FACE_TOLERANCE_METRES`] of that face's own top: the re-review's first FIX.
    /// The face's name and rise ride along because the print names the face the
    /// support was read against and not only the class it took.
    Face { name: &'static str, rise: f32 },
}

/// The surface class one sample's plane reports, and the only case a recording
/// can state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Face {
    /// `Vector4.UnitW`: no plane computed, so no support and no verdict.
    None,
    /// A walkable support within [`GROUND_DEGREES`] of up: flat ground, the top of
    /// a step and the top of a landing are all this class, and the table's own rows
    /// tell them apart by the transition and not by the face.
    ///
    /// Q909's first FIX gave the class a second way in, and it is the one that
    /// closes the fault: a support whose tilt is outside both bands and whose
    /// elevation is within [`GROUND_FACE_METRES`] of the ground the course stands on
    /// is in this class too, because the course rezzes that ground flat and a tilt
    /// outside both bands on it is a difference on a flat face and not a contact
    /// with an edge of one. The re-review's first FIX gave it a third: a support
    /// whose point sits strictly inside one of the [`COURSE_FACES`] footprints in
    /// the recording's own walk frame and whose elevation is within
    /// [`FACE_TOLERANCE_METRES`] of that face's own top is in this class too, for
    /// the same reason on the same kind of face - the step's, the step-high's, the
    /// landing's, the box's and the 0.4 m step's are rezzed flat, and a tilt outside
    /// both bands on one of them is a difference on a flat one. [`Sample::resolve`]
    /// is the reading, and the two band-derived names above still hold for every
    /// sample that did not need them.
    Ground,
    /// A walkable support within [`RAMP_FACE_DEGREES`] of the ramp's
    /// [`RAMP_PITCH_DEGREES`], and no other.
    Ramp,
    /// A walkable support at a tilt neither band holds, and which the course's
    /// geometry leaves there: its elevation is off the ground the course stands on by
    /// more than [`GROUND_FACE_METRES`], no face of [`COURSE_FACES`] holds its point
    /// at an elevation within [`FACE_TOLERANCE_METRES`] of that face's own top, or
    /// either of those elevations cannot be read off the recording at all. A contact
    /// with an edge of a face rather than with the face.
    ///
    /// Q909's first FIX moved the tilt out of the verdict and into the candidate:
    /// before it, a support outside both bands was in this class and nothing asked
    /// where the point lay, so a worse normal on the flat platform - the review's own
    /// reproduction, a 4 degree tilt at a support elevation of 25.0000 m, 0.17 m from
    /// the arrival the course was laid out from - turned a failure green under the
    /// exemption the table's "away from edges" asks for. The re-review found the same
    /// hole one face up: 4 and 8 degrees at the low step's own 25.2500 m produced
    /// zero failures at the recorded point and at the middle of the step, because
    /// the ground's band reaches the platform and no other face. Both reproductions
    /// are retained as tests below. The class is printed with its number and is
    /// never passed, never failed and never read as a step.
    Edge,
    /// A support the pin's `MaxSlopeAngle` refuses. The course rezzed one until the
    /// first review's fourth FIX took the wall out, and the re-review's third FIX
    /// put it back with a same-region approach that walks the walker into it, so a
    /// recording after that code carries samples of this class from both sides and
    /// the six saved legs that predate it carry none - the coverage section prints
    /// those as zero samples rather than as a passing one. A fabricated sample
    /// still witnesses the table's wall row either way.
    Wall,
    /// A forced landing: the pin's `StopFlying` plane, a zero normal and a
    /// nonzero height term, which names no surface at all.
    Forced,
}

impl Face {
    /// The name this row prints, which is the table's own word for the case.
    fn name(&self) -> &'static str {
        match self {
            Face::None => "no plane computed",
            Face::Ground => "flat ground",
            Face::Ramp => "the ramp",
            Face::Edge => "an edge",
            Face::Wall => "a wall",
            Face::Forced => "a forced landing",
        }
    }
}

/// Whether a block carries the pin's forced-landing plane.
///
/// `ScenePresence.StopFlying` at Pin10 `7dbaf74dd6` raises the avatar by
/// `AvatarHeight / 6` and attaches `new Vector4(0, 0, 0, Z)` to it
/// (`ScenePresence.cs` 2022 and 2024) so the client lands wherever the server put
/// it, and `LLClientView.cs` 7108 writes that nonzero fourth component on the
/// wire as it stands, because only an all-zero `Vector4` is replaced by
/// `Vector4.UnitW`. The shape - three zero words and a height term - is therefore
/// the pin's own marker for "the server is putting you here", and not a statement
/// about any surface.
///
/// Reading it as one is what made a recording fail against itself: a zero normal
/// has a tilt of 90 degrees, which the pin's `MaxSlopeAngle` refuses, so the class
/// put it with the wall, and the angle between two identical zero normals came out
/// 180 degrees because neither has a direction.
fn is_forced_landing(plane: &Plane) -> bool {
    match plane.measured() {
        Some((normal, height)) => normal == [0.0; 3] && height != 0.0,
        None => false,
    }
}

/// The surface class one plane reports on its own, from its tilt and nothing else.
///
/// This is the classifier Q834 built and Q909's sixth item gave its last class a
/// name, and Q909's first FIX left every band in it exactly as they were: it moved
/// the *decision* away from the tilt and not the tilt out of the evidence. A support
/// outside both bands leaves this function as [`Face::Edge`], which is a candidate and
/// not a verdict - [`Sample::resolve`] asks where the course's geometry puts the point
/// before the class a run is judged under is settled, and [`Sample::face`] is the one
/// that is settled.
///
/// A free function and not a method because the row parser fills the field in before
/// there is a sample to call a method on, and because the ground it is read against
/// belongs to the recording and not to the row.
fn reported_face(plane: &Plane) -> Face {
    // Before the tilt is read: a zero normal is not a surface, and reading it
    // as one puts it with the wall and gives it an angle.
    if is_forced_landing(plane) {
        return Face::Forced;
    }
    let Some(tilt) = plane.tilt_degrees() else {
        return Face::None;
    };
    if plane.walkable() == Some(false) {
        Face::Wall
    } else if (tilt - RAMP_PITCH_DEGREES).abs() <= RAMP_FACE_DEGREES {
        Face::Ramp
    } else if tilt <= GROUND_DEGREES {
        Face::Ground
    } else {
        // Neither band holds the tilt: a contact with an edge of a face and not
        // with the face itself. Q909's sixth item, and the class that says so
        // instead of putting the sample in whichever family it was nearer.
        Face::Edge
    }
}

/// One side's recording: the file the watching circuit wrote.
///
/// `samples` is the list every judgment in this module reads, and it is not always
/// the file's own rows: [`read_recording`] drops a row that repeats the row the
/// file wrote immediately before it exactly, so the counts below are kept apart and
/// both are reported.
struct Recording {
    path: String,
    side: String,
    region: Option<String>,
    /// The drop count the file's own header states, which is the watching circuit's
    /// and not this reader's.
    dropped: u64,
    /// How many rows the file carried.
    rows: usize,
    /// How many of those rows repeated the row the file wrote immediately before
    /// them exactly - the same millisecond, the same position and the same plane -
    /// and were dropped. A row that returns to a block the file carried earlier,
    /// with another row between, is not counted here and is not dropped: [`distinct`]
    /// collapses a run and not a recurrence.
    repeated: usize,
    /// How many rows at the head of the file carried the same block as the first,
    /// counted before the repeats were dropped.
    opening_run: usize,
    samples: Vec<Sample>,
    /// The support elevation of this recording's own first row, or `None` when that
    /// row carries no support to read one off.
    ///
    /// Q909's first FIX, and the one number this reader takes from a recording to
    /// decide a class with. The course is laid out from the arrival the region gave
    /// the walker (`tools/bot/src/scenario/physics_course.rs` 508 and 536), its
    /// platform's top sits at the terrain surface under that arrival (493), and the
    /// file's first row is the arrival block the watching circuit was armed to
    /// catch (389), so the elevation this row reports is the ground the whole course
    /// stands on - read off the run and not off a constant, and per recording, because
    /// the two sides' arrivals differ by the very millimetres this field has to absorb.
    ground: Option<f32>,
}

impl Recording {
    /// The time reference this recording's stamps are read from: its own opening
    /// block's stamp.
    ///
    /// A stamp is `self.armed.elapsed().as_millis()` at
    /// `tools/bot/src/scenario/observer.rs` 217, so it is a reading off *this*
    /// watcher's clock and the two watching circuits do not arm at the same
    /// instant. The constant skew between two armings is a property of the harness
    /// and not of the run, and the clock witness of a matched transition has to
    /// cancel it or a pair of recordings whose servers agreed exactly and whose
    /// watchers armed apart is failed on the difference between two stopwatches.
    ///
    /// The opening block is the reference the two recordings share. Both files open
    /// on the arrival - `tools/bot/src/scenario/physics_course.rs` 424 samples poses
    /// before the course is placed and the walk starts, so the arrival blocks are in
    /// the file on both circuits - and [`arrival`] already compares the two openings
    /// exactly and fails a pair whose arrival pose differs, so the opening is the one
    /// course event both recordings are certain to carry for the same moment of the
    /// run and the one this module already treats as common.
    ///
    /// Zero where a recording holds no sample. [`compare`] refuses that pair before
    /// any judgment reads a stamp, and this is the value a caller of the method alone
    /// would get rather than a panic on an empty list.
    fn origin(&self) -> u64 {
        self.samples.first().map_or(0, |sample| sample.at_ms)
    }
}

/// A millisecond stamp or reference as the signed number the clock witness is read
/// in.
///
/// A stamp outside the signed range reads as zero, which is what this file's other
/// reads of a parsed number do, and the differences below are saturating so that no
/// pair of stamps inside or outside it can panic in a debug build.
fn signed_ms(at_ms: u64) -> i64 {
    i64::try_from(at_ms).unwrap_or(0)
}

/// One change of state inside one recording, and the sample it happens at.
///
/// An event is read off the two samples directly around it and off nothing else.
/// Nothing later in the file can take it back: the previous reading also asked
/// whether the avatar was *still* up, by taking the lowest flat support after the
/// climb, and a course that returns to ground level - which is what a walker
/// leaving the one-metre-long box at `tools/bot/src/scenario/physics_course.rs`
/// 348 does - vetoed a climb the two samples beside it had already witnessed.
struct Moment {
    /// The index of the first sample carrying the new state.
    at: usize,
    at_ms: u64,
    from: Face,
    to: Face,
    /// What kind of change this is, and the key the two sides' events are matched
    /// on. It carries no numbers: a flat landing on one side and a flat landing on
    /// the other are the same transition whatever their sizes, and the table's row
    /// judges the step-up verdict and the transition sample and not the height.
    event: Event,
    /// The before and after state the table's step row asks to have recorded, and
    /// `None` for every other kind of change.
    step: Option<Step>,
}

impl Moment {
    /// The recorded before and after state, or nothing for a change of class: the
    /// rise first, then the two elevations and the two heights the rise is read
    /// from, because "one heartbeat either side on the transition sample, with the
    /// before and after state recorded" asks for the state beside the window.
    fn state(&self) -> String {
        match self.step {
            Some(step) => {
                let verb = match self.event {
                    Event::StepDown => "falling",
                    _ => "rising",
                };
                let (rise, fall) = (
                    (step.elevation.1 - step.elevation.0).abs(),
                    (step.height.1 - step.height.0).abs(),
                );
                format!(
                    ", its support elevation {verb} {rise:.4} m from {:.4} m to {:.4} m and its \
position Z {verb} {fall:.4} m from {:.4} m to {:.4} m",
                    step.elevation.0, step.elevation.1, step.height.0, step.height.1
                )
            }
            None => String::new(),
        }
    }

    /// What two events are matched on: the kind of change and the two classes it
    /// runs between.
    ///
    /// It carries no numbers and no position in a list, so a flat landing on one
    /// side and a flat landing on the other are the same transition whatever their
    /// sizes, and a flat landing is never matched with a ramp contact. The table
    /// gives those two different rows - the ramp's contact moment has no envelope
    /// at all and a step and a landing has the one-heartbeat window - so pairing
    /// them by ordinal let the argument order pick the row and the verdict with
    /// it, which is a judgment that depends on which file was named first.
    fn key(&self) -> (Event, Face, Face) {
        (self.event, self.from, self.to)
    }
}

/// One event on each side, matched or not: the index of each event in that side's
/// own list, or `None` where the side has no event of that kind to match.
type Pair = (Option<usize>, Option<usize>);

/// The order the report reads events in, and the same order whichever file was
/// named first.
///
/// The key carries no side: the two stamps and the two indices enter as a minimum
/// and a maximum, so exchanging the arguments produces the same key for the same
/// pair, and the lines come out in the same order. A key that read the first
/// recording's position instead let the command line decide the order of the
/// report, and with it which line a reader met first.
fn pair_order(
    moments_a: &[Moment],
    moments_b: &[Moment],
    pair: &Pair,
) -> (u64, u64, usize, usize, u8, u8, u8, u8) {
    match *pair {
        (Some(left), Some(right)) => {
            let (a, b) = (&moments_a[left], &moments_b[right]);
            (
                a.at_ms.min(b.at_ms),
                a.at_ms.max(b.at_ms),
                a.at.min(b.at),
                a.at.max(b.at),
                a.event.rank(),
                face_rank(a.from),
                face_rank(a.to),
                0,
            )
        }
        // The event one side has and the other does not is ordered by its own
        // recording's stamp and index, and the two sides' unmatched events share
        // one key space, so the last field only says a pair is matched.
        (Some(index), None) => {
            let moment = &moments_a[index];
            (
                moment.at_ms,
                moment.at_ms,
                moment.at,
                moment.at,
                moment.event.rank(),
                face_rank(moment.from),
                face_rank(moment.to),
                1,
            )
        }
        (None, Some(index)) => {
            let moment = &moments_b[index];
            (
                moment.at_ms,
                moment.at_ms,
                moment.at,
                moment.at,
                moment.event.rank(),
                face_rank(moment.from),
                face_rank(moment.to),
                1,
            )
        }
        (None, None) => (u64::MAX, u64::MAX, usize::MAX, usize::MAX, 0, 0, 0, 2),
    }
}

/// The two sides' events, matched like for like and ordered so that the order
/// does not depend on which side was named first.
///
/// Within a key class the k-th event of one side takes the k-th of the same class
/// on the other, which is the same set of pairs either way round; the pairs and
/// the ones no side has a match for then come back in [`pair_order`]'s order.
///
/// The second side's events are held in one list per key class rather than
/// scanned for each event of the first, because the number of events one recording
/// holds is bounded by the number of rows it holds and [`SAMPLES_LIMIT`] bounds
/// those - a file of one megabyte cannot carry more than about twenty-one thousand
/// rows, since every row the parser accepts costs at least the width of four
/// decimal numbers and a 32-character plane column - and a scan per event would
/// make the pairing quadratic in that bound for no reason the matching needs.
fn pair_events(moments_a: &[Moment], moments_b: &[Moment]) -> Vec<Pair> {
    use std::collections::{HashMap, VecDeque};
    let mut free: HashMap<(u8, u8, u8), VecDeque<usize>> = HashMap::new();
    for (index, moment) in moments_b.iter().enumerate() {
        let (event, from, to) = moment.key();
        free.entry((event.rank(), face_rank(from), face_rank(to)))
            .or_default()
            .push_back(index);
    }
    let mut out: Vec<Pair> = Vec::with_capacity(moments_a.len());
    let mut taken = vec![false; moments_b.len()];
    let mut matched_a = vec![false; moments_a.len()];
    for (index, moment) in moments_a.iter().enumerate() {
        let (event, from, to) = moment.key();
        // The head of the class is the first event of that class on the second
        // side still waiting, and taking it leaves the rest of the class in order
        // for the next event of the same class on the first side.
        let Some(other) = free
            .get_mut(&(event.rank(), face_rank(from), face_rank(to)))
            .and_then(|bucket| bucket.pop_front())
        else {
            continue;
        };
        taken[other] = true;
        matched_a[index] = true;
        out.push((Some(index), Some(other)));
    }
    for (index, paired) in matched_a.into_iter().enumerate() {
        if !paired {
            out.push((Some(index), None));
        }
    }
    for (index, used) in taken.into_iter().enumerate() {
        if !used {
            out.push((None, Some(index)));
        }
    }
    out.sort_by(|left, right| {
        pair_order(moments_a, moments_b, left).cmp(&pair_order(moments_a, moments_b, right))
    });
    out
}

/// The clause an unmatched event carries: the row it would have been judged
/// against, and the side that made the contact alone.
///
/// The table's row for a step and a landing says "step-up or no-step exact", so a
/// side that stepped up while the other held the level below it is a difference
/// the exit code carries and not a note. Every other unmatched event is a contact
/// one side made alone, which no row reaches, because the table's rows are written
/// about two sides meeting the same piece.
fn unmatched_tail(moment: &Moment, other: &str) -> String {
    match moment.event {
        Event::StepUp => format!(
            "; against \"obstacle collision / a step and a landing\": step-up or no-step exact, \
and this side's step up is not {other}'s{}",
            moment.state()
        ),
        Event::StepDown => format!(
            "; against no row of the table, which reads its step row as \"step-up or no-step \
exact\" and reaches a step down on neither side, and this side stepped down where {other} did not"
        ),
        Event::Airborne => format!(
            "; against no row of the table, which judges the moment a contact begins and both \
sides made, and this side left its support where {other} did not"
        ),
        Event::Contact => format!(
            "; against no row of the table, which judges a contact both sides made, and this is \
a contact {other} did not make"
        ),
    }
}

/// An event both sides made at samples that are not the same index, and the two
/// samples it was read at.
#[derive(Clone, Copy)]
struct Anchor {
    /// The sample of the first recording the transition is read at.
    first: usize,
    /// The sample of the second recording the same transition is read at.
    second: usize,
    /// How many samples apart, never zero by construction.
    gap: usize,
    /// What both sides changed to, which is what names the contact.
    to: Face,
    /// Whether that gap is inside the table's own one-heartbeat window, read as
    /// samples of the recording. An event outside it moves the pairing all the
    /// same - a sample read against the other side's by its index across an event
    /// the two sides took at different samples pairs two states of the run rather
    /// than the same state - and is judged on both witnesses in `contacts`, which
    /// is why the two are told apart in the alignment line and not by one being
    /// left out of it.
    inside: bool,
}

/// Which sample of the second recording lines up with a given sample of the
/// first, and the events both sides made that it was cut by.
///
/// Two recordings read by index alone pair a sample one side has already left
/// with a sample the other side has not reached, and the plane and position
/// checks then fail a pair that is not a disagreement about the world at all.
/// The table's row for a step and a landing puts the sample at which the
/// transition happens either side by one heartbeat, so the two sides may make
/// the same contact one sample apart, and every sample from there to the next
/// contact is then out of step by that one.
///
/// The events both sides made therefore cut the two recordings into segments,
/// and the samples inside a segment are paired by their offset from that
/// segment's own starting event rather than by their index. The head, up to the
/// first event either side has, is paired at its own indices, because both
/// recordings open on the same arrival and that is the one run the two sides are
/// certain to agree about the index of. A segment whose two sides differ in
/// length pairs only as far as the shorter one reaches, and the samples past
/// that have no pair and are named rather than read against a sample the other
/// side does not hold.
///
/// Every event both sides made cuts the segments, and not only the ones inside
/// the window. The window is the table's criterion for *one* thing - the sample
/// at which a transition happens - and `timing` judges that on both witnesses;
/// it is not a filter on which matched events may pair the samples around them.
/// Two runs of one course that reach the same piece at different samples have to
/// be read against each other from there on whatever the gap, or every sample
/// past it is refused by the phase gate and the comparison says nothing at all
/// about the part of the course the two runs did share. The gap is therefore
/// named in the alignment line whether or not it is inside the window, so a
/// reader can see which of the two an event is.
///
/// # Why the pairing does not move with the arguments
///
/// The rule before this one was the index everywhere except from a contact both
/// sides made inside the window onward, where the run after it was shifted by
/// the contact's offset. That shift ran one way only: it was read off the first
/// recording's transition and applied to the samples after it. A recording with
/// one extra observation in the middle therefore kept its own indices and paired
/// the other side's landed sample with an airborne one, and reversing the
/// arguments compared the two states the other way round and failed a landing
/// the table allows.
///
/// Every rule here names a minimum or a maximum of the two sides' own numbers
/// and never one side's, so one reading of it produces the same set of pairs
/// whichever recording was named first. The two sides' events are read in the
/// same order only where they took them in the same order, though, so the cut is
/// made twice - once reading them in the first recording's order and once in the
/// second's - and a sample is paired only where both cuts agree. Where the two
/// sides took their events in opposite orders that leaves the samples around the
/// crossing unpaired instead of paired one way in one order and the other way in
/// the other, and the events themselves are still reported by [`contacts`].
struct Alignment {
    /// `to[index]` is the index in the second recording that lines up with
    /// `index` of the first, or `None` where no sample of the second does.
    to: Vec<Option<usize>>,
    /// The events both sides made at samples that are not the same index, in the
    /// order [`pair_order`] reads them, which is the same order either way round.
    anchors: Vec<Anchor>,
}

impl Alignment {
    /// The pairing the two recordings' samples are read through, and the events
    /// both sides made that it was read off.
    fn of(
        pairs: &[Pair],
        moments_a: &[Moment],
        moments_b: &[Moment],
        lengths: (usize, usize),
    ) -> Alignment {
        let (a_len, b_len) = lengths;
        // The window is the table's own, read as samples of the recording.
        let window = usize::try_from(MOMENT_SAMPLES).unwrap_or(usize::MAX);
        // The events both sides made, as the pair of sample indices each side
        // reads the transition at and the class it went to. The class is the same
        // on both sides by construction, since [`Moment::key`] carries it and
        // only equal keys are matched.
        let mut matched: Vec<(usize, usize, Face)> = Vec::with_capacity(pairs.len());
        for (left, right) in pairs {
            if let (Some(left), Some(right)) = (*left, *right) {
                matched.push((moments_a[left].at, moments_b[right].at, moments_a[left].to));
            }
        }
        let anchors: Vec<Anchor> = matched
            .iter()
            .filter_map(|&(first, second, to)| {
                let gap = first.max(second) - first.min(second);
                // Every event the two sides made at different samples moves the
                // pairing, and the window decides only how the event itself is
                // judged, so all of them are named and told apart there.
                (gap != 0).then_some(Anchor {
                    inside: gap <= window,
                    first,
                    second,
                    gap,
                    to,
                })
            })
            .collect();
        // The same set of pairs read in each recording's own order of the events.
        let mut by_first: Vec<(usize, usize)> = matched
            .iter()
            .map(|&(first, second, _)| (first, second))
            .collect();
        by_first.sort_unstable();
        let mut by_second: Vec<(usize, usize)> = matched
            .iter()
            .map(|&(first, second, _)| (second, first))
            .collect();
        by_second.sort_unstable();
        let forward = segment(&by_first, lengths);
        let backward = segment(&by_second, (b_len, a_len));
        // A sample is paired only where both cuts agree on its partner, and a
        // sample either cut leaves alone is left alone. Every read of the pairing
        // - `planes`, `forced_landing`, `positions` and `phases` - indexes the
        // second recording's samples with it, so one that ran past the end would
        // index outside a file the parser had just accepted.
        let to: Vec<Option<usize>> = (0..a_len)
            .map(|index| match forward[index] {
                Some(partner) if backward.get(partner).copied().flatten() == Some(index) => {
                    Some(partner)
                }
                _ => None,
            })
            .collect();
        Alignment { to, anchors }
    }

    /// The sample of the second recording that lines up with `index` of the
    /// first, or `None` where no sample of the second does.
    fn partner(&self, index: usize) -> Option<usize> {
        self.to.get(index).copied().flatten()
    }

    /// What a line calls a sample of the first recording: its own number, and
    /// the other side's beside it wherever the pairing moved it, because a reader
    /// told only "sample 9" cannot see which sample of the second recording the
    /// line read against.
    fn label(&self, index: usize, side_b: &str) -> String {
        match self.partner(index) {
            Some(partner) if partner != index => {
                format!("{} - {side_b} at {}", index + 1, partner + 1)
            }
            _ => (index + 1).to_string(),
        }
    }

    /// One line naming the events the pairing was read off, pushed ahead of the
    /// measures it changes: a reader meeting "sample 8 - b (ferroan) at 14" in a
    /// line below has to be able to see why that sample was read against that
    /// one. Every event both sides made at samples that are not the same index is
    /// named, the ones inside the window and the ones wider than it alike, because
    /// every one of them moved the pairing and a line naming only the first would
    /// leave the rest of the shift with nothing behind it.
    fn note(&self, report: &mut Report, a: &Recording, b: &Recording) {
        if self.anchors.is_empty() {
            return;
        }
        let (side_a, side_b) = labels(a, b);
        // Borrowed and not owned: one report names each side in several lines,
        // and a `String` would move out of itself the first time one of them
        // read it.
        let (side_a, side_b) = (side_a.as_str(), side_b.as_str());
        // Each entry names the lower sample first whatever order the two
        // recordings went in, so reversing the arguments moves no number in this
        // line and only exchanges the two side names.
        let listed = self
            .anchors
            .iter()
            .map(|anchor| {
                let (low, high) = (
                    anchor.first.min(anchor.second),
                    anchor.first.max(anchor.second),
                );
                let (low_side, high_side) = if anchor.first <= anchor.second {
                    (side_a, side_b)
                } else {
                    (side_b, side_a)
                };
                format!(
                    "sample {} on {low_side} and sample {} on {high_side}, {} sample(s) apart, {} \
the one-heartbeat window; both changed to {}",
                    low + 1,
                    high + 1,
                    anchor.gap,
                    if anchor.inside {
                        "inside"
                    } else {
                        "wider than"
                    },
                    anchor.to.name()
                )
            })
            .collect::<Vec<String>>()
            .join("; ");
        report.push(
            Verdict::Print,
            "alignment",
            format!(
                "{} event(s) both sides made at samples that are not the same index: {listed}. \
The samples between two of them are read against the other side's by their offset from the event \
and not by their index, and only as far as the shorter of the two sides reaches, so a line below \
names the sample of the second recording it read against and a sample past that shorter end has \
no pair and is not judged; an event inside the window is the table's own criterion for the \
transition sample, against \"obstacle collision / a step and a landing\": the sample at which the \
transition happens either side by one heartbeat, and one wider than the window moves the pairing \
all the same and is judged on both witnesses by the contact lines below against the same row",
                self.anchors.len()
            ),
        );
    }
}

/// One reading of two recordings cut by the events both sides made, and the
/// pairing it produces.
///
/// `events` are the matched pairs as the two recordings' own sample indices, in
/// the order the first recording reads them, and `lengths` are the two
/// recordings' lengths. The returned vector has one slot per sample of the first
/// recording and holds the index of the sample of the second it lines up with.
///
/// Three rules and no fourth. The head, up to the first event, is paired at its
/// own indices. Each event is paired with the event it matched. And the samples
/// between two events are paired by their offset from the earlier one, as far as
/// the shorter of the two sides reaches. Every one of them names a minimum or a
/// maximum of the two sides' own numbers and never one side's, which is what
/// [`Alignment::of`] relies on when it cuts twice and keeps only the agreement.
fn segment(events: &[(usize, usize)], lengths: (usize, usize)) -> Vec<Option<usize>> {
    let (first_len, second_len) = lengths;
    let mut to: Vec<Option<usize>> = vec![None; first_len];
    // A sample the other recording does not hold has no pair rather than a wrapped
    // one or an index past that recording's end.
    let put = |to: &mut Vec<Option<usize>>, first: usize, second: usize| {
        if let Some(slot) = to.get_mut(first) {
            *slot = (second < second_len).then_some(second);
        }
    };
    let Some(&(head_first, head_second)) = events.first() else {
        // No event both sides made, so there is nothing to cut the two recordings
        // at and the index is the whole pairing.
        for index in 0..first_len.min(second_len) {
            put(&mut to, index, index);
        }
        return to;
    };
    for index in 0..head_first.min(head_second) {
        put(&mut to, index, index);
    }
    for (position, &(first, second)) in events.iter().enumerate() {
        put(&mut to, first, second);
        // The next event on each side, or the end of that recording for the last
        // one. The span is the shorter of the two gaps, so a segment pairs as far
        // as the shorter recording reaches and no further, and where the two sides
        // took their events in opposite orders the span is negative and nothing
        // inside the segment is paired.
        let (next_first, next_second) = events
            .get(position + 1)
            .copied()
            .unwrap_or((first_len, second_len));
        let span = next_first
            .saturating_sub(first)
            .min(next_second.saturating_sub(second));
        for offset in 1..span {
            put(&mut to, first + offset, second + offset);
        }
    }
    to
}

/// What kind of change an event is.
///
/// A recording carries no case label and no step verdict, so the kind is read off
/// the two samples directly around it and off nothing later: the next block
/// carried no plane, the next block carried a support of a class the previous one
/// did not have, or the two are the same flat support and the avatar moved up or
/// down between them by more than [`STEP_RISE_METRES`].
///
/// The four are the events a course can show, and they are derived one recording
/// at a time and without looking at the other one, so that an event either side
/// witnessed stands on its own whether or not the other side made it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Event {
    /// The avatar left its support: the block before carried a plane and the block
    /// after carried none.
    Airborne,
    /// The avatar met a support: the two blocks' classes differ and the one after
    /// carries a plane. [`Moment::to`] names the class.
    Contact,
    /// Flat support to flat support with the support elevation and the position Z
    /// both higher: the avatar stepped up.
    StepUp,
    /// The same pair lower: the avatar stepped down. No row of the table reaches a
    /// step down - its step row reads "step-up or no-step exact" - so the event is
    /// derived and reported and never failed on.
    StepDown,
}

impl Event {
    /// The order the report reads events in, which is the kind first and never a
    /// position in either side's list.
    fn rank(self) -> u8 {
        match self {
            Event::Airborne => 0,
            Event::Contact => 1,
            Event::StepUp => 2,
            Event::StepDown => 3,
        }
    }

    /// The word this kind carries in a line that names the event and not its
    /// destination.
    fn name(self) -> &'static str {
        match self {
            Event::Airborne => "left its support",
            Event::Contact => "met a support",
            Event::StepUp => "stepped up",
            Event::StepDown => "stepped down",
        }
    }
}

/// The rank of a surface class in a key, so a key can be ordered without `Face`
/// being `Ord`.
fn face_rank(face: Face) -> u8 {
    match face {
        Face::None => 0,
        Face::Ground => 1,
        Face::Ramp => 2,
        Face::Edge => 3,
        Face::Wall => 4,
        Face::Forced => 5,
    }
}

/// Which way a step between two flat supports goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StepKind {
    Up,
    Down,
}

/// The before and after state of a step, which the table's step row asks to have
/// recorded beside the window: "one heartbeat either side on the transition
/// sample, with the before and after state recorded".
#[derive(Clone, Copy)]
struct Step {
    /// The support elevation before and after.
    elevation: (f32, f32),
    /// The position Z before and after.
    height: (f32, f32),
}

/// What a comparison does with a difference: fails on it, reports it, or prints
/// it. Which of the three a difference earns is the table's decision and not
/// this module's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// A judged measure outside its envelope. Sets the exit code.
    Fail,
    /// A difference the table declines to judge. Never sets the exit code.
    Report,
    /// A measure with no envelope. Never sets the exit code.
    Print,
}

impl Verdict {
    fn word(&self) -> &'static str {
        match self {
            Verdict::Fail => "FAIL",
            Verdict::Report => "REPORT",
            Verdict::Print => "PRINT",
        }
    }
}

/// The whole comparison: the report's lines, the measure each judged line belongs
/// to, and the three counters.
pub(crate) struct Report {
    lines: Vec<String>,
    /// One entry per [`Report::push`], in the order they were pushed, and `None`
    /// for a note. The measure is carried beside the line and not parsed back out
    /// of it because the symmetry check compares the measures a report produced in
    /// both argument orders, and reading them back out of a formatted line would
    /// make that check depend on the padding.
    measures: Vec<Option<&'static str>>,
    failures: usize,
    reported: usize,
    printed: usize,
}

impl Report {
    fn push(&mut self, verdict: Verdict, measure: &'static str, detail: String) {
        match verdict {
            Verdict::Fail => self.failures += 1,
            Verdict::Report => self.reported += 1,
            Verdict::Print => self.printed += 1,
        }
        self.lines
            .push(format!("{:6} {measure:<13} {detail}", verdict.word()));
        self.measures.push(Some(measure));
    }

    fn note(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
        self.measures.push(None);
    }
}

/// `cargo xtask live compare-course <one recording> <the other>`.
///
/// Prints the report and exits 1 when any judged measure is outside its
/// envelope. A reported difference and a print never set the exit code, because
/// the table says neither is a failure.
pub(crate) fn run(first: &str, second: &str) -> ExitCode {
    let first = Path::new(first);
    let second = Path::new(second);
    match compare(first, second) {
        Ok(report) => {
            for line in &report.lines {
                println!("{line}");
            }
            if report.failures == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(error) => {
            eprintln!("live: {error}");
            ExitCode::from(2)
        }
    }
}

/// Read two recordings and judge them. The pure half: everything `run` prints
/// comes from this, and every test in this file drives it.
pub(crate) fn compare(first: &Path, second: &Path) -> Result<Report, String> {
    let a = read_recording(first)?;
    let b = read_recording(second)?;
    let mut report = Report {
        lines: Vec::new(),
        measures: Vec::new(),
        failures: 0,
        reported: 0,
        printed: 0,
    };
    header(&mut report, "a", &a);
    header(&mut report, "b", &b);
    report.note(String::new());

    if a.samples.is_empty() || b.samples.is_empty() {
        // The two are listed by their own path and not by the slot each file went
        // into, so exchanging the arguments produces one refusal and not a second
        // one. Every other refusal in this file names the single file that broke it
        // and is symmetric for that reason; this is the only one that describes the
        // pair, and it is the one that needs the rule written down. Sorting by path
        // is the convention the alignment print already follows when it canonicalises
        // each anchor to the lower sample first, so a line below reads the same in
        // either order and only the two files exchange.
        //
        // Both counts are given and in the header's own words, because the two are
        // not the same number: `rows` is what the file wrote and `samples judged`
        // is what survived [`distinct`], so a recording whose rows are all the same
        // carries four rows and one sample, and a refusal stating only the second
        // would read as though the file were corrupt.
        let mut pair = [
            (a.path.as_str(), a.rows, a.samples.len()),
            (b.path.as_str(), b.rows, b.samples.len()),
        ];
        pair.sort_unstable();
        return Err(format!(
            "{} carries {} rows and {} samples judged, and {} carries {} rows and {} samples \
             judged; a comparison needs one from each",
            pair[0].0, pair[0].1, pair[0].2, pair[1].0, pair[1].1, pair[1].2
        ));
    }
    if a.samples.len() != b.samples.len() {
        report.push(
            Verdict::Report,
            "recording",
            format!(
                "the two recordings hold {} and {} samples, so from sample {} onward one side \
has no pair and the sample is not judged",
                a.samples.len(),
                b.samples.len(),
                // Samples are counted from one in every line of the report, and
                // `min` is how many do have a pair.
                a.samples.len().min(b.samples.len()) + 1
            ),
        );
    }

    arrival(&mut report, &a, &b);
    // The events are read once here and not again inside `contacts`: the offset a
    // matched event puts between the two recordings is what `planes`, `positions`
    // and `phases` have to read their samples through, and a second scan of both
    // files to find the same events out would only be a chance for the two reads
    // to disagree.
    let moments_a = moments(&a.samples);
    let moments_b = moments(&b.samples);
    let pairs = pair_events(&moments_a, &moments_b);
    let alignment = Alignment::of(
        &pairs,
        &moments_a,
        &moments_b,
        (a.samples.len(), b.samples.len()),
    );
    alignment.note(&mut report, &a, &b);
    planes(&mut report, &a, &b, &alignment);
    positions(&mut report, &a, &b, &alignment);
    phases(&mut report, &a, &b, &alignment);
    contacts(&mut report, &a, &b, &moments_a, &moments_b, &pairs);
    coverage(&mut report, &a, &b);

    report.note(String::new());
    report.note(format!(
        "verdict: {} - {} failures, {} reported differences, {} printed",
        if report.failures == 0 { "green" } else { "red" },
        report.failures,
        report.reported,
        report.printed
    ));
    Ok(report)
}

fn header(report: &mut Report, which: &str, recording: &Recording) {
    report.note(format!(
        "{which}: {}  side {}  region {}  {} rows, {} samples judged, {} repeated dropped, {} \
dropped by the watcher",
        recording.path,
        recording.side,
        recording.region.as_deref().unwrap_or("not stated"),
        recording.rows,
        recording.samples.len(),
        recording.repeated,
        recording.dropped
    ));
}

/// The two sides as a finding names them: the slot and the file's own `side`,
/// because two recordings of the same server are otherwise indistinguishable
/// once they are side by side in one line.
fn labels(a: &Recording, b: &Recording) -> (String, String) {
    (format!("a ({})", a.side), format!("b ({})", b.side))
}

/// The arrival pose: the first sample of each recording, compared exactly on all
/// three axes.
fn arrival(report: &mut Report, a: &Recording, b: &Recording) {
    let (side_a, side_b) = labels(a, b);
    // Borrowed and not owned: one report names each side in several lines, and a
    // `String` would move out of itself the first time one of them read it.
    let (side_a, side_b) = (side_a.as_str(), side_b.as_str());
    let (first, second) = (&a.samples[0], &b.samples[0]);
    let axes = ["x", "y", "z"];
    let mut off = Vec::new();
    for (axis, (left, right)) in axes
        .iter()
        .zip(first.position.iter().zip(second.position.iter()))
    {
        if left != right {
            off.push(format!(
                "{axis} {} against {} ({:.4} m)",
                format_metres(*left),
                format_metres(*right),
                (left - right).abs()
            ));
        }
    }
    if off.is_empty() {
        report.push(
            Verdict::Print,
            "arrival",
            format!(
                "exact on all three axes: {} {} {} on both sides, against {ARRIVAL_LINE}",
                format_metres(first.position[0]),
                format_metres(first.position[1]),
                format_metres(first.position[2])
            ),
        );
    } else {
        report.push(
            Verdict::Fail,
            "position",
            format!(
                "sample 1, the arrival pose, is off on {}; side {} rezzed at {} and side {} at \
{}, {} and {} ms; the arrival is compared exactly on all three axes, against {ARRIVAL_LINE}",
                off.join(", and "),
                side_a,
                join_position(first.position),
                side_b,
                join_position(second.position),
                first.at_ms,
                second.at_ms
            ),
        );
    }
    let (run_a, run_b) = (a.opening_run, b.opening_run);
    report.push(
        Verdict::Print,
        "arrival",
        format!(
            "the recording opens on {} row(s) of the same block on side {} ({} ms) and {} on \
side {} ({} ms), and the repeats among them carry nothing new and are not judged twice",
            run_a, side_a, first.at_ms, run_b, side_b, second.at_ms
        ),
    );
}

/// The collision plane, on every paired sample: the normal within one degree,
/// the depth within a millimetre and the walkable verdict exact.
///
/// The pairing is the `Alignment`'s and not the two recordings' own indices, so
/// a sample is not read against one the other side had not reached yet, and the
/// two are read against each other only where they were in the same phase.
fn planes(report: &mut Report, a: &Recording, b: &Recording, alignment: &Alignment) {
    let (side_a, side_b) = labels(a, b);
    // Borrowed and not owned: one report names each side in several lines, and a
    // `String` would move out of itself the first time one of them read it.
    let (side_a, side_b) = (side_a.as_str(), side_b.as_str());
    for (index, left) in a.samples.iter().enumerate() {
        let Some(partner) = alignment.partner(index) else {
            continue;
        };
        let right = &b.samples[partner];
        // The two sides are read against each other only where they were in the
        // same phase. An airborne sample on one side and a landed one on the other
        // carry a plane for different states of the avatar, and comparing them put
        // one side's "no plane computed" against the other's "flat ground" and
        // failed the landing - a failure that reversed with the arguments, because
        // which sample held which state depended on which file was named first.
        // `phases` says where the two sides were in different phases, so nothing
        // is lost by not reading them against each other here.
        if left.face != right.face {
            continue;
        }
        let sample = alignment.label(index, side_b);
        // Q909's sixth item. A support at a tilt neither band holds is a contact
        // with an edge of a face and not with the face, which is what the table's
        // own plane row excludes with its "away from edges": there is no row to
        // judge it against, so the line says so beside the sample's own numbers and
        // the pair is left. Nothing below reads an edge, and `coverage` counts one
        // and marks it unjudged and not passed. A run whose samples were all edges
        // is still **green**: `run` gates the exit code on `failures` alone and a
        // print never adds one, so the coverage section is where a reader looks and
        // not the exit code.
        if left.face == Face::Edge {
            report.push(
                Verdict::Print,
                "collision plane",
                format!(
                    "sample {sample} is an edge, not judged: side {} carries a support at {} off \
up and side {} at {}, and the course rezzes no face at either, so the table's \"away from edges\" \
excludes the pair and no row of the plane measures it",
                    side_a,
                    tilt_word(left.plane.tilt_degrees()),
                    side_b,
                    tilt_word(right.plane.tilt_degrees())
                ),
            );
            continue;
        }
        match (left.plane.measured(), right.plane.measured()) {
            (None, None) => {}
            (Some((normal_a, height_a)), Some((normal_b, height_b))) => {
                // A forced landing names no surface, so no slope belongs to it and
                // no angle may be read off one. Its meaningful fields are the
                // height term, compared here, and the position, which `positions`
                // judges under the walking row.
                if is_forced_landing(&left.plane) || is_forced_landing(&right.plane) {
                    forced_landing(report, a, b, index, alignment, height_a, height_b);
                    continue;
                }
                let degrees = normal_degrees(normal_a, normal_b);
                // Whether this sample has already failed on some measure, so the
                // bytes note below cannot claim the sample is inside its
                // envelopes when a line above has just failed it.
                let mut failed = degrees.is_some_and(|degrees| degrees > PLANE_DEGREES);
                match degrees {
                    Some(degrees) if degrees > PLANE_DEGREES => report.push(
                        Verdict::Fail,
                        "collision plane",
                        format!(
                            "sample {sample}, side {} normal is {:.3} degrees from side {}'s \
({:.6},{:.6},{:.6} against {:.6},{:.6},{:.6}); against \"collision plane / all six\": the \
normal within 1 degree on an isolated flat face, away from edges",
                            side_a,
                            degrees,
                            side_b,
                            normal_a[0],
                            normal_a[1],
                            normal_a[2],
                            normal_b[0],
                            normal_b[1],
                            normal_b[2]
                        ),
                    ),
                    // A zero vector has no direction, so there is no angle between
                    // two of them and the table's one degree cannot be read off
                    // one. This is not the pin's forced landing, which is
                    // separated out above; it is a block whose plane is a zero
                    // vector with a zero height term, and the report says that
                    // rather than inventing an angle for it.
                    None => report.push(
                        Verdict::Report,
                        "collision plane",
                        format!(
                            "sample {sample}: side {} carries {} and side {} carries {}, so there \
is no angle to compare; the table's one degree is a band between two directions and a zero \
normal has none",
                            side_a,
                            direction_word(normal_a),
                            side_b,
                            direction_word(normal_b)
                        ),
                    ),
                    _ => {}
                }
                let (depth_a, depth_b) = (left.depth(), right.depth());
                if let (Some(depth_a), Some(depth_b)) = (depth_a, depth_b) {
                    let off = (depth_a - depth_b).abs();
                    if off > DEPTH_METRES {
                        failed = true;
                        report.push(
                            Verdict::Fail,
                            "collision plane",
                            format!(
                                "sample {sample}, side {} sits {:.4} m from the surface side {} \
does ({depth_a:.6} m against {depth_b:.6} m, off by {off:.6} m); against \"collision plane / \
all six\": the plane's height term within 1 mm of the surface it rests on",
                                side_a, off, side_b
                            ),
                        );
                    }
                }
                match (left.plane.walkable(), right.plane.walkable()) {
                    (Some(walk_a), Some(walk_b)) if walk_a != walk_b => {
                        failed = true;
                        report.push(
                            Verdict::Fail,
                            "collision plane",
                            format!(
                                "sample {sample}: side {} reads the plane {} and side {} reads \
it {}, a slope of {:.3} degrees against {:.3}; against \"collision plane / all six\": walkable \
or unwalkable exact, and \"collision plane / a ramp and a wall\": the slope verdict exact \
against `MaxSlopeAngle`",
                                side_a,
                                verdict_word(walk_a),
                                side_b,
                                verdict_word(walk_b),
                                left.plane.tilt_degrees().unwrap_or_default(),
                                right.plane.tilt_degrees().unwrap_or_default()
                            ),
                        );
                    }
                    _ => {}
                }
                if left.plane.raw() != right.plane.raw() && !failed {
                    report.push(
                        Verdict::Report,
                        "collision plane",
                        format!(
                            "sample {sample}: the two sides' bytes differ - {} against {} - with \
the normal, the depth and the verdict all inside their envelopes, and the table sets no \
byte-exactness for the plane",
                            hex(&left.plane.raw()),
                            hex(&right.plane.raw())
                        ),
                    );
                }
            }
            // Not reachable on the current classes: `Face::None` is exactly the
            // case where a plane reports no measurement, so two samples the phase
            // gate above put in the same class carry the same measuredness. It is
            // reported rather than dropped, so that a class added later cannot make
            // this line silent by falling into the arm above.
            _ => report.push(
                Verdict::Report,
                "collision plane",
                format!(
                    "sample {sample}: side {} carries {} and side {} carries {}, and the two are \
in the same surface class, so the gate above let them here; the table sets no row for two \
samples of one class that disagree about whether a plane was measured at all",
                    side_a,
                    presence_word(left),
                    side_b,
                    presence_word(right)
                ),
            ),
        }
    }
}

/// What one side's plane is called in the line that says the two sides disagree
/// about whether a plane was computed at all.
///
/// The face's own name and not "a plane": a forced landing and a flat support are
/// both a plane, and a reader told only that one side carries "a plane" has to
/// decode the column to find out which state the two sides were in.
fn presence_word(sample: &Sample) -> &'static str {
    if sample.plane.is_none() {
        "no plane computed"
    } else {
        sample.face.name()
    }
}

/// One sample on which at least one side carries the pin's forced landing.
///
/// The state is preserved and its meaningful fields are compared, and no surface
/// angle is assigned to it: the pin's own comment says `StopFlying` lands the
/// avatar regardless of the actual situation, so a slope is not a property of the
/// block. The height term is what the pin computes from the Z it raised the
/// avatar to, and the position is judged in `positions`.
///
/// The table has no case for a state the server put the avatar in rather than a
/// surface it landed on, so a difference here is reported and never failed.
fn forced_landing(
    report: &mut Report,
    a: &Recording,
    b: &Recording,
    index: usize,
    alignment: &Alignment,
    height_a: f32,
    height_b: f32,
) {
    let (side_a, side_b) = labels(a, b);
    // Borrowed and not owned: one report names each side in several lines, and a
    // `String` would move out of itself the first time one of them read it.
    let (side_a, side_b) = (side_a.as_str(), side_b.as_str());
    // The caller only reaches this on a sample that has a partner, and the
    // pairing is the alignment's, so the two sides are not read at one index.
    let Some(partner) = alignment.partner(index) else {
        return;
    };
    let sample = alignment.label(index, side_b);
    let (left, right) = (&a.samples[index], &b.samples[partner]);
    let (forced_a, forced_b) = (
        is_forced_landing(&left.plane),
        is_forced_landing(&right.plane),
    );
    let (verdict, detail) = match (forced_a, forced_b) {
        (true, true) if left.plane.raw() == right.plane.raw() => (
            Verdict::Print,
            format!(
                "sample {sample}: both sides carry a forced landing at a height term of \
{height_a:.6} m: the pin's `StopFlying` plane, a zero normal and the Z the avatar had before the \
raise, which names no surface, so no slope and no angle are read off it"
            ),
        ),
        (true, true) => (
            Verdict::Report,
            format!(
                "sample {sample}: both sides carry a forced landing and the height terms differ, \
{height_a:.6} m against {height_b:.6} m, {} apart; the pin computes the term from the Z it \
raised the avatar to, so the difference is a difference in where the two servers put it",
                (height_a - height_b).abs()
            ),
        ),
        _ => (
            Verdict::Report,
            format!(
                "sample {sample}: side {} carries {} and side {} carries {}, so one side was \
raised by the server and the other was not, and the two are not the same kind of state",
                side_a,
                if forced_a {
                    "a forced landing"
                } else {
                    left.face.name()
                },
                side_b,
                if forced_b {
                    "a forced landing"
                } else {
                    right.face.name()
                },
            ),
        ),
    };
    report.push(
        verdict,
        "collision plane",
        format!(
            "{detail}; against no row of the table, which carries no case for a state the server \
put the avatar in rather than a surface it landed on"
        ),
    );
}

/// How one normal is named when there is no angle to take between two of them.
fn direction_word(normal: [f32; 3]) -> &'static str {
    if normal == [0.0; 3] {
        "a zero normal, which has no direction"
    } else {
        "a normal with a direction"
    }
}

/// A plane's tilt as the report prints it, or the word for a plane that carries none.
///
/// Total on purpose. [`reported_face`] reaches [`Face::Edge`] only through a plane
/// that reported a tilt, so the `None` arm is unreachable from a caller that has
/// already read the class - and a comparator that panics on an unreachable is worse
/// than one that prints the word, because the whole point of the edge line is to
/// leave the recording readable.
fn tilt_word(tilt: Option<f32>) -> String {
    match tilt {
        Some(degrees) => format!("{degrees:.3} degrees"),
        None => "no plane".to_string(),
    }
}

/// Position with Z, on every paired sample, against the row the sample's own
/// face puts it in.
///
/// The pairing is the `Alignment`'s and not the two recordings' own
/// indices, for the reason `planes` gives.
fn positions(report: &mut Report, a: &Recording, b: &Recording, alignment: &Alignment) {
    let (side_a, side_b) = labels(a, b);
    // Borrowed and not owned: one report names each side in several lines, and a
    // `String` would move out of itself the first time one of them read it.
    let (side_a, side_b) = (side_a.as_str(), side_b.as_str());
    for (index, left) in a.samples.iter().enumerate().skip(1) {
        let Some(partner) = alignment.partner(index) else {
            continue;
        };
        let right = &b.samples[partner];
        let face_a = left.face;
        // The gate `planes` applies, for the same reason and in the same words: a
        // pose is read against the other side's pose only where the two sides were
        // in the same phase, and never an airborne sample against a landed one.
        if face_a != right.face {
            continue;
        }
        let sample = alignment.label(index, side_b);
        let off = distance(&left.position, &right.position);
        // The arrival is judged exactly above, and sample 1 is the first one the
        // input script could have moved.
        if face_a == Face::None {
            if off > PER_SAMPLE_METRES {
                report.push(
                    Verdict::Fail,
                    "position",
                    format!(
                        "sample {sample}: side {} is at {} and side {} at {}, {:.4} m apart, on \
a sample whose plane is {} on both sides; against \"feet height / walking\": 1 mm of position \
per sample on the samples that are not in contact",
                        side_a,
                        join_position(left.position),
                        side_b,
                        join_position(right.position),
                        off,
                        face_a.name()
                    ),
                );
            }
            continue;
        }
        // The pin's forced landing is not a contact with a surface: `StopFlying`
        // raised the avatar and attached a plane that names nothing, so the depth
        // against a support is meaningless and the position is judged under the
        // walking row, exactly as an airborne sample's is.
        if face_a == Face::Forced {
            if off > PER_SAMPLE_METRES {
                report.push(
                    Verdict::Fail,
                    "position",
                    format!(
                        "sample {sample}: side {} is at {} and side {} at {}, {:.4} m apart, and \
{} on both sides is a state the server put the avatar in rather than a surface it landed on; \
against \"feet height / walking\": 1 mm of position per sample on the samples that are not in \
contact",
                        side_a,
                        join_position(left.position),
                        side_b,
                        join_position(right.position),
                        off,
                        face_a.name()
                    ),
                );
            }
            continue;
        }
        if face_a == Face::Wall {
            report.push(
                Verdict::Report,
                "position",
                format!(
                    "sample {sample}: side {} is at {} and side {} at {}, {:.4} m apart, on a \
sample whose plane is {}; against \"feet height / a wall\": not a feet measure, the avatar \
stays on the ground it started from and a vertical face is a contact and not a support",
                    side_a,
                    join_position(left.position),
                    side_b,
                    join_position(right.position),
                    off,
                    face_a.name()
                ),
            );
            continue;
        }
        // Q909's sixth item, on the second measure. An edge is scoped out of every
        // row the table has - both feet rows end in "away from edges" - so the pair
        // is printed with its own distance and not judged: a difference here is
        // evidence for the cause hunt and not a failure, and a small one is not a
        // pass either.
        if face_a == Face::Edge {
            report.push(
                Verdict::Print,
                "position",
                format!(
                    "sample {sample} is an edge, not judged: side {} is at {} and side {} at {}, \
{:.4} m apart, on a support whose tilt the course rezzes no face at, so neither the distance nor \
its smallness decides anything",
                    side_a,
                    join_position(left.position),
                    side_b,
                    join_position(right.position),
                    off
                ),
            );
            continue;
        }
        // The gate above has already put both sides on the same kind of support, so
        // the feet measure is the depth against that face and not the position along
        // it: the table's 1 mm per sample belongs to the samples that are not in
        // contact, and these are.
        if let (Some(depth_a), Some(depth_b)) = (left.depth(), right.depth()) {
            let off = (depth_a - depth_b).abs();
            if off > DEPTH_METRES {
                report.push(
                    Verdict::Fail,
                    "position",
                    format!(
                        "sample {sample}, side {} is {:.4} m above its support and side {} is \
{:.4} m above its own, off by {off:.6} m on {}; against \"feet height / standing\": at \
most 1 mm of depth against an isolated flat face, away from edges",
                        side_a,
                        depth_a,
                        side_b,
                        depth_b,
                        face_a.name()
                    ),
                );
            }
        }
        if off > PER_SAMPLE_METRES {
            report.push(
                Verdict::Report,
                "position",
                format!(
                    "sample {sample}: side {} is at {} and side {} at {}, {:.4} m apart, both in \
contact on {}; against \"feet height / walking\": the 1 mm of position per sample is scoped to \
the samples that are not in contact, so this difference is reported, and the verdict on a \
sample in contact rests on the depth each side sits above its own support, under \"collision \
plane / all six\"",
                    side_a,
                    join_position(left.position),
                    side_b,
                    join_position(right.position),
                    off,
                    face_a.name()
                ),
            );
        }
    }
}

/// Where the two sides were in a different phase, said once per pair of classes
/// and not sample by sample.
///
/// `planes` and `positions` read a sample against the other side's only where the
/// two were in the same phase, so the samples that are *not* read against each
/// other are named here rather than left for a reader to infer from their absence.
/// A run in which one side was airborne while the other had already landed is a
/// difference between the two servers, and Q153d's table sets no row for it: every
/// row is about what one side does with its own plane or its own contact, and none
/// is about two sides being in a different state at the same sample. So this is a
/// reported difference and not a failure, and the events each side made alone are
/// said by side in `contacts` beside it.
fn phases(report: &mut Report, a: &Recording, b: &Recording, alignment: &Alignment) {
    /// One pair of classes the two sides were in at the same sample, and how
    /// often and over which span of samples.
    struct Apart {
        on_a: Face,
        on_b: Face,
        count: usize,
        first: usize,
        last: usize,
    }
    let (side_a, side_b) = labels(a, b);
    // Borrowed and not owned: one report names each side in several lines, and a
    // `String` would move out of itself the first time one of them read it.
    let (side_a, side_b) = (side_a.as_str(), side_b.as_str());
    // Bounded by the number of pairs of classes the five faces make, which is
    // twenty-five and not by the number of samples, so the report a run produces
    // does not grow with the file it read.
    let mut apart: Vec<Apart> = Vec::new();
    let mut paired = 0usize;
    for (index, left) in a.samples.iter().enumerate() {
        let Some(partner) = alignment.partner(index) else {
            continue;
        };
        paired += 1;
        let (face_a, face_b) = (left.face, b.samples[partner].face);
        if face_a == face_b {
            continue;
        }
        match apart
            .iter_mut()
            .find(|seen| seen.on_a == face_a && seen.on_b == face_b)
        {
            Some(seen) => {
                seen.count += 1;
                seen.last = index;
            }
            None => apart.push(Apart {
                on_a: face_a,
                on_b: face_b,
                count: 1,
                first: index,
                last: index,
            }),
        }
    }
    if apart.is_empty() {
        return;
    }
    let listed = apart
        .iter()
        .map(|seen| {
            let span = if seen.first == seen.last {
                format!("sample {}", seen.first + 1)
            } else {
                format!("samples {} to {}", seen.first + 1, seen.last + 1)
            };
            format!(
                "side {} on {} and side {} on {} for {} of them, at {}",
                side_a,
                seen.on_a.name(),
                side_b,
                seen.on_b.name(),
                seen.count,
                span
            )
        })
        .collect::<Vec<String>>()
        .join("; ");
    let total: usize = apart.iter().map(|seen| seen.count).sum();
    report.push(
        Verdict::Report,
        "phase",
        format!(
            "{total} paired sample(s) of {paired} are in a different phase on the two sides, and \
no plane or pose is read against the other side's on any of them: {listed}; against no row of \
the table, which sets a row for what one side does with its own plane and not for two sides \
being in a different state at the same sample, so this is reported and not failed"
        ),
    );
}

/// The moment of each event: every event inside one recording, paired like for
/// like between the two, and the ones a side made alone said by side.
///
/// The events and their pairing are read in `compare` and passed in, because the
/// offset a matched event puts between the two recordings is also what `planes`
/// and `positions` read their samples through.
fn contacts(
    report: &mut Report,
    a: &Recording,
    b: &Recording,
    moments_a: &[Moment],
    moments_b: &[Moment],
    pairs: &[Pair],
) {
    let (side_a, side_b) = labels(a, b);
    // Borrowed and not owned: one report names each side in several lines, and a
    // `String` would move out of itself the first time one of them read it.
    let (side_a, side_b) = (side_a.as_str(), side_b.as_str());
    // The contact each recording opens on. On this course that is the arrival's
    // own ground, which is what the table calls standing, and the table has no
    // contact-moment row for it: Q830's first gap.
    for (which, recording) in [("a", a), ("b", b)] {
        let opening = &recording.samples[0];
        report.push(
            Verdict::Print,
            "contact moment",
            format!(
                "side {which} opens the recording on {} at sample 1 ({} ms); against no \
row of the table, which is Q830's first gap: the contact moment while standing and on a ramp \
has no envelope, so it is printed and never judged",
                opening.face.name(),
                opening.at_ms
            ),
        );
    }
    // The pairing read once, and the clock witness of each matched transition read
    // off it: a landing's interval is taken from the takeoff the same pairing
    // matched, so the two readings have to come from one pass and not from a second
    // opinion of which event belongs to which.
    let events = Events::of(moments_a, moments_b, pairs);
    for &(left, right) in pairs {
        match (left, right) {
            (Some(left_index), Some(right_index)) => {
                let clock = events.clock(a, b, left_index, right_index);
                judge_moment(
                    report,
                    a,
                    b,
                    &moments_a[left_index],
                    &moments_b[right_index],
                    clock,
                );
            }
            // An event one side made alone has no row that can judge it, because
            // the table's rows are about two sides meeting the same piece; an
            // unmatched step-up is the one exception, since its row says the
            // verdict is exact and one side taking the course's step while the
            // other holds the ground below it breaks it. Which of the two a line
            // is, and the state that goes with it, is `unmatched_tail`'s decision
            // and not this loop's.
            (Some(left_index), None) => {
                let left = &moments_a[left_index];
                report.push(
                    if left.event == Event::StepUp {
                        Verdict::Fail
                    } else {
                        Verdict::Report
                    },
                    "contact moment",
                    format!(
                        "moment: side {} changes to {} at sample {} ({} ms) and side {} \
has no such change{}",
                        side_a,
                        left.to.name(),
                        left.at + 1,
                        left.at_ms,
                        side_b,
                        unmatched_tail(left, side_b)
                    ),
                );
            }
            (None, Some(right_index)) => {
                let right = &moments_b[right_index];
                report.push(
                    if right.event == Event::StepUp {
                        Verdict::Fail
                    } else {
                        Verdict::Report
                    },
                    "contact moment",
                    format!(
                        "moment: side {} changes to {} at sample {} ({} ms) and side {} \
has no such change{}",
                        side_b,
                        right.to.name(),
                        right.at + 1,
                        right.at_ms,
                        side_a,
                        unmatched_tail(right, side_a)
                    ),
                );
            }
            (None, None) => {}
        }
    }
}

/// Which of the table's rows the two recordings had anything to judge.
///
/// The course passes on one metre of travel and its nearest piece's near face is
/// 2.0 m down the walk line, so a run may meet no geometry at all. An empty
/// section is not a passing one: this says which rows a recording exercised, and
/// marks the ones it did not as unjudged rather than letting the silence read as
/// green.
fn coverage(report: &mut Report, a: &Recording, b: &Recording) {
    for face in [
        Face::Ground,
        Face::Ramp,
        Face::Edge,
        Face::Wall,
        Face::Forced,
        Face::None,
    ] {
        let on = |recording: &Recording| {
            recording
                .samples
                .iter()
                .filter(|sample| sample.face == face)
                .count()
        };
        let (left, right) = (on(a), on(b));
        report.push(
            Verdict::Print,
            "coverage",
            format!(
                "{}: {} sample(s) on side a and {} on side b, against {}",
                face.name(),
                left,
                right,
                rows(face)
            ),
        );
        if left == 0 && right == 0 {
            report.push(
                Verdict::Print,
                "coverage",
                format!(
                    "{}: neither recording carries a sample on this face, so those rows are \
unjudged here and not passed",
                    face.name()
                ),
            );
        }
    }
    // Q909's sixth item, on the readout rather than the judgement. Every support the
    // tilt puts outside both bands and the geometry leaves there is an edge, and each
    // one is named beside its number on both sides: the count above says how many
    // there were and this says what they were, which is the list a cause hunt starts
    // from. Q834 needed the same readout for the ramp class, which its classifier
    // filled with every walkable support above 7.5 degrees and so held five on one leg
    // at tilts the course rezzes no face at (`docs/found/Q834.md` 55); the bands now
    // define the classes, so no support can be in the ramp class at another pitch and
    // the readout moved to the class that actually holds them.
    let mut edges = Vec::new();
    for (which, recording) in [("a", a), ("b", b)] {
        for (index, sample) in recording.samples.iter().enumerate() {
            if sample.face != Face::Edge {
                continue;
            }
            edges.push(format!(
                "side {which} sample {} at {}",
                index + 1,
                tilt_word(sample.plane.tilt_degrees())
            ));
        }
    }
    if !edges.is_empty() {
        report.push(
            Verdict::Print,
            "coverage",
            format!(
                "{} walkable support(s) sit at a tilt the course rezzes no face at - {} - and each \
is an edge, not judged, against no row of the table and passed by none",
                edges.len(),
                edges.join(", ")
            ),
        );
    }
    // Q909's first FIX, on the same readout and in the opposite direction: a support
    // the tilt put outside both bands and the course's geometry put back on the ground
    // it stands on. It is named because it is now judged, and a reader who meets a
    // flat-ground line at a tilt the course rezzes no face at has to be told which of
    // the two readings settled it and what the support elevation was measured against -
    // the same reason the edges above are named beside their numbers and not only
    // counted, and the same reason the exemption Q153d proposed is printed rather than
    // passed (`docs/found/Q153d.md` 155).
    let mut refuted = Vec::new();
    for (which, recording) in [("a", a), ("b", b)] {
        let Some(ground) = recording.ground else {
            continue;
        };
        for (index, sample) in recording.samples.iter().enumerate() {
            let Some(elevation) = sample.support_elevation() else {
                continue;
            };
            if sample.refuted != Some(Refuted::Ground) {
                continue;
            }
            let off = (elevation - ground).abs();
            refuted.push(format!(
                "side {which} sample {} at {} on a support {elevation:.4} m, {off:.4} m from the \
{ground:.4} m the ground stands at on this side",
                index + 1,
                tilt_word(sample.plane.tilt_degrees())
            ));
        }
    }
    if !refuted.is_empty() {
        report.push(
            Verdict::Print,
            "coverage",
            format!(
                "{} support(s) carry a tilt outside both bands and sit within {GROUND_FACE_METRES:.3} \
m of the ground their own recording's arrival reports - {} - so the course rezzes that ground flat \
and the tilt is a difference on a flat face: each is flat ground, judged by the plane row, and \
none is exempted as an edge",
                refuted.len(),
                refuted.join(", ")
            ),
        );
    }
    // The re-review's first FIX, on the same readout and beside the first's: the
    // ground's band is the platform's and reaches no other face, and the course
    // rezzes five more flat tops above it. A candidate whose point sits strictly
    // inside one of those footprints in the recording's own walk frame and whose
    // support sits at the face's own elevation is taken back the same way and for
    // the same reason - a difference on a flat face and not a contact with an edge
    // of one - and it is named beside the sample's numbers with both elevations and
    // the face's own name, for the reason the first's is.
    let mut faces = Vec::new();
    for (which, recording) in [("a", a), ("b", b)] {
        let Some(ground) = recording.ground else {
            continue;
        };
        for (index, sample) in recording.samples.iter().enumerate() {
            let Some(elevation) = sample.support_elevation() else {
                continue;
            };
            let Some(Refuted::Face { name, rise }) = sample.refuted else {
                continue;
            };
            let top = ground + rise;
            let off = (elevation - top).abs();
            faces.push(format!(
                "side {which} sample {} at {} on a support {elevation:.4} m, {off:.4} m from \
the {name}'s own top at {top:.4} m, the face the course rezzes {rise:.4} m above the {ground:.4} \
m the ground stands at on this side",
                index + 1,
                tilt_word(sample.plane.tilt_degrees())
            ));
        }
    }
    if !faces.is_empty() {
        report.push(
            Verdict::Print,
            "coverage",
            format!(
                "{} support(s) carry a tilt outside both bands and sit on one of the flat faces \
the course rezzes above the ground - {} - so the tilt is a difference on a flat one and not a \
contact with an edge of one: each is flat ground, judged by the plane row, and none is exempted \
as an edge",
                faces.len(),
                faces.join(", ")
            ),
        );
    }
    // Naming a row a face reaches would otherwise read as though the run judged
    // it. A pose-samples file carries a stamp, three position floats and sixteen
    // plane bytes and nothing a collision was had *with*, so what the file cannot
    // witness is said outright rather than left to a reader to infer from its
    // columns - and what it can witness once the elevation under each position is
    // read is said with it, so the step-up verdict is not left unclaimed either.
    report.push(
        Verdict::Print,
        "coverage",
        "a pose-samples file carries a stamp, three position floats and sixteen plane bytes \
and no collider, no recipient, no contact point and no support class the server itself \
reported, so of \"obstacle collision\" the file witnesses the sample at which the transition \
happens and, read as the support elevation under each position, the class the plane bytes put \
the sample in and the step-up or step-down or no-step verdict on the pair of samples beside it \
and off no later one; the recipient, the collider and the contact point are unjudged because no \
column here carries them; and \"feet height / walking\"'s 2 percent on steady horizontal speed \
is a speed and not a per-sample difference, so it is unjudged here too"
            .to_string(),
    );
}

/// The rows of Q153d's table a surface class reaches.
fn rows(face: Face) -> &'static str {
    match face {
        Face::Ground => {
            "\"feet height / standing\" and \"feet height / walking\", \"collision plane / all \
six\", \"obstacle collision / all six\""
        }
        Face::Ramp => {
            "\"feet height / a ramp\", \"collision plane / a ramp and a wall\"; the contact \
moment on a ramp has no row, which is Q830's first gap"
        }
        Face::Edge => {
            "no row: both feet rows end in \"away from edges\" and the plane row's millimetre is \
scoped the same way, so an edge contact is printed with its tilt and not judged, and neither its \
difference from the other side nor its agreement passes"
        }
        Face::Wall => {
            "\"feet height / a wall\", \"collision plane / a ramp and a wall\", \"obstacle \
collision / a wall\""
        }
        // A forced landing is a state the server put the avatar in and not a
        // surface it landed on, so no contact row reaches it either. The walking
        // row's per-sample millimetre is the one line that comes near it, and it
        // is the line the `positions` half judges it under.
        Face::Forced => {
            "no row: a forced landing names no surface, so the only line that reaches it is \
\"feet height / walking\"'s 1 mm of position per sample, and the pin's height term is compared \
between the sides without an envelope of its own"
        }
        // A sample with no plane computed is not a contact, so no contact row
        // reaches it; the walking row's per-sample millimetre is the one line
        // that does, and it is the line the `positions` half judges it under.
        Face::None => {
            "no row: a sample with no plane computed is not a contact, and the only line that \
reaches it is \"feet height / walking\"'s 1 mm of position per sample"
        }
    }
}

/// What the two witnesses of a matched transition's timing say about it.
///
/// The table's row reads "the sample at which the transition happens either side
/// by one heartbeat", and a recording carries two clocks for that one event: the
/// sample index and the stamp. They are not the same witness. The index counts
/// blocks the two servers sent, so it counts the same thing on both sides; the
/// stamp is when this watching circuit recorded a block
/// (`tools/bot/src/scenario/observer.rs` 217), so it measures one client's
/// arrival and not the two servers' agreement, and on a real recording it both
/// repeats exactly and gaps by hundreds of milliseconds.
enum Timing {
    /// Both witnesses say the transition happened at the same point on the two
    /// sides, so the row judges it and prints.
    Inside,
    /// Both witnesses say it did not, so the row fails it.
    Outside,
    /// The two witnesses disagree about which side of the criterion this is, so
    /// the criterion is one these recordings cannot decide and the line says so.
    Parted,
}

/// Reads the two witnesses of one matched transition.
///
/// Both are read, and neither is dropped for the other. The sample count is the
/// packet order the table's row is written in - "the sample at which the
/// transition happens either side by one heartbeat" - and the stamp is the
/// heartbeat itself, which is the criterion the row is about.
///
/// # Why neither one decides alone
///
/// The sample count used to decide first and the clock only broke a tie inside the
/// window, so an extra observation on one side decided the verdict whatever the
/// stamps said: repeating one airborne block at the same millisecond put the two
/// landings two samples apart and zero milliseconds apart at the same time and
/// failed the landing. A recording's sample count is a count of what the watching
/// circuit received, and a circuit that receives a block twice moves the count
/// without moving the avatar.
///
/// The clock does not decide alone either. A stamp is
/// `self.armed.elapsed().as_millis()` at
/// `tools/bot/src/scenario/observer.rs` 217 - the milliseconds since *this*
/// watcher was armed - so the two recordings' stamps come from two armings that
/// are not the same instant and are not the server's clock, and the captured C#
/// fixture repeats a position exactly across blocks whose stamps differ by 3,043 ms.
/// A rule that let the clock fail a transition the packet order put inside the
/// window would judge on the least reliable of the two.
///
/// # Where the clock is read from: each recording's own opening, and a landing's takeoff
///
/// Because the stamp is a per-circuit clock, the difference the clock witness is
/// read in is the difference of each side's stamp from that recording's own
/// opening block's stamp ([`Recording::origin`]), and not the difference of the two
/// raw stamps. The two armings are not the same instant, so a constant skew between
/// them enters the raw difference on every event of every comparison and is a
/// property of the harness and not of the run: the review measured a pair of
/// recordings whose servers landed identically and whose watchers armed 400 ms
/// apart, and read the raw difference as a clock 400 ms wide against a frame of
/// 91 ms, which turned that landing's criterion unjudged and, once the sample count
/// moved too, agreed with the count on a number neither server produced. Both files
/// open on the arrival - the watcher samples poses at
/// `tools/bot/src/scenario/physics_course.rs` 424 before the course is placed and
/// walked - so the opening block is the course event the two recordings demonstrably
/// share, and each stamp read from it is the time that side took from its arrival to
/// its transition. A skew that is real and drifts - the captured fixture's own
/// consecutive stamps gap by 3,043 ms and the two C# legs drift from 0 to 403 ms
/// across their first samples - survives the anchoring and still parts the witnesses.
/// The stamps the clock was read from are named on the line beside the difference,
/// and the skew is named with them and never dropped. One event does not read from
/// the opening at all: a landing onto flat ground reads its clock from the takeoff
/// its own flight began at, because the opening cancels the skew of the two armings
/// and nothing else - not the drift the two legs carry into the flight. That rule,
/// its two conditions and what is done where no takeoff is matched are on
/// [`ClockWitness`], and the two takeoffs it reads are named on the line, with the
/// two openings the skew is named from beside them.
///
/// So both are read as absolute differences and they have to agree: both inside,
/// the row prints; both outside, the row fails; and where they part company the
/// criterion is unjudged. The review's third finding has two halves and they land
/// in two of those three, and neither half was decided that way before. A block
/// repeated at the same millisecond never reaches this function now: the
/// recording's repeats are dropped before any index is read off them, so the two
/// landings read zero samples and zero milliseconds apart and the row prints,
/// where the count decided alone and failed the landing. Two observations the
/// clock puts before the landing and whose stamps are *not* repeats do reach it,
/// as two samples and zero milliseconds, the witnesses part, and the row is
/// reported rather than failed. The review's other verified correction parts them
/// the other way round - an unchanged packet index with the two landings 1,000 ms
/// apart is zero samples and a clock wider than the frame - and is reported where
/// the clock was dropped out of the comparison altogether and the landing passed.
fn timing(gap: u64, clock: u64) -> Timing {
    let outside = gap > MOMENT_SAMPLES;
    let late = clock > FRAME_MS;
    match (outside, late) {
        (false, false) => Timing::Inside,
        (true, true) => Timing::Outside,
        _ => Timing::Parted,
    }
}

/// The line the two witnesses part company on.
///
/// One witness puts the transition inside the row's criterion and the other puts it
/// outside, and neither can be dropped for the other without deciding on the one
/// these recordings carry least well. So the criterion is reported as one these
/// recordings cannot decide, and the line carries both witnesses and the frame the
/// clock gap was measured against: `detail` already names the sample count and the
/// clock gap.
fn parted(detail: &str, row: &str) -> String {
    format!(
        "{detail}, and the two witnesses of the row do not agree: the sample count is one of the \
row's and the clock is wider or narrower than one frame of the pin, which is {FRAME_MS} ms, by \
the same amount in the other direction, so the heartbeat criterion cannot be judged from these \
recordings and neither witness certifies it; against {row}"
    )
}

/// One side's airborne interval: the stamp of the sample that ended the flight less
/// the stamp of the takeoff that opened it, as a count of milliseconds.
///
/// Both stamps are read off one recording, so both are counts of milliseconds from
/// that recording's own opening and both are already in the unsigned range the
/// parser stores them in: the difference of two of them is a count of milliseconds
/// whatever their order, and needs no clamp. The two are absolute-differenced rather
/// than subtracted because a file whose stamps fall is malformed input and this
/// module reads such a file as magnitudes everywhere else.
///
/// This is deliberately not the signed reading [`signed_ms`] gives every other clock
/// in this module. A signed reading clamps a stamp outside the signed range to zero,
/// which would turn a flight that took longer than the signed range can count into a
/// zero-millisecond interval and so into a clock that agrees with every other clock
/// by accident; an unsigned absolute difference is exact for every pair of stamps
/// this parser can read out of a file.
fn interval(landing: u64, takeoff: u64) -> u64 {
    landing.abs_diff(takeoff)
}

/// Where one matched transition's clock witness is read from, and the difference of
/// the two readings it carries.
///
/// # Why a landing does not read from the opening
///
/// Every event but a landing reads its clock from each recording's own opening block,
/// and the opening is the right reference for those: both files open on the arrival,
/// [`arrival`] compares the two openings exactly, so the opening is the one course
/// event the two recordings are certain to carry for the same moment of the run and
/// each stamp read from it is the time that side took from its arrival to its
/// transition. What the opening does *not* cancel is everything that happens between
/// the arrival and the transition. The course is placed and confirmed there
/// (`tools/bot/src/scenario/physics_course.rs` 429 samples poses before the walk
/// starts), and the two recorded C# legs drift from 0 ms to 403 ms across their first
/// samples over identical positions. A landing read from the opening therefore
/// carries that pre-existing difference into the row's verdict: two servers whose
/// airborne phases took the same time can be failed on a number neither of them
/// produced, and the review measured exactly that pair - identical takeoff-to-landing
/// intervals of 203 ms on both sides, and the landing failed on "403 ms apart" once
/// any extra airborne receipt moved the sample count too.
///
/// The airborne phase is the part of the run the two sides share and the part the
/// row's own words reach - the transition happens at the same point on both sides -
/// so a landing is read from the takeoff its own flight began at, when the two
/// recordings carry that takeoff and the pairing matched it. Where they do not, the
/// clock is not read at all and the row's heartbeat criterion is left unjudged,
/// because an interval one side's flight took and the other's did not is not a
/// difference between two servers and must not fail one.
#[derive(Clone, Copy)]
enum ClockWitness {
    /// Each recording's own opening block: the two stamps the readings were taken
    /// from, and their absolute difference.
    Opening { a: u64, b: u64, gap: u64 },
    /// The takeoff each recording's landing began at, the two airborne intervals
    /// read from it, and the two openings the harness skew is still named from.
    Takeoff {
        a: u64,
        b: u64,
        first: u64,
        second: u64,
        openings: (u64, u64),
        gap: u64,
    },
    /// No takeoff is matched between the two recordings for this landing: either the
    /// event before it is not an airborne one on a side, or the two sides' airborne
    /// events were not matched with each other. Neither side's airborne interval is
    /// then a reading of the other's and no clock can be taken from them. The
    /// openings are still carried, because the skew of the two watchings is the one
    /// number the pair does establish and a reader meeting an unjudged row has to be
    /// able to see it rather than infer it.
    Unestablished { openings: (u64, u64) },
}

impl ClockWitness {
    /// The difference of the two readings in milliseconds, or `None` where the
    /// recordings cannot establish one and the row's heartbeat is left unjudged.
    fn clock_ms(&self) -> Option<u64> {
        match *self {
            Self::Opening { gap, .. } | Self::Takeoff { gap, .. } => Some(gap),
            Self::Unestablished { .. } => None,
        }
    }

    /// The clause the line carries where the two witnesses used to be spelled out:
    /// the reading, the two stamps it was read from, and the two openings the skew
    /// of the two watchings is named from.
    fn clause(&self, samples: u64) -> String {
        match *self {
            Self::Opening { a, b, gap } => format!(
                "{samples} sample(s) and {gap} ms apart, the clock read from each recording's own \
opening block ({a} ms and {b} ms)"
            ),
            Self::Takeoff {
                a,
                b,
                first,
                second,
                openings: (opening_a, opening_b),
                gap,
            } => format!(
                "{samples} sample(s) and {gap} ms apart, the clock read from the takeoff each \
recording's own flight began at ({a} ms and {b} ms) and the two airborne intervals it gives \
({first} ms and {second} ms); the two recordings open at {opening_a} ms and {opening_b} ms, which \
is where the skew of the two watchings is read"
            ),
            Self::Unestablished {
                openings: (opening_a, opening_b),
            } => format!(
                "{samples} sample(s) and no clock at all, because the two recordings share no \
takeoff for this landing - the event before it is not an airborne one on both sides and matched \
with the other's - so neither side's airborne interval is a reading of the other's; the two \
recordings open at {opening_a} ms and {opening_b} ms"
            ),
        }
    }
}

/// The two recordings' events and the pairing between them, read once per pair of
/// recordings and consulted once per matched transition.
///
/// `partners` is one pass over the pairs, and it is what tells a landing's takeoff
/// apart from an event that merely sits at the same place in its own side's list:
/// [`pair_events`] matches the k-th event of a key class on one side with the k-th of
/// the other, so a recording with two airborne phases and a recording with one pair
/// their first two together and leave the third unmatched, and a landing whose
/// takeoff the other side did not make has no interval to read.
struct Events<'a> {
    a: &'a [Moment],
    b: &'a [Moment],
    partners: Vec<Option<usize>>,
}

impl<'a> Events<'a> {
    fn of(moments_a: &'a [Moment], moments_b: &'a [Moment], pairs: &[Pair]) -> Events<'a> {
        let mut partners: Vec<Option<usize>> = vec![None; moments_a.len()];
        for &(left, right) in pairs {
            if let (Some(left), Some(right)) = (left, right) {
                partners[left] = Some(right);
            }
        }
        Events {
            a: moments_a,
            b: moments_b,
            partners,
        }
    }

    /// The clock witness of the matched transition the two moment indices name.
    ///
    /// A landing's takeoff is the event the *immediately preceding* moment made, and
    /// not the nearest airborne event further back: a flight that touched the ramp on
    /// the way down ended its airborne phase before that touch, so the
    /// interval from a takeoff further back spans a contact and is not an airborne
    /// interval at all. Both sides have to carry such a takeoff, and the pairing has
    /// to have matched the two with each other, or the witness is unestablished.
    fn clock(&self, a: &Recording, b: &Recording, left: usize, right: usize) -> ClockWitness {
        let (first, second) = (&self.a[left], &self.b[right]);
        let (opening_a, opening_b) = (a.origin(), b.origin());
        if first.event == Event::Contact && first.to == Face::Ground {
            let takeoffs = left.checked_sub(1).zip(right.checked_sub(1)).and_then(
                |(takeoff_left, takeoff_right)| {
                    let (open_left, open_right) =
                        (self.a.get(takeoff_left)?, self.b.get(takeoff_right)?);
                    (open_left.event == Event::Airborne
                        && open_right.event == Event::Airborne
                        && self.partners.get(takeoff_left).copied().flatten()
                            == Some(takeoff_right))
                    .then_some((open_left, open_right))
                },
            );
            let Some((open_left, open_right)) = takeoffs else {
                return ClockWitness::Unestablished {
                    openings: (opening_a, opening_b),
                };
            };
            let (span_left, span_right) = (
                interval(first.at_ms, open_left.at_ms),
                interval(second.at_ms, open_right.at_ms),
            );
            return ClockWitness::Takeoff {
                a: open_left.at_ms,
                b: open_right.at_ms,
                first: span_left,
                second: span_right,
                openings: (opening_a, opening_b),
                gap: span_left.abs_diff(span_right),
            };
        }
        ClockWitness::Opening {
            a: opening_a,
            b: opening_b,
            gap: signed_ms(first.at_ms)
                .saturating_sub(signed_ms(opening_a))
                .abs_diff(signed_ms(second.at_ms).saturating_sub(signed_ms(opening_b))),
        }
    }
}

/// One matched event, judged against the row its kind reaches.
///
/// The pair comes from [`pair_events`], which matches on [`Moment::key`], so both
/// ends carry the same kind and the same two classes and the rule below cannot
/// depend on which recording was named first: it reads them off the left moment
/// and the right one has the same two. Of what is left, the sample count and the
/// clock are read as absolute differences and the line names both sides.
///
/// The row is reached off the kind of the event and not off its position in either
/// side's list, which is what let the argument order pick the row: a flat landing
/// on one side and a ramp contact on the other were matched by ordinal, and the
/// ordinal differed when the files were exchanged.
fn judge_moment(
    report: &mut Report,
    a: &Recording,
    b: &Recording,
    left: &Moment,
    right: &Moment,
    clock: ClockWitness,
) {
    let (side_a, side_b) = labels(a, b);
    // Borrowed and not owned: one report names each side in several lines, and a
    // `String` would move out of itself the first time one of them read it.
    let (side_a, side_b) = (side_a.as_str(), side_b.as_str());
    let sample = left.at + 1;
    let gap = i64::try_from(left.at)
        .unwrap_or(0)
        .abs_diff(i64::try_from(right.at).unwrap_or(0));
    // The clock witness, and what it is read from is decided by the event and not by
    // this function: [`Events::clock`] reads every event but a landing from each
    // recording's own opening block, and a landing from the takeoff its own flight
    // began at, because the two recordings' openings are 403 ms apart on the captured
    // pair while their flight phases are the same length and a landing read from the
    // opening is failed on that pre-existing difference. The skew the openings carry
    // is named on the line beside them, so a reader meeting "0 ms apart" under stamps
    // 400 ms apart can see which reference moved and by how much.
    let detail = format!(
        "moment: side {} {} at sample {} ({} ms) and side {} {} at sample {} ({} ms), the same \
transition on both sides - {} before and {} after - {}{}",
        side_a,
        left.event.name(),
        sample,
        left.at_ms,
        side_b,
        right.event.name(),
        right.at + 1,
        right.at_ms,
        left.from.name(),
        left.to.name(),
        clock.clause(gap),
        left.state()
    );
    // The row a step and a landing reach, and the two the table splits apart.
    // "step-up or no-step exact, and the sample at which the transition happens
    // either side by one heartbeat" reaches the step, and the landing reaches the
    // same row's second clause.
    const STEP_ROW: &str = "\"obstacle collision / a step and a landing\": step-up or \
no-step exact, and the sample at which the transition happens either side by one heartbeat";
    const LANDING_ROW: &str = "\"obstacle collision / a step and a landing\": the sample at \
which the transition happens either side by one heartbeat";
    match (left.event, left.to) {
        // The course's step. Both sides took it, so what is judged here is the
        // sample it happened at and not whether it happened, and the recorded
        // before and after state goes with it, which is what the feet-height step
        // row asks for beside the window.
        (Event::StepUp, _) => {
            let (verdict, line) = timed(&detail, STEP_ROW, gap, clock);
            report.push(verdict, "contact moment", line);
        }
        // A landing is a ground contact that begins after the recording's own
        // opening one - every event is, by construction, since the opening contact
        // is not a change - and the table gives it the step's row.
        (Event::Contact, Face::Ground) => {
            let (verdict, line) = timed(&detail, LANDING_ROW, gap, clock);
            report.push(verdict, "contact moment", line);
        }
        // The ramp has no contact-moment row, so this is printed and not judged.
        (Event::Contact, Face::Ramp) => report.push(
            Verdict::Print,
            "contact moment",
            format!(
                "{detail}; against no row of the table, which is Q830's first gap: the contact \
moment on a ramp has no envelope, so it is printed and never judged"
            ),
        ),
        // Q909's sixth item, on the third measure. A contact that ends on an edge is
        // a contact with a face the course rezzes no tilt at, so no row of the table
        // reaches it: printed and never judged, which is also what keeps it from
        // being counted as passed. `coverage` names the sample and its tilt beside
        // this line.
        (Event::Contact, Face::Edge) => report.push(
            Verdict::Print,
            "contact moment",
            format!(
                "{detail}; against no row of the table, which is scoped away from edges, so this \
is an edge, not judged"
            ),
        ),
        // The wall's moment is a reported difference and not a failure, in the
        // table's own words.
        (Event::Contact, Face::Wall) => report.push(
            Verdict::Report,
            "contact moment",
            format!(
                "{detail}; against \"obstacle collision / a wall\": the solver's manifold choice \
and the order of simultaneous contacts are under the hard wait, so a difference there is a \
reported difference and not a failure"
            ),
        ),
        // The pin's forced landing is not a step and not a landing the avatar made
        // on geometry: the server raised it and attached a plane that names no
        // surface, so the table's row for a transition onto geometry does not
        // reach it and the moment is reported rather than judged.
        (Event::Contact, Face::Forced) => report.push(
            Verdict::Report,
            "contact moment",
            format!(
                "{detail}; against no row of the table, which covers a transition onto geometry \
and not a state the server put the avatar in"
            ),
        ),
        // A step down is the course's step read the other way, and the row is
        // written as "step-up or no-step exact": it reaches a step down on neither
        // side, so the event is reported beside the ones that do rather than
        // judged by a row that does not cover it.
        (Event::StepDown, _) => report.push(
            Verdict::Report,
            "contact moment",
            format!(
                "{detail}; against no row of the table, which reads its step row as \"step-up or \
no-step exact\" and reaches a step down on neither side, so this is reported and not judged"
            ),
        ),
        // Contact ending has no row either, and is reported beside the ones that
        // do rather than dropped.
        (Event::Airborne, _) => report.push(
            Verdict::Report,
            "contact moment",
            format!(
                "{detail}; against no row of the table, which covers the moment a contact begins \
and not the moment one ends"
            ),
        ),
        // Not reachable: `moments` reads `Event::Contact` only where the block
        // after the pair carries a plane, so a contact always ends on one. It is
        // listed because the match is exhaustive on the type and a future event
        // kind should not be able to fall into another kind's row.
        (Event::Contact, Face::None) => report.push(
            Verdict::Report,
            "contact moment",
            format!(
                "{detail}; against no row of the table, which covers the moment a contact begins \
and not the moment one ends"
            ),
        ),
    }
}

/// The verdict and line a row whose criterion is the timing produces, from the two
/// witnesses of one matched event.
///
/// A clock witness the recordings cannot establish leaves the row unjudged and
/// reported rather than failed on the one witness that is. The sample count is a
/// count of what the watching circuit received, and the clock is a difference of two
/// stopwatches; a row whose criterion neither of them can settle is a finding about
/// the two recordings and not about either server, and failing it on the count alone
/// would decide on the witness this module has already found least able to carry a
/// verdict by itself.
fn timed(detail: &str, row: &str, gap: u64, clock: ClockWitness) -> (Verdict, String) {
    let Some(clock_ms) = clock.clock_ms() else {
        return (
            Verdict::Report,
            format!(
                "{detail}; the row's heartbeat criterion is left unjudged and not failed, against \
{row}"
            ),
        );
    };
    match timing(gap, clock_ms) {
        Timing::Outside => (
            Verdict::Fail,
            format!(
                "{detail}, more than one sample either side and wider than one frame of the \
pin; against {row}"
            ),
        ),
        Timing::Inside => (
            Verdict::Print,
            format!(
                "{detail}, inside the one-heartbeat window and within one frame of the pin; \
against {row}"
            ),
        ),
        Timing::Parted => (Verdict::Report, parted(detail, row)),
    }
}

/// What each sample's own bytes say about it, computed once per recording.
struct Readings {
    /// The surface class of each sample, in order: the class the sample is judged
    /// under, and not the one its plane reports on its tilt alone, which is the
    /// reading Q909's first FIX moved away from the tilt ([`Sample::face`]).
    faces: Vec<Face>,
    /// The support elevation under each position, or `None` where the plane names
    /// no walkable surface.
    elevations: Vec<Option<f32>>,
}

impl Readings {
    fn of(samples: &[Sample]) -> Readings {
        Readings {
            faces: samples.iter().map(|sample| sample.face).collect(),
            elevations: samples.iter().map(Sample::support_elevation).collect(),
        }
    }

    /// The step, with its recorded before and after state, that the pair of samples
    /// at `index` and `index + 1` makes - or nothing.
    ///
    /// Two witnesses, and both of them local. Both samples have to be flat ground,
    /// so a pair with an edge on either side of it makes no step and an edge is
    /// never read as one; the support elevation has to move, which is what the plane
    /// says about the surface under the avatar; the position Z has to move with it,
    /// which is what the avatar did; and the move has to be more than
    /// [`STEP_RISE_METRES`], which is half the course's climbable step and far above
    /// the drift the ground itself shows - the largest per-sample change in the
    /// support elevation over the four recordings this row was built on is 1.4 mm up
    /// and 35 mm down, a ninetieth and a little over a quarter of the 125 mm.
    ///
    /// Nothing after the pair is read. The previous version also asked whether the
    /// avatar was *still* up, by taking the lowest flat support after the climb, and
    /// that vetoed a step the two samples beside it had witnessed whenever the
    /// course went back to ground level afterwards - which is what a walker leaving
    /// the top of the one-metre-long box at
    /// `tools/bot/src/scenario/physics_course.rs` 348 does, and it turned a
    /// witnessed 0.4000 m climb into four reported position differences and no
    /// event at all. A climb the avatar comes back off now reads as a step up and
    /// then a step down, which is what the file says happened.
    ///
    /// The direction comes from the same two thresholds, written as a negation and
    /// not as two `>` tests: a NaN rise compares false against every threshold, and
    /// a step that cannot be measured is not a step.
    fn step(&self, samples: &[Sample], index: usize) -> Option<(StepKind, Step)> {
        let (before, after) = (&samples[index], &samples[index + 1]);
        if self.faces[index] != Face::Ground || self.faces[index + 1] != Face::Ground {
            return None;
        }
        let (Some(elevation_before), Some(elevation_after)) =
            (self.elevations[index], self.elevations[index + 1])
        else {
            return None;
        };
        let climb = after.position[2] - before.position[2];
        let rise = elevation_after - elevation_before;
        let kind = if rise > STEP_RISE_METRES && climb > STEP_RISE_METRES {
            StepKind::Up
        } else if rise < -STEP_RISE_METRES && climb < -STEP_RISE_METRES {
            StepKind::Down
        } else {
            return None;
        };
        Some((
            kind,
            Step {
                elevation: (elevation_before, elevation_after),
                height: (before.position[2], after.position[2]),
            },
        ))
    }
}

/// Every event one recording shows, in order, each read off the two samples around
/// it and off no other.
fn moments(samples: &[Sample]) -> Vec<Moment> {
    let readings = Readings::of(samples);
    let mut found = Vec::new();
    for (index, pair) in samples.windows(2).enumerate() {
        let (from, to) = (readings.faces[index], readings.faces[index + 1]);
        let (event, step) = if from != to {
            if to == Face::None {
                (Event::Airborne, None)
            } else {
                (Event::Contact, None)
            }
        } else {
            // The same class on both sides of the pair, which is exactly where a
            // step hides: the course's step is flat on top, so an avatar that
            // climbed it never changes class and the transition detector sees flat
            // ground on both sides of it.
            match readings.step(samples, index) {
                Some((StepKind::Up, step)) => (Event::StepUp, Some(step)),
                Some((StepKind::Down, step)) => (Event::StepDown, Some(step)),
                None => continue,
            }
        };
        found.push(Moment {
            at: index + 1,
            at_ms: pair[1].at_ms,
            from,
            to,
            event,
            step,
        });
    }
    found
}

fn verdict_word(walkable: bool) -> &'static str {
    if walkable { "walkable" } else { "unwalkable" }
}

/// The angle in degrees between two normals, or `None` when either is a zero
/// vector.
///
/// The `None` is the point of it: a zero vector carries no direction, so the
/// angle between two of them is not zero and not 180 but undefined, and the
/// `180.0` this used to return invented a difference where the block said
/// nothing. The one shape a recording actually carries with a zero normal - the
/// pin's forced landing - is separated out by [`reported_face`] before an angle is
/// asked for, and what is left is reported as having no direction.
fn normal_degrees(first: [f32; 3], second: [f32; 3]) -> Option<f32> {
    let length = |normal: [f32; 3]| {
        (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt()
    };
    let (la, lb) = (length(first), length(second));
    if la <= f32::EPSILON || lb <= f32::EPSILON {
        return None;
    }
    let dot = (first[0] * second[0] + first[1] * second[1] + first[2] * second[2]) / (la * lb);
    Some(dot.clamp(-1.0, 1.0).acos().to_degrees())
}

fn distance(first: &[f32; 3], second: &[f32; 3]) -> f32 {
    let (dx, dy, dz) = (
        first[0] - second[0],
        first[1] - second[1],
        first[2] - second[2],
    );
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn join_position(position: [f32; 3]) -> String {
    format!(
        "{} {} {}",
        format_metres(position[0]),
        format_metres(position[1]),
        format_metres(position[2])
    )
}

fn format_metres(value: f32) -> String {
    format!("{value:.4}")
}

fn hex(bytes: &[u8; 16]) -> String {
    let mut text = String::with_capacity(32);
    for byte in bytes {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// Read one recording: its header, then its rows.
fn read_recording(path: &Path) -> Result<Recording, String> {
    let text = read_bounded(path)?;
    let mut side: Option<String> = None;
    let mut region: Option<String> = None;
    let mut declared: Option<u64> = None;
    let mut dropped: Option<u64> = None;
    let mut samples: Vec<Sample> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let Some(rest) = line.strip_prefix('#') else {
            samples.push(read_row(path, number + 1, line)?);
            continue;
        };
        // A header line carries `key: value`. The file's own title carries no
        // colon and is skipped rather than refused: it is a comment, and the
        // three keys below are what a comparison needs.
        let Some((key, value)) = rest.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "side" => side = Some(value.to_string()),
            "region" => region = Some(value.to_string()),
            "samples" => declared = Some(parse_count(path, number + 1, key, value)?),
            "dropped" => dropped = Some(parse_count(path, number + 1, key, value)?),
            _ => {}
        }
    }
    let (side, declared, dropped) = (
        side.ok_or_else(|| format!("{} states no side", path.display()))?,
        declared.ok_or_else(|| format!("{} states no sample count", path.display()))?,
        dropped.ok_or_else(|| format!("{} states no drop count", path.display()))?,
    );
    if samples.len() as u64 != declared {
        return Err(format!(
            "{} declares {declared} samples and carries {}",
            path.display(),
            samples.len()
        ));
    }
    let rows = samples.len();
    let opening_run = leading_run(&samples);
    let repeated = distinct(&mut samples);
    // Q909's first FIX, and the only pass in this reader that needs the whole file:
    // the ground the course stands on is the support elevation of the opening row, and
    // a class is read against it. The opening row survives `distinct` whatever it
    // carries - a run of identical rows keeps its first - so this is the file's own
    // arrival and not a row the compaction moved.
    let ground = samples.first().and_then(Sample::support_elevation);
    // The re-review's first FIX, and the second whole-file reading: the frame the
    // faces are located in comes from the recording's own positions, the same opening
    // row the ground is read from and the farthest row the walk ends at, so it is
    // read after the compaction that fixes the rows and beside the ground.
    let frame = walk_frame(&samples);
    for sample in &mut samples {
        let (face, refuted) = sample.resolve(ground, frame.as_ref());
        sample.face = face;
        sample.refuted = refuted;
    }
    Ok(Recording {
        ground,
        path: path.display().to_string(),
        side,
        region,
        dropped,
        rows,
        repeated,
        opening_run,
        samples,
    })
}

/// The rows with the repeats taken out, and how many were: a row that carries the
/// same millisecond, the same position and the same sixteen plane bytes as the row
/// the file wrote immediately before it says nothing that row did not, and keeping
/// it lets a second watching circuit that received one block twice move every
/// sample number behind it.
///
/// # A repeat is the row beside an identical one, and not any identical row
///
/// The first of a run of identical rows is kept and the rest of that run dropped.
/// A row identical to one the file carried *earlier*, with a different row between
/// them, is kept: it is a return to a state the recording already witnessed and
/// not a second delivery of one block. The difference is load-bearing on the
/// course's own step. A recording that ends up the step, back down it and up again
/// witnesses three poses, and the third is the climb the table's "step-up or no-step
/// exact" judges; a set of every block seen so far drops it, the two sides then
/// hold the same samples, and a step one side took and the other did not exits 0 in
/// both argument orders. Moving that last receipt one millisecond later - which is
/// all the set-rule needed to stop recognising it - produced the failure the
/// identical run does not, and that is the whole of the difference between the two.
///
/// A millisecond cannot carry the argument on its own either, in either direction.
/// The capture's own rows write `3448` twice with two different positions and two
/// different planes, so distinct updates share a receipt millisecond and a
/// recurrence of a *block* is what has to be read, off the row beside it and not off
/// how many rows the file has already carried.
///
/// # The memory it costs
///
/// The list is compacted in place and no set of keys is built at all, so the
/// allocation this makes is the one the sample list already was: it never holds
/// more rows than the file carried, which [`SAMPLES_LIMIT`] bounds - every row the
/// parser accepts costs at least the width of four decimal numbers and a 32-character
/// plane column - and the bound is reported under
/// [`ferroan_diag::LIVE_COURSE_SAMPLES_BYTES`] before the file is read at all.
fn distinct(samples: &mut Vec<Sample>) -> usize {
    let rows = samples.len();
    // Compacted in place: `write` is the number of rows kept so far, all of them at
    // the head in file order, and a row that repeats the one kept before it is
    // dropped by not being copied past `write`. `write` never passes `read`, so the
    // swap below moves an already-examined row out of the head and never a row this
    // loop has not reached, and the comparison reads both rows before the swap
    // overwrites either.
    let mut write = 0;
    for read in 0..rows {
        let keeps = write == 0 || !same_block(&samples[write - 1], &samples[read]);
        if keeps {
            if write != read {
                samples.swap(write, read);
            }
            write += 1;
        }
    }
    samples.truncate(write);
    rows - write
}

/// Whether two rows carry the same block: the same millisecond, the same position
/// on all three axes and the same sixteen plane bytes.
///
/// The position is compared as the three floats it is and not as bytes in a struct,
/// so two runs of the same file cannot differ by padding, which is what the key the
/// previous reading hashed had to be written to guarantee.
fn same_block(first: &Sample, second: &Sample) -> bool {
    first.at_ms == second.at_ms
        && first.position == second.position
        && first.plane.raw() == second.plane.raw()
}

/// How many rows at the head of a recording carry the same block as the first.
fn leading_run(samples: &[Sample]) -> usize {
    let Some(first) = samples.first() else {
        return 0;
    };
    let mut count = 1;
    for sample in samples.iter().skip(1) {
        if sample.position != first.position || sample.plane.raw() != first.plane.raw() {
            break;
        }
        count += 1;
    }
    count
}

/// The leading number of a header's value. `dropped` carries more than the
/// count - "0 against a bound of 4096" - so the count is the first word and the
/// rest of the line is the writer's own note, which this reader does not judge.
fn parse_count(path: &Path, line: usize, key: &str, value: &str) -> Result<u64, String> {
    let head = value
        .split_whitespace()
        .next()
        .ok_or_else(|| malformed(path, line, &format!("the {key} header carries no count")))?;
    head.parse::<u64>().map_err(|error| {
        format!(
            "{} line {line}: the {key} header is not a count: {error}",
            path.display()
        )
    })
}

fn read_row(path: &Path, line: usize, text: &str) -> Result<Sample, String> {
    let mut fields = text.split_whitespace();
    let mut field = |what: &str| -> Result<String, String> {
        fields
            .next()
            .map(str::to_owned)
            .ok_or_else(|| missing(path, line, what))
    };
    let at_ms = field("a time")?
        .parse::<u64>()
        .map_err(|error| malformed(path, line, &error.to_string()))?;
    let mut position = [0_f32; 3];
    for (axis, what) in position.iter_mut().zip(["x", "y", "z"]) {
        let text = field(what)?;
        *axis = text.parse().map_err(|error: std::num::ParseFloatError| {
            malformed(path, line, &error.to_string())
        })?;
        if !axis.is_finite() {
            return Err(malformed(path, line, &format!("the {what} is not finite")));
        }
    }
    let column = field("a plane column")?;
    if fields.next().is_some() {
        return Err(malformed(
            path,
            line,
            "a row carries more than five columns",
        ));
    }
    let raw = hex_column(path, line, &column)?;
    // Wrapped like every other refusal this row parser makes: a recording can
    // hold 4096 samples and a bare "non-finite component at byte 12" names
    // neither the file nor the sample that carried it.
    let plane = recorded_plane(raw).map_err(|error| malformed(path, line, &error))?;
    Ok(Sample {
        at_ms,
        position,
        // The class this plane reports on its own. `read_recording` reads it against
        // the ground the course stands on and the frame the faces sit in once the
        // whole file is parsed, because both are properties of the recording and not
        // of the row, and no measure reads this half directly.
        face: reported_face(&plane),
        refuted: None,
        plane,
    })
}

fn hex_column(path: &Path, line: usize, column: &str) -> Result<[u8; 16], String> {
    let bytes = column.as_bytes();
    if bytes.len() != 32 {
        return Err(malformed(
            path,
            line,
            &format!("a plane column is {} bytes and not 32", bytes.len()),
        ));
    }
    let mut raw = [0_u8; 16];
    for (index, slot) in raw.iter_mut().enumerate() {
        // Indexed as bytes and not sliced out of the `&str`: the token above is
        // counted in bytes and a recording is any file, so a 32-byte column of
        // multi-byte characters would put every one of these offsets in the
        // middle of a character and panic on the slice. A hex digit is one byte
        // and nothing here reads two together, so the byte slice is the whole
        // of what the column carries.
        let high = bytes[index * 2];
        let low = bytes[index * 2 + 1];
        let digit = |byte: u8| -> Result<u32, String> {
            match byte {
                b'0'..=b'9' => Ok(u32::from(byte - b'0')),
                b'a'..=b'f' => Ok(u32::from(byte - b'a') + 10),
                b'A'..=b'F' => Ok(u32::from(byte - b'A') + 10),
                _ => Err(malformed(
                    path,
                    line,
                    &format!("a plane column carries '{}'", char::from(byte)),
                )),
            }
        };
        *slot = (digit(high)? * 16 + digit(low)?) as u8;
    }
    Ok(raw)
}

fn missing(path: &Path, line: usize, what: &str) -> String {
    malformed(path, line, &format!("a row has no {what}"))
}

fn malformed(path: &Path, line: usize, reason: &str) -> String {
    format!("{} line {line}: {reason}", path.display())
}

/// Read one file whole, refusing past [`SAMPLES_LIMIT`] before it allocates more
/// than one byte over the bound.
fn read_bounded(path: &Path) -> Result<String, String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(SAMPLES_LIMIT.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() as u64 > SAMPLES_LIMIT {
        ferroan_diag::refuse(
            ferroan_diag::LIVE_COURSE_SAMPLES_BYTES,
            ferroan_diag::Kind::Hard,
            SAMPLES_LIMIT,
            bytes.len() as u64,
            "xtask",
        );
        return Err(format!(
            "{} exceeds {} ({SAMPLES_LIMIT} bytes)",
            path.display(),
            ferroan_diag::LIVE_COURSE_SAMPLES_BYTES
        ));
    }
    String::from_utf8(bytes).map_err(|error| format!("{} is not utf-8: {error}", path.display()))
}
#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// The seven rows one C# course run wrote, verbatim: the avatar is rezzed at
    /// 127.9986 127.9986 26.0498, walks 2.25 m and never leaves the ground it
    /// arrived on. Captured from a `cargo xtask live run physics-course grid`
    /// leg with `--physics jolt`, at the tip this branch was cut from.
    const CSHARP_ROWS: &str = "405 127.9986 127.9986 26.0498 018c1fbc1fb4243c95f97f3f304dc841
405 127.9986 127.9986 26.0498 018c1fbc1fb4243c95f97f3f304dc841
3448 128.1264 128.0040 26.0486 16dbbfbb16d0bdbbc7fd7f3f9c10bc41
3448 128.2970 128.0113 26.0469 218c1f3c608c1f3cc9f97f3f5decdb41
4056 129.1496 128.0476 26.0353 4564f63c0ba3243c0bdf7f3f5226f141
4461 130.2155 128.0930 25.9987 e58a4b3de1e9243cb5ab7f3fa0b40242
4664 130.2530 128.0946 25.9987 e58a4b3de1e9243cb5ab7f3fa1b40242
";

    /// A second C# run of the same course: the same positions to the last digit
    /// on five of the seven samples, the clock 400–403 ms behind from sample 3 on,
    /// and sample 5 whose position is 0.0428 m away in three dimensions and whose
    /// plane's height term differs by one step of 2^-19 m, 1.9 micrometres. This is
    /// the dispatch's green half.
    const CSHARP_OTHER_ROWS: &str = "405 127.9986 127.9986 26.0498 018c1fbc1fb4243c95f97f3f304dc841
405 127.9986 127.9986 26.0498 018c1fbc1fb4243c95f97f3f304dc841
3850 128.1264 128.0040 26.0486 16dbbfbb16d0bdbbc7fd7f3f9c10bc41
3850 128.2970 128.0113 26.0469 218c1f3c608c1f3cc9f97f3f5decdb41
4456 129.1923 128.0494 26.0340 4564f63c0ba3243c0bdf7f3f5326f141
4864 130.2155 128.0930 25.9987 e58a4b3de1e9243cb5ab7f3fa0b40242
5067 130.2530 128.0946 25.9987 e58a4b3de1e9243cb5ab7f3fa1b40242
";

    /// `Vector4.UnitW`: the block carried no plane, which is what an avatar
    /// carries while nothing holds it.
    const AIRBORNE: &str = "0000000000000000000000000000803f";
    /// A flat support: a normal straight up and the step's own height term, taken
    /// from the Ferroan side of the same run.
    const FLAT_ABOVE: &str = "00000000000000000000803f3433cb41";
    /// The ramp's face at the pitch `physics_course.rs` rezzes it at, taken from
    /// the Ferroan side of the same run.
    const RAMP_FACE: &str = "726584bee9bc33bceb46773f5a962ec1";
    /// A walkable support at 40.118 degrees, the Ferroan side's own sample 10, and
    /// so [`Face::Edge`]. The course rezzes no face at that pitch: its one tilted
    /// face is the ramp at 15 degrees, and the platform, both steps and the landing
    /// are all at pitch zero.
    ///
    /// Q153d's Finding 4 records six of these on one leg alone - 29.993, 39.974,
    /// 27.932, 17.935, 8.555 and 8.588 degrees - each sitting at a boundary of the
    /// geometry that course stood on, and closes "Not fixed; the proposed row is
    /// the edge exemption". Q909's sixth item is that exemption, and this byte is
    /// the one that witnesses it.
    const OFF_PITCH_FACE: &str = "4acf243fe2bddf3c72c4433fb824d742";
    /// The five rows the C# server wrote on leg 1 of the run the review replayed,
    /// verbatim, and the file the review's first FIX was reproduced on. The avatar
    /// arrives at 128.0011 128.0011 26.0498 and walks 1.7540 m down the platform
    /// without leaving the face it arrived on: the two samples the walker made read
    /// back as 25.000000 m each and the arrival's own as 24.999849 m, 0.151 mm below
    /// them.
    ///
    /// Sample 2 is the point the review named, "well inside the platform and before
    /// the first obstacle" - 0.1707 m down the walk line from its own arrival, and
    /// 1.83 m before the step's near face at 2.0 m (`physics_course.rs` 345 and 319).
    /// Its plane is the captured `3bcd6bb12ebd19b00000803f0000c841`, whose normal is
    /// within 4e-9 of straight up and whose support elevation reads back as
    /// 25.000000 m, its depth term 1.0499992370605469 m under a position of
    /// 26.049999237060547 m.
    const COURSE_LEG1_ROWS: &str = "405 128.0011 128.0011 26.0498 018c1fbc1fb4243c95f97f3f304dc841
405 128.0011 128.0011 26.0498 018c1fbc1fb4243c95f97f3f304dc841
405 128.0011 128.0011 26.0498 018c1fbc1fb4243c95f97f3f304dc841
4258 128.1716 128.0084 26.0500 3bcd6bb12ebd19b00000803f0000c841
5070 129.7535 128.0757 26.0500 3ccd6bb129bd19b00000803f0000c841
";
    /// A plane the review fabricated over that leg's sample 2, at 4.000000 degrees:
    /// "A 4° tilt at exactly the same point produced zero failures and an edge
    /// exemption." Derived, not captured, and the derivation is stated because the
    /// review held two things fixed while changing the third - "I held the avatar
    /// position and support elevation of 25.0000 m fixed".
    ///
    /// The normal is `[sin 4 degrees, 0, cos 4 degrees]` about the walk line, each
    /// word rounded to f32 as a recording carries it; the depth is the normal's own
    /// Z times the 1.05 m between the position's 26.0500 and the held 25.0000; and
    /// the height term is `normal . position - depth`, which is `33.87990188598633`
    /// and not 25.0 because a tilted plane's height term is measured along its own
    /// normal and not along Z. Read back the way [`recorded_plane`] reads it, at the
    /// row's own position, the tilt is 4.000000 degrees - outside [`GROUND_DEGREES`]
    /// and below [`RAMP_PITCH_DEGREES`] - [`RAMP_FACE_DEGREES`], so the reported
    /// tilt alone called it [`Face::Edge`] - and the support elevation is
    /// `25.000001907348633`, the held 25.0000 m after the depth term's own f32
    /// rounding, and 0.153 mm above the 24.999849 m this leg's arrival reports.
    ///
    /// The four words read little-endian are `0x3d8edc7b` = `0.06975647062063217`
    /// (sin 4 degrees), `0x00000000` = 0, `0x3f7f605c` = `0.9975640773773193`
    /// (cos 4 degrees) and `0x42078505` = `33.87990188598633`.
    const FABRICATED_FOUR_DEGREES: &str = "7bdc8e3d000000005c607f3f05850742";
    /// The same plane at the review's other tilt, 2.000000 degrees: "A 2° tilt
    /// produced one failure." The same derivation, with `sin 2 degrees` =
    /// `0.03489949554204941` and a height term of `29.457895278930664`, reading back
    /// a support elevation of 25.000000 m.
    ///
    /// Two degrees is inside [`GROUND_DEGREES`] and four is outside it, so the
    /// review's two tilts straddle the band: the lesser one was always judged and
    /// always failed on the table's one degree, and the greater one bought an
    /// exemption. That is the whole of the defect - a worse normal on the same flat
    /// platform turned a failure green - and [`fabricated_tilt_is_judged_as_flat_ground`]
    /// below holds both halves of it.
    const FABRICATED_TWO_DEGREES: &str = "c6f20e3d0000000014d87f3fc5a9eb41";
    /// The sixteen rows the Ferroan server wrote on leg 1 of the new set - "the
    /// complete new Ferroan leg 1" the re-review compared two copies of - verbatim.
    /// The avatar arrives at 128.1570 127.5370 26.0438 on a support reading back as
    /// 24.993765 m, walks 7.1178 m down the line to 135.2684 127.8385, and its
    /// fifth sample after the duplicate opening row compacts is the recorded point
    /// the review named, 130.1919 127.6233 26.3000: 2.0367 m down the walk line,
    /// 0.0367 m inside the step's near face at 2.0 m, on the captured flat plane
    /// whose support reads back as 25.2500 m - the low step's own top.
    ///
    /// The leg carries three edge candidates of its own and none of them moves
    /// under the re-review's reading: sample 4 at 36.024 degrees sits 2.5 mm above
    /// the step's top, inside the band, at 1.8661 m, 0.13 m before the near face;
    /// sample 10 at 31.541 degrees sits 36.7 mm below the top at 3.8982 m, 0.90 m
    /// past the far face; and sample 13 at 23.483 degrees sits 365.9 mm above the
    /// top at 6.0254 m, past every face. The elevation reaches the first and the
    /// footprint reaches all three.
    const NEW_LEG1_ROWS: &str = "405 128.1570 127.5370 26.0438 78b3243caa8b1fbc96f97f3f2d4dc841
405 128.1570 127.5370 26.0438 78b3243caa8b1fbc96f97f3f2d4dc841
3651 128.3275 127.5442 26.0500 6eef0f30d00654b20000803fffffc741
4463 129.8782 127.6100 26.2523 6fef0f30d10654b20000803fffffc741
4463 130.0214 127.6161 26.3032 646c16bfd836ccbccb0b4f3f1ca66cc2
4666 130.1919 127.6233 26.3000 00000000000000000000803f0000ca41
5070 131.0872 127.6613 26.2864 e29463b0c1a5a7320000803f0100ca41
5070 131.2578 127.6685 26.0890 6aef0f30d40654b20000803fffffc741
5274 131.4283 127.6757 26.0500 00000000000000000000803f0000c841
5478 131.9023 127.6958 26.2103 68ef0f30c50654b20000803fffffc741
5680 132.0517 127.7022 26.2591 87cb05bffba2b5bc2c2e5a3f247449c2
5680 132.2108 127.7089 26.3018 736584bed5bc33bcea46773f744b33c1
6691 134.0065 127.7850 26.7517 746584be00bd33bceb46773f7e4b33c1
6894 134.1770 127.7922 26.6146 bbd6cb3eff5d8a3c18cc6a3fca219e42
6894 134.3902 127.8013 26.0500 00000000000000000000803f0000c841
7503 135.2684 127.8385 26.0500 6bef0f30cc0654b20000803fffffc741";
    /// The sixteen rows the Ferroan server wrote on leg 2 of the new set, verbatim:
    /// the same arrival row and the same ground, 24.993765 m, at stamps 2 ms later.
    /// This is the leg whose sample 10 is the tightest witness that both conditions
    /// of the re-review's reading carry weight: at 31.541 degrees its support reads
    /// back as 25.231426 m, 12.3 mm below the step's own top - 0.16 mm inside a
    /// band of 12.5 - and the footprint alone holds it, at 3.9379 m down the walk
    /// line, 0.94 m past the step's far edge at 3.0 m. Sample 4 is the other half
    /// of the pair: 36.024 degrees, 2.5 mm above the top, inside the band, at
    /// 1.8661 m, 0.13 m before the near edge. Neither moves.
    const NEW_LEG2_ROWS: &str = "403 128.1570 127.5370 26.0438 78b3243caa8b1fbc96f97f3f2d4dc841
403 128.1570 127.5370 26.0438 78b3243caa8b1fbc96f97f3f2d4dc841
3663 128.3702 127.5460 26.0500 6eef0f30d00654b20000803fffffc741
4480 129.8782 127.6100 26.2523 6fef0f30d10654b20000803fffffc741
4480 130.0214 127.6161 26.3032 646c16bfd836ccbccb0b4f3f1ca66cc2
4683 130.2346 127.6251 26.3000 00000000000000000000803f0000ca41
5091 131.0872 127.6613 26.2864 e29463b0c1a5a7320000803f0100ca41
5091 131.2578 127.6685 26.0890 6aef0f30d40654b20000803fffffc741
5295 131.4283 127.6757 26.0500 00000000000000000000803f0000c841
5497 131.9023 127.6958 26.2103 68ef0f30c50654b20000803fffffc741
5497 132.0914 127.7038 26.2698 87cb05bffba2b5bc2c2e5a3f247449c2
5699 132.2505 127.7106 26.3125 736584bed5bc33bcea46773f784b33c1
6725 134.0491 127.7868 26.7375 716584befcbc33bce946773f724b33c1
6725 134.2196 127.7941 26.4725 d9d6cb3e795d8a3c12cc6a3fd5219e42
6927 134.3902 127.8013 26.0500 00000000000000000000803f0000c841
7333 135.2684 127.8385 26.0500 6bef0f30cc0654b20000803fffffc741";
    /// The eighteen rows the Ferroan server wrote on leg 3 of the new set, verbatim,
    /// and the leg whose walk carries the saved run's tightest genuine rim contact:
    /// sample 4 after the duplicate opening row compacts, at 29.170 degrees, sits
    /// inside the step's own footprint at 2.0416 m down the walk line - 0.0416 m
    /// past the near face - on a support reading back as 25.268141 m, 18.3 mm above
    /// the step's top and 5.8 mm outside [`FACE_TOLERANCE_METRES`]'s band. Samples
    /// 11 and 14 are the other two candidates: at 24.797 and 21.817 degrees they
    /// sit on the ramp's footprint and past every face respectively, and no face of
    /// [`COURSE_FACES`] holds either at any elevation. The leg's ground is
    /// 24.999849 m and all three stay edges.
    const NEW_LEG3_ROWS: &str = "402 128.0001 128.0001 26.0498 eb8b1fbc54b4243c94f97f3f344dc841
402 128.0001 128.0001 26.0498 eb8b1fbc54b4243c94f97f3f344dc841
3643 128.1706 128.0074 26.0500 75ef0f30d40654b20000803fffffc741
4456 129.8842 128.0803 26.2693 75ef0f30d40654b20000803fffffc741
4658 130.0399 128.0869 26.3000 e253f9be8b3ea9bc6b885f3fcca12fc2
4658 130.2105 128.0942 26.3000 e89463b0c5a5a7320000803f0100ca41
5064 131.0631 128.1305 26.2878 e89463b0c5a5a7320000803f0100ca41
5266 131.2763 128.1396 26.0500 63ef0f30c80654b20000803fffffc741
5266 131.4468 128.1468 26.0500 6cef0f30cd0654b20000803fffffc741
5469 131.7889 128.1614 26.1051 6cef0f30cd0654b20000803fffffc741
5469 131.9089 128.1665 26.2249 66ef0f30d50654b20000803fffffc741
5672 132.0650 128.1731 26.2680 2d8ad6be22a091bcae65683fdce30ac2
5672 132.2241 128.1799 26.3107 756584bed7bc33bcea46773f7e4b33c1
6686 134.0223 128.2565 26.7403 736584befebc33bceb46773f7c4b33c1
6888 134.1928 128.2637 26.4981 211dbe3e780b813cdaa96d3f3a3c9742
6888 134.3634 128.2710 26.0500 00000000000000000000803f0000c841
7293 135.2484 128.3087 26.0500 6cef0f30cd0654b20000803fffffc741
7495 135.2484 128.3087 26.0500 6cef0f30cd0654b20000803fffffc741";
    /// The captured plane at the recorded point, flat at the low step's own
    /// 25.2500 m: the normal straight up and the height term `0x41ca0000`. This is
    /// the review's control's lesser side - "0° against 2° at that point failed the
    /// 1° rule" - paired against [`FABRICATED_MID_TWO`] at the same moved point.
    const LEG1_STEP_PLANE: &str = "00000000000000000000803f0000ca41";
    /// A plane the re-review fabricated over the new leg 1's recorded point at
    /// 4.000000 degrees: "changing only the plane at the recorded point (130.1919,
    /// 127.6233, 26.3000) and keeping its support at 25.2500 m". Derived, not
    /// captured, and the derivation is stated because the review held two things
    /// fixed while changing the third - the position and the support.
    ///
    /// The normal is `[sin 4 degrees, 0, cos 4 degrees]` about the walk line, each
    /// word rounded to f32 as a recording carries it; the depth is the normal's own
    /// Z times the 1.05 m between the position's 26.3000 and the held 25.2500,
    /// `1.0474414825439453`; and the height term is `normal . position - depth`,
    /// which is `34.27021789550781` and not 25.25 because a tilted plane's height
    /// term is measured along its own normal and not along Z. Read back the way
    /// [`recorded_plane`] reads it, at the row's own position, the tilt is 3.999978
    /// degrees - outside [`GROUND_DEGREES`]'s band and the ramp's, [`RAMP_PITCH_DEGREES`]
    /// plus or minus [`RAMP_FACE_DEGREES`] - so the reported tilt alone called it
    /// [`Face::Edge`], the support elevation is `25.249998092651367`, the held
    /// 25.2500 m after the depth term's own f32 rounding: 0.006233 m above the
    /// step's own top at 25.243765 m and inside [`FACE_TOLERANCE_METRES`]'s 12.5 mm
    /// by 6.3 mm, and the depth is `1.0474433898925781` after the height term's own
    /// rounding.
    ///
    /// The four words read little-endian are `0x3d8edc7b` = `0.06975647062063217`
    /// (sin 4 degrees), `0x00000000` = 0, `0x3f7f605c` = `0.9975640773773193`
    /// (cos 4 degrees) and `0x420914b4` = `34.27021789550781`.
    const FABRICATED_STEP_FOUR: &str = "7bdc8e3d000000005c607f3fb4140942";
    /// The same plane at the re-review's other tilt, 8.000000 degrees: "Normals
    /// tilted 4° and 8° produced zero failures". The same derivation, with
    /// `sin 8 degrees` = `0.13917310535907745`, a depth of `1.0397807359695435`
    /// and a height term of `43.12348175048828`, reading back a tilt of 7.999983
    /// degrees, a support elevation of `25.250001907348633`, 0.006237 m above the
    /// step's top, and a depth of `1.0397796630859375`. Its words are
    /// `0x3e0e8365`, `0x00000000`, `0x3f7d8235` and `0x422c7e72`.
    const FABRICATED_STEP_EIGHT: &str = "65830e3e0000000035827d3f727e2c42";
    /// The re-review's second reproduction, moved to the middle of the step: the
    /// same 4 degree plane anchored at (130.5000, 128.1000, 26.3000) with the
    /// support held at 25.2500 m, the height term `34.291709899902344` and the word
    /// `0x42092ab6`. The point reads back at 2.3647 m down the walk line and
    /// 0.4633 m across it, inside the step's footprint, on a support of
    /// `25.249998092651367`.
    const FABRICATED_MID_FOUR: &str = "7bdc8e3d000000005c607f3fb62a0942";
    /// The 8 degree plane at the same moved point: the height term
    /// `43.166358947753906`, the word `0x422caa5a`, the support
    /// `25.250001907348633`.
    const FABRICATED_MID_EIGHT: &str = "65830e3e0000000035827d3f5aaa2c42";
    /// The 2 degree plane at the moved point, the review's control: "while 0°
    /// against 2° at that point failed the 1° rule". Two degrees is inside
    /// [`GROUND_DEGREES`], so both sides of the control are [`Face::Ground`] from
    /// the reported tilt alone and the re-review's reading has nothing to take
    /// back: the failure is the table's own. `sin 2 degrees` =
    /// `0.03489949554204941`, a depth of `1.049359679222107` and a height term of
    /// `29.78900146484375`, reading back a tilt of 1.999978 degrees - which prints
    /// as 2.000 - a support of `25.25` and a depth of `1.0493602752685547`, 0.639
    /// mm from the captured plane's own 1.0499992370605469 and inside
    /// [`DEPTH_METRES`]'s 1 mm, so the one degree is the control's only failure.
    /// Its words are `0x3d0ef2c6`, `0x00000000`, `0x3f7fd814` and `0x41ee4fe0`.
    const FABRICATED_MID_TWO: &str = "c6f20e3d0000000014d87f3fe04fee41";
    /// The 4 degree plane for the no-walk case, at (128.0001, 128.0001, 26.3000)
    /// with the support held at 25.2500 m: the height term `34.117332458496094`,
    /// the word `0x42087826`, reading back a tilt of 3.999978 degrees and a
    /// support of `25.250001907348633`. Paired with leg 3's own arrival row at the
    /// same X and Y, it is a candidate at the step's own elevation in a recording
    /// whose positions carry no direction.
    const NO_WALK_FOUR: &str = "7bdc8e3d000000005c607f3f26780842";
    /// A vertical face: a normal along the walk line, 130.0 m down it, and the
    /// pin's `MaxSlopeAngle` refusing a 90 degree tilt.
    const WALL_FACE: &str = "0000803f000000000000000000000242";
    /// A forced landing, `ScenePresence.StopFlying` at Pin10 `7dbaf74dd6`: the
    /// method raises the avatar by `AvatarHeight / 6` and attaches
    /// `new Vector4(0, 0, 0, Z)` to it (`ScenePresence.cs` 2022 and 2024) so the
    /// client lands wherever the server put it, and `LLClientView.cs` 7108 writes
    /// that nonzero fourth component on the wire as it stands, because only an
    /// all-zero `Vector4` is replaced by `Vector4.UnitW`.
    ///
    /// The row below is the capture's own arrival Z, `25.9987`, raised by the
    /// legacy branch's `1.56f / 6f` = `0.25999999046325684`, which puts the sent
    /// position at `26.258699417114258` - the column `26.2587` - and leaves the
    /// height term the pin's formula computes at `25.998699188232422`, the Z the
    /// avatar had before the raise, whose word is `56fdcf41` little-endian. The
    /// normal is three zero words.
    const FORCED_LANDING: &str = "00000000000000000000000056fdcf41";
    /// A flat support 0.40 m higher than [`FLAT_ABOVE`]: the step the course stood
    /// at when this fixture was captured, 0.4 m of box beside the pin's 0.45 m
    /// `StepHeight` (`docs/found/Q834.md` 22).
    ///
    /// Q909 re-cut the course and gave it two steps at 0.25 m and 0.80 m, and
    /// [`COURSE_STEP_METRES`] moved to the lower one. This fixture keeps the 0.4 m it
    /// was captured at: it is a recording of the old course and not a claim about
    /// the new one, and 0.40 m is still three times [`STEP_RISE_METRES`], so every
    /// test below that climbs it still witnesses a step.
    ///
    /// The same normal straight up and the height term `25.80000114440918`, which
    /// is [`FLAT_ABOVE`]'s own plus 0.4 in f32 and prints as a 0.4000 m rise.
    const FLAT_ABOVE_RAISED: &str = "00000000000000000000803f6766ce41";
    /// A flat support 0.15 m higher than [`FLAT_ABOVE`]: the rise that sits between
    /// the threshold [`STEP_RISE_METRES`] gives now and the one it gave before Q909.
    ///
    /// The only fixture here whose height term is derived and not captured, so the
    /// derivation is stated: [`FLAT_ABOVE`]'s own distance term
    /// `25.400001525878906`, plus 0.15 in f32, is `25.55000114440918`, whose word
    /// is `6766cc41` little-endian against the captured [`FLAT_ABOVE_RAISED`]'s
    /// `6766ce41` - the two differ in one fixture, and the rise between the two
    /// flat supports prints as 0.1500 m. [`FORCED_LANDING`] above is derived the
    /// same way, from a captured Z and the pin's own formula.
    ///
    /// No recording carries a 0.15 m support change and none can: the course rezzes
    /// steps of 0.25 m and 0.80 m and nothing between them, so the gap this fixture
    /// sits in is a gap between two of the comparator's own constants and not a fact
    /// about any run. That is why the number is chosen and not measured, and what it
    /// is chosen to witness is `a_rise_between_the_two_thresholds`, further down.
    const FLAT_ABOVE_MID_RISE: &str = "00000000000000000000803f6766cc41";

    /// One recording, with the header the course run writes above `rows`. The
    /// count in the header is derived from `rows` and not stated beside it, so a
    /// fixture cannot disagree with itself the way the reader refuses one.
    fn recording(side: &str, rows: &str) -> String {
        let count = rows.lines().count();
        format!(
            "# Q830 physics-course pose samples\n\
             # side: {side}\n\
             # region: 6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
             # samples: {count}\n\
             # dropped: 0 against a bound of 4096\n\
             # columns: at_ms x y z plane - the plane is the 16 bytes the avatar block \
carried, in hex, unnormalised\n\
             {rows}"
        )
    }

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, text)
            .unwrap_or_else(|error| panic!("could not write {}: {error}", path.display()));
        path
    }

    fn compare_pair(dir: &Path, a: &str, b: &str) -> Report {
        let first = write(dir, "a.txt", a);
        let second = write(dir, "b.txt", b);
        compare(&first, &second)
            .unwrap_or_else(|error| panic!("the comparison was refused: {error}"))
    }

    /// The approach the reviewer's three reproductions add after [`CSHARP_ROWS`]:
    /// the avatar leaves the ground it arrived on at 4867 ms, carrying no plane.
    fn approach() -> String {
        format!("4867 130.4236 128.0953 26.1987 {AIRBORNE}\n")
    }

    /// The landing that ends it at 5070 ms, on the step's own flat support and
    /// 203 ms after the approach - two heartbeats of the pin's 91 ms frame.
    fn landing() -> String {
        format!("5070 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n")
    }

    /// The same rows with every receipt timestamp moved by `skew` milliseconds and
    /// nothing else moved: the order of the rows, their positions, their plane bytes
    /// and the number of them are untouched.
    ///
    /// This is the harness skew and not a run difference. A stamp is
    /// `self.armed.elapsed().as_millis()` at `tools/bot/src/scenario/observer.rs`
    /// 217, so two watching circuits that armed at different instants write the same
    /// block at different stamps and no row of either file says so; shifting every
    /// stamp on one side reproduces that without inventing a pose the course did not
    /// make. [`Recording::origin`] is what cancels it.
    fn shifted(rows: &str, skew: u64) -> String {
        rows.lines()
            .map(|line| {
                let (stamp, rest) = line
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a fixture row carries no stamp to shift: {line:?}"));
                let at_ms = stamp
                    .parse::<u64>()
                    .unwrap_or_else(|error| panic!("a fixture stamp is not a count: {error}"));
                format!("{} {rest}\n", at_ms + skew)
            })
            .collect()
    }

    /// The report's lines carrying one verdict word on one measure.
    fn selected(report: &Report, word: &str, measure: &str) -> Vec<String> {
        report
            .lines
            .iter()
            .filter(|line| line.starts_with(word) && line.contains(measure))
            .cloned()
            .collect()
    }

    fn transcript(report: &Report) -> String {
        report.lines.join("\n")
    }

    /// The measure of every line of a report, sorted so two reports can be
    /// compared as a multiset. A line that carries no measure - a header, a blank
    /// - is `None`, and `None` sorts before every `Some`.
    fn measures(report: &Report) -> Vec<Option<&'static str>> {
        let mut measures = report.measures.clone();
        measures.sort();
        measures
    }

    /// The same two recordings compared in both argument orders, and the demand
    /// that the verdict be the same.
    ///
    /// Q834's three findings have one cause between them: the two recordings were
    /// paired by their index in the file, and an index is a property of one
    /// recording and not of the pair, so a comparator that moves when the two
    /// files change place is reporting the command line. The reviewer's
    /// acceptance criterion is that reversing the arguments preserve the judgment,
    /// so every case in this module goes through here rather than through
    /// [`compare_pair`] alone, the old cases included.
    ///
    /// The demand is on the verdict and not on the transcript: the three counters
    /// and the measure of every line, read as a multiset. A line's place among two
    /// whose ordering key ties is decided by the pairing, and each side is named
    /// from the slot its file went into, so a transcript that swapped two lines of
    /// one measure for another is still the same verdict and the two sides have to
    /// be allowed to trade places.
    fn both_orders(dir: &Path, a: &str, b: &str) -> (Report, Report) {
        let forward = compare_pair(dir, a, b);
        let reversed = compare_pair(dir, b, a);
        let context = || {
            format!(
                "forward:\n{}\nreversed:\n{}",
                transcript(&forward),
                transcript(&reversed)
            )
        };
        assert_eq!(
            (forward.failures, forward.reported, forward.printed),
            (reversed.failures, reversed.reported, reversed.printed),
            "the verdict moved with the arguments:\n{}",
            context()
        );
        assert_eq!(
            measures(&forward),
            measures(&reversed),
            "the measures moved with the arguments:\n{}",
            context()
        );
        (forward, reversed)
    }

    /// The same demand on a refusal: the pair refuses the same way whichever slot
    /// each file went into.
    ///
    /// A refusal carries no verdict to compare - it has one message and no
    /// counters - but it has the same property [`both_orders`] is about, and it is
    /// the one a reader of the exit code depends on: a file the reader will not
    /// accept in the first argument has to be one it will not accept in the second,
    /// or the refusal is a property of the command line and not of the file.
    fn both_orders_refusal(first: &Path, second: &Path) -> String {
        let forward = compare(first, second)
            .err()
            .unwrap_or_else(|| panic!("the forward order accepted a pair this case refuses"));
        let reversed = compare(second, first)
            .err()
            .unwrap_or_else(|| panic!("the reversed order accepted a pair this case refuses"));
        assert_eq!(
            forward, reversed,
            "the refusal moved with the arguments:\nforward: {forward}\nreversed: {reversed}"
        );
        forward
    }

    /// The dispatch's green half: the C# recording against a second C# recording,
    /// one server, one course, two runs whose clocks drift 400–403 ms while their
    /// contacts stay put. Nothing here is outside its envelope, so the run is
    /// green and the exit code is the zero one.
    #[test]
    fn two_csharp_recordings_are_green() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-green");
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", CSHARP_ROWS),
            &recording("csharp", CSHARP_OTHER_ROWS),
        );
        assert_eq!(
            report.failures,
            0,
            "the two C# runs went red:\n{}",
            transcript(&report)
        );
        // They do differ, and the table gives those differences rows that are
        // not failures: the plane's bytes at sample 5 and 0.0428 m of position
        // on a sample in contact.
        assert!(
            report.reported >= 1,
            "nothing was reported:\n{}",
            transcript(&report)
        );
        // And the two sides are named apart, because a comparator that calls
        // both "csharp" cannot say which side is off.
        assert!(
            transcript(&report).contains("a (csharp)")
                && transcript(&report).contains("b (csharp)"),
            "the sides are not named:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// One offset, on the arrival: the dispatch says the arrival pose is
    /// compared exactly on all three axes and a difference is a failure, so the
    /// smallest step the file can carry, one digit of the fourth decimal at
    /// 0.1 mm, is already too much. That is a tenth of the millimetre the rows
    /// elsewhere in the same table allow, which is what makes this the arrival's
    /// own proof and not the standing row's.
    #[test]
    fn a_tenth_of_a_millimetre_on_the_arrival_fails() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-arrival");
        // One token of the arrival's block: its x, 127.9986 to 127.9987. Every
        // other byte of the two files is the same, so this is the only difference
        // the comparator can see.
        //
        // Both rows the opening block occupies are altered and not the first one
        // alone, because the capture received that block twice at the same
        // millisecond and a reader now drops the repeat: altering one row would
        // leave side a holding a seventh sample that side b does not, and every
        // sample after the arrival would then be read against a different one. The
        // two rows stay identical to each other, so the repeat is still a repeat
        // and both sides still hold six samples.
        let offset = CSHARP_ROWS.replacen("405 127.9986", "405 127.9987", 2);
        assert_ne!(
            offset, CSHARP_ROWS,
            "the offset did not land in the fixture"
        );
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &offset),
            &recording("csharp", CSHARP_ROWS),
        );
        // Both sides hold the same number of samples, so the arrival is the only
        // difference the comparator can see and nothing below it is read against a
        // different sample.
        assert!(
            selected(&report, "REPORT", "recording").is_empty(),
            "the two recordings did not hold the same number of samples:\n{}",
            transcript(&report)
        );
        let failures = selected(&report, "FAIL", "position");
        assert_eq!(
            failures.len(),
            1,
            "expected one failure:\n{}",
            transcript(&report)
        );
        assert!(
            failures[0].contains("the arrival pose"),
            "the failure is not the arrival's:\n{}",
            failures[0]
        );
        assert!(
            failures[0].contains("0.0001 m"),
            "the failure does not carry its size:\n{}",
            failures[0]
        );
        assert!(
            failures[0].contains("compared exactly on all three axes"),
            "the failure does not name the line it judges against:\n{}",
            failures[0]
        );
        dir.assert_removed();
    }

    /// One offset, on the collision plane: the height term of the plane the
    /// capture's third row carries, which is the second sample once the reader has
    /// dropped the repeat of the first, 2 mm further from the surface. The table's collision-plane row allows the
    /// height term 1 mm, so this is a failure under that row, and the feet
    /// height row for a standing avatar allows the same millimetre, so the same
    /// sample fails a second time. The normal is untouched and stays inside its
    /// degree, which is what makes the height term the measure under test.
    #[test]
    fn two_millimetres_of_plane_height_fails() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-plane");
        // The capture's third row's plane, whose last four bytes are its height term
        // at exponent 4:
        // 2 mm is 1049 mantissa steps of 2^-19 m there, so 0x3c109c becomes
        // 0x3c14b5 and the bytes read b514bc41.
        let offset = CSHARP_ROWS.replacen(
            "16dbbfbb16d0bdbbc7fd7f3f9c10bc41",
            "16dbbfbb16d0bdbbc7fd7f3fb514bc41",
            1,
        );
        assert_ne!(
            offset, CSHARP_ROWS,
            "the offset did not land in the fixture"
        );
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &offset),
            &recording("csharp", CSHARP_ROWS),
        );
        let planes = selected(&report, "FAIL", "collision plane");
        assert_eq!(
            planes.len(),
            1,
            "expected one plane failure:\n{}",
            transcript(&report)
        );
        assert!(
            planes[0].contains("the plane's height term within 1 mm"),
            "the plane failure is not the height term's:\n{}",
            planes[0]
        );
        assert!(
            planes[0].contains("sample 2"),
            "the plane failure does not name its sample:\n{}",
            planes[0]
        );
        // The same sample also fails the standing row, and the bytes note does
        // not claim the sample is inside its envelopes once a line has failed it.
        assert_eq!(
            report.failures,
            2,
            "expected two failures:\n{}",
            transcript(&report)
        );
        assert!(
            selected(&report, "REPORT", "collision plane").is_empty(),
            "a reported difference claims the sample is inside its envelopes:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// One offset, on the moment of a contact, with both witnesses agreeing.
    ///
    /// The real C# recording has no moment to move: C# never leaves the ground on
    /// this course, so the recording holds exactly one contact, the opening one,
    /// and the table has no row for that - Q830's first gap. A moment can only be
    /// judged when both sides have one to pair, so this pair is the captured rows
    /// with an airborne span and a landing appended to both, side b's span two
    /// samples longer and 406 ms later.
    ///
    /// Both witnesses have to agree before the row fails, and this fixture is the
    /// half of that rule where they do. The sample count used to decide on its own:
    /// the pair that carried the same millisecond on both landings and two
    /// observations more on one side failed the landing, and a watching circuit
    /// that received a block twice is not a server that moved an avatar two
    /// heartbeats late. The clock is not the witness either - a stamp is
    /// `armed.elapsed()` measured from each watcher's own arming, at
    /// `tools/bot/src/scenario/observer.rs` 217, and the two captured C# legs
    /// carry identical positions across blocks whose stamps differ by 400-403 ms -
    /// so a gap of two samples with a clock of zero is reported as a criterion
    /// these recordings cannot decide, and a gap of two samples with a clock wider
    /// than the pin's frame is failed. This is the second of the two.
    ///
    /// Source of the expectation: Q153d's row as `docs/found/Q834.md` 22 carries
    /// it, the pin's frame at `RegionServerDefaults.ini` 204 in `7dbaf74dd6`, the
    /// watcher's own stamp, and the rows from [`CSHARP_ROWS`]' captured C# legs.
    #[test]
    fn a_contact_two_samples_and_more_than_a_frame_apart_fails() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-moment");
        let landing = format!("5070 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let airborne = format!("4867 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        let side_a = format!("{airborne}{landing}");
        // Side b receives the same airborne block at three milliseconds and lands
        // 406 ms after side a does. The three blocks are not repeats of one
        // another - each carries its own stamp - so all three are kept and the
        // landing really is two samples further along on this side.
        let side_b = format!(
            "{airborne}\
             5161 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5262 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5476 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n"
        );
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &format!("{CSHARP_ROWS}{side_a}")),
            &recording("csharp", &format!("{CSHARP_ROWS}{side_b}")),
        );
        let moments = selected(&report, "FAIL", "contact moment");
        assert_eq!(
            moments.len(),
            1,
            "expected one contact-moment failure:\n{}",
            transcript(&report)
        );
        assert!(
            moments[0].contains("2 sample(s) and 406 ms apart"),
            "the failure does not name both witnesses:\n{}",
            moments[0]
        );
        assert!(
            moments[0].contains("more than one sample either side"),
            "the failure does not name the row it judges against:\n{}",
            moments[0]
        );
        assert!(
            moments[0].contains("wider than one frame of the pin"),
            "the failure does not say the clock agreed with the sample count:\n{}",
            moments[0]
        );
        // Nothing else differs: the two landings carry the same position and the
        // same plane, so the moment is the whole of the failure and not the first
        // of several.
        assert_eq!(
            report.failures,
            1,
            "the moment failure reached a measure the two sides agree on:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// The ramp's contact moment has no envelope, so it is printed and never
    /// judged: the dispatch's first gap answer. Both sides reach the ramp on the
    /// same sample, the moment pairs, and nothing goes red.
    #[test]
    fn a_ramp_contact_moment_is_printed_and_never_judged() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-ramp");
        let rows = format!(
            "4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5070 130.5942 128.0960 26.2487 {RAMP_FACE}\n"
        );
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &format!("{CSHARP_ROWS}{rows}")),
            &recording("csharp", &format!("{CSHARP_ROWS}{rows}")),
        );
        assert_eq!(
            report.failures,
            0,
            "a ramp moment went red:\n{}",
            transcript(&report)
        );
        let prints = selected(&report, "PRINT", "contact moment");
        assert!(
            prints
                .iter()
                .any(|line| line.contains("the contact moment on a ramp has no envelope")),
            "the ramp moment was not printed as unjudged:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// **A tilt the course rezzes no face at is an edge, named with its number and
    /// judged by nothing.**
    ///
    /// Q909's sixth item, and the class the old comparator had no word for. The
    /// classifier used to put [`OFF_PITCH_FACE`]'s 40.118 degrees with the ramp,
    /// because its tilt was nearer the ramp's pitch than to up, and the report had
    /// to say beside it that the course rezzes no such face - which is the finding
    /// `docs/found/Q153d.md` 141 records over six samples and closes "Not fixed;
    /// the proposed row is the edge exemption".
    ///
    /// The two bands define the classes and the course's geometry confirms them, so
    /// the sample is an edge and every measure that could have judged it prints
    /// instead. The number stays on the line, which is what made Q834's finding
    /// readable off a run and not only off the file, and no verdict rests on the
    /// sample in either direction: a 40 degree contact that agrees to the byte is not
    /// a pass, and one that differs is not a failure, because the table's own rows
    /// are scoped away from edges.
    ///
    /// Q909's first FIX left this sample where it was, and the test now says why.
    /// Its support elevation reads back as 26.151077 m against the 24.999849 m this
    /// leg's own arrival reports - 1.1512 m above it, and twenty-three times
    /// [`GROUND_FACE_METRES`] - so no face the course rezzes at `pitch: 0.0` holds it.
    /// Both are the comparator's own arithmetic and not a double-precision reading of
    /// it: `position.z - depth / normal.z` with `depth` the signed distance to the
    /// plane the block carries, every operand an f32 and every intermediate rounded to
    /// one, which is what [`Sample::support_elevation`] and [`Plane::above`] do. The
    /// first draft of this sentence carried 26.151076 and 24.999851, and those two are
    /// the same figures read in double precision - 26.15107645491242 and
    /// 24.999851116421254 - and not the ones the comparator prints. 24.999849319458008
    /// is the figure this file gives three times elsewhere, at [`COURSE_LEG1_ROWS`]'s
    /// own arrival and at the fabricated four-degree plane's.
    /// and the tilt is the whole of the evidence for an edge. What the FIX took away
    /// is the tilt's authority to be the *only* evidence: a support the course's own
    /// ground carries is flat ground at any tilt, and
    /// [`fabricated_tilt_no_longer_buys_an_exemption`] below is that case.
    #[test]
    fn a_tilt_the_course_did_not_rez_is_an_edge_and_is_judged_by_nothing() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-off-pitch");
        let rows = format!(
            "4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5070 130.5942 128.0960 26.2487 {OFF_PITCH_FACE}\n"
        );
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &format!("{CSHARP_ROWS}{rows}")),
            &recording("csharp", &format!("{CSHARP_ROWS}{rows}")),
        );
        let context = || transcript(&report);
        let coverage = selected(&report, "PRINT", "coverage");
        assert!(
            coverage
                .iter()
                .any(|line| line.contains("side a sample 8 at 40.118 degrees")
                    && line.contains("side b sample 8 at 40.118 degrees")),
            "the edge was not named with its tilt:\n{}",
            context()
        );
        assert!(
            coverage
                .iter()
                .any(|line| line.contains("an edge, not judged")
                    && line.contains("a tilt the course rezzes no face at")),
            "the readout does not say the course rezzes no such face:\n{}",
            context()
        );
        assert!(
            coverage
                .iter()
                .any(|line| line.contains("an edge: 1 sample(s) on side a and 1 on side b")),
            "the coverage section does not count the edge on both sides:\n{}",
            context()
        );
        // Every measure that reaches the sample prints it as an edge and not as a
        // verdict, and none of the three fails or reports it: "never counts it as
        // passed" reads in both directions, so a line that settled the sample in
        // either one would be a finding of this test and not a pass.
        for measure in ["collision plane", "position", "contact moment"] {
            let printed = selected(&report, "PRINT", measure);
            assert!(
                printed
                    .iter()
                    .any(|line| line.contains("sample 8") && line.contains("edge, not judged")),
                "the {measure} half did not print sample 8 as an edge, not judged:\n{}",
                context()
            );
            for verdict in ["FAIL", "REPORT"] {
                let judged = selected(&report, verdict, measure);
                assert!(
                    !judged.iter().any(|line| line.contains("sample 8")),
                    "the {measure} half settled sample 8 as {verdict}:\n{}",
                    context()
                );
            }
        }
        dir.assert_removed();
    }

    /// [`COURSE_LEG1_ROWS`] with sample 2's plane bytes replaced by `plane` and
    /// nothing else touched: the review's own edit, "I changed one plane in C# leg 1,
    /// at X 128.1716, Y 128.0084 ... I held the avatar position and support elevation
    /// of 25.0000 m fixed."
    ///
    /// The position column stays the captured row's, which is what makes the two
    /// tests below a comparison of the plane alone and not of a pose the course did
    /// not make. The stamp, the other four rows and the header are the file's.
    fn fabricated(plane: &str) -> String {
        let mut rows: Vec<String> = COURSE_LEG1_ROWS.lines().map(str::to_string).collect();
        let sample = rows
            .iter()
            .position(|row| row.contains("128.1716 128.0084"))
            .unwrap_or_else(|| {
                panic!("the captured leg carries no sample at the point the review named")
            });
        let head: Vec<String> = rows[sample]
            .split_whitespace()
            .take(4)
            .map(str::to_string)
            .collect();
        rows[sample] = head
            .into_iter()
            .chain([plane.to_string()])
            .collect::<Vec<_>>()
            .join(" ");
        rows.join("\n") + "\n"
    }

    /// The re-review's reproduction on the new leg 1: the captured rows with only
    /// the plane at the recorded point replaced. Mirrors [`fabricated`] against
    /// [`NEW_LEG1_ROWS`], and the row the review named keeps its stamp and its
    /// position: "changing only the plane at the recorded point (130.1919,
    /// 127.6233, 26.3000) and keeping its support at 25.2500 m".
    fn fabricated_step(plane: &str) -> String {
        fabricated_row(NEW_LEG1_ROWS, "130.1919 127.6233", plane, None)
    }

    /// The re-review's second reproduction: the same row moved to the middle of the
    /// step at (130.5000, 128.1000, 26.3000), keeping its stamp, and carrying the
    /// given plane. "Moving the point to the middle of the step ... gave the same
    /// false green" before the FIX; the moved point reads back 2.3647 m down the
    /// walk line and 0.4633 m across it, inside the step's footprint.
    fn fabricated_step_mid(plane: &str) -> String {
        fabricated_row(
            NEW_LEG1_ROWS,
            "130.1919 127.6233",
            plane,
            Some("130.5000 128.1000 26.3000"),
        )
    }

    /// One row of `rows` at the anchor's position rewritten to carry `plane`, and
    /// optionally moved to `position`. The anchor is the row's own position text,
    /// so the replacement is witnessed against the capture and not against an
    /// index, and the stamp is kept either way.
    fn fabricated_row(rows: &str, anchor: &str, plane: &str, position: Option<&str>) -> String {
        let mut rows: Vec<String> = rows.lines().map(str::to_string).collect();
        let sample = rows
            .iter()
            .position(|row| row.contains(anchor))
            .unwrap_or_else(|| {
                panic!("the captured leg carries no sample at the point the review named")
            });
        let mut cells: Vec<String> = rows[sample]
            .split_whitespace()
            .take(1)
            .map(str::to_string)
            .collect();
        match position {
            Some(position) => cells.extend(position.split_whitespace().map(str::to_string)),
            None => cells.extend(
                rows[sample]
                    .split_whitespace()
                    .skip(1)
                    .take(3)
                    .map(str::to_string),
            ),
        }
        cells.push(plane.to_string());
        rows[sample] = cells.join(" ");
        rows.join("\n") + "\n"
    }

    /// **A tilt inside the ground band is judged, and the review's lesser tilt
    /// produced one failure.**
    ///
    /// "A 2° tilt produced one failure." Two degrees is inside [`GROUND_DEGREES`], so
    /// this sample was [`Face::Ground`] before Q909's first FIX and is one after it:
    /// the geometry has nothing to take back, the reported tilt is already inside the
    /// band, and the failure is the table's own - "the normal within 1 degree on an
    /// isolated flat face, away from edges". One failure and not two, because the
    /// fabricated plane's depth sits 0.639 mm from the captured one and
    /// [`DEPTH_METRES`] is 1 mm.
    ///
    /// This is a guard on the FIX and not on the defect. The tilt that was always
    /// judged has to stay judged at the same count, or the exemption the FIX closes
    /// could have been bought by widening the band instead of taking the witness away
    /// from the tilt - and a band wide enough to reach the 165.4 mm the nearest
    /// genuine off-pitch contact in the saved run sits above its own arrival would
    /// refute that contact too, and with it the only list a cause hunt has to start
    /// from.
    #[test]
    fn a_fabricated_tilt_inside_the_band_is_still_judged() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q909-fabricated-two-degrees");
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &fabricated(FABRICATED_TWO_DEGREES)),
            &recording("csharp", COURSE_LEG1_ROWS),
        );
        let context = || transcript(&report);
        assert_eq!(
            report.failures,
            1,
            "the review measured one failure at 2 degrees and this pair produced {}:\n{}",
            report.failures,
            context()
        );
        let planes = selected(&report, "FAIL", "collision plane");
        assert_eq!(
            planes.len(),
            1,
            "the one failure is not on the plane row:\n{}",
            context()
        );
        assert!(
            planes[0].contains("normal is 2.")
                && planes[0].contains("the normal within 1 degree on an isolated flat face"),
            "the failure does not cite the table's one degree:\n{}",
            context()
        );
        // Nothing was taken back here: the reported tilt was already inside the band,
        // so the geometry witness had no candidate to read and the coverage section
        // carries no refutation. A line in this test would mean the band moved.
        assert!(
            !context().contains("carry a tilt outside both bands"),
            "the ground witness spoke on a sample whose tilt was inside the band:\n{}",
            context()
        );
        dir.assert_removed();
    }

    /// **A worse tilt on the same flat platform no longer turns a failure green.**
    ///
    /// The review's first FIX, in its own words: "A 4° tilt at exactly the same point
    /// produced zero failures and an edge exemption", against "A 2° tilt produced one
    /// failure" at the same position and the same held support elevation of 25.0000 m.
    /// Four degrees is outside [`GROUND_DEGREES`], so the reported tilt alone called
    /// the sample [`Face::Edge`], [`planes`] skipped the pair because the two classes
    /// differed, and the worse normal bought the lesser verdict.
    ///
    /// The witness that closes it is the course's own geometry and not the tilt: the
    /// fabricated plane's support elevation reads back as `25.000001907348633`, and
    /// [`PLATFORM`]'s top is rezzed at the terrain surface under the arrival this
    /// leg's own first row reports, 24.999849 m. A support there carrying a tilt
    /// outside both bands is a difference on a flat face, so the sample is
    /// [`Face::Ground`] on both sides, the pair is judged, and the table's one degree
    /// and its 1 mm both fail it - twice on the plane row and once on the feet row,
    /// which reads the same depth difference under "at most 1 mm of depth against an
    /// isolated flat face, away from edges".
    ///
    /// The review asked for this case to be retained: "Use independent evidence of an
    /// edge and retain this flat-platform case as a regression against the 1° rule."
    #[test]
    fn fabricated_tilt_no_longer_buys_an_exemption() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q909-fabricated-four-degrees");
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &fabricated(FABRICATED_FOUR_DEGREES)),
            &recording("csharp", COURSE_LEG1_ROWS),
        );
        let context = || transcript(&report);
        // The exemption is gone: the pair is read and not skipped, so no measure
        // prints it as an edge and the coverage section counts no edge on either side.
        for measure in ["collision plane", "position", "contact moment"] {
            assert!(
                !selected(&report, "PRINT", measure)
                    .iter()
                    .any(|line| line.contains("sample 2") && line.contains("edge, not judged")),
                "the {measure} half still exempts sample 2 as an edge:\n{}",
                context()
            );
        }
        assert!(
            selected(&report, "PRINT", "coverage")
                .iter()
                .any(|line| line.contains("an edge: 0 sample(s) on side a and 0 on side b")),
            "the coverage section still counts an edge:\n{}",
            context()
        );
        // And the witness says so beside the sample's own numbers, with both
        // elevations named: a refutation the report does not print is a class moved
        // in silence. The two figures are the ones the f32 arithmetic gives -
        // 25.000001907348633 against 24.999849319458008, which print to four places
        // as 25.0000 and 24.9998 and leave a gap of 0.0002 m inside a band of 0.050.
        assert!(
            selected(&report, "PRINT", "coverage")
                .iter()
                .any(|line| line.contains("side a sample 2")
                    && line.contains("4.000 degrees")
                    && line.contains("on a support 25.0000 m")
                    && line.contains("0.0002 m from the 24.9998 m the ground stands at")),
            "the refuted support is not named with its tilt and both elevations:\n{}",
            context()
        );
        // Three failures where the review measured zero. The plane row's one degree
        // fails the 4.000 degrees between the two normals, its 1 mm fails the
        // 2.560 mm between the two depths, and the feet row reads that same depth
        // difference under "at most 1 mm of depth against an isolated flat face, away
        // from edges" and fails it a third time.
        assert_eq!(
            report.failures,
            3,
            "the fabricated tilt was not judged at three failures:\n{}",
            context()
        );
        assert_eq!(
            (
                selected(&report, "FAIL", "collision plane").len(),
                selected(&report, "FAIL", "position").len(),
            ),
            (2, 1),
            "the three failures are not the plane row's two and the feet row's one:\n{}",
            context()
        );
        dir.assert_removed();
    }

    /// **The review's reproduction on the new leg, judged: 4 degrees against 8 at
    /// the recorded point no longer produces zero failures.**
    ///
    /// The re-review's first FIX, in its own words: "I compared two copies of the
    /// complete new Ferroan leg 1, changing only the plane at the recorded point
    /// (130.1919, 127.6233, 26.3000) and keeping its support at 25.2500 m. Normals
    /// tilted 4° and 8° produced zero failures. Sample 5 was called an edge on both
    /// sides." Both copies here are [`NEW_LEG1_ROWS`] with only that row's plane
    /// column changed, and the sample the review numbered is the fifth after the
    /// duplicate opening row compacts.
    ///
    /// Before the FIX the pair was skipped on both sides: each support reads back at
    /// the step's own 25.2500 m, the ground's band is the platform's and reaches no
    /// face above it, and the candidate stayed an edge judged by nothing. Now the
    /// point resolves against the step's footprint - 2.0367 m down the walk line,
    /// 0.0367 m inside its near face - and the supports sit 6.2 mm from the step's
    /// own top at 25.2438 m, inside [`FACE_TOLERANCE_METRES`]'s 12.5 mm, so both
    /// sides are [`Face::Ground`], the pair is judged, and the table's one degree
    /// and its 1 mm fail it three times: the plane row's normal at the 4.000
    /// degrees between the two, its 1 mm at the 7.66 mm between the two depths, and
    /// the feet row's "at most 1 mm of depth against an isolated flat face, away
    /// from edges" a third time.
    #[test]
    fn a_fabricated_tilt_on_the_step_is_judged() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q909-step-four-vs-eight");
        let (report, _) = both_orders(
            dir.path(),
            &recording("ferroan", &fabricated_step(FABRICATED_STEP_FOUR)),
            &recording("ferroan", &fabricated_step(FABRICATED_STEP_EIGHT)),
        );
        let context = || transcript(&report);
        // The exemption is gone on both sides: no measure prints sample 5 as an
        // edge, not judged. The leg's own three candidates still do, and are not
        // this assertion's subject.
        for measure in ["collision plane", "position", "contact moment"] {
            assert!(
                !selected(&report, "PRINT", measure)
                    .iter()
                    .any(|line| line.contains("sample 5") && line.contains("edge, not judged")),
                "the {measure} half still exempts sample 5 as an edge:\n{}",
                context()
            );
        }
        // Three failures where the review measured zero: the plane row's two and
        // the feet row's one.
        assert_eq!(
            report.failures,
            3,
            "the fabricated tilt on the step was not judged at three failures:\n{}",
            context()
        );
        assert_eq!(
            (
                selected(&report, "FAIL", "collision plane").len(),
                selected(&report, "FAIL", "position").len(),
            ),
            (2, 1),
            "the three failures are not the plane row's two and the feet row's one:\n{}",
            context()
        );
        assert!(
            selected(&report, "FAIL", "collision plane")
                .iter()
                .any(|line| line.contains("normal is 4.000 degrees")
                    && line.contains("the normal within 1 degree on an isolated flat face")),
            "the plane row does not fail the 4.000 degrees between the two normals:\n{}",
            context()
        );
        // The face refutation is named beside the sample's numbers on both sides,
        // with the step's own name, both elevations and the rise - the figures the
        // f32 arithmetic gives, printed at the four places the coverage prints.
        let coverage = selected(&report, "PRINT", "coverage");
        assert!(
            coverage.iter().any(|line| line
                .contains("2 support(s) carry a tilt outside both bands and sit on one of the flat faces")
                && line.contains("side a sample 5 at 4.000 degrees")
                && line.contains("on a support 25.2500 m")
                && line.contains("0.0062 m from the step's own top at 25.2438 m")
                && line.contains(
                    "the face the course rezzes 0.2500 m above the 24.9938 m the ground stands at on this side"
                )),
            "side a's refuted support is not named with the step and both elevations:\n{}",
            context()
        );
        assert!(
            coverage
                .iter()
                .any(|line| line.contains("side b sample 5 at 8.000 degrees")
                    && line.contains("on a support 25.2500 m")
                    && line.contains("0.0062 m from the step's own top at 25.2438 m")),
            "side b's refuted support is not named with the step and both elevations:\n{}",
            context()
        );
        // And the leg's own three candidates stay edges: the reading reached the
        // fabricated sample and none of the genuine ones beside it.
        assert!(
            coverage
                .iter()
                .any(|line| line.contains("an edge: 3 sample(s) on side a and 3 on side b")),
            "the coverage section does not count the leg's three candidates on each side:\n{}",
            context()
        );
        for (sample, tilt) in [
            ("sample 4", "36.024"),
            ("sample 10", "31.541"),
            ("sample 13", "23.483"),
        ] {
            assert!(
                coverage
                    .iter()
                    .any(|line| line.contains(&format!("side a {sample} at {tilt} degrees"))),
                "the edge list no longer names side a {sample} at {tilt} degrees:\n{}",
                context()
            );
        }
        dir.assert_removed();
    }

    /// **The review's second reproduction, moved to the middle of the step, and
    /// its control.**
    ///
    /// "Moving the point to the middle of the step at (130.5000, 128.1000) gave the
    /// same false green, while 0° against 2° at that point failed the 1° rule."
    /// The moved point reads back 2.3647 m down the walk line and 0.4633 m across
    /// it - inside the step's footprint at its middle - so the same reading takes
    /// the 4 and 8 degree supports back and the pair is judged at the same three
    /// failures, named the same way.
    ///
    /// The control is the review's own lesser half: flat against 2 degrees at the
    /// same moved point fails the table's one degree once and once only. Two
    /// degrees is inside [`GROUND_DEGREES`], both sides are [`Face::Ground`] from
    /// the reported tilt alone, the geometry has nothing to take back, and the
    /// depths sit 0.639 mm apart inside [`DEPTH_METRES`]'s 1 mm - so the one
    /// failure is the normal's and the FIX changes nothing here.
    #[test]
    fn the_middle_of_the_step_is_judged_too() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q909-step-middle");
        let (report, _) = both_orders(
            dir.path(),
            &recording("ferroan", &fabricated_step_mid(FABRICATED_MID_FOUR)),
            &recording("ferroan", &fabricated_step_mid(FABRICATED_MID_EIGHT)),
        );
        let context = || transcript(&report);
        assert_eq!(
            report.failures,
            3,
            "the moved reproduction was not judged at three failures:\n{}",
            context()
        );
        assert_eq!(
            (
                selected(&report, "FAIL", "collision plane").len(),
                selected(&report, "FAIL", "position").len(),
            ),
            (2, 1),
            "the three failures are not the plane row's two and the feet row's one:\n{}",
            context()
        );
        assert!(
            selected(&report, "PRINT", "coverage")
                .iter()
                .any(|line| line.contains("side a sample 5 at 4.000 degrees")
                    && line.contains("0.0062 m from the step's own top at 25.2438 m")
                    && line.contains("side b sample 5 at 8.000 degrees")),
            "the moved point's refutations are not named:\n{}",
            context()
        );
        dir.assert_removed();

        // The control: the review's 0° against 2° at the same moved point.
        let dir = ferroan_testkit::TempDir::new("ferroan-q909-step-middle-control");
        let (report, _) = both_orders(
            dir.path(),
            &recording("ferroan", &fabricated_step_mid(LEG1_STEP_PLANE)),
            &recording("ferroan", &fabricated_step_mid(FABRICATED_MID_TWO)),
        );
        let context = || transcript(&report);
        assert_eq!(
            report.failures,
            1,
            "the control did not fail the one degree once:\n{}",
            context()
        );
        let planes = selected(&report, "FAIL", "collision plane");
        assert_eq!(
            planes.len(),
            1,
            "the control's one failure is not on the plane row:\n{}",
            context()
        );
        assert!(
            planes[0].contains("normal is 2.000 degrees"),
            "the control does not cite the table's one degree:\n{}",
            context()
        );
        // Nothing was taken back: two degrees is inside the band from the reported
        // tilt alone, so no refutation prints on either side.
        assert!(
            !context().contains("sit on one of the flat faces")
                && !context().contains("sit within 0.050 m of the ground"),
            "the geometry reading spoke on a sample whose tilt was inside the band:\n{}",
            context()
        );
        dir.assert_removed();
    }

    /// **The new leg 3 compared with itself: its three candidates stay edges.**
    ///
    /// Leg 3 of the new set carries the saved run's tightest genuine rim contact:
    /// sample 4 after the duplicate opening row compacts, at 29.170 degrees, sits
    /// inside the step's own footprint - 2.0416 m down the walk line, 0.0416 m past
    /// its near face - on a support 18.3 mm above the step's own top and 5.8 mm
    /// outside [`FACE_TOLERANCE_METRES`]'s band. The footprint alone would take it
    /// back and the band alone would not; both conditions together leave it, and
    /// samples 11 and 14 - on the ramp's footprint and past every face - leave with
    /// it. A self-comparison fails nothing, and the coverage section still names
    /// all three beside their tilts.
    #[test]
    fn the_new_leg_three_candidates_stay_edges() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q909-new-leg-three");
        let (report, _) = both_orders(
            dir.path(),
            &recording("ferroan", NEW_LEG3_ROWS),
            &recording("ferroan", NEW_LEG3_ROWS),
        );
        let context = || transcript(&report);
        assert_eq!(
            report.failures,
            0,
            "the leg's self-comparison went red:\n{}",
            context()
        );
        let coverage = selected(&report, "PRINT", "coverage");
        assert!(
            coverage
                .iter()
                .any(|line| line.contains("an edge: 3 sample(s) on side a and 3 on side b")),
            "the coverage section does not count the leg's three candidates on each side:\n{}",
            context()
        );
        for (sample, tilt) in [
            ("sample 4", "29.170"),
            ("sample 11", "24.797"),
            ("sample 14", "21.817"),
        ] {
            assert!(
                coverage
                    .iter()
                    .any(|line| line.contains(&format!("side a {sample} at {tilt} degrees"))),
                "the edge list no longer names side a {sample} at {tilt} degrees:\n{}",
                context()
            );
        }
        assert!(
            !context().contains("sit on one of the flat faces")
                && !context().contains("sit within 0.050 m of the ground"),
            "a genuine rim contact was taken back as a face or platform difference:\n{}",
            context()
        );
        dir.assert_removed();
    }

    /// **The new leg 2 compared with itself: the in-band candidate stays an edge
    /// because the footprint holds it.**
    ///
    /// Leg 2's sample 10 is the tightest witness that both conditions carry weight:
    /// at 31.541 degrees its support reads back 12.3 mm below the step's own top -
    /// 0.16 mm inside a band of 12.5 - and only the footprint excludes it, at
    /// 3.9379 m down the walk line, 0.94 m past the step's far edge at 3.0 m.
    /// Sample 4 is the other half of the pair: 2.5 mm above the top, inside the
    /// band, 0.13 m before the near edge. A self-comparison fails nothing and
    /// neither moves.
    #[test]
    fn the_new_leg_two_candidates_stay_edges() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q909-new-leg-two");
        let (report, _) = both_orders(
            dir.path(),
            &recording("ferroan", NEW_LEG2_ROWS),
            &recording("ferroan", NEW_LEG2_ROWS),
        );
        let context = || transcript(&report);
        assert_eq!(
            report.failures,
            0,
            "the leg's self-comparison went red:\n{}",
            context()
        );
        let coverage = selected(&report, "PRINT", "coverage");
        assert!(
            coverage
                .iter()
                .any(|line| line.contains("an edge: 3 sample(s) on side a and 3 on side b")),
            "the coverage section does not count the leg's three candidates on each side:\n{}",
            context()
        );
        for (sample, tilt) in [
            ("sample 4", "36.024"),
            ("sample 10", "31.541"),
            ("sample 13", "23.483"),
        ] {
            assert!(
                coverage
                    .iter()
                    .any(|line| line.contains(&format!("side a {sample} at {tilt} degrees"))),
                "the edge list no longer names side a {sample} at {tilt} degrees:\n{}",
                context()
            );
        }
        assert!(
            !context().contains("sit on one of the flat faces")
                && !context().contains("sit within 0.050 m of the ground"),
            "a genuine rim contact was taken back as a face or platform difference:\n{}",
            context()
        );
        dir.assert_removed();
    }

    /// **A recording whose positions carry no direction takes no candidate back.**
    ///
    /// The face reading needs the walk frame, and a recording whose rows all sit at
    /// the same point has none: [`walk_frame`] returns `None` on its distance guard
    /// and the candidate stays what its plane says it is. The review's 4 degrees at
    /// the step's own elevation is here on leg 3's own arrival X and Y, with no
    /// second position to give a direction, 0.25 m above the ground the arrival
    /// reports - outside the platform's band, and no face to resolve against - so
    /// it stays an edge judged by nothing.
    #[test]
    fn a_recording_with_no_walk_takes_no_candidate_back() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q909-no-walk");
        let rows = format!(
            "402 128.0001 128.0001 26.0498 eb8b1fbc54b4243c94f97f3f344dc841\n\
             4666 128.0001 128.0001 26.3000 {NO_WALK_FOUR}\n"
        );
        let (report, _) = both_orders(
            dir.path(),
            &recording("ferroan", &rows),
            &recording("ferroan", &rows),
        );
        let context = || transcript(&report);
        assert_eq!(
            report.failures,
            0,
            "the no-walk self-comparison went red:\n{}",
            context()
        );
        let coverage = selected(&report, "PRINT", "coverage");
        assert!(
            coverage
                .iter()
                .any(|line| line.contains("an edge: 1 sample(s) on side a and 1 on side b")),
            "the coverage section does not count the candidate on each side:\n{}",
            context()
        );
        assert!(
            coverage.iter().any(|line| {
                line.contains("side a sample 2 at 4.000 degrees")
                    && line.contains("side b sample 2 at 4.000 degrees")
            }),
            "the edge list does not name the candidate on both sides:\n{}",
            context()
        );
        assert!(
            !context().contains("sit on one of the flat faces")
                && !context().contains("sit within 0.050 m of the ground"),
            "a candidate was taken back in a recording whose positions give no frame:\n{}",
            context()
        );
        dir.assert_removed();
    }

    /// A wall's contact moment stays a reported difference, in the table's own
    /// words: the dispatch's second gap answer. Both recordings here carry the same
    /// fabricated wall sample on the same step, the moment pairs, and it is reported
    /// and not failed. The course rezzes a wall again - the re-review's third FIX
    /// put it back with an approach that walks the walker into it - but the two
    /// recordings this test feeds are fabricated rows, and a recorded wall moment
    /// is reported for the same reason the table gives it: the solver's manifold
    /// choice and the order of simultaneous contacts are under the hard wait.
    #[test]
    fn a_wall_contact_moment_is_reported_and_not_failed() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-wall");
        let rows = format!(
            "4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5070 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5273 130.5942 128.0960 26.1987 {WALL_FACE}\n"
        );
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &format!("{CSHARP_ROWS}{rows}")),
            &recording("csharp", &format!("{CSHARP_ROWS}{rows}")),
        );
        assert_eq!(
            report.failures,
            0,
            "a wall moment went red:\n{}",
            transcript(&report)
        );
        let reports = selected(&report, "REPORT", "contact moment");
        assert!(
            reports
                .iter()
                .any(|line| line.contains("a reported difference and not a failure")),
            "the wall moment was not reported under the hard wait:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// A recording that met nothing but flat ground exercises three of the
    /// table's rows and none of the others, and the report says so rather than
    /// letting an empty section read as a passing one.
    #[test]
    fn coverage_names_the_rows_a_recording_exercised() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-coverage");
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", CSHARP_ROWS),
            &recording("csharp", CSHARP_ROWS),
        );
        let lines = selected(&report, "PRINT", "coverage");
        assert!(
            lines
                .iter()
                .any(|line| line.contains("flat ground: 6 sample(s) on side a and 6 on side b")),
            "the samples on flat ground were not counted:\n{}",
            transcript(&report)
        );
        for face in ["the ramp", "a wall", "no plane computed"] {
            assert!(
                lines.iter().any(|line| line.contains(&format!("{face}:"))
                    && line.contains("unjudged here and not passed")),
                "{face} was not marked unjudged:\n{}",
                transcript(&report)
            );
        }
        // What a pose-samples file cannot carry is said outright, so naming a row a
        // face reaches is not read as though the run judged it - and the step verdict
        // the support elevation now reaches is named in the same breath, with the
        // two samples it is read off and not a later one, so it is not left
        // unclaimed in the other direction either.
        for claim in [
            "no collider, no recipient, no contact point and no support class the server itself \
reported",
            "the step-up or step-down or no-step verdict on the pair of samples beside it and off \
no later one",
            "2 percent on steady horizontal speed is a speed and not a per-sample difference",
        ] {
            assert!(
                lines.iter().any(|line| line.contains(claim)),
                "the coverage section does not say {claim:?}:\n{}",
                transcript(&report)
            );
        }
        dir.assert_removed();
    }

    /// The bound on the bytes one recording holds, reported through
    /// `ferroan_diag` under its own id before the read refuses. The reader stops
    /// at the bound plus one byte and refuses past it, so the two files below are
    /// the whole of the boundary and not one side of it: one at the bound is read
    /// and judged, and one byte over it — the smallest file the reader refuses —
    /// names the id and leaves one readout behind. Both are the honest recording
    /// plus blank lines, which the reader skips, so the only thing that differs
    /// between them is one byte of length and neither is a shape the course run
    /// could not have written.
    #[test]
    fn an_oversized_recording_is_refused_under_its_limit() {
        /// One refusal under this id, read back as a delta and not an absolute:
        /// the counter is process-global and libtest runs a crate's tests on
        /// several threads, so a test here may share the process with one there.
        fn refusals() -> u64 {
            let row = concat!(
                "ferroan_limit_hits_total{limit=\"live.course-samples-bytes\",",
                "action=\"refuse\"} ",
            );
            ferroan_diag::metrics()
                .lines()
                .find_map(|line| line.strip_prefix(row))
                .and_then(|count| count.trim().parse().ok())
                .unwrap_or(0)
        }

        let dir = ferroan_testkit::TempDir::new("ferroan-q834-bound");
        let honest = recording("csharp", CSHARP_ROWS);
        let mut at_bound = honest.clone();
        while (at_bound.len() as u64) + 1 < SAMPLES_LIMIT {
            at_bound.push('\n');
        }
        at_bound.push('\n');
        assert_eq!(
            at_bound.len() as u64,
            SAMPLES_LIMIT,
            "the inside fixture is not at the bound"
        );
        let second = write(dir.path(), "b.txt", &honest);
        let inside = write(dir.path(), "a.txt", &at_bound);
        let report = compare(&inside, &second).unwrap_or_else(|error| {
            panic!("a recording at the bound was refused for its length: {error}")
        });
        assert_eq!(
            report.failures,
            0,
            "a recording at the bound went red:\n{}",
            transcript(&report)
        );
        // The bound is a property of the file and not of the slot it went into, so
        // the same pair is read with the two files exchanged. This one comparison is
        // not through [`both_orders`] because the case is the bound and not a
        // verdict: the file at the bound is 1 MiB of blank lines and the transcript
        // of the pair is not what is being asserted on.
        assert!(
            compare(&second, &inside).is_ok(),
            "the bound refused the same pair with the two files exchanged"
        );

        let over = format!("{at_bound}\n");
        assert_eq!(
            over.len() as u64,
            SAMPLES_LIMIT + 1,
            "the outside fixture is not one byte over the bound"
        );
        let outside = write(dir.path(), "c.txt", &over);
        let before = refusals();
        let error = both_orders_refusal(&outside, &second);
        assert!(
            error.contains(ferroan_diag::LIVE_COURSE_SAMPLES_BYTES),
            "the refusal does not name its limit id: {error}"
        );
        assert!(
            refusals() > before,
            "the refusal left no readout under its id: {error}"
        );
        dir.assert_removed();
    }

    /// A plane column of 32 bytes that is not 32 ASCII characters: eight emoji are
    /// 32 bytes and no hex digits, so the length check passes it and a reader
    /// that sliced the `&str` at even byte offsets panics mid-token instead of
    /// refusing it. The recording is outside input, and a panic is not a refusal.
    #[test]
    fn a_plane_column_of_multibyte_bytes_is_refused_and_not_sliced() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-multibyte");
        let emoji = "\u{1F600}".repeat(8);
        assert_eq!(emoji.len(), 32, "the fixture is not 32 bytes");
        let honest = recording("csharp", CSHARP_ROWS);
        let altered = format!("405 127.9986 127.9986 26.0498 {emoji}");
        let text = honest.replacen(
            "405 127.9986 127.9986 26.0498 018c1fbc1fb4243c95f97f3f304dc841",
            &altered,
            1,
        );
        assert_ne!(text, honest, "the fixture's column was not altered");
        let first = write(dir.path(), "a.txt", &text);
        let second = write(dir.path(), "b.txt", &honest);
        let error = both_orders_refusal(&first, &second);
        assert!(
            error.contains("a plane column carries"),
            "the refusal does not name the column: {error}"
        );
        assert!(
            error.contains("line 7"),
            "the refusal does not name the line: {error}"
        );
        dir.assert_removed();
    }

    /// A plane column of 32 hex digits that decodes to a component which is not
    /// a number: a quiet NaN in the distance term, and an infinity in the
    /// normal's first word. Every judgement this comparator makes is a `>`
    /// against a number, and each of those is false against a NaN, so a
    /// corrupt plane would sit inside the 1 mm depth envelope and inside a
    /// degree of tilt and the comparison would print green over a recording no
    /// region could have written. [`recorded_plane`] is the only thing between
    /// such a column and that green run, so this is the test that says the
    /// refusal is load-bearing: delete its finiteness check and this goes red.
    #[test]
    fn a_plane_column_decoding_to_a_non_finite_is_refused_and_not_judged() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-nonfinite");
        let honest = recording("csharp", CSHARP_ROWS);
        let honest_column = "018c1fbc1fb4243c95f97f3f304dc841";
        let honest_row = format!("405 127.9986 127.9986 26.0498 {honest_column}");
        assert!(
            honest.contains(&honest_row),
            "the fixture's honest row is not the one this test alters"
        );
        // The four words of the column, little-endian, as `Vector4` holds them:
        // the normal's x, y and z, then the distance term. `0000c07f` is
        // 0x7fc00000, the quiet NaN, in the distance term — the word a depth is
        // read from — and `0000807f` is 0x7f800000, infinity, in the first.
        for (column, byte, defect) in [
            (
                "018c1fbc1fb4243c95f97f3f0000c07f",
                12,
                "a NaN in the distance term",
            ),
            (
                "0000807f1fb4243c95f97f3f304dc841",
                0,
                "an infinity in the normal's first word",
            ),
        ] {
            assert_eq!(column.len(), 32, "the fixture is not 32 characters");
            let altered_row = format!("405 127.9986 127.9986 26.0498 {column}");
            let text = honest.replacen(&honest_row, &altered_row, 1);
            assert_ne!(text, honest, "the fixture's column was not altered");
            let first = write(dir.path(), "a.txt", &text);
            let second = write(dir.path(), "b.txt", &honest);
            let error = both_orders_refusal(&first, &second);
            assert!(
                error.contains("non-finite"),
                "the refusal does not name the defect for {defect}: {error}"
            );
            assert!(
                error.contains(&format!("byte {byte}")),
                "the refusal does not name the word for {defect}: {error}"
            );
            assert!(
                error.contains("line 7"),
                "the refusal does not name the line for {defect}: {error}"
            );
        }
        dir.assert_removed();
    }

    /// A file whose declared count disagrees with the rows it carries is refused
    /// by name and not truncated to either, which is the bound's own claim that
    /// the sample count needs no limit of its own: the bytes carry the growth and
    /// the header carries the claim, and a file failing either is refused.
    #[test]
    fn a_declared_count_that_disagrees_with_the_rows_is_refused() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-declared");
        let honest = recording("csharp", CSHARP_ROWS);
        let text = honest.replacen("# samples: 7", "# samples: 8", 1);
        assert_ne!(text, honest, "the fixture's header was not altered");
        let first = write(dir.path(), "a.txt", &text);
        let second = write(dir.path(), "b.txt", &honest);
        let error = both_orders_refusal(&first, &second);
        assert!(
            error.contains("declares 8 samples and carries 7"),
            "the refusal does not name both counts: {error}"
        );
        dir.assert_removed();
    }

    /// **A recording with no samples is refused, and no index is taken on one.**
    ///
    /// The reviewer's reading of the empty case was that [`distinct`] can empty a
    /// list that is not empty, that the `is_empty` refusal sits after the two
    /// [`header`] calls, and that [`arrival`] then reads `&a.samples[0]`, so a
    /// file inside [`SAMPLES_LIMIT`] reaches an index panic before any guard can
    /// refuse it. Four points of that are checkable against the file and none
    /// holds: [`read_recording`] skips a blank line before it tests for a `#`, so
    /// an all-blank file never reaches a row parse; it then refuses a file with
    /// no `#` line for stating no side; it calls [`leading_run`], which takes
    /// `samples.first()` and returns 0, *before* [`distinct`]; and `distinct`
    /// retains the first of every key, so a non-empty list cannot be emptied by
    /// it. The one part that is true is the ordering: the refusal does sit after
    /// the two [`header`] calls, and it is harmless there, because [`header`]
    /// reads `samples.len()` and indexes nothing, while the two places that do
    /// read `samples[0]` are [`arrival`] and [`contacts`], both called below the
    /// guard. The coverage under that reading is the part that is real, though -
    /// nothing else in this module ran the comparator on a recording with no
    /// samples - so this is that test, over the four shapes the reviewer's own
    /// probe reached.
    ///
    /// The demand is the one every other case carries, and it is what changed the
    /// refusal's wording. The two files are now listed by their own path and not
    /// by the slot each went into, so exchanging the arguments gives one message
    /// and not two; before this test the refusal read "a.txt and b.txt hold 0 and
    /// 6 samples", which is a different string in the reversed order, so the
    /// refusal describing the pair was the only one in the file that moved with
    /// the command line. No test asserted the old wording and no document quoted
    /// it, so the change is not a contract change; this doc comment is the only
    /// place in the tree it appears. The refusal now carries both of each file's
    /// counts as well as one of them, in the header's own words, because rows and
    /// samples judged are different numbers and the file's own header states the
    /// first while the comparison pairs the second.
    ///
    /// Source of the expectation: [`CSHARP_ROWS`]' own captured rows, for both the
    /// recording the empty one is run against and the repeated row the fourth
    /// shape carries, and [`read_recording`]'s own refusal of a file with no `#`
    /// line for the two shapes that never reach a judgement at all.
    #[test]
    fn a_recording_with_no_samples_is_refused_and_not_indexed() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-no-samples");
        let honest = recording("csharp", CSHARP_ROWS);
        let valid = write(dir.path(), "valid.txt", &honest);

        // Three shapes that carry no samples at all. The first two carry no `#`
        // line, so the reader refuses each for stating no side; the third
        // declares the zero it carries, which is the one way to reach `compare`
        // with an empty list rather than being refused inside the reader.
        let declares_none = recording("csharp", "");
        for (name, empty) in [
            ("zero-bytes", ""),
            ("blank-lines", "\n\n\n"),
            ("declares-none", declares_none.as_str()),
        ] {
            let path = write(dir.path(), name, empty);
            let error = both_orders_refusal(&path, &valid);
            if name == "declares-none" {
                // The refusal in `compare` describes the pair, so both files and
                // both counts are in it and neither depends on the slot.
                assert!(
                    error.contains(name) && error.contains("valid.txt"),
                    "the refusal does not name both files: {error}"
                );
                assert!(
                    error.contains("carries 0 rows and 0 samples judged"),
                    "the refusal does not say the file carries nothing: {error}"
                );
                // Seven rows and six samples judged, because the fixture's first
                // two rows are the same observation and `distinct` drops one. Both
                // numbers are in the refusal so that a reader holding the file,
                // whose own header says `# samples: 7`, is not left thinking it is
                // corrupt: the count the comparison pairs is the one after the drop.
                assert!(
                    error.contains("carries 7 rows and 6 samples judged"),
                    "the refusal does not give the other file's two counts: {error}"
                );
            } else {
                // The two reader refusals name the one file that broke, and they
                // are symmetric without the rule above because the file that broke
                // is the same file in either order: exchanging the arguments
                // exchanges which one is read first, and the other one reads fine.
                assert!(
                    error.contains(name) && error.contains("states no side"),
                    "the refusal does not name the file or its missing side for {name}: {error}"
                );
                assert!(
                    !error.contains("valid.txt"),
                    "the refusal names a file that read fine, so it is describing the \
                     command line and not the file: {error}"
                );
            }
        }

        // The fourth shape is the one that would have had to empty a non-empty
        // list: four rows carrying the same observation. `distinct` keeps the
        // first and drops three, so what reaches the comparison is one sample and
        // not none, and the run judges it rather than refusing it - in both
        // orders, which is the answer to the panic the reading predicted.
        let first_row = CSHARP_ROWS
            .lines()
            .next()
            .expect("the fixture carries no rows");
        let all_the_same = [first_row; 4].join("\n");
        let repeats = recording("csharp", &all_the_same);
        let (report, _) = both_orders(dir.path(), &repeats, &honest);
        assert_eq!(
            report.failures,
            0,
            "a recording whose four rows are all the same failed:\n{}",
            transcript(&report)
        );
        assert!(
            transcript(&report).contains("4 rows, 1 samples judged, 3 repeated dropped"),
            "the report does not say what became of the repeats:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// **An identical Pin10 landing plane fails against itself.**
    ///
    /// `ScenePresence.StopFlying` at Pin10 `7dbaf74dd6` raises the avatar by
    /// `AvatarHeight / 6` and attaches `new Vector4(0, 0, 0, Z)` to force the
    /// client to land (`ScenePresence.cs` 2022 and 2024), and `LLClientView.cs`
    /// 7108 puts that nonzero fourth component on the wire as it stands, because
    /// only an all-zero `Vector4` becomes `Vector4.UnitW`. The plane therefore
    /// arrives with a zero normal, and a zero normal is what this comparator read
    /// as a vertical face: the class called it a wall and the angle between two
    /// identical zero normals came out 180 degrees, so the capture compared with
    /// itself failed at the forced landing and exited 1.
    ///
    /// A forced landing names no surface - the pin's own comment says it lands the
    /// avatar regardless of the actual situation - so no slope belongs to it and
    /// no angle may be read off it. What it does carry is the height term and the
    /// position, and those are what is compared here.
    ///
    /// Source of the expectation: the pin's two cited files at `7dbaf74dd6` for
    /// the shape of the plane, and [`CSHARP_ROWS`]' own captured arrival Z,
    /// `25.9987`, for the height the raise leaves behind.
    #[test]
    fn an_identical_forced_landing_does_not_fail_against_itself() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-forced");
        let rows = format!("{CSHARP_ROWS}5270 130.2530 128.0946 26.2587 {FORCED_LANDING}\n");
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &rows),
            &recording("csharp", &rows),
        );
        assert_eq!(
            report.failures,
            0,
            "one recording compared with itself failed:\n{}",
            transcript(&report)
        );
        let text = transcript(&report);
        assert!(
            !text.contains("180.000 degrees"),
            "two identical zero normals were given an angle:\n{text}"
        );
        let walls = selected(&report, "PRINT", "coverage")
            .iter()
            .find(|line| line.starts_with("PRINT") && line.contains("a wall:"))
            .cloned()
            .unwrap_or_default();
        assert!(
            walls.contains("0 sample(s) on side a and 0 on side b"),
            "the forced landing was counted as a wall: {walls}"
        );
        assert!(
            selected(&report, "PRINT", "collision plane")
                .iter()
                .any(|line| line.contains("forced landing")),
            "the report does not say what state it preserved:\n{text}"
        );
        dir.assert_removed();
    }

    /// **A missed 0.40 m step passes.**
    ///
    /// The fixture raises a flat support 0.40 m, which is the box
    /// [`FLAT_ABOVE_RAISED`] carries and the step Q834's course rezzed before Q909
    /// re-cut it to 0.25 m, and `docs/found/Q834.md` 22 carries Q153d's row for it:
    /// "obstacle collision / a step and a landing: the sample at which the
    /// transition happens either side by one heartbeat".
    /// Raising both Z and the horizontal plane's height term by 0.40 m on one side
    /// for four consecutive samples leaves side B at ground level: the two heights
    /// cancel in the depth comparison, the transition detector sees flat ground on
    /// both sides of the step, and the run prints four 0.4000 m differences and
    /// exits 0 with no step moment at all.
    ///
    /// The step is witnessed by the support elevation - the Z of the plane point
    /// directly below the position, which for a flat support is the height term -
    /// and by the position rising with it, and it is read off the two samples
    /// directly around the climb and off no later one.
    ///
    /// The rule before this one also asked whether the avatar was *still* up, by
    /// taking the lowest flat support anywhere after the climb, and a course that
    /// goes back to ground level - which is what a walker leaving the one-metre-long
    /// box at `tools/bot/src/scenario/physics_course.rs` 348 does - vetoed a climb
    /// the two samples beside it had already witnessed. Appending one identical
    /// ground-level sample to both sides of this pair turned exit 1 into exit 0 and
    /// took the step event with it, leaving the four 0.4000 m position differences
    /// and no event to explain them. A climb the avatar comes back off now reads as
    /// a step up and then a step down, which is what the file says happened, and
    /// `a_step_down_is_derived_and_reported_and_never_failed` is that second half.
    ///
    /// Source of the expectation: Q153d's table row as `docs/found/Q834.md` 22
    /// carries it, the 0.40 m from [`FLAT_ABOVE_RAISED`]' captured term, and the
    /// plane bytes from [`CSHARP_ROWS`]' captured C# rows.
    #[test]
    fn a_step_up_the_other_side_misses_fails_the_step_row() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-step");
        let landing = format!("5070 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let airborne = format!("4867 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        // Side B walks on at the level the landing put it on. Side A is raised
        // 0.40 m for four consecutive samples, in Z and in the plane's height term
        // together, so the depth each side sits above its own support is identical
        // and the step is invisible to every measure this comparator had.
        let mut side_a = String::new();
        let mut side_b = String::new();
        for ms in [5273_u64, 5476, 5679, 5882] {
            side_a.push_str(&format!(
                "{ms} 130.7000 128.0960 26.4487 {FLAT_ABOVE_RAISED}\n"
            ));
            side_b.push_str(&format!("{ms} 130.7000 128.0960 26.0487 {FLAT_ABOVE}\n"));
        }
        let (report, _) = both_orders(
            dir.path(),
            &recording(
                "csharp",
                &format!("{CSHARP_ROWS}{airborne}{landing}{side_a}"),
            ),
            &recording(
                "csharp",
                &format!("{CSHARP_ROWS}{airborne}{landing}{side_b}"),
            ),
        );
        let steps = selected(&report, "FAIL", "contact moment");
        assert_eq!(
            steps.len(),
            1,
            "the step the other side missed produced no failure:\n{}",
            transcript(&report)
        );
        assert!(
            steps[0].contains("0.4000 m"),
            "the failure does not name the rise:\n{}",
            steps[0]
        );
        assert!(
            steps[0].contains("a step and a landing"),
            "the failure does not name the row it judges against:\n{}",
            steps[0]
        );
        // The four position differences are still reported: the step is a second
        // finding and not a replacement for the one the position half already had.
        let apart = selected(&report, "REPORT", "position");
        assert_eq!(
            apart
                .iter()
                .filter(|line| line.contains("0.4000 m apart"))
                .count(),
            4,
            "the four 0.4000 m differences were not all reported:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }
    /// **The control on the step above, and the reason it is not a loosening.**
    ///
    /// A step both sides took at the same sample is not a difference. The table's
    /// row asks that the step-up verdict be exact and that the sample at which the
    /// transition happens be within one heartbeat either side; a recording in which
    /// both sides step up together satisfies both, so the moment is printed with the
    /// state the row asks to have recorded and the pair stays green. Without this
    /// the failure above could be read as "any rise between two flat supports
    /// fails", which the row does not say and which would redden the C# legs against
    /// each other the moment either of them took the course's step.
    ///
    /// Source of the expectation: Q153d's table row as `docs/found/Q834.md` 22
    /// carries it, and the plane bytes from [`CSHARP_ROWS`]' captured C# rows.
    #[test]
    fn a_step_both_sides_took_at_the_same_sample_is_printed_and_not_failed() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-step-both");
        let airborne = format!("4867 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        let landing = format!("5070 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n");
        // Both sides, raised by the same 0.40 m at the same four samples.
        let mut raised = String::new();
        for ms in [5273_u64, 5476, 5679, 5882] {
            raised.push_str(&format!(
                "{ms} 130.7000 128.0960 26.4487 {FLAT_ABOVE_RAISED}\n"
            ));
        }
        let body = format!("{CSHARP_ROWS}{airborne}{landing}{raised}");
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &body),
            &recording("csharp", &body),
        );
        assert_eq!(
            report.failures,
            0,
            "a step both sides took at the same sample went red:\n{}",
            transcript(&report)
        );
        let steps = selected(&report, "PRINT", "contact moment");
        assert_eq!(
            steps
                .iter()
                .filter(|line| line.contains("support elevation rising 0.4000 m"))
                .count(),
            1,
            "the step both sides took was not printed with its recorded state:\n{}",
            transcript(&report)
        );
        assert!(
            steps.iter().all(|line| !line.contains("step up is not")),
            "a step both sides took was reported as unmatched:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }
    /// **Swapping the arguments changes the verdict for the same two contact
    /// events.**
    ///
    /// A flat landing at sample 9 was compared with a ramp contact at sample 11:
    /// flat first gave a contact-moment FAIL and ramp first gave a PRINT, for the
    /// same pair of events and the same 182 ms gap. The transitions were paired by
    /// ordinal alone and the rule was then selected from the first recording's
    /// destination, so the verdict depended on which slot the arguments went in.
    ///
    /// Like transitions are paired with like, and an unmatched contact is reported
    /// by the side that has it. Reversing the arguments then preserves the
    /// judgment, which is what makes the verdict a property of the two recordings
    /// and not of the command line.
    ///
    /// This case is kept beside the rest rather than folded into [`both_orders`],
    /// because it is the reviewer's own acceptance criterion and it witnesses the
    /// one thing the helper cannot: that the two unlike contacts are each reported
    /// by the side that has them and are never paired with one another. The
    /// symmetry every other case in this module demands goes through the helper,
    /// and this case goes through it too.
    ///
    /// Source of the expectation: the ramp's pitch from
    /// `tools/bot/src/scenario/physics_course.rs` 210 and its plane bytes from the
    /// captured rows, with the landing's from [`CSHARP_ROWS`]' captured C# rows;
    /// the pairing rule is the reviewer's own acceptance criterion, that reversing
    /// the arguments preserves the judgment.
    #[test]
    fn reversing_the_two_recordings_preserves_the_judgment() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-swapped");
        let flat = format!(
            "4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5070 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n"
        );
        let ramp = format!(
            "4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             4968 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5070 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5252 130.5942 128.0960 26.2487 {RAMP_FACE}\n"
        );
        let left = recording("csharp", &format!("{CSHARP_ROWS}{flat}"));
        let right = recording("csharp", &format!("{CSHARP_ROWS}{ramp}"));
        let (forward, reversed) = both_orders(dir.path(), &left, &right);
        for report in [&forward, &reversed] {
            let text = transcript(report);
            assert!(
                text.contains("changes to flat ground at sample 8")
                    && text.contains("changes to the ramp at sample 10"),
                "the two unlike contacts were not each reported by side:\n{text}"
            );
            let paired = ["FAIL", "REPORT", "PRINT"]
                .iter()
                .flat_map(|word| selected(report, word, "contact moment"))
                .any(|line| {
                    line.contains("flat ground at sample 8")
                        && line.contains("the ramp at sample 10")
                });
            assert!(
                !paired,
                "one line paired a flat landing with a ramp contact:\n{text}"
            );
        }
        dir.assert_removed();
    }

    /// **A landing inside the allowed window still fails.**
    ///
    /// Two recordings with identical positions and the same airborne-to-ground
    /// transition one sample (91 ms) apart printed "inside the one-heartbeat
    /// window" and exited 1 anyway, because the plane-presence check compared side
    /// a's already-landed sample with side b's still-airborne one at the same
    /// index: the transition is one sample late, so every sample from it onward is
    /// one sample out of step, and the measures read that offset as a disagreement
    /// about whether a plane was computed at all.
    ///
    /// The window is the table's own, read as one sample of the recording
    /// (`docs/found/Q834.md` 22 and its first reading), so a landing at the
    /// permitted boundary has to pass: the before and after states of a matched
    /// transition are aligned before the plane and position checks run.
    ///
    /// Source of the expectation: the table row as `docs/found/Q834.md` 22 carries
    /// it, and the positions and plane bytes from [`CSHARP_ROWS`]' captured C#
    /// rows, which this pair extends identically on both sides.
    #[test]
    fn an_identical_landing_one_sample_apart_is_inside_the_window_and_passes() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-aligned");
        let airborne = format!("4867 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        let landing = format!("5070 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let side_a = format!("{airborne}{landing}");
        let side_b = format!("{airborne}4968 130.4236 128.0953 26.1987 {AIRBORNE}\n{landing}");
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &format!("{CSHARP_ROWS}{side_a}")),
            &recording("csharp", &format!("{CSHARP_ROWS}{side_b}")),
        );
        assert_eq!(
            report.failures,
            0,
            "a landing at the permitted boundary failed:\n{}",
            transcript(&report)
        );
        assert!(
            selected(&report, "FAIL", "collision plane").is_empty(),
            "the plane-presence failure survived the alignment:\n{}",
            transcript(&report)
        );
        assert!(
            selected(&report, "PRINT", "contact moment")
                .iter()
                .any(|line| line.contains("inside the one-heartbeat window")),
            "the moment was not judged inside the window:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// **Packet order can certify a late landing as on time.**
    ///
    /// With the approach, the arrival, the positions and the plane bytes identical
    /// and the landing and every later stamp 1,000 ms behind on one side, the
    /// comparator printed "0 sample(s) and 1000 ms apart", called it inside one
    /// heartbeat and exited 0: the index gap controlled the verdict and the clock
    /// gap was computed and dropped.
    ///
    /// The two witnesses cannot both be honoured. `docs/found/Q834.md`'s first
    /// reading records why the index is the one judged: the two C# legs this row
    /// was built on carry identical positions at samples whose stamps differ by
    /// 400-403 ms, and the captured fixture's own consecutive stamps gap by
    /// 3,043 ms, so the stamp of a block is when the watching circuit received it
    /// (`tools/bot/src/scenario/observer.rs` 217) and not when the two servers
    /// agreed on it. The pin's frame is 90.9 ms
    /// (`RegionServerDefaults.ini` 204 at `7dbaf74dd6`), which rounds up to 91 ms
    /// because a stamp is a whole millisecond. So the index stays the judged
    /// witness and a clock gap wider than one frame is reported as a criterion
    /// these recordings cannot decide, rather than certified by the packet order.
    ///
    /// Source of the expectation: `RegionServerDefaults.ini` 204 at the pin for the
    /// frame, the captured fixture's own stamps for what a stamp can and cannot
    /// witness, and the table row as `docs/found/Q834.md` 22 carries it.
    #[test]
    fn a_late_landing_is_not_certified_on_time_by_its_packet_order() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-late");
        let approach = format!("4867 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        let mut side_a = approach.clone();
        let mut side_b = approach;
        for (left, right) in [
            (5070_u64, 6070_u64),
            (5273, 6273),
            (5476, 6476),
            (5679, 6679),
        ] {
            side_a.push_str(&format!("{left} 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n"));
            side_b.push_str(&format!("{right} 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n"));
        }
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &format!("{CSHARP_ROWS}{side_a}")),
            &recording("csharp", &format!("{CSHARP_ROWS}{side_b}")),
        );
        let moments = selected(&report, "PRINT", "contact moment");
        assert!(
            !moments
                .iter()
                .any(|line| line.contains("inside the one-heartbeat window")),
            "a landing 1000 ms late was certified on time:\n{}",
            transcript(&report)
        );
        let unjudged = selected(&report, "REPORT", "contact moment");
        assert!(
            unjudged
                .iter()
                .any(|line| line.contains("1000 ms") && line.contains("cannot be judged")),
            "the report does not say the criterion cannot be judged:\n{}",
            transcript(&report)
        );
        // Nothing else differs, so nothing is judged outside its envelope: the
        // two witnesses part company and the run says so without going red.
        assert_eq!(
            report.failures,
            0,
            "the unjudgeable criterion was failed:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// **The alignment's backward move is bounded at one end only.**
    ///
    /// FIX 3 moved the samples of a matched contact against the second
    /// recording, and bounded that move at the end where the contact falls
    /// later: a sample it would carry off the end of the second recording has no
    /// pair rather than a wrapped one. The same move in the other direction - the
    /// contact falls one sample *earlier* on the second recording, which is the
    /// one-sample window read from the other side and is as much inside it - had
    /// no such bound. With the first recording the longer, the last sample of the
    /// first was paired past the end of the second and the read of it indexed
    /// outside the file the parser had just accepted.
    ///
    /// The rows are the capture's own: seven on the first side so the contact
    /// falls at sample 9, and its first six on the second so the same approach and
    /// the same landing put the contact at sample 8 on a recording two samples
    /// shorter.
    ///
    /// The last assertion pins the wording of the coverage row rather than a
    /// verdict, and it is the row `docs/found/Q834.md` discloses as imprecise:
    /// that row is pushed from the two files' lengths before the alignment
    /// exists, so on this pair - nine samples judged on one side and seven on the
    /// other - it names sample 8 as the first unpaired and the run then judges
    /// sample 8 against the second recording's sample 7. Deriving that row from
    /// the pairing is a rewording of every transcript whose sides differ in length
    /// and is left open; whichever way it goes, the sample the pairing leaves
    /// unpaired has to stay named.
    ///
    /// Source of the expectation: the bound the pairing has to respect is
    /// [`SAMPLES_LIMIT`], the file bound `live.course-samples-bytes` reports
    /// under, and both recordings are inside it; the rows are [`CSHARP_ROWS`]'
    /// captured C# rows, the first six of them reused verbatim on the second
    /// side so neither recording holds a row the capture did not witness.
    #[test]
    fn a_contact_one_sample_early_on_the_shorter_side_pairs_no_sample_past_it() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-backward");
        let after = format!("5273 130.7942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let side_a = format!("{CSHARP_ROWS}{}{}{after}", approach(), landing());
        let prefix: Vec<&str> = CSHARP_ROWS.lines().take(6).collect();
        let side_b = format!("{}\n{}{}", prefix.join("\n"), approach(), landing());
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &side_a),
            &recording("csharp", &side_b),
        );
        assert!(
            selected(&report, "FAIL", "contact moment").is_empty(),
            "the early contact failed a moment row:\n{}",
            transcript(&report)
        );
        assert!(
            selected(&report, "PRINT", "alignment")
                .iter()
                .any(|line| line.contains("1 sample(s) apart, inside the one-heartbeat window")),
            "the pairing the samples were read off is not named:\n{}",
            transcript(&report)
        );
        assert!(
            selected(&report, "REPORT", "recording")
                .iter()
                .any(|line| line.contains("no pair")),
            "the sample the pairing left unpaired is not named:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// **A repeated observation is dropped and not judged twice.**
    ///
    /// The reviewer's third finding on the code as it stood: side b carried the
    /// airborne observation three times at the same millisecond, and the landing
    /// was then failed with "2 sample(s) and 0 ms apart" - two witnesses of the
    /// sample count agreeing on a number the file had written twice, while the
    /// clock put the landing exactly on time.
    ///
    /// The first of the four steps is the answer to it and not a patch on the
    /// third: a recording does not judge an observation that carries nothing new.
    /// The same timestamp, the same position and the same plane is one observation
    /// received twice, and the second of the two says nothing the first did not. It
    /// is dropped before any sample index is read off it, and the header names how
    /// many were dropped, so the count a verdict is read off is the count the file
    /// carried less the repeats rather than the count the file carried.
    ///
    /// Both sides then hold the same eight samples - [`CSHARP_ROWS`] contributes
    /// six to each, because its own arrival block is written twice at 405 ms and is
    /// a repeat on both sides - and the landing is judged on the clock and the
    /// sample count of eight on eight.
    ///
    /// Source of the expectation: the capture's own repeated arrival block in
    /// [`CSHARP_ROWS`], and the reviewer's reproduction of this finding, whose
    /// rows are [`approach`] and [`landing`] repeated.
    #[test]
    fn a_repeated_observation_is_dropped_and_not_judged_twice() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-repeat");
        let repeated = format!("{}{}{}", approach(), approach(), approach());
        let (report, _) = both_orders(
            dir.path(),
            &recording(
                "csharp",
                &format!("{CSHARP_ROWS}{}{}", approach(), landing()),
            ),
            &recording("csharp", &format!("{CSHARP_ROWS}{repeated}{}", landing())),
        );
        assert_eq!(
            report.failures,
            0,
            "a repeated observation failed the landing it repeats:\n{}",
            transcript(&report)
        );
        let text = transcript(&report);
        assert!(
            text.contains("9 rows, 8 samples judged, 1 repeated dropped"),
            "the first side's own counts are not named:\n{text}"
        );
        assert!(
            text.contains("11 rows, 8 samples judged, 3 repeated dropped"),
            "the second side's own counts are not named:\n{text}"
        );
        assert!(
            selected(&report, "PRINT", "contact moment")
                .iter()
                .any(|line| line.contains("inside the one-heartbeat window")),
            "the landing was not judged on the clock and the sample count:\n{text}"
        );
        dir.assert_removed();
    }

    /// **Extra observations beyond the window do not fail a landing the clock puts
    /// on time.**
    ///
    /// The other direction of the reviewer's third finding, and the reason the
    /// sample count is no longer the only witness. Side b carries two airborne
    /// observations the clock puts *before* the landing and side a carries none, so
    /// the landing is two samples apart on the count and 0 ms apart on the clock.
    /// The two witnesses of that row part company, and a row whose criterion these
    /// recordings cannot decide is reported and not failed - which is what the
    /// reviewer's own verified correction asks for in the other direction, a
    /// 1,000 ms delay at an unchanged packet index being reported as unjudged.
    ///
    /// Neither witness is dropped for the other. The clock is `armed.elapsed()` on
    /// each watcher (`tools/bot/src/scenario/observer.rs` 217), so the two
    /// recordings' stamps come from two armings that are not the same instant and
    /// are not the server's clock; the sample count is a property of how many
    /// blocks each watcher happened to receive. Each is a real witness of the row
    /// and each is wrong on its own, so where they disagree the row is unjudged.
    ///
    /// The pair also witnesses what the window is *not*. It cuts the two
    /// recordings into segments at every event both sides made and not only at the
    /// ones inside the window, because a sample read against the other side's by
    /// its index across an event the two sides took at different samples pairs two
    /// states of the run rather than the same state; the window is the table's
    /// criterion for the transition sample and nothing more. So the landing here
    /// moves the pairing by two samples and the alignment line has to name that
    /// move and say the window does not reach it, or a reader meeting "sample 8 -
    /// b (csharp) at 10" eleven lines below has nothing behind it.
    ///
    /// Source of the expectation: Q153d's row as `docs/found/Q834.md` 22 carries it,
    /// "the sample at which the transition happens either side by one heartbeat",
    /// read against the pin's own frame time at
    /// `Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini` 204.
    #[test]
    fn an_extra_observation_beyond_the_window_does_not_fail_a_landing_the_clock_puts_on_time() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-parted");
        let extra = |at_ms: u64| format!("{at_ms} 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        let (report, _) = both_orders(
            dir.path(),
            &recording(
                "csharp",
                &format!("{CSHARP_ROWS}{}{}", approach(), landing()),
            ),
            &recording(
                "csharp",
                &format!(
                    "{CSHARP_ROWS}{}{}{}{}",
                    approach(),
                    extra(4968),
                    extra(5000),
                    landing()
                ),
            ),
        );
        assert_eq!(
            report.failures,
            0,
            "a landing the clock puts on time failed on the sample count alone:\n{}",
            transcript(&report)
        );
        assert!(
            selected(&report, "REPORT", "contact moment")
                .iter()
                .any(|line| line.contains("2 sample(s) and 0 ms apart")
                    && line.contains("cannot be judged")),
            "the landing was not reported as one these recordings cannot decide:\n{}",
            transcript(&report)
        );
        let named = selected(&report, "PRINT", "alignment");
        assert_eq!(
            named.len(),
            1,
            "the pairing was cut by an event the alignment line does not name:\n{}",
            transcript(&report)
        );
        assert!(
            named[0].contains("2 sample(s) apart, wider than the one-heartbeat window"),
            "the event wider than the window is not told apart from one inside it:\n{}",
            named[0]
        );
        assert!(
            named[0].contains("both changed to flat ground"),
            "the alignment line does not name what both sides changed to:\n{}",
            named[0]
        );
        dir.assert_removed();
    }

    /// **A uniform clock skew is not read as a late landing.**
    ///
    /// The review's first finding on the code as it stood. Both sides landed 203 ms
    /// after their own takeoff - [`approach`] at 4867 and [`landing`] at 5070 on side
    /// a, and the same two rows 400 ms later on side b, whose watcher armed 400 ms
    /// after side a's - and side b also received two more observations of the
    /// unchanged airborne pose, 51 and 102 ms after its takeoff. The sample count put
    /// the two landings two apart and the raw stamps put them 400 ms apart, so both
    /// witnesses agreed on a number no server produced and the landing was failed
    /// with "2 sample(s) and 400 ms apart" in both argument orders.
    ///
    /// The 400 ms is the difference between two stopwatches, and this landing reads
    /// neither of them alone. [`Recording::origin`] anchors each side's stamp at that
    /// recording's own opening block - both files open on the arrival,
    /// `tools/bot/src/scenario/physics_course.rs` 424 samples poses before the course
    /// is placed and walked - so the two landings read 4,665 ms after their own arrival
    /// on both sides; and a landing reads its clock from the takeoff its own flight
    /// began at, which here is [`approach`] on both sides and the one the pairing
    /// matched, so both airborne intervals are 203 ms and the clock is 0 ms either way.
    /// The witnesses then part: two samples against zero milliseconds, and the row is
    /// reported as one these recordings cannot decide rather than failed. The skew is
    /// not thrown away, it is named on the line beside the two takeoffs the clock was
    /// read from - 4867 ms and 5267 ms, with the two openings at 405 ms and 805 ms
    /// after them.
    ///
    /// A skew that is *not* uniform survives the anchoring and still parts the
    /// witnesses: [`two_csharp_recordings_are_green`]'s two legs drift from 0 ms to
    /// 403 ms across their first samples over identical positions, and
    /// [`a_late_landing_is_not_certified_on_time_by_its_packet_order`]'s 1,000 ms
    /// delay reads 1,000 ms with both openings at 405 ms, because subtracting one
    /// constant from both sides of a difference moves neither a delay nor a drift.
    ///
    /// Source of the expectation: Q153d's row as `docs/found/Q834.md` 22 carries it,
    /// "the sample at which the transition happens either side by one heartbeat", read
    /// against the pin's own frame time at
    /// `Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini` 204; the
    /// rows are [`CSHARP_ROWS`]' captured C# rows with [`approach`], [`landing`] and
    /// two unchanged airborne observations after them, and the skew is the review's own
    /// reproduction of this finding.
    #[test]
    fn a_uniform_clock_skew_is_not_read_as_a_late_landing() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-skew");
        let extra = |at_ms: u64| format!("{at_ms} 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        let side_a = format!("{CSHARP_ROWS}{}{}", approach(), landing());
        // The extra rows carry the *unshifted* stamps: 51 and 102 ms after side b's own
        // takeoff at 4867, so 4918 and 4969 before `shifted` adds the 400 ms the review's
        // skew puts there and 5318 and 5369 in the file it describes. Writing the shifted
        // numbers here would place them after the landing at 5470 and read a file the
        // review never wrote.
        let side_b = shifted(
            &format!(
                "{CSHARP_ROWS}{}{}{}{}",
                approach(),
                extra(4918),
                extra(4969),
                landing()
            ),
            400,
        );
        let (report, reversed) = both_orders(
            dir.path(),
            &recording("csharp", &side_a),
            &recording("csharp", &side_b),
        );
        assert_eq!(
            report.failures,
            0,
            "a landing the two sides took 203 ms after their own takeoff was failed on the \
difference between two watchings' arms:\n{}",
            transcript(&report)
        );
        let unjudged = selected(&report, "REPORT", "contact moment");
        assert!(
            unjudged
                .iter()
                .any(|line| line.contains("2 sample(s) and 0 ms apart")
                    && line.contains("cannot be judged")),
            "the landing was not reported as one these recordings cannot decide:\n{}",
            transcript(&report)
        );
        // The skew is named rather than dropped, and it is named from the slot each
        // file went into, so the two orders mirror it and neither hides it. The clock
        // is not read from those two openings but from the two takeoffs, so the
        // takeoffs and the intervals they give are asserted too: against the opening
        // anchor the two openings assertions below alone would still pass.
        let takeoffs = "the takeoff each recording's own flight began at (4867 ms and 5267 ms)";
        let intervals = "the two airborne intervals it gives (203 ms and 203 ms)";
        assert!(
            transcript(&report).contains(takeoffs),
            "the line does not name the two takeoffs the clock was read from:\n{}",
            transcript(&report)
        );
        assert!(
            transcript(&report).contains(intervals),
            "the line does not name the two airborne intervals the clock reads:\n{}",
            transcript(&report)
        );
        assert!(
            transcript(&report).contains("405 ms and 805 ms"),
            "the line does not name the two openings the skew is read from:\n{}",
            transcript(&report)
        );
        assert!(
            transcript(&reversed).contains("5267 ms and 4867 ms"),
            "the reversed line does not name the two takeoffs it read the clock from:\n{}",
            transcript(&reversed)
        );
        assert!(
            transcript(&reversed).contains("805 ms and 405 ms"),
            "the reversed line does not name the two openings the skew is read from:\n{}",
            transcript(&reversed)
        );
        dir.assert_removed();
    }

    /// **A return to a pose the file carried earlier is not a repeat of it.**
    ///
    /// The review's second finding on the code as it stood. After the seven-row C#
    /// prefix one recording ended with the step's raised support, the lower support
    /// and the raised support again, all three at 5070 ms, and the other ended with
    /// the raised and the lower; the last climb raised both the support and the avatar
    /// by 0.4000 m, which is the step [`FLAT_ABOVE_RAISED`] carries. The set the
    /// deduplication kept
    /// held one key per distinct timestamp, position and plane and discarded any row
    /// whose key it had seen before, *even across an intervening change*, so side a's
    /// third row - a return to a support it had already been on - was thrown away, both
    /// argument orders read two recordings that ended on the same pose and returned
    /// exit 0 with the climb side a made never reported at all.
    ///
    /// A millisecond does not make two rows one observation: the captured fixture's own
    /// `3448` ms is written twice with two different positions and two different planes.
    /// So a repeat is the row *beside* an identical one and not any identical row, and
    /// the collapse runs in place over the run rather than over the file: a block the
    /// file wrote three times in a row still becomes one, and a pose the file carried,
    /// lost and carried again stays in its order and is judged.
    ///
    /// The control is [`a_return_to_a_previous_pose_at_a_later_receipt_is_still_witnessed`],
    /// which moves only the final receipt to 5071 ms and fails the same step-up row
    /// both before and after this change - which is what says the failure below is the
    /// course's and not the collapsing's.
    ///
    /// Source of the expectation: Q153d's step row as `docs/found/Q834.md` 22 carries
    /// it, "step-up or no-step exact", against the 0.40 m [`FLAT_ABOVE_RAISED`]
    /// carries and the course rezzed when it was captured; the rows are
    /// [`CSHARP_ROWS`]'
    /// captured C# rows and the plane bytes from [`FLAT_ABOVE_RAISED`] and
    /// [`FLAT_ABOVE`]' captured terms, the climb and the way back off them the same two
    /// the review reproduced and the same two
    /// [`a_step_down_is_derived_and_reported_and_never_failed`] uses.
    #[test]
    fn a_return_to_a_previous_pose_across_an_intervening_change_is_not_a_repeat() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-return");
        let raised = format!("5070 130.7000 128.0960 26.4487 {FLAT_ABOVE_RAISED}\n");
        let lower = format!("5070 130.7942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &format!("{CSHARP_ROWS}{raised}{lower}{raised}")),
            &recording("csharp", &format!("{CSHARP_ROWS}{raised}{lower}")),
        );
        assert_eq!(
            report.failures,
            1,
            "the climb side a made after it came back down was not judged, or something else \
went red with it:\n{}",
            transcript(&report)
        );
        let failed = selected(&report, "FAIL", "contact moment");
        assert_eq!(
            failed.len(),
            1,
            "the unmatched step-up is not the one failure:\n{}",
            transcript(&report)
        );
        assert!(
            failed[0].contains("has no such change")
                && failed[0].contains("step-up or no-step exact"),
            "the failure does not say side a made a step the other side did not, against the \
table's own row:\n{}",
            failed[0]
        );
        // The run the file wrote is named, so a reader can see the third row was
        // carried and not collapsed: ten rows, one of them the captured fixture's own
        // repeated arrival block, and nine samples judged rather than the eight the
        // discarded row left.
        assert!(
            transcript(&report).contains("10 rows, 9 samples judged, 1 repeated dropped"),
            "side a's own counts do not name the row it returned to:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// **The control for the row above: a later receipt witnesses the same return.**
    ///
    /// Moving only the final receipt of side a to 5071 ms gives the file a row whose
    /// timestamp, position and plane no earlier row carried, so no collapsing rule -
    /// the set this branch carried or the adjacent-run compaction it carries now - can
    /// drop it, and the review measured the unmatched step-up failure there. This test
    /// pins that the failure the row above asks for is the course's own and not an
    /// artefact of how repeats are collapsed: the same climb, the same way back off it
    /// and the same return, with one millisecond moved.
    ///
    /// Source of the expectation: as for
    /// [`a_return_to_a_previous_pose_across_an_intervening_change_is_not_a_repeat`],
    /// and the 5071 ms receipt is the review's own control for its second finding.
    #[test]
    fn a_return_to_a_previous_pose_at_a_later_receipt_is_still_witnessed() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-return-5071");
        let raised = format!("5070 130.7000 128.0960 26.4487 {FLAT_ABOVE_RAISED}\n");
        let lower = format!("5070 130.7942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let last = format!("5071 130.7000 128.0960 26.4487 {FLAT_ABOVE_RAISED}\n");
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &format!("{CSHARP_ROWS}{raised}{lower}{last}")),
            &recording("csharp", &format!("{CSHARP_ROWS}{raised}{lower}")),
        );
        assert_eq!(
            report.failures,
            1,
            "the control did not fail the step the review says it fails:\n{}",
            transcript(&report)
        );
        assert!(
            transcript(&report).contains("10 rows, 9 samples judged, 1 repeated dropped"),
            "side a's own counts do not name the row it returned to:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// **A step down is derived and reported, and never failed.**
    ///
    /// The witness the reviewer's second finding leaves behind once the veto is
    /// gone. Both sides climb the 0.40 m step [`FLAT_ABOVE_RAISED`] carries and both
    /// come back off it, which is what a walker leaving the top of the one-metre-long
    /// box at `tools/bot/src/scenario/physics_course.rs` 348 does. The climb is read off
    /// the two samples beside it and off no later one, so it is witnessed; the way
    /// back off is read the same way and reported, because Q153d's step row is
    /// written "step-up or no-step exact" and reaches a step down on neither side.
    ///
    /// Before the veto was removed this pair produced one event - the climb - and
    /// the way back off produced nothing, so a recording that said the avatar left
    /// the step said so only in four position differences.
    ///
    /// Source of the expectation: Q153d's table row as `docs/found/Q834.md` 22
    /// carries it, the 0.40 m from the course's own scenario, and the plane bytes
    /// from [`FLAT_ABOVE`] and [`FLAT_ABOVE_RAISED`]' captured terms.
    #[test]
    fn a_step_down_is_derived_and_reported_and_never_failed() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-stepdown");
        let climb = format!("5273 130.7000 128.0960 26.4487 {FLAT_ABOVE_RAISED}\n");
        let back = format!("5476 130.7942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let both = format!("{CSHARP_ROWS}{}{}{}{back}", approach(), landing(), climb);
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &both),
            &recording("csharp", &both),
        );
        assert_eq!(
            report.failures,
            0,
            "a step the avatar came back off failed:\n{}",
            transcript(&report)
        );
        let text = transcript(&report);
        assert!(
            selected(&report, "PRINT", "contact moment")
                .iter()
                .any(|line| line.contains("support elevation rising 0.4000 m")),
            "the climb was not witnessed on the two samples beside it:\n{text}"
        );
        assert!(
            selected(&report, "REPORT", "contact moment")
                .iter()
                .any(|line| line.contains("stepped down")
                    && line.contains("reaches a step down on neither side")),
            "the way back off was not reported:\n{text}"
        );
        dir.assert_removed();
    }

    /// **A rise between the two thresholds is a step under the new one.**
    ///
    /// The fifteenth review draw's finding on this module. [`COURSE_STEP_METRES`]
    /// moved from 0.4 to 0.25 and [`STEP_RISE_METRES`] with it, from 0.2 m to
    /// 0.125 m, and every step test here climbs [`FLAT_ABOVE_RAISED`]' 0.40 m, which
    /// is over both thresholds - so putting the constant back at 0.4 left the whole
    /// suite green while a 0.15 m rise stopped being read as a step. This is the case
    /// that reddens, and it reddens on the threshold and not on the fixture: the
    /// 0.15 m is over [`STEP_RISE_METRES`] by 25 mm and under the 0.2 m the old
    /// constant gave by 50 mm, so it is a step under one and not the other.
    ///
    /// Both witnesses move by the same 0.15 m, the support's elevation and the
    /// avatar's position Z, because [`Readings::step`] asks for both and a fixture
    /// that moved only one of them would leave the threshold untested. The elevation
    /// is the plane's own distance term for a flat support, so the new plane's word
    /// is the one number the fixture adds and the two positions come from the same
    /// two columns [`landing`] and the climb beside it carry.
    ///
    /// Source of the expectation: this module's two constants and the measured ground
    /// drift [`STEP_RISE_METRES`]'s own doc carries - the largest upward per-sample
    /// change in the support elevation over the four recordings is 1.4 mm, a
    /// ninetieth of the threshold - and not from any recording, because no recording
    /// carries a rise between the two thresholds. [`FLAT_ABOVE_MID_RISE`] states the
    /// one derived term.
    #[test]
    fn a_rise_between_the_two_thresholds() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q909-midrise");
        let climb = format!("5273 130.7000 128.0960 26.1987 {FLAT_ABOVE_MID_RISE}\n");
        let both = format!("{CSHARP_ROWS}{}{}{}", approach(), landing(), climb);
        let (report, _) = both_orders(
            dir.path(),
            &recording("csharp", &both),
            &recording("csharp", &both),
        );
        assert_eq!(
            report.failures,
            0,
            "a recording that agrees with itself failed over a 0.15 m rise:\n{}",
            transcript(&report)
        );
        let text = transcript(&report);
        assert!(
            selected(&report, "PRINT", "contact moment")
                .iter()
                .any(|line| line.contains("support elevation rising 0.1500 m")),
            "the 0.15 m rise was not read as a step, so the threshold is at or above \
             it and the move Q909 made to it is not witnessed:\n{text}"
        );
        dir.assert_removed();
    }

    /// **An airborne sample is never read against a landed one.**
    ///
    /// The fourth of the four steps, and the cause of the reviewer's first finding.
    /// Side b holds one more airborne observation than side a, so from that sample
    /// on the two sides are out of step: side a has landed on the step's flat
    /// support and side b is still carrying no plane. Read by index the comparator
    /// failed that pair on the plane's presence and on a 0.2272 m position
    /// difference, which is a disagreement about the command line and not about the
    /// world - the two sides were not in the same state at that sample.
    ///
    /// Where the two sides are in a different phase no plane and no pose is read
    /// against the other side's at all, and the fact that they were in different
    /// phases is itself reported once, by side and over the span, against no row of
    /// the table: every row Q153d sets is about what one side does with its own
    /// plane and with its own contact, and none is about two sides being in
    /// different states at the same sample. What each side did alone is still said
    /// by the side that did it, which is what the two unlike contact moments below
    /// are.
    ///
    /// Source of the expectation: Q153d's envelope table as `docs/found/Q834.md`
    /// carries it, and the reviewer's first finding, whose two sides are
    /// [`approach`] with and without a landing.
    #[test]
    fn an_airborne_sample_is_never_read_against_a_landed_one() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-phase");
        let extra = format!("4968 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        let ramp = format!("5252 130.5942 128.0960 26.2487 {RAMP_FACE}\n");
        let (report, _) = both_orders(
            dir.path(),
            &recording(
                "csharp",
                &format!("{CSHARP_ROWS}{}{}", approach(), landing()),
            ),
            &recording(
                "csharp",
                &format!("{CSHARP_ROWS}{}{}{ramp}", approach(), extra),
            ),
        );
        assert_eq!(
            report.failures,
            0,
            "two sides in different phases were failed against each other:\n{}",
            transcript(&report)
        );
        let text = transcript(&report);
        assert!(
            selected(&report, "REPORT", "phase")
                .iter()
                .any(|line| line.contains("in a different phase")
                    && line.contains("no plane or pose is read against the other side's")),
            "the two sides being in different phases is not reported:\n{text}"
        );
        for measure in ["collision plane", "position"] {
            assert!(
                selected(&report, "FAIL", measure).is_empty(),
                "a {measure} difference was failed where the two sides were in different \
phases:\n{text}"
            );
        }
        assert!(
            selected(&report, "REPORT", "contact moment")
                .iter()
                .any(|line| line.contains("changes to flat ground at sample 8")
                    && line.contains("has no such change")),
            "the landing one side made alone is not reported by side:\n{text}"
        );
        assert!(
            selected(&report, "REPORT", "contact moment")
                .iter()
                .any(|line| line.contains("changes to the ramp at sample 9")
                    && line.contains("has no such change")),
            "the ramp contact one side made alone is not reported by side:\n{text}"
        );
        dir.assert_removed();
    }

    /// **The landing's clock is read from the takeoff its own flight began at, and
    /// an extra airborne receipt cannot turn an identical flight into a failure.**
    ///
    /// The review's finding on this round, reproduced with its own rows. Both legs
    /// take off 203 ms after their last ground observation and land 406 ms after it,
    /// so both flights lasted 203 ms; the second leg then receives two more
    /// observations of the unchanged airborne pose, 51 and 102 ms after its takeoff.
    /// The two captured C# legs are already 403 ms apart at that point -
    /// [`CSHARP_ROWS`] and [`CSHARP_OTHER_ROWS`] carry identical positions on five of
    /// the seven samples with the second leg's stamps behind from sample 3 on, because
    /// the course is placed and confirmed between the arrival and the walk
    /// (`tools/bot/src/scenario/physics_course.rs` 429) - and a clock read from each
    /// recording's own opening carried that pre-existing difference into the landing:
    /// two samples on the count and 403 ms on the clock, the two witnesses agreeing on
    /// a number neither server produced, and the landing failed in both argument
    /// orders.
    ///
    /// Read from the matched takeoffs the clock is the difference of two 203 ms
    /// intervals and is 0 ms. The witnesses part - two samples against zero
    /// milliseconds - and the row is reported as one these recordings cannot decide.
    /// The takeoff's own moment still reads from the openings and still names the
    /// 403 ms, because a contact ending reaches no row of the table and is reported
    /// beside the ones that do.
    ///
    /// Source of the expectation: Q153d's row as `docs/found/Q834.md` 22 carries it,
    /// "the sample at which the transition happens either side by one heartbeat", read
    /// against the pin's frame time at
    /// `Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini` 204; the
    /// rows are the two captured C# legs with the review's own takeoff, landing and
    /// two unchanged airborne receipts after them.
    #[test]
    fn a_landing_is_read_from_the_takeoff_its_own_flight_began_at() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-flight-interval");
        // The reviewer's suffixes: the same takeoff pose and the same landing pose on
        // both legs, 203 ms and 406 ms after each leg's final ground observation, and
        // two further receipts of the unchanged airborne pose on the second leg.
        let takeoff = |at_ms: u64| format!("{at_ms} 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        let touchdown = |at_ms: u64| format!("{at_ms} 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let (report, _) = both_orders(
            dir.path(),
            &recording(
                "csharp",
                &format!("{CSHARP_ROWS}{}{}", takeoff(4867), touchdown(5070)),
            ),
            &recording(
                "csharp",
                &format!(
                    "{CSHARP_OTHER_ROWS}{}{}{}{}",
                    takeoff(5270),
                    takeoff(5321),
                    takeoff(5372),
                    touchdown(5473)
                ),
            ),
        );
        assert_eq!(
            report.failures,
            0,
            "a landing whose flight took the same time on both sides was failed on the pair's own \
pre-existing difference:\n{}",
            transcript(&report)
        );
        let line = selected(&report, "REPORT", "contact moment")
            .into_iter()
            .find(|line| line.contains("met a support"))
            .unwrap_or_else(|| panic!("no landing was reported:\n{}", transcript(&report)));
        for expected in [
            "2 sample(s) and 0 ms apart",
            "the takeoff each recording's own flight began at (4867 ms and 5270 ms)",
            "the two airborne intervals it gives (203 ms and 203 ms)",
            "cannot be judged",
        ] {
            assert!(
                line.contains(expected),
                "the landing does not carry {expected:?}:\n{line}"
            );
        }
        assert!(
            !line.contains("403 ms apart"),
            "the pair's pre-existing 403 ms is still read as the landing's clock:\n{line}"
        );
        dir.assert_removed();
    }

    /// **A landing that follows no flight leaves its heartbeat unjudged.**
    ///
    /// The review's other half - "leave the heartbeat unjudged when the recordings
    /// cannot establish it". Both sides walk onto the ramp and back down to flat
    /// ground, so each landing is preceded by a ramp contact and not by an airborne
    /// observation: neither side left a support to land on this one, and an interval
    /// taken from a takeoff further back would span that contact and is not an
    /// airborne interval. There is no clock to read, so the row's heartbeat criterion
    /// is left unjudged and reported rather than read from the openings, where the
    /// pair's own 403 ms drift puts it outside the window beside a sample count and
    /// fails a landing neither server took late.
    ///
    /// Source of the expectation: Q153d's row as `docs/found/Q834.md` 22 carries it,
    /// and the ramp and landing planes are [`RAMP_FACE`] and [`landing`]'s own, on the
    /// two captured C# legs.
    #[test]
    fn a_landing_after_no_flight_leaves_its_heartbeat_unjudged() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-no-flight");
        let ramp = |at_ms: u64| format!("{at_ms} 130.3000 128.0940 26.1000 {RAMP_FACE}\n");
        let touchdown = |at_ms: u64| format!("{at_ms} 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let (report, _) = both_orders(
            dir.path(),
            &recording(
                "csharp",
                &format!("{CSHARP_ROWS}{}{}", ramp(4867), touchdown(5070)),
            ),
            &recording(
                "csharp",
                &format!("{CSHARP_OTHER_ROWS}{}{}", ramp(5270), touchdown(5473)),
            ),
        );
        assert_eq!(
            report.failures,
            0,
            "a landing no flight preceded was failed on a clock the recordings cannot read:\n{}",
            transcript(&report)
        );
        let line = selected(&report, "REPORT", "contact moment")
            .into_iter()
            .find(|line| line.contains("met a support"))
            .unwrap_or_else(|| panic!("no landing was reported:\n{}", transcript(&report)));
        for expected in [
            "0 sample(s) and no clock at all",
            "the event before it is not an airborne one on both sides",
            "left unjudged and not failed",
        ] {
            assert!(
                line.contains(expected),
                "the landing does not carry {expected:?}:\n{line}"
            );
        }
        dir.assert_removed();
    }

    /// **A landing whose takeoff the other side did not make leaves its heartbeat
    /// unjudged, and the two unmatched takeoffs are reported beside it.**
    ///
    /// The pairing decides the reading, and this is the case where the two landings
    /// match while the two flights they came off do not: side a leaves the ground it
    /// arrived on and side b leaves the ramp, so their airborne moments carry
    /// different keys and [`pair_events`] matches neither with the other, while the
    /// landings - both a contact onto flat ground out of no plane - match. Reading
    /// the clock from "the airborne moment before the landing" on each side here would
    /// take two intervals of two flights that were never matched with each other and
    /// call their difference a difference between the servers, so the witness is
    /// unestablished, the row is reported unjudged, and both unmatched takeoffs are
    /// named by side as the reason.
    ///
    /// Source of the expectation: Q153d's row as `docs/found/Q834.md` 22 carries it,
    /// and the rows are the two captured C# legs with [`approach`], an unchanged
    /// airborne receipt, [`RAMP_FACE`] and [`landing`]'s own plane after them.
    #[test]
    fn a_landing_from_takeoffs_the_pairing_did_not_match_is_unjudged() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-unmatched-takeoff");
        let takeoff = |at_ms: u64| format!("{at_ms} 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        let ramp = format!("5168 130.3000 128.0940 26.1000 {RAMP_FACE}\n");
        let touchdown = |at_ms: u64| format!("{at_ms} 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let (report, _) = both_orders(
            dir.path(),
            &recording(
                "csharp",
                &format!(
                    "{CSHARP_ROWS}{}{}{}",
                    takeoff(4867),
                    takeoff(4918),
                    touchdown(5070)
                ),
            ),
            &recording(
                "csharp",
                &format!(
                    "{CSHARP_OTHER_ROWS}{ramp}{}{}",
                    takeoff(5270),
                    touchdown(5473)
                ),
            ),
        );
        assert_eq!(
            report.failures,
            0,
            "a landing between two unmatched flights was failed on an interval neither side took:\n\
{}",
            transcript(&report)
        );
        let line = selected(&report, "REPORT", "contact moment")
            .into_iter()
            .find(|line| line.contains("met a support"))
            .unwrap_or_else(|| panic!("no landing was reported:\n{}", transcript(&report)));
        assert!(
            line.contains("0 sample(s) and no clock at all")
                && line.contains("left unjudged and not failed"),
            "the landing is not reported unjudged:\n{line}"
        );
        // The reason the clock is unestablished has to be visible on the page: each
        // side's takeoff is an event the other side did not make, and a reader who
        // cannot see that has no way to tell an unjudged row from a dropped one.
        let alone = selected(&report, "REPORT", "contact moment");
        for (side, sample, stamp, other) in [
            ("a (csharp)", 7, "4867 ms", "b (csharp)"),
            ("b (csharp)", 8, "5270 ms", "a (csharp)"),
        ] {
            assert!(
                alone.iter().any(|line| line.contains(&format!(
                    "side {side} changes to no plane computed at sample {sample} ({stamp}) and \
side {other} has no such change"
                ))),
                "side {side}'s takeoff at {stamp} ms, which the other side did not make, is not \
reported by side:\n{}",
                transcript(&report)
            );
        }
        dir.assert_removed();
    }

    /// That `COURSE_FACES` still agrees with the `COURSE` array it is copied from.
    ///
    /// The table is a hard-coded transcription of the flat pieces' `along`, `size`
    /// and `above`, and nothing else in the tree holds the two against each other:
    /// the `const` block above checks the table against itself, and every other test
    /// here reads captured rows or fabricated planes. So a piece moved or resized on
    /// the course side would leave the comparator exempting an edge candidate against
    /// geometry the bot no longer rezzes, and the drift is not hypothetical - this row
    /// moved the wall in and out of `COURSE` and added the low step, and FIX 3 added
    /// the box and the 0.4 m step past them. The source is read here and each piece
    /// pulled apart, in the shape `grid.rs` and `smtp.rs` witness their own
    /// cross-file install sites.
    ///
    /// The parse runs on the source with line comments stripped and whitespace squashed,
    /// so rustfmt reflowing the array moves no assertion, and every field is located by
    /// its own marker with a panic naming it: a layout the parse could not read fails
    /// the test rather than passing it vacuously. The flat-piece sweep at the end names
    /// the wall as the one flat piece the table leaves out - the refusal surface, read
    /// off a plane's `walkable` flag and not a top an edge is exempted against - so a
    /// new flat piece added to the course and not to the table shows up as a second
    /// name there.
    #[test]
    fn course_faces_agree_with_the_course_they_are_copied_from() {
        /// One `COURSE` piece as the source spells it. The pitch is read as a token and
        /// not a number: the ramp's is the `RAMP_PITCH` constant, not a literal.
        struct Rez<'a> {
            name: &'a str,
            along: f32,
            above: f32,
            size: [f32; 3],
            pitch: &'a str,
        }
        /// The token a `COURSE` piece gives a field, up to the comma that ends it.
        fn token<'a>(chunk: &'a str, key: &str) -> &'a str {
            let (_, rest) = chunk
                .split_once(key)
                .unwrap_or_else(|| panic!("a COURSE piece has no `{key}`: {chunk}"));
            let end = rest
                .find(',')
                .unwrap_or_else(|| panic!("the `{key}` field runs past the piece: {rest}"));
            &rest[..end]
        }
        /// A numeric field of a `COURSE` piece, parsed.
        fn number(chunk: &str, key: &str) -> f32 {
            let text = token(chunk, key);
            text.parse().unwrap_or_else(|e| {
                panic!("a COURSE piece's `{key}` (`{text}`) is not a number: {e}")
            })
        }
        /// The `size: Vec3::new(x, y, z)` of a `COURSE` piece.
        fn size_of(chunk: &str) -> [f32; 3] {
            let (_, rest) = chunk
                .split_once("size:Vec3::new(")
                .unwrap_or_else(|| panic!("a COURSE piece has no size: {chunk}"));
            let close = rest
                .find(')')
                .unwrap_or_else(|| panic!("the size runs past the piece: {rest}"));
            let mut axis = rest[..close].split(',').map(|s| {
                s.parse::<f32>()
                    .unwrap_or_else(|e| panic!("a size axis `{s}` is not a number: {e}"))
            });
            [
                axis.next().expect("a size has three axes"),
                axis.next().expect("a size has three axes"),
                axis.next().expect("a size has three axes"),
            ]
        }

        let source = include_str!("../../tools/bot/src/scenario/physics_course.rs");
        let stripped: String = source
            .lines()
            .map(|line| line.split_once("//").map_or(line, |(head, _)| head))
            .collect::<Vec<_>>()
            .join("\n");
        let squashed: String = stripped.chars().filter(|c| !c.is_whitespace()).collect();
        let (_, after) = squashed
            .split_once("constCOURSE:")
            .expect("physics_course.rs no longer has a COURSE array");
        let (array, _) = after
            .split_once("];")
            .expect("the COURSE array does not close with `];`");

        let mut pieces: Vec<Rez<'_>> = Vec::new();
        for chunk in array.split("Piece{").skip(1) {
            pieces.push(Rez {
                name: token(chunk, "name:").trim_matches('"'),
                along: number(chunk, "along:"),
                above: number(chunk, "above:"),
                size: size_of(chunk),
                pitch: token(chunk, "pitch:"),
            });
        }
        assert_eq!(
            pieces.len(),
            7,
            "the COURSE array parsed to {} pieces, not 7",
            pieces.len()
        );

        // Every face the table holds matches the piece of that name the bot rezzes. The
        // tolerance is a thousand times the largest float error the rise's
        // `above + size.z / 2` can carry and a thousand times finer than the coarsest
        // tolerance the comparator itself runs at, so it catches any course drift and no
        // ulp noise.
        let tol = 1e-4f32;
        let same = |what: &str, name: &str, table: f32, source: f32| {
            assert!(
                (table - source).abs() <= tol,
                "COURSE_FACES transcribes {what} of `{name}` as {table}, but COURSE rezzes {source}"
            );
        };
        for face in COURSE_FACES {
            let piece = pieces
                .iter()
                .find(|p| p.name == face.name)
                .unwrap_or_else(|| {
                    panic!(
                        "COURSE_FACES holds `{}`, which COURSE does not rezz",
                        face.name
                    )
                });
            same("along", face.name, face.along, piece.along);
            same(
                "half the box along",
                face.name,
                face.half_along,
                piece.size[0] / 2.0,
            );
            same(
                "half the box across",
                face.name,
                face.half_across,
                piece.size[1] / 2.0,
            );
            same(
                "rise (above + size.z / 2)",
                face.name,
                face.rise,
                piece.above + piece.size[2] / 2.0,
            );
        }

        // The flat pieces the walk is over, less the wall, are exactly the faces.
        let flat: Vec<&str> = pieces
            .iter()
            .filter(|p| p.pitch == "0.0")
            .map(|p| p.name)
            .collect();
        let absent: Vec<&str> = flat
            .iter()
            .filter(|name| !COURSE_FACES.iter().any(|face| face.name == **name))
            .copied()
            .collect();
        assert_eq!(
            absent,
            ["wall"],
            "the flat pieces COURSE rezzes that COURSE_FACES does not hold must be \
             exactly the wall, the refusal surface; found {absent:?}"
        );
    }
}
