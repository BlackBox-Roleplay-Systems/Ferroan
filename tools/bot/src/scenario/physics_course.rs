// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The course and the proof of who owns the pose (Q830, repaired by Q909).
//!
//! Two circuits. The walker rezzes a flat platform and, standing on it, a low
//! step, an inclined ramp, a high step, a wall and a raised landing by normal
//! viewer messages, walks a fixed input script along the line they stand on,
//! teleports the walker beyond the high step and walks it into the wall, and
//! deletes them again; the watcher samples the walker's pose the whole time and
//! the run writes those samples to one file. Every message is one a viewer
//! sends, the same-region teleport request included, so the same code runs
//! against a Ferroan home and against a C# one and nothing here branches on
//! which it is - the only branch is the file's name.
//!
//! The pieces stand on the walk line and each one is a different box at a
//! different tilt, because `ObjectAdd` carries a scale and a rotation and nothing
//! else about a shape: those two fields are the whole claim a piece can make, and
//! four identical cubes at four places would let one wait stand for all four.
//! What the avatar does when it meets them - whether it climbs the ramp, is held
//! by the high step, or passes through both - is the two-server comparison Q834
//! owns, and this row does not assert it; the wall's approach asserts only that
//! the walker gets to it, and how each engine answers there the samples carry.
//!
//! # What Q909 changed here
//!
//! Q153d ran this course against both servers and got ten failures it could not
//! explain, because the course itself had four faults and each one of them put a
//! server's own answer into the input:
//!
//! - [`walk_course`] aimed each update at the position the region had last
//!   reported for the walker, so the two sides' packets differed in a field and
//!   differed by however far each server had got. It now sends a position read
//!   off nothing: the arrival's own, advanced by [`SCRIPT_STRIDE`] per update.
//! - The course stood on generated terrain, and `InitialTerrain` is `pinhead-island`
//!   on both servers, a bowl whose surface falls away from the arrival by 0.045 m over
//!   the first 2.1 m of the walk line and by 0.529 m over the first 7.3 m — measured
//!   from the teardown of the six legs Q909 ran, where each server's walker comes to
//!   rest on the terrain once [`PLATFORM`] is the last prim deleted, under a contact
//!   normal tilted 1.817 to 8.588 degrees from vertical. Q153d's plane row asks for a
//!   normal "within 1 degree on an isolated flat face". [`PLATFORM`] is rezzed under
//!   the whole course so that face exists.
//! - Its one step was rezzed at 0.4 m against a pin `StepHeight` of
//!   [`STEP_HEIGHT`], which is the limit case rather than a case: Q153d measured
//!   a rise of 0.4513 m against a declared 0.45. [`COURSE`] now carries two steps,
//!   one a clear fifth of a metre under that number and which has to be climbed, and
//!   one a clear third over it and which has to be refused; the two rises are read
//!   off their boxes and held to [`STEP_CLEARANCE`] by
//!   `the_two_steps_stand_either_side_of_the_pin_step_height`.
//!
//! The fourth fault - no log that says what either server commanded - is not
//! here: it is the server side's, and this file's part of it is that the input is
//! now identical on both, so a log of either side's commands can be read against
//! the other's without first asking whether the two were given the same thing.
//!
//! # The wall the re-review's third FIX restored, and the approach that reaches it
//!
//! The course the first review measured carried a fifth piece, a wall 0.3 m
//! thick and 2.0 m tall at 10.5 m down the walk line, behind the high step and
//! in front of the landing. Its fourth FIX took the wall out on a premise this
//! module carried for it - that neither approach the ruling named exists on
//! both servers with what the bot has - and the re-review's third FIX refuted
//! the premise, with the witnesses below. The ruling had offered "gave the wall
//! a short walk of its own or took it out"; the previous round took the second
//! option on a false fact, and this is the first.
//!
//! The refuted premise, claim by claim. A teleport of the walker inside the
//! region was said to reach "the Ferroan region's remote console and nowhere
//! else" - that conflates two doors. The remote console is the script-teleport
//! scenario's own (`xtask/src/grid.rs` 306, 1871 and 2099, `xtask/src/live.rs`
//! 1564); the walker's request is the viewer's own `TeleportLocationRequest`,
//! which `ferroan-protocol` carries, which [`crate::world::teleport_to`] at
//! `tools/bot/src/world.rs` 296 builds, and which `super::teleport_scenario`
//! at `tools/bot/src/scenario.rs` 2224-2291 sends against both servers today -
//! reading the region handle off the arrival at 2238, sending the request at
//! 2249 and verifying the landing at 2263. Ferroan answers it at
//! `crates/ferroan-client/src/circuit.rs` 5382, through `local_teleport` 8247
//! and `teleport_to` 8898, which checks the region handle against the region's
//! own offset and fails the request rather than guessing; the pin answers it at
//! `LLClientView.cs` 10776, through `OnTeleportLocationRequest` into
//! `EntityTransferModule.TeleportAgentWithinRegion` 701-776, which raises Z to
//! the ground plus half the avatar's height plus 0.1 - Ferroan from the same
//! numbers at `crates/ferroan-scene/src/frame/scene_local_teleport.rs`
//! 463-484 - zeroes the velocity, turns the walker onto the request's look
//! direction and teleports it. "Ferroan-protocol carries no viewer-to-server
//! teleport request" was contradicted by the import at `world.rs` 18 itself,
//! and the second seat the same paragraph ruled out was never needed: the
//! approach is the walker's own, and [`super::Harness`]'s two accounts carry it.
//!
//! So the wall stands where it stood, [`COURSE`]'s fifth piece at 10.5 m, and
//! [`approach_wall`] gives it the approach the review named, verbatim: "use the
//! same short approach from beyond the high step on both servers, and record
//! that each walker reaches it." One code path and no branch on which region
//! answered, the walk's own discipline. The request carries the region handle
//! the walker's own arrival reported and the arrival's own facing as its look
//! direction; the landing point is [`APPROACH_ALONG`] metres down the line, in
//! the gap between the high step's far face at 8.5 m and the wall's near face
//! at 10.35 m; the region's `TeleportLocal` is verified against the request
//! before a single update is sent; then [`APPROACH_STEPS`] updates of the same
//! scripted mechanics walk the walker into the wall; and the gate is the
//! watcher's own view, judged against the wall's finite near face by [`reach`]
//! and not against a distance down the line alone - the walker counts as reached
//! when the watcher saw it within [`REACH_BAND`] metres of the face, across the
//! face's own width and not past it, a band wider than the largest hold the
//! recorded legs measured ([`RECORDED_HOLD`], from Q909's FIX 6) and short of
//! the landing band, so a teleport alone cannot satisfy it. The run's verdict
//! records each walker's reach, or the run fails with why it did not get there -
//! and a walker seen past the face or beside it fails as a miss and not as a
//! negative hold, which is the review's FIX on the wall.
//!
//! The landing stands past the wall at 11.5 to 14.5 m and no side reaches it on
//! foot. The refusal holds the walk at 7.5 m, the approach's walker is held at
//! the wall, and a server that climbs the rise the pin refuses walks on to the
//! wall and is held by it - which is the one side worth a finding, and the
//! wall's. The landing is kept because the ruling named the wall and not it,
//! and because it is the far end of the line [`SCRIPT_STEPS`] is long enough to
//! carry past.
//!
//! # The six legs the second re-review's FIX 3 asked for
//!
//! FIX 3 of the second re-review - `codex-review-auto-20270101-0511.md`'s Q954
//! section, and not the third FIX of the first re-review that restored the wall
//! above - is that the required movement cases and their controls are missing. The
//! dispatch brief's sixth line asks both servers to walk "onto and off a low box,
//! up a 0.4 m step, fall from a height and land", and to give each verdict a
//! control that would fail. The executed course had a 0.25 m step and a 0.80 m
//! step, a wall, and a landing no side reaches on foot, and no leg that walks onto
//! or off anything: of the brief's four verdicts, "stopped before the wall" was
//! read from [`approach_wall`]'s gate, "comes to rest" from the settle the
//! re-review's FIX 4 put into it, and the other two - "stands on the box" and
//! "never below the ground" - were not read at all, and neither recording carried a
//! landing.
//!
//! [`course_legs`] is the answer, and it is six legs and not four: three cases and
//! their three controls, each [`place_and_walk`] to a target of its own and a judge
//! of its own, and each control differing from its case by nothing but the
//! [`delete_piece`] before it. The wall-less control runs first of the six, because
//! the wall is the piece the approach had just met and taking it away after the box
//! and the step legs would leave those two walking past a hole in a course the
//! earlier legs had already measured. Two new pieces make the cases possible - the
//! box at 18.0 m, 0.30 m over the platform's top and two metres of box to stand on,
//! and the 0.4 m step at 22.0 m against the pin's [`STEP_HEIGHT`] of 0.45 - and
//! [`PLATFORM`] grew from twenty metres to thirty to carry them. The two stand 2.5 m
//! apart and that gap is not spare room: a leg's [`LEG_STEPS`] walk ends past its
//! own piece and short of the next one's, and a leg that walked further would walk
//! out of the box and into the step, so the box's control would report a rise
//! against the step and pass as a stand.
//!
//! Each verdict is read by a judge of its own, and a judge reads a **fact** and not
//! a number from the other server. [`judge_control`] reads how far down the walk
//! line the watcher saw the wall-less control and reports both of its faces, the
//! wall's at 10.35 m and the landing's near face at 11.5 m, past or short.
//! [`judge_stood`] reads the **rise** over the platform's top and not a height - the
//! highest sample less the one the walker walked in on, and not the highest sample
//! short of the piece's own face, whose lean the capsule is already carrying by then -
//! so the settling cancels and the 0.30 m box and the 0.40 m step are one judgment.
//! [`judge_ground`] reads a minimum against [`Z_TOL`] *and* a drop against the
//! landing's own 1.4 m, because a bound on a minimum is satisfied by a leg that
//! never fell. [`settle_verdict`] ends every leg's sentence, and the six sentences
//! ride [`verdict`] whether the run passes or fails, because after this FIX they are
//! the only place the box, the 0.4 m step and the fall are read from.
//!
//! A leg therefore reports and a leg fails, and the two are separate lists.
//! [`verdict`] fails a run on a leg that never arrived or never came to rest and not
//! on one whose numbers differ, because the two servers' engines differ and the
//! brief's verdict is "never below the ground" and not "1.4 m to the millimetre";
//! [`STOOD_RISE_TOL`] and [`FALL_DROP_TOL`] are written down from what the legs
//! measure and not reasoned about, in the same way [`RECORDED_HOLD`] was, so the
//! first run on both servers cannot be reddened by either.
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

use ferroan_protocol::msgs::AgentUpdate;
use glam::{Quat, Vec3};
use uuid::Uuid;

use super::observer::{POSE_SAMPLE_LIMIT, PoseSample};
use super::{Harness, ObserverSession, near_vec};
use crate::session::{Agent, Session};
use crate::world::{self, SeenObject};

/// How long each wait for a region's reply is allowed to take, the same span
/// the prim scenarios use.
///
/// Fifteen thousand milliseconds and not fifteen seconds, because the const block
/// below holds the settle gate's two bounds against it and a `Duration`'s ordering
/// operator is not a const function - comparing two `Duration`s in a `const` item
/// is `E0015`, which is the error this pair was written to avoid. [`WAIT_MS`] is
/// the same span in the unit the settle bounds are written in.
const WAIT_MS: u64 = 15_000;
const WAIT: Duration = Duration::from_millis(WAIT_MS);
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
///
/// One hundred is long enough that the script is never what limits how far a side
/// gets. Each iteration costs the two drives below it, 200 ms, so a hundred
/// held-forward updates are twenty seconds of continuous walking: at the walk speed
/// the pin declares - `AgentControlMidVel` 0.6 x 4.096 m/s scaled by
/// `AvatarWalkSpeedFactor` 0.78125, `ScenePresence.cs` 1142 and `JoltConfig.cs`
/// 201-204 - that is 38 m down the line, and the course ends at 22.5 m, the 0.4 m
/// step's far face. A side that stops earlier stopped because a piece refused it.
///
/// It was sixty, and the re-review's FIX 3 is what moved it: the course ended at
/// the landing's far face at 14.5 m and the camera field carried 15 m past it, so
/// the claim held on both counts. The box and the 0.4 m step now stand past the
/// landing and the course ends at 22.5 m, which sixty updates' 15 m field no longer
/// reaches, so the step count went up with the course rather than the claim going
/// down. A
/// hundred and not ninety because the field is [`SCRIPT_STEPS`] x [`SCRIPT_STRIDE`]
/// and ninety of them carry exactly 22.5 m - the far face and not past it.
const SCRIPT_STEPS: usize = 100;
/// How far down the walk line the scripted position advances with each update, in
/// metres.
///
/// The position field is the camera's and not the avatar's on either server - it
/// reaches `ScenePresence.CameraPosition` for the camera raycast
/// (`ScenePresence.cs` 3050) and the movement significance test alone
/// (`LLClientView.cs` 8809-8811, `crates/ferroan-scene/src/motion.rs` 1517) - so
/// this number cannot make an avatar walk. It is here because the field is in the
/// packet, and a packet field the region wrote is not a field the bot can call
/// its own input.
///
/// A quarter of a metre per update at the 200 ms the two drives cost is a walk of
/// a little over a metre a second, which is a viewer's pace and not a server's, and
/// one hundred of them carry the field twenty-five metres down the line - past
/// the 0.4 m step's far face at 22.5 m, so the course runs out of course rather than
/// the script running out of it.
const SCRIPT_STRIDE: f32 = 0.25;
/// How much forward travel the watcher has to see before the walk counts.
const FORWARD: f32 = 1.0;
/// How far down the walk line the wall approach's teleport lands the walker, in
/// metres.
///
/// The middle of the gap between the high step's far face at 8.5 m and the
/// wall's near face at 10.35 m, and far enough past the high step that the
/// walker has to be walked the last metre by the approach's own script rather
/// than handed to it by the landing. [`LAND_TOL`] keeps the landing's own band
/// inside the gap, so the request and the box cannot disagree about which side
/// of the wall the walker stands on.
const APPROACH_ALONG: f32 = 9.0;
/// How many scripted updates the approach walks with.
///
/// Four times the updates the gap needs: the walker lands 1.35 m short of the
/// wall's near face, the engine's hold keeps the last 0.25 m of that out of the
/// walk, and at the walk speed the pin declares the metre that remains takes
/// three updates - twelve leaves the rest of them pressing the wall, which is
/// what gives the samples the wall class exists to record. The camera field
/// runs to [`APPROACH_STEPS`] x [`SCRIPT_STRIDE`] = 3.0 m past the landing
/// point, past the wall's near face, so the last updates carry the camera
/// against the wall the avatar is held by - the walk's own discipline of input
/// the region can answer with.
const APPROACH_STEPS: usize = 12;
/// The horizontal tolerance the landing is verified against, in metres.
///
/// A same-region request moves the walker no further horizontally than the
/// region's own Z raise - both servers answer with `TeleportStart`/`TeleportLocal`
/// at the requested X and Y - so this is room for the packet's rounding and the
/// two servers' `half_height` arithmetic, and no more. [`LAND_TOL`] x two is the
/// width of the landing's band, which `the_approach_lands_in_the_gap_and_reaches_the_wall`
/// holds inside the gap between the high step and the wall.
const LAND_TOL: f32 = 0.4;
/// How far down the walk line the box leg puts the walker before it walks, in
/// metres.
///
/// Half a metre short of the box's near face at 17.0 m, so the box is met by the
/// leg's own script and not by the landing: [`STEP_ALONG`] is set the same way, and
/// [`FALL_ALONG`] is the one target of the six that is a surface and not a gap.
const BOX_ALONG: f32 = 16.5;
/// How far down the walk line the 0.4 m step leg puts the walker, in metres. Half a
/// metre short of the step's near face at 21.5 m, and past the box's far face at
/// 19.0 m, so a leg that climbed the box and walked on is not put down inside it.
const STEP_ALONG: f32 = 21.0;
/// How far down the walk line the fall leg puts the walker, in metres: the landing's
/// own centre at 13.0 m, and the one target of the six that is a surface and not a
/// gap. The walker is put on top of it - [`ARRIVAL_ABOVE_GROUND`] above the landing's
/// top, the height the region reports a standing avatar at - and walks off its far
/// face at 14.5 m onto the platform's top, which is the ground the fall's bound is
/// read against.
const FALL_ALONG: f32 = 13.0;
/// How many scripted updates each of the re-review's FIX 3 legs walks with.
///
/// Fewer than the [`APPROACH_STEPS`] the approach carries, and for the opposite
/// reason: the approach has a wall at the end of its walk to be held by and none of
/// these legs has, so a leg's walk has to be long enough to take the walker onto a
/// piece and off its far face and no longer. Each update costs 200 ms and the walk
/// speed the pin declares carries 0.38 m of it, so eight carry 3.0 m, and each of
/// the three targets is half a metre short of the face its leg is about. The box
/// leg's 3.0 m take it half a metre past the box's far face at 19.0 m and two metres
/// short of the 0.4 m step's near face at 21.5 m; the step leg's take it a metre and
/// a half past the step's far face at 22.5 m and two metres short of the platform's
/// edge at 26.5 m; and the fall leg's take it off the landing's far face at 14.5 m
/// and onto the platform, a metre short of the box it is about next.
///
/// Those gaps are what makes the box's control a control. With the approach's twelve
/// the box leg would walk out of the box and into the 0.4 m step, and the control -
/// the same walk with the box deleted - would then be reporting a rise against the
/// step and passing as a stand.
///
/// The camera field is [`LEG_STEPS`] x [`SCRIPT_STRIDE`] = 2.0 m past each target and
/// so past the face the leg meets, the last updates pressing against it rather than
/// stopping short - the approach's own discipline of input the region can answer
/// with, at a length this course's gaps allow.
const LEG_STEPS: usize = 8;
/// How much of a piece's own top the watcher has to see as a rise before the leg
/// counts as having stood on it, in metres.
///
/// A tolerance on the **difference** of two heights and not on either height, which
/// is what keeps it small: an avatar settles about a tenth of a metre below the
/// height its own arrival reported on flat ground, and the same tenth is in both
/// readings, so it cancels and what is left is the piece's own top. The bounds the
/// course's earlier legs needed were absolute - [`RECORDED_HOLD`] is the largest
/// hold any recorded leg measured - because a hold is read off one number and not
/// off two.
///
/// Written down from the rise the legs measured and not reasoned about, in the same
/// way [`RECORDED_HOLD`] was: a leg reports the rise it saw whatever this const says,
/// so the first run on both servers cannot be reddened by it and the number is set
/// after the run and not before.
const STOOD_RISE_TOL: f32 = 0.10;
/// How far the fall leg's drop may be from the landing's own height before the leg
/// stops claiming it, in metres.
///
/// The same tolerance as [`STOOD_RISE_TOL`] and for the same reason: a drop is the
/// difference of two heights read off the same avatar over the same ground, so the
/// tenth of settling that is in each cancels and what is left is the geometry - here
/// the landing's own 1.4 m and not the walker's standing height, which is in both
/// readings. Written down from what the legs measure and not reasoned about, in the
/// same way, and a leg reports the drop it saw whatever this const says.
///
/// It is not a gate but a reading, like the rest of a leg's sentence: [`verdict`]
/// fails a run on a leg that never arrived or never came to rest and not on one whose
/// numbers differ, because the two servers' engines differ and the brief's verdict is
/// "never below the ground" and not "1.4 m to the millimetre".
const FALL_DROP_TOL: f32 = 0.10;
/// How wide the band in front of the wall's near face is, in metres: the walk's
/// own measure of "at the wall", and the distance the gate allows between the
/// watcher's view of the walker and the face.
///
/// It is a width and not a threshold, and the review's FIX on the wall is that the
/// gate had been reading it as one. A pose counts when it stands between the band's
/// near limit, [`wall_face`]'s face less this, and the face itself - and when it
/// stands across the face's own width as well as down its line. A pose past the
/// face or beside it is a miss and fails the run, because a walker that went
/// through the wall or around it was not held by it.
///
/// Wider than [`RECORDED_HOLD`], the largest hold any recorded leg measured short
/// of a face, and short of the landing band's far edge at
/// [`APPROACH_ALONG`] + [`LAND_TOL`]: a walker handed to the landing without
/// walking cannot satisfy the gate, and a walker held short of the face by the
/// engine's own capsule arithmetic - as all recorded legs were - can.
const REACH_BAND: f32 = 0.45;
/// The largest hold a recorded leg measured short of a face, in metres.
///
/// 0.2516 m short of the high step's near face, from the six saved legs'
/// refused walkers, Q909.md's FIX 6 arithmetic (135.5 - 135.2484). The gate
/// [`REACH_BAND`] is wider than this because the hold is a property of the
/// engine's capsule and the approach walks a fresh gap, not because the hold was
/// measured to the wall.
const RECORDED_HOLD: f32 = 0.2516;
/// The most two consecutive pose samples may move and still read as the walker
/// standing still, in metres. The wall gate's settle, and taken off the two
/// recordings rather than reasoned about.
///
/// A centimetre. Every walking pair in either file moves further: the C# leg's
/// blocks advance 0.1713 m to 0.1717 m across the walk and 0.1354 m and 0.1367 m
/// after the landing, and Ferroan's 0.1707 m, so a centimetre sits thirteen times
/// under the smallest of them. It sits above the 0.6 mm the two C# rows at stamp
/// 17228 differ by, which is the pair this constant alone would have to turn away
/// and cannot - see [`SETTLE_SPAN_MS`], whose strict stamp is what turns it away.
///
/// Three dimensions and not two down the walk line: the C# landing settles
/// 25.9600 down to 25.9406 and back to 25.9480 inside one stamp, 19.4 mm of Z and
/// no X at all, and a horizontal-only rule would read that settle as a still pair
/// if a later block ever repeated it across a stamp boundary.
const SETTLE_TOL: f32 = 0.01;
/// The least interval, in milliseconds, between the two samples a settle is read
/// off.
///
/// Two hundred, which is the shortest gap between two distinct stamps either
/// recording's walking legs produced: C# 7702 to 7904 is 202 ms and 7904 to 8105
/// is 201 ms, and Ferroan 4661 to 4862 is 201 ms. The gate's claim is an
/// observation *across a nonzero interval*, so a pair inside the region's own
/// cadence carries no interval the two servers were measured to produce - and the
/// comparison is strict on the stamp and not only on the span, because the C#
/// file's rows at 17228 are 0.0006 m apart at one stamp and 0.7804 m behind the
/// sample before them. Two lines of one block, or one block re-sent, are not a
/// walker that stopped.
const SETTLE_SPAN_MS: u64 = 200;
/// How long the pose stream has to stay silent after the last sample the band
/// held, in milliseconds, for the silence itself to read as the walker standing
/// still.
///
/// A second and a half, and the reason the bound is needed at all is that a region
/// broadcasts an avatar block when the avatar moves. A walker held against a wall
/// stops producing them, so [`SETTLE_TOL`] has no second sample to compare against
/// on a run that went well, and a gate that waited only for a still pair would run
/// [`WAIT`] out and fail the best case it had. Silence is the same observation as a
/// small displacement and carries the same weight.
///
/// It is set above every gap a *moving* walker left between two samples in either
/// recording - 813 ms is the largest, Ferroan 3848 to 4661, against 407 ms and
/// 608 ms on the C# leg's own walk - by nearly twice, so a walker still walking
/// cannot reach it by being quiet between two blocks, and it is a tenth of the
/// [`WAIT`] the gate is bounded by.
const SETTLE_SILENCE_MS: u64 = 1500;
/// The largest rise a Jolt character auto-climbs without a jump, in metres:
/// `CharacterDesc.Default`'s `StepHeight = 0.45f` at Pin10
/// `7dbaf74dd6`, `IPhysicsBackend.cs` 354. Ferroan carries the same number.
///
/// This is the pin's and not this course's, and the course's two steps are placed
/// either side of it by at least [`STEP_CLEARANCE`].
const STEP_HEIGHT: f32 = 0.45;
/// The least clearance the course's two steps keep from [`STEP_HEIGHT`], in metres.
///
/// A floor and not the distance itself, because "clearly below" and "clearly above"
/// have to be a number and not an adjective, and the two steps do not have to be the
/// same distance from the limit. Q153d's step was 0.4 m of box against this 0.45 and
/// measured a rise of 0.4513 m, which is the limit case: a server that climbs it and
/// a server that refuses it are both within a few centimetres of the truth, and the
/// course could not tell them apart.
///
/// Fifteen centimetres is a third of the step height, three times the 0.05 m the
/// measured rise of Q153d's box ran over its own 0.4 m, and three times
/// [`Z_TOL`], the vertical tolerance a wait allows - so nothing a placement error or
/// a tolerance can move brings either step within reach of the limit.
/// `the_two_steps_stand_either_side_of_the_pin_step_height` reads both rises off
/// their boxes and holds them to this.
const STEP_CLEARANCE: f32 = 0.15;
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

