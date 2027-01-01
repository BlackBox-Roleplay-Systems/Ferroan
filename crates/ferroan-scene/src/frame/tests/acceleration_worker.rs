// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q465b's worker-backed half: the drained acceleration, on real Jolt bodies.
//!
//! `ScenePrimState.acceleration` is the one field of that readout no recording
//! can carry. The script-oracle harness holds no physics module — every section
//! of `velocity-mass` stands a `NullPhysicsActor` in for one — so a recording of
//! `llGetAccel` would name a literal its own stand-in was given, which is what
//! `velocity_mass_worker` says about a Jolt mass and for the same
//! reason: copying one back would read Ferroan's answer at itself. What the
//! drain produces is a difference between two steps of a body that fell, and
//! only a body can show it.
//!
//! The pin already states the rules this file checks, in
//! `Tests/OpenSim.Region.PhysicsModules.Jolt.Tests/PrimAccelerationTests.cs`
//! (MPL-2.0, Copyright (c) 2026 Legion Builds), which is read and not copied:
//! `A_falling_prim_accelerates_down_and_a_resting_one_does_not` (29-59) drops a
//! box at z 60 over the ground the pin's own scene fills at 25 (`Ground = 25f`,
//! `MeshShapesTodayHelpers.cs` 30), reads its acceleration after six heartbeats
//! of its own `1f / 11f` (28) while it is still above 40, and asserts z between
//! -9.9 and -9.3 with |x| and |y| under 0.1 — "Gravity 9.8 less the 0.02 linear
//! damping's small share" (43) — then polls up to 400 heartbeats for it to land
//! and rest and asserts the acceleration is exactly `Vector3.Zero` and the box
//! under 26. `A_non_physical_prim_has_no_acceleration` (61-77) reads a falling
//! box's acceleration as not zero, clears its `IsPhysical`, steps once, and
//! asserts the zero.
//!
//! Both ranges are the pin's and they carry over because the two constants they
//! come from are the same on both sides: `jolt_config.rs` 185 defaults gravity
//! to `-9.80665` and 240 defaults `PrimLinearDamping` to `0.02`, the 9.8 and the
//! 0.02 the pin's own comment names. So the falling bound is not a figure this
//! file measured off Ferroan and dressed up; it is the pin's assertion against
//! the same two numbers, and a drain that answered a residue of the contact
//! solver, a velocity that had not been divided by the step, or a body that was
//! not falling at all reddens it.
//!
//! The resting half is the stronger of the two and the one the row names, and it
//! is exact rather than ranged: `StepAcceleration`'s `wentToSleep` arm and its
//! `0.01` snap both answer `Vector3.Zero`, so a prim that has come to rest on
//! the ground answers the same zero the pin's test asserts and a prim still
//! creeping answers a residue. A drain that walked only the active bodies could
//! not see the case at all — a body that slept this step is out of the active
//! list by the time the pass runs — which is why the
//! drain walk in `ferroan-physics` reaches every dynamic part and keeps its own
//! awake flag. Nothing in this item's battery removes that walk, so the claim is
//! the design's and not a test's.
//!
//! Every test in this file reads `Physics::scene_prim_state` directly rather
//! than a scene call, as `velocity_mass_worker` drives `Scene::scene_call`
//! directly rather than a frame: a frame's own heartbeat would land between a
//! step and the read that checks it. Q934 adds the handler — `llGetAccel` at
//! binding 46501, in `frame/scene_acceleration.rs` — and its tests are in
//! `frame/tests/scene_acceleration.rs`, which drives the call and not the
//! worker; this file stays the witness for the figure under it, because a
//! handler test that also had to be right about the drain would not say which
//! of the two reddened.
//!
//! Q934 (P4.G8.2b's review of Q465b, `codex-review-auto-20261229-215801.md`
//! FIXES 3-5) found three defects in that figure and this file now carries one
//! test for each. All three reproduce the reviewer's measurements exactly on
//! the tree Q465b landed and all three redden it: the push test answers
//! `-0.19972801` in x where the pin's quotient of the same two measured
//! velocities is `+109.8168`, the write test answers `+449.80005` where the
//! quotient is `-0.19994259`, and the delink test answers `-243.78223` where it
//! is `-9.699383`. The fourth is the guard on the first's fix and holds on both
//! trees, which its own doc says.
//!
//! What each test witnesses, and what a mutation of the drain would cost it:
//!
//! - `a_falling_prim_accelerates_down_and_a_resting_one_does_not`: the pin's
//!   own two assertions on one body. A drain that never ran, that answered the
//!   velocity instead of its difference, that divided by the solver's sub-step
//!   slice instead of the step the solve covered — the error this file's first
//!   run measured, at twice the acceleration — or that never kept the previous
//!   velocity reddens it. **The sleep zeroing is not witnessed here.** A body
//!   that has landed is already inside both of the pin's snaps, its velocity under
//!   `0.005` and its difference under `0.01`, so dropping the `wentToSleep` arm
//!   leaves all four green; that arm is the pin's, it is kept, and the body it
//!   serves — one put to sleep while still moving — is no test's here.
//! - `a_non_physical_prim_has_no_acceleration`: the `IsPhysical` arm of the
//!   actor's getter (`JoltPrim.cs` 1989-1991) and the zero its setter writes
//!   on the way out (1387) — a part with no body answers the zero its field
//!   starts at. **It does not witness the drain's own filter.** A static
//!   body's velocity is the zero this same test asserts, so its difference is
//!   zero and both of the pin's snaps take it there: a drain that walked
//!   every body answers the same `[0.0; 3]`, and dropping
//!   `drain_accelerations`'s `held.weld.is_none()` leaves all four green.
//!   What that filter is for is a **kinematic** body: a part with no
//!   `dynamics` and the physics flag set gets one (`kinematic: prim.physical`,
//!   and "Without `dynamics` the body is kinematic" in `native.rs`), Jolt
//!   moves it (`StepKinematics`, `JoltScene.cs` 260-273), and the pin skips
//!   it the same way at `ApplyStepState`'s guards (682-683 and 706-707,
//!   Pin10). No test here drives a moving kinematic body, so that half is
//!   the design's and not a test's.
//! - `a_toggle_to_non_physical_zeroes_what_the_body_had_drained`: the same zero
//!   reached by the toggle rather than by placement, which is the recreate site
//!   carrying the actor's velocity across and restarting the acceleration. A
//!   drain that left the last figure standing across a toggle answers a
//!   acceleration for a part that has no body.
//! - `a_welded_child_answers_zero_while_its_root_falls`: a child welded into its
//!   root's compound has no body of its own and was never drained, so it answers
//!   the zero `ScenePrimState`'s welded arm carries — which is also what
//!   `llGetAccel`'s `group.RootPart != m_host` gate answers for it
//!   (`LSLSystemAPI.cs` 2128-2133). A drain that reached into the compound's
//!   parts reddens.
//!
//! The four Q934 tests and the mutation each one is the witness for. Their
//! expectations are the pin's own quotient — `StepAcceleration`'s
//! `(newVel - oldVel) / stepSeconds` (`JoltPrim.cs` 1226-1234, Pin10) applied to
//! two velocities the test measured — and not a figure read off a run, which is
//! the form the review's own verification names ("The expected numbers above
//! apply the pinned arithmetic to the measured velocities").
//!
//! - `a_force_applied_in_the_first_step_is_reported_over_the_whole_heartbeat`
//!   (FIX 3): the sample is the heartbeat's one and taken across all of it. A
//!   drain that samples per fixed step and keeps the last reddens it by a factor
//!   of 550, and the falling test above cannot see that — four steps of a 1/11 s
//!   heartbeat cover 0.978 of it, which moves a free fall from `-9.703695` to
//!   `-9.494384`, inside the pin's own band. The push is what makes the two
//!   figures differ by three orders of magnitude instead.
//! - `a_heartbeat_that_runs_no_step_keeps_the_earlier_report` (FIX 3's guard):
//!   `if (n == 0) return 1f;` (`JoltScene.cs` 3262-3263). It holds on the tree
//!   Q465b landed too, so it witnesses the new `steps > 0` condition around the
//!   drain in `advance` and nothing else.
//! - `a_velocity_a_script_writes_is_not_an_acceleration` (FIX 4): the write
//!   seeds the comparison velocity (`JoltPrim.cs` 1806 over 727). A drain that
//!   subtracts the pre-write velocity reddens it at `10 / (1/45)`, the impulse's
//!   own scale, 2250 times the figure it should answer.
//! - `a_child_taken_out_of_a_moving_object_starts_from_the_velocity_it_carries`
//!   (FIX 5): the delink seeds the new body's history from the velocity it
//!   inherited (`JoltPrim.cs` 2226 over 2235). A delink that starts it at zero
//!   reddens it at the inherited speed over one step, 25 times gravity.

