// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q934's handler half: `llGetAccel` at binding 46501, driven through
//! `Scene::scene_call` rather than read off the worker.
//!
//! [`super::acceleration_worker`] is the witness for the **figure** under the
//! call — what `RegionScene::drain_accelerations` stores across a heartbeat and
//! what the pin's `StepAcceleration` arithmetic turns it into — and this file is
//! the witness for the **call**: the three gates at `LSLSystemAPI.cs` 2130-2131
//! and the two sources `SceneObjectPart.Acceleration`'s getter (1123-1149)
//! chooses between. The split is the one `velocity_mass_worker.rs` draws for the
//! same family, and it is kept for the same reason: a handler test that also had
//! to be right about the drain would not say which of the two reddened.
//!
//! Every test builds its own rig, because the gate under test is a fact about
//! the part's *identity* in the linkset and the store, and a rig that already
//! knew the answer would hide it.
//!
//! What each test witnesses, and what a mutation of the handler would cost it:
//!
//! - `a_physical_root_answers_the_readout_the_worker_drained`: the read reaches
//!   the worker at all, and answers the drained figure and not the zero the
//!   stored cache is born with. A handler that read only `script_part` — the
//!   shape Q465b's review names at `docs/found/Q465b.md` 19 — answers `[0, 0, 0]`
//!   over a box six heartbeats into free fall and reddens on the band. Its last
//!   two assertions are the getter's refresh at `SceneObjectPart.cs` 1131: the
//!   restore's column is left where the load put it, and the runtime cache carries
//!   the drained figure instead.
//! - `a_body_that_is_not_physical_answers_the_value_the_store_carries`: the
//!   pin's `actor == null || !actor.IsPhysical` arm (1129, 1133) over a part
//!   whose stored field a restore loaded from `AccelerationX/Y/Z`
//!   (`objects.rs` 1220, 2142 and 2911). The rig's part is placed and holds a
//!   body, so a handler that preferred the body over the cache answers the
//!   worker's own figure and not the stored one; the worker's figure for a
//!   static part is asserted to be the zero the cache was stood away from, which
//!   is what makes the two routes tellable apart.
//! - `a_child_answers_zero_and_its_root_answers_the_stored_value_beside_it`:
//!   the `group.RootPart != m_host` gate (2131) on a linkset whose two parts
//!   carry different stored values, so the zero below can only have come from
//!   the gate and not from the cache. See the note above the test for why the
//!   pin's own child test cannot carry this witness and neither can a physical
//!   rig's.
//! - `an_attachment_answers_zero_from_the_heartbeat_that_makes_it_so`: the
//!   `group.IsAttachment` gate (2131) as a **before and after** on one part —
//!   the same body, falling, answering its own figure before
//!   [`StoredScene::set_attachment`] and the zero after it. A handler that
//!   dropped the gate keeps answering the figure and reddens; one that answered
//!   the zero for everything reddens on the first half.
//! - `a_host_the_store_holds_no_part_for_answers_zero`: the pin's
//!   `group == null` arm, on both of [`Scene::scene_owner_local`]'s and
//!   [`StoredScene::describe`]'s `None`s, which between them are Ferroan's
//!   `m_host?.ParentGroup`.
//! - `a_refused_physics_change_leaves_the_read_on_the_cache`: the source the
//!   getter selects on, `pa is not null && pa.IsPhysical` (1129), on a part whose
//!   `Physics` flag the region's `PhysicalPrims` switch refuses — `DoPhysicsPropertyUpdate`
//!   returns at 2499 before the actor turns physical, so the flag is set and the
//!   actor is not, while the placement has already put a body under the part
//!   whose drained figure is gravity's. A handler selecting on the root's flag
//!   and the part's actor presence — the pair `scene_velocity_mass.rs` uses —
//!   answers the falling body over the cache and reddens here.
//! - `switching_physics_off_answers_the_zero_stop_leaves_behind`: `Stop()`
//!   (5948-5954), reached from the two physics transitions —
//!   `DoPhysicsPropertyUpdate` 2517 and `UpdatePrimFlags` 4977, of the pin's four
//!   call sites; the other two are the crossings at `SceneObjectGroup.cs` 1442
//!   and 1857 — assigning `Vector3.Zero` at 5952 to the cache on the way out of
//!   a physical actor, and the getter's refresh (1131) having filled it before
//!   that. A handler that answered the restore's column reddens on the second
//!   half, and one that did not carry the refresh reddens on the first.
//! - `switching_physics_off_on_a_phantom_root_answers_the_zero_stop_leaves_behind`
//!   and `losing_physics_and_gaining_phantom_in_one_edit_answers_the_zero_stop_leaves_behind`:
//!   the same `Stop()` at `UpdatePrimFlags` 4977 reached from the other side of
//!   the branch — a root that clamps no actor either way, so the edit takes
//!   `!keeps_actor` and the stop has to be carried there too. The first is
//!   `llSetStatus(STATUS_PHYSICS, FALSE)` on an object that was **already**
//!   phantom; the second is a solid root the viewer's flag packet makes phantom
//!   and non-physical in one write. A `!keeps_actor` branch that exits on
//!   `forget` and `continue` reddens on both, and so does one that tested "the
//!   previous actor was physical" instead of 4974's own term, which reddens on
//!   the first.
//! - `turning_a_falling_root_flexible_answers_the_zero_stop_leaves_behind`: the
//!   same `Stop()` at 4977 reached from 4974's **fourth** term — a solid physical
//!   root the script turns flexible, which keeps its physics bit and gains the
//!   phantom one, so the first term's `!UsePhysics` is false and only the curve
//!   term can carry the stop. The curve is stored before the flag edit, so this
//!   is also the case a "the previous actor was physical" test cannot reach.
//! - `a_read_with_no_worker_answers_the_stored_cache`: the `actor == null` arm
//!   arriving through the call's absent worker rather than through the part's
//!   flags, on a part that **is** physical. Both routes are asked and asserted
//!   different, so the cache's answer cannot stand in for the body's.
//!
//! The pin states its three at once, off a `NullPhysicsActor` stand-in carrying
//! `Accel`, in `Tests/InWorldz.Phlox.Tests/PhysicsStatusAndReadoutTests.cs`
//! 266-293 — `GetAccelReturnsThePhysicalObjectsAcceleration` over
//! `[1, 2, -3]`, `GetAccelInAChildIsZero` and `GetAccelInAnAttachmentIsZero`,
//! the latter two each carrying the SL wiki line the handler's own doc quotes.
//! The stand-in's `Accel` is the **actor's** acceleration and not the part's
//! cache, which is the difference [`Scene::acceleration`] exists for; the value
//! `[1, 2, -3]` is the pin's own and is reused below for the cache.

use super::*;