/// One prim of the course: what it is called, how far down the walk line it
/// stands, how high its centre sits above the ground, the box that makes it, and
/// its tilt in degrees.
///
/// `ObjectAdd` carries a scale and a rotation and nothing else about a shape, so
/// those two fields are the whole claim a piece can make. Four pieces that differ
/// only in position and name - which is what this row used to send, one 0.5 m
/// cube at four places - are indistinguishable on the wire: one wait is satisfied
/// by any of them, and a run can report four confirmed pieces while the region
/// holds four copies of the same box.
#[derive(Clone, Copy)]
struct Piece {
    name: &'static str,
    /// Metres down the walk line from the arrival.
    along: f32,
    /// Metres the centre sits above [`PLATFORM`]'s top, the terrain surface under
    /// the arrival. Not every piece rests on it: the landing is raised above it.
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

/// The flat ground the whole course stands on.
///
/// Q153d's course stood on generated terrain, and `InitialTerrain` is
/// `pinhead-island` on both servers (`Scene.cs` 2386-2396,
/// `crates/ferroan-scene/src/initial.rs` `DEFAULT_INITIAL_TERRAIN`), a bowl whose
/// surface falls away from the arrival by six centimetres over the 2.5 m to the
/// first piece. Q153d's plane row asks for "the normal within 1 degree on an
/// isolated flat face, away from edges", and a bowl is not an isolated flat face:
/// its normal is never quite up, and the two servers' normals over the same ground
/// are compared against a millimetre they cannot both hold.
///
/// One prim, because a seam between two slabs is an edge and an edge is the one
/// contact the comparator must not judge. Thirty by ten metres covers the whole
/// course - the first piece's near face is 2.0 m down the line and the last one's
/// far face is 22.5 m - and ten metres across covers the widest piece at 1.5 m
/// either side of the walk line. Its top sits at the terrain surface under the
/// arrival and not above it, so the avatar's feet, a centimetre over that surface
/// when the region puts it there, are a centimetre over this and not inside it.
///
/// It grew from twenty metres by ten at 6.5 m down the line and its near edge did
/// not move. The re-review's FIX 3 put the box and the 0.4 m step past the landing,
/// and the two were not squeezed into the two metres between the landing's far face
/// at 14.5 m and the old far face: they stand 2.5 m apart so that each leg's own
/// walk, [`LEG_STEPS`] updates of 0.384 m, ends past that leg's piece and short of
/// the next one's near face. A leg that walked further would walk out of the box and
/// into the step, and the box's control - the same walk with the box deleted - would
/// then report a rise against the step and pass as a stand. Thirty metres puts the
/// far edge at 26.5 m, 4.0 m past the last piece, and growing east kept one prim,
/// one seam and the same top under the same terrain.
///
/// Its bottom is therefore under the terrain by its own thickness, and that is the
/// one piece for which the claim "nothing stands under the ground" does not hold:
/// this is the ground.
///
/// The size is inside both servers' non-physical cap. `ObjectAdd` carries no
/// physics flag, so `SceneObjectPart` rezzes the prim with `PrimFlags.Physics`
/// clear (`SceneObjectPart.cs` 2350) and `ClampScale` takes the non-physical pair,
/// 256 m a side (`Scene.cs` 211, `crates/ferroan-region/src/config.rs` 3924) - not
/// the physical pair, whose cap is 10 m and would have cut this prim to a third of
/// its length at thirty metres.
const PLATFORM: Piece = Piece {
    name: "platform",
    along: 11.5,
    above: -0.3,
    size: Vec3::new(30.0, 10.0, 0.6),
    pitch: 0.0,
};

/// The seven pieces of the course, in the order the bot rezzes them. Six rest on
/// [`PLATFORM`]; the landing is raised above it.
///
/// All of them stand on the walk line rather than beside it, so the fixed input
/// script is routed along the line the pieces occupy. Contact is not part of what
/// the run claims: the watcher passes at [`FORWARD`] metre of travel and the
/// nearest piece's near face is 2.0 m down that line, so a passing run may never
/// meet the geometry - and the wall past 10.35 m is met only by the approach,
/// which teleports the walker past the refusal to reach it.
///
/// The two steps are the reason Q909 re-cut this course. The first is a quarter of a
/// metre of box and rises [`STEP_HEIGHT`] minus 0.20 m, which any character carrying
/// the pin's `StepHeight` has to climb; the second is 0.8 m of box and rises 0.35 m
/// over it, which the same character has to refuse. A step either side of the limit
/// is the measurement, and one step at the limit - which is what Q153d had, 0.4 m of
/// box measuring a 0.4513 m rise - is not. Both clearances are at least
/// [`STEP_CLEARANCE`], and `the_two_steps_stand_either_side_of_the_pin_step_height`
/// reads the two rises off these boxes and not off this paragraph.
///
/// The 0.4 m step is the case those two clearances were cut away from, and the
/// re-review's FIX 3 asks it back: the dispatch brief's sixth line names "up a 0.4 m
/// step", and the course carried a quarter of a metre and 0.8 m around a gap Q909
/// cut deliberately. It comes back as a third piece and not as a replacement. Its
/// rise sits below the pin's `StepHeight` 0.45 and inside [`STEP_CLEARANCE`] of it,
/// so the compiler holds that position in the block below and the run records which
/// way the engine resolved it: a difference between the two sides there is a finding
/// and not a failure of the course, which is what "judge by facts and not by equal
/// numbers" asks for.
///
/// The box is two metres long with a 0.30 m rise, past the landing at 17.0 m, and it
/// is the brief's "onto and off a low box": long enough that a side which climbs it
/// has ground to stand on for a leg and then a step back down to the platform's top,
/// and low enough that the same side walks off its far face rather than down a rise
/// it cannot refuse. The fall's leg is a teleport onto the landing and a walk off its
/// far face, and needs no piece of its own.
///
/// The two stand 2.5 m apart, the box's far face at 19.0 m and the step's near face
/// at 21.5 m, and the gap is not spare room: [`LEG_STEPS`] is what keeps a box leg's
/// own walk inside it, and a leg that walked further would walk out of the box and
/// into the step, so that the box's control - the same walk with the box deleted -
/// would report a rise against the step and pass as a stand.
///
/// The wall stands between the high step and the landing, 0.3 m thick and 2.0 m
/// tall at 10.5 m, and the walk never reaches it: the refusal holds the walker at
/// 7.5 m, three metres short of its near face. It is the approach's piece, and
/// [`approach_wall`] gives it the walk the re-review's third FIX asked for - the
/// module doc's section on that FIX carries the restoration and the witnesses
/// with it.
///
/// The landing stands past the wall, so no side reaches it on foot: the walk is
/// held at the refusal, the approach's walker at the wall, and a server that
/// climbs the rise the pin refuses walks on to the wall and is held by it - the
/// one side worth a finding. That is the course working and not the script
/// running out: [`SCRIPT_STEPS`] carries the walker thirty-eight metres at the speed
/// the pin declares and its camera field twenty-five, past every piece including the
/// 0.4 m step's far face at 22.5 m, and the landing is kept because the ruling named
/// the wall and not it. It is the fall leg's height as well, and
/// the reason a fall leg needs no piece of its own: a teleport onto its top and a
/// walk off its far face is a 1.4 m fall onto the platform, and the platform's top
/// is the ground the "never below the ground" bound is read against rather than a
/// terrain bowl whose surface under a fall nobody measured.
const COURSE: [Piece; 7] = [
    Piece {
        name: "step",
        along: 2.5,
        above: 0.125,
        size: Vec3::new(1.0, 3.0, 0.25),
        pitch: 0.0,
    },
    Piece {
        name: "ramp",
        along: 5.0,
        // The centre height that puts the ramp's lowest corner on the platform's
        // top: half its 2.0 m length times sin 15 degrees plus half its 0.2 m
        // thickness times cos 15 degrees, 0.258819 + 0.096593.
        // `the_ramp_rests_on_the_ground_it_climbs_from` recomputes both terms from
        // `RAMP_PITCH` and the box, so the number cannot drift away from them.
        above: 0.355412,
        size: Vec3::new(2.0, 3.0, 0.2),
        pitch: RAMP_PITCH,
    },
    Piece {
        name: "step-high",
        along: 8.0,
        above: 0.4,
        size: Vec3::new(1.0, 3.0, 0.8),
        pitch: 0.0,
    },
    Piece {
        name: "wall",
        along: 10.5,
        above: 1.0,
        size: Vec3::new(0.3, 3.0, 2.0),
        pitch: 0.0,
    },
    Piece {
        name: "landing",
        along: 13.0,
        above: 1.2,
        size: Vec3::new(3.0, 3.0, 0.4),
        pitch: 0.0,
    },
    Piece {
        name: "box",
        along: 18.0,
        // Half its 0.3 m thickness, so the box rests on the platform and its top is
        // 0.30 m above the platform's top. Two metres long and not one: a leg to
        // stand on is what makes "onto and off" two halves and not a step up and a
        // step back down from the same place.
        //
        // Four metres across the walk and not the other pieces' three, and the width
        // is the only axis that can tell it apart from the ramp. A wait matches an
        // object's box on every axis at once, so two pieces are confusable only when
        // all of their axes are close: a 2.0 m ramp and a 2.0 m box, both three
        // metres across, differ by 0.1 m on the one axis they share and by nothing on
        // the others. Its length is fixed by the two metres of box it spans down the
        // walk and its thickness by the 0.30 m top a leg is stood on, so the width is
        // what is left, and four metres keeps it a full metre clear of every other
        // box under the 0.5 m floor `MIN_SCALE_GAP` sets in this file's tests.
        above: 0.15,
        size: Vec3::new(2.0, 4.0, 0.3),
        pitch: 0.0,
    },
    Piece {
        name: "step-04",
        along: 22.0,
        // Half its 0.4 m thickness, and the same 0.4 m of box Q153d carried: a rise
        // of 0.40 m against the pin's `StepHeight` 0.45, and inside the 0.15 m
        // clearance the two steps above were cut to keep. The block below holds that
        // position against the compiler.
        //
        // Four metres across for the reason the box is, and against two conflicts
        // rather than one: at three metres it shares the length of both steps down
        // the line and differs from them by 0.15 m and 0.4 m of thickness, which is
        // under the same 0.5 m floor. Its length is the 1.0 m of box the two steps
        // carry and its thickness the 0.4 m the FIX asked for, so the width is what
        // is left of the three axes.
        above: 0.2,
        size: Vec3::new(1.0, 4.0, 0.4),
        pitch: 0.0,
    },
];

/// The box and the 0.4 m step, by index into [`COURSE`]. Named because the block
/// below and every leg the re-review's FIX 3 added read them, and a bare index in
/// that many places is a position rather than a piece - the same reason
/// [`wall_face`] reads `COURSE[3]` and not a number of its own.
const BOX: usize = 5;
/// The 0.4 m step's own index, beside [`BOX`]'s and for the same reason.
const STEP_04: usize = 6;

/// That the two steps straddle the pin's step height by the clearance is a fact
/// about constants and not about any one run, so the compiler holds it here and not
/// only in a test - the same reason `Z_TOL < REZ_RAISE` is held above. Moving either
/// step's `above` off half its own thickness, or raising [`STEP_CLEARANCE`] past
/// what the boxes allow, fails the build instead of quietly putting a step back on
/// the limit where Q153d's was and the two servers were free to resolve it either
/// way.
///
/// A rise is the height of a piece's centre above the ground plus half its box,
/// which is the rise an avatar meets on a piece that stands on the ground; the test
/// below reads the same two numbers off the corners the packet rezzes and holds the
/// names and the order as well, because this block indexes [`COURSE`] and not names
/// it.
const _: () = {
    let low = COURSE[0].above + COURSE[0].size.z * 0.5;
    let high = COURSE[2].above + COURSE[2].size.z * 0.5;
    assert!(low < STEP_HEIGHT);
    assert!(high > STEP_HEIGHT);
    assert!(STEP_HEIGHT - low >= STEP_CLEARANCE);
    assert!(high - STEP_HEIGHT >= STEP_CLEARANCE);
};

/// That the 0.4 m step sits **inside** the clearance and not outside it is the other
/// half of the same fact, held here for the same reason. The two steps above are cut
/// so that neither is near the pin's `StepHeight`; the 0.4 m step the re-review's
/// FIX 3 asked for is deliberately near it and just under it, 0.40 m against a
/// `StepHeight` of 0.45, which is the position Q153d's single rise was cut out of and
/// the one that decides climb-or-refuse: an engine that honours the limit climbs it
/// and one that computes with a margin of its own refuses it, and the run records
/// which. Without this block the straddle above could be read as covering all three
/// pieces, and a future edit moving the 0.4 m step's `above` onto the limit would
/// pass both blocks and quietly reinstate Q153d's case as the one that decides
/// climb-or-refuse.
///
/// The interval is written with its lower half and not both halves. `open` inside
/// `[STEP_HEIGHT - STEP_CLEARANCE, STEP_HEIGHT + STEP_CLEARANCE]` needs two
/// comparisons, and the upper one is implied by the first assert here - a value under
/// the limit is under the limit plus any positive clearance - so writing it would be
/// a second copy of a fact the block already holds.
///
/// The box is held under [`STEP_HEIGHT`] as well, on the climb side: a 0.30 m rise is
/// what a leg is walked up and stood on, and a box at or over the limit would turn
/// "onto and off" into a refusal with an extra piece standing in front of it.
const _: () = {
    let open = COURSE[STEP_04].above + COURSE[STEP_04].size.z * 0.5;
    let box_rise = COURSE[BOX].above + COURSE[BOX].size.z * 0.5;
    assert!(open < STEP_HEIGHT);
    assert!(open > STEP_HEIGHT - STEP_CLEARANCE);
    assert!(box_rise < STEP_HEIGHT);
};

/// That the approach's arithmetic holds is a fact about six constants and two
/// boxes and not about any one run, so the compiler holds it here and not only in
/// the test - the same reason `Z_TOL < REZ_RAISE` and the two steps are held
/// above. The landing's band has to sit inside the gap between the high step's far
/// face and the wall's near face, or the request and the box disagree about which
/// side of the wall the walker stands on; the reach gate has to sit past the
/// landing band's far edge, or a walker handed to the landing without walking
/// passes; and the script has to carry the camera field past the wall's near
/// face, or the last updates press nothing.
///
/// The last two are the review's FIX on the wall, and both are about the gate
/// judging a pose against the face and not against a distance down the line. The
/// band has to have a width, or its two limits - the near limit the loop waits for
/// and the face itself it will not pass - are one point and the gate is a single
/// pose rather than a band. And the landing's own tolerance has to sit inside the
/// face's half-width, or a walker the landing verified within [`LAND_TOL`] of the
/// request could be standing off the face's width before it had walked a step, and
/// the gate would fail the run on a landing it had itself accepted.
///
/// The settle gate's three are here for the same reason. A span longer than the
/// silence the gate waits out would let the quiet clause fire on a pair the still
/// clause had already refused; a tolerance of zero or less would refuse every pair
/// there is; and either bound reaching [`WAIT`] would make the gate's own clock the
/// only thing that ever ended it, so the two intervals are held under it and under
/// each other.
const _: () = {
    let high_far = COURSE[2].along + COURSE[2].size.x * 0.5;
    let (wall_near, half_width) = wall_face();
    assert!(high_far < APPROACH_ALONG - LAND_TOL);
    assert!(APPROACH_ALONG + LAND_TOL < wall_near);
    assert!(wall_near - REACH_BAND > APPROACH_ALONG + LAND_TOL);
    assert!(REACH_BAND > RECORDED_HOLD);
    assert!(APPROACH_ALONG + APPROACH_STEPS as f32 * SCRIPT_STRIDE > wall_near);
    assert!(REACH_BAND > 0.0);
    assert!(LAND_TOL < half_width);
    assert!(SETTLE_TOL > 0.0);
    assert!(SETTLE_SPAN_MS < SETTLE_SILENCE_MS);
    assert!(SETTLE_SPAN_MS < WAIT_MS);
    assert!(SETTLE_SILENCE_MS < WAIT_MS);
};

/// Every prim the run rezzes and deletes, in the order it rezzes them: the seven
/// pieces first and [`PLATFORM`] last.
///
/// Last, and not first, because [`clear_course`] deletes in this order and the
/// ground is the one prim whose removal moves the avatar: deleted first, it drops
/// the walker 0.6 m onto the terrain while six more deletes are still running and
/// the region's log fills with avatar blocks the cleanup made and the walk did not.
/// Deleted last, the avatar is standing on it until the very end, and the pieces
/// are gone before it goes.
///
/// One array and not an iterator chained over `PLATFORM` and `COURSE`, because both
/// are `const` items and a borrow of a const's element does not outlive the call
/// that names it; copying eight small boxes out does. The last two are read by name
/// and not by index because the box and the 0.4 m step are the two pieces the
/// controls delete mid-run, and this is the array those deletes are checked against.
fn rez_order() -> [Piece; 8] {
    [
        COURSE[0],
        COURSE[1],
        COURSE[2],
        COURSE[3],
        COURSE[4],
        COURSE[BOX],
        COURSE[STEP_04],
        PLATFORM,
    ]
}

pub async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut walker, mut watcher) =
        super::enter_observed_pair(http, harness, &harness.owner, &harness.chat).await?;
    // Armed before anything moves, so the arrival blocks are in the file too:
    // the first samples are the full update the region sends on arrival and the
    // rest are terse, and the difference between them is part of the evidence.
    watcher.sample_poses();

    let mut rezzed: Vec<(&'static str, SeenObject)> = Vec::new();
    let order = rez_order();
    let placement = match wait_arrival(&mut walker, &mut watcher).await {
        Ok(arrival @ (origin, facing)) => {
            let (placed, rezzed_result) =
                rez_course(&mut walker.session, &mut watcher.session, origin, facing).await;
            rezzed = placed;
            let placement = match rezzed_result {
                Ok(()) if rezzed.len() == order.len() => Ok(()),
                Ok(()) => Err(format!(
                    "only {} of the {} course pieces were seen on both circuits",
                    rezzed.len(),
                    order.len()
                )),
                Err(error) => Err(error),
            };
            (placement, Some(arrival))
        }
        Err(error) => (Err(error), None),
    };
    // Declared here and filled inside the arm below, because the legs run after the
    // wall and the match is what knows the arrival. Empty on both the arms that
    // never reach them, and the report reads as a course with no legs to report
    // rather than as six legs that said nothing.
    let mut legs: Vec<String> = Vec::new();
    let mut leg_problems: Vec<String> = Vec::new();
    let check = match placement {
        (Ok(()), Some((origin, facing))) => {
            match walk_course(&mut walker, &mut watcher, origin, facing).await {
                Ok(()) => {
                    let wall = approach_wall(&mut walker, &mut watcher, origin, facing).await;
                    // The re-review's FIX 3's legs and their controls, and after the
                    // wall and not before it: the wall-less control deletes the wall
                    // the approach had just met, and the box and the 0.4 m step stand
                    // further down the line the approach walked to.
                    let (sentences, failures) =
                        course_legs(&mut walker, &mut watcher, origin, facing, &mut rezzed).await;
                    legs = sentences;
                    leg_problems = failures;
                    wall
                }
                Err(error) => Err(error),
            }
        }
        (Err(error), _) => Err(error),
        // Not reachable: the `Some` is built on the same arm as the `Ok`. Written
        // as an error and not as an `expect` so that a future arm which places the
        // course without an arrival fails the run with a sentence rather than
        // panicking a bot in the middle of a live grid.
        (Ok(()), None) => Err("the course was placed with no arrival to script from".into()),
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
    let wall = match check {
        Ok(record) => record,
        Err(error) => {
            problems.push(error);
            String::new()
        }
    };
    // The legs' failures join the wall's, in the order the legs ran: the wall first,
    // because it ran first.
    problems.extend(leg_problems);
    problems.extend(written.err());
    problems.extend(cleared.err());
    // The legs' sentences ride the report line and ride into the failure as well.
    // They are facts and not problems - a leg whose walker a piece refused decided
    // one and the run passed with it - and a run that failed elsewhere still owes
    // the reader what the legs saw rather than only what went wrong, which is the
    // same reason [`clear_course`]'s count is appended to the failure and not
    // dropped by it.
    let legs = legs.join("; ");
    let legs = if legs.is_empty() {
        String::new()
    } else {
        format!(", {legs}")
    };
    let verdict = verdict(problems, &cleanup, &legs);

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
        "physics-course: pass ({cleanup}, {wall}{legs}, {} pose samples, \
         {dropped} dropped, {leaving_kills} leaving kills)\nlive: run passed",
        samples.len()
    ))
}

/// The run's verdict, built from every part and not from the first failure
/// alone. A run that failed part-way still has to say whether its prims are
/// gone, and the cleanup sentence is the only place that is witnessed, so it
/// is appended to the failure rather than dropped by it.
///
/// `legs` is the FIX 3 legs' record, already carrying its own leading separator and
/// empty when no leg ran. It is appended for the reason the cleanup is: a leg that
/// decided a fact while another leg's failure cost the run would otherwise lose the
/// fact, and the comparator reads the whole string and not its first clause.
fn verdict(problems: Vec<String>, cleanup: &str, legs: &str) -> Result<(), String> {
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!("{} (after {cleanup}{legs})", problems.join("; ")))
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
/// line from the arrival and `above` metres over the ground.
///
/// The ground is [`PLATFORM`]'s top, which is the terrain surface under the
/// arrival and the same plane everywhere down the line, so `above` is measured
/// from one flat height and not from a slope that falls away under each piece.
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