use super::*;

/// The worker's step, the recording's heartbeat and the rate every other
/// physics replay in this folder steps at: 1/11 s. `Physics::start` takes it as
/// an `f32` and `Physics::heartbeat` as an `f64`, so the one figure is written
/// once and widened where it is used.
const ACCEL_STEP: f32 = 1.0 / 11.0;

/// The heartbeats the falling reading takes, as the pin's test does: six, by
/// which point the box is still well clear of the ground and moving.
const ACCEL_FALL_HEARTBEATS: u32 = 6;

/// The cap the pin's resting poll runs to (400), and the 5 m this file asks for
/// on both sides of a landing: of air before a reading means "still falling",
/// and of drop before one means "it has landed". The pin's own bounds are
/// heights over its ground — `Z > 40` falling and `Z < 26` resting against a
/// ground at 25 — and their slack belongs to its box, whose `AddPrimShape` size
/// argument is a full size halved at `JoltPrim.cs` 1333
/// (`SVector3 half = ToS(_size * 0.5f)`), so the 0.5 m cube it drops rests at
/// 25.25. This rig's is the one-metre box `box_group`'s own doc names, which
/// would rest at 25.5, so the heights are left out and the drop is named.
const ACCEL_REST_CAP: u32 = 400;
const ACCEL_LANDED_DROP: f32 = 5.0;