use ferroan_scripting::SceneArgs;

/// The worker's step and the recording's heartbeat, 1/11 s: the figure
/// [`super::acceleration_worker`] steps at, restated because the two rigs are
/// built by separate helpers and a `const` in a test module is not shared with
/// its neighbour's.
const ACCEL_READ_STEP: f32 = 1.0 / 11.0;

/// The heartbeats the falling reading takes, as the pin's poll and the parent's
/// rig both take them: six, by which point the box is still well clear of the
/// terrain at [`ACCEL_READ_TERRAIN`] and still moving.
const ACCEL_READ_FALL_HEARTBEATS: u32 = 6;

/// The pin's falling range and its sideways bound, as [`super::acceleration_worker`]
/// states them: gravity `-9.80665` less the `0.02` damping's share at the speed
/// six heartbeats have reached, against the pin's `-9.9` and `-9.3` and its
/// `0.1`. The band is what makes a handler's zero tellable from a body's figure
/// without naming either.
const ACCEL_READ_FALL_FLOOR: f32 = -9.9;
const ACCEL_READ_FALL_CEIL: f32 = -9.3;
const ACCEL_READ_SIDEWAYS: f32 = 0.1;

/// The rig's part key, its child's, the owner both carry, and a key no part
/// carries: the last is [`SceneOwner::Part`]'s gone host, whose
/// `local_id_of_uuid` answers `None` — the realistic route to the pin's null
/// group, a region-start session whose part was deleted still holding its key.
/// The first three are free in the `465x` block the family's rig keys live in.
const ACCEL_READ_ROOT_UUID: u128 = 0x465e;
const ACCEL_READ_CHILD_UUID: u128 = 0x4661;
const ACCEL_READ_OWNER: u128 = 0x4662;
const ACCEL_READ_GONE_UUID: u128 = 0x4663;

/// A local id no part of any rig carries, for [`Scene::scene_owner_local`]'s
/// `SceneOwner::Local` arm over [`StoredScene::describe`]'s `None`.
// `u32::MAX as u64` and not `u64::from(u32::MAX)`: `From` is not yet a const
// trait, so the widening will not run in a `const` item.
const ACCEL_READ_GONE_LOCAL: u64 = u32::MAX as u64;

/// Where the rig's box stands, as the parent's rig stands it: the same 14.5 m of
/// air above the same terrain, so the two files' falling figures are the same
/// figure and neither has to re-derive the other's.
const ACCEL_READ_AT: [f32; 3] = [128.5, 64.5, 40.0];
const ACCEL_READ_TERRAIN: f32 = 25.0;

/// The stored acceleration a non-physical part is stood with: the pin's own
/// stand-in value, `PhysicsStatusAndReadoutTests.cs` 270's
/// `new Body { Accel = new Vector3(1, 2, -3) }`. On the pin it rides the actor
/// and the getter copies it into the cache; here it rides the cache, because the
/// point of the test is which of the two sources the handler chose and a value
/// on the actor would be a value on the body.
const ACCEL_READ_STORED: [f32; 3] = [1.0, 2.0, -3.0];

/// The stored acceleration the child of the two-part rig is stood with, a
/// vector apart from its root's so the two answers cannot be mistaken for one
/// another.
const ACCEL_READ_CHILD_STORED: [f32; 3] = [4.0, -5.0, 6.0];

/// The attachment point the wear writes, the registry value
/// [`StoredScene::set_attachment`] takes and `Scene::attach_to_agent`'s
/// production door writes through it.
const ACCEL_READ_POINT: u8 = 1;

/// A rig's worker, the scene that owns the placed parts, and the first root.
struct AccelReadRig {
    physics: Physics,
    scene: Scene,
    root: u32,
}

impl AccelReadRig {
    /// One part's whole state out of the worker, so the call's answer can be
    /// compared against the figure under it rather than against a number this
    /// file recomputed.
    fn state(&self, local: u32) -> ferroan_physics::ScenePrimState {
        self.physics
            .scene_prim_state(local)
            .expect("the prim readout")
            .unwrap_or_else(|| panic!("the worker holds no state for the placed prim {local}"))
    }

    /// One part's drained acceleration: the worker's own answer, which the
    /// handler's physical route is required to reproduce.
    fn acceleration(&self, local: u32) -> [f32; 3] {
        self.state(local).acceleration
    }

    /// One part's stored acceleration: the restore's own column, which the
    /// handler's cache route answers only until something moves it. Read here so
    /// a test can name what it stood the part with and prove the snapshot did not
    /// move under it.
    fn stored_accel(&self, local: u32) -> [f32; 3] {
        self.scene
            .objects
            .script_part(local)
            .unwrap_or_else(|| panic!("no live part carries local {local}"))
            .acceleration
    }

    /// One part's path curve out of the store: the element `LSLSystemAPI.cs`
    /// 8127's branch moves and `UpdatePrimFlags` 4974's fourth term tests, read
    /// the way [`AccelReadRig::stored_accel`] reads the column it stands beside.
    fn path_curve(&self, local: u32) -> u8 {
        self.scene
            .objects
            .script_part(local)
            .unwrap_or_else(|| panic!("no live part carries local {local}"))
            .shape
            .path_curve
    }

    /// One part's **runtime** cache: [`StoredScene::acceleration_cache`], the
    /// overlay the getter's refresh (1131) and `Stop()` (5948-5954) write and the
    /// non-physical route answers. It stands in for `m_acceleration` itself,
    /// which on this side has no home the admitted snapshot can be written to.
    fn cached_accel(&self, local: u32) -> [f32; 3] {
        self.scene
            .objects
            .acceleration_cache(local)
            .unwrap_or_else(|| panic!("no live part carries local {local}"))
    }

    /// One heartbeat, as every other physics replay in this folder runs one.
    fn beat(&self) {
        self.physics
            .heartbeat(f64::from(ACCEL_READ_STEP))
            .expect("the heartbeat");
    }

    /// The linkset's child: the second local id the group holds, root first, as
    /// [`super::acceleration_worker`]'s rig and `velocity_mass_worker`'s take it.
    fn child(&self) -> u32 {
        self.scene
            .objects
            .group_locals(self.root)
            .and_then(|locals| locals.get(1).copied())
            .expect("the linkset holds a child")
    }

    /// One `llGetAccel` call from the part at `host`, as `get_accel.cpp`'s
    /// marker drains it: no arguments arrive, so every one of the six vector,
    /// float, int, text, rotation and list slots is empty.
    fn get_accel(&self, host: u32) -> SceneCall {
        accel_read_call(SCENE_GET_ACCEL, SceneOwner::Local(u64::from(host)))
    }

