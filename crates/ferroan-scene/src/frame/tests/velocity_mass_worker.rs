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
//!   and the body's orientation moves under it, and the stored cache takes the
//!   same value the way the linear write's does.
//! - `a_vehicle_root_answers_the_pins_void_and_stores_nothing`: the vehicle
//!   guard (2251-2252, 2276-2277) on a rig that is physical, so the guard is
//!   the only thing stopping the write. On a part that was not physical the
//!   guard behind it answers the void too and a handler that dropped this one
//!   stays green.
//! - `a_vehicle_type_a_script_set_after_the_load_answers_the_pins_void`: the
//!   same guard on the vehicle a **script** set after the load, which reaches
//!   the runtime overlay and not the snapshot a part read resolves. A handler
//!   that read the vehicle off `script_part` lands both writes and stays green
//!   on the rig above.
//! - `a_non_physical_part_answers_the_pins_void_and_stores_nothing`: the
//!   `pa == null || !pa.IsPhysical` guard (2254-2257, 2279-2282). Ferroan's
//!   guard has two halves — the worker's admission and the part's own
//!   `PrimFlags.Physics` bit — and this is the one place a handler that
//!   consulted only one of them can be told from the pin's single test.
//! - `a_static_part_answers_the_spin_its_script_stored`: the getter's own
//!   physical-actor test (1101-1106), on the part state that decides it. A
//!   static part holds a body at rest, so a read that preferred the body over
//!   the stored field answers zero over a spin `llTargetOmega` wrote.
//! - `a_root_the_worker_holds_no_body_answers_the_pins_void_and_stores_nothing`:
//!   the guard's `pa == null` arm arriving late, through the worker's
//!   `Ok(false)` rather than through its admission, which is the placement
//!   shortfall `frame/run.rs` 183 logs. The pin's `return` comes before either
//!   assignment (2256, 2281), so neither field moves.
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
//! - `a_child_with_a_clear_bit_reads_the_body_its_root_made`: the source rule
//!   behind that scope rule — which part's bit decides whether `motion` reads
//!   the worker at all, on a member whose own bit is clear while its root's is
//!   not.
//! - `the_groups_mass_is_the_sum_of_unequal_parts`: the sum rule itself
//!   (`SceneObjectGroup.cs` 6504-6512), on a linkset whose two parts carry
//!   masses a wide margin apart, so counting the root once per member or taking
//!   the root alone answers a different number and reddens.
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
//!
//! The last seventeen are Q889's, the spin of a physical root reaching its body.
//! They sit here rather than in a file of their own because the rig above is
//! the whole of what they need: a placed body, a settled worker, and the one
//! scene call the pin's `PrimTargetOmega` reaches from. Nine of the seventeen
//! answer an independent review's FIX: the two below are the first round's
//! refused-physics and two-stop findings, the next five its owed-spin finding,
//! and the last two the second round's. The sixteenth is this repository's own
//! self-review's, and answers the owe an **earlier** rule queued in the same
//! arm the fifteenth's FIX added. The seventeenth is the first-pass review's
//! check 4, and answers the half of that same FIX's list that is not the root.
//! Those last eight are the only ones here that read a body **after** a
//! synchronization: [`VelocityMassRig::resync`] is that pass.
//!
//! - `a_physical_root_spin_reaches_its_body_and_its_part`: the physical branch
//!   (11220-11222) and the setter's actor write (1115-1119) on one call. A
//!   handler that dropped the branch answers `axis * spinrate`, `<0,0,2>` over
//!   the `<0,0,1>` a gain of 0.5 asks for; one that dropped the write leaves
//!   the body at rest under a part that holds the spin.
//! - `a_physical_groups_child_stores_its_spin_and_writes_no_body`: the
//!   setter's third test, `ParentGroup.RootPart == this`, on a welded
//!   linkset. The child's part takes the spin and neither the child's actor
//!   nor the root's moves, and the root's own ask on the same rig proves the
//!   worker would have taken one.
//! - `a_gain_of_zero_stops_a_physical_root_through_the_rate`: 11223's gain
//!   test is the else branch's, so on a physical root the stop rides the rate
//!   and reaches the body as a zero rather than as a refusal.
//! - `the_primitives_param_rule_takes_the_same_branch_and_write`: PRIM_OMEGA
//!   through `llSetPrimitiveParams`, the row's second caller, on the same
//!   branch and the same write as `llTargetOmega`.
//! - `a_non_finite_axis_stores_zero_and_pushes_zero_to_the_body`: the guard at
//!   1110-1113 runs before the actor write at 1118, so the body takes the
//!   guarded zero and not the NaN, and not the spin it held before either.
//! - `a_region_with_no_worker_takes_the_else_branch_and_writes_no_body`: the
//!   pin's module-less region, which holds no `PhysActor` and so takes 11223.
//!   That is the figure `fixtures/script-oracle/lookat.txt`'s `ph-om`
//!   records, and the one `lookat_replay.rs` names as its single divergence.
//! - `a_refused_physics_change_takes_the_else_branch`: the first round's FIX 1,
//!   on a region whose `physical_prim` is off. `DoPhysicsPropertyUpdate` returns
//!   at `SceneObjectPart.cs` 2499-2500 **before** the actor turns physical, so
//!   the PRIM_PHYSICS rule stores the flag and leaves the actor nonphysical,
//!   11220 tests that actor and takes 11223's else: `axis * spinrate`,
//!   `<0,0,2>`, and not 11222's `axis * (spinrate * gain)`. A handler that
//!   scaled the gain on the strength of the stored flag answers `<0,0,1>`, and
//!   one that let the refused change reach the actor turns the box the pin
//!   leaves still.
//! - `a_gain_of_zero_stop_refreshes_the_cache_and_stops_the_body_on_the_second`:
//!   the first round's FIX 3, and the two stops the pin needs. A rotational
//!   impulse straight to the worker and one step leave the body turning under a
//!   part whose cache is still the zero it was placed with, so the first
//!   gain-of-zero stop compares equal at 1081, skips the setter, and takes its
//!   record from 11225's read — the actor's live figure, which 1104 has just put
//!   into the cache. The second stop's gate now compares a moving cache and
//!   writes, and the body stands still. A handler that answered the requested
//!   zero on the skipped call leaves the cache where it was, so the second stop
//!   compares equal too and the body keeps turning.
//! - `enabling_physics_and_spinning_in_one_call_lands_on_the_new_body`: FIX 2's
//!   own case, the review's probe made real. The pin's flag rule turns the actor
//!   physical inside the rule, so 1118 writes onto a dynamic body; Ferroan's
//!   placement replaces the static one and takes the spin with it. A rule that
//!   wrote the static body, or a frame that never sent what the rule owed,
//!   leaves this body at rest.
//! - `a_spin_written_before_physics_is_on_does_not_reach_the_new_body`: the
//!   reverse order and the pin's answer to it — 1115-1119's second test fails at
//!   the spin, so `_rotationalVelocity` is never written and the recreate's
//!   `desc.AngularVelocity` (574) is the zero it already held. A frame that
//!   owed a spin whatever the actor answered turns this body.
//! - `a_linksets_root_is_owed_the_spin_and_its_compound_takes_it`: the same
//!   carry on a group edit, where the body the spin reaches is the compound the
//!   whole linkset was welded into and the value is keyed by the root, as 1116's
//!   `ParentGroup.RootPart == this` keys the pin's write.
//! - `physics_off_again_before_the_synchronization_drops_the_owed_spin`: FIX 2's
//!   third drop, and the figure that decides it — the pin's setter zeroes
//!   `_rotationalVelocity` (1386) turning physics off and the recreate builds the
//!   next body from that zero. An owed value that survived the off would turn the
//!   body the physics-on placement makes. Its last leg is the second round's
//!   FIX 3: `Stop()` at `SceneObjectPart.cs` 2517 zeroes the part's cache as well
//!   (5951), so the omega rule that follows compares against a zero and turns the
//!   body, where a stale `<0,0,1>` would have been skipped by 1081.
//! - `a_second_synchronization_sends_no_owed_spin_again`: the value leaves the
//!   store with the placement that sends it, so a root placed as dynamic again —
//!   here through a phantom flip, which is none of the three keep branches — is
//!   placed at the worker's own zero. A frame that peeked instead of taking
//!   turns this body.
//! - `a_root_that_loses_its_actor_owes_no_spin_to_its_replacement`: the second
//!   round's FIX 1 and the third round's FIX 4, the review's probe made real. A
//!   root that loses its actor takes the removal branch at `SceneObjectPart.cs`
//!   4974, and the actor the next placement builds is a fresh one at 4992 whose
//!   spin is zero; an owed value carried across that hands the new body a spin no
//!   actor ever held. 4977's `Stop()` takes the part's cache with it at 5951, and
//!   a cache left holding the old spin answers the next explicit request equal at
//!   1081, so the test reads both restarts: physics alone leaves the body at
//!   rest, and the spin asked for once more starts it.
//! - `an_equal_visual_spin_does_not_suppress_two_successive_physical_writes`: the
//!   second round's FIX 2. The first physical request compares equal to the
//!   visual cache and skips the setter (1081), and its unconditional read
//!   (11225 over 1104) refreshes the cache to the fresh actor's zero, so the
//!   second request writes Z=1. A read that answered the requested value while
//!   placement was pending suppresses that second write and leaves the body at
//!   rest under a part that reads as spinning.
//! - `an_owed_spin_an_earlier_rule_queued_is_the_figure_the_read_answers`: the
//!   self-review's, in the arm the bullet above turns on. The flag rule comes
//!   **first** here, so the first omega rule queues `<0,0,1>` and leaves it in
//!   the store, and the second, equal one skips 1081 with a `queued` local that
//!   is its own call's alone and cannot see it. The pin's actor already holds the
//!   spin from 1118, so 11225's read over 1104 answers `<0,0,1>`; a read-back
//!   that answered the fresh actor's zero leaves the part at zero under a body
//!   the synchronization is about to turn, and hands the next equal request a
//!   cache the actor does not hold.
//! - `a_child_of_a_physical_group_loses_its_cache_with_its_actor`: the first-pass
//!   review's check 4, the non-root half of the second round's FIX 3. `Stop()` at
//!   `SceneObjectPart.cs` 2517 runs per part and its zero at 5951 assigns the
//!   cache above 1116's root gate, so a welded child of a physical group loses
//!   its own spin when a group edit takes its actor away. A `stopped` list gated
//!   on `is_root` leaves that child holding the spin, and the single-prim rig
//!   [`physics_off_again_before_the_synchronization_drops_the_owed_spin`] stands
//!   on cannot see it.

use super::*;

