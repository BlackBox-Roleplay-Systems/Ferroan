// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The two-server motion comparator over Q830's course (Q834).
//!
//! `cargo xtask live run physics-course` writes one pose-samples file per side:
//! the watching circuit's record of every avatar block the region sent while the
//! walker ran the fixed input script past a step, a ramp, a wall and a landing.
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
//!   wall's contact moment is one ("the solver's manifold choice and the order of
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
//! zero normal names no surface at all and so carries no slope. Nothing is
//! inferred from the position, because the position is what is being measured.
//!
//! # What the recording cannot witness
//!
//! The course passes on one metre of travel and its nearest piece's near face is
//! 2.5 m down the walk line, so a run may never meet the geometry; Q830 said so
//! in as many words and left it here. A recording that met nothing but flat ground
//! therefore exercises the standing, walking and arrival rows and none of the
//! step, ramp, wall or landing ones, and this module says which rows a recording
//! exercised rather than letting an empty section read as a passing one.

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
/// 92 (`RAMP_PITCH = -15.0`). It is the only tilt any piece of the course
/// carries: the step, the wall and the landing are all rezzed at `pitch: 0.0`,
/// which is what makes the ramp separable from them at all.
const RAMP_PITCH_DEGREES: f32 = 15.0;
/// The boundary between "a face the course left flat" and "the ramp", at the
/// midpoint of the two families the course actually makes.
///
/// This is a reading of the scenario and not a tolerance, and the difference
/// matters: it is derived from the pitch the course rezzes and from nothing
/// either server measured, so neither side can move it by performing better. The
/// table's own 1 degree is not used here because it is a comparison band between
/// two normals and not a description of a face, and the region's ground contacts
/// sit outside it. A contact near an edge of a face carries a normal that is
/// neither family's, which is what "away from edges" in the table's own row is
/// for; such a sample lands in whichever family its tilt is nearer and the row
/// the table attaches to that family is the one it is judged against.
const RAMP_SPLIT_DEGREES: f32 = RAMP_PITCH_DEGREES / 2.0;
/// The band, in degrees, inside which a walkable support's tilt *is* the pitch
/// the course rezzes its ramp at. This is the table's own number applied to the
/// ramp's face and not to up - "the normal within 1 degree of the face the
/// geometry puts there" - and it is a different question from
/// [`RAMP_SPLIT_DEGREES`], which is the boundary between the two families the
/// course makes and decides which row a sample is judged against. A support
/// inside the ramp class and outside this band is a contact with a face the
/// course did not rez, and the report names it with its number.
const RAMP_FACE_DEGREES: f32 = 1.0;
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
const MOMENT_SAMPLES: u64 = 1;
/// One frame of the pin's region loop, in milliseconds: `FrameTime = 0.0909` at
/// `Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini` 204 of
/// `7dbaf74dd6`, rounded up because a stamp is a whole millisecond and a window
/// that closed at 90.9 would refuse the frame it was read from.
///
/// This is the clock's own heartbeat and not [`MOMENT_SAMPLES`]'s: the stamp of a
/// block is when the watching circuit recorded it
/// (`tools/bot/src/scenario/observer.rs` 216 reads `armed.elapsed()`), so it
/// witnesses one client's view of arrival and not the two servers' agreement
/// about the transition. The two witnesses part company on real recordings - the
/// captured fixture's own consecutive stamps gap by 3,043 ms and repeat exactly -
/// so the sample count stays the judged witness and this number is only ever the
/// one that says the criterion cannot be judged from these recordings.
const FRAME_MS: u64 = 91;
/// The thickness `tools/bot/src/scenario/physics_course.rs` 168 rezzes the
/// course's step at, in metres. It is the only piece of the course whose top a
/// walker reaches without leaving the ground, and so the only step a change
/// between two flat supports can be.
const COURSE_STEP_METRES: f32 = 0.4;
/// The rise, in metres, that makes a change between two flat supports a step and
/// not the ground's own drift: half the course's step.
///
/// Derived from the scenario and from nothing either server measured, the same
/// way [`RAMP_SPLIT_DEGREES`] is. It sits far above the drift the ground itself
/// shows. Over the four recordings this row was built on, the largest upward
/// per-sample change in the support elevation is 1.4 mm, at Ferroan leg B's
/// sample 3, and that one is undone at samples 5 to 8 and so is not a step under
/// any threshold; the largest downward change is 35 mm, on flat ground that is
/// not level to the millimetre. A rise of 0.2 m is the course's step and not
/// terrain, and a threshold anywhere between the two would separate them.
const STEP_RISE_METRES: f32 = COURSE_STEP_METRES / 2.0;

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
}

impl Sample {
    /// The surface class this sample's own plane reports.
    fn face(&self) -> Face {
        // Before the tilt is read: a zero normal is not a surface, and reading it
        // as one puts it with the wall and gives it an angle.
        if is_forced_landing(&self.plane) {
            return Face::Forced;
        }
        let Some(tilt) = self.plane.tilt_degrees() else {
            return Face::None;
        };
        if self.plane.walkable() == Some(false) {
            Face::Wall
        } else if tilt > RAMP_SPLIT_DEGREES {
            Face::Ramp
        } else {
            Face::Ground
        }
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

/// The surface class one sample's plane reports, and the only case a recording
/// can state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Face {
    /// `Vector4.UnitW`: no plane computed, so no support and no verdict.
    None,
    /// A walkable support whose tilt is nearer to up than to the ramp's pitch:
    /// flat ground, the top of a step and the top of a landing are all this
    /// class, and the table's own rows tell them apart by the transition and not
    /// by the face.
    Ground,
    /// A walkable support nearer the ramp's [`RAMP_PITCH_DEGREES`] than to up.
    Ramp,
    /// A support the pin's `MaxSlopeAngle` refuses: the wall.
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

/// One side's recording: the file the watching circuit wrote.
struct Recording {
    path: String,
    side: String,
    region: Option<String>,
    dropped: u64,
    samples: Vec<Sample>,
}

/// One change of state inside one recording, and the sample it happens at.
struct Moment {
    /// The index of the first sample carrying the new state.
    at: usize,
    at_ms: u64,
    from: Face,
    to: Face,
    /// What kind of change this is, and the key the two sides' moments are matched
    /// on. It carries no numbers: a flat landing on one side and a flat landing on
    /// the other are the same transition whatever their sizes, and the table's row
    /// judges the step-up verdict and the transition sample and not the height.
    change: Change,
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
            Some(step) => format!(
                ", its support elevation rising {:.4} m from {:.4} m to {:.4} m and its position \
Z from {:.4} m to {:.4} m",
                step.elevation.1 - step.elevation.0,
                step.elevation.0,
                step.elevation.1,
                step.height.0,
                step.height.1
            ),
            None => String::new(),
        }
    }