/// Rez every prim of [`rez_order`] and wait for each one on both circuits.
///
/// Returns the pieces confirmed, in rez order, and the first failure. A caller
/// handed four of six still has four ids to delete, which is the point of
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
    let order = rez_order();
    let mut rezzed = Vec::with_capacity(order.len());
    for piece in &order {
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
/// however far the avatar got, but the nearest piece's near face is 2.0 m down
/// that line and the threshold is [`FORWARD`] metre, so a passing run may never
/// meet the geometry. Whether it meets it, and what each engine does when it does,
/// is recorded in the samples and judged by Q834.
///
/// # What Q909 changed here
///
/// Every field of every update is now read off the arrival and off the two
/// constants [`SCRIPT_STEPS`] and [`SCRIPT_STRIDE`], and off nothing the region
/// said. This used to take the position from the walker's own last avatar block,
/// so the two servers were handed different packets and differed by however far
/// each had got: Q153d's C# legs travelled 2.2572 m and Ferroan's 8.3667 to
/// 8.7168 on what was called the same script, and neither figure could be
/// attributed to a server, because the input was not the input.
///
/// The position field is the camera's and not the avatar's on either server, so
/// this is not the whole of finding 7 - it is the part that makes finding 7
/// answerable. What is left of it is item 5's, and it is read off the per-step log
/// Q909 adds to both servers and not off this file.
async fn walk_course(
    walker: &mut ObserverSession,
    watcher: &mut ObserverSession,
    origin: Vec3,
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
    for index in 0..SCRIPT_STEPS {
        let update = script_update(walker.session.agent(), origin, facing, index, SCRIPT_STEPS);
        walker
            .session
            .send(&update, false)
            .await
            .map_err(|error| format!("step {index}: {error}"))?;
        walker.step().await?;
        watcher.step().await?;
    }
    let stop = script_update(
        walker.session.agent(),
        origin,
        facing,
        SCRIPT_STEPS,
        SCRIPT_STEPS,
    );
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

/// The position the `index`th update of the script carries: the arrival's own,
/// advanced [`SCRIPT_STRIDE`] metres down the walk line and no further.
///
/// One function and not an expression at the two call sites, because the two have
/// to agree. The stop update carries the point the script would have reached next
/// and no control flags, and a stop update that named some other point would be a
/// second input for the two sides to interpret differently.
fn scripted(origin: Vec3, forward: Vec3, index: usize) -> Vec3 {
    origin + forward * (index as f32 * SCRIPT_STRIDE)
}

/// One update of the fixed script, built the way [`walk_course`] sends it.
///
/// Both call sites used to build their own and had to agree on the position and on
/// the control flags. One function holds them now, so the invariant the stop update
/// rests on - the point the script would have reached next, and no flags - is held
/// here and not by two callers remembering it.
///
/// The control flags are chosen here and not passed in, and that is what makes the
/// test below a witness and not an echo. With a `control` parameter the test handed
/// this function the value it then asserted, so the assertion proved only that the
/// parameter came back out, and a change to what [`walk_course`] sends at either
/// call site would have left it green. `steps` is not that parameter: it names the
/// script's length - [`SCRIPT_STEPS`] for the walk, [`APPROACH_STEPS`] for the
/// wall's approach - and it cannot carry a control value of its own. The rule
/// stays this function's: every index below `steps` holds forward, the index at
/// `steps` carries none - and the test asserts both outcomes against literals
/// written in the test, over both scripts' indices.
///
/// Every argument is a fact about the arrival, about the script's own target, or
/// about the constants [`SCRIPT_STEPS`], [`APPROACH_STEPS`] and [`SCRIPT_STRIDE`],
/// and none is a fact the region reported: the position is [`scripted`]'s, the
/// facing is the arrival's, and the agent is the session's own identity, which
/// carries no position. A test drives this function over both scripts and reads
/// the packets back, so "the script reads nothing off the server" is a claim about
/// the bytes the two circuits send and not only about the position they carry.
fn script_update(
    agent: Agent,
    origin: Vec3,
    facing: Quat,
    index: usize,
    steps: usize,
) -> AgentUpdate {
    let forward = world::horizontal_forward(facing);
    let control = if index == steps {
        0
    } else {
        world::CONTROL_AT_POS
    };
    world::agent_update(agent, scripted(origin, forward, index), facing, control)
}

fn advanced(position: Vec3, start: Vec3, forward: Vec3) -> bool {
    Vec3::new(position.x - start.x, position.y - start.y, 0.0).dot(forward) >= FORWARD
}

/// The wall's near face in the walk's own frame: how far down the line it stands
/// and how far it reaches either side of it, in metres.
///
/// Both are read off [`COURSE`]'s wall box and not written down a second time, so
/// the gate and the packet that rezzes the prim cannot disagree about where the
/// face is. The face is finite in both directions, and that is the whole of the
/// review's FIX on the wall: the box is 0.3 m thick along the line and 3.0 m wide
/// across it, so its near face stands at one end of the thickness and ends at the
/// other, and it ends a metre and a half either side of the centreline. A pose is
/// on the face only between those edges.
///
/// The index names a box and not a name, so
/// `the_approach_lands_in_the_gap_and_reaches_the_wall` holds the name and the
/// order at it in place.
const fn wall_face() -> (f32, f32) {
    let wall = COURSE[3];
    (wall.along - wall.size.x * 0.5, wall.size.y * 0.5)
}

/// What one pose the watcher saw of the walker says about the wall's near face.
///
/// Three answers and not two, because the gate has to tell "not yet" apart from
/// "not at the wall". A walker still short of the band is one the run is waiting
/// for; a walker at the wall's distance that is past the face or beside it has not
/// been held by the wall, and reading it as the first would leave a missing
/// collision to run out the clock and then report a hold - which is what the gate
/// did before this FIX, on a distance down the line alone.
#[derive(Debug, PartialEq)]
enum Reach {
    /// The watcher has not seen the walker as far down the line as the band's near
    /// limit, or has seen a pose whose distances are not numbers. The gate keeps
    /// sampling.
    Short,
    /// The pose is on the finite near face and within [`REACH_BAND`] of it: the
    /// hold, in metres, between the pose and the face. Zero means the watcher saw
    /// the walker at the face itself, and a hold of zero is the watcher's own view
    /// of a walker touching it.
    Held(f32),
    /// The watcher has seen the walker at or past the band's near limit and not on
    /// the face: how far down the walk line and how far across it, in metres. The
    /// wall did not hold it - the walker went past the face or beside it - and the
    /// run fails with both numbers instead of reporting a hold.
    Miss(f32, f32),
}

/// The gate on one pose: where the watcher saw the walker against the wall's
/// finite near face.
///
/// `origin` is the arrival and `forward` the arrival's own horizontal facing, the
/// pair every piece of the course is placed from, so `down` and `side` are measured
/// in the frame the wall was rezzed in and not in a world axis. `side` is the
/// horizontal perpendicular of `forward`, and its sign is taken: the wall stands
/// across the line, so a metre to either side of it is the same fact.
///
/// Only a pose that has reached the band is judged. A view from before the
/// approach - the walk leaves the walker at 7.5 m against the refusal, three
/// metres short of the face - is [`Reach::Short`] whatever its side distance is,
/// so the gate cannot fail a run on a stale view of a walk that is over, and
/// cannot pass one on a walker that never came near the wall.
///
/// A pose whose distances are not finite numbers is [`Reach::Short`] too. The
/// watcher's view is a decoded avatar block and so external input: a NaN satisfies
/// no comparison, and a gate that read one as [`Reach::Held`] would report a hold
/// nothing measured.
fn reach(position: Vec3, origin: Vec3, forward: Vec3) -> Reach {
    let (wall_near, half_width) = wall_face();
    let delta = Vec3::new(position.x - origin.x, position.y - origin.y, 0.0);
    let down = delta.dot(forward);
    let side = delta.dot(Vec3::Z.cross(forward));
    if !down.is_finite() || !side.is_finite() || down < wall_near - REACH_BAND {
        return Reach::Short;
    }
    // The face's own far limit, and its own edges. Past either the walker was not
    // held by the wall: it went through the face or beside it.
    if down > wall_near || side.abs() > half_width {
        return Reach::Miss(down, side);
    }
    Reach::Held(wall_near - down)
}

/// What the settle gate stopped on, and the numbers it stopped with.
///
/// Two forms and not one, because a region broadcasts an avatar block when the
/// avatar moves and both recordings show what follows from that. A walker still
/// walking produces a block every 200 ms to 800 ms and each is a tenth of a metre
/// from the last, so a still pair never arrives while it moves; a walker held
/// against the wall produces one or two more and then nothing at all, so the stream
/// goes quiet and the pair rule has no second sample to compare against. Refusing
/// either form on its own fails a good run or passes a bad one.
#[derive(Debug, PartialEq)]
enum Settle {
    /// The band's last two samples carry strictly increasing stamps,
    /// [`SETTLE_SPAN_MS`] milliseconds or more apart and no further than
    /// [`SETTLE_TOL`] apart in three dimensions.
    ///
    /// The stronger of the two, and preferred when both hold: it carries a measured
    /// displacement and not only an absence.
    Still {
        /// The earlier sample's stamp, in milliseconds since the sampler was armed.
        from_ms: u64,
        /// The later sample's stamp, on the same clock.
        to_ms: u64,
        /// The three-dimensional distance between the two positions, in metres.
        step: f32,
        /// The hold the later sample measured short of the face, in metres.
        hold: f32,
    },
    /// No sample at all for [`SETTLE_SILENCE_MS`] after one the band held.
    ///
    /// The quiet is an observation of the same kind as a small displacement: the
    /// watcher watched, and the region had nothing to broadcast because the walker
    /// was not moving.
    Quiet {
        /// The stamp of the last sample the band held, in milliseconds since the
        /// sampler was armed.
        at_ms: u64,
        /// How long the stream had been quiet when the gate looked, in milliseconds
        /// on the watcher's own clock.
        quiet_ms: u64,
        /// The hold the last sample measured short of the face, in metres.
        hold: f32,
    },
}

/// The gate's judgment on one band, pure so that the tests drive it and not a run.
///
/// `band` is every pose sample the watcher has judged [`Reach::Held`] against the
/// face, in the order it arrived, each carrying its own stamp, position and hold;
/// `quiet` is how long the stream has been silent since the last of them. Only the
/// band's last two entries are judged: a settle that happened and was then undone
/// by a later block is not a settle, and the gate reports the state it is in now
/// and not the best one it ever saw.
///
/// The stamp comparison is strict and the span is measured on it, which together
/// turn away the C# file's tail. Its rows at 17228 are 0.0006 m apart - inside
/// [`SETTLE_TOL`] by a factor of sixteen - and share one stamp, so the pair is two
/// lines of a single block or one block re-sent and not an interval; and the sample
/// before them is 0.7804 m back over 608 ms, so the walker was walking when the
/// block arrived. Ferroan's tail fails the same pair rule on the displacement
/// alone, 0.9343 m over 407 ms.
fn settle_verdict(band: &[(u64, Vec3, f32)], quiet: Duration) -> Option<Settle> {
    let last = band.last()?;
    // The still pair first: it carries a measured displacement and not only an
    // absence, so it is the answer when both forms hold.
    if let Some(index) = band.len().checked_sub(2) {
        let previous = &band[index];
        if let Some(span) = last.0.checked_sub(previous.0)
            && span >= SETTLE_SPAN_MS
        {
            let step = (last.1 - previous.1).length();
            if step <= SETTLE_TOL {
                return Some(Settle::Still {
                    from_ms: previous.0,
                    to_ms: last.0,
                    step,
                    hold: last.2,
                });
            }
        }
    }
    if quiet >= Duration::from_millis(SETTLE_SILENCE_MS) {
        return Some(Settle::Quiet {
            at_ms: last.0,
            quiet_ms: u64::try_from(quiet.as_millis()).unwrap_or(u64::MAX),
            hold: last.2,
        });
    }
    None
}

/// What the band's last two samples say: the span between their stamps in
/// milliseconds, and the distance between their positions in metres.
///
/// `None` when the band holds fewer than two samples, and each refusal sentence
/// then spells the case out on its own - one sample carries no pair to compare,
/// and an empty band is the approach's own poses having left none at all.
///
/// The span carries the guard [`settle_verdict`] carries and a subtraction does
/// not. A pair whose stamps do not increase carries no interval, the same as the
/// two rows of one re-sent block that share a stamp, and [`SETTLE_SPAN_MS`] being
/// 200 makes `0` the gate's own no-span: a pair the gate reads as carrying no
/// interval is a pair the sentence reports as `0 ms`. Read with a bare `-` it was
/// instead a pair that panicked inside the message reporting the refusal on a
/// debug build and printed the wrapped difference on a release one - a span in
/// milliseconds no run was ever quiet for, in the one sentence a reader checks a
/// never-settled run against.
///
/// One function and not the two reads the messages used to carry, which took the
/// band's last entry by index and subtracted the stamps by hand while the gate
/// beside them read the same pair with a guard: the sentence a refusal reports and
/// the verdict it reports are off one arithmetic now, and the index is gone with
/// the guard that had to justify it.
fn band_pair(band: &[(u64, Vec3, f32)]) -> Option<(u64, f32)> {
    let last = band.last()?;
    let index = band.len().checked_sub(2)?;
    let previous = band.get(index)?;
    Some((
        last.0.saturating_sub(previous.0),
        (last.1 - previous.1).length(),
    ))
}

/// The wall's approach, the re-review's third FIX verbatim: "use the same short
/// approach from beyond the high step on both servers, and record that each
/// walker reaches it."
///
/// One code path and no branch on which region answered, the walk's own
/// discipline. The request carries the region handle the walker's own arrival
/// reported and the arrival's own horizontal facing as its look direction, so
/// the walker lands looking down the walk line it is about to walk; the landing
/// point is [`APPROACH_ALONG`] metres down that line, in the gap between the
/// high step's far face and the wall's near face, which
/// `the_approach_lands_in_the_gap_and_reaches_the_wall` holds in place and the
/// const block above holds at the compiler. The region's `TeleportLocal` is
/// verified against the request - horizontal within [`LAND_TOL`] - before a
/// single update is sent, and a `TeleportFailed` fails the run with the
/// region's own reason.
///
/// Then [`APPROACH_STEPS`] updates of the same scripted mechanics walk the
/// walker into the wall. They are aimed at the request's target and not at what
/// the region answered, which is the walk's discipline: the input carries
/// nothing the region said, so the two servers are handed the same packets and
/// differ by however far each got.
///
/// The gate is the watcher's own view and not the walker's, and it judges that
/// view against the wall's **finite near face** and not against a distance down
/// the walk line: the pose has to be within [`REACH_BAND`] metres of the face,
/// on the side of it the face covers, and not past the face itself. The band is
/// wider than [`RECORDED_HOLD`], the largest hold any recorded leg measured short
/// of a face, and sits past the landing band's far edge, so a walker handed to
/// the landing without walking cannot satisfy it. A pose at the wall's distance
/// that is beside the face or past it is a `Miss` and fails the run with both of
/// its numbers, because a wall that did not hold the walker is a finding and not
/// a hold of `-1.6500 m`. What the run records is the reach itself - how far
/// short of the face the watcher saw the walker - or the run fails with why the
/// walker never got there. [`reach`] holds the judgment and its tests drive it.
///
/// And the reach is a **hold** only once the walker has stopped. The re-review's
/// FIX 4 is that the gate used to break on the first pose inside the band, and both
/// recordings ended on a walker that was still moving - C# 0.7804 m in the 608 ms
/// before its last two rows, Ferroan 0.9343 m over the 407 ms before its - so the
/// number the run reported was a position and not a stop. The gate now keeps
/// sampling and reports off [`settle_verdict`], which asks for two samples at
/// strictly increasing stamps no further than [`SETTLE_TOL`] apart over at least
/// [`SETTLE_SPAN_MS`], or for a stream silent [`SETTLE_SILENCE_MS`] after the last
/// one the band held. A walker that reaches the band and never stops fails the run
/// with how far it moved, and that sentence is the moving control.
async fn approach_wall(
    walker: &mut ObserverSession,
    watcher: &mut ObserverSession,
    origin: Vec3,
    facing: Quat,
) -> Result<String, String> {
    let forward = world::horizontal_forward(facing);
    let handle = walker
        .seen
        .arrival_handle
        .ok_or("the walker's arrival carried no region handle to teleport within")?;
    // The band's cursor, taken before the request goes out. The stream below is still
    // read from its head, because a `Miss` anywhere in it is a finding wherever it
    // happened, but the band is the approach's own poses and not the walk's. [`reach`]
    // calls a pre-approach view [`Reach::Short`] while the refusal holds the walker at
    // 7.5 m, three metres short of the face, and that covers the walk's last position
    // and no more: a server that climbs the rise the pin refuses walks on to the wall
    // and is held there - the module doc's own account of the course - and then its
    // `Held` is a real sample sitting in front of the approach's own. [`place_and_walk`]
    // scopes its band the same way, for the same reason and with the same read.
    let cursor = watcher
        .seen
        .peek_pose_samples()
        .map_or(0, |kept| kept.len());
    let target = origin + forward * APPROACH_ALONG;
    let request = world::teleport_to_looking_at(walker.session.agent(), handle, target, forward);
    walker
        .session
        .send(&request, true)
        .await
        .map_err(|error| format!("the wall approach's request: {error}"))?;
    // The landing, and the region's own refusal if there is one.
    let deadline = Instant::now() + WAIT;
    let landed = loop {
        walker.step().await?;
        if let Some(reason) = walker.seen.teleport_failed.as_deref() {
            return Err(format!("the region refused the approach: {reason}"));
        }
        if let Some(position) = walker.seen.landed {
            break position;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "saw no TeleportLocal and no TeleportFailed (region handle {handle})"
            ));
        }
    };
    let horizontal = (landed.x - target.x).hypot(landed.y - target.y);
    if horizontal > LAND_TOL {
        return Err(format!(
            "the approach landed {horizontal:.4} m from its request, target \
             {:.4},{:.4},{:.4}",
            target.x, target.y, target.z
        ));
    }
    // The walk itself: [`APPROACH_STEPS`] scripted updates at the target and one
    // with no control flags, the same mechanics [`walk_course`] sends.
    for index in 0..APPROACH_STEPS {
        let update = script_update(
            walker.session.agent(),
            target,
            facing,
            index,
            APPROACH_STEPS,
        );
        walker
            .session
            .send(&update, false)
            .await
            .map_err(|error| format!("approach step {index}: {error}"))?;
        walker.step().await?;
        watcher.step().await?;
    }
    let stop = script_update(
        walker.session.agent(),
        target,
        facing,
        APPROACH_STEPS,
        APPROACH_STEPS,
    );
    walker
        .session
        .send(&stop, false)
        .await
        .map_err(|error| error.to_string())?;
    // The gate: the watcher's own view of the walker, judged against the wall's
    // finite near face by [`reach`] and by nothing here. Pre-approach views are
    // `Short` - nothing had moved the walker past 7.5 m when the walk handed over -
    // so the fail-fast cannot fail a run on a stale view of a walk that is over, and
    // the cursor above keeps the one `Held` a climbing server can leave out of the band.
    //
    // Since the re-review's FIX 4 the gate reports a hold off a **settle** and not
    // off the first pose inside the band. Both recordings ended on a walker that was
    // still moving: the C# leg's last two rows share stamp 17228 after advancing
    // 0.7804 m in the 608 ms before them, and Ferroan's last two are 0.9343 m apart
    // over 407 ms, so the pose the old gate broke on was a position and not a stop.
    // [`settle_verdict`] holds that judgment and its tests drive the tails these two
    // files carry; what is here is the loop that feeds it - the whole sample stream
    // in arrival order, the live view for the fail-fast, and the clock.
    let (wall_near, half_width) = wall_face();
    let judge = |position: Vec3| reach(position, origin, forward);
    let miss = |down: f32, side: f32| {
        format!(
            "the walker was not held by the wall: the watcher saw it {down:.4} m down \
             the walk line and {side:.4} m across it, and the face's own limits are \
             {wall_near:.4} m down the line and {half_width:.4} m across it"
        )
    };
    let deadline = Instant::now() + WAIT;
    let mut band: Vec<(u64, Vec3, f32)> = Vec::new();
    let mut judged = 0usize;
    let mut last_change = Instant::now();
    let settle = loop {
        // Every sample the circuit has kept, in the order it arrived, from the start
        // of the stream and not from this loop's entry: the approach's own walk left
        // blocks in the file already, and a `Miss` anywhere in them is a finding
        // wherever it happened. The `Held` arm alone is scoped by the cursor, so the
        // band is the approach's own poses while the fail-fast still reads the whole
        // stream, and `judged` stays the drain cursor over all of it.
        if let Some(samples) = watcher.seen.peek_pose_samples() {
            let head = judged.min(samples.len());
            for (index, sample) in samples[head..].iter().enumerate() {
                match judge(sample.position) {
                    Reach::Held(hold) => {
                        if head + index >= cursor {
                            band.push((sample.at_ms, sample.position, hold));
                            last_change = Instant::now();
                        }
                    }
                    Reach::Miss(down, side) => return Err(miss(down, side)),
                    Reach::Short => {}
                }
            }
            judged = samples.len();
        }
        // The live view, for the fail-fast alone: a pose the samples skipped, because
        // its block carried no plane or named no local id this circuit knows, is
        // still a pose the watcher saw and still a walker the wall did not hold.
        if let Some(position) = watcher.seen.peer_terse.or(watcher.seen.position)
            && let Reach::Miss(down, side) = judge(position)
        {
            return Err(miss(down, side));
        }
        if let Some(settle) = settle_verdict(&band, last_change.elapsed()) {
            break settle;
        }
        if Instant::now() >= deadline {
            let quiet_ms = u64::try_from(last_change.elapsed().as_millis()).unwrap_or(u64::MAX);
            return Err(match band_pair(&band) {
                // The moving control's own sentence. The walker got to the band and
                // never stopped, which is a different finding from never arriving and
                // has to carry how far it moved in order to stay unfounded. The pair is
                // read by [`band_pair`] and not by an index, so the span it carries is
                // the gate's span and no pair of stamps can make it wrap.
                Some((span_ms, step)) => format!(
                    "the watcher saw the walker at the wall and never saw it stop: {} \
                     samples inside the band, the last two {} ms and {:.4} m apart, \
                     and the pose stream quiet {} ms when the {} ms deadline ran out",
                    band.len(),
                    span_ms,
                    step,
                    quiet_ms,
                    WAIT.as_millis()
                ),
                // The band the approach's own poses left, which the cursor above can
                // leave empty: every `Held` in the stream was the walk's and not the
                // approach's, so there is no hold to report and no pair to carry a
                // displacement out of.
                None if band.is_empty() => format!(
                    "the approach's own samples carried no pose the wall held: the band \
                     is empty, and the pose stream was quiet {} ms when the {} ms \
                     deadline ran out",
                    quiet_ms,
                    WAIT.as_millis()
                ),
                None => format!(
                    "the watcher saw the walker at the wall and never saw it stop: {} \
                     sample inside the band, and the pose stream quiet {} ms when the \
                     {} ms deadline ran out",
                    band.len(),
                    quiet_ms,
                    WAIT.as_millis()
                ),
            });
        }
        watcher.step().await?;
    };
    Ok(match settle {
        Settle::Still {
            from_ms,
            to_ms,
            step,
            hold,
        } => format!(
            "the walker reached the wall, held {hold:.4} m short of the face at \
             {wall_near:.2} m, and stayed there: the watcher's last two samples were \
             {step:.4} m apart over {} ms",
            to_ms - from_ms
        ),
        Settle::Quiet {
            at_ms,
            quiet_ms,
            hold,
        } => format!(
            "the walker reached the wall, held {hold:.4} m short of the face at \
             {wall_near:.2} m, and stopped producing poses: the stream was quiet \
             {quiet_ms} ms after the sample at {at_ms} ms"
        ),
    })
}

/// Delete every piece the caller confirmed on both circuits and wait for its
/// kill on both circuits.
///
/// Returns how many deletes both circuits confirmed, and every failure found.
/// Every piece is attempted even after one fails, and every failure is reported,
/// because a run that leaves three of six standing is worse than one that
/// reports three problems. Drains `rezzed` as it goes, so the caller's own
/// count of what it created is taken before this runs.
///
/// The drain order is [`rez_order`]'s and not this function's: the pieces first and
/// [`PLATFORM`] last, so the ground is the last prim to go and the avatar is standing
/// on something until then. Deleted first, it would drop the walker 0.6 m onto the
/// terrain with five more deletes still running, and the region would log avatar
/// blocks the cleanup made and the walk did not.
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

/// How far down the walk line a pose stands, in metres, measured in the frame the
/// course was rezzed in: the arrival's own origin and its own horizontal facing, the
/// pair [`place_at`] places every piece from.
///
/// [`reach`] carries the same projection inline and keeps it there, because it needs
/// the delta for the `side` across the line as well and the two readings are of one
/// vector. This is the `down` alone, which is what the FIX 3 legs' judges report and
/// what [`judge_control`] judges.
fn down_of(position: Vec3, origin: Vec3, forward: Vec3) -> f32 {
    Vec3::new(position.x - origin.x, position.y - origin.y, 0.0).dot(forward)
}

/// The stop, in words, however [`settle_verdict`] called it.
///
/// One function and not three matches, because every leg of the course ends the same
/// way and the six sentences this feeds would otherwise carry six spellings of one
/// fact. The `hold` is the height above [`PLATFORM`]'s top in the FIX 3 bands and the
/// metres short of the wall's face in [`approach_wall`]'s, and each reader names it
/// for what it is.
fn settle_text(settle: &Settle) -> String {
    match settle {
        Settle::Still {
            from_ms,
            to_ms,
            step,
            hold,
        } => format!(
            "still over {} ms with the last two samples {step:.4} m apart, at \
             {hold:.4} m",
            to_ms - from_ms
        ),
        Settle::Quiet {
            at_ms,
            quiet_ms,
            hold,
        } => format!("quiet {quiet_ms} ms after the sample at {at_ms} ms, at {hold:.4} m"),
    }
}