use ferroan_scripting::{ListValue, SceneArgs};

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

    /// The frame's whole-scene placement pass, as [`velocity_mass_rig`] runs it
    /// at construction and as the region runs it every frame
    /// (`frame/run.rs`'s `hand_to_physics`): a body a rule's flag change asks
    /// for is placed here, so a test that reads a body **after** a
    /// synchronization reads it here and not at the write. This is the pass
    /// Q889's review FIX 2 sends the owed spin from, so a test of that fix
    /// reads the body only after one of these.
    fn resync(&mut self) {
        sync_prim_bodies(&self.physics, &mut self.scene, true);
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

    /// One `llSetVehicleType` call, as `set_vehicle_type.cpp`'s marker drains
    /// it: the type code is the binding's one integer and nothing else arrives.
    fn vehicle_type(&self, host: u32, code: i32) -> SceneCall {
        SceneCall {
            func: SCENE_SET_VEHICLE_TYPE,
            owner: SceneOwner::Local(u64::from(host)),
            session: SessionId::Item(Uuid::nil()),
            item: None,
            args: SceneArgs {
                texts: Vec::new(),
                ints: vec![code],
                floats: Vec::new(),
                vectors: Vec::new(),
                rotations: Vec::new(),
                lists: Vec::new(),
            },
        }
    }

    /// One `llTargetOmega` call, as `target_omega.cpp`'s marker drains it: the
    /// axis is the one vector and the spin rate and the gain the two floats.
    fn target_omega(&self, host: u32, axis: [f32; 3], spinrate: f32, gain: f32) -> SceneCall {
        SceneCall {
            func: SCENE_TARGET_OMEGA,
            owner: SceneOwner::Local(u64::from(host)),
            session: SessionId::Item(Uuid::nil()),
            item: None,
            args: SceneArgs {
                texts: Vec::new(),
                ints: Vec::new(),
                floats: vec![spinrate, gain],
                vectors: vec![axis],
                rotations: Vec::new(),
                lists: Vec::new(),
            },
        }
    }

    /// One `llVolumeDetect` call, as `ll_volume_detect.cpp`'s `args=i` marker
    /// drains it: the detect flag is the binding's one integer and nothing else
    /// arrives. The pin's body is `LSLSystemAPI.cs` 11359-11365, which hands
    /// `detect != 0` to the root's `ScriptSetVolumeDetect` and nothing else.
    fn volume_detect(&self, host: u32, detect: i32) -> SceneCall {
        SceneCall {
            func: SCENE_LL_VOLUME_DETECT,
            owner: SceneOwner::Local(u64::from(host)),
            session: SessionId::Item(Uuid::nil()),
            item: None,
            args: SceneArgs {
                texts: Vec::new(),
                ints: vec![detect],
                floats: Vec::new(),
                vectors: Vec::new(),
                rotations: Vec::new(),
                lists: Vec::new(),
            },
        }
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
/// rather than through [`crate::StoredScene::set_vehicle`], because a loaded
/// group carries its store on the record and that is the state this builder
/// stands for; [`crate::StoredScene::part_vehicle`], which the guard reads,
/// resolves the record through its snapshot arm. A vehicle a **script** sets
/// after the load takes the other route — `set_vehicle` writes the runtime
/// overlay for a part that was never rezzed — and
/// `a_vehicle_type_a_script_set_after_the_load_answers_the_pins_void` is the
/// test that reaches the guard by that route.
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

/// The same linkset with the child's shape twice as long along x, so the two
/// parts carry masses a wide margin apart and the group's sum is a number no
/// rule that reads one part can answer.
///
/// `ScenePrim` takes its size straight from `ObjectPart::shape.scale`
/// (`stored_scene.rs` 502), and an uncut square-profile straight-path box is
/// the analytic fast path (`analytic.rs` 114-115), so the child cooks at twice
/// the root's extent in x, the same in y and z, and twice its volume — with no
/// mesher and no cut in the way to muddy the ratio. The child still sits two
/// metres along the root's x, so the two boxes do not overlap.
fn velocity_mass_linkset_unequal() -> crate::ObjectGroup {
    let mut group = velocity_mass_linkset([0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]);
    group.parts[1].shape.scale = [2.0, 1.0, 1.0];
    group
}

/// The child's stored velocity in [`velocity_mass_linkset_child_bit_clear`]: a
/// figure the body that child sits in does not have, so a read answering the
/// cache is caught by the figure the worker reports and not by a comparison of
/// two Rust outputs.
const VELOCITY_MASS_STALE: [f32; 3] = [3.0, -1.0, 0.0];

/// The linkset the review measured: a physical root, a child whose **own**
/// `Physics` bit is clear, and that child's stored velocity cache set to
/// [`VELOCITY_MASS_STALE`].
///
/// Clearing the child's bit does not take its actor away. `ApplyPhysics` derives
/// `isPhysical` and `isPhantom` from the flags it is handed, and for every member
/// of a linkset those are the root's effective flags (`SceneObjectGroup.cs`
/// 3163-3178 over `GetEffectiveObjectFlags` at `SceneObjectPart.cs`
/// 2645-2651); Ferroan's admission reads them the same way
/// (`actor_clamps_scale`'s `root_flags`, `stored_scene.rs` 476-478). So the child
/// is placed as a dynamic member of the root's compound — `scene_prim`'s
/// `physical` comes from the root at 556 — and the worker holds a body for it.
/// What the child's own record then carries is a bit its actor was not made with
/// and a velocity its actor has not been asked for.
fn velocity_mass_linkset_child_bit_clear() -> crate::ObjectGroup {
    let mut group = velocity_mass_linkset([0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]);
    group.parts[1].flags &= !crate::prim_flags::PHYSICS;
    group.parts[1].velocity = VELOCITY_MASS_STALE;
    group
}

/// The same two-part linkset with the `Physics` bit clear on **both** parts,
/// which is the state a static linkset is placed in and the state Q889's review
/// FIX 2 turns on: the root's body is static, the placement holds it, and a spin
/// the omega rule writes to the root in the same call as a `PRIM_PHYSICS` rule
/// is owed to the body the next synchronization places rather than written into
/// the one it replaces.
///
/// The child's bit goes with the root's because a flag edit is a group edit:
/// `apply_flag_edit` runs `prim_flags::apply_group` over every member
/// (`stored_scene.rs` 8420), and the pin's `UpdatePrimFlags` turns the whole
/// linkset's actors the same way, so a rig that cleared one bit and not the
/// other would be a state no rule produces.
fn velocity_mass_linkset_static() -> crate::ObjectGroup {
    let mut group = velocity_mass_linkset([0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]);
    group.parts[0].flags &= !crate::prim_flags::PHYSICS;
    group.parts[1].flags &= !crate::prim_flags::PHYSICS;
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

/// One mass against another, to within a rounding of the addition's own order
/// rather than bitwise. The handler sums the parts in store order and so does
/// this, but the worker's own per-part readout is a figure Jolt cooked and the
/// sum of two cooked figures is not the figure a third cooking would answer;
/// every wrong rule this test has to refuse differs by a factor, not by an ULP.
fn assert_mass(what: &str, got: f32, want: f32) {
    assert!(
        (got - want).abs() <= 1e-4 * want.abs().max(1.0),
        "{what}: the handler answers {got}, the figures it is to sum to {want}"
    );
}

/// Two masses a wide margin apart, which is what makes a sum testable: the
/// review's mutation — counting the root's mass once per member — answers a
/// number a linkset of two identical boxes cannot be told from the true sum.
fn assert_apart(what: &str, left: f32, right: f32) {
    let scale = left.abs().max(right.abs()).max(1.0);
    assert!(
        (left - right).abs() > 0.1 * scale,
        "{what}: {left} and {right} are within ten percent of each other, so a \
         rule that reads one part cannot be told from one that sums them"
    );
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
    // The pin's setter assigns the part's own cache and **then** writes the
    // actor (1062-1072), and `SetVelocity` reaches it through
    // `ParentGroup.Velocity` (2262) over `SceneObjectGroup.Velocity`'s forward
    // (`SceneObjectGroup.cs` 2019-2024). So a landing takes both fields, and a
    // reader that does not go through the worker serves the cache:
    // `llGetObjectDetails`' `OBJECT_VELOCITY` arm is `part.Velocity`
    // (`LSLSystemAPI.cs` 11447), which for a part whose actor is physical
    // refreshes from it — but the arm a script reads *after* the write and
    // before any heartbeat is the field, and a handler that left it at the zero
    // the part was placed with answers a stale motion to every such reader.
    assert_eq!(
        rig.stored(rig.root).0,
        [3.0, -1.0, 0.0],
        "the write did not reach the stored cache a non-worker reader serves"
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
    // The stored cache takes the same value the linear write's does. The pin's
    // part setter assigns `m_angularVelocity` and **then** writes the actor
    // (1108-1120), and `SetAngularVelocity` reaches it through
    // `root.AngularVelocity = pAngVel` (2287) rather than through the group's
    // `Velocity` (2019-2024), so both fields carry the number on a landing.
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 0.5],
        "the spin did not reach the stored cache a non-worker reader serves"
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

/// The same guard on the vehicle a **script** set after the load, which is the
/// state the review measured: a loaded physical box, `llSetVehicleType` to a
/// sled, then both setters with `<3, -1, 0>`, and the body took the vector for
/// velocity and for spin.
///
/// The pin refuses on `root.VehicleType` (2251-2252, 2276-2277), the property
/// over `m_vehicleParams` (`SceneObjectPart.cs` 3861-3872), and that is the
/// field `llSetVehicleType` writes — through `Scene.SetVehicleType` into the
/// group and then the part's own store. Ferroan's `llSetVehicleType` reaches
/// [`crate::StoredScene::set_vehicle`], which for a part that was never rezzed
/// puts the store on the **runtime overlay** (`stored_scene.rs` 4623-4638), and
/// [`crate::StoredScene::script_part`] resolves the live runtime part and the
/// admitted snapshot and **not** that overlay. So a guard that read the vehicle
/// off the part `script_part` returns sees no vehicle on a part the script just
/// made one, and lands both writes.
///
/// The rig is built with no vehicle store anywhere, the sled is put on through
/// the production handler rather than by a builder, and the part is physical —
/// which is what makes the vehicle guard the only thing between the call and
/// the body, as in the rig above.
#[test]
fn a_vehicle_type_a_script_set_after_the_load_answers_the_pins_void() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    assert!(
        rig.scene
            .objects
            .part_vehicle(rig.root)
            .expect("the placed part resolves")
            .is_none(),
        "the rig's part carries a vehicle before any script sets one"
    );

    let call = rig.vehicle_type(rig.root, crate::vehicle::TYPE_SLED);
    assert_void("llSetVehicleType", &rig.ask(&call));
    assert!(
        rig.scene
            .objects
            .part_vehicle(rig.root)
            .flatten()
            .is_some_and(|vehicle| vehicle.kind == crate::vehicle::TYPE_SLED),
        "llSetVehicleType did not put the sled on the part, so the guard below \
         has nothing to refuse"
    );

    let before = rig.motion(rig.root);
    let stored_before = rig.stored(rig.root);
    for (name, func) in [
        ("llSetVelocity", SCENE_SET_VELOCITY),
        ("llSetAngularVelocity", SCENE_SET_ANGULAR_VELOCITY),
    ] {
        let call = rig.set(func, rig.root, [3.0, -1.0, 0.0], 0);
        assert_void(name, &rig.ask(&call));
    }
    assert_eq!(
        rig.motion(rig.root),
        before,
        "a vehicle a script set after the load did not answer the guard: its \
         body took the write"
    );
    assert_eq!(
        rig.stored(rig.root),
        stored_before,
        "a vehicle a script set after the load did not answer the guard: its \
         stored cache took the write"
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

/// The getter's own physical-actor test, on the part state that decides it: a
/// static part's scripted spin survives a read instead of answering the rest of
/// a body that never moved.
///
/// The pin stores the spin `llTargetOmega` asked for
/// (`LSLSystemAPI.cs` 11223-11224, over `UpdateAngularVelocity` →
/// `ApplyAngularVelocity`, `SceneObjectPart.cs` 1089-1094) and skips the actor's
/// own write because the actor is not physical (1116). Its getter then refreshes
/// `m_angularVelocity` from the actor **only inside** `actor != null &&
/// actor.IsPhysical` (1101-1106) and answers the field otherwise (1106), so on a
/// static part the field is the only copy of the spin that exists.
///
/// Ferroan's worker holds a body for a static part too — `holds_actor` admits a
/// plain box whose Physics bit is clear, as the pin's `AddToPhysics` with
/// `isPhysical` false does (`SceneObjectPart.cs` 2350-2366) — and that body is
/// at rest, so a read that preferred the body over the stored field answered
/// zero over the spin the script wrote. That is the state the review measured:
/// `llTargetOmega(<0, 0, 1>, 2, 1)` stored `<0, 0, 2>` and the following
/// `llGetOmega()` returned zero.
#[test]
fn a_static_part_answers_the_spin_its_script_stored() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    // The two facts this test turns on, both asserted rather than assumed: the
    // worker holds a body for the static part and answers it at rest, so a read
    // that took the body's word has something wrong to say; and the stored side
    // still holds an actor, so the pin's guard is not what refuses anything here.
    assert!(
        rig.scene.objects.holds_actor(rig.root),
        "the static part holds no actor, so a handler that never reached the \
         worker would pass this test too"
    );
    assert_eq!(
        rig.motion(rig.root),
        ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        "the static part's body was not at rest, so the read below proves nothing"
    );

    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 1.0);
    assert_void("llTargetOmega", &rig.ask(&call));
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 2.0],
        "llTargetOmega did not store the spin the pin stores"
    );
    let omega = assert_vector(
        "llGetOmega on a static part",
        &rig.ask(&rig.read(SCENE_GET_OMEGA, rig.root, &[])),
    );
    assert_turned("llGetOmega on a static part", omega, [0.0, 0.0, 2.0]);
}

/// The guard's `pa == null` arm arriving **late**, through the worker's `Ok(false)`
/// rather than through its admission, and the field the pin leaves alone because
/// its `return` comes first.
///
/// `SceneObjectPart.SetVelocity`'s guard is `pa == null || !pa.IsPhysical`
/// (2254-2257), and both write bodies `return` **before** `ParentGroup.Velocity
/// = pVel` (2262) and `root.AngularVelocity = pAngVel` (2287). Ferroan reaches
/// the same arm from the other side: `holds_actor` is the stored admission test
/// and not the worker's placement, so a root the placement never gave a body
/// passes the guard and the worker answers `Ok(false)` — which is the placement
/// shortfall `frame/run.rs` 183 logs and reconciles rather than failing on. The
/// review measured it: a physical-flagged root, its body removed, its state
/// confirmed absent, both setters issued, and both stored fields changed from
/// zero to `<3, -1, 0>`.
///
/// The body is taken away here through the production seam that takes one,
/// [`Physics::sync_scene_prims`], with an empty `place`, so the stored side
/// still says the part holds an actor and only the worker knows otherwise.
#[test]
fn a_root_the_worker_holds_no_body_answers_the_pins_void_and_stores_nothing() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    assert!(
        rig.physics
            .scene_prim_state(rig.root)
            .expect("the worker answers")
            .is_some(),
        "the rig placed no body, so there is nothing for this test to take away"
    );

    let placed = rig
        .physics
        .sync_scene_prims(vec![rig.root], vec![])
        .expect("the removal");
    assert_eq!(
        placed, 0,
        "the worker kept a body for the root it was told to drop"
    );
    assert!(
        rig.physics
            .scene_prim_state(rig.root)
            .expect("the worker answers")
            .is_none(),
        "the root still holds a body, so the write below would land"
    );
    assert!(
        rig.scene.objects.holds_actor(rig.root),
        "the stored side stopped holding an actor, so the guard and not the \
         worker's silence decides and this test proves nothing"
    );

    let stored_before = rig.stored(rig.root);
    for (name, func) in [
        ("llSetVelocity", SCENE_SET_VELOCITY),
        ("llSetAngularVelocity", SCENE_SET_ANGULAR_VELOCITY),
    ] {
        let call = rig.set(func, rig.root, [3.0, -1.0, 0.0], 0);
        assert_void(name, &rig.ask(&call));
    }
    assert_eq!(
        rig.stored(rig.root),
        stored_before,
        "a root with no body took a stored write the pin's guard returns before"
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

/// `SceneObjectPart.Velocity`'s actor test on a linkset member whose own bit is
/// clear. The getter refreshes `m_velocity` from the actor only inside
/// `actor != null && actor.IsPhysical` (1050-1058) and answers the field
/// otherwise (1059), and a member's `IsPhysical` is the **root's** bit:
/// `ApplyPhysics` is handed the root's effective flags for every member
/// (`SceneObjectGroup.cs` 3163-3178, over `GetEffectiveObjectFlags` at
/// `SceneObjectPart.cs` 2645-2651) and derives `isPhysical` from them (2350).
///
/// The review measured this state on a physical root whose child carried a clear
/// bit and a stored velocity of `<3, -1, 0>`: after one step the welded child's
/// actor reported `<0, 0, 0>` and its script received `<3, -1, 0>`, because
/// `Scene::motion` asked the addressed part's own stored bit while
/// [`crate::StoredScene::physics_prims`] had placed that part from the root's.
///
/// The expected figure is the worker's own readout of that body —
/// `ScenePrimState::velocity`, refilled from `JPH_BodyInterface_GetLinearVelocity`
/// on every drain, which is the pin's `actor.Velocity` and not a number this file
/// chose — and the stale cache is asserted to differ from it, so the comparison
/// has something wrong to refuse. The cache is the review's literal.
#[test]
fn a_child_with_a_clear_bit_reads_the_body_its_root_made() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_linkset_child_bit_clear()]);
    let child = rig.child();
    assert_ne!(child, rig.root, "the child resolved to the root");
    settle(&rig);

    // The five facts this test turns on, asserted rather than assumed: the group
    // is physical, the child's own bit is not, the child still holds an actor,
    // its cache is the review's literal, and the body's velocity is not that
    // cache — without the last one a read that answered the cache would pass.
    assert!(
        rig.scene
            .objects
            .root_uses_physics(child)
            .expect("the child resolves to its group's root"),
        "the group is not physical, so the guard under test decides nothing"
    );
    assert_eq!(
        rig.scene
            .objects
            .script_part(child)
            .expect("the child")
            .flags
            & crate::prim_flags::PHYSICS,
        0,
        "the child carries the Physics bit, so this is not the review's state"
    );
    assert!(
        rig.scene.objects.holds_actor(child),
        "the child holds no actor, so a handler that never reached the worker \
         would answer the cache and pass this test too"
    );
    let stale = rig.stored(child);
    assert_eq!(
        stale.0, VELOCITY_MASS_STALE,
        "the child's stored velocity is not the figure the review set"
    );
    let (linear, _) = rig.motion(child);
    assert_ne!(
        linear.map(f32::to_bits),
        stale.0.map(f32::to_bits),
        "the body and the cache agree at {linear:?}, so the read below proves \
         nothing about which of the two sources the handler took"
    );

    let vel = assert_vector(
        "llGetVel on the child",
        &rig.ask(&rig.read(SCENE_GET_VEL, child, &[])),
    );
    assert_turned("llGetVel on the child", vel, linear);
}