    /// What two moments are matched on: the kind of change and the two classes it
    /// runs between.
    ///
    /// It carries no numbers and no position in a list, so a flat landing on one
    /// side and a flat landing on the other are the same transition whatever their
    /// sizes, and a flat landing is never matched with a ramp contact. The table
    /// gives those two different rows - the ramp's contact moment has no envelope
    /// at all and a step and a landing has the one-heartbeat window - so pairing
    /// them by ordinal let the argument order pick the row and the verdict with
    /// it, which is a judgment that depends on which file was named first.
    fn key(&self) -> (Change, Face, Face) {
        (self.change, self.from, self.to)
    }
}

/// One contact moment on each side, matched or not: the index of each moment in
/// that side's own list, or `None` where the side has no moment of that kind to
/// match.
type Pair = (Option<usize>, Option<usize>);

/// The two sides' contact moments, matched like for like.
///
/// Each moment on the first side takes the first moment on the second that has
/// the same key and is still free, and the pairs come back ordered by where they
/// fall in both recordings rather than by the order the scan found them in. That
/// order is what makes the judgment survive an exchange of the arguments: the same
/// two moments are matched with each other either way round, and the lines they
/// produce come out in the same order, so swapping which file is named first
/// changes nothing a reader can see.
fn pair_moments(moments_a: &[Moment], moments_b: &[Moment]) -> Vec<Pair> {
    let mut taken = vec![false; moments_b.len()];
    let mut matched_a = vec![false; moments_a.len()];
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (index, left) in moments_a.iter().enumerate() {
        if let Some(other) = moments_b
            .iter()
            .enumerate()
            .find(|(other, right)| !taken[*other] && left.key() == right.key())
            .map(|(other, _)| other)
        {
            taken[other] = true;
            matched_a[index] = true;
            pairs.push((index, other));
        }
    }
    pairs.sort_by_key(|&(left, right)| (moments_a[left].at, moments_b[right].at));
    let mut out: Vec<Pair> = pairs
        .into_iter()
        .map(|(left, right)| (Some(left), Some(right)))
        .collect();
    for (index, paired) in matched_a.into_iter().enumerate() {
        if !paired {
            out.push((Some(index), None));
        }
    }
    for (index, &paired) in taken.iter().enumerate() {
        if !paired {
            out.push((None, Some(index)));
        }
    }
    out
}

/// The clause an unmatched moment carries: the row it would have been judged
/// against, and the side that made the contact alone.
///
/// The table's row for a step and a landing says "step-up or no-step exact", so a
/// side that stepped up while the other held the level below it is a difference
/// the exit code carries and not a note. Every other unmatched contact is a
/// contact one side made alone, which no row reaches, because the table's rows
/// are written about two sides meeting the same piece.
fn unmatched_tail(moment: &Moment, other: &str) -> String {
    match moment.change {
        Change::StepUp => format!(
            "; against \"obstacle collision / a step and a landing\": step-up or no-step exact, \
and this side's step up is not {other}'s{}",
            moment.state()
        ),
        Change::Class => format!(
            "; against no row of the table, which judges a contact both sides made, and this is \
a contact {other} did not make"
        ),
    }
}

/// A contact both sides made inside the window, and the samples it was read at.
#[derive(Clone, Copy)]
struct Anchor {
    /// The sample of the first recording the transition is read at.
    first: usize,
    /// The sample of the second recording the same transition is read at.
    second: usize,
    /// How many samples apart, inside the window by construction.
    gap: usize,
    /// What both sides changed to, which is what names the contact.
    to: Face,
}

/// Which sample of the second recording lines up with a given sample of the
/// first.
///
/// Two recordings read by index alone pair a sample one side has already left
/// with a sample the other side has not reached, and the plane and position
/// checks then fail a pair that is not a disagreement about the world at all.
/// The table's row for a step and a landing puts the sample at which the
/// transition happens either side by one heartbeat, so the two sides may make
/// the same contact one sample apart, and every sample from there to the next
/// contact is then out of step by that one.
///
/// The index is therefore the pairing, and a contact both sides made inside the
/// window is the one exception to it: from that contact the samples are read
/// against the other side's by the event and not by the index, and the reading
/// ends at the next contact both sides made, whatever the gap there, because
/// from that contact the two recordings are read at their own samples again and
/// a disagreement about it is the contact moment's to report. A contact one side
/// made alone is not an exception, because there is no contact on the other side
/// to pair it with, and a contact the two sides made further apart than the
/// window is not one either, because there the table's own row says the two
/// transition samples differ and that is a failure and not a reading to be
/// adjusted around.
///
/// A contact the two sides took in opposite orders is not an exception either:
/// one is kept only where the sample it reads against advances on the second
/// recording, so one that would move the second backwards relative to the contact
/// before it reads one side's first contact against the other's second. A contact
/// that falls one sample *early* on the second recording while both sides take it
/// in the same order is an exception, and the run it moves is the backwards one;
/// the bound on that run is what keeps it inside the second recording, because a
/// recording shorter than the first has samples the first's own indices reach
/// past its end.
struct Alignment {
    /// `to[index]` is the index in the second recording that lines up with
    /// `index` of the first, or `None` where no sample of the second does.
    to: Vec<Option<usize>>,
    /// The contacts the exception was read off, in the order they fall in the
    /// first recording.
    anchors: Vec<Anchor>,
}

