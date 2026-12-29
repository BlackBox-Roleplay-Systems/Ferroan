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
//! Every test reads `Physics::scene_prim_state` directly rather than a scene
//! call, as `velocity_mass_worker` drives `Scene::scene_call` directly
//! rather than a frame: there is no handler for this field yet — the binding,
//! the gates and the recording are the next part of the row — and a frame's own
//! heartbeat would land between a step and the read that checks it.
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
    assert!(
        rest[2] < ACCEL_AT[2] - ACCEL_LANDED_DROP,
        "the box did not land: z {} after {taken} heartbeats",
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