/// `SceneObjectGroup.GetMass`'s sum rule (`SceneObjectGroup.cs` 6504-6512) on a
/// linkset whose two parts carry masses a wide margin apart, which is the only
/// rig on which the rule is testable at all.
///
/// The pin sums every part's `GetMass` (`SceneObjectPart.cs` 2712-2716,
/// `pa is null ? 0 : pa.Mass`) over `m_parts.GetArray()` in store order, and
/// the two literals `MassScopeTests.cs` 29 gives — 1.25 and 2.5 — answer 3.75
/// from the **child** and 375 MKS from `llGetMassMKS` (`LSLSystemAPI.cs` 2378,
/// 2381). A linkset of two identical boxes cannot witness that rule: counting
/// the root's mass once per member, or taking the root alone, answers a number
/// that is still more than the root's own, and the review measured exactly that
/// mutation — it reddened all nineteen tests. Here the child is a twice-as-long
/// box, so the two parts' masses differ by a factor of two and every wrong rule
/// answers a different number.
///
/// The expected sum is read off the worker's own per-part readouts rather than
/// invented, so the test witnesses the rule and not a figure this file chose:
/// `ScenePrimState::mass` is the part's own (`OwnMass`, `native.rs` 1702-1704)
/// for a welded child, which is the figure the pin's `pa.Mass` answers for one.
#[test]
fn the_groups_mass_is_the_sum_of_unequal_parts() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_linkset_unequal()]);
    let child = rig.child();
    assert_ne!(child, rig.root, "the child resolved to the root");
    settle(&rig);

    let own = rig.state(rig.root).mass;
    let theirs = rig.state(child).mass;
    assert!(
        own > 0.0 && theirs > 0.0,
        "a part of the linkset answers no mass: {} and {}",
        own,
        theirs
    );
    assert_apart("the linkset's two parts", own, theirs);
    let sum = own + theirs;
    assert_apart(
        "the sum against the root counted once per member",
        sum,
        2.0 * own,
    );
    assert_apart("the sum against the root alone", sum, own);

    let from_root = assert_float(
        "llGetMass from the root",
        &rig.ask(&rig.read(SCENE_GET_MASS, rig.root, &[])),
    );
    let from_child = assert_float(
        "llGetMass from the child",
        &rig.ask(&rig.read(SCENE_GET_MASS, child, &[])),
    );
    assert_mass("llGetMass", from_root, sum);
    assert_eq!(
        from_root.to_bits(),
        from_child.to_bits(),
        "the child does not read the whole group"
    );

    let mks = assert_float(
        "llGetMassMKS",
        &rig.ask(&rig.read(SCENE_GET_MASS_MKS, rig.root, &[])),
    );
    assert_eq!(
        mks.to_bits(),
        (100.0 * from_root).to_bits(),
        "llGetMassMKS answered {mks} against a llGetMass of {from_root}"
    );

    let root_key = Uuid::from_u128(VELOCITY_MASS_ROOT_UUID)
        .hyphenated()
        .to_string();
    let child_key = Uuid::from_u128(VELOCITY_MASS_CHILD_UUID)
        .hyphenated()
        .to_string();
    let from_root_key = assert_float(
        "llGetObjectMass of the root's own key",
        &rig.ask(&rig.read(SCENE_GET_OBJECT_MASS, rig.root, &[root_key.as_str()])),
    );
    let from_child_key = assert_float(
        "llGetObjectMass of the child's own key",
        &rig.ask(&rig.read(SCENE_GET_OBJECT_MASS, rig.root, &[child_key.as_str()])),
    );
    assert_eq!(
        from_root_key.to_bits(),
        from_root.to_bits(),
        "llGetObjectMass of the root's key answered {from_root_key} against the \
         group's {from_root}"
    );
    assert_eq!(
        from_child_key.to_bits(),
        from_root.to_bits(),
        "llGetObjectMass of the child's key answered {from_child_key} against \
         the group's {from_root}, so the scope is a part's own and not the \
         group's"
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

/// Q889's one call carrying both halves of the row: the pin's physical branch
/// at `LSLSystemAPI.cs` 11220-11222 and the setter's actor write at
/// `SceneObjectPart.cs` 1115-1119, on a root the worker placed.
///
/// The gain is 0.5 so the two branches differ by a factor of two: 11222's
/// `axis * (spinrate * gain)` is `<0,0,1>` and 11223's `axis * spinrate` is
/// `<0,0,2>`. A handler that never learned the branch exists answers the
/// second; one that learned it but never reached the body answers the first
/// on the part and leaves the worker at rest. The two assertions below are
/// therefore two different mutations and not one fact stated twice.
#[test]
fn a_physical_root_spin_reaches_its_body_and_its_part() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    // Both facts the branch turns on, asserted rather than assumed, and the
    // body at rest so the landing below is the write's and not the rig's.
    assert!(
        rig.scene.objects.holds_actor(rig.root),
        "the root holds no actor, so the choice would fall to 11223 whatever \
         the handler computes"
    );
    assert_turned(
        "the root's body before the ask",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );

    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 0.5);
    assert_void("llTargetOmega on a physical root", &rig.ask(&call));

    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 1.0],
        "the part did not take 11222's `axis * (spinrate * gain)`"
    );
    assert_turned(
        "the body the spin reached",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );
    // The two readouts a script takes and a viewer sees, and the unsaved
    // `s_primOmegas` entry (11225) that makes PRIM_OMEGA's read answer the
    // gain this call asked for rather than the scene's.
    let omega = assert_vector(
        "llGetOmega on a physical root",
        &rig.ask(&rig.read(SCENE_GET_OMEGA, rig.root, &[])),
    );
    assert_turned("llGetOmega on a physical root", omega, [0.0, 0.0, 1.0]);
    assert_eq!(
        rig.scene.objects.prim_omega(rig.root),
        Some(([0.0, 0.0, 1.0], 2.0, 0.5)),
        "the omega record does not carry the write's own axis, rate and gain"
    );
}