    /// The same call from a part key, the `SceneOwner::Part` a region-start
    /// session's script posts.
    fn get_accel_by_uuid(&self, uuid: u128) -> SceneCall {
        accel_read_call(SCENE_GET_ACCEL, SceneOwner::Part(Uuid::from_u128(uuid)))
    }

    /// The same call from a local id, the `SceneOwner::Local` a rezzed script's
    /// part posts (`SceneObjectPartInventory.cs` 557-558).
    fn get_accel_by_local(&self, local: u64) -> SceneCall {
        accel_read_call(SCENE_GET_ACCEL, SceneOwner::Local(local))
    }

    /// One scene call, answered on this rig's worker.
    fn ask(&mut self, call: &SceneCall) -> SceneAnswer {
        self.scene.scene_call(call, None, Some(&self.physics))
    }

    /// The same call on the direct-call path, which has no worker to ask
    /// (`Scene::scene_call`'s `physics` argument): the pin's `actor == null`
    /// arm arriving from the call rather than from the part.
    fn ask_without_worker(&mut self, call: &SceneCall) -> SceneAnswer {
        self.scene.scene_call(call, None, None)
    }
}

/// One `llGetAccel` call carrying an owner and nothing else.
fn accel_read_call(func: i32, owner: SceneOwner) -> SceneCall {
    SceneCall {
        func,
        owner,
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: SceneArgs {
            texts: Vec::new(),
            ints: Vec::new(),
            floats: Vec::new(),
            vectors: Vec::new(),
            rotations: Vec::new(),
            lists: Vec::new(),
        },
    }
}

/// One vector out of an answer, or the panic that names what came instead — the
/// shape `velocity_mass_worker.rs`'s namesake gives, restated because the two
/// files are separate rigs and a helper in one is not in scope in the other.
fn assert_vector(what: &str, answer: &SceneAnswer) -> [f32; 3] {
    match answer {
        SceneAnswer::Value(SceneValue::Vector(value)) => *value,
        other => panic!("{what} answered {other:?}"),
    }
}

/// A rig of `groups`, placed in a real worker: the culling settings every object
/// test uses with the interest list off, the terrain the falling body drops
/// onto, and `sync_prim_bodies`' whole-scene pass, which is the placement the
/// region's first frame runs. The same rig [`super::acceleration_worker`] and
/// `velocity_mass_worker` build.
fn accel_read_rig(groups: Vec<crate::ObjectGroup>) -> AccelReadRig {
    let config = default_jolt_config().expect("the Jolt config parses");
    let physics = Physics::start(&config, ACCEL_READ_STEP).expect("the worker starts");
    let cells = REGION_SIZE[0] as usize * REGION_SIZE[1] as usize;
    physics
        .set_scene_terrain(&vec![ACCEL_READ_TERRAIN; cells])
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
    AccelReadRig {
        physics,
        scene,
        root,
    }
}

/// The rig's one part: a placed box in the air above the terrain, stood at the
/// identity and carrying the `Physics` flag when `physical` says so.
fn accel_read_group(physical: bool) -> crate::ObjectGroup {
    let mut group = box_group(
        ACCEL_READ_ROOT_UUID,
        Uuid::from_u128(ACCEL_READ_OWNER),
        ACCEL_READ_AT,
    );
    group.parts[0].rotation = [0.0, 0.0, 0.0, 1.0];
    group.parts[0].link_num = 1;
    if physical {
        group.parts[0].flags |= crate::prim_flags::PHYSICS;
    }
    group
}

/// A two-part linkset of placed boxes in the air, **neither part carrying the
/// `Physics` flag**, the two stored accelerations stood a wide margin apart so
/// the child gate has a value to be told from.
///
/// The flag is clear on both because [`Scene::acceleration`] asks
/// [`StoredScene::has_physical_actor`], which reads the queried part's own
/// `Physics` bit: with it set on the root, the root would answer the body it
/// falls to and not `root_stored`, and the child's cache would never be the
/// answer under test — the note above
/// `a_child_answers_zero_and_its_root_answers_the_stored_value_beside_it` is why.
/// A child's own bit is inert here whatever it said, because the
/// `group.RootPart != m_host` gate refuses a child before the read is reached;
/// leaving it clear keeps the rig reading as what it is.
fn accel_read_linkset(root_stored: [f32; 3], child_stored: [f32; 3]) -> crate::ObjectGroup {
    let mut group = accel_read_group(false);
    group.parts[0].acceleration = root_stored;
    let mut child = box_group(
        ACCEL_READ_CHILD_UUID,
        Uuid::from_u128(ACCEL_READ_OWNER),
        ACCEL_READ_AT,
    );
    child.parts[0].link_num = 2;
    child.parts[0].rotation = [0.0, 0.0, 0.0, 1.0];
    child.parts[0].offset = [2.0, 0.0, 0.0];
    child.parts[0].acceleration = child_stored;
    group.parts.push(child.parts.remove(0));
    group
}

/// The worker's own answer for a physical root six heartbeats into free fall,
/// and what the call answers for it: the two are the same figure, the figure is
/// inside the pin's band, and it is not the zero the stored cache is born with.
///
/// The last two assertions are Q934's review's second finding. The getter at
/// `SceneObjectPart.cs` 1128-1132 refreshes `m_acceleration` from the actor on
/// every physical read, so a read is not free: the figure the call answers is
/// also the figure the part's cache now carries, and the next read that finds no
/// physical actor answers it rather than the column's. Ferroan keeps that cache
/// in a `RuntimeObjects` overlay because an admitted part's snapshot is immutable
/// here, so the two halves are asserted separately — the column at
/// [`AccelReadRig::stored_accel`] where the load put it, and the overlay at
/// [`AccelReadRig::cached_accel`] carrying the drained figure.
#[test]
fn a_physical_root_answers_the_readout_the_worker_drained() {
    let mut rig = accel_read_rig(vec![accel_read_group(true)]);
    for _ in 0..ACCEL_READ_FALL_HEARTBEATS {
        rig.beat();
    }
    let host = rig.root;
    let drained = rig.acceleration(host);
    let answer = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        answer, drained,
        "the call answers {:?} where the worker drained {:?} for the same part: \
         the read is not reaching the body",
        answer, drained
    );
    assert!(
        answer[2] > ACCEL_READ_FALL_FLOOR && answer[2] < ACCEL_READ_FALL_CEIL,
        "a box six heartbeats into free fall answers {:?}, and its z of {} is \
         outside the pin's band of ({}, {}) where gravity less the 0.02 damping's \
         share lands",
        answer,
        answer[2],
        ACCEL_READ_FALL_FLOOR,
        ACCEL_READ_FALL_CEIL
    );
    for axis in [0, 1] {
        assert!(
            answer[axis].abs() < ACCEL_READ_SIDEWAYS,
            "a box in free fall answers {} in axis {axis}: the pin's bound is {}",
            answer[axis],
            ACCEL_READ_SIDEWAYS
        );
    }
    assert_eq!(
        rig.stored_accel(host),
        [0.0; 3],
        "the restore's own column moved during the fall: an admitted part's \
         snapshot is immutable on this side, so the refresh the getter makes at \
         `SceneObjectPart.cs` 1131 lands in the runtime overlay and not here, and \
         a save still stores this column"
    );
    assert_eq!(
        rig.cached_accel(host),
        drained,
        "the runtime cache carries {:?} where the worker drained {:?}: the refresh \
         at `SceneObjectPart.cs` 1131 is not being carried, and the next read that \
         finds no physical actor — a `Stop()` at 2517 or 4977, a refused physics \
         change — would answer the column's {} over the fall's figure",
        rig.cached_accel(host),
        drained,
        rig.stored_accel(host)
            .iter()
            .map(f32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    );
}

