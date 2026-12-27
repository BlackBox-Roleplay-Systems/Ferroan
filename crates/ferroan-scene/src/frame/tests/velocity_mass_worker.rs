// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q465's worker-backed half: the rules `fixtures/script-oracle/velocity-mass.txt`
//! cannot carry, because the pin's harness holds no physics body.
//!
//! The recording pins the pin's answers, and three of the row's readouts are
//! answers only a body can give. `SceneObjectPart.GetMass` is
//! `pa is null ? 0 : pa.Mass` (`SceneObjectPart.cs` 2712-2716) and the
//! oracle's stand-in is a `NullPhysicsActor`, whose `Mass` is `0f` and whose
//! `CenterOfMass` is `Vector3.Zero`; `MassScopeTests.cs`' `Weighted` does
//! override `Mass`, but with a literal the C# test invented, while Ferroan's
//! mass is Jolt's own for the part's shape and density (`OwnMass`,
//! `native.rs`, floored at `MIN_DYNAMIC_MASS`). A recording that named a Jolt
//! mass would be reading Ferroan's answer back at itself, so this file names
//! none: it puts a real body in a real worker and reads the handler's answers
//! off it.
//!
//! The same applies to the two writes. `llSetVelocity` and
//! `llSetAngularVelocity` are the row's only calls that *move* anything, and
//! the pin's harness cannot show a move — its stand-in stores the vector the
//! part's setter handed it and answers it back, which is a copy and not a
//! body. So the recording's `rest` section runs both writes where the pin
//! refuses them (`SceneObjectPart.cs` 2254-2257, 2279-2282) and Ferroan's
//! replay matches that refusal byte for byte, while the landing is proved
//! here, on a Jolt body that actually moves.
//!
//! Every test drives `Scene::scene_call` directly rather than a frame, as
//! `push_replay.rs`'s worker tests do: a frame's own physics heartbeat would
//! land between a write and the read that checks it, and gravity would then
//! answer for the write.
//!
//! What each test witnesses, and what a mutation of the handler would cost it:
//!
//! - `a_set_velocity_moves_a_placed_body`: the global ask reaches the body and
//!   the body travels under it. A handler that stored instead of writing the
//!   worker, or that never left its guards, fails.
//! - `a_local_frame_ask_turns_with_the_part`: `pVel *= GetWorldRotation()`
//!   (2259-2260) of the part the write was redirected to, which
//!   `llSetVelocity` makes the root (`LSLSystemAPI.cs` 2678) — the same ask
//!   through the local frame on a part stood at 180 degrees about z answers
//!   the negated vector. A handler that dropped the turn fails.
//! - `a_child_set_turns_by_the_root_not_by_the_caller`: the redirection's own
//!   turn, which a child stood at a rotation of its own makes visible.
//! - `a_set_angular_velocity_spins_a_placed_body`: the spin reaches the body
//!   and the body's orientation moves under it.
//! - `a_vehicle_root_answers_the_pins_void_and_stores_nothing`: the vehicle
//!   guard (2251-2252, 2276-2277) on a rig that is physical, so the guard is
//!   the only thing stopping the write. On a part that was not physical the
//!   guard behind it answers the void too and a handler that dropped this one
//!   stays green.
//! - `a_non_physical_part_answers_the_pins_void_and_stores_nothing`: the
//!   `pa == null || !pa.IsPhysical` guard (2254-2257, 2279-2282). Ferroan's
//!   guard has two halves — the worker's admission and the part's own
//!   `PrimFlags.Physics` bit — and this is the one place a handler that
//!   consulted only one of them can be told from the pin's single test.
//! - `a_non_finite_ask_is_stored_as_zero`: `Util.IsNanOrInfinity`
//!   (1064-1067, 1110-1113) replaces the value with `Vector3.Zero` rather
//!   than refusing the call, so the body ends at rest instead of at a value
//!   Ferroan's own seams would have refused — the linear one only `note()`s a
//!   refusal while the angular one reports `physics.prim-finite`.
//! - `the_mass_is_the_groups_and_a_hundred_times_it`: the three mass readouts
//!   and their relation, off a body whose mass is Jolt's.
//! - `a_key_argument_that_never_arrived_is_a_refusal`: the one arm of the row no
//!   body and no recording can reach, because the binding always carries the key
//!   and the pin's argument list always names one. It needs no worker; it is here
//!   because the rig is the harness that builds a `SceneCall`.
//! - `a_vector_argument_that_never_arrived_is_a_refusal`: the write side of
//!   that class of arm, the vector the binding's `args=vi` marker always
//!   drains. A handler that answered the pin's void instead would be
//!   indistinguishable in every readout, and one that stored before refusing
//!   fails on the cache.
//! - `a_gone_host_answers_a_failure_on_no_part`: the row's gone host on both
//!   of `scene_owner_local`'s arms, and the refusal's other half — a handler
//!   that fell back to the rig's own root would store the write and still
//!   answer a failure.
//! - `a_child_reads_the_whole_group_and_the_root_s_spin`: the scope rule
//!   `MassScopeTests.cs` pins at the harness, on a real linkset.
//! - `the_center_of_mass_is_the_workers_own_while_the_root_is_physical`:
//!   `SceneObjectGroup.GetCenterOfMass`'s "physics knows better" branch, on a
//!   linkset whose child answers a centre of its own — the one rig here on which
//!   deleting the branch answers a different number, a single part's walk being
//!   that part's centre to within the division's rounding.
//! - `the_computed_centre_answers_the_part_and_zero_without_a_worker`: the
//!   walk's own branch and its zero-total divisor guard.
//! - `a_worker_that_cannot_be_asked_kills_every_read_and_no_worker_does_not`:
//!   the worker's two silences on all five reads, driven by `Physics::stop` —
//!   a refusal kills the call, an absent worker answers the pin's own arm. A
//!   handler that swallowed the refusal and fell back to the cache or to zero
//!   fails, which is what `Scene::motion`'s and `scene_get_object_mass`'s did
//!   before they propagated. The absent worker's two motion answers are seeded
//!   to different vectors first, so the velocity field cannot stand in for the
//!   spin field on the omega half.