/// The pin's falling range and its sideways bound. Gravity `-9.80665` less the
/// `0.02` damping's share at the speed six heartbeats have reached, against the
/// pin's `-9.9` and `-9.3` and its `0.1`.
const ACCEL_FALL_FLOOR: f32 = -9.9;
const ACCEL_FALL_CEIL: f32 = -9.3;
const ACCEL_SIDEWAYS: f32 = 0.1;

/// The rig's part key, its child's and the owner both carry. Distinct from one
/// another so no lookup can answer for the wrong part, and in the family's own
/// `465x` block the way the parent's rig keys are.
const ACCEL_ROOT_UUID: u128 = 0x465b;
const ACCEL_CHILD_UUID: u128 = 0x465c;
const ACCEL_OWNER: u128 = 0x465d;

/// Where the rig's box stands: the parent's height, 14.5 m of air above the
/// terrain every rig here lays at 25.
const ACCEL_AT: [f32; 3] = [128.5, 64.5, 40.0];
const ACCEL_TERRAIN: f32 = 25.0;

/// The rig's box is the one-metre cube `box_group` builds, so its half-height is
/// the 0.5 m it stands on once it has landed. The NIT Q465b's review asks for is
/// this figure's: a landing bound measured from the terrain and the box's own
/// half-height rather than from the drop height, so a zero reading in midair
/// cannot satisfy the resting case.
const ACCEL_BOX_HALF: f32 = 0.5;

/// The metre the pin leaves over its own ground, read here on the box's **bottom
/// face** rather than its centre. `PrimAccelerationTests.cs` 55 asserts
/// `box.Position.Z < 26f` against a ground at 25 (`MeshShapesTodayHelpers.cs`
/// 30) for a half-metre box that rests at 25.25, so its slack is 0.75 m and its
/// bound the ground plus one. The rig's box is twice that size and rests at
/// 25.5, so the same metre over the same ground gives 26.0 on the bottom face
/// and the box lands half a metre inside it — a bound the geometry sets and not
/// one measured off a run, and one a box that came to rest in midair cannot
/// satisfy, which the drop-height bound this replaces could.
const ACCEL_LAND_SLACK: f32 = 1.0;

/// The horizontal push Q934's third finding is measured with, in metres per
/// second per unit mass: `add_scene_prim_force` with `push` false is the pin's
/// `AddForce` path (`scaled = force / last_time_step`, then a Jolt engine force
/// the next step consumes), so ten times the body's mass is a ten-metre-per-second
/// change of velocity, which is four orders of magnitude above the gravity the
/// same heartbeat produces and cannot be mistaken for it.
const ACCEL_PUSH: f32 = 10.0;

/// A heartbeat that runs exactly one fixed step: the shipped 45 Hz step rate
/// (`jolt_config.rs` 207) over 1/45 s, which is `SubstepAccumulator::advance`'s
/// one whole step with no remainder left. Findings 4 and 5 are measured on one
/// step so their divisor is the step's own rate and the pin's `StepAcceleration`
/// arithmetic is a single quotient rather than a sum over four.
const ACCEL_ONE_STEP: f64 = 1.0 / 45.0;

/// A heartbeat that runs no step at all. Six heartbeats of [`ACCEL_STEP`] at 45 Hz
/// take four steps each and leave `6/11 - 24/45 = 0.012121` s in the accumulator's
/// carry, and 0.005 s on top of it is `0.017121` s against a step of
/// `1/45 = 0.022222` s, so `SubstepAccumulator::advance` (`substep.rs`) floors to
/// zero whole steps and `JoltScene.cs` 3262-3263's `if (n == 0) return 1f;` is the
/// path this takes. The carry accumulates and is not reset by each heartbeat, which
/// is what makes the figure six times the one a single heartbeat leaves:
/// `fixtures/jolt/substeps.json`'s `epsilon_11hz` takes ten 1/11 s heartbeats at 45
/// Hz four steps and the eleventh five, the fifth step being the `10/495 = 0.020202`
/// s the first ten left behind, `1/495 = 0.002020` s each.
const ACCEL_NO_STEP: f64 = 0.005;