/// The pin's `actor == null || !actor.IsPhysical` arm (1129) answering the cache
/// (1133), on a part that is **placed and holds a body** and is not physical:
/// the worker's own figure for a static part is the zero the stored value was
/// stood away from, so the two routes are tellable apart and the answer below
/// names which one the handler took.
#[test]
fn a_body_that_is_not_physical_answers_the_value_the_store_carries() {
    let mut group = accel_read_group(false);
    group.parts[0].acceleration = ACCEL_READ_STORED;
    let mut rig = accel_read_rig(vec![group]);
    rig.beat();
    let host = rig.root;
    assert_eq!(
        rig.stored_accel(host),
        ACCEL_READ_STORED,
        "the restore's value did not reach the part the handler reads: the rig, \
         not the handler, is what is wrong"
    );
    assert_eq!(
        rig.acceleration(host),
        [0.0; 3],
        "the worker holds a figure for a part that is not physical, so this test \
         cannot tell the handler's two routes apart"
    );
    let answer = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        answer, ACCEL_READ_STORED,
        "a part that is not physical answered {:?} where the store carries \
         {ACCEL_READ_STORED:?}: the read is the body's and not the cache's, which \
         is the arm `SceneObjectPart.Acceleration` 1133 answers",
        answer
    );
}

/// The `group.RootPart != m_host` gate (2131), witnessed through a **non-physical
/// root** and a child whose own stored value differs from its root's.
///
/// Two other rigs cannot carry this witness, and the reason is worth stating
/// because it is the reason the pin's own child test is the weak one it is. On a
/// physical linkset the child is welded into the root's compound and has no body
/// of its own, so `ScenePrimState`'s welded arm answers the same `[0, 0, 0]` the
/// gate answers (`crates/ferroan-physics/src/native.rs` 9931-9949, cited at
/// [`super::acceleration_worker`]'s `a_welded_child_answers_zero_while_its_root_falls`)
/// — a handler that dropped the gate would still answer zero and stay green. The
/// pin's `GetAccelInAChildIsZero` (277-284) has the same shape for the same
/// reason: its `AddChild` stand-in carries no `PhysActor`, so the cache behind
/// the dropped gate is the zero the field is born with. A gate needs a part whose
/// ungated answer differs from its gated one, and the only such value a Ferroan
/// child can carry is the stored field: the three backends load it from
/// `AccelerationX/Y/Z`, and the two writers Q934's review round found — the
/// getter's refresh at 1131 and `Stop()` at 5948-5954 — both reach a part
/// through a read this gate refuses first, so neither can move a child's cache.
#[test]
fn a_child_answers_zero_and_its_root_answers_the_stored_value_beside_it() {
    let mut rig = accel_read_rig(vec![accel_read_linkset(
        ACCEL_READ_STORED,
        ACCEL_READ_CHILD_STORED,
    )]);
    rig.beat();
    let child = rig.child();
    assert_eq!(
        rig.stored_accel(child),
        ACCEL_READ_CHILD_STORED,
        "the child's stored value did not reach the part the gate refuses, so the \
         zero below would prove nothing"
    );
    let root_answer = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(rig.root)));
    let child_answer = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(child)));
    assert_eq!(
        root_answer, ACCEL_READ_STORED,
        "the linkset's root is not answering its own stored value, so the rig is \
         not the two-part one this test names"
    );
    assert_eq!(
        child_answer, [0.0; 3],
        "a part that is not its group's root answered {:?} where the pin returns \
         `Vector3.Zero` at `LSLSystemAPI.cs` 2130-2131 and the SL wiki line above \
         it says \"it gives ZERO_VECTOR for attachments, and likewise for child \
         prims\": the child gate is not firing, and the {ACCEL_READ_CHILD_STORED:?} \
         above is what a dropped one answers",
        child_answer
    );
}

/// The `group.IsAttachment` gate (2131) as a before and after on one part: the
/// same body, still falling, answering its own figure before the wear and the
/// zero after it. Both halves matter — a handler that answered the zero for
/// everything passes the second and reddens on the first, and one that dropped
/// the gate passes the first and reddens on the second.
///
/// The stored value the part is stood with is what makes the second half a
/// witness, and it is stood for the same reason the child rig's is: the wear
/// takes the part out of [`StoredScene::has_physical_actor`] on its own, because
/// the registry's `is_attachment` is the argument `actor_clamps_scale` takes as
/// `attachment` and an attachment clamps no scale, so a handler that
/// dropped the gate falls through to the cache and answers whatever the cache
/// carries — which since Q934's review is the drained figure the first half's
/// read refreshed it to, and before that was [`ACCEL_READ_STORED`]. With the
/// cache at the zero it is born with — which is what the pin's own
/// `GetAccelInAnAttachmentIsZero` (287-293) leaves behind, its stand-in wearing a
/// part whose `m_acceleration` was never refreshed — the two routes agree and the
/// mutation is invisible. [`ACCEL_READ_STORED`] is the pin's stand-in value moved
/// to the cache, where Ferroan's restore can put it.
#[test]
fn an_attachment_answers_zero_from_the_heartbeat_that_makes_it_so() {
    let mut group = accel_read_group(true);
    group.parts[0].acceleration = ACCEL_READ_STORED;
    let mut rig = accel_read_rig(vec![group]);
    for _ in 0..ACCEL_READ_FALL_HEARTBEATS {
        rig.beat();
    }
    let host = rig.root;
    assert_eq!(
        rig.stored_accel(host),
        ACCEL_READ_STORED,
        "the stored value did not reach the part the gate refuses"
    );
    let falling = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        falling,
        rig.acceleration(host),
        "the unworn part answered {:?} where the worker drained {:?}: the first \
         half is not witnessing the body route",
        falling,
        rig.acceleration(host)
    );
    assert!(
        falling[2] > ACCEL_READ_FALL_FLOOR && falling[2] < ACCEL_READ_FALL_CEIL,
        "the rig's root is not in free fall before the wear: its z of {} is \
         outside the pin's band of ({}, {}), so the zero after it would not \
         witness the gate",
        falling[2],
        ACCEL_READ_FALL_FLOOR,
        ACCEL_READ_FALL_CEIL
    );
    rig.scene.objects.set_attachment(host, ACCEL_READ_POINT);
    let worn = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        worn, [0.0; 3],
        "an attachment answered {:?} where the pin returns `Vector3.Zero` at \
         `LSLSystemAPI.cs` 2131 and its `GetAccelInAnAttachmentIsZero` (287-293) \
         carries the SL wiki line \"Returns ZERO_VECTOR in attachments\"; the same \
         body was answering {falling:?} one call earlier and the store carries \
         {ACCEL_READ_STORED:?}, so a handler that dropped the gate answers one of \
         those two and not this",
        worn
    );
}