use super::*;

use ferroan_scripting::SceneArgs;

/// The worker's step, as the falling-body test's and the push rig's are: the
/// recording's heartbeat, 1/11 s, not the frame's. `Physics::start` takes it as
/// an `f32` and `Physics::heartbeat` as an `f64`, so the one figure is written
/// once and widened where it is used.
const VELOCITY_MASS_STEP: f32 = 1.0 / 11.0;

/// The placed root's part key, which `llGetObjectMass` is asked with.
/// `box_group`'s first argument is the part's own UUID and its second the
/// owner's, so the key the store answers `local_id_of_uuid` for is this one.
const VELOCITY_MASS_ROOT_UUID: u128 = 0x4650;

/// The child of the two-part linkset rig.
const VELOCITY_MASS_CHILD_UUID: u128 = 0x4651;

/// A part key no rig carries, as a `SceneOwner::Part` whose owner names no live
/// part. `local_id_of_uuid` answers `None` for it, which is the gone host's
/// realistic route: a region-start session whose part was deleted still holds
/// its own key.
const VELOCITY_MASS_GONE_UUID: u128 = 0x4652;

/// The owner every part of these rigs carries, distinct from both part keys so
/// no lookup can answer for the wrong one.
const VELOCITY_MASS_OWNER: u128 = 0x465f;

/// A key no part of any rig carries: `llGetObjectMass`'s absent-presence arm,
/// which is `sp == null` answering the zero (`LSLSystemAPI.cs` 2395) and not the
/// two presence arms behind it at 2397-2398.
const VELOCITY_MASS_ABSENT_KEY: &str = "00000000-0000-0000-0000-000000009999";

/// 180 degrees about z, XYZW as this crate orders quaternions: the turn that
/// makes the local frame's ask answer the negated vector with no rounding
/// entering it, which is the turn the oracle's set stands its part at.
const VELOCITY_MASS_TURN: [f32; 4] = [0.0, 0.0, 1.0, 0.0];

/// 90 degrees about z, XYZW: the child's own rotation, which the root's times
/// it is a turn no other reading of the pin produces.
const VELOCITY_MASS_QUARTER: [f32; 4] = [
    0.0,
    0.0,
    std::f32::consts::FRAC_1_SQRT_2,
    std::f32::consts::FRAC_1_SQRT_2,
];

/// A rig's worker, the scene that owns the placed parts, and the first root.
struct VelocityMassRig {
    physics: Physics,
    scene: Scene,
    root: u32,
}

impl VelocityMassRig {
    /// One part's whole state out of the worker, the readout every assertion
    /// below takes its figure from rather than recomputing.
    fn state(&self, local: u32) -> ferroan_physics::ScenePrimState {
        self.physics
            .scene_prim_state(local)
            .expect("the prim readout")
            .unwrap_or_else(|| panic!("the worker holds no state for the placed prim {local}"))
    }

    /// One part's motion, as the two getters answer it.
    fn motion(&self, local: u32) -> ([f32; 3], [f32; 3]) {
        let state = self.state(local);
        (state.velocity, state.angular)
    }

    /// One part's stored motion: the cache the worker-less read falls back to.
    fn stored(&self, local: u32) -> ([f32; 3], [f32; 3]) {
        let part = self
            .scene
            .objects
            .script_part(local)
            .unwrap_or_else(|| panic!("no live part carries local {local}"));
        (part.velocity, part.angular_velocity)
    }

    /// One scene call, answered on this rig's worker.
    fn ask(&mut self, call: &SceneCall) -> SceneAnswer {
        self.scene.scene_call(call, None, Some(&self.physics))
    }

    /// One write's scene call: the vector and the local flag the binding's
    /// `args=vi` marker names, from the part at `host`.
    fn set(&self, func: i32, host: u32, force: [f32; 3], local: i32) -> SceneCall {
        velocity_mass_call(func, host, force, local, &[])
    }

    /// One read's scene call, with the text arguments it takes.
    fn read(&self, func: i32, host: u32, texts: &[&str]) -> SceneCall {
        velocity_mass_call(func, host, [0.0; 3], 0, texts)
    }

    /// One write whose vector argument never arrived: [`Self::set`]'s call with
    /// the binding's `args=vi` marker's one vector drained. The pin's LSL
    /// signature always carries the vector
    /// (`llSetVelocity(Vector3 force, int local)`, `LSLSystemAPI.cs` 2675) and
    /// the shim's marker always drains one, so this is the shape no body and no
    /// recording produces and the one a broken binding would.
    fn set_without_vector(&self, func: i32, host: u32, local: i32) -> SceneCall {
        let mut call = self.set(func, host, [0.0; 3], local);
        call.args.vectors.clear();
        call
    }

    /// The linkset's child: the second local id the group holds, root first.
    fn child(&self) -> u32 {
        self.scene
            .objects
            .group_locals(self.root)
            .and_then(|locals| locals.get(1).copied())
            .expect("the linkset holds a child")
    }
}