impl Alignment {
    /// The contacts both sides made inside the window, and the pairing they put
    /// the samples from them onward in.
    fn of(
        pairs: &[Pair],
        moments_a: &[Moment],
        moments_b: &[Moment],
        lengths: (usize, usize),
    ) -> Alignment {
        let (a_len, b_len) = lengths;
        // The window is the table's own, read as samples of the recording.
        let window = usize::try_from(MOMENT_SAMPLES).unwrap_or(usize::MAX);
        let mut anchors: Vec<Anchor> = pairs
            .iter()
            .filter_map(|(left, right)| {
                let (Some(left), Some(right)) = (*left, *right) else {
                    return None;
                };
                let (left, right) = (&moments_a[left], &moments_b[right]);
                let gap = left.at.max(right.at) - left.at.min(right.at);
                (gap != 0 && gap <= window).then_some(Anchor {
                    first: left.at,
                    second: right.at,
                    gap,
                    to: left.to,
                })
            })
            .collect();
        anchors.sort_by_key(|anchor| anchor.first);
        // Every contact both sides made, and where an exception ends: from there
        // the two recordings are read at their own samples again.
        let mut bounds: Vec<usize> = pairs
            .iter()
            .filter_map(|(left, right)| {
                let (Some(left), Some(_)) = (*left, *right) else {
                    return None;
                };
                Some(moments_a[left].at)
            })
            .collect();
        bounds.sort_unstable();
        // An exception is kept only where the sample it reads against advances on
        // the second recording, so no two of them move overlapping runs against
        // each other. One that would move the second backwards relative to the one
        // before it - two contacts the sides took in opposite orders - is not an
        // exception, and the samples it would have moved are left at their own
        // indices.
        let mut kept: Vec<Anchor> = Vec::with_capacity(anchors.len());
        let mut last = 0usize;
        for anchor in anchors {
            if anchor.second > last {
                last = anchor.second;
                kept.push(anchor);
            }
        }
        // Until an anchor says otherwise the two recordings line up at their own
        // indices, and a sample past the end of the second has no pair.
        let mut to: Vec<Option<usize>> = (0..a_len)
            .map(|index| (index < b_len).then_some(index))
            .collect();
        for anchor in &kept {
            let stop = bounds
                .iter()
                .find(|&&at| at > anchor.first)
                .copied()
                .unwrap_or(a_len);
            // The shift is the same for every sample of the run and in whichever
            // direction the contact falls, and a sample it would carry off the end
            // of the second recording has no pair rather than a wrapped one or an
            // index past that recording's end. Both directions need the bound and
            // only one used to have it: a contact one sample early on a second
            // recording shorter than the first paired the first's last sample past
            // the second's own last, and every read of the pairing - `planes`,
            // `forced_landing` and `positions` - indexes the second's samples with
            // it, so the run panicked on a file the parser had just accepted.
            for (offset, slot) in to[anchor.first..stop].iter_mut().enumerate() {
                let index = anchor.first + offset;
                let shifted = if anchor.second > anchor.first {
                    index.checked_add(anchor.second - anchor.first)
                } else {
                    index.checked_sub(anchor.first - anchor.second)
                };
                *slot = shifted.filter(|partner| *partner < b_len);
            }
        }
        Alignment { to, anchors: kept }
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

    /// One line naming the contacts the pairing was read off, pushed ahead of
    /// the measures it changes: a reader meeting "sample 9 - b (csharp) at 10"
    /// in a line below has to be able to see why that sample was read against
    /// that one.
    fn note(&self, report: &mut Report, a: &Recording, b: &Recording) {
        if self.anchors.is_empty() {
            return;
        }
        let (side_a, side_b) = labels(a, b);
        // Borrowed and not owned: one report names each side in several lines,
        // and a `String` would move out of itself the first time one of them
        // read it.
        let (side_a, side_b) = (side_a.as_str(), side_b.as_str());
        let listed = self
            .anchors
            .iter()
            .map(|anchor| {
                format!(
                    "{side_a} and {side_b} both changed to {} at sample {} and sample {}, {} \
sample(s) apart",
                    anchor.to.name(),
                    anchor.first + 1,
                    anchor.second + 1,
                    anchor.gap
                )
            })
            .collect::<Vec<String>>()
            .join("; ");
        report.push(
            Verdict::Print,
            "alignment",
            format!(
                "{} contact(s) inside the one-heartbeat window that the two sides made at samples \
that are not the same index: {listed}. From each of them the samples are read against the other \
side's by the event and not by the index, to the next contact both sides made, so a line below \
names the sample of the second recording it read against; against \"obstacle collision / a step \
and a landing\": the sample at which the transition happens either side by one heartbeat",
                self.anchors.len()
            ),
        );
    }
}

/// What kind of change a moment is.
///
/// A recording carries no case label and no step verdict, so the kind is read off
/// the two samples' own planes: a change of surface class, or a change between two
/// flat supports whose support elevation and position both rise.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Change {
    /// The surface class changed.
    Class,
    /// Flat ground to flat ground with the support and the avatar both higher:
    /// the avatar stepped up and is still up.
    StepUp,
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

/// The whole comparison: the report's lines and the three counters.
pub(crate) struct Report {
    lines: Vec<String>,
    failures: usize,
    reported: usize,
    printed: usize,
}

impl Report {
    fn push(&mut self, verdict: Verdict, measure: &str, detail: String) {
        match verdict {
            Verdict::Fail => self.failures += 1,
            Verdict::Report => self.reported += 1,
            Verdict::Print => self.printed += 1,
        }
        self.lines
            .push(format!("{:6} {measure:<13} {detail}", verdict.word()));
    }

    fn note(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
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
        failures: 0,
        reported: 0,
        printed: 0,
    };
    header(&mut report, "a", &a);
    header(&mut report, "b", &b);
    report.note(String::new());