/// The setter's third test, `ParentGroup.RootPart == this`
/// (`SceneObjectPart.cs` 1116), on a linkset the worker welded: a script in a
/// physical group's child names itself, and `UpdateAngularVelocity` reaches
/// the part and not the group.
///
/// The child's actor is not left alone by accident. `set_prim_angular` takes a
/// welded child's spin and stores it on the weld record without pushing a body
/// (`native.rs` 8602-8610), and the root's own ask at the foot of this test is
/// the witness that this rig's worker takes an angular write at all, so the
/// child's zero is 1116's test and not the rig's inability.
///
/// What this test does not do is witness the gate. Dropping `facts.is_root`
/// from the write gate reddens nothing over the whole scene library — 5167
/// passed, 1 ignored, 0 failed, measured at `4ef1160445` with that gate and
/// these assertions byte-unchanged since — because FIX 2's owed-spin branch
/// takes a child's ask into a store no synchronization sends for a part that
/// is not a root, so the ask is absorbed and nothing moves either side of the
/// gate. The wording this carried before drew the opposite conclusion from the
/// same `native.rs` fact, that a dropped third test "would move
/// `rig.motion(child)`"; the measurement refutes it, the assertion that would
/// make the guard observable is unwritten, and the gap stays open in the crate
/// entry rather than being papered over here.
#[test]
fn a_physical_groups_child_stores_its_spin_and_writes_no_body() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_linkset(
        [0.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0, 1.0],
    )]);
    settle(&rig);
    let child = rig.child();
    // The branch's two facts hold for the child too — `ApplyPhysicsToParts`
    // hands every member of the linkset the root's effective flags
    // (`SceneObjectGroup.cs` 3163-3178) — so it is the third test alone that
    // stops the write, and the weld that makes the child's actor readable.
    assert!(
        rig.scene.objects.holds_actor(child),
        "the child holds no actor, so 11223 would decide and this proves nothing"
    );
    assert!(
        rig.scene.objects.root_uses_physics(child).unwrap_or(false),
        "the child's root carries no Physics bit, so the branch is not what \
         this test turns on"
    );
    assert!(
        rig.state(child).welded,
        "the child was not welded into its root's compound, so its actor is a \
         body of its own and the write below would land"
    );
    assert_turned(
        "the child's actor before the ask",
        rig.motion(child).1,
        [0.0, 0.0, 0.0],
    );

    let call = rig.target_omega(child, [0.0, 0.0, 1.0], 2.0, 0.5);
    assert_void(
        "llTargetOmega from a script in a physical group's child",
        &rig.ask(&call),
    );

    assert_eq!(
        rig.stored(child).1,
        [0.0, 0.0, 1.0],
        "the addressed part did not take the spin the pin stores on it"
    );
    assert_turned(
        "the child's actor after the ask",
        rig.motion(child).1,
        [0.0, 0.0, 0.0],
    );
    assert_turned(
        "the root's body after the child's ask",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );
    assert_eq!(
        rig.stored(rig.root),
        ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        "the child's ask reached the root's own part"
    );

    // The same call on the root of this same rig.
    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 0.5);
    assert_void("llTargetOmega on the linkset's root", &rig.ask(&call));
    assert_turned(
        "the root's body after the root's own ask",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );
}

/// 11223's gain-of-zero stop is the **else** branch's, so on a physical root
/// the stop rides 11222's rate: `axis * (spinrate * 0)` is the zero vector,
/// and the body takes it through the same write the spin took.
///
/// The first call is what makes the second one a stop rather than a no-op:
/// the body is turning at `<0,0,2>` before the gain of zero arrives, so a
/// handler that skipped the write whenever the omega came out zero leaves it
/// turning and this reddens.
#[test]
fn a_gain_of_zero_stops_a_physical_root_through_the_rate() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);

    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 1.0);
    assert_void("llTargetOmega on a physical root", &rig.ask(&call));
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 2.0],
        "the first spin did not land, so the stop below has nothing to stop"
    );
    assert_turned(
        "the body the first spin reached",
        rig.motion(rig.root).1,
        [0.0, 0.0, 2.0],
    );

    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 0.0);
    assert_void("llTargetOmega with a gain of zero", &rig.ask(&call));
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 0.0],
        "the gain of zero did not stop the physical branch"
    );
    assert_turned(
        "the body the gain of zero stopped",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );
}

/// The row's second caller: `PRIM_OMEGA` through `llSetPrimitiveParams`
/// (8057-8070), which reaches the same `PrimTargetOmega` body
/// (`LSLSystemAPI.cs` 11218-11226) and therefore the same branch, the same
/// `NotEqual` gate and the same actor write as `llTargetOmega`.
#[test]
fn the_primitives_param_rule_takes_the_same_branch_and_write() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    let call = SceneCall {
        func: SCENE_SET_PRIMITIVE_PARAMS,
        owner: SceneOwner::Local(u64::from(rig.root)),
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: SceneArgs {
            texts: Vec::new(),
            ints: Vec::new(),
            floats: Vec::new(),
            vectors: Vec::new(),
            rotations: Vec::new(),
            lists: vec![vec![
                ListValue::Int(crate::prim_params::PRIM_OMEGA),
                ListValue::Vector([0.0, 0.0, 1.0]),
                ListValue::Float(2.0),
                ListValue::Float(0.5),
            ]],
        },
    };
    assert_void(
        "llSetPrimitiveParams with PRIM_OMEGA on a physical root",
        &rig.ask(&call),
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 1.0],
        "the rule did not take 11222's branch"
    );
    assert_turned(
        "the body the rule reached",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );
}

/// The setter's guard (1110-1113) runs **before** the actor write (1118), so a
/// non-finite omega reaches the body as the zero the guard put in its place —
/// and not as a refusal, and not as the spin the part held before.
///
/// This is the one place the two seams could disagree with nobody the wiser:
/// Ferroan's angular setter refuses a value that is not a number
/// (`native.rs` 8596-8601, carrying the guard the physics crate cites at
/// `JoltPrim.cs` 1594-1605 at Pin9, the same setter at Pin10 1810-1821) and
/// answers `Ok(false)`, which this row's write reads as the pin's `pa == null`
/// arm and does nothing about. A handler that handed it the raw
/// omega would leave the body turning at `<0,0,2>` under a part that had
/// stopped, and would raise `physics.prim-finite` on a call the pin answers
/// with its void.
#[test]
fn a_non_finite_axis_stores_zero_and_pushes_zero_to_the_body() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);

    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 1.0);
    assert_void("llTargetOmega on a physical root", &rig.ask(&call));
    assert_turned(
        "the body before the non-finite ask",
        rig.motion(rig.root).1,
        [0.0, 0.0, 2.0],
    );

    let call = rig.target_omega(rig.root, [f32::NAN, 0.0, 0.0], 2.0, 1.0);
    assert_void(
        "llTargetOmega with a NaN axis on a physical root",
        &rig.ask(&call),
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 0.0],
        "the part did not take the zero the guard replaces a NaN with"
    );
    assert_turned(
        "the body a NaN axis reached",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );
}

/// A region with no worker holds no `PhysActor`, which is the pin's
/// module-less region and the state `lookat.txt`'s physical section was
/// recorded in: its `actor root` line names a `NullPhysicsActor`
/// (`PhysicsActor.cs` 218-220, 783-787) whose `IsPhysical` is hardcoded
/// false. So 11220's test fails there and 11223 answers `axis * spinrate` —
/// `<0,0,2>` over a gain of 0.5, the figure the recording carries and the one
/// `lookat_replay.rs` names as its single divergence from a region that
/// places bodies.
#[test]
fn a_region_with_no_worker_takes_the_else_branch_and_writes_no_body() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 0.5);
    let answer = rig.scene.scene_call(&call, None, None);
    assert_void("llTargetOmega with no worker", &answer);
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 2.0],
        "the branch a worker-less region takes is not 11223's"
    );
    assert_turned(
        "the body a worker-less region wrote",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );
}

/// One `llSetPrimitiveParams` call over a flat rule list, the shape
/// [`physics_then_omega`] carries and the shape a script's own list has: the
/// walk slices the rules by their counts (`prim_params::set_walk`), so the
/// values arrive as LSL names them and not as one list per rule. The FIX 2
/// tests below need lists this builder does not name — a rule on its own, and
/// the same rule twice around a spin — so they build them here.
fn params(host: u32, list: Vec<ListValue>) -> SceneCall {
    SceneCall {
        func: SCENE_SET_PRIMITIVE_PARAMS,
        owner: SceneOwner::Local(u64::from(host)),
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: SceneArgs {
            texts: Vec::new(),
            ints: Vec::new(),
            floats: Vec::new(),
            vectors: Vec::new(),
            rotations: Vec::new(),
            lists: vec![list],
        },
    }
}

/// One `llSetPrimitiveParams` call carrying the flat rule list the review's
/// probe sent: `PRIM_PHYSICS` and then `PRIM_OMEGA`, in that order, as one list.
/// The walk slices the rules itself (`prim_params::set_walk`), so the two rules
/// arrive as the six values LSL names them and not as two lists.
fn physics_then_omega(host: u32, gain: f32) -> SceneCall {
    SceneCall {
        func: SCENE_SET_PRIMITIVE_PARAMS,
        owner: SceneOwner::Local(u64::from(host)),
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: SceneArgs {
            texts: Vec::new(),
            ints: Vec::new(),
            floats: Vec::new(),
            vectors: Vec::new(),
            rotations: Vec::new(),
            lists: vec![vec![
                ListValue::Int(crate::prim_params::PRIM_PHYSICS),
                ListValue::Int(1),
                ListValue::Int(crate::prim_params::PRIM_OMEGA),
                ListValue::Vector([0.0, 0.0, 1.0]),
                ListValue::Float(2.0),
                ListValue::Float(gain),
            ]],
        },
    }
}