/// One scene call over the binding's argument shape: `args=vi` for the two
/// writes and one key text for `llGetObjectMass`, the rest empty as the shim
/// leaves them.
fn velocity_mass_call(
    func: i32,
    host: u32,
    force: [f32; 3],
    local: i32,
    texts: &[&str],
) -> SceneCall {
    SceneCall {
        func,
        owner: SceneOwner::Local(u64::from(host)),
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: SceneArgs {
            texts: texts.iter().map(|text| text.as_bytes().to_vec()).collect(),
            ints: vec![local],
            floats: Vec::new(),
            vectors: vec![force],
            rotations: Vec::new(),
            lists: Vec::new(),
        },
    }
}

/// A rig of `groups`, placed in a real worker: the culling settings every
/// object test uses with the interest list off, the terrain the falling-body
/// test's and the push rig's stand on, and `sync_prim_bodies`' whole-scene
/// pass, which is the placement the region's first frame runs.
fn velocity_mass_rig(groups: Vec<crate::ObjectGroup>) -> VelocityMassRig {
    let config = default_jolt_config().expect("the Jolt config parses");
    let physics = Physics::start(&config, VELOCITY_MASS_STEP).expect("the worker starts");
    let cells = REGION_SIZE[0] as usize * REGION_SIZE[1] as usize;
    physics
        .set_scene_terrain(&vec![25.0; cells])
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
    VelocityMassRig {
        physics,
        scene,
        root,
    }
}

/// The rig's one part: a placed box at the falling-body test's height, stood
/// at `rotation` and carrying the `Physics` flag when `physical` says so.
fn velocity_mass_group(physical: bool, rotation: [f32; 4]) -> crate::ObjectGroup {
    let mut group = box_group(
        VELOCITY_MASS_ROOT_UUID,
        Uuid::from_u128(VELOCITY_MASS_OWNER),
        [128.5, 64.5, 40.0],
    );
    group.parts[0].rotation = rotation;
    group.parts[0].link_num = 1;
    if physical {
        group.parts[0].flags |= crate::prim_flags::PHYSICS;
    }
    group
}

/// The rig's part with a vehicle store of `kind` on it, physical, which is what
/// the write's vehicle guard reads. The store goes on the part's own record
/// rather than through [`crate::StoredScene::set_vehicle`]: that writes the
/// runtime overlay for a part that was never rezzed, and this handler reads
/// `script_part`, which consults the live runtime part and then the admitted
/// snapshot and not the overlay. A loaded group carries its store on the
/// record, which is the route this takes.
fn velocity_mass_group_vehicle(kind: i32) -> crate::ObjectGroup {
    let mut group = velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0]);
    group.parts[0].vehicle = Some(crate::vehicle::fresh(kind));
    group
}

/// A two-part linkset of placed boxes: the root at `root_at` and the child two
/// metres along the root's x, stood at `child_at`. Both carry the `Physics`
/// flag, so the worker welds the child into the root's compound and answers
/// its state as welded.
fn velocity_mass_linkset(root_at: [f32; 4], child_at: [f32; 4]) -> crate::ObjectGroup {
    let mut group = box_group(
        VELOCITY_MASS_ROOT_UUID,
        Uuid::from_u128(VELOCITY_MASS_OWNER),
        [128.5, 64.5, 40.0],
    );
    let mut child = box_group(
        VELOCITY_MASS_CHILD_UUID,
        Uuid::from_u128(VELOCITY_MASS_OWNER),
        [128.5, 64.5, 40.0],
    );
    group.parts[0].link_num = 1;
    group.parts[0].rotation = root_at;
    group.parts[0].flags |= crate::prim_flags::PHYSICS;
    child.parts[0].link_num = 2;
    child.parts[0].rotation = child_at;
    child.parts[0].flags |= crate::prim_flags::PHYSICS;
    child.parts[0].offset = [2.0, 0.0, 0.0];
    group.parts.push(child.parts.remove(0));
    group
}

/// One settled step before a write, as the push rig's prim test takes: the
/// body is awake and its cache is the body's, so the figure an assertion
/// compares against is one the worker produced and not one the placement
/// claimed.
fn settle(rig: &VelocityMassRig) {
    rig.physics
        .heartbeat(f64::from(VELOCITY_MASS_STEP))
        .expect("the settling step");
}

/// A write's answer: the pin's body returns nothing and the shim hands the
/// engine no value, so a landing answers the void and nothing else.
fn assert_void(what: &str, answer: &SceneAnswer) {
    assert_eq!(
        *answer,
        SceneAnswer::Value(SceneValue::Void),
        "{what} answered something but the pin's void"
    );
}

/// One float out of an answer, or the panic that names what came instead.
fn assert_float(what: &str, answer: &SceneAnswer) -> f32 {
    match answer {
        SceneAnswer::Value(SceneValue::Float(value)) => *value,
        other => panic!("{what} answered {other:?}"),
    }
}

/// One vector out of an answer, or the panic that names what came instead.
fn assert_vector(what: &str, answer: &SceneAnswer) -> [f32; 3] {
    match answer {
        SceneAnswer::Value(SceneValue::Vector(value)) => *value,
        other => panic!("{what} answered {other:?}"),
    }
}