    if a.samples.is_empty() || b.samples.is_empty() {
        return Err(format!(
            "{} and {} hold {} and {} samples; a comparison needs one from each",
            a.path,
            b.path,
            a.samples.len(),
            b.samples.len()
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
    // The contact moments are read once here and not again inside `contacts`:
    // the offset a matched contact puts between the two recordings is what
    // `planes` and `positions` have to read their samples through, and a second
    // scan of both files to find the same moments out would only be a chance for
    // the two reads to disagree.
    let moments_a = moments(&a.samples);
    let moments_b = moments(&b.samples);
    let pairs = pair_moments(&moments_a, &moments_b);
    let alignment = Alignment::of(
        &pairs,
        &moments_a,
        &moments_b,
        (a.samples.len(), b.samples.len()),
    );
    alignment.note(&mut report, &a, &b);
    planes(&mut report, &a, &b, &alignment);
    positions(&mut report, &a, &b, &alignment);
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
        "{which}: {}  side {}  region {}  {} samples, {} dropped",
        recording.path,
        recording.side,
        recording.region.as_deref().unwrap_or("not stated"),
        recording.samples.len(),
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
    let (run_a, run_b) = (leading_run(a), leading_run(b));
    report.push(
        Verdict::Print,
        "arrival",
        format!(
            "the recording opens on {} sample(s) of the same block on side {} ({} ms) and \
{} on side {} ({} ms)",
            run_a, side_a, first.at_ms, run_b, side_b, second.at_ms
        ),
    );
}

/// How many samples at the head of a recording carry the same block as the first.
fn leading_run(recording: &Recording) -> usize {
    let first = &recording.samples[0];
    let mut count = 1;
    for sample in recording.samples.iter().skip(1) {
        if sample.position != first.position || sample.plane.raw() != first.plane.raw() {
            break;
        }
        count += 1;
    }
    count
}

/// The collision plane, on every paired sample: the normal within one degree,
/// the depth within a millimetre and the walkable verdict exact.
///
/// The pairing is the `Alignment`'s and not the two recordings' own
/// indices, so a contact one side made inside the window is not read against a
/// sample the other side had not reached yet.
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
        let sample = alignment.label(index, side_b);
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
            _ => report.push(
                Verdict::Fail,
                "collision plane",
                format!(
                    "sample {sample}: side {} carries {} and side {} carries {}, so the two \
sides disagree on whether a plane was computed at all; against \"collision plane / all six\"",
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
        sample.face().name()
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
                    left.face().name()
                },
                side_b,
                if forced_b {
                    "a forced landing"
                } else {
                    right.face().name()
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
        let sample = alignment.label(index, side_b);
        let off = distance(&left.position, &right.position);
        let (face_a, face_b) = (left.face(), right.face());
        // The arrival is judged exactly above, and sample 1 is the first one the
        // input script could have moved.
        if face_a == Face::None || face_b == Face::None {
            if off > PER_SAMPLE_METRES {
                report.push(
                    Verdict::Fail,
                    "position",
                    format!(
                        "sample {sample}: side {} is at {} and side {} at {}, {:.4} m apart, on \
a sample whose plane is {} on one side and {} on the other; against \"feet height / walking\": \
1 mm of position per sample on the samples that are not in contact",
                        side_a,
                        join_position(left.position),
                        side_b,
                        join_position(right.position),
                        off,
                        face_a.name(),
                        face_b.name()
                    ),
                );
            }
            continue;
        }
        // The pin's forced landing is not a contact with a surface: `StopFlying`
        // raised the avatar and attached a plane that names nothing, so the depth
        // against a support is meaningless and the position is judged under the
        // walking row, exactly as an airborne sample's is.
        if face_a == Face::Forced || face_b == Face::Forced {
            if off > PER_SAMPLE_METRES {
                report.push(
                    Verdict::Fail,
                    "position",
                    format!(
                        "sample {sample}: side {} is at {} and side {} at {}, {:.4} m apart, and \
{} on one side and {} on the other is a state the server put the avatar in rather than a surface \
it landed on; against \"feet height / walking\": 1 mm of position per sample on the samples that \
are not in contact",
                        side_a,
                        join_position(left.position),
                        side_b,
                        join_position(right.position),
                        off,
                        face_a.name(),
                        face_b.name()
                    ),
                );
            }
            continue;
        }
        if face_a == Face::Wall || face_b == Face::Wall {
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
        if face_a != face_b {
            report.push(
                Verdict::Report,
                "position",
                format!(
                    "sample {sample}: side {} is on {} and side {} on {}, {:.4} m apart, \
and no row of the table covers two different faces on one sample",
                    side_a,
                    face_a.name(),
                    side_b,
                    face_b.name(),
                    off
                ),
            );
            continue;
        }
        // Both sides are on the same kind of support, so the feet measure is the
        // depth against that face and not the position along it: the table's 1 mm
        // per sample belongs to the samples that are not in contact, and these are.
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

/// The moment of each contact: every change of state inside one recording, paired
/// like for like between the two, and the ones a side made alone said by side.
///
/// The moments and their pairing are read in `compare` and passed in, because the
/// offset a matched contact puts between the two recordings is also what `planes`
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
                opening.face().name(),
                opening.at_ms
            ),
        );
    }
    for &(left, right) in pairs {
        match (
            left.map(|index| &moments_a[index]),
            right.map(|index| &moments_b[index]),
        ) {
            (Some(left), Some(right)) => judge_moment(report, a, b, left, right),
            // A contact one side made alone has no row that can judge it, because
            // the table's rows are about two sides meeting the same piece; an
            // unmatched step-up is the one exception, since its row says the
            // verdict is exact and one side taking the course's step while the
            // other holds the ground below it breaks it. Which of the two a line
            // is, and the state that goes with it, is `unmatched_tail`'s decision
            // and not this loop's.
            (Some(left), None) => report.push(
                if left.change == Change::StepUp {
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
            ),
            (None, Some(right)) => report.push(
                if right.change == Change::StepUp {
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
            ),
            (None, None) => {}
        }
    }
}

/// Which of the table's rows the two recordings had anything to judge.
///
/// The course passes on one metre of travel and its nearest piece's near face is
/// 2.5 m down the walk line, so a run may meet no geometry at all. An empty
/// section is not a passing one: this says which rows a recording exercised, and
/// marks the ones it did not as unjudged rather than letting the silence read as
/// green.
fn coverage(report: &mut Report, a: &Recording, b: &Recording) {
    for face in [
        Face::Ground,
        Face::Ramp,
        Face::Wall,
        Face::Forced,
        Face::None,
    ] {
        let on = |recording: &Recording| {
            recording
                .samples
                .iter()
                .filter(|sample| sample.face() == face)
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
    // The course rezzes one tilted face and every other piece at pitch zero, so
    // a walkable support nearer the ramp's pitch than to up is called the ramp.
    // When its tilt is not the pitch the course rezzes, the name would carry a
    // contact with a face nobody built, and the report says so with the number.
    let mut off_pitch = Vec::new();
    for (which, recording) in [("a", a), ("b", b)] {
        for (index, sample) in recording.samples.iter().enumerate() {
            if sample.face() != Face::Ramp {
                continue;
            }
            let Some(tilt) = sample.plane.tilt_degrees() else {
                continue;
            };
            if (tilt - RAMP_PITCH_DEGREES).abs() > RAMP_FACE_DEGREES {
                off_pitch.push(format!(
                    "side {which} sample {} at {tilt:.3} degrees",
                    index + 1
                ));
            }
        }
    }
    if !off_pitch.is_empty() {
        report.push(
            Verdict::Print,
            "coverage",
            format!(
                "the ramp class holds {} walkable support(s) at no pitch the course rezzes: \
{}; the course's only tilted face is its ramp at {RAMP_PITCH_DEGREES} degrees",
                off_pitch.len(),
                off_pitch.join(", ")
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
the sample in and the step-up or no-step verdict on a step that persists and is not undone; \
the recipient, the collider and the contact point are unjudged because no column here carries \
them; and \"feet height / walking\"'s 2 percent on steady horizontal speed is a speed and not \
a per-sample difference, so it is unjudged here too"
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
/// (`tools/bot/src/scenario/observer.rs` 216), so it measures one client's
/// arrival and not the two servers' agreement, and on a real recording it both
/// repeats exactly and gaps by hundreds of milliseconds.
enum Timing {
    /// The sample count is inside the window and the clock does not contradict
    /// it, so the packet order is the judgment.
    Inside,
    /// The sample count is outside the window, which is the judged witness and
    /// fails on its own whatever the clock says.
    Outside,
    /// The sample count is inside the window and the clock is wider than one
    /// frame of the pin, so the two witnesses part company: the packet order
    /// cannot certify on time what the clock says was late, and the criterion is
    /// one these recordings cannot decide.
    Parted,
}

/// Reads the two witnesses of one matched transition.
fn timing(gap: u64, clock: u64) -> Timing {
    if gap > MOMENT_SAMPLES {
        Timing::Outside
    } else if clock > FRAME_MS {
        Timing::Parted
    } else {
        Timing::Inside
    }
}

/// The line the two witnesses part company on.
///
/// The sample count is the judged witness and it is inside the window, so this is
/// not a failure; but the stamps are wider than one frame of the pin, and a stamp
/// is when this watching circuit recorded a block and not when the two servers
/// agreed on the transition. Neither witness can simply be dropped for the other.
/// Honouring the count alone certifies a landing the clock says was a second late,
/// which is what the packet order was doing; honouring the clock alone judges a
/// criterion the captured fixture's own stamps show these recordings do not carry,
/// since they repeat exactly and gap by 3,043 ms between blocks that hold the same
/// position. So the criterion is reported as one these recordings cannot decide,
/// and the line carries both witnesses: `detail` already names the sample count
/// and the clock gap, and what is added here is the frame the clock gap was
/// measured against.
fn parted(detail: &str, row: &str) -> String {
    format!(
        "{detail}, and the clock is wider than one frame of the pin, which is {FRAME_MS} ms, \
while the row allows {MOMENT_SAMPLES} sample(s) of it: the two witnesses part company, so the \
heartbeat criterion cannot be judged from these recordings and the packet order does not certify \
it; against {row}"
    )
}

/// One matched contact moment, judged against the row its kind reaches.
///
/// The pair comes from [`pair_moments`], which matches on [`Moment::key`], so both
/// ends carry the same kind and the same two classes and the rule below cannot
/// depend on which recording was named first: it reads them off the left moment
/// and the right one has the same two. Of what is left, the sample count and the
/// clock are read as absolute differences and the line names both sides.
fn judge_moment(report: &mut Report, a: &Recording, b: &Recording, left: &Moment, right: &Moment) {
    let (side_a, side_b) = labels(a, b);
    // Borrowed and not owned: one report names each side in several lines, and a
    // `String` would move out of itself the first time one of them read it.
    let (side_a, side_b) = (side_a.as_str(), side_b.as_str());
    let sample = left.at + 1;
    let gap = i64::try_from(left.at)
        .unwrap_or(0)
        .abs_diff(i64::try_from(right.at).unwrap_or(0));
    let clock = i64::try_from(left.at_ms)
        .unwrap_or(0)
        .abs_diff(i64::try_from(right.at_ms).unwrap_or(0));
    let detail = format!(
        "moment: side {} changes from {} to {} at sample {} ({} ms) and side {} from {} \
to {} at sample {} ({} ms), {} sample(s) and {} ms apart{}",
        side_a,
        left.from.name(),
        left.to.name(),
        sample,
        left.at_ms,
        side_b,
        right.from.name(),
        right.to.name(),
        right.at + 1,
        right.at_ms,
        gap,
        clock,
        left.state()
    );
    match (left.change, left.to) {
        // The course's step, under the table's row for a step and a landing:
        // "step-up or no-step exact, and the sample at which the transition happens
        // either side by one heartbeat". Both sides took it, so what is judged here
        // is the sample it happened at and not whether it happened, and the
        // recorded before and after state goes with it, which is what the
        // feet-height step row asks for beside the window.
        (Change::StepUp, _) => {
            const ROW: &str = "\"obstacle collision / a step and a landing\": step-up or \
no-step exact, and the sample at which the transition happens either side by one heartbeat";
            match timing(gap, clock) {
                Timing::Outside => report.push(
                    Verdict::Fail,
                    "contact moment",
                    format!("{detail}, more than one sample either side; against {ROW}"),
                ),
                Timing::Inside => report.push(
                    Verdict::Print,
                    "contact moment",
                    format!("{detail}, inside the one-heartbeat window; against {ROW}"),
                ),
                Timing::Parted => {
                    report.push(Verdict::Report, "contact moment", parted(&detail, ROW))
                }
            }
        }
        // A step and a landing are both a ground contact that begins after the
        // recording's own opening one - every moment is, by construction, since
        // the opening contact is not a change - and the table gives them one row.
        (Change::Class, Face::Ground) => {
            const ROW: &str = "\"obstacle collision / a step and a landing\": the sample at \
which the transition happens either side by one heartbeat";
            match timing(gap, clock) {
                Timing::Outside => report.push(
                    Verdict::Fail,
                    "contact moment",
                    format!("{detail}, more than one sample either side; against {ROW}"),
                ),
                Timing::Inside => report.push(
                    Verdict::Print,
                    "contact moment",
                    format!("{detail}, inside the one-heartbeat window; against {ROW}"),
                ),
                Timing::Parted => {
                    report.push(Verdict::Report, "contact moment", parted(&detail, ROW))
                }
            }
        }
        // The ramp has no contact-moment row, so this is printed and not judged.
        (Change::Class, Face::Ramp) => report.push(
            Verdict::Print,
            "contact moment",
            format!(
                "{detail}; against no row of the table, which is Q830's first gap: the contact \
moment on a ramp has no envelope, so it is printed and never judged"
            ),
        ),
        // The wall's moment is a reported difference and not a failure, in the
        // table's own words.
        (Change::Class, Face::Wall) => report.push(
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
        (Change::Class, Face::Forced) => report.push(
            Verdict::Report,
            "contact moment",
            format!(
                "{detail}; against no row of the table, which covers a transition onto geometry \
and not a state the server put the avatar in"
            ),
        ),
        // Contact ending has no row either, and is reported beside the ones that
        // do rather than dropped.
        _ => report.push(
            Verdict::Report,
            "contact moment",
            format!(
                "{detail}; against no row of the table, which covers the moment a contact begins \
and not the moment one ends"
            ),
        ),
    }
}

/// What each sample's own bytes say about it, computed once per recording.
///
/// The persistence a step has to satisfy looks at every later flat support, so
/// reading the class and the elevation per pair would be quadratic in the file
/// bound - some sixteen thousand rows at [`SAMPLES_LIMIT`] - and the lowest one
/// after each index is carried instead, read backwards in one pass.
struct Readings {
    /// The surface class of each sample, in order.
    faces: Vec<Face>,
    /// The support elevation under each position, or `None` where the plane names
    /// no walkable surface.
    elevations: Vec<Option<f32>>,
    /// `lowest[i]` is the lowest flat support at or after index `i`, or `None`
    /// where there is none. `lowest[samples.len()]` is always that `None`.
    lowest: Vec<Option<f32>>,
}

impl Readings {
    fn of(samples: &[Sample]) -> Readings {
        let faces: Vec<Face> = samples.iter().map(Sample::face).collect();
        let elevations: Vec<Option<f32>> = samples.iter().map(Sample::support_elevation).collect();
        let mut lowest = vec![None; samples.len() + 1];
        let mut running = None;
        for index in (0..samples.len()).rev() {
            // `support_elevation` answers `Some` only for a finite elevation, so
            // this minimum is over finite numbers and cannot be poisoned by a NaN
            // a malformed row left behind.
            if faces[index] == Face::Ground
                && let Some(elevation) = elevations[index]
            {
                running = Some(match running {
                    Some(best) if best <= elevation => best,
                    _ => elevation,
                });
            }
            lowest[index] = running;
        }
        Readings {
            faces,
            elevations,
            lowest,
        }
    }

    /// The step, with its recorded before and after state, that the pair of samples
    /// at `index` and `index + 1` makes - or nothing.
    ///
    /// Two witnesses and a persistence, because any one alone is ambiguous. The
    /// support elevation has to rise, which is what the plane says about the
    /// surface under the avatar; the position Z has to rise with it, which is what
    /// the avatar did; and no later flat support may sit back at the old level,
    /// which is what makes it a step and not a bump the avatar came back off. The
    /// two thresholds are [`STEP_RISE_METRES`] for the first two and the table's
    /// own contact envelope for the last, since "back at the old level" is a
    /// statement about the level the table already allows the avatar to rest at.
    ///
    /// A fall between two flat supports is not looked for. On this course a piece
    /// is left through the air, which is a change of class [`moments`] already
    /// witnesses, and the largest per-sample fall between two flat supports in the
    /// four recordings this row was built on is 35 mm, a sixth of
    /// [`STEP_RISE_METRES`].
    fn step(&self, samples: &[Sample], index: usize) -> Option<Step> {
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
        // Written as a negation and not as two `>` tests: a NaN rise compares false
        // against every threshold, and a step that cannot be measured is not a step.
        let rose =
            (elevation_after - elevation_before > STEP_RISE_METRES) && climb > STEP_RISE_METRES;
        if !rose {
            return None;
        }
        // `after` is a flat support with a finite elevation itself, so this is
        // always `Some`; the empty arm cannot contradict a step either way.
        let still_up =
            self.lowest[index + 1].is_none_or(|lowest| lowest >= elevation_after - DEPTH_METRES);
        still_up.then_some(Step {
            elevation: (elevation_before, elevation_after),
            height: (before.position[2], after.position[2]),
        })
    }
}

/// Every change of state in one recording, in order.
fn moments(samples: &[Sample]) -> Vec<Moment> {
    let readings = Readings::of(samples);
    let mut found = Vec::new();
    for (index, pair) in samples.windows(2).enumerate() {
        let (from, to) = (readings.faces[index], readings.faces[index + 1]);
        let (change, step) = if from != to {
            (Change::Class, None)
        } else {
            // The same class on both sides of the pair, which is exactly where a
            // step hides: the course's step is flat on top, so an avatar that
            // climbed it never changes class and the transition detector sees flat
            // ground on both sides of it.
            match readings.step(samples, index) {
                Some(step) => (Change::StepUp, Some(step)),
                None => continue,
            }
        };
        found.push(Moment {
            at: index + 1,
            at_ms: pair[1].at_ms,
            from,
            to,
            change,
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
/// pin's forced landing - is separated out by [`Sample::face`] before an angle is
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
    Ok(Recording {
        path: path.display().to_string(),
        side,
        region,
        dropped,
        samples,
    })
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
    Ok(Sample {
        at_ms,
        position,
        plane: recorded_plane(raw).map_err(|error| malformed(path, line, &error))?,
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
    /// A walkable support at 40.118 degrees, the Ferroan side's own sample 10.
    /// The course rezzes no face at that pitch: its one tilted face is the ramp
    /// at 15, and the step, the wall and the landing are all at pitch zero.
    const OFF_PITCH_FACE: &str = "4acf243fe2bddf3c72c4433fb824d742";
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
    /// A flat support 0.40 m higher than [`FLAT_ABOVE`]: the course's own step,
    /// which `tools/bot/src/scenario/physics_course.rs` 168 rezzes 0.4 m thick.
    /// The same normal straight up and the height term `25.80000114440918`, which
    /// is [`FLAT_ABOVE`]'s own plus 0.4 in f32 and prints as a 0.4000 m rise.
    const FLAT_ABOVE_RAISED: &str = "00000000000000000000803f6766ce41";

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

    /// The dispatch's green half: the C# recording against a second C# recording,
    /// one server, one course, two runs whose clocks drift 400–403 ms while their
    /// contacts stay put. Nothing here is outside its envelope, so the run is
    /// green and the exit code is the zero one.
    #[test]
    fn two_csharp_recordings_are_green() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-green");
        let report = compare_pair(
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
        // One token of one row: the arrival's x, 127.9986 to 127.9987. Every
        // other byte of the two files is the same, so this is the only
        // difference the comparator can see.
        let offset = CSHARP_ROWS.replacen("405 127.9986", "405 127.9987", 1);
        assert_ne!(
            offset, CSHARP_ROWS,
            "the offset did not land in the fixture"
        );
        let report = compare_pair(
            dir.path(),
            &recording("csharp", &offset),
            &recording("csharp", CSHARP_ROWS),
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

    /// One offset, on the collision plane: the height term of sample 3's plane,
    /// 2 mm further from the surface. The table's collision-plane row allows the
    /// height term 1 mm, so this is a failure under that row, and the feet
    /// height row for a standing avatar allows the same millimetre, so the same
    /// sample fails a second time. The normal is untouched and stays inside its
    /// degree, which is what makes the height term the measure under test.
    #[test]
    fn two_millimetres_of_plane_height_fails() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-plane");
        // Sample 3's plane, whose last four bytes are its height term at exponent 4:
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
        let report = compare_pair(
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
            planes[0].contains("sample 3"),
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

    /// One offset, on the moment of a contact.
    ///
    /// The real C# recording has no moment to move: C# never leaves the ground on
    /// this course, so the recording holds exactly one contact, the opening one,
    /// and the table has no row for that - Q830's first gap. A moment can only be
    /// judged when both sides have one to pair, so this pair is the captured rows
    /// with an airborne span and a landing appended to both, side b's span two
    /// samples longer. The two landings carry the same millisecond, so the
    /// difference the failure names is the sample count and not the clock.
    #[test]
    fn a_contact_moment_two_samples_late_fails() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-moment");
        let landing = format!("5070 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let side_a = format!("4867 130.4236 128.0953 26.1987 {AIRBORNE}\n{landing}");
        let side_b = format!(
            "4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5070 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             {landing}"
        );
        let report = compare_pair(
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
            moments[0].contains("2 sample(s) and 0 ms apart"),
            "the failure does not name a sample gap with no clock gap:\n{}",
            moments[0]
        );
        assert!(
            moments[0].contains("more than one sample either side"),
            "the failure does not name the row it judges against:\n{}",
            moments[0]
        );
        // The sample at which one side is still airborne and the other has
        // landed is the same difference seen from two more measures, and it
        // fails them too.
        assert!(
            report.failures >= 3,
            "the moment failure did not reach the other measures:\n{}",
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
        let report = compare_pair(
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

    /// A walkable support at a pitch the course did not rez. The class puts it
    /// with the ramp, because its tilt is nearer the ramp's pitch than to up, and
    /// the report then says with its number that the course rezzes no such face.
    /// That is what makes the finding in `docs/found/Q834.md` readable off a run
    /// and not only off the file: a run that carried a 40 degree contact would
    /// otherwise print "the ramp" and leave the reader to decode the plane to see
    /// that nothing on the course is tilted 40 degrees.
    #[test]
    fn a_tilt_the_course_did_not_rez_is_named_with_its_number() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-off-pitch");
        let rows = format!(
            "4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5070 130.5942 128.0960 26.2487 {OFF_PITCH_FACE}\n"
        );
        let report = compare_pair(
            dir.path(),
            &recording("csharp", &format!("{CSHARP_ROWS}{rows}")),
            &recording("csharp", &format!("{CSHARP_ROWS}{rows}")),
        );
        let lines = selected(&report, "PRINT", "coverage");
        assert!(
            lines
                .iter()
                .any(|line| line.contains("side a sample 9 at 40.118 degrees")
                    && line.contains("side b sample 9 at 40.118 degrees")),
            "the off-pitch support was not named with its tilt:\n{}",
            transcript(&report)
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("no pitch the course rezzes")),
            "the line does not say the course rezzes no such face:\n{}",
            transcript(&report)
        );
        dir.assert_removed();
    }

    /// A wall's contact moment stays a reported difference, in the table's own
    /// words: the dispatch's second gap answer. Both sides meet the wall on the
    /// same sample, the moment pairs, and it is reported and not failed.
    #[test]
    fn a_wall_contact_moment_is_reported_and_not_failed() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-wall");
        let rows = format!(
            "4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             4867 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5070 130.4236 128.0953 26.1987 {AIRBORNE}\n\
             5273 130.5942 128.0960 26.1987 {WALL_FACE}\n"
        );
        let report = compare_pair(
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
        let report = compare_pair(
            dir.path(),
            &recording("csharp", CSHARP_ROWS),
            &recording("csharp", CSHARP_ROWS),
        );
        let lines = selected(&report, "PRINT", "coverage");
        assert!(
            lines
                .iter()
                .any(|line| line.contains("flat ground: 7 sample(s) on side a and 7 on side b")),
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
        // face reaches is not read as though the run judged it - and the step-up
        // verdict the support elevation now reaches is named in the same breath, so
        // it is not left unclaimed in the other direction either.
        for claim in [
            "no collider, no recipient, no contact point and no support class the server itself \
reported",
            "the step-up or no-step verdict on a step that persists and is not undone",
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

        let over = format!("{at_bound}\n");
        assert_eq!(
            over.len() as u64,
            SAMPLES_LIMIT + 1,
            "the outside fixture is not one byte over the bound"
        );
        let outside = write(dir.path(), "c.txt", &over);
        let before = refusals();
        let error = compare(&outside, &second)
            .err()
            .unwrap_or_else(|| panic!("an oversized recording was accepted"));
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
        let error = compare(&first, &second)
            .err()
            .unwrap_or_else(|| panic!("a 32-byte column of emoji was accepted as a plane"));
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
            let error = compare(&first, &second)
                .err()
                .unwrap_or_else(|| panic!("{defect} was judged instead of refused"));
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
        let error = compare(&first, &second).err().unwrap_or_else(|| {
            panic!("a recording whose count disagrees with its rows was accepted")
        });
        assert!(
            error.contains("declares 8 samples and carries 7"),
            "the refusal does not name both counts: {error}"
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
        let report = compare_pair(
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
    /// The course places a flat-topped step 0.40 m high
    /// (`tools/bot/src/scenario/physics_course.rs` 168), and `docs/found/Q834.md`
    /// 22 carries Q153d's row for it: "obstacle collision / a step and a landing:
    /// the sample at which the transition happens either side by one heartbeat".
    /// Raising both Z and the horizontal plane's height term by 0.40 m on one side
    /// for four consecutive samples leaves side B at ground level: the two heights
    /// cancel in the depth comparison, the transition detector sees flat ground on
    /// both sides of the step, and the run prints four 0.4000 m differences and
    /// exits 0 with no step moment at all.
    ///
    /// The step is witnessed by the support elevation - the Z of the plane point
    /// directly below the position, which for a flat support is the height term -
    /// and by the position rising with it. A rise that later samples undo is the
    /// avatar settling, and only a persistent one is a step.
    ///
    /// Source of the expectation: Q153d's table row as `docs/found/Q834.md` 22
    /// carries it, the 0.40 m from the course's own scenario, and the plane bytes
    /// from [`CSHARP_ROWS`]' captured C# rows.
    #[test]
    fn a_persistent_step_up_the_other_side_misses_fails_the_step_row() {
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
        let report = compare_pair(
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
        let report = compare_pair(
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
    /// Source of the expectation: the ramp's pitch from
    /// `tools/bot/src/scenario/physics_course.rs` 92 and its plane bytes from the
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
        let forward = compare_pair(dir.path(), &left, &right);
        let reversed = compare_pair(dir.path(), &right, &left);
        assert_eq!(
            (forward.failures, forward.reported, forward.printed),
            (reversed.failures, reversed.reported, reversed.printed),
            "the verdict moved with the arguments:\nforward:\n{}\nreversed:\n{}",
            transcript(&forward),
            transcript(&reversed)
        );
        for report in [&forward, &reversed] {
            let text = transcript(report);
            assert!(
                text.contains("changes to flat ground at sample 9")
                    && text.contains("changes to the ramp at sample 11"),
                "the two unlike contacts were not each reported by side:\n{text}"
            );
            let paired = ["FAIL", "REPORT", "PRINT"]
                .iter()
                .flat_map(|word| selected(report, word, "contact moment"))
                .any(|line| {
                    line.contains("flat ground at sample 9")
                        && line.contains("the ramp at sample 11")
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
        let report = compare_pair(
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
    /// (`tools/bot/src/scenario/observer.rs` 216) and not when the two servers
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
        let report = compare_pair(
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
    /// exists, so on this pair it names sample 9 as unjudged and the run then
    /// judges it. Deriving that row from the pairing is a rewording of every
    /// transcript whose sides differ in length and is left open; whichever way
    /// it goes, the sample the pairing leaves unpaired has to stay named.
    ///
    /// Source of the expectation: the bound the pairing has to respect is
    /// [`SAMPLES_LIMIT`], the file bound `live.course-samples-bytes` reports
    /// under, and both recordings are inside it; the rows are [`CSHARP_ROWS`]'
    /// captured C# rows, the first six of them reused verbatim on the second
    /// side so neither recording holds a row the capture did not witness.
    #[test]
    fn a_contact_one_sample_early_on_the_shorter_side_pairs_no_sample_past_it() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q834-backward");
        let approach = format!("4867 130.4236 128.0953 26.1987 {AIRBORNE}\n");
        let landing = format!("5070 130.5942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let after = format!("5273 130.7942 128.0960 26.0487 {FLAT_ABOVE}\n");
        let side_a = format!("{CSHARP_ROWS}{approach}{landing}{after}");
        let prefix: Vec<&str> = CSHARP_ROWS.lines().take(6).collect();
        let side_b = format!("{}\n{approach}{landing}", prefix.join("\n"));
        let report = compare_pair(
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
                .any(|line| line.contains("1 sample(s) apart")),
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
}