/// Q889's review FIX 1: a physics change the region refuses must not scale the
/// spin.
///
/// `physical_prim` off is `Scene.PhysicalPrims` false, and
/// `DoPhysicsPropertyUpdate` returns at `SceneObjectPart.cs` 2499-2500 **before**
/// the actor turns physical, so the PRIM_PHYSICS rule leaves the flag set and the
/// actor nonphysical. `PrimTargetOmega` then tests the **addressed** actor at
/// `LSLSystemAPI.cs` 11220-11222 and takes the else branch at 11223: with the
/// gain 0.5 not zero that is `axis * spinrate`, `<0,0,2>`, and not 11222's
/// `axis * (spinrate * gain)`, `<0,0,1>`.
///
/// Both expectations are the pin's two lines and not figures this file computed:
/// 2499-2500 refuses the actor change, and 11222-11223 decides the branch from
/// the actor it finds. The rig's box starts nonphysical, so the placement ran
/// with a static body whether or not the region's switch was already off —
/// `StoredScene::physics_prims` reads the part's own flags and not that switch,
/// which only [`StoredScene::set_physical_prims`]'s reader at
/// `track_actor_edits` (3487-3493) consults.
#[test]
fn a_refused_physics_change_takes_the_else_branch() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    rig.scene.objects.set_physical_prims(false);
    settle(&rig);
    // The two facts the branch turns on, before the rule: no physics bit, and an
    // actor the region would refuse to make physical.
    assert!(
        !rig.scene
            .objects
            .root_uses_physics(rig.root)
            .unwrap_or(false),
        "the rig's box already carries the physics bit, so this is not the \
         refused change the review measured"
    );
    assert!(
        rig.scene.objects.holds_actor(rig.root),
        "the box holds no actor, so 11220's first test already fails and the \
         refused change is not what this turns on"
    );
    assert_turned(
        "the actor before the refused change",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );

    let call = physics_then_omega(rig.root, 0.5);
    assert_void(
        "llSetPrimitiveParams with PRIM_PHYSICS and PRIM_OMEGA under physical_prim off",
        &rig.ask(&call),
    );

    // The flag the rule stores, and the actor the region refused to change.
    assert!(
        rig.scene
            .objects
            .root_uses_physics(rig.root)
            .unwrap_or(false),
        "the rule did not store the physics flag, so the branch below was never \
         in question"
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 2.0],
        "a refused physics change scaled the spin: 11222's `axis * (spinrate * \
         gain)` answered `<0,0,1>`'s place, where the pin's 11223 answers `axis \
         * spinrate`"
    );
    assert_turned(
        "the actor a refused physics change left alone",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );
}

/// Q889's review FIX 3: a gain-zero stop must not leave a physical root spinning
/// indefinitely, and the unsaved record must carry what the pin reads back.
///
/// The review's setup is a rotational impulse and one physics step: the body
/// turns and the part's cache is the zero it was loaded with, because the pin's
/// cache is refreshed **only when it is read** (`SceneObjectPart.cs` 1085-1087's
/// own note over the getter at 1097-1107). Ferroan's worker seam stands in for
/// the impulse — `set_scene_prim_angular` writes the body and leaves the part's
/// cache alone, exactly as `llApplyRotationalImpulse` reaches the actor and not
/// `m_angularVelocity`.
///
/// Then two consecutive stops. The pin's first one skips `UpdateAngularVelocity`'s
/// `NotEqual` gate at 1081-1082 — the cache is zero and the omega is zero — and
/// still reads `part.AngularVelocity` at `LSLSystemAPI.cs` 11225, whose getter
/// refreshes the root's cache from the actor at 1104 and answers it, so the
/// record takes the body's live figure. The second one's gate now compares a
/// moving cache against zero, writes, and the actor stops.
///
/// The expectation is those three lines and not a figure computed here: the
/// first stop's record is the actor's own readout, and the second stop's is zero.
#[test]
fn a_gain_of_zero_stop_refreshes_the_cache_and_stops_the_body_on_the_second() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(true, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    // The impulse and the one step: the body turns, the part's cache does not.
    rig.physics
        .set_scene_prim_angular(rig.root, [0.0, 0.0, 3.0])
        .expect("the impulse reached the worker");
    settle(&rig);
    let moving = rig.motion(rig.root).1;
    assert!(
        moving[2].abs() > 1.0,
        "the body did not survive the impulse and the step, so the stop below \
         has nothing to stop"
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 0.0],
        "the part's cache is not the zero the review's probe found, so the gate \
         below is not what this test turns on"
    );

    // The first stop: the gate skips, and 11225's read refreshes the cache.
    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 0.0);
    assert_void("the first gain of zero", &rig.ask(&call));
    let after_first = rig.motion(rig.root).1;
    assert!(
        after_first[2].abs() > 1.0,
        "the first stop moved the body, where the pin's skipped gate at 1081- \
         1082 writes nothing"
    );
    let set = rig
        .scene
        .objects
        .omega_set(rig.root)
        .expect("the first stop recorded no omega entry");
    for (component, expected) in set.omega.iter().zip(after_first) {
        assert!(
            (component - expected).abs() <= 1e-4,
            "11225's read did not reach the record: it holds {:?}, where the \
             actor answers {after_first:?}",
            set.omega
        );
    }
    assert_eq!(
        rig.stored(rig.root).1,
        after_first,
        "1104's refresh did not reach the part's cache, so the second stop's \
         gate would compare the zero it compares now"
    );

    // The second stop: the gate now sees a moving cache and writes.
    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 0.0);
    assert_void("the second gain of zero", &rig.ask(&call));
    assert_turned(
        "the body the second gain of zero stopped",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 0.0],
        "the second stop did not store the zero the pin's setter assigns"
    );
}

/// Q889's review FIX 2: enabling physics and setting spin in one call must land
/// the spin on the body the flag rule made, and the body must still hold it
/// after the frame's synchronization.
///
/// Pin10 updates the existing actor **during** the flag rule
/// (`SceneObjectPart.cs` 5004 over 2541, `JoltPrim.IsPhysical` 1368-1400 and
/// its `RecreateBody` at 1399), before the omega rule runs at
/// `LSLSystemAPI.cs` 8068, so the write at 1118 reaches a dynamic body.
/// Ferroan's flag rule stores the flags and leaves the worker's body static, so
/// the write reached the static one and the next `sync_prim_bodies` replaced it
/// — the record's dynamics differ, which is neither a material, a shape nor a
/// buoyancy change, so the body is removed and placed again at the worker's own
/// zero (`frame/run.rs` 175).
///
/// The fix is the owed spin: the rule stores the value in the scene when the
/// body the frame's record holds is still the static one, and the placement
/// sends it for the roots it placed as dynamic, in the same synchronization and
/// before the step. The expectation is the pin's order and the figure the
/// review's Pin9 run took: the actor took Z=1.
#[test]
fn enabling_physics_and_spinning_in_one_call_lands_on_the_new_body() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    assert!(
        rig.scene.objects.holds_actor(rig.root),
        "the box holds no actor, so the flag rule's recreate has nothing to \
         update and this proves nothing"
    );
    // The body the record holds is the static one, which is what makes the spin
    // below owed rather than written: the rig placed this box before any rule
    // ran, and nothing but a synchronization replaces it.
    assert_turned(
        "the body before the one call",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );

    let call = physics_then_omega(rig.root, 0.5);
    assert_void(
        "llSetPrimitiveParams with PRIM_PHYSICS and PRIM_OMEGA in a physical region",
        &rig.ask(&call),
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 1.0],
        "the part did not take 11222's branch, so the body below has nothing to \
         hold"
    );

    // The frame's own placement pass, which is where the review's probe found
    // the body replaced.
    rig.resync();
    assert_turned(
        "the body after the frame's synchronization",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );
}

/// The reverse order, and the pin's answer to it: a spin written **before**
/// physics is turned on does not reach the body the placement makes.
///
/// At `llTargetOmega` the addressed actor is not physical yet, so
/// `PrimTargetOmega` takes 11223's else branch and the setter stores the cache
/// and writes no actor — 1115-1119's second test fails. The `PRIM_PHYSICS` rule
/// that follows turns the actor physical (`SceneObjectPart.cs` 5004 over 2541)
/// and `JoltPrim.IsPhysical`'s `RecreateBody` (1399) builds the new body with
/// `desc.AngularVelocity = ToS(_rotationalVelocity)` (574), and
/// `_rotationalVelocity` is the zero it has always been, because nothing ever
/// wrote it. So the part holds `<0,0,2>` — 11223's `axis * spinrate`, the gain
/// playing no part in it — and the body stands at rest.
///
/// Ferroan agrees by owing nothing: the rule's `physical` test is
/// `actor_is_physical`, false here, so neither the body write nor the owed store
/// runs, and the placement places a body at the worker's own zero. A handler
/// that owed a spin whatever the actor's state answered would turn this body and
/// redden.
#[test]
fn a_spin_written_before_physics_is_on_does_not_reach_the_new_body() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    assert!(
        !rig.scene.objects.actor_is_physical(rig.root),
        "the box's actor is already physical, so 11220's first test would pass \
         and this is not the reverse order"
    );

    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 0.5);
    assert_void("llTargetOmega before physics is on", &rig.ask(&call));
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 2.0],
        "11223's else branch did not store `axis * spinrate`, which is the \
         figure the part holds while the body stands still"
    );
    assert_turned(
        "the static body before the flag rule",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );

    // The flag rule alone, in a call of its own, and the placement after it.
    let call = params(
        rig.root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(1),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_PHYSICS alone",
        &rig.ask(&call),
    );
    rig.resync();

    assert_turned(
        "the body the placement made, after a spin written before it",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 2.0],
        "the placement disturbed the part's cache, which the pin's recreate does \
         not: `_rotationalVelocity` is the actor's and `m_angularVelocity` is \
         the part's"
    );
}

/// Q889's review FIX 2 on a linkset's root: the owed spin is sent for the root
/// the placement made dynamic, and the body it reaches is the compound the whole
/// linkset was welded into.
///
/// The pin's shape here is a group edit, which is why the owed value is keyed by
/// the root and sent for the root: `UpdatePrimFlags` turns every member's actor
/// and recreates the root's compound (`JoltPrim.RebuildCompoundNow`,
/// 2070-2131), and the omega rule's 1118 write has no member of its own to
/// carry — `SceneObjectPart.cs` 1116's `ParentGroup.RootPart == this`. The rig
/// is a linkset with the `Physics` bit clear on both parts, so the placement the
/// flag rule asks for is the one that makes the compound.
#[test]
fn a_linksets_root_is_owed_the_spin_and_its_compound_takes_it() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_linkset_static()]);
    settle(&rig);
    let child = rig.child();
    assert!(
        rig.scene.objects.holds_actor(rig.root),
        "the linkset's root holds no actor, so the flag rule's recreate has \
         nothing to update and this proves nothing"
    );
    assert_turned(
        "the static compound's root before the one call",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );

    let call = physics_then_omega(rig.root, 0.5);
    assert_void(
        "llSetPrimitiveParams with PRIM_PHYSICS and PRIM_OMEGA on a static linkset",
        &rig.ask(&call),
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 1.0],
        "the part did not take 11222's branch, so the body below has nothing to \
         hold"
    );

    rig.resync();
    // Read at the placement, before any step: the compound's damping has not
    // touched the spin the owed value reached.
    assert_turned(
        "the root's body the placement made",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );
    // The weld is the drain's and not the placement's (`native.rs`'s `rebuild`,
    // reached through `dirty_roots`), so the compound exists after a step and
    // not at the placement above. That step's damping is why the figure above is
    // read before it and this one is bounded and not compared: a body turning
    // under the worker's own damping answers a little under what it was given.
    settle(&rig);
    assert!(
        rig.state(child).welded,
        "the child was not welded into its root's compound, so the root's body \
         is a lone body and the owed spin reached that and not the linkset's"
    );
    let spun = rig.motion(rig.root).1;
    assert!(
        spun[2] > 0.99,
        "the compound does not hold the spin the placement sent: it answers \
         {spun:?} one step after the weld"
    );
}