/// The tolerance on the pin's own quotient. [`ACCEL_STEP`] and the step rate are
/// both dyadic rationals of one another's denominators and the worker's
/// [`ferroan_physics`] drain and this file's arithmetic both run in `f32`, so the
/// two agree to the last bit or within one rounding of it; a hundredth of a
/// metre per second squared on a figure near 110 is one part in ten thousand and
/// an order of magnitude below every defect this file's four new tests exist to
/// redden, the smallest of which is off by 1%.
const ACCEL_FORM_TOL: f32 = 0.01;

/// A rig's worker, the scene that owns the placed parts, and the first root.
struct AccelRig {
    physics: Physics,
    scene: Scene,
    root: u32,
}

impl AccelRig {
    /// One part's whole state out of the worker, the readout every assertion
    /// below takes its figure from rather than recomputing.
    fn state(&self, local: u32) -> ferroan_physics::ScenePrimState {
        self.physics
            .scene_prim_state(local)
            .expect("the prim readout")
            .unwrap_or_else(|| panic!("the worker holds no state for the placed prim {local}"))
    }

    /// One part's drained acceleration, what `llGetAccel` will answer.
    fn acceleration(&self, local: u32) -> [f32; 3] {
        self.state(local).acceleration
    }

    /// One heartbeat, as every other physics replay in this folder runs one.
    fn beat(&self) {
        self.physics
            .heartbeat(f64::from(ACCEL_STEP))
            .expect("the heartbeat");
    }

    /// One heartbeat of `seconds`, the form [`Self::beat`] takes for its one
    /// figure. The two the Q934 tests need are below and above a step, and a
    /// heartbeat that runs neither is the path `JoltScene.cs` 3262-3263 returns
    /// on before it reports anything.
    fn beat_for(&self, seconds: f64) {
        self.physics.heartbeat(seconds).expect("the heartbeat");
    }

    /// The linkset's child: the second local id the group holds, root first, as
    /// `velocity_mass_worker`'s rig takes it.
    fn child(&self) -> u32 {
        self.scene
            .objects
            .group_locals(self.root)
            .and_then(|locals| locals.get(1).copied())
            .expect("the linkset holds a child")
    }

    /// The pin's resting poll: step until the acceleration is the zero, with
    /// the pin's own cap, and answer how many steps it took and where the box
    /// came to rest.
    fn rest(&self, local: u32) -> (u32, [f32; 3]) {
        for taken in 0..ACCEL_REST_CAP {
            self.beat();
            if self.acceleration(local) == [0.0; 3] {
                return (taken + 1, self.state(local).position);
            }
        }
        panic!(
            "the prim did not come to rest in {ACCEL_REST_CAP} heartbeats: acceleration {:?} at {:?}",
            self.acceleration(local),
            self.state(local).position
        )
    }
}

/// A rig of `groups`, placed in a real worker: the culling settings every object
/// test uses with the interest list off, the terrain the falling body drops onto,
/// and `sync_prim_bodies`' whole-scene pass, which is the placement the region's
/// first frame runs. The same rig `velocity_mass_worker` builds.
fn accel_rig(groups: Vec<crate::ObjectGroup>) -> AccelRig {
    let config = default_jolt_config().expect("the Jolt config parses");
    let physics = Physics::start(&config, ACCEL_STEP).expect("the worker starts");
    let cells = REGION_SIZE[0] as usize * REGION_SIZE[1] as usize;
    physics
        .set_scene_terrain(&vec![ACCEL_TERRAIN; cells])
        .expect("the terrain");
    let mut scene = object_scene(
        groups,
        crate::culling::CullSettings {
            enabled: false,
            interval_ms: 5000.0,
            distance: 32.0,
            region_x: 256,
            region_y: 256,
            viewer_cache: true,
        },
    );
    sync_prim_bodies(&physics, &mut scene, true);
    let root = *scene
        .objects
        .physics_roots()
        .first()
        .expect("the placement admits no root");
    AccelRig {
        physics,
        scene,
        root,
    }
}

/// The rig's one part: a placed box in the air above the terrain, stood at the
/// identity and carrying the `Physics` flag when `physical` says so.
fn accel_group(physical: bool) -> crate::ObjectGroup {
    let mut group = box_group(ACCEL_ROOT_UUID, Uuid::from_u128(ACCEL_OWNER), ACCEL_AT);
    group.parts[0].rotation = [0.0, 0.0, 0.0, 1.0];
    group.parts[0].link_num = 1;
    if physical {
        group.parts[0].flags |= crate::prim_flags::PHYSICS;
    }
    group
}