/// Take one piece of the course away before a control walks, and wait for its kill on
/// both circuits.
///
/// The controls need it: a wall-less approach, a box walked with no box and a 0.4 m
/// step walked with no step are the same walks with one prim removed, and the piece
/// has to go before the walker is put down and not after the cleanup, or the control
/// would be walking into it.
///
/// Out of `rezzed` and not left in it, because [`clear_course`] drains that list and
/// would send a second delete for the same local id. The count the cleanup reports is
/// then of what is left standing and this leg's own sentence carries the delete. A
/// delete that fails here leaves the prim standing and unlisted, which is why the
/// failure is reported by the leg and not swallowed: the cleanup would not come back
/// for it, and a control that walked into a prim still standing reports a rise that
/// is not the piece's refusal.
async fn delete_piece(
    walker: &mut Session,
    watcher: &mut Session,
    rezzed: &mut Vec<(&'static str, SeenObject)>,
    name: &str,
) -> Result<(), String> {
    let index = rezzed
        .iter()
        .position(|(piece, _)| *piece == name)
        .ok_or_else(|| format!("no {name} among the confirmed pieces to delete"))?;
    let (_, prim) = rezzed.remove(index);
    let agent = walker.agent();
    let delete = world::delete_object(agent, prim.local_id);
    walker
        .send(&delete, true)
        .await
        .map_err(|error| format!("the delete of {name}: {error}"))?;
    super::wait_kill(walker, watcher, prim.local_id)
        .await
        .map_err(|error| format!("{name}: {error}"))
}

/// Put the walker down at a target, walk it `steps` updates and leave it to stop while
/// the watcher's samples are collected.
///
/// The mechanics [`approach_wall`] carries inlined, and for the reason it carries them
/// inlined. That function's two loops are each witnessed on the tokens of its own body
/// by `the_wall_gate_the_approach_runs_is_the_one_the_tests_drive` - `break` counted
/// at two, one for the landing and one for the gate, `settle_verdict` at one,
/// `band.push` at one - so lifting the landing out of it to share here would redden a
/// witness of a leg this one does not run. Two copies of the mechanics and one of the
/// judgment, and the judgment is what comes back.
///
/// `deleted` is the name of a piece [`delete_piece`] takes away first, and `None` for a
/// leg that walks with the course as it stands. It is here and not in
/// [`course_legs`] because the band's cursor is taken after the walk and a control
/// whose piece went after the teleport would be walking into it.
///
/// The band is the leg's own and not the stream's. [`PoseSamples`] keeps everything
/// since the sampler was armed and [`approach_wall`] judges all of it, because a `Miss`
/// anywhere in the stream is a finding wherever it happened; a leg's claim is about its
/// own walk and not about the legs before it. So the cursor is the length of the list
/// on entry and every sample after that one is this leg's, and the file
/// [`write_samples`] writes at the end of the run still carries the whole stream.
///
/// The third field of every entry is the walker's height above [`PLATFORM`]'s top,
/// which is the quantity the FIX 3 legs judge and the one [`settle_verdict`] carries
/// into its verdict. It is not a filter and no sample is refused: a band that stayed
/// empty is reported by the deadline with the clock that ran out, and not by a sentence
/// about a band that never filled.
///
/// The live view is read for nothing here, and [`approach_wall`] reads it: its
/// fail-fast exists to catch a pose the samples skipped *and inside the band*, and this
/// band takes every sample the circuit kept, so a pose the circuit skipped is one the
/// file's dropped counter carries. `watcher.step()` at the foot of the loop is still
/// what advances the circuit.
///
/// # Failures
///
/// Five, and none of them a verdict: a delete that failed, no region handle to teleport
/// within, a `TeleportFailed`, a landing further from its request than [`LAND_TOL`], or
/// a deadline with no settle. A walker a piece refused is not a failure of this
/// function - it is the fact the leg's judge reports.
#[allow(clippy::too_many_arguments)]
async fn place_and_walk(
    walker: &mut ObserverSession,
    watcher: &mut ObserverSession,
    origin: Vec3,
    facing: Quat,
    rezzed: &mut Vec<(&'static str, SeenObject)>,
    deleted: Option<&'static str>,
    target: Vec3,
    steps: usize,
) -> Result<(Vec<(u64, Vec3, f32)>, Settle), String> {
    if let Some(name) = deleted {
        delete_piece(&mut walker.session, &mut watcher.session, rezzed, name).await?;
    }
    let forward = world::horizontal_forward(facing);
    let ground = origin.z - ARRIVAL_ABOVE_GROUND;
    let handle = walker
        .seen
        .arrival_handle
        .ok_or("the walker's arrival carried no region handle to teleport within")?;
    let request = world::teleport_to_looking_at(walker.session.agent(), handle, target, forward);
    walker
        .session
        .send(&request, true)
        .await
        .map_err(|error| format!("the leg's request: {error}"))?;
    // The landing, and the region's own refusal if there is one.
    let deadline = Instant::now() + WAIT;
    let landed = loop {
        walker.step().await?;
        if let Some(reason) = walker.seen.teleport_failed.as_deref() {
            return Err(format!("the region refused the leg: {reason}"));
        }
        if let Some(position) = walker.seen.landed {
            break position;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "saw no TeleportLocal and no TeleportFailed (region handle {handle})"
            ));
        }
    };
    let horizontal = (landed.x - target.x).hypot(landed.y - target.y);
    if horizontal > LAND_TOL {
        return Err(format!(
            "the leg landed {horizontal:.4} m from its request, target \
             {:.4},{:.4},{:.4}",
            target.x, target.y, target.z
        ));
    }
    // The cursor, taken after the landing is verified and before the first update.
    // Two things hang on that line and both are the leg's claim. The delete's own
    // blocks are behind it, so they are not in this leg's band. And the walk is in
    // front of it, so the climb a [`judge_stood`] leg makes and the fall a
    // [`judge_ground`] leg makes are both inside the band: a cursor taken after the
    // walk would leave the first nothing short of its near face to read a rise against
    // - every sample would be past the piece - and leave the second nothing above the
    // platform to read a drop from, since the walker has already landed.
    let cursor = watcher
        .seen
        .peek_pose_samples()
        .map_or(0, |kept| kept.len());
    // The walk itself: `steps` scripted updates at the target and one with no control
    // flags, the mechanics [`walk_course`] and [`approach_wall`] send and aimed at the
    // request's target rather than at what the region answered.
    for index in 0..steps {
        let update = script_update(walker.session.agent(), target, facing, index, steps);
        walker
            .session
            .send(&update, false)
            .await
            .map_err(|error| format!("leg step {index}: {error}"))?;
        walker.step().await?;
        watcher.step().await?;
    }
    let stop = script_update(walker.session.agent(), target, facing, steps, steps);
    walker
        .session
        .send(&stop, false)
        .await
        .map_err(|error| error.to_string())?;
    // The samples, the settle and the clock. The cursor was taken above, before the
    // walk, so the band is the walk and the settling that follows it and nothing the
    // delete or the teleport put on the stream.
    let deadline = Instant::now() + WAIT;
    let mut band: Vec<(u64, Vec3, f32)> = Vec::new();
    let mut judged = cursor;
    let mut last_change = Instant::now();
    let settle = loop {
        if let Some(samples) = watcher.seen.peek_pose_samples() {
            for sample in &samples[judged.min(samples.len())..] {
                band.push((sample.at_ms, sample.position, sample.position.z - ground));
                last_change = Instant::now();
            }
            judged = samples.len();
        }
        if let Some(settle) = settle_verdict(&band, last_change.elapsed()) {
            break settle;
        }
        if Instant::now() >= deadline {
            let quiet_ms = u64::try_from(last_change.elapsed().as_millis()).unwrap_or(u64::MAX);
            return Err(match band_pair(&band) {
                // The moving control's own sentence, and the same one [`approach_wall`]
                // makes: a leg whose walker got somewhere and never stopped is a
                // different finding from one that never arrived, and has to carry how
                // far it moved to stay unfounded. Both read the pair through
                // [`band_pair`], so neither reports a span the gate would not have
                // accepted.
                Some((span_ms, step)) => format!(
                    "the leg's walker never came to rest: {} samples in the band, the \
                     last two {} ms and {:.4} m apart, and the pose stream quiet {} ms \
                     when the {} ms deadline ran out",
                    band.len(),
                    span_ms,
                    step,
                    quiet_ms,
                    WAIT.as_millis()
                ),
                None => format!(
                    "the leg's walker never came to rest: {} sample in the band, and \
                     the pose stream quiet {} ms when the {} ms deadline ran out",
                    band.len(),
                    quiet_ms,
                    WAIT.as_millis()
                ),
            });
        }
        watcher.step().await?;
    };
    Ok((band, settle))
}

/// Whether the watcher saw the walker stand on a piece's top, and come off it again.
///
/// Two judgments over one band and no absolute height. The first is the **rise**: the
/// highest the watcher saw the walker above [`PLATFORM`]'s top, less the height it saw
/// it at the farthest point back down the walk line, has to be the piece's own top
/// within [`STOOD_RISE_TOL`]. The second is the **way off**: a sample after the highest
/// one and past the piece's far face has to be back within the same tolerance of the
/// height the walker walked in on.
///
/// Differences and not heights, because an avatar settles about a tenth of a metre
/// below the height its own arrival reported and the same tenth is in both readings, so
/// it cancels and what is left is the piece's own top. And the position of the highest
/// sample is reported and not judged: the rise is the claim, the `down` it was measured
/// at is the evidence a reader checks it against, and a filter on the position would
/// only decide where to look for a number the sentence carries anyway.
///
/// The baseline is the farthest back and not the highest sample short of the piece's
/// near face, which is the reading this function shipped with on the first live pair
/// and the one both servers falsified. An avatar's capsule meets the face before its
/// centre does, so the samples just short of it are already carrying the climb: the C#
/// leg's box band opened at 1.4077 m above the platform's top and rose to 1.4274 m, and
/// the Ferroan leg's opened at 1.3006 m and rose to 1.3530 m. The highest of the samples
/// short of the face in each was therefore a baseline the rise was then measured out of,
/// and the two legs reported a rise of 0.0197 m and 0.0524 m against a 0.30 m box and
/// called the stand a sight of it - while the highest sample in each, 1.3530 m over a
/// platform the same walker stands 1.0500 m above, is the box's own top to within a
/// third of a centimetre. The farthest back is the sample the walker walked in on: the
/// target's own, half a metre short of the face as
/// `every_leg_starts_short_of_its_piece_and_ends_past_it` holds, and on the platform in
/// every leg of the six. The second judgment is repaired by the same line, because it
/// reads its tolerance against the same number and the box leg's walk off the far face
/// comes back down to the platform and not to the lean.
///
/// A control leg whose piece was deleted reaches the same function with the same target
/// and the same steps and reports a rise of nothing, and that is the control: a
/// predicate that answered "stood" for any walk would answer it here too. A NaN or an
/// infinite reading is refused sample by sample and not for the leg, the same reason
/// [`reach`] refuses one: the watcher's view is a decoded avatar block and so external
/// input, and a NaN satisfies no comparison.
fn judge_stood(
    band: &[(u64, Vec3, f32)],
    origin: Vec3,
    forward: Vec3,
    piece: &Piece,
    settle: &Settle,
) -> String {
    let far = piece.along + piece.size.x * 0.5;
    let top = piece.above + piece.size.z * 0.5;
    let mut walked_in: Option<(f32, f32)> = None;
    let mut peak: Option<(u64, f32, f32)> = None;
    for (stamp, position, height) in band {
        let here = down_of(*position, origin, forward);
        if !here.is_finite() || !height.is_finite() {
            continue;
        }
        // The farthest back down the walk line and not the highest sample short of the
        // piece's near face: the capsule meets the face before the centre does, so the
        // samples just short of it are already carrying the climb and the highest of
        // them is a baseline the rise is then measured out of.
        let back = match walked_in {
            Some((_, best)) => here < best,
            None => true,
        };
        if back {
            walked_in = Some((*height, here));
        }
        let better = match peak {
            Some((_, best, _)) => *height > best,
            None => true,
        };
        if better {
            peak = Some((*stamp, *height, here));
        }
    }
    // Both halves come out of one loop and one guard, and neither is `None` without the
    // other: a sample that carries a finite `down` and a finite height fills both.
    let (Some((at, high, where_at)), Some((walked_in, _))) = (peak, walked_in) else {
        return format!(
            "the band carried {} sample{} and none of them a finite height or a finite \
             distance down the walk line, so the leg reports nothing",
            band.len(),
            if band.len() == 1 { "" } else { "s" }
        );
    };
    let rise = high - walked_in;
    let stood = rise >= top - STOOD_RISE_TOL;
    let off = band.iter().any(|(stamp, position, height)| {
        *stamp > at
            && height.is_finite()
            && down_of(*position, origin, forward) > far
            && (*height - walked_in).abs() <= STOOD_RISE_TOL
    });
    format!(
        "the watcher walked in on {walked_in:.4} m above the platform's top and saw the \
         highest at {high:.4} m ({at} ms, {where_at:.4} m down the walk line): a rise of \
         {rise:.4} m against the {} own {top:.2} m and a tolerance of \
         {STOOD_RISE_TOL:.2} m, so it {} on the {}'s top; {} past its far face at \
         {far:.2} m came back within the tolerance, and the settle was {}",
        piece.name,
        if stood {
            "stood"
        } else {
            "was seen but not stood"
        },
        piece.name,
        if off { "a sample" } else { "nothing" },
        settle_text(settle)
    )
}

/// The fall: how far the watcher saw the walker drop, whether that drop is the landing's
/// own height, and whether any of it went below the ground.
///
/// "Never below the ground" is a bound on a **minimum** and not on a difference, so
/// unlike [`judge_stood`] it reads an absolute height and its tolerance is [`Z_TOL`],
/// the packet's own rounding on Z and not a settling. The walker stands about
/// [`ARRIVAL_ABOVE_GROUND`] above the platform's top, so a bound of minus [`Z_TOL`] is
/// a metre of slack on a quantity that has to fall the landing's 1.4 m and come back:
/// loose enough that no server's settling trips it and tight enough that a walker which
/// went through the platform's 0.6 m and onto the terrain under it does.
///
/// That bound alone is satisfied by a leg that never fell. Put the walker on the
/// platform instead of the landing and every sample in the band reads the same height,
/// the lowest is not below the ground, and the sentence reports a fall of nothing and
/// calls it a pass. So the drop is a second reading and not only the first: the landing
/// stands 1.4 m over the platform's top, the drop has to be that within
/// [`FALL_DROP_TOL`], and the sentence says which of the two it is. The landing is read
/// off `COURSE` and not written down a second time, for the reason [`judge_control`]
/// reads the landing's near face off it and [`wall_face`] reads the wall's own off it.
///
/// The terrain under the platform is why the fall is off the landing's far face and not
/// off the platform's edge: the platform's top is the terrain surface under the arrival
/// and its bottom is 0.6 m under that, so a fall off the far edge lands on a bowl whose
/// surface nobody measured, and "below the ground" would then be a claim about two
/// surfaces at once rather than about one.
fn judge_ground(band: &[(u64, Vec3, f32)], origin: Vec3, forward: Vec3, settle: &Settle) -> String {
    let mut high: Option<(u64, f32, f32)> = None;
    let mut low: Option<(u64, f32, f32)> = None;
    for (stamp, position, height) in band {
        let here = down_of(*position, origin, forward);
        if !here.is_finite() || !height.is_finite() {
            continue;
        }
        // Two loops over one band and not a loop over a pair of them: the extremes
        // are of different comparisons, and a closure cannot be compared with the
        // closure beside it, so the pair would have to be boxed to sit in an array.
        let take_high = match high {
            Some((_, best, _)) => *height > best,
            None => true,
        };
        if take_high {
            high = Some((*stamp, *height, here));
        }
        let take_low = match low {
            Some((_, best, _)) => *height < best,
            None => true,
        };
        if take_low {
            low = Some((*stamp, *height, here));
        }
    }
    let Some((from_ms, from, _)) = high else {
        return format!(
            "the band carried {} sample{} and none of them a finite height, so the fall \
             reports nothing",
            band.len(),
            if band.len() == 1 { "" } else { "s" }
        );
    };
    let Some((to_ms, to, to_down)) = low else {
        return format!(
            "the fall reported a highest sample at {from_ms} ms and {from:.4} m above the \
             platform's top and no lowest one, so the bound below the ground is unfounded"
        );
    };
    let drop = from - to;
    let landing = COURSE[4].above + COURSE[4].size.z * 0.5;
    let fell = (drop - landing).abs() <= FALL_DROP_TOL;
    format!(
        "the watcher saw the walker fall from {from:.4} m above the platform's top \
         ({from_ms} ms) down to {to:.4} m ({to_ms} ms, {to_down:.4} m down the walk \
         line): a drop of {drop:.4} m against the landing's own {landing:.2} m and a \
         tolerance of {FALL_DROP_TOL:.2} m, so the drop is {} the landing's height; the \
         lowest was {} the platform's top by more than the {Z_TOL:.2} m the packet rounds \
         Z by, so the walker {} below the ground; the settle was {}",
        if fell { "within" } else { "outside" },
        if to < -Z_TOL { "below" } else { "not" },
        if to < -Z_TOL { "went" } else { "never went" },
        settle_text(settle)
    )
}

/// The wall-less control: how far down the walk line the watcher saw the walker, and
/// whether that is past the face the wall had presented.
///
/// The control for "stopped before the wall", and the only one the course had before
/// this FIX: the same target [`approach_wall`] uses and the same ground, with the wall
/// deleted before the walker is put down. Nothing then holds it until the landing's near
/// face at 11.5 m, whose 1.4 m rise the pin refuses, and the distance this reports is
/// the one [`reach`] would have called [`Reach::Miss`] on the approach's band. A control
/// that came back short of the wall's own face would mean the hold the approach reported
/// was not the wall's, and the run would say so.
///
/// It walks [`LEG_STEPS`] and not the approach's [`APPROACH_STEPS`], the length every
/// leg of the FIX 3 set walks, and both faces are **reported** past or short rather than
/// asserted: short of the wall's face and past the landing's are two different findings,
/// the second a control that climbed a 1.4 m rise the approach's walker never reached.
///
/// The landing's near face is read off [`COURSE`]'s landing box and not written down a
/// second time, for the reason [`wall_face`] reads the wall's off its own.
fn judge_control(
    band: &[(u64, Vec3, f32)],
    origin: Vec3,
    forward: Vec3,
    settle: &Settle,
) -> String {
    let (wall_near, _) = wall_face();
    let landing_near = COURSE[4].along - COURSE[4].size.x * 0.5;
    let mut farthest: Option<(u64, f32)> = None;
    for (stamp, position, _) in band {
        let here = down_of(*position, origin, forward);
        if !here.is_finite() {
            continue;
        }
        let better = match farthest {
            Some((_, best)) => here > best,
            None => true,
        };
        if better {
            farthest = Some((*stamp, here));
        }
    }
    let Some((at, far)) = farthest else {
        return format!(
            "the band carried {} sample{} and none of them a finite distance down the \
             walk line, so the control reports nothing",
            band.len(),
            if band.len() == 1 { "" } else { "s" }
        );
    };
    format!(
        "the watcher saw the walker {} m down the walk line ({at} ms), {} the face the \
         wall had presented at {wall_near:.2} m - so the control {} - and it came to rest \
         {} the landing's near face at {landing_near:.2} m; the settle was {}",
        far,
        if far > wall_near { "past" } else { "short of" },
        if far > wall_near {
            "passed a face the approach's walker never did"
        } else {
            "came back short, and the approach's hold was not the wall's"
        },
        if far > landing_near {
            "past"
        } else {
            "short of"
        },
        settle_text(settle)
    )
}