/// Q889's review FIX 2's third drop: physics turned off again **before** the
/// synchronization drops the owed spin, and the figure the pin's actor holds in
/// that case is zero, which is what the drop keeps.
///
/// `JoltPrim.IsPhysical`'s setter returns while the state does not change
/// (1373) and, turning it off, zeroes `_rotationalVelocity` (1386) inside its
/// `if (!value)` arm (1377) under `_awayLock`; the `RecreateBody` that follows
/// (1399) then builds the static body with
/// `desc.AngularVelocity = ToS(_rotationalVelocity)` (574). An owed spin carried
/// into the body a later placement makes would therefore be a spin the pin does
/// not give it.
///
/// Q889's review FIX 3 (29 December, second round): the part's own cache goes
/// with the actor on this transition, and this is the test that reads it.
/// `DoPhysicsPropertyUpdate` calls `Stop()` at `SceneObjectPart.cs` 2517
/// **before** it clears the actor's physical state at 2525, and `Stop()`
/// (5948-5954) assigns zero to `AngularVelocity` at 5951 — which through the
/// setter (1108-1120) clears the part's cache at 1111 and 1113 as well as the
/// actor's, and per part and not per root, since those two assignments sit above
/// the `ParentGroup.RootPart == this` gate at 1116. A part that kept `<0,0,1>`
/// would answer the next omega rule's `NotEqual` at 1081 with a figure the pin's
/// part no longer holds, so the last leg below asks for that spin again and the
/// body has to turn: the gate admits only from a zero.
///
/// The middle of the test is what makes the drop observable rather than a read of
/// the store: turning physics back on places a body, and that body must be at
/// rest under a part the same `Stop()` cleared.
#[test]
fn physics_off_again_before_the_synchronization_drops_the_owed_spin() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);

    // One call, the three rules in the order a script that changed its mind
    // would send them: physics on, the spin, physics off again.
    let call = params(
        rig.root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(1),
            ListValue::Int(crate::prim_params::PRIM_OMEGA),
            ListValue::Vector([0.0, 0.0, 1.0]),
            ListValue::Float(2.0),
            ListValue::Float(0.5),
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(0),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_PHYSICS, PRIM_OMEGA and PRIM_PHYSICS off \
         in one call",
        &rig.ask(&call),
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 0.0],
        "the part kept the spin `Stop()` (2517, assigning zero at 5951) clears, \
         so the next omega rule would compare against a figure the pin's part no \
         longer holds"
    );
    assert!(
        !rig.scene
            .objects
            .root_uses_physics(rig.root)
            .unwrap_or(false),
        "the last rule did not clear the physics bit, so the actor was never \
         turned off, no `Stop()` ran and nothing was owed to drop"
    );

    // The placement this call's own state asks for: the record is the static one
    // it started as, so the keep branch takes it and no body is placed.
    rig.resync();
    assert_turned(
        "the body after the synchronization the off state asks for",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );

    // Physics back on, alone, and the placement after it.
    let call = params(
        rig.root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(1),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_PHYSICS on, after the off",
        &rig.ask(&call),
    );
    rig.resync();
    assert_turned(
        "the body the physics-on placement made, after a spin owed and dropped",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 0.0],
        "the placement disturbed the part's cache, which the pin's recreate does \
         not touch and which `Stop()` at 2517 had already zeroed"
    );

    // The consequence the review names, and the leg that keeps the first
    // assertion from reading a part that never held a spin at all: the next omega
    // rule compares against this cache (1081). A part that still held `<0,0,1>`
    // would find the requested figure equal, skip the setter and leave this body
    // at rest; the zero `Stop()` wrote lets it through, and the write reaches the
    // dynamic body directly because the placement above already made one.
    let call = params(
        rig.root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_OMEGA),
            ListValue::Vector([0.0, 0.0, 1.0]),
            ListValue::Float(2.0),
            ListValue::Float(0.5),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_OMEGA, after the physics-on placement",
        &rig.ask(&call),
    );
    rig.resync();
    assert_turned(
        "the body after an omega rule the zeroed cache let through",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );
}

/// A second synchronization sends nothing: the owed spin leaves the store with
/// the placement that sends it, and a root placed as dynamic again after that is
/// placed at the worker's own zero.
///
/// The witness is the `PRIM_PHANTOM` rule between the two synchronizations. A
/// phantom flip is not a material, a shape or a buoyancy change, so the record
/// differs and the placement removes the body and places it again — the keep
/// branches are the only ones that do not — which puts the root back among the
/// roots this call placed with a dynamic body, the one place an owed value could
/// be sent a second time. A frame that peeked at the store instead of taking
/// from it would turn this body and redden here.
#[test]
fn a_second_synchronization_sends_no_owed_spin_again() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);

    let call = physics_then_omega(rig.root, 0.5);
    assert_void(
        "llSetPrimitiveParams with PRIM_PHYSICS and PRIM_OMEGA in a physical region",
        &rig.ask(&call),
    );
    rig.resync();
    assert_turned(
        "the body the first synchronization placed",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );

    let call = params(
        rig.root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_PHANTOM),
            ListValue::Int(1),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_PHANTOM alone",
        &rig.ask(&call),
    );
    rig.resync();
    assert_turned(
        "the body the second synchronization placed",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 1.0],
        "the second placement disturbed the part's cache, which the pin's \
         recreate does not: the owed spin is the body's and the body is gone"
    );
}

/// Q889's review FIX 1 of the second round (29 December) and FIX 4 of the third
/// round (30 December): a root that loses its actor owes no spin to the
/// replacement the next placement makes, and the cache that would suppress the
/// restart goes with it.
///
/// The review's rule list is the four rules a script that changed its mind
/// sends: physics on, the spin, phantom on, physics off again. The last of them
/// lands in the actor-**removal** branch and not in the physics-off transition
/// the owed spin was already dropped at, and the difference is which term of
/// `actor_clamps_scale` (462-482) answers false: with the phantom bit set and
/// the physics bit clear it is `(!phantom || physical || volume)`, so the root
/// clamps no scale and holds no actor at all. That is `SceneObjectPart.cs`
/// 4974-4984, whose `Stop()` and `RemoveFromPhysics()` take the actor away, and
/// whose 4990-4992 builds a **fresh** one when physics comes back — a fresh
/// actor, whose spin is zero, so the owed value must not survive into the body
/// it makes. The review's probe read Z=1 there and this reads Z=0.
///
/// `Stop()` at 4977 takes the part's own cache with the actor. 5951 assigns
/// `AngularVelocity = Vector3.Zero`, and the setter (1108-1120) writes the cache
/// at 1113 whatever the actor holds — 1116's root test gates the **actor** write
/// and nothing above it. A cache left holding `<0,0,1>` is what decides the next
/// omega comparison at 1081, so the restart the review's probe sent — physics
/// back on and the same spin once more — compares equal, writes nothing, and
/// leaves the replacement body at rest under a part that reads as spinning. The
/// pin passes 1081 and writes Z=1 at 1118.
///
/// Both restart outcomes are expectations here and neither is a figure computed
/// for this test: enabling physics **alone** leaves the replacement at rest, and
/// repeating the spin explicitly starts it. The second half is the review's
/// probe; the first is what keeps the owed-spin drop from being answered by a
/// body that turns on its own.
///
/// The zeroing is 4974's and not this whole branch's. `!keeps_actor` is
/// **broader** than the pin's 4974 condition — `actor_clamps_scale`'s
/// `!collidable` term has no counterpart there, where `CollidablePrims` false
/// falls to the else at 4986 and runs no `Stop()` — so the cache goes only where
/// 4974's own terms hold, which `prim_flags_stops` answers and which this
/// rig's collidable prims cannot hide. [docs/found/Q889.md](../../../../../docs/found/Q889.md)
/// records the two divergences that remain.
#[test]
fn a_root_that_loses_its_actor_owes_no_spin_to_its_replacement() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    assert!(
        rig.scene.objects.holds_actor(rig.root),
        "the box holds no actor to begin with, so the removal branch below is \
         not the one the review measured"
    );

    // One call, the four rules in the order the review's probe sent them.
    let call = params(
        rig.root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(1),
            ListValue::Int(crate::prim_params::PRIM_OMEGA),
            ListValue::Vector([0.0, 0.0, 1.0]),
            ListValue::Float(2.0),
            ListValue::Float(0.5),
            ListValue::Int(crate::prim_params::PRIM_PHANTOM),
            ListValue::Int(1),
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(0),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with physics, spin, phantom and physics off in one \
         call",
        &rig.ask(&call),
    );
    // The two facts the branch turns on: the spin was owed, and the root now
    // clamps no scale, so the actor is gone rather than turned off.
    assert!(
        !rig.scene.objects.holds_actor(rig.root),
        "the root still holds an actor after the phantom rule, so this took the \
         physics-off transition at 2517 and not the removal branch at 4974"
    );
    // 5951's assignment reached the part: the spin the rule above owed is in the
    // store no more, and the cache the next comparison reads is zero. The review's
    // probe read `<0,0,1>` here and the restart below failed on it.
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 0.0],
        "the part kept the cache 4977's `Stop()` zeroes at 5951, so the spin it \
         owed is still there to answer the restart equal"
    );

    rig.resync();

    // Physics back on, alone, and the placement after it: the replacement actor.
    let call = params(
        rig.root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(1),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_PHYSICS on, after the actor was removed",
        &rig.ask(&call),
    );
    rig.resync();
    assert_turned(
        "the body the replacement actor made, after a spin owed to an actor that \
         is gone",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );

    // The same spin, asked for once more on its own. 1081's comparison now meets
    // the zero 5951 left, admits the write, and 1118 puts it on the replacement
    // body. A cache still holding `<0,0,1>` answers equal here and the body stays
    // at rest under a part that reads as spinning: the review's probe, read after
    // its second synchronization.
    let call = params(
        rig.root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_OMEGA),
            ListValue::Vector([0.0, 0.0, 1.0]),
            ListValue::Float(2.0),
            ListValue::Float(0.5),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_OMEGA alone, after physics came back",
        &rig.ask(&call),
    );
    rig.resync();
    assert_turned(
        "the replacement body under the spin asked for once more",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );
}