/// A turned vector, compared to within a rounding of the worker's own
/// orientation rather than bitwise: the handler turns by the orientation the
/// body holds, and a body that has been integrated even once holds one a few
/// ULP off the quaternion it was placed with. Every reading a mutation could
/// produce differs from the pin's by whole units here, so the tolerance costs
/// no discrimination.
fn assert_turned(what: &str, got: [f32; 3], want: [f32; 3]) {
    for (axis, expected) in got.iter().zip(want) {
        assert!(
            (axis - expected).abs() <= 1e-4,
            "{what}: the worker answers {got:?}, which is not {want:?}"
        );
    }
}

/// `llSetVelocity` on a physical part writes the body, and the body travels
/// under it: the row's "really move the body with Jolt", and the half the
/// recording's `rest` section can only show as a refusal.
#[test]
fn a_set_velocity_moves_a_placed_body() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    let (before, _) = rig.motion(rig.root);
    assert_eq!(
        (before[0], before[1]),
        (0.0, 0.0),
        "the placed body was already moving along x or y"
    );

    let call = rig.set(SCENE_SET_VELOCITY, rig.root, [3.0, -1.0, 0.0], 0);
    let answer = rig.ask(&call);
    assert_void("llSetVelocity", &answer);

    let (velocity, _) = rig.motion(rig.root);
    assert_eq!(
        velocity.map(f32::to_bits),
        [3.0f32, -1.0, 0.0].map(f32::to_bits),
        "the write did not reach the body: the worker answers {velocity:?}"
    );
    // The pin's setter assigns the part's own cache and then writes the actor
    // (1060-1073), and the cache is unobservable while the actor is physical:
    // the getter refreshes it from the actor on every read (1050-1056). So
    // Ferroan writes the worker and leaves the stored field alone, and the
    // worker's own cache is what a later read answers.
    assert_eq!(
        rig.stored(rig.root).0,
        [0.0, 0.0, 0.0],
        "the write also landed in the stored cache, which the pin's getter never serves"
    );

    let start = rig.state(rig.root).position;
    for _ in 0..3 {
        rig.physics
            .heartbeat(f64::from(VELOCITY_MASS_STEP))
            .expect("the heartbeat");
    }
    let end = rig.state(rig.root).position;
    assert!(
        end[0] > start[0] && end[1] < start[1],
        "the body did not travel along the velocity it was given: {start:?} to {end:?}"
    );
}

/// `pVel *= GetWorldRotation()` (2259-2260): the local frame's ask on a part
/// stood at 180 degrees about z answers the negated vector, which is the turn
/// the oracle's set stands its part at so the two frames cannot be answered by
/// one code path.
#[test]
fn a_local_frame_ask_turns_with_the_part() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, VELOCITY_MASS_TURN)]);
    let call = rig.set(SCENE_SET_VELOCITY, rig.root, [3.0, -1.0, 0.0], 1);
    let answer = rig.ask(&call);
    assert_void("llSetVelocity, local", &answer);
    let (velocity, _) = rig.motion(rig.root);
    assert_turned(
        "llSetVelocity through the local frame",
        velocity,
        [-3.0, 1.0, 0.0],
    );
}

/// The redirection's own turn. `llSetVelocity` runs on `ParentGroup.RootPart`
/// (`LSLSystemAPI.cs` 2678), so `GetWorldRotation()` inside the setter is the
/// **root's** and not the calling child's. The child here is stood at a quarter
/// turn of its own under a root stood at a half turn, so the root's reading
/// answers `<-3, 1, 0>`, a handler that turned by the child's world rotation
/// answers `<-1, -3, 0>`, and one that turned by the child's stored rotation —
/// the identity — leaves `<3, -1, 0>` standing. Neither the recording nor a
/// single-part rig can tell those three apart.
#[test]
fn a_child_set_turns_by_the_root_not_by_the_caller() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_linkset(
        VELOCITY_MASS_TURN,
        VELOCITY_MASS_QUARTER,
    )]);
    let child = rig.child();
    settle(&rig);

    let call = rig.set(SCENE_SET_VELOCITY, child, [3.0, -1.0, 0.0], 1);
    let answer = rig.ask(&call);
    assert_void("llSetVelocity from a child, local", &answer);
    let (velocity, _) = rig.motion(rig.root);
    assert_turned("a child's local ask", velocity, [-3.0, 1.0, 0.0]);
}

/// `llSetAngularVelocity` writes the body's spin, and the body's orientation
/// moves under it: the same landing as the linear write, on the seam the pin
/// reaches through `root.AngularVelocity` (2286) rather than through the
/// group's `Velocity` (2019-2024).
#[test]
fn a_set_angular_velocity_spins_a_placed_body() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    let before = rig.state(rig.root);
    let call = rig.set(SCENE_SET_ANGULAR_VELOCITY, rig.root, [0.0, 0.0, 0.5], 0);
    let answer = rig.ask(&call);
    assert_void("llSetAngularVelocity", &answer);
    let (_, angular) = rig.motion(rig.root);
    assert_eq!(
        angular.map(f32::to_bits),
        [0.0f32, 0.0, 0.5].map(f32::to_bits),
        "the spin did not reach the body: the worker answers {angular:?}"
    );
    for _ in 0..3 {
        rig.physics
            .heartbeat(f64::from(VELOCITY_MASS_STEP))
            .expect("the heartbeat");
    }
    let after = rig.state(rig.root);
    assert_ne!(
        after.rotation, before.rotation,
        "the body's orientation did not move under the spin it was given"
    );
}