/// The pin's `group == null` arm (2130), on both of the `None`s that stand in
/// for Ferroan's `m_host?.ParentGroup`: [`Scene::scene_owner_local`] answering
/// no live part for a part key, and [`StoredScene::describe`] answering no part
/// for a local id. A handler that fell through to a root of its own, or that
/// answered a failure where the pin answers a vector, reddens here.
#[test]
fn a_host_the_store_holds_no_part_for_answers_zero() {
    let mut rig = accel_read_rig(vec![accel_read_group(true)]);
    let by_uuid = assert_vector(
        "llGetAccel from a part key no live part carries",
        &rig.ask(&rig.get_accel_by_uuid(ACCEL_READ_GONE_UUID)),
    );
    assert_eq!(
        by_uuid, [0.0; 3],
        "a host the store no longer holds answered {:?} where `m_host?.ParentGroup` \
         is null and the pin returns `Vector3.Zero` at `LSLSystemAPI.cs` 2130",
        by_uuid
    );
    let by_local = assert_vector(
        "llGetAccel from a local id no part carries",
        &rig.ask(&rig.get_accel_by_local(ACCEL_READ_GONE_LOCAL)),
    );
    assert_eq!(
        by_local, [0.0; 3],
        "a local id the store holds no part for answered {:?}, and `describe`'s \
         `None` is the second half of the same arm",
        by_local
    );
    // The rig's own root still answers, so the two zeros above are the gone
    // host's and not a rig whose part was never placed.
    let host = rig.root;
    let placed = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        placed,
        rig.acceleration(host),
        "the rig's own root stopped answering its body, so the two zeros above \
         would have proved nothing"
    );
}

/// The region's `PhysicalPrims` off under a root whose physics flag a script
/// then turns on: the flag is set and the actor is **not**, and the read stays
/// on the cache.
///
/// This is `docs/found/Q934.md`'s first finding of the review round. The pin's
/// `UpdatePrimFlags` adds the flag at `SceneObjectPart.cs` 4952 and then reaches
/// the actor work at 4970-5000, where `DoPhysicsPropertyUpdate` returns at 2499
/// on `!Scene.PhysicalPrims && UsePhysics` — so the existing actor keeps
/// `IsPhysical` false and the getter's `actor != null && actor.IsPhysical` (1129)
/// fails on its second conjunct, answering the cache at 1133. The rig witnesses
/// both halves of that: [`StoredScene::has_physical_actor`] — the scene's own
/// tracked actor state, which is the pin's `pa is not null && pa.IsPhysical` —
/// answers false while the root's `PrimFlags.Physics` bit is set, and the call
/// answers the stored value and not the figure the worker drained for a body the
/// placement still made.
///
/// A handler that selects its source off the root's flag and the part's actor
/// presence — the pair this test replaced — answers the worker here, because the
/// placement put a body under the part whatever the region's switch said, and
/// the figure a resting-to-falling body drains is gravity's and not the restore's.
#[test]
fn a_refused_physics_change_leaves_the_read_on_the_cache() {
    let mut group = accel_read_group(false);
    group.parts[0].acceleration = ACCEL_READ_STORED;
    let mut rig = accel_read_rig(vec![group]);
    rig.beat();
    let host = rig.root;
    assert_eq!(
        rig.stored_accel(host),
        ACCEL_READ_STORED,
        "the restore's value did not reach the part the refused edit leaves \
         standing, so the rig is not the one this test names"
    );
    // `Scene.PhysicalPrims` from `[Startup] physical_prim`, then the script's
    // own `llSetStatus(STATUS_PHYSICS, TRUE)` — `ScriptSetPhysicsStatus`
    // (`SceneObjectGroup.cs` 3601-3605), which is the `ScriptStatusFlags` edit
    // and not the viewer's flag packet.
    rig.scene.objects.set_physical_prims(false);
    rig.scene
        .objects
        .apply_flag_edit(&crate::prim_flags::PrimFlagEdit::ScriptStatusFlags {
            local_id: host,
            use_physics: true,
            phantom: false,
        });
    // The placement the region's own next frame runs, and one heartbeat: the
    // review's figures were taken after both.
    sync_prim_bodies(&rig.physics, &mut rig.scene, true);
    rig.beat();
    assert_eq!(
        rig.scene.objects.root_uses_physics(host),
        Some(true),
        "the flag edit did not reach the root, so the edit this test drives is \
         not the one `UpdatePrimFlags` 4952 makes"
    );
    assert!(
        !rig.scene.objects.has_physical_actor(host),
        "the scene still tracks a physical actor for the root after the refused \
         edit, so nothing here witnesses the refusal and the answer below proves \
         nothing"
    );
    let answer = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        answer, ACCEL_READ_STORED,
        "a root whose physics the region refused answered {answer:?} where the \
         pin answers its cache {ACCEL_READ_STORED:?}: `DoPhysicsPropertyUpdate` \
         returns at `SceneObjectPart.cs` 2499 before the actor turns physical, \
         the getter's `actor.IsPhysical` at 1129 is false, and 1133 answers \
         `m_acceleration` — the worker drained a figure for this part and the \
         handler must not take it"
    );
}