/// A two-part linkset of placed boxes in the air, both physical, so the worker
/// welds the child into the root's compound and the child has no body of its own.
fn accel_linkset() -> crate::ObjectGroup {
    let mut group = accel_group(true);
    let mut child = box_group(ACCEL_CHILD_UUID, Uuid::from_u128(ACCEL_OWNER), ACCEL_AT);
    child.parts[0].link_num = 2;
    child.parts[0].rotation = [0.0, 0.0, 0.0, 1.0];
    child.parts[0].flags |= crate::prim_flags::PHYSICS;
    child.parts[0].offset = [2.0, 0.0, 0.0];
    group.parts.push(child.parts.remove(0));
    group
}

/// The pin's first test: a box in free fall answers gravity less the damping's
/// share and nothing sideways, and the same box once it has landed and slept
/// answers the exact zero.
#[test]
fn a_falling_prim_accelerates_down_and_a_resting_one_does_not() {
    let rig = accel_rig(vec![accel_group(true)]);
    for _ in 0..ACCEL_FALL_HEARTBEATS {
        rig.beat();
    }
    let falling = rig.acceleration(rig.root);
    let height = rig.state(rig.root).position[2];
    assert!(
        height > ACCEL_TERRAIN + ACCEL_LANDED_DROP,
        "the box is not in the air after {ACCEL_FALL_HEARTBEATS} heartbeats: z {height}"
    );
    assert!(
        falling[2] >= ACCEL_FALL_FLOOR && falling[2] <= ACCEL_FALL_CEIL,
        "a falling box accelerates {falling:?}, outside the pin's {} to {} in z",
        ACCEL_FALL_FLOOR,
        ACCEL_FALL_CEIL
    );
    assert!(
        falling[0].abs() < ACCEL_SIDEWAYS && falling[1].abs() < ACCEL_SIDEWAYS,
        "a box in free fall has sideways acceleration {falling:?}"
    );

    let (taken, rest) = rig.rest(rig.root);
    // Q465b's review NIT: the pin checks the body actually reached the ground
    // (`PrimAccelerationTests.cs` 55, `Z < 26f` over a ground at 25) and this
    // bound used to be measured from the drop height instead, so a box that came
    // to rest 5 m below where it started — 10 m of air above the terrain — would
    // have satisfied it and a zero reading taken in midair would have passed the
    // resting case. The bound is now the terrain plus the pin's own metre, read
    // on the box's bottom face, which the rig's one-metre box lands half of.
    let bottom = rest[2] - ACCEL_BOX_HALF;
    assert!(
        bottom <= ACCEL_TERRAIN + ACCEL_LAND_SLACK,
        "the box did not land on the terrain at {ACCEL_TERRAIN}: its bottom face \
         is at {bottom} (centre z {}) after {taken} heartbeats",
        rest[2]
    );
    assert_eq!(
        rig.acceleration(rig.root),
        [0.0; 3],
        "a prim at rest answers a residue of the solver rather than the pin's zero"
    );
}

/// The pin's second test: a part that is not physical has no acceleration, while
/// the same part one step earlier in the air does. The zero here is the actor's
/// own — `weld` is `None` for a static part, so the drain never reaches it and
/// the field answers the zero it was created with.
#[test]
fn a_non_physical_prim_has_no_acceleration() {
    let rig = accel_rig(vec![accel_group(false)]);
    for _ in 0..ACCEL_FALL_HEARTBEATS {
        rig.beat();
    }
    assert_eq!(
        rig.acceleration(rig.root),
        [0.0; 3],
        "a static part answered an acceleration"
    );
    assert_eq!(
        rig.state(rig.root).velocity,
        [0.0; 3],
        "a static part's body moved, so the rig is not the one this test names"
    );

    // The same part made physical falls and answers the drain, which is what
    // makes the zero above the gate's and not the body's.
    let toggle = rig
        .physics
        .set_scene_prim_physical(rig.root, true, None)
        .expect("the toggle to physical");
    assert!(
        toggle.applied,
        "the toggle to physical did not run: {toggle:?}"
    );
    rig.beat();
    assert_ne!(
        rig.acceleration(rig.root),
        [0.0; 3],
        "a part made physical and stepped still answers no acceleration"
    );
}