/// The pin's vehicle guard (2251-2252, 2276-2277), "don't mess with vehicles":
/// `root.VehicleType != (int)Vehicle.TYPE_NONE`, answered by the void. The rig
/// here is physical, which is what makes this guard the only thing between the
/// call and the body — a part that was not physical would answer the void
/// through the guard behind it as well, and a handler that dropped this one
/// would stay green. Nothing lands, in the worker or in the stored cache, and
/// the rig's own motion is compared against the figure `settle` left rather
/// than against zero: the body is falling, and no heartbeat runs between the
/// two readings, so the comparison is exact and a write that reached the body
/// moves it.
#[test]
fn a_vehicle_root_answers_the_pins_void_and_stores_nothing() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group_vehicle(crate::vehicle::TYPE_SLED)]);
    settle(&rig);
    let before = rig.motion(rig.root);
    let stored_before = rig.stored(rig.root);
    for (name, func) in [
        ("llSetVelocity", SCENE_SET_VELOCITY),
        ("llSetAngularVelocity", SCENE_SET_ANGULAR_VELOCITY),
    ] {
        let call = rig.set(func, rig.root, [3.0, -1.0, 0.0], 0);
        let answer = rig.ask(&call);
        assert_void(name, &answer);
    }
    assert_eq!(
        rig.motion(rig.root),
        before,
        "a vehicle root's body moved under a write the pin refuses"
    );
    assert_eq!(
        rig.stored(rig.root),
        stored_before,
        "a vehicle root's stored cache moved under a write the pin refuses"
    );
}

/// The pin's `pa == null || !pa.IsPhysical` guard (2254-2257, 2279-2282), on
/// the part the recording's `rest` section holds: neither write lands, in the
/// worker or in the stored cache, and the answer is the pin's void. The pin
/// tests one thing here and Ferroan tests two — the worker's admission, which
/// `StoredScene::holds_actor` answers, and the part's own
/// `crate::prim_flags::PHYSICS` bit — so this is the one place a handler that
/// consulted only one of them can be told from the pin's single test.
#[test]
fn a_non_physical_part_answers_the_pins_void_and_stores_nothing() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    for (name, func) in [
        ("llSetVelocity", SCENE_SET_VELOCITY),
        ("llSetAngularVelocity", SCENE_SET_ANGULAR_VELOCITY),
    ] {
        let call = rig.set(func, rig.root, [3.0, -1.0, 0.0], 0);
        let answer = rig.ask(&call);
        assert_void(name, &answer);
    }
    let (velocity, angular) = rig.motion(rig.root);
    assert_eq!(
        (velocity, angular),
        ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        "a refused write reached the body"
    );
    assert_eq!(
        rig.stored(rig.root),
        ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        "a refused write reached the stored cache"
    );
}

/// `Util.IsNanOrInfinity` (1064-1067, 1110-1113): a non-finite component is
/// replaced with `Vector3.Zero` before it reaches the actor, so the body ends
/// at rest. Ferroan has to make the same replacement itself, because its two
/// seams do not agree with each other: the angular one reports
/// `physics.prim-finite` and the linear one only `note()`s a refusal, so
/// handing either a non-finite value would leave a diagnostic the pin never
/// raises on a call it answers with its void.
#[test]
fn a_non_finite_ask_is_stored_as_zero() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    let call = rig.set(SCENE_SET_VELOCITY, rig.root, [f32::NAN, 1.0, 0.0], 0);
    let answer = rig.ask(&call);
    assert_void("llSetVelocity with a NaN component", &answer);
    let (velocity, _) = rig.motion(rig.root);
    assert_eq!(
        velocity,
        [0.0, 0.0, 0.0],
        "the non-finite ask was not replaced with zero: the worker answers {velocity:?}"
    );
    let call = rig.set(
        SCENE_SET_ANGULAR_VELOCITY,
        rig.root,
        [f32::INFINITY, 0.0, 0.0],
        0,
    );
    let answer = rig.ask(&call);
    assert_void("llSetAngularVelocity with an infinite component", &answer);
    let (_, angular) = rig.motion(rig.root);
    assert_eq!(
        angular,
        [0.0, 0.0, 0.0],
        "the non-finite ask was not replaced with zero: the worker answers {angular:?}"
    );
}

/// The three mass readouts and their relation, off a body whose mass is Jolt's:
/// `llGetMass` the group's (`SceneObjectGroup.GetMass`), `llGetMassMKS` a
/// hundred times it (`LSLSystemAPI.cs` 2381), `llGetObjectMass` of the root's
/// own key the same number (2389-2393, over `part.ParentGroup.GetMass()`) and
/// of a key no part carries the zero the pin's absent-presence arm answers.
#[test]
fn the_mass_is_the_groups_and_a_hundred_times_it() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    let key = Uuid::from_u128(VELOCITY_MASS_ROOT_UUID)
        .hyphenated()
        .to_string();
    let mass = assert_float(
        "llGetMass",
        &rig.ask(&rig.read(SCENE_GET_MASS, rig.root, &[])),
    );
    assert!(
        mass > 0.0,
        "the placed body answers no mass, so the worker's own mass never reached the handler"
    );
    let placed = rig.state(rig.root);
    assert_eq!(
        mass.to_bits(),
        placed.mass.to_bits(),
        "llGetMass is not the body's own mass"
    );
    let mks = assert_float(
        "llGetMassMKS",
        &rig.ask(&rig.read(SCENE_GET_MASS_MKS, rig.root, &[])),
    );
    assert_eq!(
        mks.to_bits(),
        (100.0f32 * mass).to_bits(),
        "llGetMassMKS is not a hundred times llGetMass"
    );
    let call = rig.read(SCENE_GET_OBJECT_MASS, rig.root, &[key.as_str()]);
    let asked = assert_float("llGetObjectMass of the root's own key", &rig.ask(&call));
    assert_eq!(
        asked.to_bits(),
        mass.to_bits(),
        "llGetObjectMass of the root's own key is not what llGetMass answers"
    );
    let call = rig.read(SCENE_GET_OBJECT_MASS, rig.root, &[VELOCITY_MASS_ABSENT_KEY]);
    let absent = assert_float("llGetObjectMass of an absent key", &rig.ask(&call));
    assert_eq!(
        absent.to_bits(),
        0.0f32.to_bits(),
        "a key that names no part did not answer the pin's zero"
    );
}