/// Switching physics off on a root that was moving: the pin answers the zero
/// `Stop()` left behind and not the value the restore loaded.
///
/// This is `docs/found/Q934.md`'s second finding of the review round, and the
/// first half of it is the read above. The pin's getter refreshes
/// `m_acceleration` from a physical actor at `SceneObjectPart.cs` 1131 before it
/// answers, so the cache is no longer the restore's value by the time physics is
/// switched off; `DoPhysicsPropertyUpdate` 2517 and `UpdatePrimFlags` 4977 both
/// run `Stop()`, which assigns `Acceleration = Vector3.Zero` at 5952 through the
/// setter at 1136-1140; and the next read answers that zero at 1133. A nonzero
/// restored value is valid input — the three backends assign the
/// `AccelerationX/Y/Z` column through that setter
/// (`MySQLSimulationData.cs` 1120-1124, `PGSQLSimulationData.cs` 1339-1342,
/// `SQLiteSimulationData.cs` 1789-1793).
///
/// The last two assertions are the ones that keep the fix from landing in the
/// wrong place: the cache the two reads carry is a `RuntimeObjects` overlay and
/// not the admitted snapshot, which is immutable here, so the overlay answers the
/// stop's zero and the snapshot still answers the restore's value.
#[test]
fn switching_physics_off_answers_the_zero_stop_leaves_behind() {
    let mut group = accel_read_group(true);
    group.parts[0].acceleration = ACCEL_READ_STORED;
    let mut rig = accel_read_rig(vec![group]);
    for _ in 0..ACCEL_READ_FALL_HEARTBEATS {
        rig.beat();
    }
    let host = rig.root;
    let moving = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        moving,
        rig.acceleration(host),
        "the first read is not the body's, so there is nothing for the cache to \
         be refreshed from and the second half witnesses nothing"
    );
    assert_ne!(
        moving, ACCEL_READ_STORED,
        "the two sources answered the same figure, so this test cannot tell a \
         refreshed cache from the one the restore loaded"
    );
    // `llSetStatus(STATUS_PHYSICS, FALSE)`, the same door the review's second
    // half turns physics off through.
    rig.scene
        .objects
        .apply_flag_edit(&crate::prim_flags::PrimFlagEdit::ScriptStatusFlags {
            local_id: host,
            use_physics: false,
            phantom: false,
        });
    let stopped = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        stopped, [0.0; 3],
        "a root whose physics was switched off answered {stopped:?} where the pin \
         answers zero: `Stop()` (`SceneObjectPart.cs` 5948-5954) assigns \
         `Acceleration = Vector3.Zero` and it runs from `DoPhysicsPropertyUpdate` \
         2517 and `UpdatePrimFlags` 4977, so the getter answers the zeroed \
         `m_acceleration` at 1133 and not the {ACCEL_READ_STORED:?} the restore \
         loaded and the {moving:?} the moving actor refreshed it to",
    );
    assert_eq!(
        rig.cached_accel(host),
        [0.0; 3],
        "the runtime cache carries {:?} where `Stop()` wrote zero: the transition \
         out of a physical actor is not zeroing it, and the pin answers \
         `m_acceleration` at 1133 on the next read",
        rig.cached_accel(host)
    );
    assert_eq!(
        rig.stored_accel(host),
        ACCEL_READ_STORED,
        "the admitted snapshot moved: the cache the two reads carry is an overlay \
         of it, and a handler or a stop transition that wrote the snapshot \
         would change what every other reader of the part sees"
    );
}

/// Switching physics off on a root that was **already phantom**: the pin still
/// runs `Stop()`, and the cache still answers zero.
///
/// This is the half of `docs/found/Q934.md`'s second finding that
/// [`switching_physics_off_answers_the_zero_stop_leaves_behind`] does not reach.
/// That test's root is solid, so the edit takes it out of a physical actor and
/// the stop rides the in-body transition. Here the root is phantom already, so
/// `actor_clamps_scale` gives it no actor before and after, the edit takes
/// [`StoredScene::track_actor_edits`]'s `!keeps_actor` branch, and the review
/// found that branch exiting on `forget` and `continue` with no stop carried.
///
/// The pin has no branch to exit early. `UpdatePrimFlags` 4974 tests
/// `SetPhantom && !UsePhysics && !SetVD` — and three terms beside it — and runs
/// `Stop()` at 4977 **whatever `PhysActor` was**, so a phantom root that loses
/// physics answers the zero written at 5952 through the getter's 1133. The door
/// is `llSetStatus(STATUS_PHYSICS, FALSE)`: `ScriptSetPhysicsStatus`
/// (`SceneObjectGroup.cs` 3601-3605) passes the group's **current** phantom, so
/// the edit leaves the object phantom and non-physical, which is 4974's first
/// term and the state the branch exists for.
///
/// The review's own note is why this test drives the pin's term and not "the
/// previous actor was physical": with the region's `CollidablePrims` off,
/// `actor_clamps_scale` answers false for every part, so a test on the previous
/// actor cannot match one and the cache would stand. 4977's `Stop()` tests no
/// actor, and neither does the branch that carries it.
#[test]
fn switching_physics_off_on_a_phantom_root_answers_the_zero_stop_leaves_behind() {
    let mut group = accel_read_group(true);
    group.parts[0].flags |= crate::prim_flags::PHANTOM;
    group.parts[0].acceleration = ACCEL_READ_STORED;
    let mut rig = accel_read_rig(vec![group]);
    for _ in 0..ACCEL_READ_FALL_HEARTBEATS {
        rig.beat();
    }
    let host = rig.root;
    // The review's probe reads before it edits, and so does this: the getter's
    // refresh (1131) fills the cache from the body, so the figure the stale
    // branch would leave standing is one the fall put there and not one the rig
    // happened to leave.
    let moving = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        moving,
        rig.acceleration(host),
        "the first read is not the phantom body's, so there is nothing for the \
         cache to be refreshed from and the second half witnesses nothing"
    );
    assert_ne!(
        moving, ACCEL_READ_STORED,
        "the two sources answered the same figure, so this test cannot tell a \
         refreshed cache from the one the restore loaded"
    );
    assert_eq!(
        rig.scene.objects.root_is_phantom(host),
        Some(true),
        "the rig is not the one this test names: a solid root takes the other \
         side of `UpdatePrimFlags` 4974 and \
         `losing_physics_and_gaining_phantom_in_one_edit_answers_the_zero_stop_leaves_behind` \
         covers it"
    );
    // `llSetStatus(STATUS_PHYSICS, FALSE)` on a phantom object, the review's
    // first case: the script's door, which passes the group's current phantom.
    rig.scene
        .objects
        .apply_flag_edit(&crate::prim_flags::PrimFlagEdit::ScriptStatusFlags {
            local_id: host,
            use_physics: false,
            phantom: true,
        });
    // The placement and the heartbeat the review's probe ran after the edit, so
    // the zero below is the one that survives the region's next frame and not
    // only the one the edit left behind.
    sync_prim_bodies(&rig.physics, &mut rig.scene, true);
    rig.beat();
    assert_eq!(
        rig.scene.objects.root_uses_physics(host),
        Some(false),
        "the flag edit did not reach the root, so the edit this test drives is \
         not the one `ScriptSetPhysicsStatus` makes"
    );
    assert_eq!(
        rig.scene.objects.root_is_phantom(host),
        Some(true),
        "the edit cleared the phantom bit as well, so this is the solid root's \
         case and not 4974's phantom term"
    );
    assert!(
        !rig.scene.objects.has_physical_actor(host),
        "the scene still tracks a physical actor for the phantom root after the \
         edit, so the branch under test never ran and the answer below proves \
         nothing"
    );
    let stopped = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        stopped, [0.0; 3],
        "a phantom root whose physics was switched off answered {stopped:?} where \
         the pin answers zero: `UpdatePrimFlags` 4974 takes its first term and \
         runs `Stop()` at 4977 whatever `PhysActor` was, `Stop()` assigns \
         `Acceleration = Vector3.Zero` at 5952, and the getter answers the \
         zeroed `m_acceleration` at 1133 rather than the {moving:?} the fall \
         refreshed it to",
    );
    assert_eq!(
        rig.cached_accel(host),
        [0.0; 3],
        "the runtime cache carries {:?} where 4977's `Stop()` wrote zero: the \
         `!keeps_actor` branch exits on `forget` and `continue` without carrying \
         the stop, and the figure the fall left is what the next read answers",
        rig.cached_accel(host)
    );
    assert_eq!(
        rig.stored_accel(host),
        ACCEL_READ_STORED,
        "the admitted snapshot moved: the cache the two reads carry is an overlay \
         of it, and a stop transition that wrote the snapshot would change what \
         every other reader of the part sees"
    );
}