/// The zero the actor's `IsPhysical` setter writes on the way out of physical
/// (`JoltPrim.cs` 1387), reached by toggling a falling part rather than by
/// placing one: the recreate carries the actor's velocity across and restarts
/// the drained acceleration, so the part answers no acceleration for its new
/// static body and not the figure its last dynamic step left.
#[test]
fn a_toggle_to_non_physical_zeroes_what_the_body_had_drained() {
    let rig = accel_rig(vec![accel_group(true)]);
    for _ in 0..ACCEL_FALL_HEARTBEATS {
        rig.beat();
    }
    assert_ne!(
        rig.acceleration(rig.root),
        [0.0; 3],
        "the part was not falling, so there is nothing for the toggle to zero"
    );
    let toggle = rig
        .physics
        .set_scene_prim_physical(rig.root, false, None)
        .expect("the toggle to non-physical");
    assert!(toggle.applied, "the toggle did not run: {toggle:?}");
    rig.beat();
    assert_eq!(
        rig.acceleration(rig.root),
        [0.0; 3],
        "a part toggled to non-physical still answers the acceleration its last dynamic step left"
    );
}

/// A welded child has no body of its own and was never drained, so it answers
/// the zero `ScenePrimState`'s welded arm carries while its root falls and
/// answers the drain. `llGetAccel` gates a child to `Vector3.Zero` before it
/// reaches either figure (`LSLSystemAPI.cs` 2131), and this is the figure the
/// gate would have answered for.
#[test]
fn a_welded_child_answers_zero_while_its_root_falls() {
    let rig = accel_rig(vec![accel_linkset()]);
    for _ in 0..ACCEL_FALL_HEARTBEATS {
        rig.beat();
    }
    let root = rig.state(rig.root);
    assert!(!root.welded, "the rig's root is not the part with a body");
    assert!(
        root.acceleration[2] >= ACCEL_FALL_FLOOR && root.acceleration[2] <= ACCEL_FALL_CEIL,
        "the linkset's root does not fall: {:?}",
        root.acceleration
    );
    let child = rig
        .scene
        .objects
        .group_parts(rig.root)
        .unwrap_or_else(|| panic!("the rig holds no linkset at {}", rig.root))
        .1
        .iter()
        .map(|part| part.local_id)
        .find(|local| *local != rig.root)
        .unwrap_or_else(|| panic!("the rig's group has no child"));
    let state = rig.state(child);
    assert!(
        state.welded,
        "the child was not welded into the root's compound"
    );
    assert_eq!(
        state.acceleration, [0.0; 3],
        "a welded child answered an acceleration it has no body to drain"
    );
}

/// Q934's third finding: the report is the heartbeat's one sample, taken over the
/// whole of it, and not the last fixed step's.
///
/// A box in free fall cannot show the difference. Four steps of one heartbeat
/// differ from the last step alone by the factor `(n * dt) / heartbeat`, 0.978 at
/// the shipped 45 Hz over a 1/11 s heartbeat, and a fall's acceleration moves by
/// that factor — `-9.703695` becomes `-9.494384` — which is inside the pin's own
/// -9.9 to -9.3 band, so the test above stays green either way and cannot be the
/// witness. A one-shot horizontal force applied in the heartbeat's **first** step
/// shows it: the body takes the whole change once and the three steps after it
/// carry it at speed, so the last step's own change is gravity alone while the
/// heartbeat's is the impulse plus gravity.
///
/// The pin collects the body state on the last step only
/// (`JoltScene.cs` 3288, `last ? _bodyBuf : Span<BodyState>.Empty`, Pin10) and
/// reports once with the heartbeat's own duration (3300, over `ApplyStepState`'s
/// `timeStep` at 3199), so `StepAcceleration` subtracts the velocity the
/// **previous heartbeat's** report left and divides by the heartbeat. `DrainCoversSeconds
/// = n * dt` one line above (3299) is the covered time and the pin keeps the two
/// apart: it is what `_arrivalStepped` accumulates (`JoltPrim.cs` 710) and what a
/// slow-step warning reads (998), never the divisor.
///
/// **This test reddens the tree Q465b landed.** Its drain ran inside `update`,
/// once per fixed step, and answered the last step's change over the last step's
/// slice: -0.19972801 m/s² in x on the same two measured velocities the pin's
/// arithmetic turns into +109.8168, a factor of 550.
#[test]
fn a_force_applied_in_the_first_step_is_reported_over_the_whole_heartbeat() {
    let rig = accel_rig(vec![accel_group(true)]);
    for _ in 0..ACCEL_FALL_HEARTBEATS {
        rig.beat();
    }
    let before = rig.state(rig.root);
    assert!(
        before.velocity[0].abs() < ACCEL_SIDEWAYS,
        "the box was already moving sideways before the push: {:?}",
        before.velocity
    );
    let mass = before.mass;
    assert!(
        mass > 0.0,
        "the rig's box has no mass for the push to act on: {mass}"
    );
    // `add_scene_prim_force` with `push` false is the pin's `AddForce` path:
    // `scaled = force / last_time_step` and then a Jolt engine force the next
    // step consumes, so it is a one-shot change of velocity and not the
    // sustained force `llApplyRotationalForce`'s sibling carries. It writes no
    // velocity of its own, which is what makes the quotient below the pin's and
    // not Q934's fourth finding.
    rig.physics
        .add_scene_prim_force(rig.root, [ACCEL_PUSH * mass, 0.0, 0.0], false)
        .expect("the push");
    rig.beat();
    let after = rig.state(rig.root);
    assert!(
        after.velocity[0] > ACCEL_PUSH - 1.0,
        "the push did not reach the body: x velocity {:?} after one heartbeat",
        after.velocity
    );
    let pin = (after.velocity[0] - before.velocity[0]) / ACCEL_STEP;
    assert!(
        (after.acceleration[0] - pin).abs() <= ACCEL_FORM_TOL,
        "the report is not the pin's quotient of the two measured velocities: \
         reported {:?} in x, where ({} - {}) / {} = {pin}",
        after.acceleration,
        after.velocity[0],
        before.velocity[0],
        ACCEL_STEP
    );
    // The z half of the same report, which gravity alone answers and which the
    // per-step drain also answered inside the pin's band: both figures are the
    // pin's quotient here and the x figure is the one that discriminates.
    let pin_z = (after.velocity[2] - before.velocity[2]) / ACCEL_STEP;
    assert!(
        (after.acceleration[2] - pin_z).abs() <= ACCEL_FORM_TOL,
        "the report's z is not the pin's quotient either: {:?} against {pin_z}",
        after.acceleration[2]
    );
}