/// `llGetObjectMass`'s key argument, absent. The binding's `args=k` marker always
/// carries one and the pin's own `llGetObjectMass()` with no argument does not
/// compile to a call (`LSLSystemAPI.cs` 2389-2399), so no body and no recording
/// can reach this arm: it is the difference between a broken binding and a key
/// that names nobody, and a handler that answered the pin's zero for both would
/// be indistinguishable in every readout while reporting a Ferroan failure as a
/// world answer.
#[test]
fn a_key_argument_that_never_arrived_is_a_refusal() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    let call = rig.read(SCENE_GET_OBJECT_MASS, rig.root, &[]);
    let answer = rig.ask(&call);
    assert!(
        matches!(&answer, SceneAnswer::Failed(text) if text.contains("llGetObjectMass")),
        "llGetObjectMass arrived without its key and answered {answer:?}"
    );
}

/// The write side of the same class of arm: `llSetVelocity` and
/// `llSetAngularVelocity` without their vector. The pin's LSL signature always
/// carries one (`LSLSystemAPI.cs` 2675, 2669) and the shim's `args=vi` marker
/// always drains one, so no body and no recording can reach this arm either; it
/// is the difference between a broken binding and a world answer, and a handler
/// that answered the pin's void for both would be indistinguishable in every
/// readout while reporting a Ferroan failure as the world's own refusal. The
/// rig is physical, because the arm sits behind the pin's four guards and a part
/// that was not physical would answer the void before it. Nothing is stored on
/// the refusal: the body keeps the motion `settle` left it and the cache keeps
/// what it was, which is the arm's whole claim and the half a handler that
/// refused after writing would fail.
#[test]
fn a_vector_argument_that_never_arrived_is_a_refusal() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    let before = rig.motion(rig.root);
    let stored_before = rig.stored(rig.root);
    for (name, func) in [
        ("llSetVelocity", SCENE_SET_VELOCITY),
        ("llSetAngularVelocity", SCENE_SET_ANGULAR_VELOCITY),
    ] {
        let call = rig.set_without_vector(func, rig.root, 0);
        let answer = rig.ask(&call);
        assert!(
            matches!(&answer, SceneAnswer::Failed(text) if text.contains(name)),
            "{name} arrived without its vector and answered {answer:?}"
        );
    }
    assert_eq!(
        rig.motion(rig.root),
        before,
        "a refused write reached the body"
    );
    assert_eq!(
        rig.stored(rig.root),
        stored_before,
        "a refused write reached the stored cache"
    );
}

/// The row's gone host, which is **not** the pin's null host: both write bodies
/// answer `m_host?.ParentGroup == null` by returning (`LSLSystemAPI.cs` 2671,
/// 2677), so the pin's null host is its void, and what Ferroan refuses here is a
/// call whose owner names no live part in the store — a state neither of the
/// pin's two guards tests. Both of `scene_owner_local`'s arms feed it and both
/// are driven, because a handler that resolved only one of them would still
/// answer a failure for the other: a part key no live part carries, the realistic
/// route, and a local id past the `u32` the store keys parts by, which no rezzed
/// script posts and which exists for the `try_from` arm's own sake. The refusal
/// lands on no part at all, which is the arm's other half: a handler that fell
/// back to the rig's own root would store the write and still answer a failure.
#[test]
fn a_gone_host_answers_a_failure_on_no_part() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    let before = rig.motion(rig.root);
    let stored_before = rig.stored(rig.root);
    for (route, owner) in [
        (
            "a part key no live part carries",
            SceneOwner::Part(Uuid::from_u128(VELOCITY_MASS_GONE_UUID)),
        ),
        (
            "a local id past the store's u32",
            SceneOwner::Local(u64::from(u32::MAX) + 1),
        ),
    ] {
        for (name, func) in [
            ("llSetVelocity", SCENE_SET_VELOCITY),
            ("llSetAngularVelocity", SCENE_SET_ANGULAR_VELOCITY),
        ] {
            let mut call = rig.set(func, rig.root, [3.0, -1.0, 0.0], 0);
            call.owner = owner;
            let answer = rig.ask(&call);
            assert!(
                matches!(&answer, SceneAnswer::Failed(text) if text.contains(name)),
                "{route}: {name} from a gone host answered {answer:?}"
            );
        }
    }
    assert_eq!(
        rig.motion(rig.root),
        before,
        "a gone host's write reached the body"
    );
    assert_eq!(
        rig.stored(rig.root),
        stored_before,
        "a gone host's write reached the stored cache"
    );
}