/// The re-review's FIX 3's legs and their controls, in the order they run.
///
/// Six legs over eight prims: the box, the box walked with no box, the 0.4 m step, the
/// step walked with no step, the fall off the landing, and the wall-less approach the
/// dispatch brief's "the same walk without the wall" asked for. Each is
/// [`place_and_walk`] to a target of its own and a judge of its own, and the three
/// controls differ from their case by nothing but the [`delete_piece`] before them.
///
/// Returns the sentences and the failures separately and not as one [`Result`], because
/// the brief asks for facts and not for equal numbers: a leg whose walker a piece
/// refused decided a fact and the run passed with it in the report, and a leg whose
/// walker never came to rest made a failure and the run still wrote its file and still
/// cleaned up whatever it said. `run` pushes the failures into its own problems and
/// joins the sentences into the report.
///
/// The wall-less control runs first of the six. The wall is the piece the approach had
/// just met, and taking it away after the box and the step legs would leave those two
/// walking past a hole in a course the earlier legs had already measured.
async fn course_legs(
    walker: &mut ObserverSession,
    watcher: &mut ObserverSession,
    origin: Vec3,
    facing: Quat,
    rezzed: &mut Vec<(&'static str, SeenObject)>,
) -> (Vec<String>, Vec<String>) {
    let forward = world::horizontal_forward(facing);
    let box_piece = COURSE[BOX];
    let step_piece = COURSE[STEP_04];
    let landing_top = COURSE[4].above + COURSE[4].size.z * 0.5;
    let mut on_landing = origin + forward * FALL_ALONG;
    // The height the region reports a standing avatar at, over the landing's top and
    // not over the terrain: a target at the arrival's own Z would be 1.4 m *below* the
    // landing's top, and the region would have to resolve it out of the prim.
    on_landing.z += landing_top;
    let mut sentences: Vec<String> = Vec::new();
    let mut problems: Vec<String> = Vec::new();

    for (label, deleted, target, judge) in [
        (
            "the wall-less control",
            Some(COURSE[3].name),
            origin + forward * APPROACH_ALONG,
            Judge::Control,
        ),
        ("the box", None, origin + forward * BOX_ALONG, Judge::Box),
        (
            "the box control",
            Some(COURSE[BOX].name),
            origin + forward * BOX_ALONG,
            Judge::Box,
        ),
        (
            "the 0.4 m step",
            None,
            origin + forward * STEP_ALONG,
            Judge::Step,
        ),
        (
            "the 0.4 m step control",
            Some(COURSE[STEP_04].name),
            origin + forward * STEP_ALONG,
            Judge::Step,
        ),
        ("the fall", None, on_landing, Judge::Fall),
    ] {
        let (band, settle) = match place_and_walk(
            walker, watcher, origin, facing, rezzed, deleted, target, LEG_STEPS,
        )
        .await
        {
            Ok(leg) => leg,
            Err(error) => {
                problems.push(format!("{label}: {error}"));
                continue;
            }
        };
        let sentence = match judge {
            Judge::Control => judge_control(&band, origin, forward, &settle),
            Judge::Box => judge_stood(&band, origin, forward, &box_piece, &settle),
            Judge::Step => judge_stood(&band, origin, forward, &step_piece, &settle),
            Judge::Fall => judge_ground(&band, origin, forward, &settle),
        };
        sentences.push(format!("{label}: {sentence}"));
    }
    (sentences, problems)
}

/// Which judge reads a leg's band. An enum and not a function pointer, because the
/// three judges take different arguments and a pointer would have to be one signature
/// of the three; the six legs are one loop and not six bodies, and this is what keeps
/// them one loop.
enum Judge {
    /// [`judge_control`]: the wall-less approach.
    Control,
    /// [`judge_stood`] over [`COURSE`]'s box.
    Box,
    /// [`judge_stood`] over [`COURSE`]'s 0.4 m step.
    Step,
    /// [`judge_ground`]: the fall off the landing.
    Fall,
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
        // Every wait, the platform's included, lands somewhere distinct, so no two
        // of them match each other.
        let order = rez_order();
        assert_eq!(
            order.len(),
            COURSE.len() + 1,
            "every piece of the course and the ground under them"
        );
        let places: Vec<[f32; 3]> = order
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
        // The seven names and not only the count. The first review's fourth FIX took
        // the wall - 10.5 m, index three - out of this array on a premise the
        // re-review's third FIX refuted, and a count alone would not notice the piece
        // coming back under another name. `approach_wall` and the const block above
        // read it by that index, so the name is part of the contract with both. The
        // re-review's FIX 3 appended the box and the 0.4 m step at indices five and
        // six and moved neither of the first five, which is what `BOX` and `STEP_04`
        // and this array's order together say.
        assert_eq!(
            COURSE.len(),
            7,
            "two steps, a ramp, a wall, a landing, a box and a 0.4 m step"
        );
        let names: Vec<&str> = COURSE.iter().map(|piece| piece.name).collect();
        assert_eq!(
            names,
            [
                "step",
                "ramp",
                "step-high",
                "wall",
                "landing",
                "box",
                "step-04"
            ]
        );
        // The two the legs read by index, named at the index they are read at. The
        // array above fixes the order and this fixes which entry each of `BOX` and
        // `STEP_04` is: a const moved to the wrong entry would still leave every rise
        // in the course right and every leg walking at a piece no one deleted.
        assert_eq!(COURSE[BOX].name, "box");
        assert_eq!(COURSE[STEP_04].name, "step-04");
        assert_eq!(COURSE[3].name, "wall", "the wall is what `wall_face` reads");
        assert_eq!(
            COURSE[4].name, "landing",
            "the landing is what `judge_control` measures its stop against"
        );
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
        // The rise is the box's own thickness and not a number this test invents:
        // `the_two_steps_stand_either_side_of_the_pin_step_height` reads the same two
        // corners off both steps and holds the difference to the pin's step height.
        let rise = top - bottom;
        assert!(
            (rise - step.size.z).abs() <= 1.0e-4,
            "the step rises {rise} m and its box is {} m thick along Z, so it is not \
             the box the packet rezzes",
            step.size.z
        );
    }

    /// The ground the course stands on is flat, whole and at the terrain surface.
    ///
    /// This is Q909's second fault. Q153d's course stood on `pinhead-island`, whose
    /// surface falls away from the arrival, and its plane row asks for a normal
    /// "within 1 degree on an isolated flat face, away from edges": a bowl gives
    /// neither, and the two servers' normals over the same ground are then compared
    /// against a millimetre neither can hold. A rezzed slab under the whole course
    /// is the flat face, and these are its three claims - top at the terrain, spans
    /// every piece, and the only piece allowed under the ground.
    #[test]
    fn the_platform_puts_a_flat_face_under_the_whole_course() {
        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let origin = Vec3::new(128.0, 128.0, 26.06);
        let forward = Vec3::Y;
        let left = Vec3::Z.cross(forward);
        let ground = origin.z - ARRIVAL_ABOVE_GROUND;
        let centre = landed(&PLATFORM, origin, facing);
        let platform_corners = corners(&PLATFORM, centre, facing);

        // The top is the terrain surface and not above it: `ARRIVAL_ABOVE_GROUND`
        // is the arriving centre over it, the stand's half-height 1.05 plus a 0.01
        // lift, so the feet rest a centimetre over it, and a higher top buries them.
        assert!(
            (highest(&PLATFORM, centre, facing) - ground).abs() <= 1.0e-4,
            "the platform's top is at {}, not the terrain's {ground} it is meant to \
             replace as the ground",
            highest(&PLATFORM, centre, facing)
        );
        // It is the one piece whose bottom is under the ground, by its own thickness,
        // and the four assertions above hold precisely because this one is excluded
        // from them.
        assert!(
            (ground - lowest(&PLATFORM, centre, facing) - PLATFORM.size.z).abs() <= 1.0e-4,
            "the platform is {} m thick and its bottom is not its own thickness under \
             the ground",
            PLATFORM.size.z
        );

        // Every piece's box, and the whole walk line from the arrival to past the
        // landing, is over the slab: a piece hanging off an edge is a piece the
        // avatar meets at a seam, and a seam is the one contact the comparator must
        // not judge.
        let down = centre - origin;
        let reach_forward = spread(&platform_corners, forward) * 0.5;
        let reach_lateral = spread(&platform_corners, left) * 0.5;
        assert!(
            down.dot(forward) - reach_forward <= -FORWARD,
            "the platform's near edge is only {} m down the walk line from the arrival, \
             under the {} m of travel the watcher passes at",
            down.dot(forward) - reach_forward,
            FORWARD
        );
        let far_face = COURSE
            .iter()
            .map(|piece| piece.along + piece.size.x * 0.5)
            .fold(0.0, f32::max);
        assert!(
            down.dot(forward) + reach_forward >= far_face,
            "the platform ends {} m down the line and the course runs to {far_face} m",
            down.dot(forward) + reach_forward
        );
        let widest = COURSE
            .iter()
            .map(|piece| piece.size.y * 0.5)
            .fold(0.0, f32::max);
        assert!(
            reach_lateral >= widest,
            "the platform is {} m either side of the walk line and the widest piece is \
             {} m",
            reach_lateral,
            widest
        );
        for piece in &COURSE {
            let piece_centre = landed(piece, origin, facing);
            let piece_corners = corners(piece, piece_centre, facing);
            assert!(
                spread(&piece_corners, forward) * 0.5 + (piece_centre - origin).dot(forward)
                    <= down.dot(forward) + reach_forward,
                "{} hangs off the platform's far edge",
                piece.name
            );
            assert!(
                (piece_centre - origin).dot(forward) - spread(&piece_corners, forward) * 0.5
                    >= down.dot(forward) - reach_forward,
                "{} hangs off the platform's near edge",
                piece.name
            );
            assert!(
                spread(&piece_corners, left) * 0.5 <= reach_lateral,
                "{} hangs off the platform's side",
                piece.name
            );
            // Nothing is buried in the slab either. The pieces that stand on the
            // ground stand on its top and not on the terrain it replaced - which is
            // the claim the platform exists for, and the reason `above` is measured
            // from the platform and not from a sloping surface - and the landing is
            // raised above it, so either satisfies this.
            let top = highest(&PLATFORM, centre, facing);
            assert!(
                lowest(piece, piece_centre, facing) >= top - Z_TOL,
                "{} has a bottom at {} under the platform's top at {}",
                piece.name,
                lowest(piece, piece_centre, facing),
                top
            );
        }
    }

    /// No two pieces can stand in for each other on the wire. `ObjectAdd` carries
    /// a scale and a rotation and nothing else about a shape, so the box and the
    /// tilt are the only two things a piece can be told by, and a wait tolerance
    /// of half the smallest gap would let one piece's predicate match another.
    #[test]
    fn no_two_pieces_have_boxes_a_wait_could_confuse() {
        // Over every prim the run rezzes and not over the seven pieces of the course:
        // the platform is waited for like any other, and a wait that could be
        // satisfied by a piece would report the platform as rezzed when it was not.
        let order = rez_order();
        for (index, piece) in order.iter().enumerate() {
            for other in order.iter().skip(index + 1) {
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
        let tilted: Vec<&str> = order
            .iter()
            .filter(|piece| piece.pitch != 0.0)
            .map(|piece| piece.name)
            .collect();
        assert_eq!(
            tilted,
            ["ramp"],
            "the ramp is the only inclined piece, and it has to be: the others are \
             the two steps, the 0.4 m step, the box, the wall, the landing and the \
             platform, and an inclined platform would not be a platform"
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
        let order = rez_order();
        for facing in facings {
            let forward = world::horizontal_forward(facing);
            let left = Vec3::Z.cross(forward);
            for piece in &order {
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
                     would turn a piece's width into its height",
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

    /// The ramp is a ramp, the wall stands across the walk, and the wall is the
    /// tallest box on the line. Four flat slabs at four heights would satisfy every
    /// wait above and still not be the course `TASKS.md:403` asks for, so the
    /// geometry is checked from the same numbers the packet is built from rather
    /// than from the constants - and from the centre the piece lands at, not from
    /// the endpoint it was sent as.
    ///
    /// Q909 put a step between the ramp and the landing, so the ramp no longer meets
    /// a step at its low end: it rests on [`PLATFORM`], which is the ground the whole
    /// course is measured from now, and the claim is the ramp's own slope and not a
    /// meeting with its neighbour. The first review's fourth FIX took the wall out
    /// and re-anchored the tallest-piece claim on the high step; the re-review's
    /// third FIX put the wall back, so the claim is anchored on the wall again -
    /// 2.0 m of box against the high step's 0.8 - and the high step keeps its own
    /// guard below, every piece but the wall staying under it.
    #[test]
    fn the_ramp_climbs_and_the_wall_stands_across_the_walk() {
        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let origin = Vec3::new(128.0, 128.0, 26.06);
        let forward = Vec3::Y;
        let left = Vec3::Z.cross(forward);
        let place = |piece: &Piece| landed(piece, origin, facing);
        let ground = highest(&PLATFORM, place(&PLATFORM), facing);

        let ramp = &COURSE[1];
        let ramp_corners = corners(ramp, place(ramp), facing);
        // It rests on the ground at its lowest corner and not under it: a lip below
        // the surface is a seam, and a seam is the one contact the comparator must
        // not judge. `above` is the sum of the two terms below, rounded, so this is
        // the test that holds the rounding to a millimetre.
        let ramp_low = lowest(ramp, place(ramp), facing);
        assert!(
            (ramp_low - ground).abs() <= 1.0e-3,
            "the ramp's lowest corner is at {ramp_low} m and the ground it stands on is \
             at {ground} m, so the ramp is {} m off the surface it climbs from",
            ramp_low - ground
        );
        // Its top surface climbs at the tilt the packet carries, measured between the
        // two ends of one top edge and not between the box's extremes: the slope is
        // what a contact's normal has to come out at, and it is what
        // `course_compare` splits a Ramp from a Ground on. The box's own z extent is
        // larger than the climb, because the thickness contributes to it too.
        let near = ramp_corners[4].z;
        let far = ramp_corners[5].z;
        let run = (ramp_corners[5] - ramp_corners[4]).dot(forward);
        assert!(
            (near - ramp_corners[6].z).abs() <= 1.0e-4 && (far - ramp_corners[7].z).abs() <= 1.0e-4,
            "the ramp's top edges are not level across the walk: {near} against {} and \
             {far} against {}, so the tilt is about an axis other than its own",
            ramp_corners[6].z,
            ramp_corners[7].z
        );
        assert!(
            far > near,
            "the ramp does not climb: its far end is at {far} against its near {near}"
        );
        let slope = (far - near) / run;
        let tilt = (-RAMP_PITCH).to_radians().tan();
        assert!(
            (slope - tilt).abs() <= 1.0e-4,
            "the ramp's top surface climbs {slope} m per metre against a tilt of {} \
             degrees, which is a slope of {tilt}",
            -RAMP_PITCH
        );

        let landing = &COURSE[4];
        let landing_top = highest(landing, place(landing), facing);
        assert!(
            far < landing_top,
            "the ramp's high end at {far} is above the landing's top at {landing_top}"
        );

        // The wall's own two axes first, the ones the approach reads: 0.3 m of box
        // along the walk - thin enough that the arrival's own hold can never be
        // measured against its far face - and 2.0 m up, so nothing the course asks
        // walks over it. Its across axis is covered by the wide loop below, the
        // claim every piece has to carry.
        let wall = &COURSE[3];
        let wall_corners = corners(wall, place(wall), facing);
        let thick = spread(&wall_corners, forward);
        assert!(
            thick <= 0.35,
            "the wall is {thick} m thick along the walk, which is not a wall across it"
        );
        let wall_tall = spread(&wall_corners, Vec3::Z);
        assert!(
            wall_tall >= 1.9,
            "the wall is only {wall_tall} m tall, so the avatar steps over it"
        );

        // Every piece is wide across the walk, so the avatar cannot walk beside one
        // and meet nothing - the wall's across axis included now that it is back.
        // A pitch is a rotation about the piece's own across axis, so the ramp's
        // extent along `left` is its own `size.y` and not a function of its tilt.
        for piece in &rez_order() {
            let wide = spread(&corners(piece, place(piece), facing), left);
            assert!(
                wide >= 2.9,
                "{} is only {wide} m across the walk, so the avatar walks beside it",
                piece.name
            );
        }

        // The wall is the tallest box on the line, which is what makes it the one
        // the approach has to be held by, and the high step stays the tallest box
        // the course asks a server to refuse. The first review's fourth FIX took
        // the wall out and left the second guard; both stand now, the wall's over
        // the whole line and the high step's over every piece but it.
        let high = &COURSE[2];
        let tall = spread(&corners(high, place(high), facing), Vec3::Z);
        assert!(
            wall_tall > tall + 1.0e-4,
            "the wall is not the tallest piece: {wall_tall} against the high step's {tall}"
        );
        for piece in &rez_order() {
            let extent = spread(&corners(piece, place(piece), facing), Vec3::Z);
            assert!(
                extent <= wall_tall + 1.0e-4,
                "{} is taller than the wall: {extent} against {wall_tall}",
                piece.name
            );
            if piece.name != "wall" {
                assert!(
                    extent <= tall + 1.0e-4,
                    "{} is taller than the high step: {extent} against {tall}",
                    piece.name
                );
            }
        }
    }

    /// The two steps stand either side of the pin's step height, by a margin.
    ///
    /// This is Q909's third fault and the measurement the whole course exists for.
    /// Q153d had one step of 0.4 m of box against a declared `StepHeight` of 0.45 m
    /// and recorded a rise of 0.4513 m, so the two servers could agree about the
    /// course and still disagree about whether it was climbable: a rise at the limit
    /// is a case the two controllers are allowed to resolve differently, and the run
    /// then reports a difference whose cause is the limit and not either server.
    ///
    /// Both rises are read off the boxes and their centres and not off a constant
    /// here, so the test fails if a piece's `above` and `size.z` are ever changed
    /// apart from each other - which is exactly the drift that would put a step back
    /// on the limit. The arithmetic is held at compile time too, by the `const` block
    /// above [`rez_order`]; what this test adds is the names and the order those
    /// positions are in, and the claim that both boxes stand on the ground, which a
    /// block indexing by position cannot see.
    ///
    /// [`STEP_HEIGHT`] is the pin's number and not this course's to choose, and this
    /// test does not re-witness it: `fixtures/jolt-record/avatar-walk-mod-0.txt` 287
    /// records the descriptor's `desc_step_height` as `3EE66666`, which is 0.45 read
    /// off the C# oracle at the pin, and `crates/ferroan-physics/src/character.rs` 67
    /// carries the same number into Ferroan's own descriptor. What this test owns is
    /// the course's side of the pair - that two boxes straddle the recorded number by
    /// a margin, in either direction.
    #[test]
    fn the_two_steps_stand_either_side_of_the_pin_step_height() {
        // The names first. Everything below reads two entries of `COURSE` by index,
        // and so does the `const` block above `rez_order`, so neither of them can see
        // a piece renamed or the two steps' order in the array changed underneath
        // them: the rises would still straddle the step height and this test would
        // still pass while the docs above it said it held the names. Naming them is
        // what makes that claim true, and what makes the `piece.name` the ground
        // assertion below prints say something a reader can check.
        assert_eq!(
            COURSE[0].name, "step",
            "the first piece down the walk is not the climbable step, so the low rise \
             below is the wrong box's"
        );
        assert_eq!(
            COURSE[2].name, "step-high",
            "the third piece down the walk is not the step to be refused, so the high \
             rise below is the wrong box's"
        );

        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let origin = Vec3::new(128.0, 128.0, 26.06);
        let ground = origin.z - ARRIVAL_ABOVE_GROUND;
        let place = |piece: &Piece| landed(piece, origin, facing);
        let rise = |piece: &Piece| highest(piece, place(piece), facing) - ground;

        let low = rise(&COURSE[0]);
        let high = rise(&COURSE[2]);
        assert!(
            low < high,
            "the two steps are not in order down the walk: {} m and {} m",
            low,
            high
        );
        assert!(
            low < STEP_HEIGHT && high > STEP_HEIGHT,
            "the two steps are at {low} m and {high} m against a step height of \
             {STEP_HEIGHT} m, so they are not either side of it"
        );
        // The margin, and not the adjective. A server that climbs one and refuses the
        // other is a server that reads the limit differently; a server that gets both
        // is a server that does not read it at all.
        assert!(
            STEP_HEIGHT - low >= STEP_CLEARANCE,
            "the low step rises {low} m, only {} m under the {} m step height",
            STEP_HEIGHT - low,
            STEP_HEIGHT
        );
        assert!(
            high - STEP_HEIGHT >= STEP_CLEARANCE,
            "the high step rises {high} m, only {} m over the {} m step height",
            high - STEP_HEIGHT,
            STEP_HEIGHT
        );
        // Neither rise is the box's thickness by accident: the box stands on the
        // ground, so a piece whose `above` was half its thickness is the one that
        // rises by what it is, and a piece that floated would rise by less.
        for piece in [&COURSE[0], &COURSE[2]] {
            let bottom = lowest(piece, place(piece), facing);
            assert!(
                (bottom - ground).abs() <= Z_TOL,
                "{} stands at {bottom} m and not on the ground at {ground} m, so its \
                 rise is not the rise an avatar meets",
                piece.name
            );
        }
    }

    /// The approach's arithmetic, read off the boxes and not off the constants: the
    /// landing sits in the gap between the high step and the wall, the reach gate
    /// sits past the landing band and short of the wall, the script carries the
    /// camera field past the wall's near face, and the wall's far face stays out
    /// of the landing's way.
    ///
    /// The const block above [`rez_order`] holds the same inequalities against the
    /// constants at compile time - and the two-constant pair, the gate's width
    /// against the recorded hold, only there; this test restates none of them.
    /// What it adds is that the two faces the inequalities are about are the faces
    /// the packet rezzes - a box moved off its `along` or resized reddens this,
    /// and with it the claim that the gap the approach stands in exists.
    #[test]
    fn the_approach_lands_in_the_gap_and_reaches_the_wall() {
        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let origin = Vec3::new(128.0, 128.0, 26.06);
        let forward = Vec3::Y;
        let place = |piece: &Piece| landed(piece, origin, facing);
        let face = |piece: &Piece, near: bool| {
            let centre = place(piece);
            let down = (centre - origin).dot(forward);
            if near {
                down - piece.size.x * 0.5
            } else {
                down + piece.size.x * 0.5
            }
        };

        let high = &COURSE[2];
        let wall = &COURSE[3];
        assert_eq!(wall.name, "wall", "the approach reads the wall by index");
        let high_far = face(high, false);
        let wall_near = face(wall, true);
        let wall_far = face(wall, false);
        assert!(
            high_far < APPROACH_ALONG - LAND_TOL,
            "the high step's far face at {high_far} reaches into the landing's band, \
             so the request could land the walker against the step"
        );
        assert!(
            APPROACH_ALONG + LAND_TOL < wall_near,
            "the wall's near face at {wall_near} reaches into the landing's band, \
             so the request could land the walker inside the wall"
        );
        // The reach gate is past the landing band's far edge - a walker handed to
        // the landing without walking cannot satisfy it. The two-constant facts -
        // the gate's width against the recorded hold, and the same inequalities
        // read off the constants alone - are held at compile time by the const
        // block above `rez_order`, and a test restating them would be an echo.
        assert!(
            wall_near - REACH_BAND > APPROACH_ALONG + LAND_TOL,
            "the reach gate at {} starts inside the landing's band",
            wall_near - REACH_BAND
        );
        // The script carries the camera field past the wall's near face, and the
        // wall's far face stays out of the landing's way: the landing is behind
        // it, and no side reaches it on foot.
        assert!(
            APPROACH_ALONG + APPROACH_STEPS as f32 * SCRIPT_STRIDE > wall_near,
            "the approach's camera field stops short of the wall's near face"
        );
        assert!(
            wall_far < face(&COURSE[4], true),
            "the wall's far face at {wall_far} reaches the landing's near face at {}",
            face(&COURSE[4], true)
        );
    }

    /// The gate judges a pose against the wall's finite near face and not against a
    /// distance down the walk line: this review's FIX, both of its misses, and the
    /// recorded hold the gate has to keep passing.
    ///
    /// Where every expected value comes from. The face's own numbers are read off
    /// [`COURSE`]'s wall box by [`wall_face`], the same function the gate calls, so
    /// no test here can pass on a box the packet does not rezz. The two misses are
    /// the review's own and at the course's own dimensions: "a walker 10.35 m along
    /// and 3.0 m to the side ... although the wall ends 1.5 m from the centreline",
    /// and "a walker 12.0 m straight down the course ... held -1.6500 m short" -
    /// the second written here as the face plus that shortfall, so the number is the
    /// review's and not a literal of mine. The recorded hold is 0.2450 m, the figure
    /// both of Q909's FIX 3 witness legs reported and the one `docs/found/Q909.md`
    /// carries out of their verdict, "the walker reached the wall, held 0.2450 m
    /// short of the face at 10.35 m". The band's near limit is [`REACH_BAND`] short
    /// of the face and the face's edges are its box's own half-width.
    #[test]
    fn the_wall_gate_judges_the_face_and_not_only_the_distance() {
        let (wall_near, half_width) = wall_face();
        let origin = Vec3::ZERO;
        let forward = Vec3::X;
        // In this frame the pose's own coordinates are the two distances: `down` is
        // its X and `side` is its Y, because `Vec3::Z.cross(forward)` is `Y` when
        // `forward` is `X`.
        let at = |down: f32, side: f32| reach(Vec3::new(down, side, 0.0), origin, forward);

        // The recorded hold passes, and passes as the hold both witness legs
        // reported: 0.2450 m short of a face at 10.35 m.
        let recorded = at(wall_near - 0.2450, 0.0001);
        assert!(
            matches!(recorded, Reach::Held(hold) if (hold - 0.2450).abs() < 1.0e-4),
            "the recorded hold no longer passes the gate: {recorded:?}"
        );

        // The review's first miss: the face's own distance down the line and twice
        // the face's own half-width across it. The gate before this FIX read the
        // first number alone and reported a hold of 0.0000 m for a walker that
        // missed the wall.
        let beside = at(wall_near, 3.0);
        assert!(
            matches!(beside, Reach::Miss(down, side)
                if (down - wall_near).abs() < 1.0e-4 && (side - 3.0).abs() < 1.0e-4),
            "a walker 3.0 m across the line, where the face ends {half_width} m from \
             it, is not a miss carrying both of its numbers: {beside:?}"
        );

        // The review's second miss: straight down the course and 1.65 m past the
        // face, which the gate before this FIX reported as held -1.6500 m short.
        let past = at(wall_near + 1.65, 0.0);
        assert!(
            matches!(past, Reach::Miss(down, side)
                if (down - wall_near - 1.65).abs() < 1.0e-4 && side.abs() < 1.0e-4),
            "a walker 1.65 m past the face is not a miss carrying both of its \
             numbers: {past:?}"
        );

        // The band's two limits and the face itself, on the line's centreline.
        let near_limit = at(wall_near - REACH_BAND, 0.0);
        assert!(
            matches!(near_limit, Reach::Held(hold) if (hold - REACH_BAND).abs() < 1.0e-4),
            "the band's near limit is not held at the band's own width: {near_limit:?}"
        );
        let before = at(wall_near - REACH_BAND - 1.0e-3, 0.0);
        assert_eq!(
            before,
            Reach::Short,
            "a pose a millimetre short of the band is judged rather than waited for"
        );
        let at_face = at(wall_near, 0.0);
        assert!(
            matches!(at_face, Reach::Held(hold) if hold.abs() < 1.0e-4),
            "the face itself is not a hold of zero metres: {at_face:?}"
        );
        let past_face = at(wall_near + 1.0e-3, 0.0);
        assert!(
            matches!(past_face, Reach::Miss(..)),
            "a pose a millimetre past the face is not a miss: {past_face:?}"
        );

        // The face's own two edges, across the line: on the edge is on the face, a
        // millimetre past it is not.
        let edge = at(wall_near - 0.2450, half_width);
        assert!(
            matches!(edge, Reach::Held(_)),
            "a pose at the face's own edge is not on the face: {edge:?}"
        );
        let beyond = at(wall_near - 0.2450, half_width + 1.0e-3);
        assert!(
            matches!(beyond, Reach::Miss(..)),
            "a pose a millimetre past the face's edge is not a miss: {beyond:?}"
        );

        // A stale view from before the approach is `Short` and not a miss, whatever
        // its side distance: the walk leaves the walker at 7.5 m against the
        // refusal, and the gate must not fail a run on a view of a walk that is
        // over.
        let stale = at(7.5, 3.0);
        assert_eq!(
            stale,
            Reach::Short,
            "a pre-approach view is judged as a miss rather than waited for"
        );

        // A pose whose distances are not numbers is `Short` too. The watcher's view
        // is a decoded avatar block and so external input: a NaN satisfies no
        // comparison, and a gate that read one as a hold would report a green run
        // on a number nothing measured.
        let nan = at(f32::NAN, 0.0);
        assert_eq!(
            nan,
            Reach::Short,
            "a NaN pose is judged rather than waited for"
        );
        let infinite = at(wall_near - 0.2450, f32::INFINITY);
        assert_eq!(
            infinite,
            Reach::Short,
            "an infinite side distance is judged rather than waited for"
        );
    }

    /// The gate's two distances are measured in the frame the wall was rezzed in
    /// and not in a world axis: the recorded hold and both of the review's misses
    /// again, read with the walk running along Y from an arrival that is not at the
    /// origin.
    ///
    /// The test above sets `forward` to `X` and `origin` to zero, which makes the
    /// two distances the pose's own coordinates and would still pass on a gate that
    /// read `position.x` and `position.y` instead of projecting them. This one turns
    /// the frame, so a gate that projected onto a world axis reddens it.
    #[test]
    fn the_wall_gate_measures_the_face_in_the_walk_s_own_frame() {
        let (wall_near, half_width) = wall_face();
        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let origin = Vec3::new(128.0, 128.0, 26.06);
        let forward = world::horizontal_forward(facing);
        assert!(
            (forward - Vec3::Y).length() < 1.0e-6,
            "the facing this test turns the frame with does not put the walk along Y"
        );
        let across = Vec3::Z.cross(forward);

        let recorded = reach(origin + forward * (wall_near - 0.2450), origin, forward);
        assert!(
            matches!(recorded, Reach::Held(hold) if (hold - 0.2450).abs() < 1.0e-4),
            "the recorded hold does not pass in a turned frame: {recorded:?}"
        );
        let beside = reach(origin + forward * wall_near + across * 3.0, origin, forward);
        assert!(
            matches!(beside, Reach::Miss(..)),
            "a walker 3.0 m across the line is not a miss in a turned frame: {beside:?}"
        );
        let past = reach(origin + forward * (wall_near + 1.65), origin, forward);
        assert!(
            matches!(past, Reach::Miss(..)),
            "a walker past the face is not a miss in a turned frame: {past:?}"
        );
        // The face's own edge, in the turned frame: on it is on the face and a
        // millimetre past it is not.
        let edge = reach(
            origin + forward * (wall_near - 0.2450) + across * half_width,
            origin,
            forward,
        );
        assert!(
            matches!(edge, Reach::Held(_)),
            "a pose at the face's own edge is not on the face in a turned frame: {edge:?}"
        );
    }

    /// The four tails the two recordings end on, and not one of them is a stop.
    ///
    /// The numbers are the rows of the two pose-sample files the Q954 round kept,
    /// `.scratch/logs/rerun/cs-pose-samples.txt` and `ferroan-pose-samples.txt`,
    /// quoted as they were written - stamp, X, Y, Z - and not invented around a
    /// hypothesis. The re-review's FIX 4 is that [`approach_wall`] reported a hold
    /// off exactly these rows, so the gate has to refuse them; and it refuses them
    /// for two different reasons, C# on the stamp and Ferroan on the displacement,
    /// which is why the file's own rows are the fixture. The holds carried here are
    /// not the recorded ones - the gate never got as far as computing them for a
    /// sample - and every assertion below is on the stamp, the position and the
    /// verdict, so a placeholder does no harm.
    #[test]
    // `128.3930` and `138.0430` are the capture's own spelling of rows 39 and 41
    // of `.scratch/logs/rerun/cs-pose-samples.txt`, and
    // `clippy::excessive_precision` asks for `128.393` and `138.043`: a shorter
    // text for the same `f32`, and a different one from the row this fixture
    // copies. The bits are equal so the gate reads the same rows either way, and
    // the file's spelling is the one kept, for the reason
    // `script_teleport_capture.rs`'s `FERROAN_SPAWN` records - the text beside a
    // fixture is the text a reader meets.
    #[allow(clippy::excessive_precision)]
    fn the_settle_gate_refuses_both_recorded_tails() {
        let at = |stamp: u64, x: f32, y: f32, z: f32| (stamp, Vec3::new(x, y, z), 0.25);
        // C#, the last six rows of the file: four blocks at stamp 16620 and two at
        // 17228, the landing's own settle inside the first stamp and then the walk.
        let csharp = vec![
            at(16620, 136.9919, 128.3815, 25.9600),
            at(16620, 136.9919, 128.3815, 25.9406),
            at(16620, 137.1273, 128.3872, 25.9480),
            at(16620, 137.2639, 128.3930, 25.9480),
            at(17228, 138.0436, 128.4259, 25.9480),
            at(17228, 138.0430, 128.4259, 25.9480),
        ];
        // Ferroan's last three, its own landing and the walk after it.
        let ferroan = vec![
            at(16216, 136.9919, 128.3815, 26.0500),
            at(16216, 137.1624, 128.3887, 26.0500),
            at(16623, 138.0959, 128.4285, 26.0500),
        ];
        let quiet = Duration::ZERO;
        assert_eq!(
            settle_verdict(&csharp, quiet),
            None,
            "the C# tail settled on a quiet stream alone: the two rows at 17228 are \
             one block or a block re-sent, not an interval"
        );
        assert_eq!(
            settle_verdict(&ferroan, quiet),
            None,
            "the Ferroan tail settled: its last two samples are 0.9343 m apart over \
             407 ms, which is a walker walking"
        );

        // Why each is refused, in the numbers the files themselves carry. The pair
        // the review named is *inside* the tolerance - 0.0006 m against
        // [`SETTLE_TOL`]'s centimetre, by a factor of sixteen - so the strict stamp
        // is the only thing turning it away, and a gate that compared positions
        // alone would report it.
        let same_stamp = (csharp[5].1 - csharp[4].1).length();
        assert!(
            (same_stamp - 0.0006).abs() < 1.0e-4,
            "the two C# rows at 17228 are {same_stamp:.4} m apart and not the 0.0006 m \
             the review measured, so this fixture is not the recorded tail"
        );
        assert!(
            same_stamp <= SETTLE_TOL,
            "the pair is {same_stamp:.4} m apart and not inside the {SETTLE_TOL} m \
             tolerance, so the tolerance alone would have refused it and the stamp \
             rule is being witnessed by nothing"
        );
        assert_eq!(
            csharp[5].0, csharp[4].0,
            "the two rows no longer share stamp 17228, so the pair is not the one \
             that needed turning away on the stamp alone"
        );
        // The sample before them, 608 ms back: past the span, and 0.7804 m of walk.
        let walking = (csharp[4].1 - csharp[3].1).length();
        assert!(
            (walking - 0.7804).abs() < 1.0e-3,
            "the C# walk step measures {walking:.4} m and not the 0.7804 m the review \
             measured"
        );
        assert_eq!(
            csharp[4].0 - csharp[3].0,
            608,
            "the C# stamp gap moved off 608 ms"
        );
        assert!(
            csharp[4].0 - csharp[3].0 >= SETTLE_SPAN_MS,
            "the 608 ms gap is under the {SETTLE_SPAN_MS} ms span, so the span rule \
             and not the tolerance is what refuses the walk"
        );
        // The landing's own settle, inside one stamp: 19.4 mm of Z and no X, which
        // is why the tolerance is measured in three dimensions and not down the line.
        let settle_in_z = (csharp[1].1 - csharp[0].1).length();
        assert!(
            (settle_in_z - 0.0194).abs() < 1.0e-4,
            "the C# landing settles {settle_in_z:.4} m and not the 0.0194 m the file \
             carries"
        );
        assert_eq!(
            csharp[1].1.x, csharp[0].1.x,
            "the landing's settle is no longer Z alone"
        );
        assert!(
            settle_in_z > SETTLE_TOL,
            "the landing's {settle_in_z:.4} m settle is inside the {SETTLE_TOL} m \
             tolerance, so a horizontal-only rule would not have been the one that \
             needed three dimensions"
        );
        // Ferroan's, the same shape refused on the displacement alone: 407 ms is
        // past the span, and 0.9343 m is ninety-three times the tolerance.
        let ferroan_step = (ferroan[2].1 - ferroan[1].1).length();
        assert!(
            (ferroan_step - 0.9343).abs() < 1.0e-3,
            "the Ferroan walk step measures {ferroan_step:.4} m and not the 0.9343 m \
             the review measured"
        );
        assert_eq!(
            ferroan[2].0 - ferroan[1].0,
            407,
            "the Ferroan stamp gap moved off 407 ms"
        );
        assert!(
            ferroan_step > SETTLE_TOL,
            "a 0.9343 m step is inside the tolerance"
        );
        // And a band of one, which is all Ferroan's file would leave a gate that
        // broke on the first pose: no pair to judge and nothing quiet yet.
        assert_eq!(
            settle_verdict(&ferroan[..1], quiet),
            None,
            "a single sample with a silent clock settled on its own"
        );
    }

    /// The two forms the gate accepts, and the three limits around them.
    ///
    /// [`the_settle_gate_refuses_both_recorded_tails`] is the negative half and all
    /// of it is about rows a run produced. This one is the positive half and every
    /// number in it is chosen against the bounds, so the boundary is witnessed and
    /// not only the interior: the pair at the span and at the tolerance exactly, the
    /// pair a millisecond inside the span, and the quiet one millisecond short of
    /// the bound.
    #[test]
    fn the_settle_gate_reads_a_still_pair_and_a_quiet_stream() {
        let at = |stamp: u64, x: f32| (stamp, Vec3::new(x, 128.4, 25.948), 0.2980);
        // The still pair: 4 mm over 608 ms, the recorded tail's own shape with the
        // displacement taken out of it.
        let still = vec![at(16620, 138.04), at(17228, 138.044)];
        match settle_verdict(&still, Duration::ZERO) {
            Some(Settle::Still {
                from_ms,
                to_ms,
                step,
                hold,
            }) => {
                assert_eq!((from_ms, to_ms), (16620, 17228));
                assert!(
                    (step - 0.004).abs() < 1.0e-4,
                    "a 4 mm pair measured {step} m and not the distance the fixture \
                     carries"
                );
                assert!(
                    (hold - 0.2980).abs() < 1.0e-6,
                    "the pair carried hold {hold}"
                );
            }
            other => panic!(
                "a 4 mm pair over 608 ms read {other:?} and not a still pair, so the \
                 gate would run every good run out to its deadline"
            ),
        }
        // The quiet stream: one sample the band held and nothing after it for the
        // whole bound. This is the form a walker pressed against a wall produces.
        let one = vec![at(16623, 138.0959)];
        match settle_verdict(&one, Duration::from_millis(SETTLE_SILENCE_MS)) {
            Some(Settle::Quiet {
                at_ms,
                quiet_ms,
                hold,
            }) => {
                assert_eq!(at_ms, 16623);
                assert_eq!(quiet_ms, SETTLE_SILENCE_MS);
                assert!(
                    (hold - 0.2980).abs() < 1.0e-6,
                    "the quiet carried hold {hold}"
                );
            }
            other => panic!(
                "a stream silent for the whole {SETTLE_SILENCE_MS} ms bound read \
                 {other:?} and not quiet, so a walker that stopped producing poses \
                 would fail the run that reported it"
            ),
        }
        // A millisecond short of the bound, and a bound with nothing in the band.
        assert_eq!(
            settle_verdict(&one, Duration::from_millis(SETTLE_SILENCE_MS - 1)),
            None,
            "a stream quiet for one millisecond less than the bound settled on the \
             silence alone"
        );
        assert_eq!(
            settle_verdict(&[], Duration::from_millis(SETTLE_SILENCE_MS * 4)),
            None,
            "an empty band settled on silence, so a gate that had never seen the \
             walker at all would report a hold"
        );
        // A pair a millisecond inside the span, and a pair at the span and at the
        // tolerance exactly. The last one is written in whole numbers so that the
        // comparison is against the constants and not against a rounding: 0.01 m of
        // X over a Y and Z that cancel is exactly [`SETTLE_TOL`], and `<=` is the
        // operator that accepts it.
        let edge = vec![
            (1000u64, Vec3::new(0.0, 0.0, 0.0), 0.0),
            (1000 + SETTLE_SPAN_MS, Vec3::new(SETTLE_TOL, 0.0, 0.0), 0.0),
        ];
        assert_eq!(
            settle_verdict(&edge, Duration::ZERO),
            Some(Settle::Still {
                from_ms: 1000,
                to_ms: 1000 + SETTLE_SPAN_MS,
                step: SETTLE_TOL,
                hold: 0.0,
            }),
            "a pair at the span and at the tolerance exactly is not accepted, so the \
             gate refuses a walker that stopped dead on the boundary"
        );
        let short = vec![
            (1000u64, Vec3::new(0.0, 0.0, 0.0), 0.0),
            (1000 + SETTLE_SPAN_MS - 1, Vec3::new(0.0, 0.0, 0.0), 0.0),
        ];
        assert_eq!(
            settle_verdict(&short, Duration::ZERO),
            None,
            "a pair one millisecond inside the {SETTLE_SPAN_MS} ms span settled, so \
             the interval the gate asks for is not the one it measures"
        );
        // The still pair preferred over the quiet one when both hold, because it
        // carries a displacement and not only an absence.
        let both = vec![at(16620, 138.04), at(17228, 138.044)];
        match settle_verdict(&both, Duration::from_millis(SETTLE_SILENCE_MS * 2)) {
            Some(Settle::Still { .. }) => {}
            other => {
                panic!("a still pair and a quiet stream read {other:?} and not the still pair")
            }
        }
    }

    /// The gate the two tests above drive is the gate [`approach_wall`] runs, and
    /// the wall's face is read in one place.
    ///
    /// Driving [`reach`] proves the predicate. It cannot prove that the run calls
    /// it: the fault this review's FIX names was not in a predicate nobody called
    /// but in the comparison written inline at the one call site, which read a
    /// distance down the line and nothing else. A copy of that comparison left
    /// inside `approach_wall`, or a face recomputed there out of [`COURSE`], would
    /// leave every test above green and the run wrong, so this reads the file and
    /// holds the call, the absence of a second judgment, and the one place the
    /// wall's index is read.
    ///
    /// The re-review's FIX 4 adds the settle to the same claim, and in the same
    /// direction: [`settle_verdict`] is pure and the two tests above drive it, so
    /// what has to be witnessed is that the run feeds it and then believes it. The
    /// old gate's whole fault was one `break` on the first [`Reach::Held`], and the
    /// counts below are of the exits: the function breaks twice, once for the
    /// landing and once for the gate, and each form is named - so `break hold`
    /// coming back reddens `breaksettle`, and a third exit reddens the count.
    ///
    /// The band is the approach's own poses and not the stream's whole history, which
    /// is the self-review's second finding on the same function: [`reach`] calls a
    /// pre-approach view [`Reach::Short`] while the refusal holds the walker at 7.5 m,
    /// and that keeps the walk's last position out of the band but not a `Held` a
    /// server that climbs the rise leaves at the wall, which the settle would then
    /// judge and report as a hold the approach never measured. The cursor is witnessed
    /// the way `the_legs_band_is_taken_after_the_landing_and_before_the_walk`
    /// witnesses `place_and_walk`'s: two reads of the stream and the guard on the index.
    #[test]
    fn the_wall_gate_the_approach_runs_is_the_one_the_tests_drive() {
        let source = include_str!("physics_course.rs");
        let (production, _) = source
            .split_once("#[cfg(test)]\nmod tests {")
            .expect("the test module this file is split at");
        let approach = function_source(
            production,
            "async fn approach_wall(",
            "world::teleport_to_looking_at(",
        );
        let approach = squashed(approach);
        let face = function_source(production, "const fn wall_face(", "COURSE[3]");
        let face = squashed(face);
        let settle = function_source(production, "fn settle_verdict(", "SETTLE_SILENCE_MS");
        let settle = squashed(settle);

        // The call, once, and the face read once.
        assert_eq!(
            approach.matches("reach(position,origin,forward)").count(),
            1,
            "`approach_wall` calls the gate {} times and not once, so the judgment \
             the run makes is not the judgment these tests drive",
            approach.matches("reach(position,origin,forward)").count()
        );
        assert_eq!(
            approach.matches("wall_face()").count(),
            1,
            "`approach_wall` reads the wall's face {} times and not once, so the \
             numbers its failure message carries and the ones the gate judged are \
             not the same reading",
            approach.matches("wall_face()").count()
        );

        // And no second judgment inside the approach. The band, the face and the
        // width belong to the gate; the approach's own text carries none of them,
        // and in particular no comparison of a pose against a distance down the
        // line, which is the form this FIX's fault took.
        for text in ["REACH_BAND", "COURSE[", "wall_near-"] {
            assert_eq!(
                approach.matches(text).count(),
                0,
                "`approach_wall` carries {text:?}, so it judges a pose against a \
                 number of its own and not against the face these tests drive"
            );
        }

        // The two exits, and then the settle's own tokens. `approach_wall` holds two
        // loops and each breaks once: the landing takes the position the region
        // answered with, and the gate takes the settle. A bare `break` therefore
        // counts two and only two, since it is a substring of both forms and of any
        // third; a third break is an exit that is neither, and the old gate's fault -
        // `break hold` on the first [`Reach::Held`] - would arrive as one.
        assert_eq!(
            approach.matches("break").count(),
            2,
            "`approach_wall` breaks {} times and not twice, once for the landing \
             and once for the settle, so a third is an exit out of the gate that is \
             neither",
            approach.matches("break").count()
        );

        // The settle, since the re-review's FIX 4. One loop feeds the band from the
        // watcher's own samples, one call asks for the verdict, and the verdict is
        // believed: the gate breaks once, on the settle, and not on the first pose
        // inside the band the way it did before.
        for (text, why) in [
            (
                "breakposition",
                "the landing loop exits {} ways and not one, so a second break \
                             joined the loop that takes the region's position",
            ),
            (
                "breaksettle",
                "the loop breaks {} times on the settle and not once, so \
                             the verdict is tested twice or a second break came back",
            ),
            (
                "settle_verdict(&band,last_change.elapsed())",
                "the band is put to the \
                             judgment {} times and not once, so the verdict the run \
                             reports is not the verdict these tests drive",
            ),
            (
                "band.push(",
                "the band is fed from {} places and not one, so a sample \
                             can enter it twice or not at all",
            ),
            (
                "Settle::Still",
                "the report matches the still form {} times and not \
                               once, so the two verdicts are not both carried",
            ),
            (
                "Settle::Quiet",
                "the report matches the quiet form {} times and not \
                               once, so the two verdicts are not both carried",
            ),
        ] {
            assert_eq!(
                approach.matches(text).count(),
                1,
                "`approach_wall` carries {text:?} {} time(s): {why}",
                approach.matches(text).count()
            );
        }

        // Two reads of the pose stream and not three: the cursor and the band's own
        // drain, the same two [`place_and_walk`] takes. A third is a band fed from
        // somewhere else, which is how the walk's samples get into it.
        assert_eq!(
            approach.matches("peek_pose_samples()").count(),
            2,
            "`approach_wall` reads the watcher's pose stream {} times and not twice: \
             the cursor and the band",
            approach.matches("peek_pose_samples()").count()
        );
        // And the band is scoped by that cursor, with the scope on the index and not
        // on a count of what was pushed: the drain starts at the head of the stream so
        // a `Miss` ahead of the cursor still fails the run, and the guard sits on the
        // [`Reach::Held`] arm alone. A cursor read inside the loop instead of at the top
        // of the function carries the same two tokens and leaves the walk's `Held` in
        // front of it, so the second needle is the form the top of the function takes.
        for text in [
            "letcursor=watcher.seen.peek_pose_samples().map_or(0,|kept|kept.len())",
            "ifhead+index>=cursor{",
        ] {
            assert_eq!(
                approach.matches(text).count(),
                1,
                "`approach_wall` carries {text:?} {} time(s), so its band is not the \
                 approach's own poses and a `Held` the walk left before the request went \
                 out is the pair the settle judges and reports as a hold the approach \
                 never measured",
                approach.matches(text).count()
            );
        }

        // The three bounds are the constants and not numbers written in the loop,
        // and each is read in the one function the tests above drive. The span is
        // compared against the later stamp by checked subtraction, which is what
        // makes the stamp rule strict: two samples sharing a stamp have no span to
        // compare and fall through to the quiet clause rather than to a negative one.
        assert_eq!(
            settle.matches("span>=SETTLE_SPAN_MS").count(),
            1,
            "`settle_verdict` compares the span {} times and not once",
            settle.matches("span>=SETTLE_SPAN_MS").count()
        );
        assert_eq!(
            settle
                .matches("quiet>=Duration::from_millis(SETTLE_SILENCE_MS)")
                .count(),
            1,
            "`settle_verdict` compares the quiet {} times and not once",
            settle
                .matches("quiet>=Duration::from_millis(SETTLE_SILENCE_MS)")
                .count()
        );
        assert_eq!(
            settle.matches("step<=SETTLE_TOL").count(),
            1,
            "`settle_verdict` compares the step {} times and not once",
            settle.matches("step<=SETTLE_TOL").count()
        );

        // The wall's index is read in one place, the function the gate and the
        // message take the face from. `rez_order` reads the same box by the same
        // index and this count is over `wall_face` alone for that reason.
        assert_eq!(
            face.matches("COURSE[3]").count(),
            1,
            "`wall_face` reads the wall's box {} times and not once",
            face.matches("COURSE[3]").count()
        );
    }

    /// What the band's last two samples say, on the four shapes a band takes.
    ///
    /// [`band_pair`] feeds both refusal sentences and [`settle_verdict`] reads the
    /// same stamps beside it, so the numbers it returns are the numbers a run
    /// reports. Four bands and the one shape each of them exists for: the pair
    /// whose stamps increase, which carries a span and a step; the pair the C#
    /// recording ends on, two rows of one block sharing stamp 17228 and 0.0006 m
    /// apart, which carries a step and no interval; a pair whose stamps run
    /// backwards, which carries a step and no interval either and is the shape a
    /// bare subtraction answers with a wrapped difference; and a band of one sample
    /// or of none, which carries no pair at all and leaves each sentence to say so.
    ///
    /// The stamps and the two positions are the C# recording's own, so 608 ms and
    /// 0.7797 m are the walk step `the_settle_gate_refuses_both_recorded_tails`
    /// measures off the same file and 0.0006 m is the pair inside [`SETTLE_TOL`]
    /// that only the stamp rule turns away. The last block is what ties the sentence
    /// to the verdict and it is taken off [`settle_verdict`] itself and not off the
    /// bound: the gate reads the same backwards pair as carrying no interval and
    /// answers the quiet form, so the `0 ms` a sentence carries is the gate's own
    /// no-span and not a span of another kind the two reads could have disagreed
    /// about.
    ///
    /// A wrong implementation reddens here and nowhere else. `saturating_sub` taken
    /// for a bare `-` panics on the backwards pair in this debug build and prints
    /// `2^64 - 608` on a release one; `band.last()` taken for `band.first()` reads
    /// the earlier sample as the later and reddens the walking case with a span of
    /// `0` for a pair that walked 608 ms; and the index's `checked_sub` taken for
    /// `band.len() - 2` reddens the one-sample band by panicking on the subtraction
    /// that was supposed to guard it, an empty band returning before it reaches one.
    /// All four were run over the crate - the three above and the indexed form put
    /// back into `approach_wall`'s message, which the source witness below catches -
    /// and each came back rc 101 with the file's md5 read back equal.
    #[test]
    // `138.0430` is the capture's own spelling of row 41 of
    // `.scratch/logs/rerun/cs-pose-samples.txt`, the row
    // `the_settle_gate_refuses_both_recorded_tails` copies beside it, and
    // `clippy::excessive_precision` asks for `138.043`: a shorter text for the same
    // `f32`, and a different one from the row this fixture copies. The bits are
    // equal so both reads take the same rows either way, and the file's spelling is
    // the one kept, for the reason that test's own `allow` records - the text beside
    // a fixture is the text a reader meets.
    #[allow(clippy::excessive_precision)]
    fn the_pair_a_refusal_reports_is_the_pair_the_gate_reads() {
        let at = |stamp: u64, x: f32| (stamp, Vec3::new(x, 128.4, 25.948), 0.25);
        // Increasing stamps: the C# recording's own walk, 608 ms over 0.7797 m.
        let walking = vec![at(16620, 137.2639), at(17228, 138.0436)];
        let (span, step) = band_pair(&walking).expect("a band of two samples carries a pair");
        assert_eq!(span, 608, "the C# stamp gap moved off 608 ms");
        assert!(
            (step - 0.7797).abs() < 1.0e-4,
            "the C# walk step measures {step} m and not the 0.7797 m the file carries"
        );

        // Equal stamps: the two rows of one block at 17228, 0.0006 m apart and
        // inside [`SETTLE_TOL`] by a factor of sixteen. The gate turns them away on
        // the stamp alone, so the sentence carries a step and no interval.
        let shared = vec![at(17228, 138.0436), at(17228, 138.0430)];
        let (span, step) = band_pair(&shared).expect("a band of two samples carries a pair");
        assert_eq!(span, 0, "the two rows sharing stamp 17228 carry a span");
        assert!(
            (step - 0.0006).abs() < 1.0e-4,
            "the re-sent block's two rows measure {step} m and not the 0.0006 m the \
             review measured"
        );
        assert!(
            step <= SETTLE_TOL,
            "the pair is {step} m apart and not inside the {SETTLE_TOL} m tolerance, \
             so the tolerance alone would have refused it and the stamp rule is \
             witnessed by nothing"
        );

        // Backwards stamps: the same two rows in the other order. This is the shape
        // the review named - a bare subtraction wraps it to `2^64 - 608` ms on a
        // release build and panics inside the message on a debug one, where
        // `saturating_sub` reports the gate's own no-span.
        let backwards = vec![at(17228, 138.0436), at(16620, 137.2639)];
        let (span, step) = band_pair(&backwards).expect("a band of two samples carries a pair");
        assert_eq!(
            span, 0,
            "a pair whose stamps run backwards carries a span of {span} ms, so the \
             subtraction wrapped and the sentence reports an interval no run was ever \
             quiet for"
        );
        assert!(
            (step - 0.7797).abs() < 1.0e-4,
            "the backwards pair measures {step} m and not the 0.7797 m the same two \
             positions measure in order, so the step is read off one sample and not \
             off the pair"
        );

        // One sample and none: no pair, and each sentence spells the case out.
        assert_eq!(
            band_pair(&walking[..1]),
            None,
            "a single sample carried a pair, so the sentences' one-sample arm is \
             unreachable"
        );
        assert_eq!(band_pair(&[]), None, "an empty band carried a pair");

        // And the agreement the two reads have to have, taken off the verdict itself
        // and not off the bound: the gate reads that same backwards pair as carrying
        // no interval and answers the quiet form, so the `0 ms` a sentence carries is
        // the gate's own no-span and not a span of another kind the two reads could
        // have disagreed about.
        match settle_verdict(&backwards, Duration::from_millis(SETTLE_SILENCE_MS * 2)) {
            Some(Settle::Quiet { at_ms, .. }) => assert_eq!(
                at_ms, 16620,
                "the quiet form names the sample the band holds last, which on a \
                 backwards band is the earlier stamp and not the later one"
            ),
            other => panic!(
                "the backwards pair under a silent clock read {other:?} and not the \
                 quiet form, so the gate took a pair whose stamps do not increase as an \
                 interval and the sentence's `0 ms` is not its no-span"
            ),
        }
    }

    /// Both refusal sentences ask [`band_pair`] for the pair, and the indexed form
    /// is gone from the production half.
    ///
    /// [`band_pair`] is pure and the test above drives it, but what has to be
    /// witnessed is that the two production paths call it. [`approach_wall`] and
    /// [`place_and_walk`] each need a region, two sessions and a pose circuit, no
    /// test can call either, and the fault the first-pass review named sits in the
    /// message and not in the gate: the sentence took the band's last entry by
    /// index and subtracted the two stamps by hand while [`settle_verdict`] read
    /// that same pair with a guard, in the round that wrote both. Such a message
    /// compiles, passes every other test in this module, and panics inside the
    /// refusal it is writing on a debug build or prints a wrapped span on a release
    /// one. The counts are of the call in each function and of the absence of the
    /// form over the whole production half, so a third deadline message cannot join
    /// without the same read.
    #[test]
    fn the_two_refusal_sentences_read_the_pair_through_one_function() {
        let source = include_str!("physics_course.rs");
        let (production, _) = source
            .split_once("#[cfg(test)]\nmod tests {")
            .expect("the test module this file is split at");
        let half = squashed(production);
        let approach = squashed(function_source(
            production,
            "async fn approach_wall(",
            "world::teleport_to_looking_at(",
        ));
        let leg = squashed(function_source(
            production,
            "async fn place_and_walk(",
            "for index in 0..steps",
        ));
        for (name, text) in [
            ("approach_wall", approach.as_str()),
            ("place_and_walk", leg.as_str()),
        ] {
            assert_eq!(
                text.matches("band_pair(&band)").count(),
                1,
                "`{name}` asks for the band's pair {} times and not once, so the \
                 sentence its deadline reports is not the pair the gate reads",
                text.matches("band_pair(&band)").count()
            );
        }
        // And the indexed form is gone, not only from the two messages: a third
        // place reading a band's tail by index is a third read of the stamps, and
        // the guard that had to justify that index would have to be argued there
        // again.
        assert_eq!(
            half.matches("band[band.len()-1]").count(),
            0,
            "the production half indexes a band's last entry {} times, so its tail is \
             read off an index and not off [`band_pair`]",
            half.matches("band[band.len()-1]").count()
        );
        // The gate's own read is the one the sentences now agree with, and it is
        // still a checked subtraction and not the `-` this removed.
        let gate = squashed(function_source(
            production,
            "fn settle_verdict(",
            "SETTLE_SILENCE_MS",
        ));
        assert_eq!(
            gate.matches("last.0.checked_sub(previous.0)").count(),
            1,
            "`settle_verdict` guards the stamp subtraction {} times and not once, so \
             the pair the sentence reports and the pair the verdict is taken on are \
             no longer the same read",
            gate.matches("last.0.checked_sub(previous.0)").count()
        );
    }

    /// The ramp rests on the ground it climbs from, at the centre height its own
    /// box and tilt put there and not at a number that was written down once.
    ///
    /// `the_ramp_climbs_and_the_wall_stands_across_the_walk` measures the slope off
    /// the corners; this holds the centre height to the two terms that produce it, so
    /// a change to [`RAMP_PITCH`] or to the ramp's box reddens the constant instead
    /// of quietly leaving the ramp's low end a few centimetres under the platform.
    #[test]
    fn the_ramp_rests_on_the_ground_it_climbs_from() {
        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let origin = Vec3::new(128.0, 128.0, 26.06);
        let place = |piece: &Piece| landed(piece, origin, facing);
        let ramp = &COURSE[1];
        let tilt = (-ramp.pitch).to_radians();
        // Half the length times the sine of the tilt, plus half the thickness times
        // its cosine: the lowest corner of a tilted box sits that far below the
        // centre, and putting it on the ground is what the centre height is for.
        let half = ramp.size * 0.5;
        let below_centre = half.x * tilt.sin() + half.z * tilt.cos();
        assert!(
            (ramp.above - below_centre).abs() <= 1.0e-5,
            "the ramp's centre is {} m above the ground and its lowest corner is {} m \
             below its centre, so the corner is {} m off the ground",
            ramp.above,
            below_centre,
            ramp.above - below_centre
        );
        // And the term above really does describe the lowest of the eight corners: a
        // different corner - the far bottom one, or a top one - would give a different
        // height, and the ramp would be buried in the platform or floating over it.
        let ramp_corners = corners(ramp, place(ramp), facing);
        let lowest_corner = ramp_corners
            .iter()
            .map(|corner| corner.z)
            .fold(f32::MAX, f32::min);
        let ground = origin.z - ARRIVAL_ABOVE_GROUND;
        assert!(
            (lowest_corner - ground).abs() <= 1.0e-3,
            "the ramp's lowest corner is at {lowest_corner} m and the ground is at \
             {ground} m, so the ramp is {} m off the surface it climbs from",
            lowest_corner - ground
        );
        // The near bottom corner, which is the one the term names: it is the lowest of
        // the four at the near end and the four at the far end are higher by the
        // length's share of the tilt.
        let near_low = ramp_corners[0].z.min(ramp_corners[2].z);
        assert!(
            (near_low - lowest_corner).abs() <= 1.0e-6,
            "the ramp's lowest corner is at {lowest_corner} m and its near end's is at \
             {near_low} m, so the height above comes from a corner the tilt does not \
             put lowest"
        );
        assert!(
            ramp_corners[1].z > near_low + 1.0e-3,
            "the ramp's far bottom corner is at {} m against the near one's {near_low} m, \
             so the tilt runs the wrong way",
            ramp_corners[1].z
        );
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

    /// The script reads nothing off the server, and the packet says so.
    ///
    /// This is Q909's first fault. The old [`walk_course`] aimed each update at the
    /// position the region had last reported for the walker, so the two circuits'
    /// packets differed in a field and differed by however far each server had got:
    /// a server that answered less often was walked less far, and the run then
    /// reported a difference whose cause was the script and not the server.
    ///
    /// The test drives [`script_update`], the one function [`walk_course`] and
    /// [`approach_wall`] build every update they send from, over both scripts'
    /// indices and reads the packets back and not only the position: the control
    /// flags, the body rotation and the number of updates are the other things the
    /// first item names, and nothing asserted them before. The two scripts'
    /// boundaries are the interesting pair - the approach's stop carries no control
    /// at an index the walk's rule would hold forward at - so the approach's loop
    /// restates its own `want` below and both are compared against the packet and
    /// not against a value handed to it.
    ///
    /// The control flags are the one of the three where what is witnessed has to be
    /// said carefully. [`script_update`] chooses them from the index and takes no
    /// flags argument, so the literals below are the only statement of the rule
    /// outside the function both call sites go through, and they are compared
    /// against the packet and not against a value handed to it. An earlier form of
    /// this test passed the flags in and asserted them back out, which proved only
    /// that the argument came back and would have stayed green had [`walk_course`]
    /// changed what it sends.
    ///
    /// Two identities that differ in all three of
    /// their fields produce the same script fields, so none of those fields is read
    /// off the session either.
    ///
    /// What this test does not reach is [`walk_course`] and [`approach_wall`]
    /// themselves. Two things about them are not packets and no test that drives
    /// [`script_update`] can see them: whether each hands its own origin and the
    /// request's target to both call sites, and which `origin` their caller read.
    /// The first is witnessed by `the_production_half_aims_every_update_at_the_arrival`
    /// below, which reads this file's own source, because both need two live
    /// circuits and no region-free test can call them. The second is a fact about
    /// the spawn and is the subject of Q910's row. [docs/found/Q909.md](../../../../docs/found/Q909.md)
    /// records both and which of them is closed.
    #[test]
    fn the_script_advances_by_a_fixed_stride_and_off_nothing_else() {
        let origin = Vec3::new(128.0, 128.0, 26.06);
        let facing = Quat::from_rotation_arc(Vec3::X, Vec3::Y);
        let forward = world::horizontal_forward(facing);
        let left = Vec3::Z.cross(forward);
        let agent = Agent {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            circuit_code: 42,
        };
        // A second identity that differs in every field. The script's own fields
        // must not move when it does, or they are being read off the session and
        // not off the arrival.
        let other = Agent {
            agent_id: Uuid::from_u128(3),
            session_id: Uuid::from_u128(4),
            circuit_code: 99,
        };

        // The first update aims at the arrival itself, and not at somewhere the
        // region has to catch up to.
        let first = script_update(agent, origin, facing, 0, SCRIPT_STEPS);
        assert!(
            (first.agent_data.camera_center - origin).length() <= 1.0e-6,
            "the script's first update is at {:?}, not the arrival's {origin:?}",
            first.agent_data.camera_center
        );
        assert_eq!(
            first.agent_data.control_flags,
            world::CONTROL_AT_POS,
            "the script's first update does not carry the held-forward control flags"
        );
        assert_eq!(
            first.agent_data.body_rotation, facing,
            "the script's first update does not turn the body onto the arrival's facing"
        );
        assert_eq!(
            first.agent_data.head_rotation, facing,
            "the script's first update does not turn the head onto the arrival's facing"
        );

        let mut previous = first.agent_data.camera_center;
        for index in 1..=SCRIPT_STEPS {
            // Every update the script holds forward carries the flags, and the one
            // after them carries none. That is the whole of the stop update. The
            // rule is restated here rather than imported from the function under
            // test, so that what is compared below is two independent statements of
            // it and not one value twice.
            let want = if index == SCRIPT_STEPS {
                0u32
            } else {
                world::CONTROL_AT_POS
            };
            let here = script_update(agent, origin, facing, index, SCRIPT_STEPS);
            let position = here.agent_data.camera_center;
            let step = position - previous;
            assert!(
                (step - forward * SCRIPT_STRIDE).length() <= 1.0e-4,
                "update {index} moves {step:?}, which is not the {SCRIPT_STRIDE} m stride \
                 down the walk line"
            );
            // Nothing sideways and nothing vertical. The line is the walk line and the
            // stride is along it, so the field's z stays at the arrival's for every
            // update the script holds and a side cannot be walked up or down by it.
            assert!(
                step.dot(left).abs() <= 1.0e-4,
                "update {index} moves {step:?} sideways by {} m",
                step.dot(left)
            );
            assert!(
                step.z.abs() <= 1.0e-4,
                "update {index} moves {step:?} vertically by {} m",
                step.z
            );
            assert_eq!(
                here.agent_data.control_flags, want,
                "update {index} carries {} and not the {want} the rule gives",
                here.agent_data.control_flags
            );
            assert_eq!(
                here.agent_data.body_rotation, facing,
                "update {index} turns the body off the arrival's facing"
            );
            assert_eq!(
                here.agent_data.head_rotation, facing,
                "update {index} turns the head off the arrival's facing"
            );
            // And none of those fields belongs to the identity that sent it.
            let again = script_update(other, origin, facing, index, SCRIPT_STEPS);
            assert_eq!(
                again.agent_data.camera_center, position,
                "update {index}'s position moves with the agent"
            );
            assert_eq!(
                again.agent_data.body_rotation, facing,
                "update {index}'s body rotation moves with the agent"
            );
            assert_eq!(
                again.agent_data.control_flags, want,
                "update {index}'s control flags move with the agent"
            );
            previous = position;
        }

        // The script outlasts the course. The stop update is one stride past the last
        // held-forward one, and the last of those is past every piece, so a side that
        // stops early stopped at a piece and not at the end of the script.
        let last = scripted(origin, forward, SCRIPT_STEPS - 1);
        let stop = scripted(origin, forward, SCRIPT_STEPS);
        assert!(
            (stop - last - forward * SCRIPT_STRIDE).length() <= 1.0e-4,
            "the stop update is not one stride past the last: {last:?} to {stop:?}"
        );
        let reach = (stop - origin).dot(forward);
        let far_face = COURSE
            .iter()
            .map(|piece| piece.along + piece.size.x * 0.5)
            .fold(0.0, f32::max);
        assert!(
            reach >= far_face,
            "the script carries the field {reach} m down the walk line and the course \
             ends at {far_face} m, so the script is what limits how far a side gets"
        );

        // The wall's approach runs the same function over a second script with its
        // own boundary. The first update aims at the request's target, the stride
        // holds for every index below that boundary, and the stop carries no
        // control at the approach's boundary - which is below the walk's, so a
        // function that kept the walk's rule reddens the control assertion at the
        // approach's last index and the packet test's two witnesses stay two.
        let target = origin + forward * APPROACH_ALONG;
        let first = script_update(agent, target, facing, 0, APPROACH_STEPS);
        assert!(
            (first.agent_data.camera_center - target).length() <= 1.0e-6,
            "the approach's first update is at {:?}, not the request's target {target:?}",
            first.agent_data.camera_center
        );
        let mut previous = first.agent_data.camera_center;
        for index in 1..=APPROACH_STEPS {
            let want = if index == APPROACH_STEPS {
                0u32
            } else {
                world::CONTROL_AT_POS
            };
            let here = script_update(agent, target, facing, index, APPROACH_STEPS);
            let position = here.agent_data.camera_center;
            let step = position - previous;
            assert!(
                (step - forward * SCRIPT_STRIDE).length() <= 1.0e-4,
                "approach update {index} moves {step:?}, which is not the \
                 {SCRIPT_STRIDE} m stride down the walk line"
            );
            assert_eq!(
                here.agent_data.control_flags, want,
                "approach update {index} carries {} and not the {want} the rule gives",
                here.agent_data.control_flags
            );
            previous = position;
        }
        let last = scripted(target, forward, APPROACH_STEPS - 1);
        let stop = scripted(target, forward, APPROACH_STEPS);
        assert!(
            (stop - last - forward * SCRIPT_STRIDE).length() <= 1.0e-4,
            "the approach's stop is not one stride past its last: {last:?} to {stop:?}"
        );
    }

    /// The text of one top-level function of this file, its signature and its
    /// body.
    ///
    /// A source witness reads the file as text, so it has to say where one
    /// function ends and the next begins. This file is rustfmt's output and no
    /// line inside a body opens at column zero, so the first line that does
    /// closes the function it belongs to. The caller names a marker that has to
    /// lie inside the span, which turns a signature that stopped matching - a
    /// rename, a move, a second function of the same name - into a failure here
    /// rather than into a witness reading a span that is the wrong one.
    fn function_source<'a>(source: &'a str, signature: &str, marker: &str) -> &'a str {
        let start = source
            .find(signature)
            .unwrap_or_else(|| panic!("no `{signature}` in the source this witness reads"));
        let close = source[start..]
            .find("\n}\n")
            .unwrap_or_else(|| panic!("`{signature}` has no closing brace at column zero"));
        let span = &source[start..start + close + 3];
        assert!(
            span.contains(marker),
            "the span read for `{signature}` does not carry {marker}, so this \
             witness is reading a span that is not that function"
        );
        span
    }

    /// The same text with every run of whitespace taken out, so a count below is
    /// of the tokens and not of the layout: rustfmt is free to wrap a call over
    /// lines, and the claim is about the call and not about where its commas
    /// fall.
    fn squashed(text: &str) -> String {
        text.chars().filter(|c| !c.is_whitespace()).collect()
    }

    /// The production half builds every update in one place and aims it at the
    /// arrival - and, since the wall came back, the wall's approach aims its two
    /// at the request's target - and the file says so in a form a compiler reads.
    ///
    /// [`the_script_advances_by_a_fixed_stride_and_off_nothing_else`] drives
    /// [`script_update`] and proves the packet it builds reads nothing off the
    /// server. It cannot prove that [`walk_course`] and [`approach_wall`] hand
    /// that function the arrival's own origin and the request's target, and the
    /// fault Q909's first item repaired was exactly there: a `walk_course` that
    /// aimed each update at `walker.seen.own_position`, the position the region
    /// had last reported, so that the two servers were given different packets
    /// and differed by however far each had got. A test that drives the function
    /// they call stays green while they do that, so this is the repository's
    /// answer for a production path no test can call - the source-structure
    /// witness `xtask`'s `grid.rs` and `ferroan-region`'s `smtp.rs` use. The
    /// file reads its own source, splits it at this test module, and counts what
    /// the production half carries.
    ///
    /// Three deliberate mutations are the witness that it can fail, each run
    /// over the whole crate and reverted with the file's checksum read back.
    /// Each compiles, so a red test below is a witness and not a build error,
    /// and each reddens this test and no other: the count of builders answers 3
    /// against 1 with both call sites as the merge base wrote them, 1 against 0
    /// with `walker.seen.own_position.unwrap_or(origin)` put back into the loop's
    /// argument and the packet still built by `script_update`, and 2 against 1
    /// with a packet built inside `walk_course` and no report anywhere in the
    /// file. The first is the fault this row repaired, the second the fault in
    /// the one argument the review named, and the third the way back to the
    /// first; none of the three is a change to a packet either circuit sends.
    ///
    /// What the witness cannot see is named rather than left to be found. It
    /// reads text, so a rename of `walker`, of `origin` or of either argument
    /// reddens it for the right reason, and a change that keeps passing `origin`
    /// but computes that `origin` somewhere else does not redden it at all: the
    /// count is of the argument being the one the caller handed in, and where the
    /// caller read it is above this function. Which origin that is - the arrival
    /// its own `wait_arrival` took - stays the subject of Q910's row.
    #[test]
    fn the_production_half_aims_every_update_at_the_arrival() {
        let source = include_str!("physics_course.rs");
        let (production, _) = source
            .split_once("#[cfg(test)]\nmod tests {")
            .expect("the test module this file is split at");
        let walk = function_source(
            production,
            "async fn walk_course(",
            "for index in 0..SCRIPT_STEPS",
        );
        let approach = function_source(
            production,
            "async fn approach_wall(",
            "world::teleport_to_looking_at(",
        );
        let script = function_source(production, "fn script_update(", "world::agent_update(");
        let production = squashed(production);
        let walk = squashed(walk);
        let approach = squashed(approach);
        let script = squashed(script);

        // One builder of an agent update in the whole production half. The two
        // call sites used to build their own and had to agree on the position and
        // on the flags; a second builder is a second rule for what the course
        // sends, and the packet test above would then read a function the course
        // does not call.
        assert_eq!(
            production.matches("world::agent_update(").count(),
            1,
            "the production half of this file builds an agent update {} times and \
             not once, so what the course sends is decided in more than one place \
             and the packet test may be reading a builder the course never calls",
            production.matches("world::agent_update(").count()
        );
        // And the one is the one `script_update` holds, which is what puts it on
        // the path both call sites take.
        assert_eq!(
            script.matches("world::agent_update(").count(),
            1,
            "the one builder of an agent update is not inside `script_update`, so \
             `walk_course` sends something no packet test reads"
        );

        // The field the region reports. `own_position` is what the walker's own
        // avatar block writes, and reading it for the script is the fault Q909's
        // first item repaired: `walk_course` aimed each update at the position
        // the region had last reported for the walker. The count is over the
        // whole production half and not only over `walk_course`, so the read
        // cannot have moved to another function of the module instead.
        assert_eq!(
            production.matches("own_position").count(),
            0,
            "the production half reads `own_position`, the position the region \
             reported for the walker, so the course's input carries a server's \
             own answer again and the two sides are handed different packets. A \
             change that genuinely needs the region's report of the walker \
             belongs outside the course's input, and this witness has to be \
             narrowed to say so rather than left to fail on every run",
        );

        // Both updates the course sends are built here, from the arrival's own
        // `origin` and nothing the region said. A call site passing some other
        // position - the walker's own block, the watcher's view of it, a literal -
        // reddens the first count, and a third call site reddens it too.
        assert_eq!(
            walk.matches("script_update(walker.session.agent(),origin,facing,")
                .count(),
            2,
            "`walk_course` builds {} updates through `script_update` and not two, \
             or one of them is aimed at something other than the arrival's own \
             `origin`. The loop and the stop are the only two the course sends, \
             and a position the region reported reddens this count",
            walk.matches("script_update(walker.session.agent(),origin,facing,")
                .count()
        );
        // The stop is the point the script would have reached next and no other:
        // a stop naming some other point is a second input for the two sides to
        // interpret differently. The literal stops short of the closing paren,
        // because rustfmt is free to wrap the call and a wrapped call carries a
        // trailing comma the literal would have to know about; the loop's call
        // names `index` where the stop names `SCRIPT_STEPS`, so the prefix still
        // matches the stop alone.
        assert_eq!(
            walk.matches("script_update(walker.session.agent(),origin,facing,SCRIPT_STEPS")
                .count(),
            1,
            "the stop update is not the one `script_update` builds at the script's \
             last index, so the two sides can be handed a stop that names a point \
             the script never reached"
        );

        // The wall's approach holds the same discipline over its own two updates:
        // both aimed at the request's target and nothing the region answered -
        // not the landing it reported, not the walker's own block. A third call
        // site or one aimed elsewhere reddens this count the way the walk's does.
        assert_eq!(
            approach
                .matches("script_update(walker.session.agent(),target,facing,")
                .count(),
            2,
            "`approach_wall` builds {} updates through `script_update` and not two, \
             or one of them is aimed at something other than the request's own \
             `target` - the landing the region answered would be the input carrying \
             the region's answer back into the walk",
            approach
                .matches("script_update(walker.session.agent(),target,facing,")
                .count()
        );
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
        // Counted off `rez_order` and not written down here, so adding a prim to the
        // course cannot leave this test asserting the old count and passing while the
        // sentence a run prints says something else.
        let count = rez_order().len();
        let cleanup = format!("{count} of {count} deletes confirmed on both circuits");
        let no_legs = "";
        assert_eq!(verdict(Vec::new(), &cleanup, no_legs), Ok(()));
        let one = verdict(
            vec!["the walker did not travel 1 m forward".to_string()],
            &cleanup,
            no_legs,
        )
        .expect_err("one problem is a failure");
        assert!(
            one.contains(cleanup.as_str()),
            "the failure carries the cleanup: {one}"
        );
        assert!(one.contains("did not travel"), "{one}");
        let both = verdict(
            vec![
                "step at [1, 2, 3]: timed out".to_string(),
                "step-high at [4, 5, 6]: timed out".to_string(),
            ],
            &cleanup,
            no_legs,
        )
        .expect_err("two problems are a failure");
        assert!(
            both.contains("step at") && both.contains("step-high at"),
            "{both}"
        );
        assert!(
            both.contains(cleanup.as_str()),
            "both failures still carry it: {both}"
        );
        assert!(
            both.contains("; "),
            "every failure is reported and not only the first: {both}"
        );
        // And the legs ride it for the same reason. Their six sentences are facts
        // and not problems, so nothing else in the failure carries them, and a run
        // that lost them with the verdict would lose the only place the box, the
        // 0.4 m step and the fall are read from after the re-review's FIX 3.
        let legs = ", the box: the watcher stood on it; the fall: a drop of 1.4 m".to_string();
        let failed = verdict(
            vec!["the 0.4 m step control: never came to rest".to_string()],
            &cleanup,
            &legs,
        )
        .expect_err("a leg failure is a failure");
        assert!(
            failed.contains("the box: the watcher stood on it"),
            "the legs ride the failure and are not dropped by it: {failed}"
        );
        assert!(
            failed.contains("a drop of 1.4 m") && failed.contains("never came to rest"),
            "the leg failure and the legs are both there: {failed}"
        );
        assert!(
            failed.contains(cleanup.as_str()),
            "all three parts ride it: {failed}"
        );
        // The empty case is the one a run whose course never got placed reports, and
        // it must not leave a bare separator behind.
        let empty = verdict(
            vec!["only 3 of the 8 course pieces were seen".to_string()],
            &cleanup,
            "",
        )
        .expect_err("a placement failure is a failure");
        assert!(
            !empty.contains(",)"),
            "no separator with nothing after it: {empty}"
        );
    }

    /// The walk speed the pin declares for a walking avatar, in metres per second:
    /// `AgentControlMidVel` 0.6 of the engine's 4.096 m/s unit (`ScenePresence.cs`
    /// 1142) scaled by `AvatarWalkSpeedFactor` 0.78125 (`JoltConfig.cs` 201-204),
    /// which is 1.92 m/s. Three literals and not the product, so the geometry test
    /// below carries the pin's own numbers and a reader can check the multiplication.
    const PIN_WALK_SPEED: f32 = 0.6 * 4.096 * 0.78125;
    /// The seconds one scripted update costs: two drives of 100 ms each, the pair
    /// every leg's walk is counted in.
    const UPDATE_SECS: f32 = 0.2;
    /// How far one scripted update carries the walker, in metres: the pin's declared
    /// walk speed over the time an update costs, 0.384 m.
    ///
    /// Not [`SCRIPT_STRIDE`], which is 0.25 and is the **camera field** the packet
    /// carries rather than the avatar's travel - what the viewer is told the walker
    /// moved, and not how far the walk speed puts it - and the two differ by half.
    /// [`LEG_STEPS`]'s own doc quotes the travel as 0.38 m and the field as 2.0 m
    /// separately for that reason, and the geometry test below holds the gaps the
    /// pieces leave against the travel and not against the field.
    const LEG_TRAVEL: f32 = PIN_WALK_SPEED * UPDATE_SECS;
    /// The tolerance the geometry test holds the half-metre gaps to. The targets are
    /// written to one decimal place and the faces are sums of halves, so a rounding
    /// of a millimetre is arithmetic and anything above it is a target that moved.
    const GAP_TOL: f32 = 1e-3;
    /// The frame the FIX 3 bands are read in: the origin at zero and the walk line
    /// along X, so [`down_of`] reads each sample's `down` straight back out and a
    /// test can say the metres it means rather than a position it chose.
    const BAND_ORIGIN: Vec3 = Vec3::ZERO;
    const BAND_FORWARD: Vec3 = Vec3::new(1.0, 0.0, 0.0);

    /// A piece's near and far face down the walk line: the pair [`judge_stood`] reads
    /// its far face off the piece it is handed, `every_leg_starts_short_of_its_piece_and_ends_past_it`
    /// reads the near one off the targets it holds, and [`wall_face`] reads `COURSE[3]`'s.
    fn faces(piece: &Piece) -> (f32, f32) {
        (
            piece.along - piece.size.x * 0.5,
            piece.along + piece.size.x * 0.5,
        )
    }

    /// A band in the form the three judges read: `(ms, down the walk line, height
    /// above [`PLATFORM`]'s top)`, in the frame [`BAND_ORIGIN`] and [`BAND_FORWARD`]
    /// set. The height is carried twice and not derived, because a band is what the
    /// watcher's view decoded to and the test is the source of it here.
    fn band(samples: &[(u64, f32, f32)]) -> Vec<(u64, Vec3, f32)> {
        samples
            .iter()
            .map(|(at_ms, down, height)| (*at_ms, Vec3::new(*down, 0.0, *height), *height))
            .collect()
    }

    /// The stop every band below is read with. One settle for all three judges and
    /// not a [`Settle::Still`] as well, because [`settle_text`] has a test of its
    /// own and the judges' sentences only carry it.
    fn settled() -> Settle {
        Settle::Quiet {
            at_ms: 900,
            quiet_ms: 400,
            hold: 0.0021,
        }
    }

    /// Every leg starts where its own script can meet the piece and ends past it.
    ///
    /// The six targets are numbers of their own and the pieces they are about are
    /// numbers in [`COURSE`], and nothing but this test holds the two against each
    /// other: a target moved a metre would still walk, still land inside
    /// [`LAND_TOL`]'s band and still report a sentence, and would report it about a
    /// different piece. Three claims per leg, and they are the reason the gaps
    /// [`LEG_STEPS`]'s doc sets out are what they are - the target is half a metre
    /// short of the face its leg is about, so the piece is met by the leg's own
    /// script and not handed to the walker by the landing; the walk ends past that
    /// face, so "onto and off" is two halves and not a step up from the same place;
    /// and it ends short of whatever stands east, so the box leg does not walk into
    /// the 0.4 m step and the box's control is not reporting a rise against it.
    ///
    /// [`SCRIPT_STRIDE`] would answer the third claim twice as well - 8 x 0.25 is
    /// 2.0 m and every end below still lands where it has to - which is why the
    /// walk is computed from [`LEG_TRAVEL`] and the two are not interchangeable
    /// here even though the geometry happens to survive the confusion.
    #[test]
    fn every_leg_starts_short_of_its_piece_and_ends_past_it() {
        let walk = LEG_STEPS as f32 * LEG_TRAVEL;
        assert!(
            (walk - 3.0).abs() <= 0.1,
            "`LEG_STEPS` updates carry {walk:.4} m at {} m/s over {} s and not the 3.0 m \
             the const's own doc says",
            PIN_WALK_SPEED,
            UPDATE_SECS
        );

        // The two legs that walk at a piece from a gap: the box and the 0.4 m step.
        // The fourth field is what stands east of the piece and the fifth names it,
        // and the two kinds differ: the box's east is another prim's near face, and
        // the step's is the platform's far edge, because the step's east is the
        // ground and not a piece.
        for (label, target, index, east_near, east) in [
            (
                "the box",
                BOX_ALONG,
                BOX,
                faces(&COURSE[STEP_04]).0,
                COURSE[STEP_04].name,
            ),
            (
                "the 0.4 m step",
                STEP_ALONG,
                STEP_04,
                PLATFORM.along + PLATFORM.size.x * 0.5,
                "the platform's far edge",
            ),
        ] {
            let piece = COURSE[index];
            let (near, far) = faces(&piece);
            let end = target + walk;
            let gap = near - target;
            assert!(
                (gap - 0.5).abs() <= GAP_TOL,
                "{label}: the target at {target:.2} m stands {gap:.4} m from the {}'s \
                 near face at {near:.2} m and not half a metre short of it, so the \
                 piece is met by the landing and not by the leg's own script",
                piece.name
            );
            assert!(
                end > far,
                "{label}: {LEG_STEPS} updates of {LEG_TRAVEL:.4} m from {target:.2} m end \
                 at {end:.4} m, short of the {}'s far face at {far:.2} m, so the leg \
                 steps up and never comes off",
                piece.name
            );
            assert!(
                end < east_near,
                "{label}: the leg ends at {end:.4} m, past {east} at {east_near:.2} m, so \
                 a control walking the same distance with the piece deleted walks into it \
                 and reports a rise against it"
            );
        }

        // The fall leg starts on the landing and not short of it - `FALL_ALONG` is
        // the landing's own centre and the one target of the six that is a surface -
        // so its claims are the two ends: off the far face and onto the platform,
        // and short of the box standing next.
        let landing = COURSE[4];
        let (landing_near, landing_far) = faces(&landing);
        let (box_near, _) = faces(&COURSE[BOX]);
        let end = FALL_ALONG + walk;
        assert!(
            end > landing_far,
            "the fall leg ends at {end:.4} m, on the landing's top and short of its far \
             face at {landing_far:.2} m, so the walker never leaves it and the band carries \
             no drop at all"
        );
        assert!(
            end < box_near,
            "the fall leg ends at {end:.4} m, past the box's near face at {box_near:.2} m, \
             so the walker lands against the box and the drop is measured onto a prim"
        );
        // The height the leg is put at is the landing's own top and not a number of
        // its own: `course_legs` reads it off `COURSE[4]` - the source witness below
        // requires that expression - and this holds the number it computes, since a
        // target at the arrival's own Z would be 1.4 m *below* the top and the region
        // would have to resolve it out of the prim.
        let top = landing.above + landing.size.z * 0.5;
        assert!(
            (top - 1.4).abs() <= GAP_TOL,
            "the landing's top is {top:.4} m and not the 1.40 m its own doc and \
             `judge_ground`'s drop are read against"
        );
        assert!(
            landing_near < FALL_ALONG && FALL_ALONG < landing_far,
            "the fall leg's target at {FALL_ALONG:.2} m is not on the landing's top, which \
             spans {landing_near:.2} to {landing_far:.2} m"
        );

        // The control leg's two faces. Its target is the gap [`APPROACH_ALONG`]'s own
        // doc sets, and its walk has to be long enough to pass both of them: the
        // wall's face, so the control is not stopped by the script running out, and
        // the landing's near face, whose 1.4 m rise is what holds it.
        let (wall_near, _) = wall_face();
        let (_, step_high_far) = faces(&COURSE[2]);
        let platform_far = PLATFORM.along + PLATFORM.size.x * 0.5;
        let end = APPROACH_ALONG + walk;
        assert!(
            step_high_far < APPROACH_ALONG && APPROACH_ALONG < wall_near,
            "the control's target at {APPROACH_ALONG:.2} m is not in the gap between the \
             high step's far face at {step_high_far:.2} m and the wall's near face at \
             {wall_near:.2} m"
        );
        assert!(
            end > wall_near,
            "the control's walk ends at {end:.4} m, short of the wall's face at \
             {wall_near:.2} m, so it never reaches the face and the control proves nothing \
             about the hold the approach reported"
        );
        assert!(
            end > landing_near,
            "the control's walk ends at {end:.4} m, short of the landing's near face at \
             {landing_near:.2} m, so the landing's rise is never met and `judge_control`'s \
             past-or-short clause has nothing to report"
        );
        assert!(
            end < platform_far,
            "the control's walk ends at {end:.4} m, past the platform's far edge at \
             {platform_far:.2} m, so the control walks off the ground the fall's bound is \
             read against"
        );
    }

    /// [`judge_stood`] reads a **rise** and not a height, and the box leg's two
    /// bands are the whole claim: the walker stands about 1.06 m above the
    /// platform's top on the flat ground and about 1.36 m on a 0.30 m box, and a
    /// judge that compared either number with the box's own top would call the flat
    /// ground a stand and the box a fall.
    ///
    /// The leg's band carries **two** samples short of the near face and not one, and
    /// the second is 0.24 m above the first, because that is the shape a
    /// live band has: the capsule meets the box's face before the centre does, so the
    /// samples just short of it are already carrying the climb. One sample short of the
    /// face cannot tell the two baselines apart, and the band below is the reason the
    /// judge reads its baseline off the farthest back sample and not off the highest
    /// short of the face - which is what it did on the first live pair, and what turned
    /// a 0.30 m stand into a rise of 0.0524 m on Ferroan and 0.0197 m on the C# server.
    ///
    /// The control band is the same walk with the box deleted, and it is the case
    /// that makes the predicate above a predicate: a judge that answered "stood" for
    /// any walk would answer it here too. The last band is one the watcher decoded
    /// badly - a NaN and an infinity - which is external input like the rest of a
    /// pose, and the sentence has to report nothing rather than measure a rise
    /// against a reading that satisfies no comparison.
    #[test]
    fn the_stood_judge_reads_a_rise_and_not_a_height() {
        let piece = COURSE[BOX];
        let (near, far) = faces(&piece);
        assert_eq!(
            (near, far),
            (17.0, 19.0),
            "the box's own faces, which the bands below are built against"
        );
        let settle = settled();

        // The leg: 1.06 m in on the flat, the capsule's own 0.24 m of the climb while
        // it meets the face at 16.8 m, 1.36 m at the top of the box, and back down past
        // its far face. Two of the four samples are short of the near face and the
        // second of them is not the baseline.
        let leg = band(&[
            (0, 16.0, 1.06),
            (1, 16.8, 1.30),
            (2, 17.5, 1.36),
            (3, 19.5, 1.00),
        ]);
        let lean = leg[1].2 - leg[0].2;
        assert!(
            leg[0].1.x < near && leg[1].1.x < near && leg[1].1.x > leg[0].1.x && lean > 0.2,
            "the band's two samples short of the near face at {near:.2} m have to be the \
             flat ground and the capsule's lean onto the box, the second further back down \
             the line and higher by {:.4} m",
            lean
        );
        let stood = judge_stood(&leg, BAND_ORIGIN, BAND_FORWARD, &piece, &settle);
        assert!(
            stood.contains("the watcher walked in on 1.0600 m above the platform's top"),
            "the baseline is the farthest back sample and not the highest one short of \
             the face, which 1.3000 m would be: {stood}"
        );
        assert!(
            stood.contains("saw the highest at 1.3600 m (2 ms, 17.5000 m down the walk line)"),
            "the height of the highest sample is reported with the place it was at: {stood}"
        );
        assert!(
            stood.contains("a rise of 0.3000 m against the box own 0.30 m"),
            "the rise is the difference of the two heights and not either of them, and a \
             band that measured it from the lean would report 0.0600 m and call the stand \
             a sight of it: {stood}"
        );
        assert!(stood.contains("so it stood on the box's top"), "{stood}");
        assert!(
            stood.contains("a sample past its far face at 19.00 m came back within the tolerance"),
            "{stood}"
        );

        // The control: every sample reads the flat ground's own height, so the rise
        // is nothing and the sentence says so.
        let control = judge_stood(
            &band(&[(0, 16.0, 1.06), (1, 17.5, 1.06), (2, 19.5, 1.00)]),
            BAND_ORIGIN,
            BAND_FORWARD,
            &piece,
            &settle,
        );
        assert!(
            control.contains("a rise of 0.0000 m") && control.contains("was seen but not stood"),
            "the deleted box leaves nothing to rise over: {control}"
        );

        // And a band with no finite reading in it reports nothing.
        let refused = judge_stood(
            &band(&[(0, 16.0, f32::NAN), (1, 17.5, f32::INFINITY)]),
            BAND_ORIGIN,
            BAND_FORWARD,
            &piece,
            &settle,
        );
        assert!(
            refused.contains("the band carried 2 samples and none of them a finite height or a finite distance down the walk line, so the leg reports nothing"),
            "{refused}"
        );
    }

    /// [`judge_ground`]'s two readings and the case that separates them. "Never
    /// below the ground" is a bound on a **minimum**, and a minimum is satisfied by
    /// a leg that never fell: put the walker on the platform and every sample reads
    /// the same height, the lowest is above the ground, and the sentence reports a
    /// fall of nothing. So the drop is read against the landing's own height as
    /// well and the sentence says which of the two it is.
    #[test]
    fn the_ground_judge_reads_a_drop_and_a_minimum() {
        let settle = settled();
        let judge = |samples: &[(u64, f32, f32)]| {
            judge_ground(&band(samples), BAND_ORIGIN, BAND_FORWARD, &settle)
        };

        // The leg: 2.46 m over the platform's top on the landing, 1.00 m on the
        // platform after the walk off its far face. The drop is 1.46 m against the
        // landing's own 1.40 m, inside the 0.10 m tolerance, and the lowest sample
        // is above the ground.
        let fell = judge(&[
            (0, 13.0, 2.46),
            (1, 14.0, 2.36),
            (2, 15.0, 1.06),
            (3, 16.0, 1.00),
        ]);
        assert!(
            fell.contains("the watcher saw the walker fall from 2.4600 m above the platform's top (0 ms) down to 1.0000 m (3 ms, 16.0000 m down the walk line)"),
            "{fell}"
        );
        assert!(
            fell.contains("a drop of 1.4600 m against the landing's own 1.40 m and a tolerance of 0.10 m, so the drop is within the landing's height"),
            "{fell}"
        );
        assert!(
            fell.contains("the lowest was not the platform's top by more than the 0.05 m the packet rounds Z by, so the walker never went below the ground"),
            "{fell}"
        );

        // Through the platform: the walker is 0.30 m under the platform's top, which
        // is under the arrival's ground, and the drop is 2.76 m. Both readings say
        // so and neither cancels the other.
        let through = judge(&[(0, 13.0, 2.46), (1, 14.0, -0.30)]);
        assert!(
            through.contains("a drop of 2.7600 m")
                && through.contains("outside the landing's height"),
            "{through}"
        );
        assert!(
            through.contains("the lowest was below the platform's top by more than the 0.05 m the packet rounds Z by, so the walker went below the ground"),
            "{through}"
        );

        // Never fell: the walker stood on the platform the whole band. The bound is
        // satisfied and the drop is nothing, which is why the drop is a second
        // reading and not only the first.
        let never = judge(&[(0, 13.0, 1.06), (1, 14.0, 1.06)]);
        assert!(
            never.contains("a drop of 0.0000 m")
                && never.contains("outside the landing's height")
                && never.contains("never went below the ground"),
            "{never}"
        );

        // And a band with no finite height reports nothing rather than a drop read
        // off a minimum that satisfies no comparison.
        let refused = judge(&[(0, 13.0, f32::NAN)]);
        assert!(
            refused.contains("the band carried 1 sample and none of them a finite height, so the fall reports nothing"),
            "{refused}"
        );
    }

    /// [`judge_control`]'s two faces, and the reason both are **reported** past or
    /// short and not asserted: short of the wall's face means the hold the approach
    /// reported was not the wall's, and past the landing's near face means the
    /// control climbed a 1.4 m rise the approach's walker never reached. Two
    /// findings, and a clause that asserted either would print the other one's word
    /// for whichever the control made.
    #[test]
    fn the_control_judge_reports_past_or_short_of_both_faces() {
        let (wall_near, _) = wall_face();
        let (landing_near, _) = faces(&COURSE[4]);
        // The two faces the three bands below are built against, and the three
        // distances straddle them: 9.5 m short of the wall's, 10.85 m between the
        // two faces, 13.5 m past both. A piece moved under either face turns one of
        // the three sentences below into another's, and this is where that shows.
        assert!(
            9.5 < wall_near && wall_near < 10.85 && 10.85 < landing_near && landing_near < 13.5,
            "the bands are not straddling the two faces: the wall's at {wall_near:.2} m \
             and the landing's near face at {landing_near:.2} m"
        );
        let settle = settled();
        let judge = |samples: &[(u64, f32, f32)]| {
            judge_control(&band(samples), BAND_ORIGIN, BAND_FORWARD, &settle)
        };

        // Held by the landing and past the wall's own face: the reading
        // `every_leg_starts_short_of_its_piece_and_ends_past_it` says the walk
        // reaches, and the one the approach's hold is compared against.
        let held = judge(&[(0, 9.0, 1.06), (1, 10.85, 1.06)]);
        assert!(
            held.contains("the watcher saw the walker 10.85 m down the walk line (1 ms), past the face the wall had presented at 10.35 m - so the control passed a face the approach's walker never did - and it came to rest short of the landing's near face at 11.50 m"),
            "{held}"
        );

        // Short of the wall's face: the approach's hold was not the wall's, and the
        // same clause has to say so at the landing's face as well.
        let short = judge(&[(0, 9.0, 1.06), (1, 9.5, 1.06)]);
        assert!(
            short.contains("9.5 m down the walk line (1 ms), short of the face the wall had presented at 10.35 m - so the control came back short, and the approach's hold was not the wall's"),
            "{short}"
        );

        // Past the landing's near face as well: the control climbed the rise, which
        // is a different finding and has to read differently from the one above.
        let climbed = judge(&[(0, 9.0, 1.06), (1, 13.5, 1.06)]);
        assert!(
            climbed.contains(
                "13.5 m down the walk line (1 ms), past the face the wall had presented at 10.35 m"
            ) && climbed.contains("it came to rest past the landing's near face at 11.50 m"),
            "{climbed}"
        );

        // And a band with no finite distance reports nothing. This one refuses on
        // the distance alone and not on the height, because the control reads no
        // height at all.
        let refused = judge(&[(0, f32::NAN, 1.06)]);
        assert!(
            refused.contains("the band carried 1 sample and none of them a finite distance down the walk line, so the control reports nothing"),
            "{refused}"
        );
    }

    /// The stop in words and the projection, both of which every leg's sentence
    /// carries. [`settle_text`] is the one function that spells the stop, so a leg
    /// that lost it would print six spellings of one fact or none at all, and
    /// [`down_of`] is the projection all three judges read their `down` through.
    #[test]
    fn the_stop_is_spelled_once_and_the_projection_reads_the_walk_line() {
        let still = settle_text(&Settle::Still {
            from_ms: 100,
            to_ms: 900,
            step: 0.0021,
            hold: 0.0312,
        });
        assert_eq!(
            still, "still over 800 ms with the last two samples 0.0021 m apart, at 0.0312 m",
            "the span is the two stamps and not the last one alone"
        );
        let quiet = settle_text(&Settle::Quiet {
            at_ms: 900,
            quiet_ms: 400,
            hold: 0.0021,
        });
        assert_eq!(
            quiet,
            "quiet 400 ms after the sample at 900 ms, at 0.0021 m"
        );

        assert_eq!(
            down_of(Vec3::new(12.0, 4.0, 0.5), BAND_ORIGIN, BAND_FORWARD),
            12.0
        );
        assert_eq!(
            down_of(
                Vec3::new(12.0, 4.0, 0.5),
                Vec3::new(2.0, 0.0, 0.0),
                BAND_FORWARD
            ),
            10.0,
            "the origin is the arrival's and not the world's, and the two differ by 2 m"
        );
        assert_eq!(
            down_of(
                Vec3::new(12.0, 4.0, 0.5),
                BAND_ORIGIN,
                Vec3::new(0.0, 1.0, 0.0)
            ),
            4.0,
            "the across axis, so a pose off the walk line does not read as down it"
        );
        assert_eq!(
            down_of(
                Vec3::new(12.0, 4.0, 0.5),
                BAND_ORIGIN,
                Vec3::new(0.0, 0.0, 1.0)
            ),
            0.0,
            "the Z term is dropped before the dot product, so a height is never a distance"
        );
    }

    /// [`place_and_walk`]'s band is the walk and the settling after it, and nothing
    /// the delete or the teleport put on the stream.
    ///
    /// The function needs a region, two sessions and a pose circuit, so no test can
    /// call it, and its ordering is witnessed the way `xtask`'s `grid.rs` and
    /// `ferroan-region`'s `smtp.rs` witness theirs: the file reads its own source,
    /// splits it at this test module, and counts what the production half carries.
    /// The ordering is the leg's whole claim. A cursor taken before the delete reads
    /// the delete's own blocks into the band; one taken after the landing is
    /// verified but before the teleport reads the teleport's samples; and one taken
    /// after the walk reads nothing the climb or the fall did, which leaves
    /// [`judge_stood`] a rise measured out of a height the piece is already holding -
    /// every sample past its near face, the baseline the farthest back is then - and
    /// leaves [`judge_ground`] a drop of nothing from a walker that has already landed.
    /// Both faults compile and both run.
    #[test]
    fn the_legs_band_is_taken_after_the_landing_and_before_the_walk() {
        let source = include_str!("physics_course.rs");
        let (production, _) = source
            .split_once("#[cfg(test)]\nmod tests {")
            .expect("the test module this file is split at");
        let leg = function_source(
            production,
            "async fn place_and_walk(",
            "for index in 0..steps",
        );
        let leg = squashed(leg);
        let at = |needle: &str| {
            leg.find(needle)
                .unwrap_or_else(|| panic!("no `{needle}` in the span this witness reads"))
        };

        // The order, and every line of it is a fault the witness has to catch on its
        // own: the delete and the teleport behind the cursor so their samples are not
        // in the band, the walk and the band's own read in front of it so the climb
        // and the fall are.
        let order = [
            ("the delete", at("delete_piece(")),
            ("the teleport request", at("world::teleport_to_looking_at(")),
            ("the landing the region answered", at("walker.seen.landed")),
            ("the LAND_TOL check", at("horizontal>LAND_TOL")),
            ("the cursor", at("peek_pose_samples")),
            ("the walk loop", at("forindexin0..steps")),
            (
                "the stop update",
                at("script_update(walker.session.agent(),target,facing,steps,steps)"),
            ),
            ("the band, read from the cursor", at("judged=cursor")),
        ];
        for window in order.windows(2) {
            let (before, at_before) = window[0];
            let (after, at_after) = window[1];
            assert!(
                at_before < at_after,
                "`{before}` at {at_before} and `{after}` at {at_after} are in the wrong \
                 order in `place_and_walk`'s span: the cursor has to sit after the landing \
                 is verified and before the first update, so everything above it is behind \
                 the band and everything below it is in front of it"
            );
        }

        // Two reads of the pose stream and not three: the cursor and the band. A
        // third is a band taken from somewhere else, which is how the delete's and
        // the teleport's samples get into it.
        assert_eq!(
            leg.matches("peek_pose_samples").count(),
            2,
            "`place_and_walk` reads the watcher's pose stream {} times and not twice",
            leg.matches("peek_pose_samples").count()
        );
        // Two updates and not three: the loop's and the stop's, both aimed at the
        // request's target. A third is an update the watcher never saw sent, and its
        // samples would be in the band with no input behind them.
        assert_eq!(
            leg.matches("script_update(").count(),
            2,
            "`place_and_walk` sends {} agent updates and not two",
            leg.matches("script_update(").count()
        );
        // One delete, and it is the leg's own: the cleanup at the end of the run is
        // `clear_course`'s and is not in this span.
        assert_eq!(
            leg.matches("delete_piece(").count(),
            1,
            "`place_and_walk` deletes {} pieces and not one, so a control deletes the same \
             prim twice or deletes two",
            leg.matches("delete_piece(").count()
        );
    }

    /// Six legs, four judges and three controls, all in one loop - the shape the
    /// dispatch brief asked for, "a case and a control for each verdict", and the
    /// numbers the brief's four verdicts are read against.
    ///
    /// [`course_legs`] needs the same two sessions and region as [`place_and_walk`]
    /// and reaches the same witness. What it holds is the shape and not the numbers:
    /// the six labels, that the three controls differ from their case by nothing but
    /// the [`delete_piece`] in front of them, that every leg walks [`LEG_STEPS`] and
    /// no other length, and that the landing's top is read off [`COURSE`] and not
    /// written down a second time - for the reason [`judge_control`] reads the
    /// landing's near face off it and [`wall_face`] reads the wall's off its own.
    #[test]
    fn the_six_legs_are_the_cases_the_brief_named_and_their_controls() {
        let source = include_str!("physics_course.rs");
        let (production, _) = source
            .split_once("#[cfg(test)]\nmod tests {")
            .expect("the test module this file is split at");
        let legs = function_source(production, "async fn course_legs(", "Judge::Fall");
        let legs = squashed(legs);

        // Four judges and the counts are of the calls and not of the enum's
        // variants: `judge_stood` reads two legs because the box and the 0.4 m step
        // are both a rise over a top, and the three controls are not a fourth judge
        // but the same three with a delete in front. A fifth judge - one that
        // compared two servers' numbers instead of reading a fact - would show here
        // first.
        assert_eq!(
            legs.matches("judge_control(").count(),
            1,
            "{}",
            legs.matches("judge_control(").count()
        );
        assert_eq!(
            legs.matches("judge_stood(").count(),
            2,
            "{}",
            legs.matches("judge_stood(").count()
        );
        assert_eq!(
            legs.matches("judge_ground(").count(),
            1,
            "{}",
            legs.matches("judge_ground(").count()
        );

        // Three controls, each the name of a piece that stands: the wall, the box and
        // the 0.4 m step. A fourth `Some(...)` is a case without its control.
        assert_eq!(
            legs.matches("Some(COURSE[").count(),
            3,
            "{}",
            legs.matches("Some(COURSE[").count()
        );
        assert_eq!(legs.matches("Some(COURSE[3].name)").count(), 1, "the wall");
        assert_eq!(legs.matches("Some(COURSE[BOX].name)").count(), 1, "the box");
        assert_eq!(
            legs.matches("Some(COURSE[STEP_04].name)").count(),
            1,
            "the 0.4 m step"
        );

        // The six labels, the brief's cases and controls and in the order they run:
        // the wall-less control first, because the wall is the piece the approach had
        // just met and taking it away later would leave the box and the step legs
        // walking past a hole in a course the earlier legs had measured.
        for label in [
            "the wall-less control",
            "the box",
            "the box control",
            "the 0.4 m step",
            "the 0.4 m step control",
            "the fall",
        ] {
            // The needle is squashed along with the text, because `squashed` takes
            // every whitespace character out and the spaces inside a string literal
            // are whitespace characters. The quotes go with them and still
            // separate the six: `"the box"` and `"the box control"` squash to
            // `"thebox"` and `"theboxcontrol"`, and neither contains the other's
            // closing quote.
            let needle = format!("\"{}\"", squashed(label));
            assert_eq!(
                legs.matches(&needle).count(),
                1,
                "the leg `{label}` is not named once in `course_legs`"
            );
        }

        // One walk, one length and the four targets the const block sets: the
        // approach's own gap, one for each piece and one for the surface.
        assert_eq!(
            legs.matches("place_and_walk(").count(),
            1,
            "{}",
            legs.matches("place_and_walk(").count()
        );
        assert_eq!(
            legs.matches("LEG_STEPS").count(),
            1,
            "{}",
            legs.matches("LEG_STEPS").count()
        );
        assert_eq!(
            legs.matches("APPROACH_ALONG").count(),
            1,
            "{}",
            legs.matches("APPROACH_ALONG").count()
        );
        assert_eq!(
            legs.matches("BOX_ALONG").count(),
            2,
            "{}",
            legs.matches("BOX_ALONG").count()
        );
        assert_eq!(
            legs.matches("STEP_ALONG").count(),
            2,
            "{}",
            legs.matches("STEP_ALONG").count()
        );
        assert_eq!(
            legs.matches("FALL_ALONG").count(),
            1,
            "{}",
            legs.matches("FALL_ALONG").count()
        );

        // The landing's top is read off `COURSE` and the fall leg's target is that
        // top plus the arrival's own height, so a landing moved along the line or
        // thickened takes its leg with it.
        assert_eq!(
            legs.matches("COURSE[4].above+COURSE[4].size.z*0.5").count(),
            1,
            "{}",
            legs.matches("COURSE[4].above+COURSE[4].size.z*0.5").count()
        );
        assert_eq!(
            legs.matches("on_landing.z+=landing_top").count(),
            1,
            "the fall leg's target is raised by the landing's own top and not by a number \
             of its own"
        );

        // A failure and a sentence are two lists and not one `Result`, which is the
        // brief's "judge by facts and not by equal numbers": a leg a piece refused
        // decided a fact and the run passes with it in the report, and a leg that
        // never came to rest made a failure and the run still wrote its file and
        // still cleaned up whatever it said.
        assert_eq!(
            legs.matches("problems.push(format!(").count(),
            1,
            "{}",
            legs.matches("problems.push(format!(").count()
        );
        assert_eq!(
            legs.matches("sentences.push(format!(").count(),
            1,
            "{}",
            legs.matches("sentences.push(format!(").count()
        );
    }
}