/// The other half of Q934's third finding: a heartbeat that runs no step reports
/// nothing and leaves the earlier one standing.
///
/// `SimulateSubsteps` returns at `if (n == 0) return 1f;` (`JoltScene.cs`
/// 3262-3263, Pin10) before it fills a state buffer or calls `ReportStep`, so
/// the last report is the answer and a body that fell is still falling as far as
/// a script reading it is concerned.
///
/// This one **holds on the tree Q465b landed too** — its drain ran inside
/// `update`, which a zero-step heartbeat never calls — so it is not a test that
/// reddens today. It is the guard on the `steps > 0` condition Q934's fix added
/// around the drain in `advance`, and the reason the fix could move the sample
/// out of `update` without changing what a heartbeat that steps nothing answers.
#[test]
fn a_heartbeat_that_runs_no_step_keeps_the_earlier_report() {
    let rig = accel_rig(vec![accel_group(true)]);
    for _ in 0..ACCEL_FALL_HEARTBEATS {
        rig.beat();
    }
    let before = rig.state(rig.root);
    assert_ne!(
        before.acceleration, [0.0; 3],
        "the box had already come to rest, so there is no earlier report to keep"
    );
    rig.beat_for(ACCEL_NO_STEP);
    let after = rig.state(rig.root);
    assert_eq!(
        after.acceleration, before.acceleration,
        "a heartbeat that ran no step reported a new acceleration"
    );
    assert_eq!(
        after.velocity, before.velocity,
        "a heartbeat that ran no step moved the body"
    );
}

/// Q934's fourth finding: a velocity a script writes is the baseline the next
/// report subtracts from, and not a change of velocity the report counts.
///
/// `JoltPrim.Velocity`'s setter takes `_velocity = v` (`JoltPrim.cs` 1806,
/// Pin10) ahead of the push to the body at 1807, and `ApplyStepState` reads that
/// field back as `StepAcceleration`'s `oldVel` at 727. `llSetVelocity` reaches
/// that setter through `SceneObjectPart.SetVelocity` (2241-2263) and
/// `set_scene_prim_linear` is Ferroan's path to it, so writing ten metres per
/// second and stepping once at the shipped rate moves the body to 9.995557 and
/// the pin's quotient of the two is -0.1999 — gravity less the damping's share of
/// one step, the same figure a box in free fall answers.
///
/// **This test reddens the tree Q465b landed.** Its write left the comparison
/// velocity at the pre-write zero, so the write itself became the change:
/// +449.8001 m/s², which is `10 / (1/45)` and the impulse's own scale rather
/// than anything the body did.
#[test]
fn a_velocity_a_script_writes_is_not_an_acceleration() {
    let rig = accel_rig(vec![accel_group(true)]);
    let placed = rig.state(rig.root);
    assert_eq!(
        placed.velocity, [0.0; 3],
        "the rig's box was already moving, so the write is not the only change"
    );
    let written = [10.0_f32, 0.0, 0.0];
    assert!(
        rig.physics
            .set_scene_prim_linear(rig.root, written)
            .expect("the write"),
        "the write was refused, so the body never carried it"
    );
    rig.beat_for(ACCEL_ONE_STEP);
    let after = rig.state(rig.root);
    assert!(
        after.velocity[0] > ACCEL_PUSH - 1.0,
        "the written velocity did not reach the body: {:?}",
        after.velocity
    );
    // `StepAcceleration`'s `oldVel` is the velocity the prim's own field held
    // before the step, which is the figure the setter wrote and not the one the
    // body happened to have.
    let pin = (after.velocity[0] - written[0]) / (ACCEL_ONE_STEP as f32);
    assert!(
        (after.acceleration[0] - pin).abs() <= ACCEL_FORM_TOL,
        "a written velocity was counted as an acceleration: reported {:?} in x, \
         where ({} - {}) / {} = {pin}",
        after.acceleration,
        after.velocity[0],
        written[0],
        (ACCEL_ONE_STEP as f32)
    );
    // The z half is the free fall's own quotient, and the two together are the
    // whole report: x carries the write's residue and z carries gravity. The
    // baseline is the placed velocity the assertion above fixed at zero.
    let pin_z = (after.velocity[2] - placed.velocity[2]) / (ACCEL_ONE_STEP as f32);
    assert!(
        (after.acceleration[2] - pin_z).abs() <= ACCEL_FORM_TOL,
        "the report's z is not the pin's quotient either: {:?} against {pin_z}",
        after.acceleration[2]
    );
}