/// The scope rule `MassScopeTests.cs` pins at the harness, on a real linkset:
/// `llGetMass` answers the whole group from any prim of it (2372-2379 over
/// `SceneObjectGroup.GetMass`), and `llGetOmega` answers the root's spin from a
/// child (2139, over `AngularVelocity`'s `ParentGroup.RootPart == this` at
/// `SceneObjectPart.cs` 1101). The group's mass is more than its root part's
/// own, which is the sum the walk makes and the reason a script in a child does
/// not answer its own prim's mass.
#[test]
fn a_child_reads_the_whole_group_and_the_root_s_spin() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_linkset(
        [0.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0, 1.0],
    )]);
    let child = rig.child();
    assert_ne!(child, rig.root, "the child resolved to the root");
    settle(&rig);

    let own = rig.state(rig.root).mass;
    let from_root = assert_float(
        "llGetMass from the root",
        &rig.ask(&rig.read(SCENE_GET_MASS, rig.root, &[])),
    );
    let from_child = assert_float(
        "llGetMass from the child",
        &rig.ask(&rig.read(SCENE_GET_MASS, child, &[])),
    );
    assert!(own > 0.0, "the linkset's root answers no mass");
    assert_eq!(
        from_child.to_bits(),
        from_root.to_bits(),
        "the child does not read the whole group"
    );
    assert!(
        from_root > own,
        "the group's mass is not more than its root part's own, so the walk sums one part"
    );

    let call = rig.set(SCENE_SET_ANGULAR_VELOCITY, rig.root, [0.0, 0.0, 0.5], 0);
    let answer = rig.ask(&call);
    assert_void("llSetAngularVelocity on the linkset's root", &answer);
    let root_omega = assert_vector(
        "llGetOmega from the child",
        &rig.ask(&rig.read(SCENE_GET_OMEGA, child, &[])),
    );
    assert_turned("llGetOmega from the child", root_omega, [0.0, 0.0, 0.5]);
    // The child's own spin is a different readout, and this is the one that
    // stays at zero: `Velocity` refreshes from the part's own actor while
    // `AngularVelocity` refreshes only for the root (1050-1056, 1101-1109),
    // and a handler that read the calling part would answer this instead.
    let (_, child_angular) = rig.motion(child);
    assert_eq!(
        child_angular,
        [0.0, 0.0, 0.0],
        "the welded child answers a spin of its own"
    );
}

/// `SceneObjectGroup.GetCenterOfMass`'s "physics knows better about center of
/// mass of physical prims" branch (6519-6524): the root actor's own centre,
/// bitwise, while the root carries the `Physics` flag and the worker reports
/// it.
///
/// The rig is a linkset and not the single part a one-readout rig would use,
/// because a one-part group cannot tell this branch from the walk it replaces:
/// the mass-weighted mean of one part *is* that part's centre, so deleting the
/// branch answers the same number and nothing reddens. Here the child sits two
/// metres along the root's x, the worker answers a centre of its own for it, and
/// the walk's mean therefore falls between the two — which is what the first
/// assertion below measures and the second compares against.
#[test]
fn the_center_of_mass_is_the_workers_own_while_the_root_is_physical() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_linkset(
        [0.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0, 1.0],
    )]);
    let placed = rig.state(rig.root);
    let child = rig.state(rig.child());
    assert_ne!(
        placed.center_of_mass, child.center_of_mass,
        "the welded child answers the root's centre, so the walk's mean of the \
         two is the root's own number and this test cannot tell the branch from \
         it — deleting the branch would leave every test green"
    );
    let centre = assert_vector(
        "llGetCenterOfMass",
        &rig.ask(&rig.read(SCENE_GET_CENTER_OF_MASS, rig.root, &[])),
    );
    assert_eq!(
        centre.map(f32::to_bits),
        placed.center_of_mass.map(f32::to_bits),
        "the physical root did not answer the worker's own centre"
    );
    assert_ne!(
        centre,
        [0.0, 0.0, 0.0],
        "the worker's centre is the zero both branches would pass on"
    );
}

/// The walk's own branch and its guard. With the root's `Physics` flag clear
/// the handler computes the mass-weighted mean instead, which for one part is
/// that part's centre to within the division's rounding; with no worker at all
/// every part's mass is the pin's zero, the total is zero and the divisor
/// guard holds the answer at zero rather than at a NaN the pin's `F` formatter
/// would have spelled `nan`.
#[test]
fn the_computed_centre_answers_the_part_and_zero_without_a_worker() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    let placed = rig.state(rig.root);
    assert!(
        placed.mass > 0.0,
        "a placed part answers no mass, so the walk divides by nothing and proves nothing"
    );
    let centre = assert_vector(
        "llGetCenterOfMass",
        &rig.ask(&rig.read(SCENE_GET_CENTER_OF_MASS, rig.root, &[])),
    );
    for (axis, want) in centre.iter().zip(placed.center_of_mass) {
        assert!(
            (axis - want).abs() <= 1e-3 * want.abs().max(1.0),
            "the computed centre is not the part's own: {axis} against {want}"
        );
    }

    let mut workerless = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    let call = workerless.read(SCENE_GET_CENTER_OF_MASS, workerless.root, &[]);
    let answer = workerless.scene.scene_call(&call, None, None);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Vector([0.0, 0.0, 0.0])),
        "a worker-less group's centre is not the zero the divisor guard holds"
    );
}