/// A solid root that loses physics and gains phantom in **one** edit: 4974's
/// first term again, through the door that can move both bits at once.
///
/// `ScriptSetPhysicsStatus` passes the group's current phantom
/// (`SceneObjectGroup.cs` 3603-3605), so no script write can do this. The
/// viewer's flag packet can: `ObjectFlagUpdate` carries `UsePhysics`,
/// `IsPhantom` and `IsTemporary` together (`LLClientView.cs` 9817-9852) and
/// reaches Ferroan as [`crate::prim_flags::PrimFlagEdit::Flags`] through
/// `ferroan_region::scene_call::flag_of`. With no `ExtraPhysicsBlock` the
/// packet's shape type is `invalid` and the flag write runs over the whole group
/// (`prim_flags.rs` 476-484), which for this rig's one part is the whole edit.
///
/// This is the review's second case, and it is a second test rather than a
/// repetition because this root **had** a physical actor: 4974's branch removes
/// it at 4981-4982, so the stop here rides the same branch as the case above but
/// from the other side of the actor's life. The review's first proposal — zero
/// only when the previous actor was physical — carries this one and misses the
/// phantom root above, and both are the same unconditional `Stop()` at 4977.
#[test]
fn losing_physics_and_gaining_phantom_in_one_edit_answers_the_zero_stop_leaves_behind() {
    let mut group = accel_read_group(true);
    group.parts[0].acceleration = ACCEL_READ_STORED;
    let mut rig = accel_read_rig(vec![group]);
    for _ in 0..ACCEL_READ_FALL_HEARTBEATS {
        rig.beat();
    }
    let host = rig.root;
    let moving = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        moving,
        rig.acceleration(host),
        "the first read is not the body's, so there is nothing for the cache to \
         be refreshed from and the second half witnesses nothing"
    );
    assert_ne!(
        moving, ACCEL_READ_STORED,
        "the two sources answered the same figure, so this test cannot tell a \
         refreshed cache from the one the restore loaded"
    );
    assert_eq!(
        rig.scene.objects.root_is_phantom(host),
        Some(false),
        "the rig is not the one this test names: the case is a **solid** root \
         that gains the phantom bit in the same write"
    );
    // The viewer's flag packet with both bits moved and no extra-physics block,
    // the temporary bit carried through as the pin's handler passes it.
    let temporary = rig.scene.objects.root_is_temporary(host) == Some(true);
    rig.scene
        .objects
        .apply_flag_edit(&crate::prim_flags::PrimFlagEdit::Flags {
            local_id: host,
            use_physics: false,
            temporary,
            phantom: true,
            extra: None,
        });
    sync_prim_bodies(&rig.physics, &mut rig.scene, true);
    rig.beat();
    assert_eq!(
        rig.scene.objects.root_uses_physics(host),
        Some(false),
        "the flag packet did not reach the root, so the edit this test drives is \
         not the one `HandleObjectFlagUpdate` 9852 makes"
    );
    assert_eq!(
        rig.scene.objects.root_is_phantom(host),
        Some(true),
        "the flag packet did not set the phantom bit, so 4974's first term is \
         false and the branch under test never ran"
    );
    assert!(
        !rig.scene.objects.has_physical_actor(host),
        "the scene still tracks a physical actor for the root after the edit, so \
         the `!keeps_actor` branch never ran and the answer below proves nothing"
    );
    let stopped = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        stopped, [0.0; 3],
        "a solid root made phantom and non-physical in one flag packet answered \
         {stopped:?} where the pin answers zero: `UpdatePrimFlags` 4974 takes its \
         first term, runs `Stop()` at 4977 and removes the actor at 4982, and the \
         getter answers the zeroed `m_acceleration` at 1133 rather than the \
         {moving:?} the fall refreshed it to",
    );
    assert_eq!(
        rig.cached_accel(host),
        [0.0; 3],
        "the runtime cache carries {:?} where 4977's `Stop()` wrote zero: the \
         `!keeps_actor` branch exits on `forget` and `continue` without carrying \
         the stop",
        rig.cached_accel(host)
    );
    assert_eq!(
        rig.stored_accel(host),
        ACCEL_READ_STORED,
        "the admitted snapshot moved: the cache the two reads carry is an overlay \
         of it, and a stop transition that wrote the snapshot would change what \
         every other reader of the part sees"
    );
}