/// Q934's fifth finding: a child taken out of a moving object starts from the
/// velocity it carries.
///
/// `delink()` seeds `_velocity` with the root's velocity plus the cross product
/// of its spin and the child's offset from the root (`JoltPrim.cs` 2226, Pin10)
/// **before** `CreateBodyInternal()` recreates the independent body at 2235, so
/// the new body's first report subtracts the motion it inherited and not the
/// zero a fresh history starts at. A falling linkset's child inherits its
/// root's -5.201841 m/s, reaches -5.417383 m/s one step later, and the pin's
/// quotient of the two is -9.6994 — gravity again.
///
/// **This test reddens the tree Q465b landed.** Its delink seeded the new body's
/// velocity correctly and left the acceleration history at zero, so the
/// inheritance itself was counted: -243.7822 m/s², which is the inherited speed
/// over one step and twenty-five times gravity.
#[test]
fn a_child_taken_out_of_a_moving_object_starts_from_the_velocity_it_carries() {
    let rig = accel_rig(vec![accel_linkset()]);
    for _ in 0..ACCEL_FALL_HEARTBEATS {
        rig.beat();
    }
    let root = rig.state(rig.root);
    assert!(
        root.velocity[2] < -1.0,
        "the linkset was not falling, so the child carries nothing: {:?}",
        root.velocity
    );
    let child = rig.child();
    let welded = rig.state(child);
    assert!(
        welded.welded,
        "the child was not welded into the root's compound, so there is no delink"
    );
    // A welded child's own readout is the zero its weld record holds and not its
    // root's motion — `ScenePrimState`'s welded arm answers `child.part.linear`
    // — so what the child is about to inherit is the **root's** velocity and the
    // figure below is the one the delink takes from it.
    assert_eq!(
        welded.velocity, [0.0; 3],
        "the welded child already carried a velocity of its own"
    );
    assert!(
        rig.physics.delink_scene_prim(child).expect("the delink"),
        "the delink was refused, so the child never took its own body"
    );
    let carried = rig.state(child);
    assert!(
        !carried.welded,
        "the child is still welded after the delink: {:?}",
        carried
    );
    // `delink()` hands the child the root's velocity plus the cross product of
    // the root's spin and the offset (`JoltPrim.cs` 2226, Pin10). The rig's
    // linkset is stood at the identity and never spun, so the offset at 2 m
    // contributes nothing and the child carries the root's own fall — which is
    // the figure the report below must subtract from and not a zero.
    assert!(
        (carried.velocity[2] - root.velocity[2]).abs() <= ACCEL_FORM_TOL,
        "the delinked child did not carry the root's velocity: {:?} against {:?}",
        carried.velocity,
        root.velocity
    );
    rig.beat_for(ACCEL_ONE_STEP);
    let after = rig.state(child);
    let pin = (after.velocity[2] - carried.velocity[2]) / (ACCEL_ONE_STEP as f32);
    assert!(
        (after.acceleration[2] - pin).abs() <= ACCEL_FORM_TOL,
        "inherited motion was counted as a new acceleration: reported {:?} in z, \
         where ({} - {}) / {} = {pin}",
        after.acceleration,
        after.velocity[2],
        carried.velocity[2],
        (ACCEL_ONE_STEP as f32)
    );
}