/// The worker's two silences, told apart on all five of the row's reads.
///
/// [`Physics::stop`] is the drive `physics_sit_replay.rs`'s two stopped-worker
/// tests use and the one `Physics::stop`'s own doc asks for: a region's handle
/// is owned by the frame thread and dies with it, so the worker reaches this
/// state only by leaving on its own, and "the arms that read it are driven
/// through this method rather than left undrivable". It leaves the handle
/// answering `Refusal::Stopped`, which is a worker that cannot be asked at all
/// and not one that holds no body for the part — the first has no C#
/// equivalent, the second is the pin's `actor == null`. A handler that
/// swallowed the refusal and answered the stored cache or the pin's zero would
/// report a Ferroan failure as a world answer, which is what Q530's inertia
/// read refuses to do. `Scene::motion`'s two arms and
/// `scene_get_object_mass`'s were doing exactly that: `motion` took
/// `Ok(Some(state))` and flattened the rest, so the refusal became the cache
/// and both `worker_silence` arms below it were unreachable.
///
/// The second half is the contrast that keeps the test from proving the wrong
/// thing: the same five asks on a rig with no worker at all answer the pin's
/// own arms rather than dying, so what reddens in the first half is the refusal
/// and not the absence of a worker. That rig's two caches are seeded through
/// the row's own writes to two different vectors first, because a blank rig
/// holds `[0.0; 3]` in both and the motion pair's two fields are then
/// indistinguishable — `llGetVel` answers `m_host.Velocity` and `llGetOmega`
/// answers `RootPart.AngularVelocity`, and a handler that answered one field
/// for both would pass.
///
/// The local-frame write at the end is an honest arm and labelled as one below.
/// It reddens if the write stops dying, and not if `scene_set_spin`'s rotation
/// read goes back to swallowing the refusal, because a stopped worker refuses
/// the write behind that read too and the two answers coincide.
#[test]
fn a_worker_that_cannot_be_asked_kills_every_read_and_no_worker_does_not() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    let mut workerless = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    let root = rig.root;
    let key = Uuid::from_u128(VELOCITY_MASS_ROOT_UUID)
        .hyphenated()
        .to_string();
    rig.physics.stop();

    // The worker-less rig's two caches are seeded through this row's own writes,
    // in the world frame so no rotation read stands between the ask and the
    // landing, and to two different vectors. On the blank `box_group` rig both
    // caches are `[0.0; 3]`, so an omega expectation read from the velocity
    // field would agree with one read from the angular field and the second
    // half below would witness nothing about which field `llGetOmega` falls
    // back to. The seed is asserted and not assumed: a write a guard refused
    // would leave both caches zero and put that comparison back to vacuous.
    let seeded = [
        (SCENE_SET_VELOCITY, [7.0, 0.0, 0.0]),
        (SCENE_SET_ANGULAR_VELOCITY, [0.0, 0.0, 2.0]),
    ];
    for (func, force) in seeded {
        let call = workerless.set(func, workerless.root, force, 0);
        let answer = workerless.scene.scene_call(&call, None, None);
        assert_void("the worker-less seed write", &answer);
    }
    assert_eq!(
        workerless.stored(workerless.root),
        (seeded[0].1, seeded[1].1),
        "the two seed writes did not land, so the motion arms below would agree \
         whatever field each read fell back to"
    );

    for (name, func, keyed) in [
        ("llGetVel", SCENE_GET_VEL, false),
        ("llGetOmega", SCENE_GET_OMEGA, false),
        ("llGetMass", SCENE_GET_MASS, false),
        ("llGetCenterOfMass", SCENE_GET_CENTER_OF_MASS, false),
        ("llGetObjectMass", SCENE_GET_OBJECT_MASS, true),
    ] {
        let texts: Vec<&str> = if keyed {
            vec![key.as_str()]
        } else {
            Vec::new()
        };

        let call = rig.read(func, root, &texts);
        let answer = rig.ask(&call);
        assert!(
            matches!(&answer, SceneAnswer::Failed(text)
                if text.contains(name) && text.contains("the worker did not answer")),
            "{name} did not die on the worker's refusal, and answered {answer:?}"
        );

        // The pin's own arm for the same ask with no actor behind it: the
        // motion pair's stored cache — `m_host.Velocity` for `llGetVel` and
        // `RootPart.AngularVelocity` for `llGetOmega`, which are two different
        // fields and not one answer twice over — the two mass reads'
        // `pa is null` zero and the centre the divisor guard holds at zero.
        let call = workerless.read(func, workerless.root, &texts);
        let answer = workerless.scene.scene_call(&call, None, None);
        let (stored_velocity, stored_spin) = workerless.stored(workerless.root);
        let want = match func {
            SCENE_GET_VEL => SceneAnswer::Value(SceneValue::Vector(stored_velocity)),
            SCENE_GET_OMEGA => SceneAnswer::Value(SceneValue::Vector(stored_spin)),
            SCENE_GET_MASS | SCENE_GET_OBJECT_MASS => SceneAnswer::Value(SceneValue::Float(0.0)),
            _ => SceneAnswer::Value(SceneValue::Vector([0.0; 3])),
        };
        assert_eq!(
            answer, want,
            "{name} with no worker did not answer the pin's own arm, and answered {answer:?}"
        );
    }

    // A local-frame write on the same stopped worker. Its `GetWorldRotation`
    // read fails and the write behind it fails too, so the call dies either
    // way: what this pins is that the write dies, not that its rotation read
    // propagates. That propagation is what a transient `Refusal::Full` would
    // make observable — a read that fails while the write behind it succeeds,
    // turning the body by the stored rotation where the pin turns by the live
    // actor — and no test can induce a queue that full.
    let call = rig.set(SCENE_SET_VELOCITY, root, [3.0, -1.0, 0.0], 1);
    let answer = rig.ask(&call);
    assert!(
        matches!(&answer, SceneAnswer::Failed(text)
            if text.contains("llSetVelocity") && text.contains("the worker did not answer")),
        "a local-frame write did not die on the worker's refusal, and answered {answer:?}"
    );
}