/// Q889's review FIX 2 of the second round (29 December): an equal visual spin
/// must not suppress two successive physical writes.
///
/// The review's rule list is a visual spin, the physics rule, and the **same**
/// physical spin twice: `<0,0,1>` at rate 1 while the actor is nonphysical is
/// 11223's `axis * spinrate`, `<0,0,1>`, and `<0,0,1>` at rate 2 with gain 0.5
/// is 11222's `axis * (spinrate * gain)`, the same `<0,0,1>`. Both physical
/// requests therefore compare equal to the cache the visual write left and skip
/// `UpdateAngularVelocity`'s gate at 1081 — which is the pin's shape too, and
/// not the bug. What differs is the read at 11225 that follows each one: the
/// pin's getter (1101-1105) refreshes the cache **from the actor**, and the
/// actor by then is the one the physics rule's `RecreateBody` (1399) just made,
/// holding zero, so the first request leaves the cache at zero and the second
/// finds it unequal and writes Z=1. Ferroan read the branch's own product on a
/// skipped gate, so both requests skipped and the body stood at rest.
///
/// The expectation is those three lines and not a figure computed here: the
/// body holds Z=1 after the synchronization, and the part holds the same figure
/// the pin's second write leaves at 1113.
#[test]
fn an_equal_visual_spin_does_not_suppress_two_successive_physical_writes() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    assert_turned(
        "the static body before the one call",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );

    let call = params(
        rig.root,
        vec![
            // 11223's else branch: the actor is not physical yet.
            ListValue::Int(crate::prim_params::PRIM_OMEGA),
            ListValue::Vector([0.0, 0.0, 1.0]),
            ListValue::Float(1.0),
            ListValue::Float(1.0),
            // The flag rule, which is what makes the next two physical.
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(1),
            // 11222's branch twice, both products `<0,0,1>`.
            ListValue::Int(crate::prim_params::PRIM_OMEGA),
            ListValue::Vector([0.0, 0.0, 1.0]),
            ListValue::Float(2.0),
            ListValue::Float(0.5),
            ListValue::Int(crate::prim_params::PRIM_OMEGA),
            ListValue::Vector([0.0, 0.0, 1.0]),
            ListValue::Float(2.0),
            ListValue::Float(0.5),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with a visual spin, physics, and the same physical \
         spin twice",
        &rig.ask(&call),
    );
    assert!(
        rig.scene.objects.actor_is_physical(rig.root),
        "the actor is not physical, so the two requests below took 11223 and \
         this is not the equal-visual-spin case"
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 1.0],
        "the part did not take the second request's write, which is the whole of \
         what 1104's refresh buys the gate"
    );

    rig.resync();
    assert_turned(
        "the body after the synchronization, under two equal physical requests",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );
}

/// Q889's self-review finding of the third round (29 December): an owe an
/// **earlier** rule queued is the figure the placement will hand this root's
/// body, and 11225's read must answer that and not the fresh actor's zero.
///
/// [`an_equal_visual_spin_does_not_suppress_two_successive_physical_writes`]
/// covers the review's own probe, where the physics rule comes **after** the
/// visual spin, so nothing is owed when the first physical request skips and the
/// actor the placement makes really is a fresh one holding zero. This list puts
/// the flag rule **first**, which is what makes both omega rules physical: the
/// first queues `<0,0,1>` and leaves it in the store, and the second, equal one
/// skips 1081's gate with a `queued` local that is this call's alone. The owe is
/// still there when [`VelocityMassRig::resync`] places the body and hands it
/// `<0,0,1>`, so a read-back answering zero leaves the part reading zero under a
/// body that is turning, and the next equal request would then compare against a
/// figure the actor does not hold — the stale cache the pin's `Stop()` path
/// clears, reached from the other direction.
///
/// At the pin the actor exists from the flag rule's `RecreateBody`
/// (`JoltPrim.cs` 1399) and holds the spin the first omega rule wrote at 1118,
/// so the second rule's read at `LSLSystemAPI.cs` 11225 — the getter at
/// `SceneObjectPart.cs` 1104, refreshing from the actor and not from the
/// branch's product — answers `<0,0,1>` and the cache keeps it. **The
/// expectation is those three figures and not one computed here**: the part's
/// cache, the record's `omega` and the body all agree at `<0,0,1>`.
#[test]
fn an_owed_spin_an_earlier_rule_queued_is_the_figure_the_read_answers() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    assert_turned(
        "the static body before the one call",
        rig.motion(rig.root).1,
        [0.0, 0.0, 0.0],
    );

    let call = params(
        rig.root,
        vec![
            // The flag rule first, which is what makes both omega rules physical.
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(1),
            // 11222's branch twice, both products `<0,0,1>`: the first queues the
            // owe, the second compares equal to the cache and skips 1081's gate.
            ListValue::Int(crate::prim_params::PRIM_OMEGA),
            ListValue::Vector([0.0, 0.0, 1.0]),
            ListValue::Float(2.0),
            ListValue::Float(0.5),
            ListValue::Int(crate::prim_params::PRIM_OMEGA),
            ListValue::Vector([0.0, 0.0, 1.0]),
            ListValue::Float(2.0),
            ListValue::Float(0.5),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with physics, then the same physical spin twice",
        &rig.ask(&call),
    );
    assert!(
        rig.scene.objects.actor_is_physical(rig.root),
        "the actor is not physical, so both omega rules took 11223 and this is \
         not the owed-spin case"
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 1.0],
        "the part did not keep the spin the pin's actor holds after 1118, so \
         1104's refresh has no figure to answer on the second rule"
    );
    let set = rig
        .scene
        .objects
        .omega_set(rig.root)
        .expect("the second omega rule recorded no omega entry");
    assert_eq!(
        set.omega,
        [0.0, 0.0, 1.0],
        "11225's read did not answer the figure the placement will hand the body, \
         so the part reads zero under a body the synchronization is about to turn"
    );

    rig.resync();
    assert_turned(
        "the body after the synchronization, under an owe an earlier rule queued",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );
}

/// The first-pass review's check 4 of 29 December: FIX 3's `stopped` list is per
/// **part**, and the half of it that is not the root had no test. The pin's
/// `DoPhysicsPropertyUpdate` runs per part, so `Stop()` at
/// `SceneObjectPart.cs` 2517 reaches a child of a physical group too, and its
/// `AngularVelocity = Vector3.Zero` at 5951 assigns the part's cache at 1111 and
/// 1113 for whichever part it met — those two assignments sit **above** the
/// `ParentGroup.RootPart == this` gate at 1116, and that gate withholds the
/// actor's write at 1118 alone. [`crate::StoredScene::track_actor_edits`]
/// therefore answers every part whose physical actor the edit takes away, root
/// and child alike, and [`crate::StoredScene::zero_angular_velocity_silent`]
/// runs over the whole list once the store has landed.
///
/// The rig is the welded linkset both halves of that list need. The child holds
/// an actor and is welded into the root's compound, so the `Actor::Physical`
/// entry the transition reads is one a member really carries, and the child takes
/// a spin of its own through `llTargetOmega` — 1116's third test leaves that spin
/// on the part and off every body, so the cache is the only place it lives. The
/// root takes the same product, which 1116 admits and its body turns under, so
/// the two zeros at the end are two parts that each held a spin and not one fact
/// asserted twice.
///
/// What a wrong implementation costs: a `stopped` list gated on `is_root` leaves
/// the child holding `<0,0,1>` under an actor that is no longer physical and
/// reddens here while [`physics_off_again_before_the_synchronization_drops_the_owed_spin`]
/// stays green on its single-prim rig; a list that never ran at all reddens both.
/// Neither reads a body after a synchronization, because the cache is the
/// readout this fix turns on and the bodies go at the next one.
#[test]
fn a_child_of_a_physical_group_loses_its_cache_with_its_actor() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_linkset(
        [0.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0, 1.0],
    )]);
    settle(&rig);
    let child = rig.child();
    assert_ne!(child, rig.root, "the child resolved to the root");

    // The four facts the transition turns on, asserted rather than assumed: the
    // group is physical, the child holds an actor, that actor is a welded member
    // of the root's compound, and neither cache holds anything yet — without the
    // last one the zeros below could be the rig's and not the edit's.
    assert!(
        rig.scene.objects.root_uses_physics(child).unwrap_or(false),
        "the child's root carries no Physics bit, so the child's actor was never \
         physical and no edit takes one away"
    );
    assert!(
        rig.scene.objects.holds_actor(child),
        "the child holds no actor, so 11223 would decide its spin and the \
         transition below has no physical actor to take away"
    );
    assert!(
        rig.state(child).welded,
        "the child was not welded into its root's compound, so its actor is a \
         body of its own and the group edit does not reach it"
    );
    assert_eq!(
        rig.stored(child).1,
        [0.0, 0.0, 0.0],
        "the child's cache was not at rest before the spins below"
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 0.0],
        "the root's cache was not at rest before the spins below"
    );

    // The child's spin: 11222's `axis * (spinrate * gain)`, stored on the part
    // and written to no body, because 1116's third test fails for a member.
    let call = rig.target_omega(child, [0.0, 0.0, 1.0], 2.0, 0.5);
    assert_void(
        "llTargetOmega from a script in a physical group's child",
        &rig.ask(&call),
    );
    assert_eq!(
        rig.stored(child).1,
        [0.0, 0.0, 1.0],
        "the addressed part did not take the spin the pin stores on it, so there \
         is no cache for the edit below to clear"
    );
    assert_turned(
        "the child's actor after the child's own ask",
        rig.motion(child).1,
        [0.0, 0.0, 0.0],
    );

    // The root's, the same product, which 1116 admits: the body takes it and the
    // part's cache takes it with the actor's.
    let call = rig.target_omega(rig.root, [0.0, 0.0, 1.0], 2.0, 0.5);
    assert_void("llTargetOmega on the linkset's root", &rig.ask(&call));
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 1.0],
        "the root's part did not take 11222's product"
    );
    assert_turned(
        "the root's body after the root's ask",
        rig.motion(rig.root).1,
        [0.0, 0.0, 1.0],
    );

    // The edit: `PRIM_PHYSICS, FALSE` on the group. It is a group edit — the
    // pin's flag run hands the root and every child the same four flags — so both
    // bits go, both actors turn nonphysical, and `Stop()` at 2517 runs on both.
    let call = params(
        rig.root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(0),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_PHYSICS, FALSE on a physical linkset",
        &rig.ask(&call),
    );
    assert!(
        !rig.scene.objects.root_uses_physics(child).unwrap_or(false),
        "the edit did not clear the group's Physics bit, so no actor turned \
         nonphysical and `Stop()` ran nowhere"
    );

    // Both halves of the list, read back. The child's is the one no test carried
    // before this one: a `stopped` list gated on `is_root` leaves it holding the
    // spin under an actor that is no longer physical, and that cache is what the
    // next omega rule compares against at 1081.
    assert_eq!(
        rig.stored(child).1,
        [0.0, 0.0, 0.0],
        "the child kept the spin `Stop()` (2517, assigning zero at 5951) clears \
         per part and not per root, so the next omega rule would compare against \
         a figure the pin's part no longer holds"
    );
    assert_eq!(
        rig.stored(rig.root).1,
        [0.0, 0.0, 0.0],
        "the root kept the spin the same `Stop()` clears"
    );
}

/// One part's stored flag word and volume-detect column out of the rig, as the
/// assertions below read them: the pin's 4932-4935 reads its four `was*` states
/// off the part's own `m_flags` and `VolumeDetectActive`, and these are the two
/// places that state lives.
fn rig_flag_state(rig: &VelocityMassRig, local: u32) -> (u32, bool) {
    let part = rig
        .scene
        .objects
        .script_part(local)
        .unwrap_or_else(|| panic!("no live part carries local {local}"));
    (part.flags, part.volume_detect)
}