/// A **solid physical root** the script turns flexible: `UpdatePrimFlags` 4974's
/// fourth term, and the finding `docs/found/Q934.md`'s fourth round records.
///
/// `llSetPrimitiveParams([PRIM_FLEXIBLE, TRUE, ...])` moves the curve at
/// `LSLSystemAPI.cs` 8127-8131 and then calls `ScriptSetPhantomStatus(true)`,
/// which passes the group's **current** physics flag (`SceneObjectGroup.cs`
/// 3616-3619), so the root keeps `Physics` and gains `Phantom`. The phantom bit
/// changed, so `UpdatePrimFlags` passes its 4937-4941 early return and reaches
/// 4974, whose fourth term — `(Shape.PathCurve == (byte)Extrusion.Flexible)` —
/// stands beside the first and asks neither `!UsePhysics` nor `!SetVD`: `Stop()`
/// runs at 4977, assigns the zero at 5952, the actor goes at 4981-4982 and the
/// getter answers that zero at 1133.
///
/// Ferroan reached the same part by the other exit, and the review measured
/// ⟨0, 0, −9.494384⟩ where the pin answers zero. The curve is stored by
/// `AppearanceEdit::PathCurve` **before** the flag edit, so
/// `actor_clamps_scale` already answers false for the part the edit reads and
/// `had_actor` is false with it: the `!keeps_actor` branch ran, `forget` dropped
/// the override, `continue` skipped the stop, and the figure the fall's own read
/// had refreshed the cache to at 1131 stood. The branch now carries 4974's fourth
/// term beside its first.
///
/// The eight elements are the pin's own, from `llSetLinkPrimitiveParams(1, ...)`
/// at `fixtures/script-oracle/prim-params-flexi-curve.lsl` 64 — the recording's
/// `flexi-curve` section, the one
/// `the_flexi_curve_section_matches_the_phlox_recording` replays. The rig's box
/// is the straight-curve prim that branch admits: `box_group` stores
/// [`crate::prim_appearance::PATH_STRAIGHT`], and 8124 reads a curve that is
/// neither Straight nor Flexible as one it does not move.
#[test]
fn turning_a_falling_root_flexible_answers_the_zero_stop_leaves_behind() {
    let mut group = accel_read_group(true);
    group.parts[0].acceleration = ACCEL_READ_STORED;
    let mut rig = accel_read_rig(vec![group]);
    for _ in 0..ACCEL_READ_FALL_HEARTBEATS {
        rig.beat();
    }
    let host = rig.root;
    let moving = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        moving,
        rig.acceleration(host),
        "the first read is not the body's, so there is nothing for the cache to \
         be refreshed from and the second half witnesses nothing"
    );
    assert_ne!(
        moving, ACCEL_READ_STORED,
        "the two sources answered the same figure, so this test cannot tell a \
         refreshed cache from the one the restore loaded"
    );
    assert_eq!(
        rig.path_curve(host),
        crate::prim_appearance::PATH_STRAIGHT,
        "the rig is not a straight prim, so 8124's branch does not run and the \
         edit below moves no curve"
    );
    // The pin's own eight elements: the rule code, flexible on, the softness and
    // the four floats, and the force vector.
    let rules = vec![
        ListValue::Int(crate::prim_params::PRIM_FLEXIBLE),
        ListValue::Int(1),
        ListValue::Int(0),
        ListValue::Float(0.0),
        ListValue::Float(0.0),
        ListValue::Float(0.0),
        ListValue::Float(0.0),
        ListValue::Vector([0.0, 0.0, 0.0]),
    ];
    let answer = rig.ask(&SceneCall {
        func: SCENE_SET_PRIMITIVE_PARAMS,
        owner: SceneOwner::Local(u64::from(host)),
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: SceneArgs {
            lists: vec![rules],
            ..SceneArgs::default()
        },
    });
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the setter did not answer the pin's nothing, so the rule never ran: \
         {answer:?}"
    );
    // The placement and the heartbeat the review's probe ran after the call, so
    // the zero below is the one that survives the region's next frame and not
    // only the one the edit left behind.
    sync_prim_bodies(&rig.physics, &mut rig.scene, true);
    rig.beat();
    assert_eq!(
        rig.path_curve(host),
        crate::prim_appearance::PATH_FLEXIBLE,
        "the curve never moved, so 4974's fourth term is false and the branch \
         under test never ran"
    );
    assert_eq!(
        rig.scene.objects.root_is_phantom(host),
        Some(true),
        "8131's `ScriptSetPhantomStatus(true)` did not reach the root, so the \
         phantom bit the 4937-4941 early return tests never changed"
    );
    assert_eq!(
        rig.scene.objects.root_uses_physics(host),
        Some(true),
        "the edit cleared the physics bit as well, so this is the first term's \
         case and not 4974's fourth"
    );
    assert!(
        !rig.scene.objects.has_physical_actor(host),
        "the scene still tracks a physical actor for the flexible root after the \
         call, so the `!keeps_actor` branch never ran and the answer below proves \
         nothing"
    );
    let stopped = assert_vector("llGetAccel", &rig.ask(&rig.get_accel(host)));
    assert_eq!(
        stopped, [0.0; 3],
        "a solid physical root turned flexible answered {stopped:?} where the pin \
         answers zero: `UpdatePrimFlags` 4974 takes its fourth term — the curve is \
         Flexible — and runs `Stop()` at 4977 whatever `PhysActor` was, `Stop()` \
         assigns `Acceleration = Vector3.Zero` at 5952, and the getter answers the \
         zeroed `m_acceleration` at 1133 rather than the {moving:?} the fall \
         refreshed it to",
    );
    assert_eq!(
        rig.cached_accel(host),
        [0.0; 3],
        "the runtime cache carries {:?} where 4977's `Stop()` wrote zero: the \
         `!keeps_actor` branch exits on `forget` and `continue` without carrying \
         the stop, and the curve is stored before the flag edit so no earlier \
         transition can have zeroed it either",
        rig.cached_accel(host)
    );
    assert_eq!(
        rig.stored_accel(host),
        ACCEL_READ_STORED,
        "the admitted snapshot moved: the cache the two reads carry is an overlay \
         of it, and a stop transition that wrote the snapshot would change what \
         every other reader of the part sees"
    );
}

/// The `actor == null` arm (1129) arriving through the call's absent worker, on
/// a part that **is** physical and has never been stepped, so its drained figure
/// is still the zero the cache was stood away from. Both routes are asked and
/// asserted different: the cache's answer cannot stand in for the body's, and the
/// body's cannot stand in for the cache's.
#[test]
fn a_read_with_no_worker_answers_the_stored_cache() {
    let mut group = accel_read_group(true);
    group.parts[0].acceleration = ACCEL_READ_STORED;
    let mut rig = accel_read_rig(vec![group]);
    let host = rig.root;
    let call = rig.get_accel(host);
    let without = assert_vector("llGetAccel with no worker", &rig.ask_without_worker(&call));
    assert_eq!(
        without, ACCEL_READ_STORED,
        "a call with no worker answered {:?} where the store carries \
         {ACCEL_READ_STORED:?}: the pin's `actor == null` arm answers the cache at \
         `SceneObjectPart.cs` 1133, and this part is physical, so the only thing \
         missing is the worker",
        without
    );
    let with = assert_vector("llGetAccel", &rig.ask(&call));
    assert_eq!(
        with,
        rig.acceleration(host),
        "the same call on a rig with a worker answered {:?} where the worker \
         drained {:?}",
        with,
        rig.acceleration(host)
    );
    assert_ne!(
        without, with,
        "the two routes answered the same figure, so neither test above tells them \
         apart and this one witnesses nothing"
    );
}