/// Q889's fourth-round review FIX (30 December): repeating an **unchanged**
/// volume-detect setting must not erase a phantom root's visual spin.
///
/// The review's probe, on a nonphysical box whose volume detection is already
/// off: set the phantom flag, set a Z spin of 1 with `llTargetOmega`, then call
/// `llVolumeDetect(FALSE)`. The pin forwards that call at `LSLSystemAPI.cs`
/// 11362 into the root's `ScriptSetVolumeDetect` (`SceneObjectPart.cs`
/// 5957-5966) and the group's `UpdateFlags` (`SceneObjectGroup.cs` 3621-3624),
/// which hands `UpdatePrimFlags` the group's own four states: physics false,
/// temporary false, phantom **true**, volume detect false. 4937's four-term
/// test is then all equal and 4940 returns **before** the 4974 condition, so
/// 4977's `Stop()` never runs and 5951's zero never reaches the part: the figure
/// the probe read as 1 immediately before the call is still 1 after it.
///
/// Ferroan read Z=0 there. `track_actor_edits`' removal branch asks
/// [`prim_flags_stops`] — 4974's own four terms, which this part does hold —
/// and pushes the part onto the `stopped` list with no test that the edit
/// changed a flag at all, so the call the pin answers with a return ran the
/// cache clear the pin's early return skips. The gate is now
/// [`flag_edit_changes`], the port of 4937 itself, which the branch below the
/// removal already consults.
///
/// The two restart outcomes below are read against the cache the unchanged call
/// preserved and are the pin's own lines, not figures computed here. Physics back
/// **alone** builds the replacement at 4990-4992, and a fresh actor's
/// `_rotationalVelocity` is one nothing wrote, so the body stands at rest under a
/// part whose cache still reads `<0,0,1>`. The explicit repeat of that same spin
/// then meets 1081's comparison with the preserved cache — 11222's physical
/// product at gain 1 is the same `<0,0,1>` — skips 1118, and the body stays at
/// rest while 11225's read refreshes the cache from the actor. A cache the
/// unchanged call had erased would have answered that repeat **unequal** and
/// turned the body, which is why the gate is a transition gate and not the
/// removal of the clear: the transition that does reach 4974 is the one
/// [`a_root_that_loses_its_actor_owes_no_spin_to_its_replacement`] measures, and
/// it still zeroes.
#[test]
fn an_unchanged_volume_detect_write_leaves_a_phantom_root_spinning() {
    let mut rig = velocity_mass_rig(vec![velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0])]);
    settle(&rig);
    let root = rig.root;

    // The three facts the probe stands on, read and not assumed: the box is
    // nonphysical, its volume detection is off, and the placement left it a
    // static actor — the last is what 4974's first term takes away below, and
    // without the first two the last call would change a flag and reach 4974.
    assert!(
        !rig.scene.objects.root_uses_physics(root).unwrap_or(false),
        "the box carries the Physics bit, so it is not the nonphysical box the \
         probe stands on and the last call would be a transition"
    );
    let (flags, volume) = rig_flag_state(&rig, root);
    assert!(
        !volume && flags & crate::prim_flags::VOLUME_DETECT == 0,
        "the box already detects volume, so llVolumeDetect(FALSE) below would \
         change a flag and reach 4974 instead of returning at 4940"
    );
    assert!(
        rig.scene.objects.holds_actor(root),
        "the box holds no actor before the phantom rule, so the removal branch \
         below is not the one the probe measured"
    );

    // Rule one, the phantom flag. 4937's four terms are no longer all equal, so
    // the run reaches 4974, whose first term `(SetPhantom && !UsePhysics &&
    // !SetVD)` holds: 4977's `Stop()` and 4978-4983's `RemoveFromPhysics()`.
    let call = params(
        root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_PHANTOM),
            ListValue::Int(1),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_PHANTOM, TRUE on a nonphysical box",
        &rig.ask(&call),
    );
    assert!(
        !rig.scene.objects.holds_actor(root),
        "the root still holds an actor after the phantom rule, so the removal \
         branch below is not the one the probe measured"
    );

    // Rule two, the spin. 11220's actor test fails — the actor is gone — so
    // 11223's visual branch runs and the figure is `axis * spinrate`, `<0,0,1>`
    // at rate 1: the gain enters only 11222's physical product and only the zero
    // test. 1116's actor test fails with it, so the write lands on the part's
    // cache at 1113 and on no body.
    let call = rig.target_omega(root, [0.0, 0.0, 1.0], 1.0, 1.0);
    assert_void(
        "llTargetOmega on a phantom nonphysical root",
        &rig.ask(&call),
    );
    assert_eq!(
        rig.stored(root).1,
        [0.0, 0.0, 1.0],
        "the part did not take 11223's `axis * spinrate`, so the figure the last \
         call has to preserve is not the figure this test set"
    );

    // The last call, and the one the review measured. The four states are all
    // equal, 4937 returns at 4940, and nothing is stopped: the flag word does
    // not move and the spin the part holds does not either.
    let (before_flags, before_volume) = rig_flag_state(&rig, root);
    let call = rig.volume_detect(root, 0);
    assert_void(
        "llVolumeDetect(FALSE) on a root that already stands as the call asks",
        &rig.ask(&call),
    );
    let (after_flags, after_volume) = rig_flag_state(&rig, root);
    assert_eq!(
        (after_flags, after_volume),
        (before_flags, before_volume),
        "the pin's 4937 returns before 4943's `VolumeDetectActive = SetVD`, so \
         no flag moves on an unchanged call and a flag that moved here is an \
         edit the pin never made"
    );
    assert_eq!(
        rig.stored(root).1,
        [0.0, 0.0, 1.0],
        "the unchanged call erased the spin 4977's `Stop()` clears only on a \
         transition, so the part reads Z=0 where the pin reads Z=1"
    );

    // Restart outcome one, physics back **alone**. 4974's terms no longer hold
    // and 4990-4992's `AddToPhysics` builds the replacement, whose
    // `_rotationalVelocity` nothing wrote: the body stands at rest under a part
    // whose cache still reads `<0,0,1>`, which is the state the review's probe
    // left and the state the next omega comparison reads.
    let call = params(
        root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_PHYSICS),
            ListValue::Int(1),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_PHYSICS, TRUE after the unchanged \
         volume-detect call",
        &rig.ask(&call),
    );
    rig.resync();
    assert_turned(
        "the replacement body after physics came back alone",
        rig.motion(root).1,
        [0.0, 0.0, 0.0],
    );
    assert_eq!(
        rig.stored(root).1,
        [0.0, 0.0, 1.0],
        "the placement cleared the cache the unchanged call preserved, so the \
         comparison the repeat below makes is not the pin's"
    );

    // Restart outcome two, the same spin asked for once more. 11222's physical
    // product at rate 1 and gain 1 is the same `<0,0,1>` the preserved cache
    // holds, so 1081's comparison answers equal, 1118 never runs and the body
    // stays at rest; 11225's read then refreshes the cache from the actor the
    // getter at 1101-1105 would have refreshed it from. This is the leg that
    // tells a transition gate from a removed clear: on the unfixed code the
    // unchanged call left the cache at zero, this repeat compared **unequal**,
    // 1118 wrote and the body turned where the pin's stands still.
    let call = rig.target_omega(root, [0.0, 0.0, 1.0], 1.0, 1.0);
    assert_void(
        "llTargetOmega repeated on a physical root whose cache already holds it",
        &rig.ask(&call),
    );
    rig.resync();
    assert_turned(
        "the body under the repeat of a spin its preserved cache already holds",
        rig.motion(root).1,
        [0.0, 0.0, 0.0],
    );
    assert_eq!(
        rig.stored(root).1,
        [0.0, 0.0, 0.0],
        "11225's read did not refresh the cache from the actor, so the next \
         comparison would answer against a figure the body no longer holds"
    );
}

/// The fifth round's review FIX: a **flexible** volume detector keeps spinning
/// when its script requests phantom off, and the pin stops it. On a nonphysical
/// flexible root, `llVolumeDetect(TRUE)` turns detection on and 4947 forces
/// phantom on; `llTargetOmega` writes a Z spin of 1 to the part's cache; then
/// `llSetPrimitiveParams` PRIM_PHANTOM FALSE reaches the group's
/// `ScriptSetPhantomStatus` (`LSLSystemAPI.cs` 8029) and `UpdatePrimFlags` the
/// group's own four states — physics false, temporary false, phantom **false**
/// as requested, volume detect **true** as the part holds it.
///
/// 4937's compare is no longer all equal: phantom is requested off against
/// phantom stored on, so the run continues past 4940. 4947 then forces phantom
/// back on with volume detection and the stored flag word ends exactly as it
/// began — but 4974's `Flexible` term holds, so 4977's `Stop()` runs and 5951
/// zeroes `AngularVelocity`. The pin reads Z=0 after the last call.
///
/// Ferroan read Z=1. The fourth round gated this branch on
/// [`crate::StoredScene::flag_edit_changes`], the stored flags before and after
/// the call, and those are identical once 4947 has put phantom back, so the gate
/// answered false and the spin the pin takes away stayed. The gate now reads
/// 4937's own answer — [`crate::prim_flags::update_prim_flags`]'s return, carried
/// per part in `FlagEffect::requested_change` — which says "differs" however the
/// flag word lands. This is the case the unchanged-call test above preserves and
/// this one stops, and the two stay apart on the same gate.
#[test]
fn a_flexible_volume_detector_stops_its_spin_when_the_script_requests_phantom_off() {
    let mut group = velocity_mass_group(false, [0.0, 0.0, 0.0, 1.0]);
    // The flexible path curve, 4974's last term and the one the review's probe
    // stands on: `Extrusion.Flexible` is 0x80, which `actor_clamps_scale` reads
    // so the part keeps no actor and takes the removal branch the gate sits in.
    group.parts[0].shape.path_curve = crate::prim_appearance::PATH_FLEXIBLE;
    let mut rig = velocity_mass_rig(vec![group]);
    settle(&rig);
    let root = rig.root;

    // Detection on. 4937 differs (volume detect was off), 4947 forces phantom on
    // and the flexible term stops the part — but it stands at rest here, so the
    // stop is not yet observable. What it leaves is phantom on and detection on,
    // the state the last call requests phantom off against.
    let call = rig.volume_detect(root, 1);
    assert_void(
        "llVolumeDetect(TRUE) on a nonphysical flexible root",
        &rig.ask(&call),
    );

    // The spin the last call has to take away: 11223's visual branch writes
    // `axis * spinrate`, `<0,0,1>` at rate 1, to the part's cache. The actor is
    // gone, so 1113 takes it and 1116's root test gates no body.
    let call = rig.target_omega(root, [0.0, 0.0, 1.0], 1.0, 1.0);
    assert_void("llTargetOmega on a flexible phantom root", &rig.ask(&call));
    assert_eq!(
        rig.stored(root).1,
        [0.0, 0.0, 1.0],
        "the part did not take 11223's `axis * spinrate`, so the figure the last \
         call has to stop is not the figure this test set"
    );

    // The last call, and the one the review measured. Phantom is requested off
    // against phantom stored on, 4937 differs and the run continues; 4947 puts
    // phantom back, the stored word does not move, and 4974's flexible term takes
    // 4977's `Stop()` and 5951's zero.
    let call = params(
        root,
        vec![
            ListValue::Int(crate::prim_params::PRIM_PHANTOM),
            ListValue::Int(0),
        ],
    );
    assert_void(
        "llSetPrimitiveParams with PRIM_PHANTOM, FALSE on a flexible volume detector",
        &rig.ask(&call),
    );
    assert_eq!(
        rig.stored(root).1,
        [0.0, 0.0, 0.0],
        "the flexible detector kept its spin where 4977's `Stop()` and 5951's \
         zero take it, so 4937's compare was not read as the transition it was"
    );
}
